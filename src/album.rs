//! Disk is source of truth. Scan/decode/clipboard work stays off UI thread.
use eframe::egui;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::mpsc,
    time::SystemTime,
};

const MAX_CONCURRENT_DECODES: usize = 4;
const THUMB_CACHE_LIMIT: usize = 80;
const THUMB_MAX_EDGE: usize = 320;

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub name_lower: String,
    pub bytes: u64,
    pub modified: SystemTime,
}

enum Message {
    Scan(u64, Result<Vec<Entry>, String>),
    Thumb(
        u64,
        PathBuf,
        Result<(egui::ColorImage, [usize; 2], bool), String>,
    ),
    Preview(
        u64,
        PathBuf,
        Result<(egui::ColorImage, [usize; 2], bool), String>,
    ),
    Copied(Result<(), String>),
    Deleted(Result<(), DeleteError>),
}

enum DeleteError {
    Changed,
    Recycle,
    Permanent(std::io::Error),
}

pub enum DeleteState {
    Confirm(Entry),
    ConfirmPermanent(Entry),
    Running(Entry),
    Failed(String),
}

pub struct AlbumPreview {
    pub transparent: bool,
    pub path: PathBuf,
    pub texture: Option<egui::TextureHandle>,
    pub size: Option<[usize; 2]>,
    pub loading: bool,
    pub error: Option<String>,
    pub zoom: f32,
    pub fit_mode: bool,
    pub pan: egui::Vec2,
}

pub struct Picture {
    pub transparent: bool,
    pub texture: egui::TextureHandle,
    pub size: [usize; 2],
}

pub struct Album {
    pub entries: Vec<Entry>,
    pub query: String,
    index: HashMap<PathBuf, usize>,
    filter: Option<(String, Vec<usize>)>,
    visible: HashSet<PathBuf>,
    rescan: bool,
    pub thumbnails: HashMap<PathBuf, Result<Picture, String>>,
    thumb_order: VecDeque<PathBuf>,
    in_flight: HashSet<PathBuf>,
    pub preview: Option<AlbumPreview>,
    preview_gen: u64,
    decoding_preview: Option<u64>,
    pub loading: bool,
    pub copying: bool,
    pub deletion: Option<DeleteState>,
    pub error: Option<String>,
    pub notice: Option<(String, std::time::Instant)>,
    folder: Option<PathBuf>,
    generation: u64,
    last_scan: std::time::Instant,
    sender: mpsc::Sender<Message>,
    receiver: mpsc::Receiver<Message>,
}

impl Default for Album {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            entries: Vec::new(),
            query: String::new(),
            index: HashMap::new(),
            filter: None,
            visible: HashSet::new(),
            rescan: false,
            thumbnails: HashMap::new(),
            thumb_order: VecDeque::new(),
            in_flight: HashSet::new(),
            preview: None,
            preview_gen: 0,
            decoding_preview: None,
            loading: false,
            copying: false,
            deletion: None,
            error: None,
            notice: None,
            folder: None,
            generation: 0,
            // Start expired so first open triggers an immediate scan.
            last_scan: std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or_else(std::time::Instant::now),
            sender,
            receiver,
        }
    }
}

impl Album {
    fn reindex(&mut self) {
        self.filter = None;
        self.index = Self::make_index(&self.entries);
    }

    fn make_index(entries: &[Entry]) -> HashMap<PathBuf, usize> {
        entries
            .iter()
            .enumerate()
            .map(|(i, e)| (e.path.clone(), i))
            .collect()
    }

    pub fn update_filter(&mut self) -> usize {
        if self.index.len() != self.entries.len() {
            self.reindex();
        }
        let q = self.query.trim();
        if q.is_empty() {
            self.filter = None;
            return self.entries.len();
        }
        if let Some((cached, indices)) = &self.filter
            && cached == q
        {
            return indices.len();
        }
        let lower = q.to_lowercase();
        let indices: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| e.name_lower.contains(&lower).then_some(i))
            .collect();
        let count = indices.len();
        self.filter = Some((q.to_owned(), indices));
        count
    }

    pub fn filtered_index(&self, pos: usize) -> usize {
        self.filter.as_ref().map_or(pos, |(_, v)| v[pos])
    }

    pub fn position(&self, path: &Path) -> Option<usize> {
        let i = *self.index.get(path)?;
        match &self.filter {
            Some((_, v)) => v.binary_search(&i).ok(),
            None => Some(i),
        }
    }

    pub fn visible_range(&mut self, range: std::ops::Range<usize>) {
        self.visible.clear();
        for pos in range {
            let i = self.filtered_index(pos);
            self.visible.insert(self.entries[i].path.clone());
        }
        self.trim_thumbs();
    }

    fn trim_thumbs(&mut self) {
        while self.thumbnails.len() > THUMB_CACHE_LIMIT.max(self.visible.len()) {
            let Some(i) = self
                .thumb_order
                .iter()
                .position(|p| !self.visible.contains(p))
            else {
                break;
            };
            self.thumbnails.remove(&self.thumb_order.remove(i).unwrap());
        }
    }

    pub fn jobs(&self) -> usize {
        self.in_flight.len()
            + self.decoding_preview.is_some() as usize
            + (self.preview.as_ref().is_some_and(|p| p.loading)
                && self.decoding_preview != Some(self.preview_gen)) as usize
            + self.loading as usize
            + (self.loading && self.rescan) as usize
            + self.copying as usize
            + self.deleting() as usize
    }

    pub fn deleting(&self) -> bool {
        matches!(self.deletion, Some(DeleteState::Running(_)))
    }

    pub fn request_delete(&mut self, path: &Path) {
        if self.deletion.is_none()
            && let Some(entry) = self.entries.iter().find(|e| e.path == path)
        {
            self.deletion = Some(DeleteState::Confirm(entry.clone()));
        }
    }

    pub fn cancel_delete(&mut self) {
        if !self.deleting() {
            self.deletion = None;
        }
    }

    pub fn confirm_delete(&mut self, ctx: &egui::Context) {
        let (entry, permanent) = match &self.deletion {
            Some(DeleteState::Confirm(entry)) => (entry.clone(), false),
            Some(DeleteState::ConfirmPermanent(entry)) => (entry.clone(), true),
            _ => return,
        };
        self.deletion = Some(DeleteState::Running(entry.clone()));
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // A refresh or an external save may have replaced the confirmed file.
            let unchanged = std::fs::symlink_metadata(&entry.path).is_ok_and(|m| {
                m.is_file() && m.len() == entry.bytes && m.modified().ok() == Some(entry.modified)
            });
            let result = if !unchanged {
                Err(DeleteError::Changed)
            } else if permanent {
                std::fs::remove_file(&entry.path).map_err(DeleteError::Permanent)
            } else {
                crate::native::recycle_file(&entry.path).map_err(|_| DeleteError::Recycle)
            };
            let _ = sender.send(Message::Deleted(result));
            ctx.request_repaint();
        });
    }

    fn finish_delete(
        &mut self,
        result: Result<(), DeleteError>,
        ctx: &egui::Context,
        s: &crate::i18n::Strings,
    ) {
        let Some(DeleteState::Running(entry)) = self.deletion.take() else {
            return;
        };
        if entry.path.parent() != self.folder.as_deref() {
            return; // The user switched albums while the worker was running.
        }
        match result {
            Ok(()) => {
                let path = entry.path;
                if self.preview.as_ref().is_some_and(|pv| pv.path == path) {
                    let query = self.query.trim().to_lowercase();
                    let visible = |e: &&Entry| e.name_lower.contains(&query);
                    let next = self
                        .entries
                        .iter()
                        .position(|e| e.path == path)
                        .and_then(|i| {
                            self.entries[i + 1..]
                                .iter()
                                .find(visible)
                                .or_else(|| self.entries[..i].iter().rev().find(visible))
                        });
                    if let Some(next) = next {
                        self.open_preview(next.path.clone(), ctx);
                    } else {
                        self.close_preview();
                    }
                }
                self.entries.retain(|e| e.path != path);
                self.reindex();
                self.invalidate_path(&path);
                self.set_notice(s.deleted_notice());
                self.refresh_after_write(self.folder.clone(), ctx);
            }
            Err(DeleteError::Recycle) => self.deletion = Some(DeleteState::ConfirmPermanent(entry)),
            Err(DeleteError::Changed) => {
                self.deletion = Some(DeleteState::Failed(s.file_changed().into()))
            }
            Err(DeleteError::Permanent(e)) => {
                self.deletion = Some(DeleteState::Failed(s.err_delete_file(&e)))
            }
        }
    }

    pub fn open_preview(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.preview_gen = self.preview_gen.wrapping_add(1);
        let cached_size = self
            .thumbnails
            .get(&path)
            .and_then(|res| res.as_ref().ok().map(|p| p.size));
        self.preview = Some(AlbumPreview {
            transparent: matches!(self.thumbnails.get(&path), Some(Ok(p)) if p.transparent),
            path: path.clone(),
            texture: None,
            size: cached_size,
            loading: true,
            error: None,
            zoom: 1.0,
            fit_mode: true,
            pan: egui::Vec2::ZERO,
        });
        self.start_preview(ctx);
    }

    // The current preview itself is the single replaceable pending slot.
    fn start_preview(&mut self, ctx: &egui::Context) {
        let Some(pv) = &self.preview else { return };
        if self.decoding_preview.is_some() || !pv.loading {
            return;
        }
        self.decoding_preview = Some(self.preview_gen);
        let pgen = self.preview_gen;
        let path = pv.path.clone();
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let image = decode_rgba(&path).map(|(rgba, size)| {
                let pixels = rgba
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
                    .collect();
                (egui::ColorImage::new(size, pixels), size, has_alpha(&rgba))
            });
            let _ = sender.send(Message::Preview(pgen, path, image));
            ctx.request_repaint();
        });
    }

    pub fn close_preview(&mut self) {
        self.preview = None;
        self.preview_gen = self.preview_gen.wrapping_add(1);
    }

    /// Release GPU thumbnail & preview textures while the Studio window is closed.
    /// Keeps `entries` and `query` so reopening Album renders the grid immediately.
    pub fn release_idle_memory(&mut self) {
        self.cancel_delete();
        self.thumbnails.clear();
        self.thumbnails.shrink_to_fit();
        self.thumb_order.clear();
        self.thumb_order.shrink_to_fit();
        self.visible.clear();
        self.preview = None;
        self.generation = self.generation.wrapping_add(1);
        self.preview_gen = self.preview_gen.wrapping_add(1);
        self.loading = false;
    }
    pub fn set_notice(&mut self, msg: impl Into<String>) {
        self.notice = Some((msg.into(), std::time::Instant::now()));
    }

    pub fn active_notice(&self) -> Option<&str> {
        self.notice.as_ref().and_then(|(msg, at)| {
            (at.elapsed() < std::time::Duration::from_secs(4)).then_some(msg.as_str())
        })
    }

    pub fn invalidate_path(&mut self, path: &Path) {
        self.thumbnails.remove(path);
        self.thumb_order.retain(|p| p != path);
    }

    pub fn refresh_after_write(&mut self, folder: Option<PathBuf>, ctx: &egui::Context) {
        if self.loading && self.folder == folder {
            self.rescan = true;
        } else {
            self.refresh(folder, ctx, true);
        }
    }

    pub fn refresh(&mut self, folder: Option<PathBuf>, ctx: &egui::Context, force: bool) {
        let changed = folder != self.folder;
        if !changed && (self.loading || (!force && self.last_scan.elapsed().as_secs() < 6)) {
            return;
        }
        self.folder = folder.clone();
        self.loading = true;
        self.rescan = false;
        self.error = None;
        self.last_scan = std::time::Instant::now();
        if changed {
            self.cancel_delete();
            self.entries.clear();
            self.reindex();
            self.visible.clear();
            self.close_preview();
            self.thumbnails.clear();
            self.thumb_order.clear();
        }
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = folder
                .ok_or_else(|| "Capture folder unavailable. Choose a folder in Settings.".into())
                .and_then(|folder| scan(&folder));
            let _ = sender.send(Message::Scan(generation, result));
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context, s: &crate::i18n::Strings) -> bool {
        let mut action_failed = false;
        while let Ok(message) = self.receiver.try_recv() {
            match message {
                Message::Deleted(result) => {
                    action_failed |= result.is_err();
                    self.finish_delete(result, ctx, s);
                }
                Message::Scan(generation, result) if generation == self.generation => {
                    self.loading = false;
                    if self.rescan {
                        self.refresh(self.folder.clone(), ctx, true);
                        continue;
                    }
                    if self.deleting() {
                        // A scan can see the file disappear before the worker reports success.
                        continue;
                    }
                    match result {
                        Ok(entries) => {
                            let index = Self::make_index(&entries);
                            self.thumbnails.retain(|path, _| {
                                self.index.get(path).zip(index.get(path)).is_some_and(|(&i, &j)| {
                                    self.entries[i].modified == entries[j].modified && self.entries[i].bytes == entries[j].bytes
                                })
                            });
                            self.index = index;
                            self.filter = None;
                            self.thumb_order.retain(|p| self.thumbnails.contains_key(p));
                            self.entries = entries;
                        }
                        Err(_) => self.error = Some(s.err_read_folder().to_owned()),
                    }
                }
                Message::Thumb(generation, path, result) => {
                    self.in_flight.remove(&path);
                    if generation != self.generation { continue; }
                    let picture = result.map(|(image, size, transparent)| Picture {
                        transparent,
                        texture: ctx.load_texture(
                            path.to_string_lossy(),
                            image,
                            egui::TextureOptions::LINEAR,
                        ),
                        size,
                    });
                    if !self.thumbnails.contains_key(&path) {
                        self.thumb_order.push_back(path.clone());
                    }
                    self.thumbnails.insert(path, picture);
                    self.trim_thumbs();
                }
                Message::Preview(pgen, path, result) => {
                    self.decoding_preview = None;
                    if pgen != self.preview_gen {
                        drop(result);
                        self.start_preview(ctx);
                        continue;
                    }
                    if let Some(prev) = &mut self.preview
                        && prev.path == path
                    {
                        prev.loading = false;
                        match result {
                            Ok((image, size, transparent)) => {
                                prev.transparent = transparent;
                                prev.texture = Some(ctx.load_texture(
                                    format!("album-preview-{pgen}"),
                                    image,
                                    egui::TextureOptions::LINEAR,
                                ));
                                prev.size = Some(size);
                                prev.error = None;
                            }
                            Err(e) => prev.error = Some(e),
                        }
                    }
                }
                Message::Copied(result) => {
                    action_failed |= result.is_err();
                    self.copying = false;
                    match result {
                        Ok(()) => self.set_notice(s.copied_notice()),
                        Err(_) => self.set_notice(s.err_copy_failed()),
                    }
                }
                _ => {}
            }
        }
        action_failed
    }

    pub fn request_thumb(&mut self, path: &Path, ctx: &egui::Context) {
        if self.loading
            || self.in_flight.len() >= MAX_CONCURRENT_DECODES
            || self.thumbnails.contains_key(path)
            || self.in_flight.contains(path)
        {
            return;
        }
        let owned = path.to_owned();
        self.in_flight.insert(owned.clone());
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let generation = self.generation;
        std::thread::spawn(move || {
            let image = decode_rgba(&owned)
                .map(|(rgba, size)| (scaled_image(&rgba, size, THUMB_MAX_EDGE), size, has_alpha(&rgba)));
            let _ = sender.send(Message::Thumb(generation, owned, image));
            ctx.request_repaint();
        });
    }

    pub fn copy(&mut self, path: PathBuf, png: bool, ctx: &egui::Context) {
        if self.copying {
            return;
        }
        self.copying = true;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let raw_png = png
                .then(|| std::fs::read(&path).ok().filter(|b| b.starts_with(b"\x89PNG")))
                .flatten();
            let result = decode_bgra(&path).and_then(|(bgra, size)| {
                let frame = crate::capture::Frame {
                    bounds: crate::capture::Region {
                        x: 0,
                        y: 0,
                        width: size[0],
                        height: size[1],
                    },
                    bgra,
                };
                let copy_res = if let Some(png_bytes) = raw_png {
                    crate::native::copy_to_clipboard_with_png(&frame, Some(png_bytes))
                } else {
                    crate::native::copy_to_clipboard(&frame, png)
                };
                copy_res.map_err(|_| "Could not copy image. Try again.".into())
            });
            let _ = sender.send(Message::Copied(result));
            ctx.request_repaint();
        });
    }
}

pub fn has_alpha(pixels: &[u8]) -> bool {
    pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
}

fn scan(folder: &Path) -> Result<Vec<Entry>, String> {
    let files = match std::fs::read_dir(folder) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(
            "Could not read capture folder. Check path and permissions in Settings, then Refresh."
                .into(),
        ),
    };
    let mut entries = Vec::new();
    for file in files {
        let file = file.map_err(|_| "Could not read folder contents. Try Refresh.".to_owned())?;
        let path = file.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            continue;
        }
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let name = file.file_name().to_string_lossy().into_owned();
        let name_lower = name.to_lowercase();
        entries.push(Entry {
            name,
            name_lower,
            path,
            bytes: metadata.len(),
            modified: metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        });
    }
    entries.sort_unstable_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| b.path.cmp(&a.path))
    });
    Ok(entries)
}

/// Decode a PNG file into top-down BGRA bytes and `[width, height]` at 1:1 resolution.
pub fn decode_bgra(path: &Path) -> Result<(Vec<u8>, [u32; 2]), String> {
    let (mut bytes, [w, h]) = decode_rgba(path)?;
    for px in bytes.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    Ok((bytes, [w as u32, h as u32]))
}

pub fn decode_rgba(path: &Path) -> Result<(Vec<u8>, [usize; 2]), String> {
    let read = || -> Result<_, Box<dyn std::error::Error>> {
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        let mut decoder = png::Decoder::new(file);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        decoder.set_limits(png::Limits {
            bytes: 256 * 1024 * 1024,
        });
        let mut reader = decoder.read_info()?;
        let size = reader.output_buffer_size().ok_or("Image too large")?;
        let pixels = u64::from(reader.info().width) * u64::from(reader.info().height);
        if pixels == 0 || pixels > 40_000_000 || size > 256 * 1024 * 1024 {
            return Err("Image too large".into());
        }
        let mut buffer = vec![0; size];
        let info = reader.next_frame(&mut buffer)?;
        let out_len = pixels as usize * 4;
        if info.color_type == png::ColorType::Rgba && info.buffer_size() >= out_len {
            buffer.truncate(out_len);
            return Ok((buffer, [info.width as usize, info.height as usize]));
        }
        let bytes = &buffer[..info.buffer_size()];
        let mut rgba = vec![0u8; out_len];
        match info.color_type {
            png::ColorType::Rgba => rgba.copy_from_slice(&bytes[..out_len]),
            png::ColorType::Rgb => {
                for (p, dst) in bytes
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(rgba.as_chunks_mut::<4>().0)
                {
                    *dst = [p[0], p[1], p[2], 255];
                }
            }
            png::ColorType::Grayscale => {
                for (&v, dst) in bytes.iter().zip(rgba.as_chunks_mut::<4>().0) {
                    *dst = [v, v, v, 255];
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for (p, dst) in bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .zip(rgba.as_chunks_mut::<4>().0)
                {
                    *dst = [p[0], p[0], p[0], p[1]];
                }
            }
            _ => return Err("Unsupported PNG".into()),
        }
        Ok((rgba, [info.width as usize, info.height as usize]))
    };
    read().map_err(|_| {
        "Image unavailable. File may be damaged, moved, or exceed 40 megapixels.".into()
    })
}

/// Box-average area downsampler: preserves crisp text and UI lines without aliasing.
fn scaled_image(rgba: &[u8], size: [usize; 2], edge: usize) -> egui::ColorImage {
    let [sw, sh] = size;
    let scale = (edge as f64 / sw.max(sh).max(1) as f64).min(1.0);
    let width = (sw as f64 * scale).round().max(1.0) as usize;
    let height = (sh as f64 * scale).round().max(1.0) as usize;
    if width == sw && height == sh {
        let pixels = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| egui::Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]))
            .collect();
        return egui::ColorImage::new([width, height], pixels);
    }
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        let sy0 = y * sh / height;
        let sy1 = ((y + 1) * sh / height).max(sy0 + 1).min(sh);
        for x in 0..width {
            let sx0 = x * sw / width;
            let sx1 = ((x + 1) * sw / width).max(sx0 + 1).min(sw);
            let mut sums = [0u32; 4];
            let mut count = 0u32;
            for sy in sy0..sy1 {
                let row = sy * sw * 4;
                for sx in sx0..sx1 {
                    let i = row + sx * 4;
                    sums[0] += u32::from(rgba[i]);
                    sums[1] += u32::from(rgba[i + 1]);
                    sums[2] += u32::from(rgba[i + 2]);
                    sums[3] += u32::from(rgba[i + 3]);
                    count += 1;
                }
            }
            let c = count.max(1);
            pixels.push(egui::Color32::from_rgba_unmultiplied(
                (sums[0] / c) as u8,
                (sums[1] / c) as u8,
                (sums[2] / c) as u8,
                (sums[3] / c) as u8,
            ));
        }
    }
    egui::ColorImage::new([width, height], pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_gallery_caches_search_and_protects_visible_thumbnails() {
        let mut album = Album::default();
        for i in 0..10_000 {
            let name = format!("item-{i:04}.png");
            album.entries.push(Entry {
                path: name.clone().into(),
                name_lower: name.clone(),
                name,
                bytes: 1,
                modified: SystemTime::UNIX_EPOCH,
            });
        }
        assert_eq!(album.update_filter(), 10_000);
        assert!(album.filter.is_none());
        album.query = "ITEM-9".into();
        assert_eq!(album.update_filter(), 1000);
        let cached = album.filter.as_ref().unwrap().1.as_ptr();
        for i in 0..100 {
            assert_eq!(album.update_filter(), 1000);
            album.visible_range(i..i + 110);
            assert_eq!(album.position(&album.entries[9000 + i].path), Some(i));
        }
        assert_eq!(cached, album.filter.as_ref().unwrap().1.as_ptr());
        for e in &album.entries[9000..9250] {
            album.thumbnails.insert(e.path.clone(), Err(String::new()));
            album.thumb_order.push_back(e.path.clone());
        }
        album.trim_thumbs();
        assert_eq!(album.thumbnails.len(), 110);
        assert!(
            album
                .visible
                .iter()
                .all(|p| album.thumbnails.contains_key(p))
        );
    }

    #[test]
    fn coalesces_refresh_and_loads_only_the_last_waiting_preview() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let s = crate::i18n::Strings::new(crate::i18n::Lang::En);
        let mut album = Album::default();
        let last = dir.path().join("49.png");
        std::fs::write(&last, crate::native::encode_png(2, 2, &[255; 16]).unwrap()).unwrap();
        for _ in 0..3 {
            album.refresh(Some(dir.path().to_owned()), &ctx, true);
        }
        assert_eq!(album.generation, 1);
        for i in 0..50 {
            album.open_preview(dir.path().join(format!("{i}.png")), &ctx);
        }
        assert_eq!(
            album.jobs(),
            3,
            "one scan, one decode and one pending preview"
        );
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while album.jobs() != 0 {
            assert!(std::time::Instant::now() < end);
            album.poll(&ctx, &s);
            std::thread::yield_now();
        }
        let pv = album.preview.unwrap();
        assert_eq!(pv.path, last);
        assert!(pv.texture.is_some() && !pv.transparent && !pv.loading);
    }

    #[test]
    #[ignore = "moves one temporary test PNG to the Windows Recycle Bin"]
    fn confirmed_delete_recycles_a_local_png() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("xscreen-test-geri-dönüşüm.png");
        let png = crate::native::encode_png(2, 2, &[255; 16]).unwrap();
        std::fs::write(&path, png).unwrap();
        let mut album = Album {
            folder: Some(dir.path().to_owned()),
            entries: scan(dir.path()).unwrap(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let s = crate::i18n::Strings::new(crate::i18n::Lang::Tr);
        album.request_delete(&path);
        album.confirm_delete(&ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while album.deleting() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
            assert!(
                !album.poll(&ctx, &s),
                "Windows failed to recycle the test file"
            );
        }
        assert!(album.entries.is_empty() && !path.exists());
    }

    #[test]
    fn recycling_failure_requires_fresh_consent_and_checks_for_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shot.png");
        std::fs::write(&path, b"original").unwrap();
        let mut album = Album {
            folder: Some(dir.path().to_owned()),
            entries: scan(dir.path()).unwrap(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let s = crate::i18n::Strings::new(crate::i18n::Lang::Tr);
        let fail_recycle = |album: &mut Album| {
            album.request_delete(&path);
            let Some(DeleteState::Confirm(entry)) = album.deletion.take() else {
                panic!()
            };
            album.deletion = Some(DeleteState::Running(entry));
            album.finish_delete(Err(DeleteError::Recycle), &ctx, &s);
            assert!(matches!(
                album.deletion,
                Some(DeleteState::ConfirmPermanent(_))
            ));
            assert_eq!(album.entries.len(), 1);
        };
        let wait = |album: &mut Album| {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while album.deleting() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(std::time::Duration::from_millis(5));
                album.poll(&ctx, &s);
            }
        };
        fail_recycle(&mut album);
        album.cancel_delete();
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        fail_recycle(&mut album);
        std::fs::write(&path, b"replacement").unwrap();
        album.confirm_delete(&ctx);
        wait(&mut album);
        assert!(matches!(album.deletion, Some(DeleteState::Failed(_))));
        assert_eq!(std::fs::read(&path).unwrap(), b"replacement");
        album.cancel_delete();
        album.entries = scan(dir.path()).unwrap();
        fail_recycle(&mut album);
        album.confirm_delete(&ctx);
        assert!(album.deleting() && !album.entries.is_empty());
        wait(&mut album);
        assert!(album.entries.is_empty() && !path.exists());
    }

    #[test]
    fn scales_without_upscaling_or_losing_aspect() {
        let rgba = vec![255; 800 * 400 * 4];
        assert_eq!(scaled_image(&rgba, [800, 400], 200).size, [200, 100]);
        assert_eq!(scaled_image(&[255; 8], [2, 1], 200).size, [2, 1]);
    }
    #[test]
    fn scans_png_only_and_accepts_missing_folder() {
        let dir = std::env::temp_dir().join(format!("xscreen-album-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"invalid").unwrap();
        std::fs::write(dir.join("b.PNG"), b"invalid").unwrap();
        std::fs::write(dir.join("c.png.part"), b"partial").unwrap();
        let entries = scan(&dir).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries[0].modified >= entries[1].modified);
        assert!(decode_rgba(&entries[0].path).is_err());
        assert!(scan(&dir.join("absent")).unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn decodes_real_png() {
        let dir = std::env::temp_dir().join(format!("xscreen-decode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("image.png");
        std::fs::write(
            &path,
            crate::native::encode_png(2, 1, &[0, 0, 255, 255, 0, 255, 0, 255]).unwrap(),
        )
        .unwrap();
        let (rgba, size) = decode_rgba(&path).unwrap();
        assert_eq!(size, [2, 1]);
        assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
