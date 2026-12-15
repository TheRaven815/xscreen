//! Disk is source of truth. Scan/decode/clipboard work stays off UI thread.
pub use crate::png_image::decode_bgra;
use crate::png_image::{self, decode_rgba};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::mpsc,
    time::SystemTime,
};

const MAX_CONCURRENT_DECODES: usize = 4;
const THUMB_CACHE_LIMIT: usize = 80;
const THUMB_MAX_EDGE: usize = 320;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemMeta {
    #[serde(default)]
    pub starred: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct AlbumMetaFile {
    #[serde(default = "default_meta_version")]
    version: u32,
    #[serde(default)]
    items: BTreeMap<String, ItemMeta>,
}

fn default_meta_version() -> u32 {
    1
}

#[derive(Clone, Debug)]
pub struct AlbumMetaStore {
    path: Option<PathBuf>,
    version: u64,
    items: HashMap<String, ItemMeta>,
}

impl AlbumMetaStore {
    fn default_path() -> Option<PathBuf> {
        #[cfg(test)]
        {
            None
        }
        #[cfg(not(test))]
        {
            std::env::var_os("APPDATA")
                .map(|dir| PathBuf::from(dir).join("xscreen").join("album-meta.json"))
        }
    }

    pub fn load_default() -> Self {
        match Self::default_path() {
            Some(path) => Self::load_from(path),
            None => Self::in_memory(),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            path: None,
            version: 0,
            items: HashMap::new(),
        }
    }

    pub fn load_from(path: PathBuf) -> Self {
        let items = std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<AlbumMetaFile>(&raw).ok())
            .map(|file| {
                file.items
                    .into_iter()
                    .filter(|(_, meta)| meta.starred || !meta.tags.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            path: Some(path),
            version: 0,
            items,
        }
    }

    pub fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let file = AlbumMetaFile {
            version: 1,
            items: self
                .items
                .iter()
                .filter(|(_, m)| m.starred || !m.tags.is_empty())
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        };
        if let Ok(json) = serde_json::to_vec_pretty(&file) {
            let _ = crate::storage::replace(path, &json);
        }
    }

    fn key(path: &Path) -> String {
        let mut s = path.to_string_lossy().replace('/', "\\");
        s.make_ascii_lowercase();
        s
    }

    pub fn is_starred(&self, path: &Path) -> bool {
        self.items.get(&Self::key(path)).is_some_and(|m| m.starred)
    }

    pub fn tags_for(&self, path: &Path) -> &[String] {
        self.items
            .get(&Self::key(path))
            .map_or(&[], |m| m.tags.as_slice())
    }

    pub fn set_starred(&mut self, path: &Path, starred: bool) -> bool {
        let key = Self::key(path);
        let entry = self.items.entry(key.clone()).or_default();
        if entry.starred == starred {
            return false;
        }
        entry.starred = starred;
        if !entry.starred && entry.tags.is_empty() {
            self.items.remove(&key);
        }
        self.version = self.version.wrapping_add(1);
        true
    }

    pub fn add_tag(&mut self, path: &Path, tag: &str) -> bool {
        let Some(clean) = normalize_tag(tag) else {
            return false;
        };
        let key = Self::key(path);
        let entry = self.items.entry(key).or_default();
        if entry.tags.iter().any(|t| t.eq_ignore_ascii_case(&clean)) {
            return false;
        }
        entry.tags.push(clean);
        self.version = self.version.wrapping_add(1);
        true
    }

    pub fn remove_tag(&mut self, path: &Path, tag: &str) -> bool {
        let key = Self::key(path);
        let Some(entry) = self.items.get_mut(&key) else {
            return false;
        };
        let before = entry.tags.len();
        entry.tags.retain(|t| !t.eq_ignore_ascii_case(tag));
        if entry.tags.len() == before {
            return false;
        }
        if !entry.starred && entry.tags.is_empty() {
            self.items.remove(&key);
        }
        self.version = self.version.wrapping_add(1);
        true
    }

    pub fn migrate_path(&mut self, old_path: &Path, new_path: &Path) -> bool {
        let old_key = Self::key(old_path);
        let new_key = Self::key(new_path);
        if old_key == new_key {
            return false;
        }
        if let Some(meta) = self.items.remove(&old_key) {
            self.items.insert(new_key, meta);
            self.version = self.version.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn remove_path(&mut self, path: &Path) -> bool {
        if self.items.remove(&Self::key(path)).is_some() {
            self.version = self.version.wrapping_add(1);
            true
        } else {
            false
        }
    }
}

pub fn normalize_tag(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_start_matches('#')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if trimmed.is_empty() {
        return None;
    }
    let clipped: String = trimmed.chars().take(32).collect();
    Some(clipped)
}

pub fn parse_tag_list(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split([',', ';', '\n']) {
        if let Some(tag) = normalize_tag(part)
            && !out.iter().any(|t: &String| t.eq_ignore_ascii_case(&tag))
        {
            out.push(tag);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DateRangeFilter {
    #[default]
    All,
    Today,
    Last7Days,
    Last30Days,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FilterKey {
    query: String,
    only_starred: bool,
    active_tag: Option<String>,
    date_range: DateRangeFilter,
    custom_from: String,
    custom_to: String,
    meta_version: u64,
    today_days: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchRowStatus {
    Ready,
    Unchanged,
    SameFolder,
    ConflictExists,
    ConflictDuplicate,
    InvalidName(String),
}

impl BatchRowStatus {
    pub fn is_conflict(&self) -> bool {
        matches!(
            self,
            Self::ConflictExists | Self::ConflictDuplicate | Self::InvalidName(_)
        )
    }
}

#[derive(Clone, Debug)]
pub struct BatchPreviewRow {
    pub source: PathBuf,
    pub source_name: String,
    pub target: PathBuf,
    pub target_name: String,
    pub status: BatchRowStatus,
}

#[derive(Clone, Debug)]
pub struct BatchRenameState {
    pub pattern: String,
    pub start_index: u32,
    pub find: String,
    pub replace: String,
    pub running: bool,
    pub error: Option<String>,
}

impl Default for BatchRenameState {
    fn default() -> Self {
        Self {
            pattern: "{name}_{n:02}".into(),
            start_index: 1,
            find: String::new(),
            replace: String::new(),
            running: false,
            error: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct BatchMoveState {
    pub target_dir: String,
    pub skip_conflicts: bool,
    pub picking_folder: bool,
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BatchDeleteState {
    pub paths: Vec<PathBuf>,
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum BatchModal {
    Rename(BatchRenameState),
    Move(BatchMoveState),
    Delete(BatchDeleteState),
}

enum BatchKind {
    Rename,
    Move,
    Delete,
}

struct BatchOutcome {
    kind: BatchKind,
    moved: Vec<(PathBuf, PathBuf)>,
    deleted: Vec<PathBuf>,
    skipped: usize,
    errors: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub name_lower: String,
    pub bytes: u64,
    pub modified: SystemTime,
}

enum Message {
    Scan(u64, std::io::Result<Vec<Entry>>),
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
    BatchDone(BatchOutcome),
    PickedMoveFolder(Option<PathBuf>),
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
    pub only_starred: bool,
    pub active_tag: Option<String>,
    pub date_range: DateRangeFilter,
    pub custom_date_from: String,
    pub custom_date_to: String,
    pub meta: AlbumMetaStore,
    pub selected: HashSet<PathBuf>,
    selection_anchor: Option<PathBuf>,
    pub batch_tag_draft: String,
    pub preview_tag_draft: String,
    pub batch_modal: Option<BatchModal>,
    index: HashMap<PathBuf, usize>,
    filter: Option<(FilterKey, Vec<usize>)>,
    visible: HashSet<PathBuf>,
    rescan: bool,
    pub thumbnails: HashMap<PathBuf, Result<Picture, String>>,
    thumb_order: VecDeque<PathBuf>,
    in_flight: HashSet<PathBuf>,
    pub preview: Option<AlbumPreview>,
    preview_gen: u64,
    decoding_preview: Option<u64>,
    pending_preview: Option<egui::ColorImage>,
    pub loading: bool,
    pub pending_copies: usize,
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
            only_starred: false,
            active_tag: None,
            date_range: DateRangeFilter::All,
            custom_date_from: String::new(),
            custom_date_to: String::new(),
            meta: AlbumMetaStore::load_default(),
            selected: HashSet::new(),
            selection_anchor: None,
            batch_tag_draft: String::new(),
            preview_tag_draft: String::new(),
            batch_modal: None,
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
            pending_preview: None,
            loading: false,
            pending_copies: 0,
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

    pub fn is_starred(&self, path: &Path) -> bool {
        self.meta.is_starred(path)
    }

    pub fn tags_for(&self, path: &Path) -> &[String] {
        self.meta.tags_for(path)
    }

    pub fn toggle_star(&mut self, path: &Path) {
        let next = !self.meta.is_starred(path);
        if self.meta.set_starred(path, next) {
            self.meta.save();
            self.filter = None;
        }
    }

    pub fn set_star_many(&mut self, paths: &[PathBuf], starred: bool) -> usize {
        let mut changed = 0;
        for path in paths {
            if self.meta.set_starred(path, starred) {
                changed += 1;
            }
        }
        if changed > 0 {
            self.meta.save();
            self.filter = None;
        }
        changed
    }

    pub fn add_tags(&mut self, paths: &[PathBuf], raw: &str) -> usize {
        let tags = parse_tag_list(raw);
        if tags.is_empty() {
            return 0;
        }
        let mut changed = 0;
        for path in paths {
            for tag in &tags {
                if self.meta.add_tag(path, tag) {
                    changed += 1;
                }
            }
        }
        if changed > 0 {
            self.meta.save();
            self.filter = None;
        }
        changed
    }

    pub fn remove_tag(&mut self, paths: &[PathBuf], tag: &str) -> usize {
        let mut changed = 0;
        for path in paths {
            if self.meta.remove_tag(path, tag) {
                changed += 1;
            }
        }
        if changed > 0 {
            self.meta.save();
            self.filter = None;
        }
        changed
    }

    pub fn all_tags(&self) -> Vec<(String, usize)> {
        let mut counts: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for e in &self.entries {
            for tag in self.meta.tags_for(&e.path) {
                let lower = tag.to_lowercase();
                counts
                    .entry(lower)
                    .and_modify(|(_, c)| *c += 1)
                    .or_insert_with(|| (tag.clone(), 1));
            }
        }
        let mut list: Vec<(String, usize)> = counts.into_values().collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        list
    }

    pub fn starred_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| self.meta.is_starred(&e.path))
            .count()
    }

    pub fn has_active_filters(&self) -> bool {
        !self.query.trim().is_empty()
            || self.only_starred
            || self.active_tag.is_some()
            || self.date_range != DateRangeFilter::All
    }

    pub fn clear_filters(&mut self) {
        self.query.clear();
        self.only_starred = false;
        self.active_tag = None;
        self.date_range = DateRangeFilter::All;
        self.custom_date_from.clear();
        self.custom_date_to.clear();
        self.filter = None;
    }

    /// Returns `(from_days, to_days, is_invalid)` for `DateRangeFilter::Custom`.
    pub fn custom_date_bounds(&self) -> (Option<i64>, Option<i64>, bool) {
        let from_raw = self.custom_date_from.trim();
        let to_raw = self.custom_date_to.trim();
        let from = if from_raw.is_empty() {
            None
        } else {
            match crate::native::parse_date_ymd_days(from_raw) {
                Some(d) => Some(d),
                None => return (None, None, true),
            }
        };
        let to = if to_raw.is_empty() {
            None
        } else {
            match crate::native::parse_date_ymd_days(to_raw) {
                Some(d) => Some(d),
                None => return (None, None, true),
            }
        };
        if let (Some(a), Some(b)) = (from, to)
            && a > b
        {
            return (from, to, true);
        }
        (from, to, false)
    }

    pub fn is_selected(&self, path: &Path) -> bool {
        self.selected.contains(path)
    }

    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.selection_anchor = None;
    }

    pub fn select_all_filtered(&mut self) {
        let total = self.update_filter();
        self.selected.clear();
        for pos in 0..total {
            let idx = self.filtered_index(pos);
            self.selected.insert(self.entries[idx].path.clone());
        }
        if total > 0 {
            let first = self.filtered_index(0);
            self.selection_anchor = Some(self.entries[first].path.clone());
        }
    }

    pub fn toggle_select(&mut self, path: &Path) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_path_buf());
        }
        self.selection_anchor = Some(path.to_path_buf());
    }

    pub fn select_range_to(&mut self, path: &Path) {
        let _ = self.update_filter();
        let Some(target_pos) = self.position(path) else {
            self.toggle_select(path);
            return;
        };
        let anchor_pos = self
            .selection_anchor
            .as_deref()
            .and_then(|a| self.position(a))
            .unwrap_or(target_pos);
        let (lo, hi) = if anchor_pos <= target_pos {
            (anchor_pos, target_pos)
        } else {
            (target_pos, anchor_pos)
        };
        for pos in lo..=hi {
            let idx = self.filtered_index(pos);
            self.selected.insert(self.entries[idx].path.clone());
        }
        if self.selection_anchor.is_none() {
            self.selection_anchor = Some(path.to_path_buf());
        }
    }

    pub fn selected_entries_ordered(&mut self) -> Vec<Entry> {
        let total = self.update_filter();
        let mut ordered = Vec::with_capacity(self.selected.len());
        let mut seen = HashSet::new();
        for pos in 0..total {
            let idx = self.filtered_index(pos);
            let e = &self.entries[idx];
            if self.selected.contains(&e.path) && seen.insert(e.path.clone()) {
                ordered.push(e.clone());
            }
        }
        for e in &self.entries {
            if self.selected.contains(&e.path) && seen.insert(e.path.clone()) {
                ordered.push(e.clone());
            }
        }
        ordered
    }

    fn prune_selection(&mut self) {
        let valid = &self.index;
        self.selected.retain(|p| valid.contains_key(p));
        if let Some(anchor) = &self.selection_anchor
            && !valid.contains_key(anchor)
        {
            self.selection_anchor = None;
        }
    }

    pub fn update_filter(&mut self) -> usize {
        if self.index.len() != self.entries.len() {
            self.reindex();
        }
        let q = self.query.trim();
        let has_filters = !q.is_empty()
            || self.only_starred
            || self.active_tag.is_some()
            || self.date_range != DateRangeFilter::All;
        if !has_filters {
            self.filter = None;
            return self.entries.len();
        }
        let today_days = if matches!(
            self.date_range,
            DateRangeFilter::Today | DateRangeFilter::Last7Days | DateRangeFilter::Last30Days
        ) {
            crate::native::today_local_days()
        } else {
            0
        };
        let key = FilterKey {
            query: q.to_owned(),
            only_starred: self.only_starred,
            active_tag: self.active_tag.clone(),
            date_range: self.date_range,
            custom_from: self.custom_date_from.trim().to_owned(),
            custom_to: self.custom_date_to.trim().to_owned(),
            meta_version: self.meta.version,
            today_days,
        };
        if let Some((cached, indices)) = &self.filter
            && *cached == key
        {
            return indices.len();
        }
        let lower = q.to_lowercase();
        let (min_day, max_day) = match self.date_range {
            DateRangeFilter::All => (None, None),
            DateRangeFilter::Today => (Some(today_days), Some(today_days)),
            DateRangeFilter::Last7Days => (Some(today_days - 6), Some(today_days)),
            DateRangeFilter::Last30Days => (Some(today_days - 29), Some(today_days)),
            DateRangeFilter::Custom => {
                let (a, b, invalid) = self.custom_date_bounds();
                if invalid {
                    (None, None)
                } else {
                    (a, b)
                }
            }
        };
        let active_tag = self.active_tag.as_deref();
        let indices: Vec<_> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                if self.only_starred && !self.meta.is_starred(&e.path) {
                    return None;
                }
                if let Some(tag) = active_tag
                    && !self
                        .meta
                        .tags_for(&e.path)
                        .iter()
                        .any(|t| t.eq_ignore_ascii_case(tag))
                {
                    return None;
                }
                if min_day.is_some() || max_day.is_some() {
                    let day = crate::native::local_days(e.modified);
                    if min_day.is_some_and(|m| day < m) || max_day.is_some_and(|m| day > m) {
                        return None;
                    }
                }
                if !lower.is_empty() {
                    let name_hit = e.name_lower.contains(&lower);
                    let tag_hit = self
                        .meta
                        .tags_for(&e.path)
                        .iter()
                        .any(|t| t.to_lowercase().contains(&lower));
                    if !name_hit && !tag_hit {
                        return None;
                    }
                }
                Some(i)
            })
            .collect();
        let count = indices.len();
        self.filter = Some((key, indices));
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

    pub fn batch_running(&self) -> bool {
        matches!(
            &self.batch_modal,
            Some(
                BatchModal::Rename(BatchRenameState { running: true, .. })
                    | BatchModal::Move(BatchMoveState { running: true, .. })
                    | BatchModal::Delete(BatchDeleteState { running: true, .. })
            )
        )
    }

    pub fn jobs(&self) -> usize {
        self.in_flight.len()
            + self.decoding_preview.is_some() as usize
            + (self.preview.as_ref().is_some_and(|p| p.loading)
                && self.decoding_preview != Some(self.preview_gen)) as usize
            + self.loading as usize
            + (self.loading && self.rescan) as usize
            + self.pending_copies
            + self.deleting() as usize
            + self.batch_running() as usize
    }

    pub fn open_batch_rename(&mut self) {
        if self.selected.is_empty() || self.batch_running() {
            return;
        }
        self.batch_modal = Some(BatchModal::Rename(BatchRenameState::default()));
    }

    pub fn open_batch_move(&mut self) {
        if self.selected.is_empty() || self.batch_running() {
            return;
        }
        let default_dir = self
            .folder
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.batch_modal = Some(BatchModal::Move(BatchMoveState {
            target_dir: default_dir,
            ..Default::default()
        }));
    }

    pub fn open_batch_delete(&mut self) {
        if self.selected.is_empty() || self.batch_running() {
            return;
        }
        let paths = self
            .selected_entries_ordered()
            .into_iter()
            .map(|e| e.path)
            .collect();
        self.batch_modal = Some(BatchModal::Delete(BatchDeleteState {
            paths,
            running: false,
            error: None,
        }));
    }

    pub fn close_batch_modal(&mut self) {
        if !self.batch_running() {
            self.batch_modal = None;
        }
    }

    pub fn pick_batch_move_folder(&mut self, ctx: &egui::Context, title: &str) {
        let Some(BatchModal::Move(state)) = &mut self.batch_modal else {
            return;
        };
        if state.picking_folder || state.running {
            return;
        }
        state.picking_folder = true;
        let initial = {
            let trimmed = state.target_dir.trim();
            if !trimmed.is_empty() && Path::new(trimmed).is_dir() {
                Some(PathBuf::from(trimmed))
            } else {
                self.folder.clone()
            }
        };
        let title = title.to_owned();
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let picked = crate::native::pick_folder_path(initial.as_deref(), &title);
            let _ = sender.send(Message::PickedMoveFolder(picked));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn plan_batch_rename(&mut self, state: &BatchRenameState) -> Vec<BatchPreviewRow> {
        let entries = self.selected_entries_ordered();
        build_rename_plan(&entries, state)
    }

    pub fn plan_batch_move(&mut self, target_dir: &Path) -> Vec<BatchPreviewRow> {
        let entries = self.selected_entries_ordered();
        build_move_plan(&entries, target_dir)
    }

    pub fn execute_batch_rename(&mut self, ctx: &egui::Context) {
        let state = match &self.batch_modal {
            Some(BatchModal::Rename(st)) if !st.running => st.clone(),
            _ => return,
        };
        let plan = self.plan_batch_rename(&state);
        if plan.iter().any(|r| r.status.is_conflict()) {
            return;
        }
        let ops: Vec<(PathBuf, PathBuf)> = plan
            .into_iter()
            .filter(|r| r.status == BatchRowStatus::Ready)
            .map(|r| (r.source, r.target))
            .collect();
        if ops.is_empty() {
            self.batch_modal = None;
            return;
        }
        if let Some(BatchModal::Rename(st)) = &mut self.batch_modal {
            st.running = true;
            st.error = None;
        }
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome = run_batch_rename(ops);
            let _ = sender.send(Message::BatchDone(outcome));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn execute_batch_move(&mut self, ctx: &egui::Context) {
        let (target_dir, skip_conflicts) = match &self.batch_modal {
            Some(BatchModal::Move(st)) if !st.running => {
                (PathBuf::from(st.target_dir.trim()), st.skip_conflicts)
            }
            _ => return,
        };
        if target_dir.as_os_str().is_empty() {
            return;
        }
        let plan = self.plan_batch_move(&target_dir);
        if !skip_conflicts && plan.iter().any(|r| r.status.is_conflict()) {
            return;
        }
        let mut skipped = 0usize;
        let mut ops = Vec::new();
        for row in plan {
            match row.status {
                BatchRowStatus::Ready => ops.push((row.source, row.target)),
                BatchRowStatus::ConflictExists if skip_conflicts => skipped += 1,
                _ => {}
            }
        }
        if ops.is_empty() {
            self.batch_modal = None;
            return;
        }
        if let Some(BatchModal::Move(st)) = &mut self.batch_modal {
            st.running = true;
            st.error = None;
        }
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let outcome = run_batch_move(target_dir, ops, skipped);
            let _ = sender.send(Message::BatchDone(outcome));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn execute_batch_delete(&mut self, ctx: &egui::Context) {
        let paths = match &self.batch_modal {
            Some(BatchModal::Delete(st)) if !st.running => st.paths.clone(),
            _ => return,
        };
        if paths.is_empty() {
            self.batch_modal = None;
            return;
        }
        if let Some(BatchModal::Delete(st)) = &mut self.batch_modal {
            st.running = true;
            st.error = None;
        }
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut deleted = Vec::new();
            let mut errors = Vec::new();
            for path in paths {
                match crate::native::recycle_file(&path) {
                    Ok(()) => deleted.push(path),
                    Err(e) => errors.push(format!(
                        "{}: {}",
                        path.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default(),
                        e
                    )),
                }
            }
            let _ = sender.send(Message::BatchDone(BatchOutcome {
                kind: BatchKind::Delete,
                moved: Vec::new(),
                deleted,
                skipped: 0,
                errors,
            }));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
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
            ctx.request_repaint_of(egui::ViewportId::ROOT);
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
                self.selected.remove(&path);
                if self.meta.remove_path(&path) {
                    self.meta.save();
                }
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
        self.pending_preview = None;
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
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn close_preview(&mut self) {
        self.pending_preview = None;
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
        self.close_preview();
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
            self.close_batch_modal();
            self.clear_selection();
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
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))
                .and_then(|folder| scan(&folder));
            let _ = sender.send(Message::Scan(generation, result));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context, s: &crate::i18n::Strings, visible: bool) -> bool {
        let mut action_failed = false;
        while let Ok(message) = self.receiver.try_recv() {
            match message {
                Message::PickedMoveFolder(picked) => {
                    if let Some(BatchModal::Move(st)) = &mut self.batch_modal {
                        st.picking_folder = false;
                        if let Some(dir) = picked {
                            st.target_dir = dir.to_string_lossy().into_owned();
                            st.error = None;
                        }
                    }
                }
                Message::BatchDone(outcome) => {
                    action_failed |= !outcome.errors.is_empty();
                    let mut meta_changed = false;
                    for (old_p, new_p) in &outcome.moved {
                        if self.meta.migrate_path(old_p, new_p) {
                            meta_changed = true;
                        }
                        self.invalidate_path(old_p);
                        self.selected.remove(old_p);
                        if new_p.parent() == self.folder.as_deref() {
                            self.selected.insert(new_p.clone());
                        }
                        if self.preview.as_ref().is_some_and(|pv| pv.path == *old_p) {
                            self.close_preview();
                        }
                    }
                    for p in &outcome.deleted {
                        if self.meta.remove_path(p) {
                            meta_changed = true;
                        }
                        self.invalidate_path(p);
                        self.selected.remove(p);
                        if self.preview.as_ref().is_some_and(|pv| pv.path == *p) {
                            self.close_preview();
                        }
                    }
                    if meta_changed {
                        self.meta.save();
                    }
                    let count = match outcome.kind {
                        BatchKind::Delete => outcome.deleted.len(),
                        BatchKind::Rename | BatchKind::Move => outcome.moved.len(),
                    };
                    if outcome.errors.is_empty() {
                        self.batch_modal = None;
                        if matches!(outcome.kind, BatchKind::Move | BatchKind::Delete) {
                            self.clear_selection();
                        }
                        let msg = match outcome.kind {
                            BatchKind::Rename => s.batch_renamed_notice(count),
                            BatchKind::Move => s.batch_moved_notice(count, outcome.skipped),
                            BatchKind::Delete => s.batch_deleted_notice(count),
                        };
                        self.set_notice(msg);
                    } else {
                        let err_msg = outcome.errors.join("\n");
                        match &mut self.batch_modal {
                            Some(BatchModal::Rename(st)) => {
                                st.running = false;
                                st.error = Some(err_msg);
                            }
                            Some(BatchModal::Move(st)) => {
                                st.running = false;
                                st.error = Some(err_msg);
                            }
                            Some(BatchModal::Delete(st)) => {
                                st.running = false;
                                st.error = Some(err_msg);
                            }
                            None => {}
                        }
                    }
                    if count > 0 {
                        self.refresh_after_write(self.folder.clone(), ctx);
                    }
                }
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
                            self.prune_selection();
                        }
                        Err(_) => self.error = Some(s.err_read_folder().to_owned()),
                    }
                }
                Message::Thumb(generation, path, result) => {
                    self.in_flight.remove(&path);
                    if !visible
                        || generation != self.generation
                        || !self.visible.contains(&path)
                    {
                        continue;
                    }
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
                                self.pending_preview = Some(image);
                                prev.size = Some(size);
                                prev.error = None;
                            }
                            Err(e) => prev.error = Some(e),
                        }
                    }
                }
                Message::Copied(result) => {
                    action_failed |= result.is_err();
                    self.pending_copies = self.pending_copies.saturating_sub(1);
                    match result {
                        Ok(()) => self.set_notice(s.copied_notice()),
                        Err(_) => self.set_notice(s.err_copy_failed()),
                    }
                }
                _ => {}
            }
        }
        if visible
            && let Some(prev) = &mut self.preview
            && let Some(image) = self.pending_preview.take()
        {
            prev.texture = Some(ctx.load_texture(
                format!("album-preview-{}", self.preview_gen),
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
        action_failed
    }

    pub fn request_thumb(&mut self, path: &Path, ctx: &egui::Context) {
        if self.loading
            || !self.visible.contains(path)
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
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }

    pub fn copy(&mut self, path: PathBuf, png: bool, ctx: &egui::Context, s: &crate::i18n::Strings) {
        if self.pending_copies >= 2 {
            self.set_notice(s.queue_full());
            return;
        }
        self.pending_copies += 1;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        crate::native::queue_clipboard(move || {
            let result = prepare_copy(&path, png).and_then(|(frame, raw_png)| {
                crate::native::copy_to_clipboard_with_png(&frame, raw_png)
                    .map_err(|_| "Could not copy image. Try again.".into())
            });
            let _ = sender.send(Message::Copied(result));
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        });
    }
}

fn validate_png_stem(stem: &str) -> Result<(), String> {
    let trimmed = stem.trim();
    if trimmed.is_empty() {
        return Err("Empty filename".into());
    }
    if trimmed.ends_with('.') || trimmed.ends_with(' ') {
        return Err("Ends with dot or space".into());
    }
    if trimmed.chars().any(|c| {
        c < '\u{20}' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Err("Contains invalid filename characters".into());
    }
    let upper = trimmed.to_ascii_uppercase();
    let base = upper.split('.').next().unwrap_or("");
    let reserved = matches!(
        base,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if reserved {
        return Err("Reserved Windows filename".into());
    }
    Ok(())
}

fn format_rename_stem(entry: &Entry, idx: usize, state: &BatchRenameState) -> String {
    let orig_stem = entry
        .path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let replaced_stem = if !state.find.is_empty() {
        orig_stem.replace(&state.find, &state.replace)
    } else {
        orig_stem
    };
    let n = u64::from(state.start_index) + idx as u64;
    let date = crate::native::format_date_ymd(entry.modified);
    let mut out = state.pattern.trim().to_owned();
    if out.is_empty() {
        out = "{name}".to_owned();
    }
    out = out
        .replace("{name}", &replaced_stem)
        .replace("{date}", &date)
        .replace("{n:04}", &format!("{n:04}"))
        .replace("{n:03}", &format!("{n:03}"))
        .replace("{n:02}", &format!("{n:02}"))
        .replace("{n}", &n.to_string());
    // Strip trailing .png if user included it in template so we never produce .png.png
    if out.len() > 4 && out[out.len() - 4..].eq_ignore_ascii_case(".png") {
        out.truncate(out.len() - 4);
    }
    out
}

pub fn build_rename_plan(entries: &[Entry], state: &BatchRenameState) -> Vec<BatchPreviewRow> {
    let mut rows = Vec::with_capacity(entries.len());
    let mut source_keys: HashSet<String> = HashSet::with_capacity(entries.len());
    for e in entries {
        source_keys.insert(AlbumMetaStore::key(&e.path));
    }

    let mut target_counts: HashMap<String, usize> = HashMap::new();
    for (idx, e) in entries.iter().enumerate() {
        let stem = format_rename_stem(e, idx, state);
        let dir = e.path.parent().unwrap_or_else(|| Path::new("."));
        let target_name = format!("{stem}.png");
        let target = dir.join(&target_name);
        let status = if let Err(reason) = validate_png_stem(&stem) {
            BatchRowStatus::InvalidName(reason)
        } else if target == e.path {
            BatchRowStatus::Unchanged
        } else {
            let tkey = AlbumMetaStore::key(&target);
            *target_counts.entry(tkey).or_insert(0) += 1;
            BatchRowStatus::Ready
        };
        if status == BatchRowStatus::Unchanged {
            let tkey = AlbumMetaStore::key(&target);
            *target_counts.entry(tkey).or_insert(0) += 1;
        }
        rows.push(BatchPreviewRow {
            source: e.path.clone(),
            source_name: e.name.clone(),
            target,
            target_name,
            status,
        });
    }

    // Check duplicate targets inside batch and existing files outside the moving source set.
    let moving_source_keys: HashSet<String> = rows
        .iter()
        .filter(|r| r.status == BatchRowStatus::Ready)
        .map(|r| AlbumMetaStore::key(&r.source))
        .collect();

    for row in &mut rows {
        if matches!(row.status, BatchRowStatus::InvalidName(_)) {
            continue;
        }
        let tkey = AlbumMetaStore::key(&row.target);
        if target_counts.get(&tkey).copied().unwrap_or(0) > 1 {
            row.status = BatchRowStatus::ConflictDuplicate;
            continue;
        }
        if row.status == BatchRowStatus::Ready {
            let same_ci = AlbumMetaStore::key(&row.source) == tkey;
            if !same_ci && !moving_source_keys.contains(&tkey) && row.target.exists() {
                row.status = BatchRowStatus::ConflictExists;
            }
        }
    }
    rows
}

pub fn build_move_plan(entries: &[Entry], target_dir: &Path) -> Vec<BatchPreviewRow> {
    let target_dir_key = AlbumMetaStore::key(target_dir);
    let mut rows = Vec::with_capacity(entries.len());
    let mut target_counts: HashMap<String, usize> = HashMap::new();
    for e in entries {
        let target = target_dir.join(&e.name);
        let same_dir = e
            .path
            .parent()
            .is_some_and(|p| AlbumMetaStore::key(p) == target_dir_key);
        let status = if same_dir {
            BatchRowStatus::SameFolder
        } else if target.exists() {
            BatchRowStatus::ConflictExists
        } else {
            BatchRowStatus::Ready
        };
        let tkey = AlbumMetaStore::key(&target);
        *target_counts.entry(tkey).or_insert(0) += 1;
        rows.push(BatchPreviewRow {
            source: e.path.clone(),
            source_name: e.name.clone(),
            target,
            target_name: e.name.clone(),
            status,
        });
    }
    for row in &mut rows {
        if row.status == BatchRowStatus::Ready {
            let tkey = AlbumMetaStore::key(&row.target);
            if target_counts.get(&tkey).copied().unwrap_or(0) > 1 {
                row.status = BatchRowStatus::ConflictDuplicate;
            }
        }
    }
    rows
}

fn run_batch_rename(ops: Vec<(PathBuf, PathBuf)>) -> BatchOutcome {
    // Two-phase staging rename avoids clobbering during cyclic/overlapping renames
    // (e.g. a.png -> b.png, b.png -> c.png) and case-only renames on Windows.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::with_capacity(ops.len());
    let mut errors = Vec::new();

    for (idx, (src, dst)) in ops.into_iter().enumerate() {
        let dir = src.parent().unwrap_or_else(|| Path::new("."));
        let tmp = dir.join(format!(".xscreen-rename-{stamp}-{idx}.tmp"));
        if let Err(e) = std::fs::rename(&src, &tmp) {
            errors.push(format!("{}: {}", src.display(), e));
            // Roll back already staged files
            for (orig, s_tmp, _) in staged.drain(..).rev() {
                let _ = std::fs::rename(&s_tmp, &orig);
            }
            return BatchOutcome {
                kind: BatchKind::Rename,
                moved: Vec::new(),
                deleted: Vec::new(),
                skipped: 0,
                errors,
            };
        }
        staged.push((src, tmp, dst));
    }

    let mut moved = Vec::with_capacity(staged.len());
    let mut rollback_needed = false;
    for (src, tmp, dst) in &staged {
        if dst.exists() {
            errors.push(format!("{}: destination already exists", dst.display()));
            rollback_needed = true;
            break;
        }
        if let Err(e) = std::fs::rename(tmp, dst) {
            errors.push(format!("{}: {}", dst.display(), e));
            rollback_needed = true;
            break;
        }
        moved.push((src.clone(), dst.clone()));
    }

    if rollback_needed {
        // Restore committed files back to temp, then all temp files back to originals.
        for (src, dst) in moved.drain(..).rev() {
            let _ = std::fs::rename(&dst, &src);
        }
        for (src, tmp, _) in staged.into_iter().rev() {
            if tmp.exists() {
                let _ = std::fs::rename(&tmp, &src);
            }
        }
    }

    BatchOutcome {
        kind: BatchKind::Rename,
        moved,
        deleted: Vec::new(),
        skipped: 0,
        errors,
    }
}

fn run_batch_move(target_dir: PathBuf, ops: Vec<(PathBuf, PathBuf)>, skipped: usize) -> BatchOutcome {
    let mut moved = Vec::with_capacity(ops.len());
    let mut errors = Vec::new();
    if let Err(e) = std::fs::create_dir_all(&target_dir) {
        return BatchOutcome {
            kind: BatchKind::Move,
            moved,
            deleted: Vec::new(),
            skipped,
            errors: vec![format!("{}: {}", target_dir.display(), e)],
        };
    }

    for (src, dst) in ops {
        if dst.exists() {
            errors.push(format!(
                "{}: already exists",
                dst.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ));
            continue;
        }
        match std::fs::rename(&src, &dst) {
            Ok(()) => moved.push((src, dst)),
            Err(_) => {
                // Cross-volume fallback: atomic write to destination, then remove source.
                match std::fs::read(&src)
                    .and_then(|bytes| crate::storage::replace(&dst, &bytes))
                    .and_then(|()| std::fs::remove_file(&src))
                {
                    Ok(()) => moved.push((src, dst)),
                    Err(e) => errors.push(format!("{}: {}", src.display(), e)),
                }
            }
        }
    }

    BatchOutcome {
        kind: BatchKind::Move,
        moved,
        deleted: Vec::new(),
        skipped,
        errors,
    }
}

pub fn has_alpha(pixels: &[u8]) -> bool {
    pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
}

fn scan(folder: &Path) -> std::io::Result<Vec<Entry>> {
    let files = match std::fs::read_dir(folder) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut entries = Vec::new();
    for file in files {
        let file = file?;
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

fn prepare_copy(
    path: &Path,
    png: bool,
) -> Result<(crate::capture::Frame, Option<Vec<u8>>), String> {
    let raw = png.then(|| png_image::read_bytes(path)).transpose()?;
    let (bgra, [width, height]) = match &raw {
        Some(bytes) => png_image::decode_bytes(bytes)?,
        None => decode_bgra(path)?,
    };
    let bounds = crate::capture::Region {
        x: 0,
        y: 0,
        width,
        height,
    };
    Ok((crate::capture::Frame { bounds, bgra }, raw))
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
    fn refresh_reports_scan_errors_in_the_language_active_at_completion() {
        let ctx = egui::Context::default();
        let mut album = Album::default();
        album.refresh(None, &ctx, true);
        album.refresh(None, &ctx, true);
        let tr = crate::i18n::Strings::new(crate::i18n::Lang::Tr);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while album.loading {
            assert!(std::time::Instant::now() < end);
            album.poll(&ctx, &tr, false);
            std::thread::yield_now();
        }
        assert_eq!(album.error.as_deref(), Some(tr.err_read_folder()));
        assert_ne!(
            tr.err_read_folder(),
            crate::i18n::Strings::new(crate::i18n::Lang::En).err_read_folder()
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
            album.poll(&ctx, &s, false);
            std::thread::yield_now();
        }
        assert!(album.preview.as_ref().unwrap().texture.is_none());
        assert_eq!(album.entries.len(), 1);
        album.poll(&ctx, &s, true);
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
                !album.poll(&ctx, &s, true),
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
                album.poll(&ctx, &s, true);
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
    fn album_and_clipboard_agree_on_pixels_limits_and_invalid_pngs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("copy.png");
        for (kind, src, expected) in [
            (png::ColorType::Grayscale, &[72][..], [72, 72, 72, 255]),
            (png::ColorType::GrayscaleAlpha, &[18, 90], [18, 18, 18, 90]),
            (png::ColorType::Rgb, &[9, 5, 4], [4, 5, 9, 255]),
            (png::ColorType::Rgba, &[9, 5, 4, 0], [4, 5, 9, 0]),
        ] {
            let mut bytes = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
                encoder.set_color(kind);
                encoder.write_header().unwrap().write_image_data(src).unwrap();
            }
            std::fs::write(&path, &bytes).unwrap();
            let image = png_image::decode_bytes(&bytes).unwrap();
            assert_eq!(image, (expected.to_vec(), [1, 1]));
            assert_eq!(decode_bgra(&path).unwrap(), image);
            for png in [true, false] {
                let (frame, raw) = prepare_copy(&path, png).unwrap();
                assert_eq!(frame.bgra, expected);
                assert_eq!(raw.as_ref(), png.then_some(&bytes));
            }
        }
        let mut oversized = Vec::new();
        png::Encoder::new(&mut oversized, 10_000, 4001)
            .write_header()
            .unwrap();
        for bytes in [oversized, b"not a PNG".to_vec()] {
            std::fs::write(&path, &bytes).unwrap();
            assert!(png_image::decode_bytes(&bytes).is_err());
            assert!(decode_bgra(&path).is_err());
            assert!(prepare_copy(&path, true).is_err());
        }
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

    #[test]
    fn favorites_tags_date_range_and_multi_select_filtering() {
        let dir = tempfile::tempdir().unwrap();
        let meta_path = dir.path().join("album-meta.json");
        let now = SystemTime::now();
        let old = now - std::time::Duration::from_secs(40 * 86_400);
        let p1 = dir.path().join("alpha.png");
        let p2 = dir.path().join("beta.png");
        let p3 = dir.path().join("gamma.png");

        let mut album = Album {
            meta: AlbumMetaStore::load_from(meta_path.clone()),
            entries: vec![
                Entry {
                    path: p1.clone(),
                    name: "alpha.png".into(),
                    name_lower: "alpha.png".into(),
                    bytes: 10,
                    modified: now,
                },
                Entry {
                    path: p2.clone(),
                    name: "beta.png".into(),
                    name_lower: "beta.png".into(),
                    bytes: 20,
                    modified: now - std::time::Duration::from_secs(3 * 86_400),
                },
                Entry {
                    path: p3.clone(),
                    name: "gamma.png".into(),
                    name_lower: "gamma.png".into(),
                    bytes: 30,
                    modified: old,
                },
            ],
            ..Default::default()
        };

        // Star + persist roundtrip
        album.toggle_star(&p1);
        album.add_tags(&[p1.clone(), p2.clone()], "fatura, #önemli, fatura");
        assert!(album.is_starred(&p1));
        assert_eq!(album.tags_for(&p1), &["fatura", "önemli"]);
        let reloaded = AlbumMetaStore::load_from(meta_path);
        assert!(reloaded.is_starred(&p1));
        assert_eq!(reloaded.tags_for(&p2), &["fatura", "önemli"]);

        // Favorites filter
        album.only_starred = true;
        assert_eq!(album.update_filter(), 1);
        assert_eq!(album.entries[album.filtered_index(0)].path, p1);
        album.only_starred = false;

        // Search matches tags as well as filenames
        album.query = "önemli".into();
        assert_eq!(album.update_filter(), 2);
        album.query.clear();

        // Active tag filter
        album.active_tag = Some("fatura".into());
        assert_eq!(album.update_filter(), 2);
        album.active_tag = None;

        // Date range presets & custom validation
        album.date_range = DateRangeFilter::Today;
        assert_eq!(album.update_filter(), 1);
        album.date_range = DateRangeFilter::Last7Days;
        assert_eq!(album.update_filter(), 2);
        album.date_range = DateRangeFilter::Custom;
        album.custom_date_from = "2026-12-20".into();
        album.custom_date_to = "2026-12-01".into();
        assert!(album.custom_date_bounds().2, "reversed range must flag invalid");
        album.clear_filters();
        assert_eq!(album.update_filter(), 3);

        // Multi-selection & Shift range
        album.toggle_select(&p1);
        album.select_range_to(&p3);
        assert_eq!(album.selected_count(), 3);
        album.clear_selection();
        assert_eq!(album.selected_count(), 0);
        album.select_all_filtered();
        assert_eq!(album.selected_count(), 3);
    }

    #[test]
    fn batch_rename_and_move_preview_conflicts_and_safe_execution() {
        let src_dir = tempfile::tempdir().unwrap();
        let dst_dir = tempfile::tempdir().unwrap();
        let meta_path = src_dir.path().join("album-meta.json");
        let png = crate::native::encode_png(2, 2, &[255; 16]).unwrap();

        let p_a = src_dir.path().join("a.png");
        let p_b = src_dir.path().join("b.png");
        let p_existing = src_dir.path().join("taken.png");
        for p in [&p_a, &p_b, &p_existing] {
            std::fs::write(p, &png).unwrap();
        }

        let entries = vec![
            Entry {
                path: p_a.clone(),
                name: "a.png".into(),
                name_lower: "a.png".into(),
                bytes: png.len() as u64,
                modified: SystemTime::now(),
            },
            Entry {
                path: p_b.clone(),
                name: "b.png".into(),
                name_lower: "b.png".into(),
                bytes: png.len() as u64,
                modified: SystemTime::now(),
            },
        ];

        // 1) Duplicate target conflict detected before execution
        let dup_plan = build_rename_plan(
            &entries,
            &BatchRenameState {
                pattern: "same".into(),
                ..Default::default()
            },
        );
        assert!(dup_plan.iter().all(|r| r.status == BatchRowStatus::ConflictDuplicate));

        // 2) Existing disk file outside batch detected as ConflictExists
        let exists_plan = build_rename_plan(
            &entries[..1],
            &BatchRenameState {
                pattern: "taken".into(),
                ..Default::default()
            },
        );
        assert_eq!(exists_plan[0].status, BatchRowStatus::ConflictExists);

        // 3) Reserved Windows filename rejected as InvalidName
        let invalid_plan = build_rename_plan(
            &entries[..1],
            &BatchRenameState {
                pattern: "CON".into(),
                ..Default::default()
            },
        );
        assert!(matches!(invalid_plan[0].status, BatchRowStatus::InvalidName(_)));

        // 4) Overlapping / chained rename (a -> b, b -> c) succeeds cleanly & migrates metadata!
        let ctx = egui::Context::default();
        let s = crate::i18n::Strings::new(crate::i18n::Lang::Tr);
        let mut album = Album {
            folder: Some(src_dir.path().to_owned()),
            meta: AlbumMetaStore::load_from(meta_path.clone()),
            entries: entries.clone(),
            ..Default::default()
        };
        album.toggle_star(&p_a);
        album.add_tags(std::slice::from_ref(&p_a), "ekran");
        album.toggle_select(&p_a);
        album.toggle_select(&p_b);

        // Rename using chained target names directly via run_batch_rename + BatchDone check
        let p_c = src_dir.path().join("c.png");
        let outcome = run_batch_rename(vec![(p_a.clone(), p_b.clone()), (p_b.clone(), p_c.clone())]);
        assert!(outcome.errors.is_empty());
        assert!(!p_a.exists() && p_b.exists() && p_c.exists());

        // Now test Album's end-to-end batch rename + metadata migration
        let r1 = src_dir.path().join("shot_01.png");
        let r2 = src_dir.path().join("shot_02.png");
        std::fs::write(&r1, &png).unwrap();
        std::fs::write(&r2, &png).unwrap();
        album.entries = scan(src_dir.path()).unwrap();
        album.reindex();
        album.clear_selection();
        album.toggle_star(&r1);
        album.add_tags(std::slice::from_ref(&r1), "rapor");
        album.toggle_select(&r1);
        album.toggle_select(&r2);
        album.batch_modal = Some(BatchModal::Rename(BatchRenameState {
            pattern: "doc_{n:02}".into(),
            start_index: 1,
            ..Default::default()
        }));
        album.execute_batch_rename(&ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while album.batch_running() {
            assert!(std::time::Instant::now() < deadline);
            album.poll(&ctx, &s, true);
            std::thread::yield_now();
        }
        assert!(album.batch_modal.is_none());
        let doc1 = src_dir.path().join("doc_01.png");
        let doc2 = src_dir.path().join("doc_02.png");
        assert!(doc1.exists() && doc2.exists());
        assert!(album.is_starred(&doc1) || album.is_starred(&doc2));

        // 5) Batch move conflict detection + skip_conflicts execution
        std::fs::write(dst_dir.path().join("doc_01.png"), b"existing").unwrap();
        album.entries = scan(src_dir.path()).unwrap();
        album.reindex();
        album.clear_selection();
        album.toggle_select(&doc1);
        album.toggle_select(&doc2);
        let move_plan = album.plan_batch_move(dst_dir.path());
        assert!(move_plan.iter().any(|r| r.status == BatchRowStatus::ConflictExists));
        assert!(move_plan.iter().any(|r| r.status == BatchRowStatus::Ready));

        album.batch_modal = Some(BatchModal::Move(BatchMoveState {
            target_dir: dst_dir.path().to_string_lossy().into_owned(),
            skip_conflicts: true,
            ..Default::default()
        }));
        album.execute_batch_move(&ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while album.batch_running() {
            assert!(std::time::Instant::now() < deadline);
            album.poll(&ctx, &s, true);
            std::thread::yield_now();
        }
        // Conflict preserved, non-conflict moved
        assert_eq!(
            std::fs::read(dst_dir.path().join("doc_01.png")).unwrap(),
            b"existing"
        );
        assert!(doc1.exists(), "conflicting source must remain untouched");
        assert!(!doc2.exists() && dst_dir.path().join("doc_02.png").exists());
    }

    #[test]
    fn thumbnails_are_strictly_limited_to_visible_cards() {
        let dir = tempfile::tempdir().unwrap();
        let png = crate::native::encode_png(4, 4, &[200; 64]).unwrap();
        let mut entries = Vec::new();
        for i in 0..10 {
            let p = dir.path().join(format!("img_{i:02}.png"));
            std::fs::write(&p, &png).unwrap();
            entries.push(Entry {
                name: format!("img_{i:02}.png"),
                name_lower: format!("img_{i:02}.png"),
                path: p,
                bytes: png.len() as u64,
                modified: SystemTime::now(),
            });
        }
        let ctx = egui::Context::default();
        let s = crate::i18n::Strings::new(crate::i18n::Lang::En);
        let mut album = Album {
            folder: Some(dir.path().to_owned()),
            entries: entries.clone(),
            ..Default::default()
        };
        album.reindex();
        album.visible_range(0..2);

        // Requesting off-screen card must be ignored immediately
        album.request_thumb(&entries[8].path, &ctx);
        assert!(album.in_flight.is_empty());

        // Visible card schedules decode
        album.request_thumb(&entries[0].path, &ctx);
        assert!(album.in_flight.contains(&entries[0].path));

        // Scroll away before decode finishes -> result is dropped and never cached
        album.visible_range(5..7);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !album.in_flight.is_empty() {
            assert!(std::time::Instant::now() < deadline);
            album.poll(&ctx, &s, true);
            std::thread::yield_now();
        }
        assert!(
            !album.thumbnails.contains_key(&entries[0].path),
            "off-screen decoded thumb must not be cached"
        );

        // Now decode a currently visible card -> succeeds
        album.request_thumb(&entries[5].path, &ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !album.in_flight.is_empty() {
            assert!(std::time::Instant::now() < deadline);
            album.poll(&ctx, &s, true);
            std::thread::yield_now();
        }
        assert!(matches!(album.thumbnails.get(&entries[5].path), Some(Ok(_))));
    }
}
