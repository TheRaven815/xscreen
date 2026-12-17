//! ShareX-inspired In-App Image Editor state, document history, crop, zoom/pan, and canvas rendering.
use crate::{
    album,
    capture::{Frame, Region},
    edit::{self, Editor, Rgba, Shape, ShapeHandle, Tool},
    i18n::{Lang, Strings},
    native,
};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::PathBuf,
    sync::{Arc, mpsc},
};

#[derive(Clone, Debug)]
pub enum ShapeDrag {
    Moving {
        indices: Vec<usize>,
        primary: usize,
        start_mouse: (i32, i32),
        last_mouse: (i32, i32),
        moved: bool,
        narrow_on_release: bool,
    },
    Resizing {
        index: usize,
        handle: ShapeHandle,
        start_mouse: (i32, i32),
        origin: Shape,
        moved: bool,
    },
    Rotating {
        index: usize,
        center: (f32, f32),
        origin: Shape,
        start_mouse_angle: f32,
        moved: bool,
    },
}

impl ShapeDrag {
    pub fn handle(editor: &mut Editor, handle: ShapeHandle, pt: (i32, i32)) -> Option<Self> {
        editor.commit_text();
        if editor.selection_count() > 1 {
            return None;
        }
        let index = editor.selected?;
        if editor.is_locked(index) {
            return None;
        }
        let shape = editor.shapes.get(index)?;
        if handle == ShapeHandle::Rotate {
            let center = shape.center_f32()?;
            shape.angle()?;
            Some(Self::Rotating {
                index,
                center,
                origin: shape.clone(),
                start_mouse_angle: (pt.1 as f32 - center.1).atan2(pt.0 as f32 - center.0),
                moved: false,
            })
        } else {
            Some(Self::Resizing {
                index,
                handle,
                start_mouse: pt,
                origin: shape.clone(),
                moved: false,
            })
        }
    }

    /// Selection can extend outside the image; only create annotations inside it.
    pub fn press(
        editor: &mut Editor,
        pt: (i32, i32),
        inside: bool,
        hovered: Option<usize>,
        layout: edit::TextLayout<'_>,
        shift: bool,
    ) -> Option<Self> {
        let typing = editor.text_at.is_some();
        editor.commit_text();
        let (primary, narrow_on_release) = match editor.tool {
            Tool::Select => {
                if shift {
                    let hit = hovered?;
                    editor.toggle_select_shape_index(hit);
                    if !editor.is_selected(hit) {
                        return None;
                    }
                    (hit, false)
                } else if let Some(hit) = hovered {
                    if editor.is_selected(hit) && editor.selection_count() > 1 {
                        // Keep multi-selection intact for dragging; narrow only if released without drag.
                        let in_same_group = editor.shapes.group_id(hit).is_some()
                            && editor
                                .selected_indices()
                                .iter()
                                .all(|&i| editor.shapes.group_id(i) == editor.shapes.group_id(hit));
                        (hit, !in_same_group)
                    } else {
                        editor.select_shape_index(Some(hit));
                        (hit, false)
                    }
                } else {
                    editor.clear_selection();
                    return None;
                }
            }
            Tool::Text => {
                let Some(index) = edit::hit_text(&editor.shapes, pt, layout) else {
                    if !typing && inside {
                        editor.begin_text_centered(pt, layout);
                    }
                    return None;
                };
                editor.select_shape_index(Some(index));
                (index, false)
            }
            tool => {
                if inside && tool == Tool::Number {
                    editor.place_number(pt);
                } else if inside && tool.is_drag() {
                    editor.begin(pt);
                }
                return None;
            }
        };
        let movable = editor.unlocked_selected_indices();
        if movable.is_empty() {
            return None;
        }
        Some(Self::Moving {
            indices: movable,
            primary,
            start_mouse: pt,
            last_mouse: pt,
            moved: false,
            narrow_on_release,
        })
    }

    pub fn finish(self, editor: &mut Editor, editing: bool) {
        editor.finish_drag();
        editor.break_coalesce();
        if let Self::Moving {
            primary,
            moved: false,
            narrow_on_release,
            ..
        } = self
        {
            if narrow_on_release {
                editor.select_shape_index(Some(primary));
            } else if editing
                && editor.tool == Tool::Text
                && editor.text_at.is_none()
                && !editor.is_locked(primary)
                && matches!(editor.shapes.get(primary), Some(Shape::Text { .. }))
            {
                editor.begin_edit_existing_text(primary);
            }
        }
    }

    pub fn update(
        &mut self,
        editor: &mut Editor,
        pt: (i32, i32),
        layout: edit::TextLayout<'_>,
        shift: bool,
    ) {
        let (index, moved, updated) = match self {
            Self::Moving {
                indices,
                start_mouse,
                last_mouse,
                moved,
                ..
            } => {
                if !*moved {
                    let dx = pt.0.abs_diff(start_mouse.0);
                    let dy = pt.1.abs_diff(start_mouse.1);
                    if dx.max(dy) < 3 {
                        return;
                    }
                    editor.begin_drag_many(indices.clone());
                    *moved = true;
                }
                if pt != *last_mouse {
                    let dx = pt.0 - last_mouse.0;
                    let dy = pt.1 - last_mouse.1;
                    for &idx in indices.iter() {
                        if let Some(sh) = editor.shapes.get_mut(idx) {
                            edit::translate_shape(sh, dx, dy);
                        }
                    }
                    *last_mouse = pt;
                }
                return;
            }
            Self::Resizing {
                index,
                handle,
                start_mouse,
                origin,
                moved,
            } => {
                let next = if pt == *start_mouse {
                    origin.clone()
                } else {
                    edit::resize_shape_from_origin_opts(
                        origin,
                        *handle,
                        *start_mouse,
                        pt,
                        layout,
                        shift,
                    )
                };
                (*index, moved, next)
            }
            Self::Rotating {
                index,
                center,
                origin,
                start_mouse_angle,
                moved,
            } => {
                let Some(start) = origin.angle() else { return };
                let current = (pt.1 as f32 - center.1).atan2(pt.0 as f32 - center.0);
                let delta = current - *start_mouse_angle;
                let mut next = origin.clone();
                // Preserve the exact initial angle, including unsnapped rotations.
                let distance = |angle: f32| {
                    let turn = angle.abs().rem_euclid(std::f32::consts::TAU);
                    turn.min(std::f32::consts::TAU - turn)
                };
                if distance(delta) > 1e-3 {
                    let mut angle = start + delta;
                    if shift {
                        let step = std::f32::consts::PI / 12.0;
                        angle = (angle / step).round() * step;
                    }
                    if distance(angle - start) > 1e-3 {
                        next.set_angle(angle);
                    }
                }
                (*index, moved, next)
            }
        };
        if editor.shapes.get(index).is_none_or(|sh| *sh == updated) {
            return;
        }
        if !*moved {
            editor.begin_drag(index);
            *moved = true;
        }
        if let Shape::Number { size, .. } = updated {
            editor.number_size = size;
        }
        editor.shapes[index] = updated;
    }
}

#[derive(Clone, Debug)]
pub enum CropDrag {
    Creating {
        start: (i32, i32),
    },
    Moving {
        start_mouse: (i32, i32),
        origin: Region,
    },
    Resizing {
        handle: ShapeHandle,
        start_mouse: (i32, i32),
        origin: Region,
    },
}

pub enum Source {
    Image(Arc<Vec<u8>>),
    Desktop(Arc<Vec<Frame>>),
}

pub struct Snapshot {
    pub source: Source,
    pub bounds: Region,
    pub shapes: edit::Shapes,
}

impl Snapshot {
    pub fn from_editor(source: Source, bounds: Region, editor: &mut Editor) -> Self {
        editor.commit_text();
        editor.commit();
        Self {
            source,
            bounds,
            shapes: editor.shapes.clone(),
        }
    }

    pub fn render(self) -> Frame {
        let bounds = self.bounds;
        let mut frame = match self.source {
            Source::Image(pixels) => Frame {
                bounds,
                bgra: Arc::unwrap_or_clone(pixels),
            },
            Source::Desktop(frames) => Frame::compose(&frames, bounds),
        };
        edit::bake(&mut frame.bgra, bounds, &self.shapes);
        frame
    }
}

struct SaveRequest {
    image: Snapshot,
    signature: u64,
    as_copy: bool,
    save_folder: Option<PathBuf>,
    lang: Lang,
}

struct CropRoot {
    bgra: Arc<Vec<u8>>,
    width: u32,
    height: u32,
}

enum StudioMsg {
    Loaded(u64, Option<PathBuf>, Result<(Vec<u8>, [u32; 2]), String>),
    ProjectLoaded {
        generation: u64,
        path: Option<PathBuf>,
        is_recovery: bool,
        result: Result<crate::project::ProjectDocument, String>,
    },
    OriginSaved(u64, Result<PathBuf, String>),
    Saved {
        generation: u64,
        signature: u64,
        path: PathBuf,
        is_copy: bool,
        result: Result<(), String>,
    },
    ProjectSaved {
        generation: u64,
        signature: u64,
        path: PathBuf,
        has_raw: bool,
        result: Result<(), String>,
    },
    RecoveryWritten(u64),
    PickedOpenProject(Option<PathBuf>),
    PickedSaveProject {
        generation: u64,
        path: Option<PathBuf>,
        lang: Lang,
    },
    Copied(Result<(), String>),
}

pub struct ImageStudio {
    pub source_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub from_capture: bool,
    pub base_bgra: Arc<Vec<u8>>,
    pub width: u32,
    pub height: u32,
    pub texture: Option<egui::TextureHandle>,
    pub transparent: bool,
    pub blurs: crate::blur::Cache,
    pub editor: Editor,
    copied_shape_clipboard_seq: Option<u32>,
    pub shape_drag: Option<ShapeDrag>,
    pub crop_mode: bool,
    pub crop_rect: Option<Region>,
    pub crop_drag: Option<CropDrag>,
    crop_root: Option<CropRoot>,
    dormant_reload: bool,
    pub zoom: f32,
    pub fit_mode: bool,
    pub pan: Vec2,
    nearest_filter: bool,
    pub loading: bool,
    pub saving: bool,
    pub pending_copies: usize,
    pub last_saved_at: Option<(std::time::Instant, bool)>,
    origin_saving: bool,
    pending_save: Option<SaveRequest>,
    needs_initial_save: bool,
    pub error: Option<String>,
    pub cursor_img_pos: Option<(i32, i32)>,
    saved_sig: u64,
    recovery_writing: bool,
    recovery_saved_sig: u64,
    recovery_dirty_since: Option<(u64, std::time::Instant)>,
    dialog_open: bool,
    generation: u64,
    tx: mpsc::Sender<StudioMsg>,
    rx: mpsc::Receiver<StudioMsg>,
}

impl Default for ImageStudio {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut editor = Editor::default();
        editor.tool = Tool::Select;
        Self {
            source_path: None,
            project_path: None,
            from_capture: false,
            base_bgra: Default::default(),
            width: 0,
            height: 0,
            texture: None,
            transparent: false,
            blurs: Default::default(),
            editor,
            copied_shape_clipboard_seq: None,
            shape_drag: None,
            crop_mode: false,
            crop_rect: None,
            crop_drag: None,
            crop_root: None,
            dormant_reload: false,
            zoom: 1.0,
            fit_mode: true,
            pan: Vec2::ZERO,
            nearest_filter: false,
            loading: false,
            saving: false,
            pending_copies: 0,
            last_saved_at: None,
            origin_saving: false,
            pending_save: None,
            needs_initial_save: false,
            error: None,
            cursor_img_pos: None,
            saved_sig: 0,
            recovery_writing: false,
            recovery_saved_sig: 0,
            recovery_dirty_since: None,
            dialog_open: false,
            generation: 0,
            tx,
            rx,
        }
    }
}

pub struct StudioOutcome {
    pub notice: Option<String>,
    pub invalidate_album_path: Option<PathBuf>,
    pub refresh_album: bool,
    pub picked_open_project: Option<PathBuf>,
    pub recovered_project: bool,
}

impl ImageStudio {
    pub fn has_image(&self) -> bool {
        self.width > 0 && self.height > 0 && !self.base_bgra.is_empty()
    }

    pub fn is_modified(&self) -> bool {
        self.has_image() && (self.needs_initial_save || self.state_signature() != self.saved_sig)
    }

    pub fn recently_saved(&self) -> Option<bool> {
        if self.is_modified() {
            return None;
        }
        self.last_saved_at.and_then(|(at, is_copy)| {
            (at.elapsed() < std::time::Duration::from_secs(3)).then_some(is_copy)
        })
    }

    pub fn discard_image(&mut self) {
        if self.recovery_saved_sig != 0 {
            crate::project::clear_recovery();
        }
        let color = self.editor.color;
        let marker_color = self.editor.marker_color;
        let width = self.editor.width;
        let custom = self.editor.custom;
        // Clipboard workers can outlive the document that started them.
        let mut empty = Self::default();
        std::mem::swap(&mut empty.tx, &mut self.tx);
        std::mem::swap(&mut empty.rx, &mut self.rx);
        empty.pending_copies = self.pending_copies;
        empty.generation = self.generation.wrapping_add(1);
        *self = empty;
        self.editor.color = color;
        self.editor.marker_color = marker_color;
        self.editor.width = width;
        self.editor.custom = custom;
    }

    pub fn has_crop_root(&self) -> bool {
        self.crop_root.is_some()
    }

    /// True if the open document has unredacted/uncropped raw pixels that a `.xscreen` project preserves.
    pub fn has_hidden_raw_pixels(&self) -> bool {
        self.crop_root.is_some()
            || self
                .editor
                .shapes
                .iter()
                .any(|s| matches!(s, Shape::Blur { .. }))
    }

    fn state_signature(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.width.hash(&mut h);
        self.height.hash(&mut h);
        self.editor.canvas.map(|r| (r.x, r.y)).hash(&mut h);
        self.editor.shapes.analysis().signature.hash(&mut h);
        self.editor.shapes.meta_signature().hash(&mut h);
        h.finish()
    }

    /// Release GPU textures and evictable buffers when the Studio window is closed.
    /// Unsaved edits stay intact in `base_bgra`; unmodified disk-backed images also
    /// release `base_bgra` and reload seamlessly when the Editor is reopened.
    pub fn release_idle_memory(&mut self) {
        self.editor.finish_drag();
        self.shape_drag = None;
        self.texture = None;
        self.blurs = Default::default();

        if !self.is_modified()
            && self.editor.text_at.is_none()
            && self.editor.draft.is_none()
            && !self.saving
            && !self.loading
            && !self.origin_saving
            && (self.source_path.is_some() || self.project_path.is_some())
        {
            self.base_bgra = Default::default();
            self.width = 0;
            self.height = 0;
            self.crop_root = None;
            self.editor.clear_history();
            self.dormant_reload = true;
        }
    }

    /// Ensure GPU texture / dormant file image is ready before rendering the Editor view.
    pub fn ensure_ready(&mut self, ctx: &egui::Context) {
        if self.dormant_reload {
            self.dormant_reload = false;
            if let Some(path) = self.project_path.clone()
                && !self.loading
            {
                self.open_project_file(path, ctx);
            } else if let Some(path) = self.source_path.clone()
                && !self.loading
            {
                self.open_file(path, ctx);
            }
            return;
        }
        if self.has_image() && self.texture.is_none() {
            self.rebuild_base_texture(ctx);
            self.sync_blurs(ctx);
        }
    }

    pub fn open_file(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.dormant_reload = false;
        self.generation = self.generation.wrapping_add(1);
        let seq = self.generation;
        self.loading = true;
        self.origin_saving = false;
        self.saving = false;
        self.pending_save = None;
        self.error = None;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = album::decode_bgra(&path);
            let _ = tx.send(StudioMsg::Loaded(seq, Some(path), res));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn paste_from_clipboard(&mut self, lang: Lang, ctx: &egui::Context) {
        self.dormant_reload = false;
        self.generation = self.generation.wrapping_add(1);
        let seq = self.generation;
        self.loading = true;
        self.origin_saving = false;
        self.saving = false;
        self.pending_save = None;
        self.error = None;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        native::queue_clipboard(move || {
            let res = native::read_clipboard_bgra(lang);
            let _ = tx.send(StudioMsg::Loaded(seq, None, res));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    /// Keep the unannotated pixels in memory unless the user opted into saving originals.
    pub fn load_captured_bgra(
        &mut self,
        bgra: Vec<u8>,
        size: [u32; 2],
        shapes: impl Into<edit::Shapes>,
        next_number: u32,
        config: &crate::config::Config,
        ctx: &egui::Context,
    ) {
        self.generation = self.generation.wrapping_add(1);
        self.load_raw_bgra(None, bgra, size, ctx);
        self.from_capture = true;
        self.editor.shapes = shapes.into();
        self.editor.next_number = next_number;
        self.editor.next_group_id = self.editor.shapes.max_group_id().saturating_add(1).max(1);
        self.editor.tool = Tool::Select;
        self.sync_blurs(ctx);

        if !config.effective_save_original() {
            return;
        }
        let seq = self.generation;
        let raw_for_disk = self.base_bgra.clone();
        let save_folder = config.save_folder();
        let lang = config.lang;
        self.origin_saving = true;
        self.saving = true;
        self.pending_save = None;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let s = Strings::new(lang);
            let res = native::encode_png_for_disk(size[0], size[1], &raw_for_disk)
                .and_then(|bytes| native::save_png(&bytes, save_folder.as_deref()))
                .map_err(|e| s.err_save_file(&e));
            let _ = tx.send(StudioMsg::OriginSaved(seq, res));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn load_raw_bgra(
        &mut self,
        source_path: Option<PathBuf>,
        bgra: Vec<u8>,
        size: [u32; 2],
        ctx: &egui::Context,
    ) {
        self.replace_image(source_path, bgra, size);
        self.rebuild_base_texture(ctx);
    }

    fn replace_image(&mut self, source_path: Option<PathBuf>, bgra: Vec<u8>, size: [u32; 2]) {
        self.dormant_reload = false;
        self.texture = None;
        self.source_path = source_path.clone();
        self.project_path = None;
        self.from_capture = false;
        self.width = size[0];
        self.height = size[1];
        self.base_bgra = Arc::new(bgra);
        self.blurs = Default::default();
        let prev_color = self.editor.color;
        let prev_marker_color = self.editor.marker_color;
        let prev_width = self.editor.width;
        let prev_custom = self.editor.custom;
        let mut ed = Editor::default();
        ed.canvas = Some(Region {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        });
        ed.tool = Tool::Arrow;
        ed.color = prev_color;
        ed.marker_color = prev_marker_color;
        ed.width = prev_width;
        ed.custom = prev_custom;
        self.editor = ed;
        self.copied_shape_clipboard_seq = None;
        self.shape_drag = None;
        self.crop_mode = false;
        self.crop_rect = None;
        self.crop_drag = None;
        self.crop_root = None;
        self.fit_mode = true;
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
        self.loading = false;
        self.origin_saving = false;
        self.saving = false;
        self.last_saved_at = None;
        self.pending_save = None;
        self.error = None;
        self.needs_initial_save = source_path.is_none();
        self.saved_sig = self.state_signature();
    }

    fn rebuild_base_texture(&mut self, ctx: &egui::Context) {
        if !self.has_image() {
            self.texture = None;
            return;
        }
        self.transparent = crate::album::has_alpha(&self.base_bgra);
        let img = bgra_to_color_image(&self.base_bgra, self.width, self.height);
        crate::perf::upload(ctx, self.base_bgra.len(), Default::default());
        self.nearest_filter = self.zoom >= 2.0;
        let opts = if self.nearest_filter {
            egui::TextureOptions::NEAREST
        } else {
            egui::TextureOptions::LINEAR
        };
        if let Some(tex) = &mut self.texture {
            tex.set(img, opts);
        } else {
            self.texture = Some(ctx.load_texture("studio-base", img, opts));
        }
    }

    pub fn sync_zoom_filter(&mut self, ctx: &egui::Context) {
        let want_nearest = self.zoom >= 2.0;
        if self.has_image()
            && want_nearest != self.nearest_filter
            && let Some(tex) = &mut self.texture
        {
            // egui_glow applies sampler parameters on partial updates too.
            let opts = if want_nearest {
                egui::TextureOptions::NEAREST
            } else {
                egui::TextureOptions::LINEAR
            };
            tex.set_partial(
                [0, 0],
                bgra_to_color_image(&self.base_bgra[..4], 1, 1),
                opts,
            );
            crate::perf::upload(ctx, 4, Default::default());
            self.nearest_filter = want_nearest;
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, s: &Strings) -> StudioOutcome {
        let mut out = StudioOutcome {
            notice: None,
            invalidate_album_path: None,
            refresh_album: false,
            picked_open_project: None,
            recovered_project: false,
        };
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                StudioMsg::Loaded(seq, path, res) if seq == self.generation => {
                    self.loading = false;
                    match res {
                        Ok((bgra, size)) => self.replace_image(path, bgra, size),
                        Err(e) => self.error = Some(e),
                    }
                }
                StudioMsg::ProjectLoaded {
                    generation,
                    path,
                    is_recovery,
                    result,
                } if generation == self.generation => {
                    self.loading = false;
                    match result {
                        Ok(doc) => {
                            self.apply_project_document(path, doc, is_recovery);
                            if is_recovery {
                                out.recovered_project = true;
                                out.notice = Some(s.project_recovered_notice().to_owned());
                            } else {
                                out.notice = Some(s.project_opened_notice().to_owned());
                            }
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                StudioMsg::OriginSaved(seq, res) if seq == self.generation => {
                    self.origin_saving = false;
                    self.saving = false;
                    match res {
                        Ok(path) => {
                            self.source_path = Some(path.clone());
                            self.needs_initial_save = false;
                            out.invalidate_album_path = Some(path);
                            out.refresh_album = true;
                        }
                        Err(e) => self.error = Some(e),
                    }
                    if let Some(request) = self.pending_save.take() {
                        self.start_save(request, ctx);
                    }
                }
                StudioMsg::Saved {
                    generation,
                    signature,
                    path,
                    is_copy,
                    result,
                } => {
                    let current = generation == self.generation;
                    if current {
                        self.saving = false;
                    }
                    match result {
                        Ok(()) => {
                            if current {
                                self.source_path = Some(path.clone());
                                self.needs_initial_save = false;
                                self.saved_sig = signature;
                                self.last_saved_at = Some((std::time::Instant::now(), is_copy));
                                if self.recovery_saved_sig != 0 {
                                    crate::project::clear_recovery();
                                    self.recovery_saved_sig = 0;
                                }
                            }
                            out.invalidate_album_path = Some(path);
                            out.refresh_album = true;
                            out.notice = Some(if is_copy {
                                s.saved_copy_notice().to_owned()
                            } else {
                                s.saved_notice().to_owned()
                            });
                        }
                        Err(e) if current => self.error = Some(e),
                        Err(_) => {}
                    }
                }
                StudioMsg::ProjectSaved {
                    generation,
                    signature,
                    path,
                    has_raw,
                    result,
                } => {
                    let current = generation == self.generation;
                    if current {
                        self.saving = false;
                    }
                    match result {
                        Ok(()) => {
                            if current {
                                self.project_path = Some(path);
                                self.needs_initial_save = false;
                                self.saved_sig = signature;
                                self.last_saved_at = Some((std::time::Instant::now(), false));
                                if self.recovery_saved_sig != 0 {
                                    crate::project::clear_recovery();
                                    self.recovery_saved_sig = 0;
                                }
                            }
                            out.notice = Some(if has_raw {
                                s.project_saved_raw_notice().to_owned()
                            } else {
                                s.project_saved_notice().to_owned()
                            });
                        }
                        Err(e) if current => self.error = Some(e),
                        Err(_) => {}
                    }
                }
                StudioMsg::RecoveryWritten(sig) => {
                    self.recovery_writing = false;
                    self.recovery_saved_sig = sig;
                }
                StudioMsg::PickedOpenProject(path) => {
                    self.dialog_open = false;
                    out.picked_open_project = path;
                }
                StudioMsg::PickedSaveProject {
                    generation,
                    path,
                    lang,
                } => {
                    self.dialog_open = false;
                    if generation == self.generation
                        && let Some(path) = path
                    {
                        self.save_project_to(path, lang, ctx);
                    }
                }
                StudioMsg::Copied(res) => {
                    self.pending_copies = self.pending_copies.saturating_sub(1);
                    match res {
                        Ok(()) => out.notice = Some(s.copied_notice().to_owned()),
                        Err(e) => self.error = Some(e),
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub fn can_undo(&self) -> bool {
        self.editor.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.editor.can_redo()
    }

    fn restore_crop_region(&mut self, region: Region) -> bool {
        let Some(root) = &self.crop_root else {
            return false;
        };
        let bgra = if region.x == 0
            && region.y == 0
            && region.width == root.width
            && region.height == root.height
        {
            root.bgra.clone()
        } else if let Some((cropped, [w, h])) =
            edit::crop_bgra(&root.bgra, root.width, root.height, region)
            && w == region.width
            && h == region.height
        {
            Arc::new(cropped)
        } else {
            return false;
        };
        self.base_bgra = bgra;
        self.width = region.width;
        self.height = region.height;
        true
    }

    pub fn undo(&mut self, ctx: &egui::Context) {
        self.step_history(ctx, Editor::undo, Editor::redo);
    }

    pub fn redo(&mut self, ctx: &egui::Context) {
        self.step_history(ctx, Editor::redo, Editor::undo);
    }

    fn step_history(
        &mut self,
        ctx: &egui::Context,
        step: fn(&mut Editor),
        revert: fn(&mut Editor),
    ) {
        self.shape_drag = None;
        self.editor.commit_text();
        let before = self.editor.canvas;
        step(&mut self.editor);
        if self.editor.canvas != before
            && let Some(region) = self.editor.canvas
        {
            if !self.restore_crop_region(region) {
                // Never leave shapes in coordinates belonging to another image.
                revert(&mut self.editor);
                return;
            }
            self.fit_mode = true;
            self.pan = Vec2::ZERO;
            self.rebuild_base_texture(ctx);
            self.blurs = Default::default();
        }
        self.sync_blurs(ctx);
    }

    pub fn apply_crop(&mut self, ctx: &egui::Context) -> bool {
        let Some(crop) = self.crop_rect.take() else {
            self.crop_mode = false;
            return false;
        };
        self.crop_mode = false;
        self.crop_drag = None;
        if crop.width < 4 || crop.height < 4 {
            return false;
        }
        let Some((cropped_bgra, [nw, nh])) =
            edit::crop_bgra(&self.base_bgra, self.width, self.height, crop)
        else {
            return false;
        };
        if [nw, nh] == [self.width, self.height] {
            return false;
        }
        self.editor.commit_text();
        let x = crop.x.max(0);
        let y = crop.y.max(0);
        let Some(prev) = self.editor.canvas else {
            return false;
        };
        self.editor.record_snapshot();
        let old_bgra = std::mem::replace(&mut self.base_bgra, Arc::new(cropped_bgra));
        if self.crop_root.is_none() {
            self.crop_root = Some(CropRoot {
                bgra: old_bgra,
                width: self.width,
                height: self.height,
            });
        }
        self.width = nw;
        self.height = nh;
        self.editor.canvas = Some(Region {
            x: prev.x + x,
            y: prev.y + y,
            width: nw,
            height: nh,
        });
        for shape in self.editor.shapes.iter_mut() {
            edit::translate_shape(shape, -x, -y);
        }
        self.editor.translate_copied_shape(-x, -y);
        self.editor.clear_selection();
        self.pan = Vec2::ZERO;
        self.fit_mode = true;
        self.rebuild_base_texture(ctx);
        self.blurs = Default::default();
        self.sync_blurs(ctx);
        true
    }

    pub fn snapshot(&mut self) -> Option<Snapshot> {
        let bounds = self.image_bounds()?;
        Some(Snapshot::from_editor(
            Source::Image(self.base_bgra.clone()),
            bounds,
            &mut self.editor,
        ))
    }

    pub fn copy_selected_shape(&mut self) -> bool {
        if self.editor.copy_selected() {
            self.copied_shape_clipboard_seq = Some(native::clipboard_sequence_number());
            true
        } else {
            false
        }
    }

    pub fn clear_copied_shape(&mut self) {
        self.editor.clear_copied_shape();
        self.copied_shape_clipboard_seq = None;
    }

    pub fn image_bounds(&self) -> Option<Region> {
        self.has_image().then_some(Region {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        })
    }

    pub fn paste_copied_shape(&mut self, ctx: &egui::Context) -> bool {
        if !self.has_image() || !self.editor.has_copied_shape() {
            return false;
        }
        if let Some(seq) = self.copied_shape_clipboard_seq
            && native::clipboard_sequence_number() != seq
        {
            self.clear_copied_shape();
            return false;
        }
        self.crop_mode = false;
        self.crop_rect = None;
        self.crop_drag = None;
        if self.editor.paste_copied_in(self.image_bounds()) {
            self.sync_blurs(ctx);
            true
        } else {
            false
        }
    }

    pub fn copy_to_clipboard(&mut self, copy_png: bool, lang: Lang, ctx: &egui::Context) {
        if self.pending_copies >= 2 {
            self.error = Some(Strings::new(lang).queue_full().into());
            return;
        }
        self.clear_copied_shape();
        let Some(frame) = self.snapshot() else {
            return;
        };
        self.pending_copies += 1;
        #[cfg(test)]
        {
            let _ = (frame, copy_png, lang);
            let _ = self.tx.send(StudioMsg::Copied(Ok(())));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        #[cfg(not(test))]
        {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let err_msg = Strings::new(lang).err_copy_failed().to_owned();
            native::queue_clipboard(move || {
                let frame = frame.render();
                let png = if copy_png {
                    native::encode_png(frame.bounds.width, frame.bounds.height, &frame.bgra).ok()
                } else {
                    None
                };
                let res = native::copy_to_clipboard_with_png(&frame, png).map_err(|_| err_msg);
                let _ = tx.send(StudioMsg::Copied(res));
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            });
        }
    }

    pub fn jobs(&self) -> usize {
        self.pending_copies
            + self.saving as usize
            + self.pending_save.is_some() as usize
            + self.loading as usize
    }

    pub fn save_image(
        &mut self,
        as_copy: bool,
        save_folder: Option<PathBuf>,
        lang: Lang,
        ctx: &egui::Context,
    ) {
        if self.saving && (!self.origin_saving || self.pending_save.is_some()) {
            return;
        }
        let Some(image) = self.snapshot() else {
            return;
        };
        let request = SaveRequest {
            image,
            signature: self.state_signature(),
            as_copy,
            save_folder,
            lang,
        };
        if self.origin_saving {
            self.pending_save = Some(request);
        } else {
            self.start_save(request, ctx);
        }
    }

    fn start_save(&mut self, request: SaveRequest, ctx: &egui::Context) {
        let SaveRequest {
            image,
            signature,
            as_copy,
            save_folder,
            lang,
        } = request;
        self.saving = true;
        self.error = None;
        let generation = self.generation;
        let overwrite_target = (!as_copy).then(|| self.source_path.clone()).flatten();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let s = Strings::new(lang);
            let frame = image.render();
            let encoded =
                native::encode_png_for_disk(frame.bounds.width, frame.bounds.height, &frame.bgra)
                    .map_err(|e| s.err_save_file(&e));
            match encoded {
                Ok(bytes) => {
                    if let Some(target) = overwrite_target {
                        let res =
                            native::save_png_at(&bytes, &target).map_err(|e| s.err_save_file(&e));
                        let _ = tx.send(StudioMsg::Saved {
                            generation,
                            signature,
                            path: target,
                            is_copy: false,
                            result: res,
                        });
                    } else {
                        match native::save_png(&bytes, save_folder.as_deref()) {
                            Ok(new_path) => {
                                let _ = tx.send(StudioMsg::Saved {
                                    generation,
                                    signature,
                                    path: new_path,
                                    is_copy: as_copy,
                                    result: Ok(()),
                                });
                            }
                            Err(e) => {
                                let _ = tx.send(StudioMsg::Saved {
                                    generation,
                                    signature,
                                    path: PathBuf::new(),
                                    is_copy: as_copy,
                                    result: Err(s.err_save_file(&e)),
                                });
                            }
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(StudioMsg::Saved {
                        generation,
                        signature,
                        path: PathBuf::new(),
                        is_copy: as_copy,
                        result: Err(e),
                    });
                }
            }
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    /// Recompute blur preview textures only when blur shapes actually exist and changed.
    pub fn sync_blurs(&mut self, ctx: &egui::Context) {
        if let Some(bounds) = self.image_bounds() {
            self.blurs
                .sync(ctx, bounds, &self.base_bgra, &self.editor, false);
        }
    }

    /// Restore the uncropped root canvas if the document was cropped (undoable).
    pub fn reset_crop(&mut self, ctx: &egui::Context) -> bool {
        let Some(root) = &self.crop_root else {
            return false;
        };
        let Some(prev) = self.editor.canvas else {
            return false;
        };
        if prev.x == 0 && prev.y == 0 && prev.width == root.width && prev.height == root.height {
            return false;
        }
        self.editor.commit_text();
        self.editor.record_snapshot();
        let full = Region {
            x: 0,
            y: 0,
            width: root.width,
            height: root.height,
        };
        self.base_bgra = root.bgra.clone();
        self.width = root.width;
        self.height = root.height;
        self.editor.canvas = Some(full);
        for shape in self.editor.shapes.iter_mut() {
            edit::translate_shape(shape, prev.x, prev.y);
        }
        self.editor.translate_copied_shape(prev.x, prev.y);
        self.editor.clear_selection();
        self.crop_mode = false;
        self.crop_rect = None;
        self.crop_drag = None;
        self.pan = Vec2::ZERO;
        self.fit_mode = true;
        self.rebuild_base_texture(ctx);
        self.blurs = Default::default();
        self.sync_blurs(ctx);
        true
    }

    /// Capture an immutable editable project snapshot (uncropped root + active crop + all layers).
    pub fn project_document(&mut self) -> Option<crate::project::ProjectDocument> {
        if !self.has_image() {
            return None;
        }
        self.editor.commit_text();
        self.editor.commit();
        let (root_bgra, root_size, crop) = if let Some(root) = &self.crop_root {
            let crop = self.editor.canvas.filter(|c| {
                c.x != 0 || c.y != 0 || c.width != root.width || c.height != root.height
            });
            (root.bgra.clone(), [root.width, root.height], crop)
        } else {
            (self.base_bgra.clone(), [self.width, self.height], None)
        };
        Some(crate::project::ProjectDocument {
            root_bgra,
            root_size,
            crop,
            shapes: self.editor.shapes.clone_snapshot(),
            next_number: self.editor.next_number,
            next_group_id: self.editor.next_group_id,
        })
    }

    fn apply_project_document(
        &mut self,
        project_path: Option<PathBuf>,
        doc: crate::project::ProjectDocument,
        is_recovery: bool,
    ) {
        let [root_w, root_h] = doc.root_size;
        let (base_bgra, size, canvas, crop_root) = if let Some(cr) = doc.crop
            && (cr.x != 0 || cr.y != 0 || cr.width != root_w || cr.height != root_h)
            && let Some((cropped, [cw, ch])) =
                edit::crop_bgra(&doc.root_bgra, root_w, root_h, cr)
        {
            (
                cropped,
                [cw, ch],
                Region {
                    x: cr.x,
                    y: cr.y,
                    width: cw,
                    height: ch,
                },
                Some(CropRoot {
                    bgra: doc.root_bgra,
                    width: root_w,
                    height: root_h,
                }),
            )
        } else {
            (
                Arc::unwrap_or_clone(doc.root_bgra),
                [root_w, root_h],
                Region {
                    x: 0,
                    y: 0,
                    width: root_w,
                    height: root_h,
                },
                None,
            )
        };
        // Projects are kept strictly separate from shareable PNG `source_path`.
        self.replace_image(None, base_bgra, size);
        self.project_path = project_path;
        self.crop_root = crop_root;
        self.editor.canvas = Some(canvas);
        self.editor.shapes = doc.shapes;
        self.editor.next_number = doc.next_number;
        self.editor.next_group_id = doc.next_group_id.max(1);
        self.editor.tool = Tool::Select;
        self.needs_initial_save = is_recovery || self.project_path.is_none();
        self.saved_sig = self.state_signature();
    }

    #[cfg(test)]
    pub fn load_project_document_sync(
        &mut self,
        project_path: Option<PathBuf>,
        doc: crate::project::ProjectDocument,
        is_recovery: bool,
        ctx: &egui::Context,
    ) {
        self.apply_project_document(project_path, doc, is_recovery);
        self.rebuild_base_texture(ctx);
        self.sync_blurs(ctx);
    }

    pub fn open_project_file(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.open_project_impl(path, false, ctx);
    }

    pub fn open_recovery_file(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.open_project_impl(path, true, ctx);
    }

    fn open_project_impl(&mut self, path: PathBuf, is_recovery: bool, ctx: &egui::Context) {
        self.dormant_reload = false;
        self.generation = self.generation.wrapping_add(1);
        let seq = self.generation;
        self.loading = true;
        self.origin_saving = false;
        self.saving = false;
        self.pending_save = None;
        self.error = None;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = crate::project::load_project_file(&path);
            let _ = tx.send(StudioMsg::ProjectLoaded {
                generation: seq,
                path: (!is_recovery).then_some(path),
                is_recovery,
                result,
            });
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn save_project_to(&mut self, path: PathBuf, lang: Lang, ctx: &egui::Context) {
        if self.saving {
            return;
        }
        let Some(doc) = self.project_document() else {
            return;
        };
        let path = crate::project::ensure_project_extension(path);
        let signature = self.state_signature();
        let has_raw = doc.has_hidden_raw_pixels();
        self.saving = true;
        self.error = None;
        let generation = self.generation;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let s = Strings::new(lang);
            let result =
                crate::project::save_project_file(&path, &doc).map_err(|e| s.err_save_file(&e));
            let _ = tx.send(StudioMsg::ProjectSaved {
                generation,
                signature,
                path,
                has_raw,
                result,
            });
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn pick_and_open_project(&mut self, initial_dir: Option<PathBuf>, lang: Lang, ctx: &egui::Context) {
        if self.dialog_open || self.loading {
            return;
        }
        self.dialog_open = true;
        let filter = Strings::new(lang).project_file_filter().to_owned();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let path = native::pick_open_project_path(initial_dir.as_deref(), &filter);
            let _ = tx.send(StudioMsg::PickedOpenProject(path));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn pick_and_save_project(
        &mut self,
        initial_dir: Option<PathBuf>,
        lang: Lang,
        ctx: &egui::Context,
    ) {
        if self.dialog_open || self.saving || !self.has_image() {
            return;
        }
        self.dialog_open = true;
        let generation = self.generation;
        let filter = Strings::new(lang).project_file_filter().to_owned();
        let default_name = self
            .project_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned)
            .or_else(|| {
                self.source_path
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .and_then(|n| n.to_str())
                    .map(|stem| format!("{stem}.{}", crate::project::PROJECT_EXT))
            })
            .unwrap_or_else(|| format!("XScreen_project.{}", crate::project::PROJECT_EXT));
        let start_dir = self
            .project_path
            .as_deref()
            .and_then(|p| p.parent())
            .map(PathBuf::from)
            .or(initial_dir);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let path = native::pick_save_project_path(start_dir.as_deref(), &default_name, &filter);
            let _ = tx.send(StudioMsg::PickedSaveProject {
                generation,
                path,
                lang,
            });
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn save_project_or_pick(
        &mut self,
        initial_dir: Option<PathBuf>,
        lang: Lang,
        ctx: &egui::Context,
    ) {
        if let Some(path) = self.project_path.clone() {
            self.save_project_to(path, lang, ctx);
        } else {
            self.pick_and_save_project(initial_dir, lang, ctx);
        }
    }

    /// Optional crash recovery: debounced background write when opted-in and not in privacy mode.
    pub fn tick_recovery(&mut self, enabled: bool, ctx: &egui::Context) {
        if !enabled {
            self.recovery_dirty_since = None;
            if self.recovery_saved_sig != 0 {
                crate::project::clear_recovery();
                self.recovery_saved_sig = 0;
            }
            return;
        }
        if !self.has_image() || !self.is_modified() {
            self.recovery_dirty_since = None;
            if self.recovery_saved_sig != 0 {
                crate::project::clear_recovery();
                self.recovery_saved_sig = 0;
            }
            return;
        }
        if self.loading
            || self.saving
            || self.recovery_writing
            || self.editor.text_at.is_some()
            || self.editor.draft.is_some()
            || self.shape_drag.is_some()
        {
            return;
        }
        let sig = self.state_signature();
        if sig == self.recovery_saved_sig {
            self.recovery_dirty_since = None;
            return;
        }
        let now = std::time::Instant::now();
        let debounce = std::time::Duration::from_millis(2500);
        match self.recovery_dirty_since {
            Some((prev_sig, since)) if prev_sig == sig => {
                if now.saturating_duration_since(since) < debounce {
                    ctx.request_repaint_after(debounce.saturating_sub(now.saturating_duration_since(since)));
                    return;
                }
            }
            _ => {
                self.recovery_dirty_since = Some((sig, now));
                ctx.request_repaint_after(debounce);
                return;
            }
        }
        let Some(path) = crate::project::recovery_path() else {
            return;
        };
        let Some(doc) = self.project_document() else {
            return;
        };
        self.recovery_writing = true;
        self.recovery_dirty_since = None;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let written = crate::project::save_project_file(&path, &doc).is_ok();
            let _ = tx.send(StudioMsg::RecoveryWritten(if written { sig } else { 0 }));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    /// Synchronous recovery helper for deterministic tests (never writes when `enabled == false`).
    #[cfg(test)]
    pub fn write_recovery_sync(
        &mut self,
        path: &std::path::Path,
        enabled: bool,
    ) -> std::io::Result<bool> {
        if !enabled || !self.has_image() || !self.is_modified() {
            crate::project::clear_recovery_at(path);
            return Ok(false);
        }
        let Some(doc) = self.project_document() else {
            return Ok(false);
        };
        crate::project::save_project_file(path, &doc)?;
        Ok(true)
    }
}

pub fn bgra_to_color_image(bgra: &[u8], width: u32, height: u32) -> egui::ColorImage {
    let pixels = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| Color32::from_rgba_unmultiplied(p[2], p[1], p[0], p[3]))
        .collect();
    egui::ColorImage::new([width as usize, height as usize], pixels)
}

pub fn hash_shape(shape: &Shape, hasher: &mut impl Hasher) {
    std::mem::discriminant(shape).hash(hasher);
    let hr = |c: &Rgba, h: &mut _| {
        c.r.hash(h);
        c.g.hash(h);
        c.b.hash(h);
        c.a.hash(h);
    };
    match shape {
        Shape::Arrow { a, b, color, width } | Shape::Line { a, b, color, width } => {
            a.hash(hasher);
            b.hash(hasher);
            hr(color, hasher);
            width.to_bits().hash(hasher);
        }
        Shape::Rect {
            a,
            b,
            color,
            width,
            filled,
            angle,
        }
        | Shape::Ellipse {
            a,
            b,
            color,
            width,
            filled,
            angle,
        }
        | Shape::Triangle {
            a,
            b,
            color,
            width,
            filled,
            angle,
        } => {
            a.hash(hasher);
            b.hash(hasher);
            hr(color, hasher);
            width.to_bits().hash(hasher);
            filled.hash(hasher);
            angle.to_bits().hash(hasher);
        }
        Shape::Pen {
            points,
            color,
            width,
        }
        | Shape::Marker {
            points,
            color,
            width,
        } => {
            points.hash(hasher);
            hr(color, hasher);
            width.to_bits().hash(hasher);
        }
        Shape::Text {
            at,
            text,
            color,
            size,
        } => {
            at.hash(hasher);
            text.hash(hasher);
            hr(color, hasher);
            size.to_bits().hash(hasher);
        }
        Shape::Number {
            at,
            n,
            color,
            size,
        } => {
            at.hash(hasher);
            n.hash(hasher);
            hr(color, hasher);
            size.to_bits().hash(hasher);
        }
        Shape::Blur { a, b, kind } => {
            a.hash(hasher);
            b.hash(hasher);
            kind.hash(hasher);
        }
    }
}

pub fn cursor_for_shape_handle(h: ShapeHandle) -> egui::CursorIcon {
    match h {
        ShapeHandle::Start | ShapeHandle::End => egui::CursorIcon::Crosshair,
        ShapeHandle::TopLeft | ShapeHandle::BottomRight => egui::CursorIcon::ResizeNwSe,
        ShapeHandle::TopRight | ShapeHandle::BottomLeft => egui::CursorIcon::ResizeNeSw,
        ShapeHandle::Top | ShapeHandle::Bottom => egui::CursorIcon::ResizeVertical,
        ShapeHandle::Left | ShapeHandle::Right => egui::CursorIcon::ResizeHorizontal,
        ShapeHandle::Rotate => egui::CursorIcon::Grab,
    }
}

/// Draw dashed crop selection frame and 8 axis-aligned resize handles (no rotate handle).
pub fn paint_crop_selection(
    painter: &egui::Painter,
    cr: Region,
    hovered_handle: Option<ShapeHandle>,
    accent: Color32,
    map_pt: impl Fn((i32, i32)) -> Pos2,
) {
    let min = map_pt((cr.x, cr.y));
    let max = map_pt((cr.x + cr.width as i32, cr.y + cr.height as i32));
    paint_dashed_rect(painter, Rect::from_min_max(min, max), accent);
    for (kind, pt) in edit::rect_eight_handles(cr) {
        paint_circle_handle(painter, map_pt(pt), hovered_handle == Some(kind), accent);
    }
}

fn paint_circle_handle(painter: &egui::Painter, pos: Pos2, hot: bool, accent: Color32) {
    let radius = if hot { 5.0 } else { 4.0 };
    painter.circle_filled(pos, radius + 1.2, Color32::from_black_alpha(150));
    painter.circle_filled(pos, radius, Color32::WHITE);
    painter.circle_stroke(
        pos,
        radius,
        Stroke::new(
            if hot { 1.8_f32 } else { 1.2_f32 },
            if hot {
                accent
            } else {
                Color32::from_rgb(20, 24, 30)
            },
        ),
    );
}

fn paint_rotate_handle(
    painter: &egui::Painter,
    top_pos: Pos2,
    rot_pos: Pos2,
    hot: bool,
    active_angle: Option<f32>,
    accent: Color32,
) {
    // Stem connecting Top-Center handle to Rotate knob
    painter.line_segment(
        [top_pos, rot_pos],
        Stroke::new(2.2_f32, Color32::from_black_alpha(145)),
    );
    painter.line_segment([top_pos, rot_pos], Stroke::new(1.2_f32, Color32::WHITE));

    let radius = if hot || active_angle.is_some() { 9.5 } else { 8.5 };
    painter.circle_filled(rot_pos, radius + 1.5, Color32::from_black_alpha(150));
    let fill = if hot || active_angle.is_some() {
        accent
    } else {
        Color32::WHITE
    };
    let ink = if hot || active_angle.is_some() {
        Color32::WHITE
    } else {
        Color32::from_rgb(24, 28, 36)
    };
    painter.circle_filled(rot_pos, radius, fill);
    painter.circle_stroke(
        rot_pos,
        radius,
        Stroke::new(
            1.3_f32,
            if hot || active_angle.is_some() {
                Color32::WHITE
            } else {
                Color32::from_rgb(20, 24, 30)
            },
        ),
    );

    // Crisp circular rotation arrow inside knob
    let arc_r = 4.2_f32;
    let start_a = -0.35_f32;
    let end_a = std::f32::consts::TAU * 0.72;
    let pts: Vec<Pos2> = (0..=14)
        .map(|i| {
            let a = start_a + (end_a - start_a) * (i as f32 / 14.0);
            rot_pos + egui::vec2(a.cos() * arc_r, a.sin() * arc_r)
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(1.4_f32, ink)));
    let tip = rot_pos + egui::vec2(start_a.cos() * arc_r, start_a.sin() * arc_r);
    let head1 = tip + egui::vec2(-2.9, -0.5);
    let head2 = tip + egui::vec2(0.4, -2.9);
    painter.line_segment([tip, head1], Stroke::new(1.4_f32, ink));
    painter.line_segment([tip, head2], Stroke::new(1.4_f32, ink));

    // Live angle badge while actively rotating
    if let Some(angle) = active_angle {
        let deg = angle.to_degrees().round() as i32;
        let label = format!("{deg}°");
        let galley = painter.layout_no_wrap(
            label,
            egui::FontId::monospace(11.0),
            Color32::WHITE,
        );
        let badge_sz = galley.size() + egui::vec2(10.0, 5.0);
        let badge_center = rot_pos + egui::vec2(0.0, -(radius + 14.0));
        let badge_rect = Rect::from_center_size(badge_center, badge_sz);
        painter.rect_filled(badge_rect, 4.0, Color32::from_rgba_unmultiplied(20, 22, 28, 232));
        painter.rect_stroke(
            badge_rect,
            4.0,
            Stroke::new(1.0_f32, accent),
            egui::StrokeKind::Inside,
        );
        painter.galley(
            badge_rect.center() - galley.size() * 0.5,
            galley,
            Color32::WHITE,
        );
    }
}

/// Draw ShareX/Word-style dashed selection frame, crisp circular resize handles, and Rotate button.
#[cfg(test)]
pub fn paint_shape_selection(
    painter: &egui::Painter,
    shape: &Shape,
    hovered_handle: Option<ShapeHandle>,
    accent: Color32,
    text_layout: edit::TextLayout<'_>,
    map_pt: impl Fn((i32, i32)) -> Pos2,
) {
    paint_shape_selection_ext(
        painter,
        shape,
        hovered_handle,
        None,
        accent,
        text_layout,
        map_pt,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn paint_shape_selection_ext(
    painter: &egui::Painter,
    shape: &Shape,
    hovered_handle: Option<ShapeHandle>,
    rotating_angle: Option<f32>,
    accent: Color32,
    text_layout: edit::TextLayout<'_>,
    map_pt: impl Fn((i32, i32)) -> Pos2,
) {
    // Draw dashed bounding box for non-line shapes, or subtle shaft highlight for Line/Arrow.
    match shape {
        Shape::Line { a, b, .. } | Shape::Arrow { a, b, .. } => {
            let pa = map_pt(*a);
            let pb = map_pt(*b);
            paint_dashed_segment(
                painter,
                pa,
                pb,
                5.0,
                4.0,
                Stroke::new(1.0_f32, Color32::from_white_alpha(210)),
            );
        }
        Shape::Rect { a, b, angle, .. }
        | Shape::Ellipse { a, b, angle, .. }
        | Shape::Triangle { a, b, angle, .. } => {
            if angle.abs() < 1e-4 {
                let r = edit::norm_rect(*a, *b);
                let min = map_pt((r.x, r.y)) - Vec2::splat(2.0);
                let max =
                    map_pt((r.x + r.width as i32, r.y + r.height as i32)) + Vec2::splat(2.0);
                paint_dashed_rect(painter, Rect::from_min_max(min, max), accent);
            } else {
                let r = edit::norm_rect(*a, *b);
                let pad_img = 2.0 / text_layout.px_to_ui.max(0.05);
                let l = r.x as f32 - pad_img;
                let t = r.y as f32 - pad_img;
                let rr = (r.x + r.width as i32) as f32 + pad_img;
                let bb = (r.y + r.height as i32) as f32 + pad_img;
                let c = (
                    r.x as f32 + r.width as f32 * 0.5,
                    r.y as f32 + r.height as f32 * 0.5,
                );
                let p0 = map_pt((0, 0));
                let p1 = map_pt((1000, 1000));
                let sx = (p1.x - p0.x) / 1000.0;
                let sy = (p1.y - p0.y) / 1000.0;
                let map_f = |pt: (f32, f32)| Pos2::new(p0.x + pt.0 * sx, p0.y + pt.1 * sy);
                let corners = [
                    map_f(edit::rotate_pt((l, t), c, *angle)),
                    map_f(edit::rotate_pt((rr, t), c, *angle)),
                    map_f(edit::rotate_pt((rr, bb), c, *angle)),
                    map_f(edit::rotate_pt((l, bb), c, *angle)),
                ];
                paint_dashed_quad(painter, corners, accent);
            }
        }
        _ => {
            if let Some(r) = edit::shape_bounds(shape, text_layout) {
                // Text bounds already include padding. Put the frame on the handles.
                let extra = if matches!(shape, Shape::Text { .. }) {
                    0.0
                } else {
                    2.0
                };
                let min = map_pt((r.x, r.y)) - Vec2::splat(extra);
                let max =
                    map_pt((r.x + r.width as i32, r.y + r.height as i32)) + Vec2::splat(extra);
                let rect = Rect::from_min_max(min, max);
                paint_dashed_rect(painter, rect, accent);
            }
        }
    }

    // Draw Rotate handle + stem first (if present), then resize handles on top
    let handles = edit::shape_handles(shape, text_layout);
    let top_pos = handles
        .iter()
        .find(|(k, _)| *k == ShapeHandle::Top)
        .map(|(_, pt)| map_pt(*pt));
    if let (Some(top), Some((_, rot_pt))) = (
        top_pos,
        handles.iter().find(|(k, _)| *k == ShapeHandle::Rotate),
    ) {
        paint_rotate_handle(
            painter,
            top,
            map_pt(*rot_pt),
            hovered_handle == Some(ShapeHandle::Rotate),
            rotating_angle,
            accent,
        );
    }

    for (kind, pt) in handles {
        if kind == ShapeHandle::Rotate {
            continue;
        }
        paint_circle_handle(painter, map_pt(pt), hovered_handle == Some(kind), accent);
    }
}

fn paint_lock_badge(painter: &egui::Painter, anchor: Pos2) {
    let badge = Rect::from_center_size(anchor, Vec2::splat(16.0));
    let amber = Color32::from_rgb(245, 158, 11);
    painter.rect_filled(badge, 4.0, Color32::from_rgba_unmultiplied(24, 24, 28, 225));
    painter.rect_stroke(badge, 4.0, Stroke::new(1.0_f32, amber), egui::StrokeKind::Inside);
    let c = badge.center();
    // Padlock body
    let body = Rect::from_center_size(c + egui::vec2(0.0, 2.0), egui::vec2(7.0, 5.2));
    painter.rect_filled(body, 1.2, amber);
    // Shackle arch
    let arch = [
        c + egui::vec2(-2.2, -0.5),
        c + egui::vec2(-2.2, -3.0),
        c + egui::vec2(-1.0, -4.2),
        c + egui::vec2(1.0, -4.2),
        c + egui::vec2(2.2, -3.0),
        c + egui::vec2(2.2, -0.5),
    ];
    painter.add(egui::Shape::line(arch.to_vec(), Stroke::new(1.3_f32, amber)));
}

#[allow(clippy::too_many_arguments)]
pub fn paint_editor_selection(
    painter: &egui::Painter,
    editor: &Editor,
    hovered_handle: Option<ShapeHandle>,
    rotating_angle: Option<f32>,
    accent: Color32,
    text_layout: edit::TextLayout<'_>,
    map_pt: impl Fn((i32, i32)) -> Pos2,
) {
    let sel = editor.selected_indices();
    if sel.is_empty() {
        return;
    }
    let locked_color = Color32::from_rgb(245, 158, 11);
    if sel.len() == 1 {
        let idx = sel[0];
        let Some(shape) = editor.shapes.get(idx) else {
            return;
        };
        if editor.is_locked(idx) {
            if let Some(r) = edit::shape_bounds(shape, text_layout) {
                let min = map_pt((r.x, r.y)) - Vec2::splat(2.0);
                let max =
                    map_pt((r.x + r.width as i32, r.y + r.height as i32)) + Vec2::splat(2.0);
                let rect = Rect::from_min_max(min, max);
                paint_dashed_rect(painter, rect, locked_color);
                paint_lock_badge(painter, rect.right_top() + egui::vec2(-2.0, 2.0));
            }
        } else {
            paint_shape_selection_ext(
                painter,
                shape,
                hovered_handle,
                rotating_angle,
                accent,
                text_layout,
                map_pt,
            );
        }
        return;
    }

    // Multi-selection: draw subtle individual outlines + outer dashed bounding box.
    let mut union: Option<Rect> = None;
    let mut any_locked = false;
    for &idx in &sel {
        let Some(shape) = editor.shapes.get(idx) else {
            continue;
        };
        let Some(r) = edit::shape_bounds(shape, text_layout) else {
            continue;
        };
        let min = map_pt((r.x, r.y)) - Vec2::splat(1.5);
        let max = map_pt((r.x + r.width as i32, r.y + r.height as i32)) + Vec2::splat(1.5);
        let rect = Rect::from_min_max(min, max);
        let locked = editor.is_locked(idx);
        any_locked |= locked;
        let col = if locked { locked_color } else { accent };
        painter.rect_stroke(
            rect,
            1.5,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 170),
            ),
            egui::StrokeKind::Outside,
        );
        if locked {
            paint_lock_badge(painter, rect.right_top() + egui::vec2(-2.0, 2.0));
        }
        union = Some(match union {
            Some(u) => u.union(rect),
            None => rect,
        });
    }
    if let Some(outer) = union {
        let outer = outer.expand(3.0);
        paint_dashed_rect(
            painter,
            outer,
            if any_locked { locked_color } else { accent },
        );
    }
}

pub fn paint_dashed_quad(painter: &egui::Painter, corners: [Pos2; 4], accent: Color32) {
    let dash = 5.0;
    let gap = 4.0;
    let shadow_stroke = Stroke::new(2.0_f32, Color32::from_black_alpha(120));
    let stroke = Stroke::new(1.2_f32, Color32::WHITE);
    let accent_stroke = Stroke::new(1.2_f32, accent);
    for i in 0..4 {
        let a = corners[i];
        let b = corners[(i + 1) % 4];
        painter.line_segment([a, b], shadow_stroke);
        paint_dashed_segment(painter, a, b, dash, gap, stroke);
        paint_dashed_segment_offset(painter, a, b, dash, gap, dash, accent_stroke);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LiveTextHitAreas {
    pub frame: Rect,
    pub handle: Rect,
}

impl LiveTextHitAreas {
    pub fn contains(self, pos: Pos2) -> bool {
        self.frame.contains(pos) || self.handle.contains(pos)
    }
}

pub struct LiveTextOutput {
    pub response: egui::Response,
    pub hit_areas: LiveTextHitAreas,
    pub drag_delta_px: (i32, i32),
    pub dragging: bool,
}

impl LiveTextOutput {
    /// Keep keyboard focus on the live text box without clobbering `TextEdit`'s
    /// `EventFilter` (calling `request_focus()` unconditionally every frame resets
    /// `FocusWidget.filter` in egui and lets arrow keys move focus away to buttons).
    pub fn ensure_focus(&self, ctx: &egui::Context, active: bool) {
        if active
            && !self.dragging
            && !self.response.has_focus()
            && !egui::Popup::is_any_open(ctx)
            && ctx.dragged_id().is_none()
        {
            self.response.request_focus();
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct LiveTextDrag {
    source: egui::Id,
    anchor_pointer: Pos2,
    applied_px: (i32, i32),
    activated: bool,
}

fn paint_move_handle_pill(
    painter: &egui::Painter,
    rect: Rect,
    above: bool,
    hot: bool,
    accent: Color32,
) {
    let radius = if above {
        CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        }
    } else {
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 3,
            se: 3,
        }
    };
    let fill = if hot {
        accent
    } else {
        Color32::from_rgba_unmultiplied(24, 27, 33, 226)
    };
    let border = if hot { Color32::WHITE } else { accent };
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );

    // Crisp 4-way move arrow icon centered inside the handle pill
    let c = rect.center();
    let arm = 4.2_f32;
    let barb = 1.9_f32;
    let stroke = Stroke::new(1.3_f32, Color32::WHITE);
    let left = Pos2::new(c.x - arm, c.y);
    let right = Pos2::new(c.x + arm, c.y);
    let top = Pos2::new(c.x, c.y - arm);
    let bottom = Pos2::new(c.x, c.y + arm);
    painter.line_segment([left, right], stroke);
    painter.line_segment([top, bottom], stroke);
    painter.line_segment([left, Pos2::new(left.x + barb, left.y - barb)], stroke);
    painter.line_segment([left, Pos2::new(left.x + barb, left.y + barb)], stroke);
    painter.line_segment([right, Pos2::new(right.x - barb, right.y - barb)], stroke);
    painter.line_segment([right, Pos2::new(right.x - barb, right.y + barb)], stroke);
    painter.line_segment([top, Pos2::new(top.x - barb, top.y + barb)], stroke);
    painter.line_segment([top, Pos2::new(top.x + barb, top.y + barb)], stroke);
    painter.line_segment([bottom, Pos2::new(bottom.x - barb, bottom.y - barb)], stroke);
    painter.line_segment([bottom, Pos2::new(bottom.x + barb, bottom.y - barb)], stroke);
}

/// Shared in-place editor for capture and studio. Keep the text origin fixed:
/// Area's screen constraints and TextEdit's default horizontal scrolling would
/// otherwise move the input or trap it at its previous frame's width.
#[allow(clippy::too_many_arguments)]
pub fn live_text_input(
    ctx: &egui::Context,
    id: egui::Id,
    origin: Pos2,
    clip_rect: Rect,
    px_to_ui: f32,
    text: &mut String,
    font_size: f32,
    ink: Color32,
    accent: Color32,
    placeholder: &str,
) -> LiveTextOutput {
    let font = egui::FontId::proportional(font_size.max(1.0));
    let width = ctx.fonts_mut(|fonts| {
        let content = if text.is_empty() {
            placeholder
        } else {
            text.as_str()
        };
        (fonts
            .layout_no_wrap(content.to_owned(), font.clone(), ink)
            .size()
            .x
            + 12.0)
            .max(80.0)
    });
    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap_width: f32| {
        let layout_job = egui::text::LayoutJob::simple(
            buf.as_str().to_owned(),
            font.clone(),
            ink,
            f32::INFINITY,
        );
        ui.fonts_mut(|f| f.layout_job(layout_job))
    };

    let input_id = id.with("input");
    let input_has_focus = ctx.memory(|m| m.has_focus(input_id));
    if input_has_focus {
        // Prevent Tab from jumping keyboard focus out to toolbar buttons while typing.
        ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Tab);
            i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab);
        });
    }
    let incoming_newline = input_has_focus
        && ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.ctrl
                )
            })
        });
    let desired_rows = text.split('\n').count().max(1) + usize::from(incoming_newline);

    let drag_state_id = id.with("move_drag");
    let prev_drag = ctx.data_mut(|d| d.get_temp::<LiveTextDrag>(drag_state_id));

    let (response, frame_rect, border_outer, border_hovered, border_drag_resp) =
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .movable(false)
            .fixed_pos(origin)
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(clip_rect);
                ui.set_width(width);
                ui.spacing_mut().interact_size.y = 0.0;
                let output = egui::TextEdit::multiline(text)
                    .id(input_id)
                    .hint_text(placeholder)
                    .font(font.clone())
                    .text_color(ink)
                    .background_color(Color32::TRANSPARENT)
                    .frame(false)
                    .margin(egui::Margin::ZERO)
                    .clip_text(false)
                    .desired_rows(desired_rows)
                    .desired_width(width)
                    .return_key(egui::KeyboardShortcut::new(
                        egui::Modifiers::NONE,
                        egui::Key::Enter,
                    ))
                    .layouter(&mut layouter)
                    .show(ui);
                let mut response = output.response;
                let allocated_size = response.rect.size();
                // Text events are applied inside TextEdit::show, after the initial
                // allocation. Include that new galley in the frame in this frame too.
                response.rect.max.x = response
                    .rect
                    .min
                    .x
                    + response.rect.width().max(output.galley.size().x + 12.0);
                response.rect.max.y = response
                    .rect
                    .min
                    .y
                    + response.rect.height().max(output.galley.size().y);
                if response.changed()
                    || output.galley.size().y > allocated_size.y + 0.5
                    || output.galley.size().x > allocated_size.x + 0.5
                {
                    ctx.request_repaint();
                }

                let text_rect = response.rect;
                let frame_rect = text_rect.expand2(egui::vec2(4.0, 2.0));
                let border_outer = frame_rect.expand(6.0);
                let strips = [
                    (
                        "border_top",
                        Rect::from_min_max(
                            border_outer.min,
                            Pos2::new(border_outer.max.x, text_rect.min.y),
                        ),
                    ),
                    (
                        "border_bottom",
                        Rect::from_min_max(
                            Pos2::new(border_outer.min.x, text_rect.max.y),
                            border_outer.max,
                        ),
                    ),
                    (
                        "border_left",
                        Rect::from_min_max(
                            Pos2::new(border_outer.min.x, text_rect.min.y),
                            Pos2::new(text_rect.min.x, text_rect.max.y),
                        ),
                    ),
                    (
                        "border_right",
                        Rect::from_min_max(
                            Pos2::new(text_rect.max.x, text_rect.min.y),
                            Pos2::new(border_outer.max.x, text_rect.max.y),
                        ),
                    ),
                ];

                let mut border_hovered = false;
                let mut border_drag_resp: Option<egui::Response> = None;
                for (name, strip_rect) in strips {
                    let strip_resp =
                        ui.interact(strip_rect, id.with(name), egui::Sense::drag());
                    if strip_resp.hovered() {
                        border_hovered = true;
                    }
                    if border_drag_resp.is_none()
                        && (strip_resp.drag_started_by(egui::PointerButton::Primary)
                            || strip_resp.dragged_by(egui::PointerButton::Primary))
                    {
                        border_drag_resp = Some(strip_resp);
                    }
                }

                ui.expand_to_include_rect(border_outer);
                paint_dashed_rect(ui.painter(), frame_rect, accent);
                (
                    response,
                    frame_rect,
                    border_outer,
                    border_hovered,
                    border_drag_resp,
                )
            })
            .inner;

    // Compact move handle docked to the dashed frame (flips below if near top clip edge).
    let handle_size = egui::vec2(26.0, 16.0);
    let above = frame_rect.min.y - handle_size.y >= clip_rect.min.y + 2.0;
    let handle_rect = if above {
        Rect::from_min_size(
            Pos2::new(frame_rect.min.x, frame_rect.min.y - handle_size.y),
            handle_size,
        )
    } else {
        Rect::from_min_size(Pos2::new(frame_rect.min.x, frame_rect.max.y), handle_size)
    };

    let handle_resp = egui::Area::new(id.with("move_handle"))
        .order(egui::Order::Foreground)
        .movable(false)
        .fixed_pos(handle_rect.min)
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_clip_rect(clip_rect);
            let (rect, resp) = ui.allocate_exact_size(handle_size, egui::Sense::drag());
            let hot = resp.hovered()
                || resp.dragged_by(egui::PointerButton::Primary)
                || border_hovered
                || prev_drag.is_some_and(|d| d.activated);
            paint_move_handle_pill(ui.painter(), rect, above, hot, accent);
            resp
        })
        .inner;

    // Resolve drag source: move handle > border strips > empty-box interior (3px threshold).
    let active_source = if handle_resp.drag_started_by(egui::PointerButton::Primary)
        || handle_resp.dragged_by(egui::PointerButton::Primary)
    {
        Some((&handle_resp, true))
    } else if let Some(ref b_resp) = border_drag_resp {
        Some((b_resp, true))
    } else if (text.is_empty() || prev_drag.is_some_and(|d| d.source == response.id && d.activated))
        && (response.drag_started_by(egui::PointerButton::Primary)
            || response.dragged_by(egui::PointerButton::Primary))
    {
        Some((&response, false))
    } else {
        None
    };

    let mut drag_delta_px = (0, 0);
    let mut dragging = false;

    if let Some((drag_resp, immediate)) = active_source {
        if let Some(cur_pos) = ctx.pointer_interact_pos() {
            let mut state = match prev_drag {
                Some(s)
                    if s.source == drag_resp.id
                        && !drag_resp.drag_started_by(egui::PointerButton::Primary) =>
                {
                    s
                }
                _ => LiveTextDrag {
                    source: drag_resp.id,
                    anchor_pointer: ctx
                        .input(|i| i.pointer.press_origin())
                        .unwrap_or(cur_pos),
                    applied_px: (0, 0),
                    activated: immediate,
                },
            };
            let total_ui = cur_pos - state.anchor_pointer;
            if !state.activated && total_ui.length() >= 3.0 {
                state.activated = true;
            }
            if state.activated {
                let scale = px_to_ui.max(1e-4);
                let target_px = (
                    (total_ui.x / scale).round() as i32,
                    (total_ui.y / scale).round() as i32,
                );
                drag_delta_px = (
                    target_px.0 - state.applied_px.0,
                    target_px.1 - state.applied_px.1,
                );
                state.applied_px = target_px;
                dragging = true;
            }
            ctx.data_mut(|d| d.insert_temp(drag_state_id, state));
        }
    } else if prev_drag.is_some() {
        ctx.data_mut(|d| d.remove::<LiveTextDrag>(drag_state_id));
    }

    if dragging || handle_resp.hovered() || border_hovered {
        ctx.set_cursor_icon(egui::CursorIcon::Move);
    }

    LiveTextOutput {
        response,
        hit_areas: LiveTextHitAreas {
            frame: border_outer,
            handle: handle_rect,
        },
        drag_delta_px,
        dragging,
    }
}

pub fn paint_dashed_rect(painter: &egui::Painter, rect: Rect, accent: Color32) {
    painter.rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, Color32::from_black_alpha(140)),
        egui::StrokeKind::Outside,
    );
    let dash = 5.0;
    let gap = 4.0;
    let stroke = Stroke::new(1.2_f32, Color32::WHITE);
    let accent_stroke = Stroke::new(1.2_f32, accent);
    let corners = [
        (rect.left_top(), rect.right_top()),
        (rect.right_top(), rect.right_bottom()),
        (rect.right_bottom(), rect.left_bottom()),
        (rect.left_bottom(), rect.left_top()),
    ];
    for (a, b) in corners {
        paint_dashed_segment(painter, a, b, dash, gap, stroke);
        paint_dashed_segment_offset(painter, a, b, dash, gap, dash, accent_stroke);
    }
}

fn paint_dashed_segment(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    dash: f32,
    gap: f32,
    stroke: Stroke,
) {
    paint_dashed_segment_offset(painter, a, b, dash, gap, 0.0, stroke);
}

fn paint_dashed_segment_offset(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    dash: f32,
    gap: f32,
    offset: f32,
    stroke: Stroke,
) {
    let delta = b - a;
    let len = delta.length();
    if len < 1.0 {
        return;
    }
    let dir = delta / len;
    let mut t = offset;
    let step = (dash + gap).max(2.0);
    while t < len {
        let end = (t + dash).min(len);
        if end > t {
            painter.line_segment([a + dir * t, a + dir * end], stroke);
        }
        t += step;
    }
}

// Exponential steps compose, so splitting one wheel delta into many touchpad
// events preserves both zoom and the cursor anchor.
pub fn wheel_zoom(zoom: f32, points: f32, min: f32, max: f32) -> f32 {
    (zoom * 1.1_f32.powf(points / 120.0)).clamp(min, max)
}

pub fn paint_checkerboard(painter: &egui::Painter, rect: Rect, light: bool) {
    let (base, alt) = if light {
        (
            Color32::from_rgb(238, 240, 243),
            Color32::from_rgb(222, 226, 231),
        )
    } else {
        (Color32::from_rgb(30, 31, 35), Color32::from_rgb(38, 40, 45))
    };
    let ctx = painter.ctx();
    let id = egui::Id::new(("alpha-checker", light));
    let tex = ctx
        .data(|d| d.get_temp::<egui::TextureHandle>(id))
        .unwrap_or_else(|| {
            let tex = ctx.load_texture(
                "alpha-checker",
                egui::ColorImage::new([2, 2], vec![base, alt, alt, base]),
                egui::TextureOptions::NEAREST_REPEAT,
            );
            ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
            tex
        });
    painter.image(
        tex.id(),
        rect,
        Rect::from_min_size(Pos2::ZERO, rect.size() / 24.0),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_is_event_rate_independent_and_filter_changes_upload_one_pixel() {
        for z in [0.05, 0.07, 0.1, 1.0, 2.1, 8.0] {
            let small = (0..120).fold(z, |v, _| wheel_zoom(v, -1.0, 0.05, 8.0));
            let large = wheel_zoom(z, -120.0, 0.05, 8.0);
            assert!(large <= z && (small - large).abs() < 0.0001);
        }
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        studio.load_raw_bgra(None, vec![255; 64 * 64 * 4], [64, 64], &ctx);
        assert!(!studio.transparent);
        let _ = ctx.tex_manager().write().take_delta();
        for zoom in [2.1, 1.9, 2.0, 1.99] {
            studio.zoom = zoom;
            studio.sync_zoom_filter(&ctx);
            let delta = ctx.tex_manager().write().take_delta();
            assert_eq!(delta.set.len(), 1);
            assert_eq!(delta.set[0].1.image.size(), [1, 1]);
            assert_eq!(delta.set[0].1.pos, Some([0, 0]));
            assert_eq!(
                delta.set[0].1.options == egui::TextureOptions::NEAREST,
                zoom >= 2.0
            );
        }
    }

    #[test]
    fn saved_signature_survives_undo_and_read_only_hover() {
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        studio.load_raw_bgra(None, vec![255; 64 * 64 * 4], [64, 64], &ctx);
        studio.editor.push(Shape::Pen {
            points: Arc::new((0..10000).map(|x| (x, 4)).collect()),
            color: Rgba::rgb(1, 2, 3),
            width: 2.0,
        });
        studio.saved_sig = studio.state_signature();
        studio.needs_initial_save = false;
        let old = studio.editor.shapes.clone();
        for y in 15..64 {
            assert!(!studio.is_modified());
            assert!(
                studio
                    .editor
                    .shapes
                    .hit(
                        (22, y),
                        4.0,
                        edit::TextLayout {
                            ctx: &ctx,
                            px_to_ui: 1.0
                        }
                    )
                    .is_none()
            );
            assert!(std::ptr::eq(
                old.analysis(),
                studio.editor.shapes.analysis()
            ));
        }
        studio.editor.place_number((30, 40));
        assert!(studio.is_modified());
        studio.editor.undo();
        assert!(!studio.is_modified());
        studio.editor.redo();
        assert!(studio.is_modified());
    }

    fn text_input_frame(
        ctx: &egui::Context,
        origin: Pos2,
        text: &mut String,
        font_size: f32,
        events: Vec<egui::Event>,
    ) -> (Rect, egui::FullOutput) {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut rect = Rect::NOTHING;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                let out = live_text_input(
                    ctx,
                    egui::Id::new("test_text"),
                    origin,
                    screen,
                    1.0,
                    text,
                    font_size,
                    Color32::WHITE,
                    Color32::LIGHT_BLUE,
                    "Text",
                );
                rect = out.response.rect;
                out.ensure_focus(ctx, true);
            },
        );
        (rect, output)
    }

    #[test]
    fn live_text_stays_at_click_and_grows_with_typing_and_font_size() {
        for scale in [0.5, 1.0, 2.0] {
            let ctx = egui::Context::default();
            crate::app::install_fonts(&ctx);
            let origin = egui::pos2(240.0, 180.0);
            let mut text = String::new();
            for _ in 0..2 {
                text_input_frame(&ctx, origin, &mut text, 24.0 * scale, vec![]);
            }
            let (empty, _) = text_input_frame(&ctx, origin, &mut text, 24.0 * scale, vec![]);
            let (typed, output) = text_input_frame(
                &ctx,
                origin,
                &mut text,
                24.0 * scale,
                vec![egui::Event::Text(
                    "Türkçe metin yazdıkça kutu genişlemeli".into(),
                )],
            );
            assert_eq!(typed.min, origin);
            assert!(typed.width() > empty.width());
            let text_width = ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    text.clone(),
                    egui::FontId::proportional(24.0 * scale),
                    Color32::WHITE,
                )
                .size()
                .x
            });
            assert!(
                typed.width() >= text_width,
                "input must not scroll inside old width"
            );
            assert!(
                output
                    .shapes
                    .iter()
                    .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
                    .count()
                    > 8,
                "editing box must have dashed edges"
            );
            let (larger, _) = text_input_frame(&ctx, origin, &mut text, 72.0 * scale, vec![]);
            assert_eq!(larger.min, origin);
            assert!(larger.width() > typed.width() * 2.0);
            assert!(larger.height() > typed.height() * 2.0);
        }
    }

    #[test]
    fn live_text_near_screen_edge_does_not_relocate_or_cap_box_width() {
        let ctx = egui::Context::default();
        crate::app::install_fonts(&ctx);
        let origin = egui::pos2(780.0, 580.0);
        let mut text = "Long annotation near screen edge".to_owned();
        for size in [24.0, 48.0, 96.0] {
            for _ in 0..2 {
                let (rect, _) = text_input_frame(&ctx, origin, &mut text, size, vec![]);
                assert_eq!(rect.min, origin, "screen bounds must not move text anchor");
                assert!(rect.width() > 80.0, "screen edge must not cap text box");
            }
        }
    }

    #[test]
    fn new_text_opens_with_left_middle_at_click_and_tracks_font_resize() {
        for px_to_ui in [0.5_f32, 1.0, 2.0] {
            let ctx = egui::Context::default();
            crate::app::install_fonts(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            let click = (240, 180);
            let click_ui = egui::pos2(click.0 as f32 * px_to_ui, click.1 as f32 * px_to_ui);
            let mut editor = Editor::default();
            let layout = edit::TextLayout {
                ctx: &ctx,
                px_to_ui,
            };

            editor.begin_text_centered(click, layout);
            let at = editor.text_at.expect("text_at set");
            let origin = egui::pos2(at.0 as f32 * px_to_ui, at.1 as f32 * px_to_ui);
            let font_sz = editor.text_size() * px_to_ui;
            let (empty_rect, _) = text_input_frame(&ctx, origin, &mut editor.text, font_sz, vec![]);
            assert!((empty_rect.left() - click_ui.x).abs() < 0.01);
            assert!(
                (empty_rect.center().y - click_ui.y).abs() <= px_to_ui.max(1.0),
                "empty box center {} != click y {} (px_to_ui={px_to_ui})",
                empty_rect.center().y,
                click_ui.y
            );

            // Resize font while typing -> vertical center stays on click point
            editor.text = "Merhaba dünya".into();
            editor.set_width(14.0); // 70px text
            editor.sync_text_origin(layout);
            let resized_at = editor.text_at.expect("text_at after resize");
            let resized_origin = egui::pos2(
                resized_at.0 as f32 * px_to_ui,
                resized_at.1 as f32 * px_to_ui,
            );
            let resized_font_sz = editor.text_size() * px_to_ui;
            let (resized_rect, _) = text_input_frame(
                &ctx,
                resized_origin,
                &mut editor.text,
                resized_font_sz,
                vec![],
            );
            assert!((resized_rect.left() - click_ui.x).abs() < 0.01);
            assert!(
                (resized_rect.center().y - click_ui.y).abs() <= px_to_ui.max(1.0),
                "resized box center {} != click y {} (px_to_ui={px_to_ui})",
                resized_rect.center().y,
                click_ui.y
            );

            // Commit preserves exact top-left without vertical jump, and re-editing preserves it too
            editor.commit_text();
            assert_eq!(editor.shapes.len(), 1);
            let Shape::Text { at: committed_at, .. } = editor.shapes[0] else {
                panic!("expected committed text");
            };
            assert_eq!(committed_at, resized_at);

            editor.begin_edit_existing_text(0);
            editor.sync_text_origin(layout);
            assert_eq!(editor.text_at, Some(committed_at));
        }
    }

    #[test]
    fn live_text_enter_inserts_newline_and_grows_vertically() {
        let ctx = egui::Context::default();
        crate::app::install_fonts(&ctx);
        let origin = egui::pos2(120.0, 120.0);
        let mut text = String::new();
        for _ in 0..2 {
            text_input_frame(&ctx, origin, &mut text, 24.0, vec![]);
        }
        let (one_line, _) = text_input_frame(
            &ctx,
            origin,
            &mut text,
            24.0,
            vec![egui::Event::Text("First".into())],
        );
        let (two_lines, _) = text_input_frame(
            &ctx,
            origin,
            &mut text,
            24.0,
            vec![
                egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::Text("Second".into()),
            ],
        );
        assert_eq!(text, "First\nSecond");
        assert_eq!(two_lines.min, origin);
        assert!(
            two_lines.height() > one_line.height() * 1.5,
            "multiline box height {} should grow beyond single line {}",
            two_lines.height(),
            one_line.height()
        );
    }

    fn run_live_text_editor_frame(
        ctx: &egui::Context,
        editor: &mut Editor,
        px_to_ui: f32,
        events: Vec<egui::Event>,
    ) -> (Rect, LiveTextHitAreas, bool) {
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut rect = Rect::NOTHING;
        let mut hit_areas = LiveTextHitAreas {
            frame: Rect::NOTHING,
            handle: Rect::NOTHING,
        };
        let mut dragging = false;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ctx| {
                let layout = edit::TextLayout { ctx, px_to_ui };
                editor.sync_text_origin(layout);
                let at = editor.text_at.expect("text box open");
                let origin = Pos2::new(at.0 as f32 * px_to_ui, at.1 as f32 * px_to_ui);
                let font_sz = editor.text_size() * px_to_ui;
                let out = live_text_input(
                    ctx,
                    egui::Id::new("drag_test_text"),
                    origin,
                    screen,
                    px_to_ui,
                    &mut editor.text,
                    font_sz,
                    Color32::WHITE,
                    Color32::LIGHT_BLUE,
                    "Text",
                );
                rect = out.response.rect;
                hit_areas = out.hit_areas;
                dragging = out.dragging;
                if out.drag_delta_px != (0, 0) {
                    editor.translate_active_text(out.drag_delta_px.0, out.drag_delta_px.1);
                }
                out.ensure_focus(ctx, editor.text_at.is_some());
            },
        );
        (rect, hit_areas, dragging)
    }

    fn pointer_drag_events(from: Pos2, to: Pos2) -> [Vec<egui::Event>; 4] {
        let mid = Pos2::new((from.x + to.x) * 0.5, (from.y + to.y) * 0.5);
        [
            vec![egui::Event::PointerMoved(from)],
            vec![
                egui::Event::PointerMoved(from),
                egui::Event::PointerButton {
                    pos: from,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            vec![egui::Event::PointerMoved(mid)],
            vec![
                egui::Event::PointerMoved(to),
                egui::Event::PointerButton {
                    pos: to,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        ]
    }

    #[test]
    fn live_text_handle_drag_moves_box_while_typing_and_preserves_resize_anchor() {
        for px_to_ui in [0.5_f32, 1.0, 2.0] {
            let ctx = egui::Context::default();
            crate::app::install_fonts(&ctx);
            let _ = ctx.run(egui::RawInput::default(), |_| {});
            let mut editor = Editor::default();
            let layout = edit::TextLayout {
                ctx: &ctx,
                px_to_ui,
            };
            editor.begin_text_centered((200, 150), layout);
            let start_at = editor.text_at.unwrap();

            // Prime layout and type initial text
            run_live_text_editor_frame(&ctx, &mut editor, px_to_ui, vec![]);
            let (_, hit, _) = run_live_text_editor_frame(
                &ctx,
                &mut editor,
                px_to_ui,
                vec![egui::Event::Text("Merhaba".into())],
            );
            assert_eq!(editor.text, "Merhaba");

            // Handle and frame must be registered on foreground layer for overlay hit protection
            let handle_center = hit.handle.center();
            assert!(hit.contains(handle_center));
            assert!(
                ctx.layer_id_at(handle_center)
                    .is_some_and(|l| l.order == egui::Order::Foreground),
                "move handle must sit on Foreground layer"
            );

            // Drag handle by (+40, +24) UI pts
            let delta_ui = egui::vec2(40.0, 24.0);
            let [hover, press, mid, release] =
                pointer_drag_events(handle_center, handle_center + delta_ui);
            run_live_text_editor_frame(&ctx, &mut editor, px_to_ui, hover);
            let (_, _, d1) = run_live_text_editor_frame(&ctx, &mut editor, px_to_ui, press);
            assert!(d1, "pressing move handle should begin drag immediately");
            let (_, _, d2) = run_live_text_editor_frame(&ctx, &mut editor, px_to_ui, mid);
            assert!(d2, "moving pointer on move handle should remain dragging");
            let (_, _, d3) = run_live_text_editor_frame(
                &ctx,
                &mut editor,
                px_to_ui,
                vec![egui::Event::PointerMoved(handle_center + delta_ui)],
            );
            assert!(d3);
            let (_, _, d4) = run_live_text_editor_frame(&ctx, &mut editor, px_to_ui, release);
            assert!(!d4, "releasing pointer must end drag");

            let expected_dx = (delta_ui.x / px_to_ui).round() as i32;
            let expected_dy = (delta_ui.y / px_to_ui).round() as i32;
            let moved_at = editor.text_at.expect("text box remains open after drag");
            assert_eq!(moved_at, (start_at.0 + expected_dx, start_at.1 + expected_dy));

            // Keep typing immediately after drop (focus restored automatically)
            run_live_text_editor_frame(
                &ctx,
                &mut editor,
                px_to_ui,
                vec![egui::Event::Text(" dünya".into())],
            );
            assert_eq!(editor.text, "Merhaba dünya");

            // Resizing font after drag stays centered at the NEW moved vertical center
            let moved_center_y = editor
                .text_vertical_center(edit::TextLayout {
                    ctx: &ctx,
                    px_to_ui,
                })
                .unwrap();
            assert_eq!(moved_center_y, 150 + expected_dy);
            editor.set_width(12.0);
            let (resized_rect, _, _) =
                run_live_text_editor_frame(&ctx, &mut editor, px_to_ui, vec![]);
            assert!(
                (resized_rect.center().y - moved_center_y as f32 * px_to_ui).abs()
                    <= px_to_ui.max(1.0)
            );
        }
    }

    #[test]
    fn live_text_border_drag_moves_box_and_interior_drag_respects_empty_vs_typed() {
        let ctx = egui::Context::default();
        crate::app::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let mut editor = Editor::default();
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        editor.begin_text_centered((200, 180), layout);
        let initial_at = editor.text_at.unwrap();

        // 1. Empty box: dragging inside the box moves it once past 3px threshold
        let (rect, _, _) = run_live_text_editor_frame(&ctx, &mut editor, 1.0, vec![]);
        let center = rect.center();
        let [hover, press, mid, release] =
            pointer_drag_events(center, center + egui::vec2(30.0, 20.0));
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, hover);
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, press);
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, mid);
        run_live_text_editor_frame(
            &ctx,
            &mut editor,
            1.0,
            vec![egui::Event::PointerMoved(center + egui::vec2(30.0, 20.0))],
        );
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, release);
        assert_eq!(editor.text_at, Some((initial_at.0 + 30, initial_at.1 + 20)));

        // 2. Type text, then drag inside text -> must NOT move box (preserves text selection)
        let (typed_rect, hit, _) = run_live_text_editor_frame(
            &ctx,
            &mut editor,
            1.0,
            vec![egui::Event::Text("Taşınabilir metin".into())],
        );
        let before_select_at = editor.text_at.unwrap();
        let text_pt = typed_rect.center();
        let [h2, p2, m2, r2] = pointer_drag_events(text_pt, text_pt + egui::vec2(-25.0, 0.0));
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, h2);
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, p2);
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, m2);
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, r2);
        assert_eq!(
            editor.text_at,
            Some(before_select_at),
            "dragging inside non-empty text should select text, not move box"
        );

        // 3. Drag the bottom dashed border strip while text is non-empty -> moves box!
        let border_pt = Pos2::new(hit.frame.center().x, typed_rect.max.y + 3.0);
        let [h3, p3, m3, r3] = pointer_drag_events(border_pt, border_pt + egui::vec2(-18.0, 32.0));
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, h3);
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, p3);
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, m3);
        run_live_text_editor_frame(
            &ctx,
            &mut editor,
            1.0,
            vec![egui::Event::PointerMoved(border_pt + egui::vec2(-18.0, 32.0))],
        );
        run_live_text_editor_frame(&ctx, &mut editor, 1.0, r3);
        assert_eq!(
            editor.text_at,
            Some((before_select_at.0 - 18, before_select_at.1 + 32))
        );

        // 4. Commit, re-open existing text, move it while editing, and re-commit
        editor.commit_text();
        assert_eq!(editor.shapes.len(), 1);
        editor.begin_edit_existing_text(0);
        let reopened_at = editor.text_at.unwrap();
        editor.translate_active_text(14, -9);
        editor.commit_text();
        let Shape::Text { at, text, .. } = &editor.shapes[0] else {
            panic!("expected text shape");
        };
        assert_eq!(*at, (reopened_at.0 + 14, reopened_at.1 - 9));
        assert_eq!(&**text, "Taşınabilir metin");
    }

    #[test]
    fn live_text_enter_grows_immediately_and_arrows_or_tab_keep_focus() {
        let ctx = egui::Context::default();
        crate::app::install_fonts(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let origin = Pos2::new(220.0, 200.0);
        let mut text = String::new();
        let mut button_clicked = false;
        let run_frame = |text: &mut String,
                         button_clicked: &mut bool,
                         events: Vec<egui::Event>|
         -> (Rect, bool) {
            let mut rect = Rect::NOTHING;
            let mut focused = false;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    // Place focusable toolbar buttons around the live text box to catch focus theft.
                    egui::Area::new(egui::Id::new("test_toolbar"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(Pos2::new(120.0, 200.0))
                        .show(ctx, |ui| {
                            if ui.button("Tool").clicked() {
                                *button_clicked = true;
                            }
                        });
                    let out = live_text_input(
                        ctx,
                        egui::Id::new("focus_keep_text"),
                        origin,
                        screen,
                        1.0,
                        text,
                        24.0,
                        Color32::WHITE,
                        Color32::LIGHT_BLUE,
                        "Text",
                    );
                    rect = out.response.rect;
                    out.ensure_focus(ctx, true);
                    focused = out.response.has_focus();
                },
            );
            (rect, focused)
        };

        for _ in 0..2 {
            run_frame(&mut text, &mut button_clicked, vec![]);
        }
        let (one_line, focused) = run_frame(
            &mut text,
            &mut button_clicked,
            vec![egui::Event::Text("Hello".into())],
        );
        assert!(focused);
        assert_eq!(text, "Hello");

        // Navigate with arrow keys and Tab; focus must stay on TextEdit (not jump to the button).
        for key in [
            egui::Key::ArrowLeft,
            egui::Key::ArrowRight,
            egui::Key::ArrowUp,
            egui::Key::ArrowDown,
            egui::Key::Tab,
        ] {
            let (_, still_focused) = run_frame(
                &mut text,
                &mut button_clicked,
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert!(still_focused, "key {key:?} must not steal focus from live text");
        }

        // Pressing Enter alone must insert '\n' and grow the box on that exact frame.
        let (after_enter, still_focused) = run_frame(
            &mut text,
            &mut button_clicked,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(still_focused);
        assert!(!button_clicked, "Enter must not trigger a nearby toolbar button");
        assert_eq!(text, "Hello\n");
        assert!(
            after_enter.height() > one_line.height() * 1.5,
            "Enter alone must expand height immediately ({} vs {})",
            after_enter.height(),
            one_line.height()
        );

        run_frame(
            &mut text,
            &mut button_clicked,
            vec![egui::Event::Text("World".into())],
        );
        assert_eq!(text, "Hello\nWorld");
    }

    #[test]
    fn live_text_sessions_do_not_leak_undo_history_across_annotations() {
        let ctx = egui::Context::default();
        crate::app::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut editor = Editor::default();
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let run_session_frame = |editor: &mut Editor, events: Vec<egui::Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    let at = editor.text_at.unwrap();
                    let out = live_text_input(
                        ctx,
                        egui::Id::new(("session_text", editor.text_session_id)),
                        Pos2::new(at.0 as f32, at.1 as f32),
                        screen,
                        1.0,
                        &mut editor.text,
                        24.0,
                        Color32::WHITE,
                        Color32::LIGHT_BLUE,
                        "Text",
                    );
                    out.ensure_focus(ctx, true);
                },
            );
        };

        editor.begin_text_centered((100, 100), layout);
        run_session_frame(&mut editor, vec![]);
        run_session_frame(&mut editor, vec![egui::Event::Text("First".into())]);
        editor.commit_text();

        editor.begin_text_centered((200, 200), layout);
        run_session_frame(&mut editor, vec![]);
        run_session_frame(&mut editor, vec![egui::Event::Text("Second".into())]);
        run_session_frame(
            &mut editor,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        assert_ne!(
            editor.text, "First",
            "Ctrl+Z in a new text box must never resurrect a previous annotation"
        );
    }

    fn wait_until_idle(studio: &mut ImageStudio, ctx: &egui::Context, s: &Strings) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while (studio.saving || studio.loading) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = studio.poll(ctx, s);
        }
        let _ = studio.poll(ctx, s);
    }

    #[test]
    fn undoing_crop_restores_saved_state() {
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        studio.load_raw_bgra(
            Some("saved.png".into()),
            vec![120; 16 * 16 * 4],
            [16, 16],
            &ctx,
        );
        studio.crop_rect = Some(Region {
            x: 2,
            y: 2,
            width: 12,
            height: 12,
        });
        assert!(studio.apply_crop(&ctx));
        assert!(studio.is_modified());
        studio.undo(&ctx);
        assert!(!studio.is_modified());
        studio.redo(&ctx);
        assert!(studio.is_modified());
    }

    #[test]
    fn save_completion_does_not_mark_later_edits_clean() {
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        let path = PathBuf::from("saved.png");
        studio.load_raw_bgra(Some(path.clone()), vec![120; 16 * 16 * 4], [16, 16], &ctx);
        studio.editor.place_number((4, 4));
        let signature = studio.state_signature();
        studio.editor.place_number((8, 8));
        studio.saving = true;
        studio
            .tx
            .send(StudioMsg::Saved {
                generation: studio.generation,
                signature,
                path,
                is_copy: false,
                result: Ok(()),
            })
            .unwrap();
        studio.poll(&ctx, &Strings::new(Lang::En));
        assert!(!studio.saving);
        assert!(studio.is_modified());
        studio.undo(&ctx);
        assert!(!studio.is_modified());
    }

    #[test]
    fn redaction_is_opaque_in_saved_png_after_cropping_transparent_input() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        let mut pixels = [11, 29, 49, 93].repeat(16 * 16);
        for row in pixels.as_chunks_mut::<64>().0.iter_mut().take(10) {
            for px in row.as_chunks_mut::<4>().0.iter_mut().take(9) {
                *px = [254, 121, 72, 0];
            }
        }
        studio.load_raw_bgra(None, pixels, [16, 16], &ctx);
        studio.editor.select_blur(edit::BlurKind::Redact);
        studio.editor.begin((0, 0));
        studio.editor.update_draft((9, 10), false, true);
        assert!(studio.editor.commit());
        studio.crop_rect = Some(edit::norm_rect((4, 4), (16, 16)));
        assert!(studio.apply_crop(&ctx));
        studio.save_image(true, Some(dir.path().to_owned()), Lang::Tr, &ctx);
        wait_until_idle(&mut studio, &ctx, &Strings::new(Lang::Tr));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let (saved, size) = album::decode_bgra(studio.source_path.as_ref().unwrap()).unwrap();
        assert_eq!(size, [12, 12]);
        for (i, px) in saved.as_chunks::<4>().0.iter().enumerate() {
            if i % 12 < 5 && i / 12 < 6 {
                assert_eq!(*px, [0, 0, 0, 255]);
            } else {
                assert_eq!(*px, [11, 29, 49, 93]);
            }
        }
    }

    #[test]
    fn capture_only_writes_the_annotated_result_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let config = crate::config::Config {
            save_dir: dir.path().to_string_lossy().into_owned(),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        let mask = Shape::Rect {
            a: (0, 0),
            b: (15, 15),
            color: Rgba::rgb(255, 0, 0),
            width: 2.0,
            filled: true,
            angle: 0.0,
        };
        studio.load_captured_bgra(
            vec![255; 16 * 16 * 4],
            [16, 16],
            vec![mask],
            1,
            &config,
            &ctx,
        );
        assert!(!studio.saving && studio.is_modified());
        assert!(studio.source_path.is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        studio.save_image(true, config.save_folder(), config.lang, &ctx);
        wait_until_idle(&mut studio, &ctx, &Strings::new(config.lang));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        let (pixels, _) = album::decode_bgra(studio.source_path.as_ref().unwrap()).unwrap();
        assert_eq!(&pixels[..4], &[0, 0, 255, 255]);
    }

    #[test]
    fn captured_image_in_editor_preserves_original_in_album_on_save_copy() {
        let dir =
            std::env::temp_dir().join(format!("xscreen-studio-savecopy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let ctx = egui::Context::default();
        let s = Strings::new(Lang::Tr);
        let mut studio = ImageStudio::default();

        // Pure blue 16x16 original capture
        let mut raw = vec![0u8; 16 * 16 * 4];
        for px in raw.as_chunks_mut::<4>().0 {
            *px = [255, 0, 0, 255]; // BGRA blue
        }

        studio.load_captured_bgra(
            raw,
            [16, 16],
            Vec::new(),
            1,
            &crate::config::Config {
                save_original: true,
                save_dir: dir.to_string_lossy().into_owned(),
                lang: Lang::Tr,
                ..Default::default()
            },
            &ctx,
        );
        wait_until_idle(&mut studio, &ctx, &s);

        let orig_path = studio.source_path.clone().expect("original capture saved");
        assert!(orig_path.exists(), "original capture must exist on disk");
        assert!(!studio.is_modified(), "unannotated capture starts clean");

        // Draw a filled red rectangle covering the image and click "Save copy"
        studio.editor.push(Shape::Rect {
            a: (0, 0),
            b: (15, 15),
            color: Rgba::rgb(255, 0, 0),
            width: 2.0,
            filled: true,
            angle: 0.0,
        });
        assert!(studio.is_modified());

        studio.save_image(true, Some(dir.clone()), Lang::Tr, &ctx);
        wait_until_idle(&mut studio, &ctx, &s);
        assert!(!studio.is_modified(), "a completed save clears the warning");

        let copy_path = studio.source_path.clone().expect("copy path set");
        assert_ne!(orig_path, copy_path, "Save copy must write a separate file");
        assert!(orig_path.exists(), "original capture must remain in Album");
        assert!(copy_path.exists(), "edited copy must also exist in Album");

        let png_count = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
            .count();
        assert_eq!(
            png_count, 2,
            "Album must contain both original and saved copy"
        );

        // Verify original pixels stayed blue while copy pixels are red
        let (orig_bgra, _) = album::decode_bgra(&orig_path).unwrap();
        let (copy_bgra, _) = album::decode_bgra(&copy_path).unwrap();
        assert_eq!(&orig_bgra[..4], &[255, 0, 0, 255], "original stayed blue");
        assert_eq!(&copy_bgra[..4], &[0, 0, 255, 255], "copy has red edit");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn immediate_save_copy_while_origin_saving_still_keeps_both_files() {
        let dir =
            std::env::temp_dir().join(format!("xscreen-studio-queued-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let ctx = egui::Context::default();
        let s = Strings::new(Lang::En);
        let mut studio = ImageStudio::default();
        let raw = [128u8, 128, 128, 255].repeat(12 * 12);

        studio.load_captured_bgra(
            raw,
            [12, 12],
            Vec::new(),
            1,
            &crate::config::Config {
                save_original: true,
                save_dir: dir.to_string_lossy().into_owned(),
                ..Default::default()
            },
            &ctx,
        );
        // Trigger Save copy immediately BEFORE polling OriginSaved!
        studio.editor.push(Shape::Line {
            a: (1, 1),
            b: (10, 10),
            width: 2.0,
            color: Rgba::rgb(255, 0, 0),
        });
        let expected = studio.snapshot().unwrap().render().bgra;
        studio.save_image(true, Some(dir.clone()), Lang::En, &ctx);
        studio.editor.undo();
        wait_until_idle(&mut studio, &ctx, &s);
        assert!(studio.is_modified());
        assert_eq!(
            crate::album::decode_bgra(studio.source_path.as_ref().unwrap())
                .unwrap()
                .0,
            expected
        );

        let png_count = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
            .count();
        assert_eq!(
            png_count, 2,
            "both original and queued Save copy must exist"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crop_move_and_drawing_share_history_and_copied_coordinates() {
        let ctx = egui::Context::default();
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let mut studio = ImageStudio::default();
        studio.load_raw_bgra(
            Some("example.png".into()),
            vec![255; 64 * 64 * 4],
            [64, 64],
            &ctx,
        );
        studio.editor.push(Shape::Arrow {
            a: (15, 12),
            b: (35, 32),
            color: Rgba::rgb(80, 0, 0),
            width: 2.0,
        });
        studio.editor.selected = Some(0);
        assert!(studio.editor.copy_selected());
        studio.crop_rect = Some(Region {
            x: 5,
            y: 4,
            width: 48,
            height: 44,
        });
        assert!(studio.apply_crop(&ctx));
        let mut drag = ShapeDrag::Moving {
            indices: vec![0],
            primary: 0,
            start_mouse: (10, 8),
            last_mouse: (10, 8),
            moved: false,
            narrow_on_release: false,
        };
        drag.update(&mut studio.editor, (14, 15), layout, false);
        studio.editor.finish_drag();
        let check = |s: &ImageStudio, size, pos| {
            assert_eq!((s.width, s.height), size);
            assert!(matches!(s.editor.shapes[0], Shape::Arrow { a, .. } if a == pos));
        };
        check(&studio, (48, 44), (14, 15));
        studio.undo(&ctx);
        check(&studio, (48, 44), (10, 8));
        studio.undo(&ctx);
        check(&studio, (64, 64), (15, 12));
        assert_eq!(studio.editor.selected, Some(0));
        studio.undo(&ctx);
        assert!(!studio.is_modified() && studio.editor.shapes.is_empty());
        studio.redo(&ctx);
        check(&studio, (64, 64), (15, 12));
        studio.redo(&ctx);
        check(&studio, (48, 44), (10, 8));
        studio.redo(&ctx);
        check(&studio, (48, 44), (14, 15));
        studio.undo(&ctx);
        studio.undo(&ctx);
        assert!(studio.editor.paste_copied());
        assert!(matches!(
            studio.editor.shapes[1],
            Shape::Arrow { a: (31, 28), .. }
        ));
        assert!(!studio.can_redo());
    }

    #[test]
    fn returning_a_handle_to_origin_preserves_geometry_and_redo() {
        let ctx = egui::Context::default();
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let origin = Shape::Rect {
            a: (30, 30),
            b: (10, 10),
            angle: 0.337,
            width: 2.0,
            color: Rgba::rgb(1, 2, 3),
            filled: false,
        };
        for mut drag in [
            ShapeDrag::Resizing {
                index: 0,
                handle: ShapeHandle::Right,
                start_mouse: (30, 20),
                origin: origin.clone(),
                moved: false,
            },
            ShapeDrag::Rotating {
                index: 0,
                center: (20.0, 20.0),
                origin: origin.clone(),
                start_mouse_angle: 0.0,
                moved: false,
            },
        ] {
            let mut editor = Editor::default();
            editor.push(origin.clone());
            editor.place_number((4, 4));
            editor.undo();
            drag.update(&mut editor, (50, 42), layout, true);
            assert_ne!(editor.shapes[0], origin);
            drag.update(&mut editor, (30, 20), layout, true);
            editor.finish_drag();
            assert_eq!(editor.shapes[0], origin);
            assert!(editor.can_redo());
            editor.undo();
            assert!(editor.shapes.is_empty());
        }
    }

    #[test]
    fn hidden_paste_waits_to_upload_and_active_text_survives_eviction() {
        let ctx = egui::Context::default();
        let mut studio = ImageStudio {
            loading: true,
            ..Default::default()
        };
        studio
            .tx
            .send(StudioMsg::Loaded(
                studio.generation,
                None,
                Ok((vec![90; 64], [4, 4])),
            ))
            .unwrap();
        studio.poll(&ctx, &Strings::new(Lang::Tr));
        studio.release_idle_memory();
        assert_eq!(studio.jobs(), 0);
        assert!(studio.texture.is_none() && studio.is_modified());
        studio.ensure_ready(&ctx);
        assert!(studio.texture.is_some() && studio.transparent);
        studio.load_raw_bgra(Some("saved.png".into()), vec![255; 64], [4, 4], &ctx);
        studio.editor.begin_text((1, 2));
        studio.editor.text = "Taslak".into();
        studio.release_idle_memory();
        studio.ensure_ready(&ctx);
        assert_eq!(studio.editor.text, "Taslak");
        assert_eq!(studio.editor.text_at, Some((1, 2)));
        assert!(studio.has_image() && !studio.loading);
    }

    #[test]
    fn multi_crop_undo_redo_and_idle_memory_preserve_exact_pixels() {
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        // Create 20x20 image where each pixel encodes (x, y) in B, G channels.
        let mut bgra = Vec::with_capacity(20 * 20 * 4);
        for y in 0u8..20 {
            for x in 0u8..20 {
                bgra.extend_from_slice(&[x, y, 200, 255]);
            }
        }
        studio.load_raw_bgra(None, bgra.clone(), [20, 20], &ctx);
        studio.editor.place_number((8, 7));
        let original = studio.editor.shapes[0].clone();

        // Crop 1: (2, 3, 14x12)
        studio.crop_rect = Some(Region {
            x: 2,
            y: 3,
            width: 14,
            height: 12,
        });
        assert!(studio.apply_crop(&ctx));
        assert_eq!((studio.width, studio.height), (14, 12));
        assert_eq!(&studio.base_bgra[..4], &[2, 3, 200, 255]);

        // Crop 2: (4, 2, 6x6) relative to Crop 1 -> (6, 5) in original
        studio.crop_rect = Some(Region {
            x: 4,
            y: 2,
            width: 6,
            height: 6,
        });
        assert!(studio.apply_crop(&ctx));
        assert_eq!((studio.width, studio.height), (6, 6));
        assert_eq!(&studio.base_bgra[..4], &[6, 5, 200, 255]);

        // Release idle GPU memory while modified: base_bgra and undo must stay intact!
        studio.release_idle_memory();
        assert!(studio.texture.is_none());
        assert!(studio.has_image());
        studio.ensure_ready(&ctx);
        assert!(studio.texture.is_some());

        // Undo Crop 2 -> back to (2, 3, 14x12)
        studio.undo(&ctx);
        assert_eq!((studio.width, studio.height), (14, 12));
        assert_eq!(&studio.base_bgra[..4], &[2, 3, 200, 255]);

        // Undo Crop 1 -> back to full original 20x20
        studio.undo(&ctx);
        assert_eq!((studio.width, studio.height), (20, 20));
        assert_eq!(*studio.base_bgra, bgra);
        assert_eq!(studio.editor.shapes[0], original);

        // Redo Crop 1 & Crop 2
        studio.redo(&ctx);
        assert_eq!((studio.width, studio.height), (14, 12));
        assert_eq!(&studio.base_bgra[..4], &[2, 3, 200, 255]);
        studio.redo(&ctx);
        assert_eq!((studio.width, studio.height), (6, 6));
        assert_eq!(&studio.base_bgra[..4], &[6, 5, 200, 255]);
        let mut translated = original;
        edit::translate_shape(&mut translated, -6, -5);
        assert_eq!(studio.editor.shapes[0], translated);
    }

    #[test]
    fn shape_drag_moves_multi_selection_together_and_blocks_locked() {
        let ctx = egui::Context::default();
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let mut ed = Editor::default();
        ed.select_tool(Tool::Select);
        ed.push(Shape::Rect {
            a: (10, 10),
            b: (50, 50),
            color: Rgba::rgb(255, 0, 0),
            width: 2.0,
            filled: true,
            angle: 0.0,
        });
        ed.push(Shape::Rect {
            a: (80, 10),
            b: (120, 50),
            color: Rgba::rgb(0, 255, 0),
            width: 2.0,
            filled: true,
            angle: 0.0,
        });
        ed.select_shape_index(Some(0));
        // Shift+click shape 1 adds it to selection and drags both together
        let mut drag = ShapeDrag::press(&mut ed, (90, 20), true, Some(1), layout, true).unwrap();
        assert_eq!(ed.selected_indices(), vec![0, 1]);
        drag.update(&mut ed, (110, 35), layout, false);
        drag.finish(&mut ed, true);
        assert!(matches!(ed.shapes[0], Shape::Rect { a: (30, 25), b: (70, 65), .. }));
        assert!(matches!(ed.shapes[1], Shape::Rect { a: (100, 25), b: (140, 65), .. }));
        // Single undo restores both
        ed.undo();
        assert!(matches!(ed.shapes[0], Shape::Rect { a: (10, 10), b: (50, 50), .. }));
        assert!(matches!(ed.shapes[1], Shape::Rect { a: (80, 10), b: (120, 50), .. }));

        // Locking prevents drag and handle resize/rotate
        ed.select_shape_index(Some(0));
        assert!(ed.toggle_lock_selected());
        assert!(ShapeDrag::press(&mut ed, (20, 20), true, Some(0), layout, false).is_none());
        assert!(ShapeDrag::handle(&mut ed, ShapeHandle::BottomRight, (50, 50)).is_none());
    }

    #[test]
    fn project_save_reopen_preserves_layers_crop_and_separates_raw_from_png() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let mut studio = ImageStudio::default();
        let mut bgra = vec![0u8; 64 * 48 * 4];
        for y in 0..48u32 {
            for x in 0..64u32 {
                let i = ((y * 64 + x) * 4) as usize;
                bgra[i..i + 4].copy_from_slice(&[x as u8 * 3, y as u8 * 4, 180, 255]);
            }
        }
        studio.load_raw_bgra(None, bgra.clone(), [64, 48], &ctx);
        studio.editor.push(Shape::Rect {
            a: (14, 12),
            b: (34, 30),
            color: Rgba::rgb(235, 59, 46),
            width: 3.0,
            filled: true,
            angle: 0.25,
        });
        studio.editor.push(Shape::Text {
            at: (18, 16),
            text: "İstanbul Şğü".into(),
            color: Rgba::rgb(255, 255, 255),
            size: 20.0,
        });
        studio.editor.push(Shape::Blur {
            a: (36, 12),
            b: (48, 28),
            kind: edit::BlurKind::Redact,
        });
        studio.editor.set_selection(vec![0, 1], Some(0));
        assert!(studio.editor.group_selected());
        studio.editor.select_shape_index(Some(2));
        assert!(studio.editor.toggle_lock_selected());

        // Crop to (10, 8, 40x32)
        studio.crop_rect = Some(Region {
            x: 10,
            y: 8,
            width: 40,
            height: 32,
        });
        assert!(studio.apply_crop(&ctx));

        let proj_path = dir.path().join("work.xscreen");
        let doc = studio.project_document().unwrap();
        assert!(doc.has_hidden_raw_pixels());
        crate::project::save_project_file(&proj_path, &doc).unwrap();

        // Reopen in a completely fresh ImageStudio
        let mut reopened = ImageStudio::default();
        let loaded = crate::project::load_project_file(&proj_path).unwrap();
        reopened.load_project_document_sync(Some(proj_path.clone()), loaded, false, &ctx);

        assert_eq!((reopened.width, reopened.height), (40, 32));
        assert!(reopened.has_crop_root());
        assert_eq!(reopened.project_path.as_deref(), Some(proj_path.as_path()));
        // Raw project must remain separated from shareable PNG source_path
        assert!(reopened.source_path.is_none());
        assert_eq!(reopened.editor.shapes.len(), 3);
        assert_eq!(reopened.editor.shapes.as_slice(), studio.editor.shapes.as_slice());
        assert_eq!(
            reopened.editor.shapes.group_id(0),
            reopened.editor.shapes.group_id(1)
        );
        assert!(reopened.editor.shapes.group_id(0).is_some());
        assert!(reopened.editor.is_locked(2));

        // Individual objects can be selected after reopening (redaction at (26..38, 4..20))
        assert_eq!(reopened.editor.shapes.hit((30, 10), 4.0, layout), Some(2));
        reopened.editor.select_shape_index(Some(2));
        assert_eq!(reopened.editor.selected, Some(2));

        // Shareable PNG export bakes redaction to opaque black and strips uncropped area
        let exported = reopened.snapshot().unwrap().render();
        assert_eq!((exported.bounds.width, exported.bounds.height), (40, 32));
        let red_px = ((10 * 40 + 30) * 4) as usize;
        assert_eq!(&exported.bgra[red_px..red_px + 4], &[0, 0, 0, 255]);

        // Reset crop restores full 64x48 raw canvas and shifts shapes back
        assert!(reopened.reset_crop(&ctx));
        assert_eq!((reopened.width, reopened.height), (64, 48));
        assert_eq!(*reopened.base_bgra, bgra);
        assert!(matches!(
            reopened.editor.shapes[0],
            Shape::Rect { a: (14, 12), b: (34, 30), .. }
        ));
    }

    #[test]
    fn privacy_mode_disables_auto_recovery_and_purges_recovery_file() {
        let dir = tempfile::tempdir().unwrap();
        let rec_path = dir.path().join("recovery.xscreen");
        let ctx = egui::Context::default();
        let mut studio = ImageStudio::default();
        studio.load_raw_bgra(None, vec![120u8; 32 * 32 * 4], [32, 32], &ctx);
        studio.editor.push(Shape::Arrow {
            a: (4, 4),
            b: (20, 20),
            color: Rgba::rgb(255, 0, 0),
            width: 2.0,
        });

        let mut cfg = crate::config::Config::default();
        // Default: auto_recovery is off
        assert!(!cfg.effective_auto_recovery());
        assert!(!studio.write_recovery_sync(&rec_path, cfg.effective_auto_recovery()).unwrap());
        assert!(!crate::project::has_recovery_at(&rec_path));

        // Opt-in auto_recovery (privacy_mode = false) writes a valid editable recovery project
        cfg.auto_recovery = true;
        assert!(cfg.effective_auto_recovery());
        assert!(studio.write_recovery_sync(&rec_path, cfg.effective_auto_recovery()).unwrap());
        assert!(crate::project::has_recovery_at(&rec_path));
        let recovered = crate::project::load_project_file(&rec_path).unwrap();
        assert_eq!(recovered.shapes.len(), 1);

        // Enabling privacy_mode disables auto_recovery & save_original and deletes recovery file
        cfg.privacy_mode = true;
        cfg.save_original = true;
        assert!(!cfg.effective_auto_recovery());
        assert!(!cfg.effective_save_original());
        assert!(!studio.write_recovery_sync(&rec_path, cfg.effective_auto_recovery()).unwrap());
        assert!(!crate::project::has_recovery_at(&rec_path));
    }
}
