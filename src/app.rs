use crate::{
    capture::{Capture, CursorSnapshot, DesktopCapture, Frame, Region},
    config::{CaptureToolItem, CaptureToolbarConfig, Config, ToolbarCorner},
    edit::{self, BlurKind, Editor, Shape, Tool},
    i18n::Strings,
    icons::{self, Glyph},
    native::{Event, Hotkey, Native},
    studio::{self, ImageStudio, ShapeDrag},
    update::Updater,
};
use eframe::egui::{self, Color32, ViewportCommand, ViewportId};
use std::{
    collections::hash_map::DefaultHasher,
    hash::Hasher,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

#[path = "ui.rs"]
mod ui;

#[cfg(test)]
pub(crate) fn install_fonts(ctx: &egui::Context) {
    ui::install_fonts(ctx);
}

fn overlay_id(index: usize) -> ViewportId {
    ViewportId::from_hash_of(("capture", index))
}
fn settings_id() -> ViewportId {
    ViewportId::from_hash_of("settings")
}
fn pin_id(id: u64) -> ViewportId {
    ViewportId::from_hash_of(("pin", id))
}

const HANDLE_INK: Color32 = Color32::from_rgb(22, 25, 30);
const CAPTURE_RADIUS: u8 = 4;
const CAPTURE_ROW_H: f32 = 26.0;
const TOOLBAR_RADIUS: u8 = 5;
const TOOL_RADIUS: f32 = 3.5;
const TOOL_SIZE: f32 = 26.0;
const TOOLBAR_PAD: f32 = 3.0;
const SEP_W: f32 = 7.0;
const TOOLBAR_H: f32 = TOOL_SIZE + TOOLBAR_PAD * 2.0 + 2.0;
const LOUPE_RADIUS: f32 = 4.0;
const OVERLAY_BLEED: f32 = 1.0;
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Copy)]
pub(super) struct CapturePalette {
    pub light: bool,
    pub panel: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub field: Color32,
    pub hover: Color32,
    pub select: Color32,
    pub edge: Color32,
    pub hairline: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub primary: Color32,
    pub accent: Color32,
    pub accent_solid: Color32,
    pub err: Color32,
    pub popup: Color32,
    pub card: Color32,
    pub swatch_edge: Color32,
    pub shadow: Color32,
}

pub(super) fn capture_palette(light: bool) -> CapturePalette {
    let c = Color32::from_rgb;
    if light {
        CapturePalette {
            light,
            panel: c(255, 255, 255),
            surface: Color32::from_rgba_unmultiplied(252, 253, 255, 248),
            raised: c(255, 255, 255),
            field: c(243, 244, 246),
            hover: c(233, 236, 241),
            select: c(219, 234, 254),
            edge: c(208, 213, 221),
            hairline: Color32::from_rgba_unmultiplied(22, 25, 30, 36),
            text: c(22, 25, 30),
            muted: c(82, 88, 102),
            primary: c(16, 18, 22),
            accent: c(0, 103, 192),
            accent_solid: c(0, 103, 192),
            err: c(207, 34, 46),
            popup: Color32::from_rgba_unmultiplied(255, 255, 255, 252),
            card: Color32::from_rgba_unmultiplied(255, 255, 255, 248),
            swatch_edge: Color32::from_black_alpha(90),
            shadow: Color32::from_rgba_unmultiplied(16, 18, 22, 42),
        }
    } else {
        CapturePalette {
            light,
            panel: c(34, 36, 42),
            surface: Color32::from_rgba_unmultiplied(30, 32, 37, 248),
            raised: c(42, 45, 52),
            field: c(22, 23, 27),
            hover: c(52, 56, 65),
            select: c(30, 66, 104),
            edge: c(56, 60, 69),
            hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 32),
            text: c(236, 238, 242),
            muted: c(148, 155, 166),
            primary: c(250, 251, 253),
            accent: c(64, 160, 245),
            accent_solid: c(14, 112, 192),
            err: c(229, 83, 75),
            popup: Color32::from_rgba_unmultiplied(34, 36, 42, 252),
            card: Color32::from_rgba_unmultiplied(32, 34, 40, 248),
            swatch_edge: Color32::from_white_alpha(92),
            shadow: Color32::from_black_alpha(132),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    Album,
    Editor,
    Settings,
}

fn capture_visuals(p: CapturePalette) -> egui::Visuals {
    let mut visuals = if p.light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.override_text_color = Some(p.text);
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.raised;
    visuals.extreme_bg_color = p.field;
    visuals.faint_bg_color = p.raised;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, p.hairline);
    visuals.window_corner_radius = egui::CornerRadius::same(6);
    visuals.menu_corner_radius = egui::CornerRadius::same(6);
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;
    visuals.selection.bg_fill = with_alpha(p.accent, 64);
    visuals.selection.stroke = egui::Stroke::new(1.5_f32, p.accent);
    let paint = |w: &mut egui::style::WidgetVisuals, fill, edge, text| {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = egui::Stroke::new(1.0_f32, edge);
        w.fg_stroke = egui::Stroke::new(1.0_f32, text);
        w.corner_radius = egui::CornerRadius::same(CAPTURE_RADIUS);
        w.expansion = 0.0;
    };
    let widgets = &mut visuals.widgets;
    paint(&mut widgets.noninteractive, p.panel, p.edge, p.text);
    paint(&mut widgets.inactive, p.raised, p.edge, p.text);
    paint(&mut widgets.hovered, p.hover, p.muted, p.primary);
    paint(&mut widgets.active, p.select, p.accent, p.primary);
    paint(&mut widgets.open, p.select, p.accent, p.text);
    visuals
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Clone, Debug)]
enum DragState {
    Idle,
    Creating {
        start: (i32, i32),
        start_cursor: (i32, i32),
        preview: Option<Region>,
    },
    Moving {
        start_mouse: (i32, i32),
        origin: Region,
    },
    Resizing {
        handle: Handle,
        start_mouse: (i32, i32),
        origin: Region,
    },
}

fn hit_test_handle(sel: Region, px: i32, py: i32, threshold: i32) -> Option<Handle> {
    for (handle, hx, hy) in selection_handles(sel) {
        if (px - hx).abs() <= threshold && (py - hy).abs() <= threshold {
            return Some(handle);
        }
    }
    None
}

fn cursor_for_handle(handle: Handle) -> egui::CursorIcon {
    match handle {
        Handle::TopLeft | Handle::BottomRight => egui::CursorIcon::ResizeNwSe,
        Handle::TopRight | Handle::BottomLeft => egui::CursorIcon::ResizeNeSw,
        Handle::Top | Handle::Bottom => egui::CursorIcon::ResizeVertical,
        Handle::Left | Handle::Right => egui::CursorIcon::ResizeHorizontal,
    }
}

struct CapturedScreen {
    frame: Frame,
    image: egui::ColorImage,
}

struct Overlay {
    bounds: Region,
    texture: egui::TextureHandle,
    blurs: crate::blur::Cache,
    shown: bool,
    fitted_cursor: Option<crate::native::OverlayCursor>,
    applied_theme: Option<bool>,
    hwnd_bits: Option<isize>,
}

const PIN_MIN_ZOOM: f32 = 0.25;
const PIN_MAX_ZOOM: f32 = 4.0;
const PIN_MIN_OPACITY: f32 = 0.25;
const PIN_MIN_LOGICAL_SIDE: f32 = 48.0;

struct PreparedPin {
    frame: Frame,
    image: egui::ColorImage,
    transparent: bool,
    bounds: Region,
    zoom: f32,
}

struct PinnedWindow {
    id: u64,
    title: String,
    width: u32,
    height: u32,
    bgra: Arc<Vec<u8>>,
    transparent: bool,
    texture: egui::TextureHandle,
    initial_bounds: Region,
    zoom: f32,
    opacity: f32,
    applied_opacity: u8,
    always_on_top: bool,
    applied_topmost: bool,
    shown: bool,
    placed: bool,
    applied_theme: Option<bool>,
}

fn pin_logical_size(width: u32, height: u32, zoom: f32, ppp: f32) -> egui::Vec2 {
    let scale = ppp.max(0.5);
    let mut w = (width as f32 * zoom / scale).max(1.0);
    let mut h = (height as f32 * zoom / scale).max(1.0);
    let max_side = w.max(h);
    if max_side < PIN_MIN_LOGICAL_SIDE {
        let lift = PIN_MIN_LOGICAL_SIDE / max_side;
        w *= lift;
        h *= lift;
    }
    egui::vec2(w.round().max(16.0), h.round().max(16.0))
}

fn step_pin_zoom(current: f32, scroll_y: f32) -> f32 {
    studio::wheel_zoom(current, scroll_y, PIN_MIN_ZOOM, PIN_MAX_ZOOM)
}

fn fit_pin_in_work_area(width: u32, height: u32, work_area: Region, cascade_index: usize) -> (Region, f32) {
    let max_w = ((work_area.width as f32 * 0.85).max(160.0)).min(work_area.width as f32);
    let max_h = ((work_area.height as f32 * 0.85).max(160.0)).min(work_area.height as f32);
    let zoom = (max_w / width.max(1) as f32)
        .min(max_h / height.max(1) as f32)
        .min(1.0)
        .clamp(PIN_MIN_ZOOM, 1.0);
    let disp_w = ((width as f32 * zoom).round() as u32).max(16);
    let disp_h = ((height as f32 * zoom).round() as u32).max(16);
    let step = ((cascade_index % 8) as i32) * 24;
    let cx = work_area.x + ((work_area.width as i32 - disp_w as i32) / 2).max(0);
    let cy = work_area.y + ((work_area.height as i32 - disp_h as i32) / 2).max(0);
    let max_x = work_area.x + (work_area.width as i32 - disp_w as i32).max(0);
    let max_y = work_area.y + (work_area.height as i32 - disp_h as i32).max(0);
    let x = (cx + step).clamp(work_area.x, max_x);
    let y = (cy + step).clamp(work_area.y, max_y);
    (
        Region {
            x,
            y,
            width: disp_w,
            height: disp_h,
        },
        zoom,
    )
}

struct FrozenDesktop {
    screens: Vec<CapturedScreen>,
    windows: Vec<Region>,
    timing: crate::perf::Capture,
}
type CaptureResult = (u64, Result<FrozenDesktop, String>);

pub(crate) fn color_image_from_bgra(bgra: &[u8], bounds: Region) -> egui::ColorImage {
    let pixels = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| Color32::from_rgb(p[2], p[1], p[0]))
        .collect();
    egui::ColorImage::new([bounds.width as usize, bounds.height as usize], pixels)
}

fn color_image(frame: &Frame) -> egui::ColorImage {
    color_image_from_bgra(&frame.bgra, frame.bounds)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Export {
    Copy,
    Save,
    Both,
}

impl Export {
    fn targets(copy: bool, save: bool) -> Option<Self> {
        match (copy, save) {
            (true, true) => Some(Self::Both),
            (false, true) => Some(Self::Save),
            (true, false) => Some(Self::Copy),
            (false, false) => None,
        }
    }

    // Return only the destinations that still need attention. A retry must never
    // create a duplicate file or replace a clipboard that was already updated.
    fn attempt(
        self,
        frame: &Frame,
        folder: Option<&std::path::Path>,
        copy_png: bool,
        copy: impl FnOnce(Option<Vec<u8>>) -> windows::core::Result<()>,
    ) -> Option<Self> {
        let (w, h) = (frame.bounds.width, frame.bounds.height);
        let mut png = None;
        let mut save_failed = false;
        if self != Self::Copy {
            let result = crate::native::encode_png_for_disk(w, h, &frame.bgra).and_then(|bytes| {
                let result = crate::native::save_png(&bytes, folder);
                if self == Self::Both && copy_png {
                    png = Some(bytes);
                }
                result
            });
            if let Err(error) = result {
                tracing::error!(%error, "PNG save failed");
                save_failed = true;
            }
        }
        let mut copy_failed = false;
        if self != Self::Save {
            if copy_png && png.is_none() {
                png = crate::native::encode_png(w, h, &frame.bgra).ok();
            }
            if let Err(error) = copy(png) {
                tracing::error!(%error, "clipboard copy failed");
                copy_failed = true;
            }
        }
        Self::targets(copy_failed, save_failed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HotkeyTarget {
    Capture,
    Repeat,
}

#[derive(Clone, Debug)]
pub(crate) struct CaptureCountdown {
    pub(crate) fire_at: Instant,
    pub(crate) total_secs: u8,
    pub(crate) repeat_last: bool,
    pub(crate) placed: bool,
    pub(crate) esc_was_down: bool,
}

impl CaptureCountdown {
    pub(crate) fn remaining_secs(&self, now: Instant) -> u8 {
        let secs = self.fire_at.saturating_duration_since(now).as_secs_f32();
        (secs.ceil() as u8).clamp(1, self.total_secs.max(1))
    }

    pub(crate) fn fraction(&self, now: Instant) -> f32 {
        let total = (self.total_secs.max(1)) as f32;
        (self.fire_at.saturating_duration_since(now).as_secs_f32() / total).clamp(0.0, 1.0)
    }
}

fn countdown_id() -> ViewportId {
    ViewportId::from_hash_of("xscreen-countdown")
}

fn scroll_hud_id() -> ViewportId {
    ViewportId::from_hash_of("xscreen-scroll-hud")
}

// The HUD does not take focus, so use the desktop cursor instead of StartDrag.
// A fixed grab point avoids accumulating deltas as the window moves under the pointer.
fn move_scroll_hud(ctx: &egui::Context, grab: egui::Pos2) {
    let Some(cursor) = crate::native::cursor_pos() else {
        return;
    };
    let work = crate::native::monitor_work_area(Some(cursor));
    let scale = ctx.pixels_per_point();
    let pos = scroll_hud_drag_position(cursor, grab, work, scale);
    if ctx.input(|i| i.viewport().outer_rect.is_none_or(|r| r.min.distance(pos) * scale >= 0.5)) {
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
    }
    ctx.request_repaint_after_for(Duration::from_millis(16), ViewportId::ROOT);
}

fn scroll_hud_drag_position(
    cursor: (i32, i32),
    grab: egui::Pos2,
    work: Region,
    scale: f32,
) -> egui::Pos2 {
    let min = egui::pos2(work.x as f32, work.y as f32);
    let room = egui::vec2(work.width as f32, work.height as f32) - ui::SCROLL_HUD_SIZE * scale;
    let target = egui::pos2(cursor.0 as f32, cursor.1 as f32) - grab.to_vec2() * scale;
    target.round().clamp(min, min + room.floor().max(egui::Vec2::ZERO)) / scale
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum AutoScrollPhase {
    /// Short settle delay after the overlay closes before positioning the cursor and scrolling.
    Armed { ready_at: Instant },
    /// Actively scrolling the selected region down and capturing frames until the page stops moving.
    Scrolling {
        anchor: (i32, i32),
        waiting_until: Instant,
        awaiting_sample: bool,
        stall_count: u8,
    },
    /// User moved mouse, clicked Pause, hit a limit, or the page did not respond to wheel scrolling.
    Paused,
}

pub(crate) struct LiveScrollCapture {
    pub(crate) session: crate::scroll_capture::ScrollSession,
    pub(crate) auto_phase: AutoScrollPhase,
    pub(crate) no_auto_scroll: bool,
    pub(crate) last_sample: Instant,
    pub(crate) in_flight: Option<mpsc::Receiver<Result<crate::scroll_capture::ScrollFrame, String>>>,
    pub(crate) placed: bool,
    pub(crate) esc_was_down: bool,
    pub(crate) work_area: Region,
    pub(crate) error: Option<String>,
}

impl LiveScrollCapture {
    pub(crate) fn new(region: Region, first_frame: Frame) -> Self {
        let mut session = crate::scroll_capture::ScrollSession::new(region);
        let _ = session.push_frame(crate::scroll_capture::ScrollFrame::from_frame(first_frame));
        let center = (
            region.x.saturating_add(region.width as i32 / 2),
            region.y.saturating_add(region.height as i32 / 2),
        );
        let work_area = crate::native::monitor_work_area(Some(center));
        let now = Instant::now();
        Self {
            session,
            auto_phase: AutoScrollPhase::Armed {
                ready_at: now + Duration::from_millis(280),
            },
            no_auto_scroll: false,
            last_sample: now,
            in_flight: None,
            placed: false,
            esc_was_down: crate::native::escape_key_down(),
            work_area,
            error: None,
        }
    }

    pub(crate) fn is_auto_scrolling(&self) -> bool {
        !matches!(self.auto_phase, AutoScrollPhase::Paused)
    }

    pub(crate) fn wheel_notches(&self) -> i32 {
        // Scroll ~35-50% of the selected viewport height per step so adjacent frames always share strong overlap.
        (self.session.region.height / 190).clamp(2, 5) as i32
    }
}

pub(crate) enum ScrollExportDone {
    Single(std::path::PathBuf),
    Split(Vec<std::path::PathBuf>),
}

pub(crate) struct ScrollReviewState {
    pub(crate) session: crate::scroll_capture::ScrollSession,
    pub(crate) active_seam: usize,
    pub(crate) show_adjustments: bool,
    pub(crate) cached_revision: u64,
    pub(crate) tile_textures: Vec<(u32, u32, egui::TextureHandle)>,
    pub(crate) seam_closeup: Option<(usize, u64, f32, egui::TextureHandle)>,
    pub(crate) exporting: Option<mpsc::Receiver<Result<ScrollExportDone, String>>>,
    pub(crate) error: Option<String>,
}

impl ScrollReviewState {
    pub(crate) fn new(session: crate::scroll_capture::ScrollSession) -> Self {
        let show_adjustments = session.has_low_confidence_seams();
        Self {
            session,
            active_seam: 0,
            show_adjustments,
            cached_revision: 0,
            tile_textures: Vec::new(),
            seam_closeup: None,
            exporting: None,
            error: None,
        }
    }

    pub(crate) fn ensure_preview_textures(&mut self, ctx: &egui::Context) {
        if self.cached_revision == self.session.revision && !self.tile_textures.is_empty() {
            return;
        }
        self.tile_textures.clear();
        let total_h = self.session.stitched_height();
        let tile_h = 1536u32;
        let mut y = 0u32;
        let mut idx = 0usize;
        while y < total_h {
            let end = y.saturating_add(tile_h).min(total_h);
            let img = self.session.render_slice_color_image(y, end, 1400);
            let tex = ctx.load_texture(
                format!("scroll-preview-{}-{}", self.session.revision, idx),
                img,
                egui::TextureOptions::LINEAR,
            );
            self.tile_textures.push((y, end, tex));
            y = end;
            idx += 1;
        }
        self.cached_revision = self.session.revision;
    }

    pub(crate) fn ensure_seam_closeup(&mut self, ctx: &egui::Context) {
        let seams = self.session.seam_y_positions();
        if seams.is_empty() {
            self.seam_closeup = None;
            return;
        }
        let seam_idx = self.active_seam.min(seams.len() - 1);
        self.active_seam = seam_idx;
        if let Some((cached_idx, cached_rev, _, _)) = &self.seam_closeup
            && *cached_idx == seam_idx
            && *cached_rev == self.session.revision
        {
            return;
        }
        let seam_y = seams[seam_idx];
        let Some((img, seam_frac)) = self.session.render_seam_closeup(seam_y, 290, 128) else {
            self.seam_closeup = None;
            return;
        };
        let tex = ctx.load_texture(
            format!("scroll-seam-{}-{}", self.session.revision, seam_idx),
            img,
            egui::TextureOptions::LINEAR,
        );
        self.seam_closeup = Some((seam_idx, self.session.revision, seam_frac, tex));
    }
}

fn capture_region_live(region: Region) -> Result<crate::scroll_capture::ScrollFrame, String> {
    let backend = DesktopCapture;
    let monitors = backend.monitors().map_err(|e| e.to_string())?;
    let rx2 = i64::from(region.x) + i64::from(region.width);
    let ry2 = i64::from(region.y) + i64::from(region.height);
    let mut frames = Vec::new();
    for monitor in monitors {
        let mb = monitor.bounds;
        let mx2 = i64::from(mb.x) + i64::from(mb.width);
        let my2 = i64::from(mb.y) + i64::from(mb.height);
        if i64::from(region.x) < mx2
            && rx2 > i64::from(mb.x)
            && i64::from(region.y) < my2
            && ry2 > i64::from(mb.y)
        {
            frames.push(backend.frame(&monitor).map_err(|e| e.to_string())?);
        }
    }
    if frames.is_empty() {
        return Err("Capture region is outside active displays.".into());
    }
    let composed = Frame::compose(&frames, region);
    Ok(crate::scroll_capture::ScrollFrame::from_frame(composed))
}

pub struct App {
    native: Native,
    events: mpsc::Receiver<Event>,
    frames: mpsc::Receiver<CaptureResult>,
    frame_sender: mpsc::Sender<CaptureResult>,
    generation: u64,
    pending: bool,
    overlay: Vec<Overlay>,
    pins: Vec<PinnedWindow>,
    next_pin_id: u64,
    raw_frames: Arc<Vec<Frame>>,
    preparing_pins: std::collections::VecDeque<thread::JoinHandle<PreparedPin>>,
    selection: Option<Region>,
    drag: DragState,
    overlay_shape_drag: Option<ShapeDrag>,
    editor: Editor,
    /// A tool (including `Tool::Select`) is armed on the capture overlay.
    editing: bool,
    timing: Option<crate::perf::Capture>,
    perf: crate::perf::Session,
    pub(crate) settings: bool,
    hotkey: Option<Hotkey>,
    pub(crate) repeat_hotkey: Option<Hotkey>,
    draft: Hotkey,
    recording_hotkey: bool,
    pub(crate) recording_target: HotkeyTarget,
    recording_modifiers: u32,
    recording_started_frame: u64,
    pub(crate) config: Config,
    folder_draft: String,
    error: Option<String>,
    applying: bool,
    pub(crate) applying_repeat: bool,
    toolbar_h_measured: Option<((usize, usize), egui::Vec2)>,
    toolbar_v_measured: Option<((usize, usize), egui::Vec2)>,
    pub(crate) page: Page,
    pub(crate) album: crate::album::Album,
    pub(crate) studio: ImageStudio,
    updater: Updater,
    next_update_check: Instant,
    last_update_ui_tag: Option<u8>,
    scroll_updates_frames: u8,
    install_requested: bool,
    installs: Option<mpsc::Sender<(crate::update::Staged, crate::i18n::Lang)>>,
    capture_exports: Vec<mpsc::Receiver<Result<(), ()>>>,
    editor_discard: Option<ui::EditorDiscardAction>,
    restore_main_after_capture: bool,
    focus_main: bool,
    main_window_pos: Option<egui::Pos2>,
    restore_window_pos: Option<egui::Pos2>,
    applied_window_theme: Option<bool>,
    pub(crate) applied_ui_theme: Option<bool>,
    was_settings_open: bool,
    idle_power_mode: bool,
    idle_trim_frames: u8,
    toolbar_warmed: bool,
    dxgi_idle_evict_at: Option<std::time::Instant>,
    windows: Vec<Region>,
    last_pointer: Option<((i32, i32), bool)>,
    pub(crate) recovery_available: bool,
    pub(crate) countdown: Option<CaptureCountdown>,
    pending_repeat_region: Option<crate::config::LastCaptureRegion>,
    overlay_banner: Option<String>,
    pub(crate) pending_scroll_select: bool,
    pub(crate) scroll_live: Option<LiveScrollCapture>,
    pub(crate) scroll_review: Option<ScrollReviewState>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        installs: mpsc::Sender<(crate::update::Staged, crate::i18n::Lang)>,
        launch_mode: crate::update::LaunchMode,
    ) -> Result<Self, String> {
        ui::install_fonts(&cc.egui_ctx);
        let (sender, events) = mpsc::channel();
        let native = Native::start(cc.egui_ctx.clone(), sender, launch_mode)?;
        let _ = thread::Builder::new()
            .name("xscreen-capture-warmup".into())
            .spawn(crate::capture::prewarm);
        let (frame_sender, frames) = mpsc::channel();
        let config = Config::load();
        let folder_draft = config.save_dir.clone();
        let recovery_available = if config.effective_auto_recovery() {
            crate::project::has_recovery()
        } else {
            crate::project::clear_recovery();
            false
        };
        Ok(Self {
            native,
            events,
            frames,
            frame_sender,
            generation: 0,
            pending: false,
            overlay: Vec::new(),
            pins: Vec::new(),
            next_pin_id: 1,
            raw_frames: Default::default(),
            preparing_pins: Default::default(),
            selection: None,
            drag: DragState::Idle,
            overlay_shape_drag: None,
            editor: Editor::default(),
            editing: false,
            timing: None,
            perf: Default::default(),
            settings: false,
            hotkey: None,
            repeat_hotkey: config.repeat_hotkey,
            draft: config.hotkey,
            recording_hotkey: false,
            recording_target: HotkeyTarget::Capture,
            recording_modifiers: 0,
            recording_started_frame: 0,
            config,
            folder_draft,
            error: None,
            applying: false,
            applying_repeat: false,
            toolbar_h_measured: None,
            toolbar_v_measured: None,
            page: Page::Album,
            album: crate::album::Album::default(),
            studio: ImageStudio::default(),
            updater: Updater::default(),
            next_update_check: Instant::now(),
            last_update_ui_tag: None,
            scroll_updates_frames: 0,
            install_requested: false,
            installs: Some(installs),
            capture_exports: Vec::new(),
            editor_discard: None,
            restore_main_after_capture: false,
            focus_main: false,
            main_window_pos: None,
            restore_window_pos: None,
            applied_window_theme: None,
            applied_ui_theme: None,
            was_settings_open: false,
            idle_power_mode: false,
            idle_trim_frames: 1,
            toolbar_warmed: false,
            dxgi_idle_evict_at: None,
            windows: Vec::new(),
            last_pointer: None,
            recovery_available,
            countdown: None,
            pending_repeat_region: None,
            overlay_banner: None,
            pending_scroll_select: false,
            scroll_live: None,
            scroll_review: None,
        })
    }

    fn check_for_updates(&mut self, ctx: &egui::Context) {
        self.next_update_check = Instant::now() + UPDATE_CHECK_INTERVAL;
        self.updater.check(ctx);
    }

    fn poll_updates(&mut self, ctx: &egui::Context) {
        self.updater.poll();
        if self.config.auto_check_updates
            && matches!(
                self.updater,
                Updater::Idle | Updater::NoRelease | Updater::Current | Updater::CheckFailed(_)
            )
        {
            let now = Instant::now();
            if now >= self.next_update_check {
                self.last_update_ui_tag = None;
                self.check_for_updates(ctx);
            }
            ctx.request_repaint_after(self.next_update_check.saturating_duration_since(now));
        }
    }

    fn cancel(&mut self) {
        if self.pending || !self.overlay.is_empty() {
            self.perf.end_capture();
        }
        if matches!(self.editor_discard, Some(ui::EditorDiscardAction::Capture)) {
            self.editor_discard = None;
        }
        self.cancel_hotkey_recording();
        self.generation = self.generation.wrapping_add(1);
        self.pending = false;
        self.countdown = None;
        if self.scroll_live.take().is_some() {
            let _ = crate::native::hide_scroll_hud();
        }
        self.pending_repeat_region = None;
        self.pending_scroll_select = false;
        self.overlay_banner = None;
        let had_overlay = !self.overlay.is_empty() || !self.raw_frames.is_empty();
        self.overlay.clear();
        self.overlay.shrink_to_fit();
        self.raw_frames = Default::default();
        self.windows.clear();
        self.last_pointer = None;
        self.selection = None;
        self.drag = DragState::Idle;
        self.overlay_shape_drag = None;
        self.editor = Editor::default();
        self.editing = false;
        self.timing = None;
        if had_overlay {
            self.idle_trim_frames = self.idle_trim_frames.max(2);
        }
        if std::mem::take(&mut self.restore_main_after_capture) {
            self.settings = true;
            self.focus_main = true;
        }
    }

    fn open_selection_in_editor(&mut self, ctx: &egui::Context) {
        if self.selection.is_none_or(|s| s.width < 8 || s.height < 8) {
            return;
        }
        self.settings = true;
        self.page = Page::Editor;
        self.focus_main = true;
        ui::request_editor_action(self, ui::EditorDiscardAction::Capture, ctx);
        self.suspend_overlays();
    }

    fn suspend_overlays(&mut self) {
        // The overlay viewports are suspended while Studio asks for confirmation.
        // Recreate their native bindings if the user returns to the selection.
        for overlay in &mut self.overlay {
            overlay.shown = false;
            overlay.hwnd_bits = None;
            overlay.applied_theme = None;
        }
    }

    fn record_last_selection(&mut self, selection: Region) {
        if selection.width < 8 || selection.height < 8 || self.raw_frames.is_empty() {
            return;
        }
        let monitors: Vec<Region> = self.raw_frames.iter().map(|f| f.bounds).collect();
        self.config.last_capture = Some(crate::config::LastCaptureRegion::new(selection, monitors));
        self.persist();
    }

    fn transfer_selection(&mut self, ctx: &egui::Context) {
        let Some(selection) = self.selection.filter(|s| s.width >= 8 && s.height >= 8) else {
            return;
        };
        self.record_last_selection(selection);
        self.editor.commit_text();
        self.editor.commit();
        let composed = Frame::compose(&self.raw_frames, selection);
        let mut shapes = std::mem::take(&mut self.editor.shapes);
        let next_num = self.editor.next_number;
        for sh in shapes.iter_mut() {
            edit::translate_shape(sh, -selection.x, -selection.y);
        }
        self.restore_main_after_capture = false;
        self.cancel();
        self.studio.load_captured_bgra(
            composed.bgra,
            [composed.bounds.width, composed.bounds.height],
            shapes,
            next_num,
            &self.config,
            ctx,
        );
    }

    /// Pin an arbitrary BGRA image onto the desktop as a frameless, draggable always-on-top window.
    fn pin_image(&mut self, pin: PreparedPin, ctx: &egui::Context) {
        let PreparedPin {
            frame,
            image,
            transparent,
            bounds: initial_bounds,
            zoom: initial_zoom,
        } = pin;
        let Region { width, height, .. } = frame.bounds;
        let bgra = frame.bgra;
        if width < 2 || height < 2 || bgra.len() < (width as usize) * (height as usize) * 4 {
            return;
        }
        let id = self.next_pin_id;
        self.next_pin_id = self.next_pin_id.wrapping_add(1).max(1);
        let title = format!("XScreen · Pin #{id}");
        let texture = ctx.load_texture(format!("pin-{id}"), image, egui::TextureOptions::LINEAR);
        self.pins.push(PinnedWindow {
            id,
            title,
            width,
            height,
            bgra: Arc::new(bgra),
            transparent,
            texture,
            initial_bounds,
            zoom: initial_zoom.clamp(PIN_MIN_ZOOM, PIN_MAX_ZOOM),
            opacity: 1.0,
            applied_opacity: 255,
            always_on_top: true,
            applied_topmost: true,
            shown: false,
            placed: false,
            applied_theme: None,
        });
        ctx.request_repaint();
    }

    fn image_job_available(&mut self) -> bool {
        if self.preparing_pins.len() + self.capture_exports.len() < 3 {
            return true;
        }
        self.error = Some(Strings::new(self.config.lang).queue_full().into());
        self.native.error();
        false
    }

    fn prepare_pin(
        &mut self,
        snapshot: studio::Snapshot,
        bounds: Region,
        zoom: f32,
        ctx: &egui::Context,
    ) {
        self.preparing_pins.push_back(thread::spawn(move || {
            let frame = snapshot.render();
            let transparent = crate::album::has_alpha(&frame.bgra);
            let image = if transparent {
                studio::bgra_to_color_image(&frame.bgra, frame.bounds.width, frame.bounds.height)
            } else {
                color_image(&frame)
            };
            PreparedPin {
                frame,
                image,
                transparent,
                bounds,
                zoom,
            }
        }));
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    fn pin_selection(&mut self, ctx: &egui::Context) {
        let Some(snapshot) = self.selection_snapshot() else {
            return;
        };
        let bounds = snapshot.bounds;
        self.record_last_selection(bounds);
        self.prepare_pin(snapshot, bounds, 1.0, ctx);
        self.restore_main_after_capture = false;
        self.cancel();
    }

    /// Pin the flattened Studio Editor image onto the desktop as an always-on-top floating window.
    pub(crate) fn pin_studio_image(&mut self, ctx: &egui::Context) {
        if !self.image_job_available() {
            return;
        }
        let Some(frame) = self.studio.snapshot() else {
            return;
        };
        let anchor = crate::native::cursor_pos();
        let work_area = crate::native::monitor_work_area(anchor);
        let (bounds, zoom) = fit_pin_in_work_area(
            frame.bounds.width,
            frame.bounds.height,
            work_area,
            self.pins.len() + self.preparing_pins.len(),
        );
        self.prepare_pin(frame, bounds, zoom, ctx);
    }

    fn export_pin_bgra(&mut self, bgra: Arc<Vec<u8>>, width: u32, height: u32, target: Export) {
        if !self.image_job_available() {
            return;
        }
        let frame = studio::Snapshot {
            bounds: Region {
                x: 0,
                y: 0,
                width,
                height,
            },
            source: studio::Source::Image(bgra),
            shapes: Default::default(),
        };
        self.export_frame(frame, target);
    }

    fn export_frame(&mut self, snapshot: studio::Snapshot, target: Export) {
        let copy_png = self.config.copy_png;
        let folder = if target == Export::Copy {
            None
        } else {
            self.config.save_folder()
        };
        let native = self.native.hwnd_bits();
        let s = Strings::new(self.config.lang);
        let export = move || {
            let frame = snapshot.render();
            let mut pending = target;
            loop {
                let failed = pending.attempt(&frame, folder.as_deref(), copy_png, |png| {
                    crate::native::copy_to_clipboard_with_png(&frame, png)
                });
                let Some(failed) = failed else {
                    let message = match target {
                        Export::Copy => crate::native::COPIED,
                        Export::Save => crate::native::SAVED,
                        Export::Both => crate::native::COPIED_AND_SAVED,
                    };
                    Native::post(native, message);
                    return Ok(());
                };
                if pending == Export::Both && failed == Export::Copy {
                    Native::post(native, crate::native::SAVED);
                }
                let message = match failed {
                    Export::Copy if target == Export::Both => s.saved_copy_failed(),
                    Export::Save if target == Export::Both => s.copied_save_failed(),
                    Export::Copy => s.err_copy_failed(),
                    Export::Save => s.save_failed(),
                    Export::Both => s.export_failed(),
                };
                if !crate::native::retry_export(message) {
                    return Err(());
                }
                pending = failed;
            }
        };
        let (tx, rx) = mpsc::channel();
        self.capture_exports.push(rx);
        let run = move || {
            let _ = tx.send(export());
        };
        if target == Export::Save {
            thread::spawn(run);
        } else {
            crate::native::queue_clipboard(run);
        }
    }

    fn selection_snapshot(&mut self) -> Option<studio::Snapshot> {
        if !self.image_job_available() {
            return None;
        }
        let selection = self.selection.filter(|s| s.width >= 8 && s.height >= 8)?;
        Some(studio::Snapshot::from_editor(
            studio::Source::Desktop(self.raw_frames.clone()),
            selection,
            &mut self.editor,
        ))
    }

    fn export_selection(&mut self, target: Export) {
        if let Some(frame) = self.selection_snapshot() {
            self.record_last_selection(frame.bounds);
            self.export_frame(frame, target);
            self.cancel();
        }
    }

    fn quitting(&self) -> bool {
        matches!(
            self.editor_discard,
            Some(ui::EditorDiscardAction::Quit | ui::EditorDiscardAction::QuitCapture)
        )
    }

    fn work_pending(&self) -> bool {
        self.studio.saving
            || self.studio.loading
            || self.studio.pending_copies != 0
            || self.album.pending_copies != 0
            || self.album.deleting()
            || self.album.batch_running()
            || self.scroll_review.as_ref().is_some_and(|r| r.exporting.is_some())
            || !self.capture_exports.is_empty()
            || !self.preparing_pins.is_empty()
    }

    fn request_quit(&mut self, ctx: &egui::Context) {
        self.cancel_hotkey_recording();
        self.focus_main = true;
        if self.editor_discard.is_some() {
            return;
        }
        self.album.cancel_delete();
        self.studio.editor.finish_drag();
        self.editor.finish_drag();
        self.studio.editor.commit_text();
        self.studio.editor.commit();
        self.studio.shape_drag = None;
        self.editor.commit_text();
        self.editor.commit();
        self.overlay_shape_drag = None;
        if self.scroll_live.take().is_some() {
            let _ = crate::native::hide_scroll_hud();
        }
        self.suspend_overlays();
        self.editor_discard = Some(if !self.editor.shapes.is_empty() {
            ui::EditorDiscardAction::QuitCapture
        } else {
            ui::EditorDiscardAction::Quit
        });
        ctx.request_repaint();
    }

    fn cancel_quit(&mut self, ctx: &egui::Context) {
        self.editor_discard = None;
        if !self.overlay.is_empty() {
            self.settings = false;
        }
        ctx.request_repaint();
    }

    /// Return true while a progress or confirmation dialog is needed. The root
    /// viewport must keep polling even when Studio was hidden at tray exit.
    fn advance_quit(&mut self, ctx: &egui::Context) -> bool {
        if self.work_pending() {
            ctx.request_repaint_after(Duration::from_millis(40));
        } else if matches!(self.editor_discard, Some(ui::EditorDiscardAction::Quit))
            && !self.studio.is_modified()
        {
            crate::project::clear_recovery();
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            return false;
        }
        self.settings = true;
        self.page = Page::Editor;
        true
    }

    // Worker completions belong to the root viewport, even while Studio is
    // temporarily hidden for capture or waiting for a quit confirmation.
    fn collect_image_jobs(&mut self, ctx: &egui::Context) {
        let s = Strings::new(self.config.lang);
        let album_visible = self.settings && self.page == Page::Album;
        let album_failed = self.album.poll(ctx, &s, album_visible);
        let waiting = self.studio.jobs() != 0;
        let outcome = self.studio.poll(ctx, &s);
        if let Some(path) = outcome.invalidate_album_path {
            self.album.invalidate_path(&path);
        }
        if outcome.refresh_album {
            self.album
                .refresh_after_write(self.config.save_folder(), ctx);
        }
        if let Some(notice) = outcome.notice {
            self.album.set_notice(notice);
        }
        if outcome.recovered_project {
            self.recovery_available = false;
            crate::project::clear_recovery();
        }
        if let Some(path) = outcome.picked_open_project {
            ui::request_editor_action(self, ui::EditorDiscardAction::OpenProject(path), ctx);
        }
        self.studio
            .tick_recovery(self.config.effective_auto_recovery(), ctx);
        if self.quitting()
            && (album_failed
                || (waiting && self.studio.error.is_some() && !self.studio.is_modified()))
        {
            self.settings = true;
            self.cancel_quit(ctx);
            self.error = Some(s.exit_cancelled().into());
            self.page = if album_failed {
                Page::Album
            } else {
                Page::Editor
            };
        }
        if waiting
            && self.studio.jobs() == 0
            && !self.settings
            && !self.restore_main_after_capture
            && !self.quitting()
        {
            self.studio.release_idle_memory();
            self.idle_trim_frames = 2;
            ctx.request_repaint();
        }
    }

    fn collect_exports(&mut self, ctx: &egui::Context) {
        let mut failed = false;
        while self
            .preparing_pins
            .front()
            .is_some_and(|job| job.is_finished())
        {
            match self.preparing_pins.pop_front().unwrap().join() {
                Ok(pin) => self.pin_image(pin, ctx),
                Err(_) => failed = true,
            }
        }
        if !self.preparing_pins.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(8));
        }
        self.capture_exports.retain(|result| match result.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            outcome => {
                failed |= !matches!(outcome, Ok(Ok(())));
                false
            }
        });
        if !self.capture_exports.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if failed && self.quitting() {
            self.error = Some(Strings::new(self.config.lang).exit_cancelled().into());
            self.settings = true;
            self.cancel_quit(ctx);
        }
    }

    fn can_install_update(&self) -> bool {
        !self.studio.is_modified()
            && self.studio.editor.draft.is_none()
            && self.studio.editor.text_at.is_none()
            && !self.studio.crop_mode
            && self.studio.shape_drag.is_none()
            && !self.work_pending()
            && !self.pending
            && self.scroll_live.is_none()
            && self.scroll_review.is_none()
            && self.overlay.is_empty()
    }

    fn toggle(&mut self, ctx: &egui::Context) {
        self.toggle_at(ctx, Instant::now());
    }

    pub(crate) fn repeat_last_capture(&mut self, ctx: &egui::Context, requested: Instant) {
        if self.editor_discard.is_some()
            || (self.settings && self.page == Page::Album && self.album.deletion.is_some())
        {
            self.focus_main = true;
            return;
        }
        self.cancel_hotkey_recording();
        if self.countdown.is_some() {
            self.cancel_countdown();
            return;
        }
        if self.scroll_live.is_some() {
            self.cancel_scroll_live();
            return;
        }
        if self.pending || !self.overlay.is_empty() {
            self.cancel();
            return;
        }
        let Some(saved) = self.config.last_capture.clone() else {
            let s = Strings::new(self.config.lang);
            self.album.set_notice(s.no_last_region());
            if !self.settings {
                Native::post(self.native.hwnd_bits(), crate::native::NOTIFY_NO_LAST_REGION);
            }
            return;
        };
        self.pending_repeat_region = Some(saved);
        self.start_capture_with_hidden(ctx, requested, None);
    }

    pub(crate) fn start_delayed_capture(
        &mut self,
        ctx: &egui::Context,
        secs: u8,
        repeat_last: bool,
    ) {
        if self.editor_discard.is_some()
            || (self.settings && self.page == Page::Album && self.album.deletion.is_some())
        {
            self.focus_main = true;
            return;
        }
        self.cancel_hotkey_recording();
        if repeat_last && self.config.last_capture.is_none() {
            let s = Strings::new(self.config.lang);
            self.album.set_notice(s.no_last_region());
            if !self.settings {
                Native::post(self.native.hwnd_bits(), crate::native::NOTIFY_NO_LAST_REGION);
            }
            return;
        }
        let was_studio = self.settings;
        if self.pending
            || !self.overlay.is_empty()
            || self.countdown.is_some()
            || self.scroll_live.is_some()
        {
            self.restore_main_after_capture = false;
            self.cancel();
        }
        if was_studio {
            self.restore_main_after_capture = true;
            self.settings = false;
            self.focus_main = false;
            ctx.request_repaint_of(ViewportId::ROOT);
            let _ = crate::native::hide_studio();
        }
        let secs = secs.clamp(1, 60);
        self.countdown = Some(CaptureCountdown {
            fire_at: Instant::now() + Duration::from_secs(secs as u64),
            total_secs: secs,
            repeat_last,
            placed: false,
            esc_was_down: crate::native::escape_key_down(),
        });
        ctx.request_repaint();
    }

    pub(crate) fn cancel_countdown(&mut self) {
        if self.countdown.take().is_some() {
            self.pending_repeat_region = None;
            let _ = crate::native::hide_countdown();
            if std::mem::take(&mut self.restore_main_after_capture) {
                self.settings = true;
                self.focus_main = true;
            }
        }
    }

    fn update_countdown(&mut self, ctx: &egui::Context) {
        let Some(mut cd) = self.countdown.take() else {
            return;
        };
        let esc_down = crate::native::escape_key_down();
        if esc_down && !cd.esc_was_down {
            self.countdown = Some(cd);
            self.cancel_countdown();
            ctx.request_repaint();
            return;
        }
        cd.esc_was_down = esc_down;

        let now = Instant::now();
        if now >= cd.fire_at {
            let cd_hwnd = crate::native::hide_countdown();
            if cd.repeat_last {
                self.pending_repeat_region = self.config.last_capture.clone();
            } else {
                self.pending_repeat_region = None;
            }
            self.start_capture_with_hidden(ctx, now, cd_hwnd);
            return;
        }

        let rem = cd.remaining_secs(now);
        let frac = cd.fraction(now);
        let light = self.config.light_theme;
        let palette = ui::palette(light);
        let s = Strings::new(self.config.lang);
        let width_pt = 264.0;
        let height_pt = 54.0;
        let mut cancelled = false;
        let mut placed = cd.placed;

        let builder = egui::ViewportBuilder::default()
            .with_title(crate::native::COUNTDOWN_TITLE)
            .with_inner_size([width_pt, height_pt])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false);

        ctx.show_viewport_immediate(countdown_id(), builder, |vctx, _| {
            vctx.style_mut(|st| st.visuals.panel_fill = Color32::TRANSPARENT);
            if !placed {
                let work = crate::native::monitor_work_area(crate::native::cursor_pos());
                let scale = crate::native::monitor_scale(work);
                if crate::native::place_countdown_window(
                    crate::native::COUNTDOWN_TITLE,
                    work,
                    (width_pt * scale).round() as i32,
                    (height_pt * scale).round() as i32,
                )
                .is_ok()
                {
                    placed = true;
                }
            }
            if vctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancelled = true;
            }
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(palette.bar)
                        .stroke(egui::Stroke::new(1.2_f32, palette.accent))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(12, 8)),
                )
                .show(vctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let (badge_rect, _) =
                            ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(badge_rect.center(), 14.0, palette.accent);
                        ui.painter().text(
                            badge_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{rem}"),
                            egui::FontId::proportional(14.5),
                            palette.accent_fg,
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                egui::RichText::new(s.countdown_title(rem))
                                    .size(12.5)
                                    .strong()
                                    .color(palette.text),
                            );
                            ui.label(
                                egui::RichText::new(s.countdown_cancel_hint())
                                    .size(10.5)
                                    .color(palette.muted),
                            );
                        });
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(s.cancel())
                                                .size(11.5)
                                                .color(palette.text),
                                        )
                                        .fill(palette.panel)
                                        .stroke(egui::Stroke::new(1.0_f32, palette.line))
                                        .corner_radius(egui::CornerRadius::same(5)),
                                    )
                                    .clicked()
                                {
                                    cancelled = true;
                                }
                            },
                        );
                    });
                    let rect = ui.max_rect();
                    let bar_y = rect.max.y + 4.0;
                    let bar_w = rect.width() * frac;
                    ui.painter().line_segment(
                        [egui::pos2(rect.min.x, bar_y), egui::pos2(rect.min.x + bar_w, bar_y)],
                        egui::Stroke::new(2.0_f32, palette.accent_bright),
                    );
                });
        });

        cd.placed = placed;
        if cancelled {
            self.countdown = Some(cd);
            self.cancel_countdown();
        } else {
            self.countdown = Some(cd);
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    pub(crate) fn start_scroll_capture_select(&mut self, ctx: &egui::Context) {
        if self.editor_discard.is_some()
            || self.scroll_review.as_ref().is_some_and(|r| r.exporting.is_some())
            || (self.settings && self.page == Page::Album && self.album.deletion.is_some())
        {
            self.focus_main = true;
            return;
        }
        self.cancel_hotkey_recording();
        if self.countdown.is_some() {
            self.cancel_countdown();
        }
        if self.scroll_live.is_some() {
            self.cancel_scroll_live();
            return;
        }
        if self.pending || !self.overlay.is_empty() {
            self.cancel();
        }
        self.scroll_review = None;
        let s = Strings::new(self.config.lang);
        self.pending_repeat_region = None;
        self.pending_scroll_select = true;
        self.overlay_banner = Some(s.scroll_select_banner().to_owned());
        self.start_capture_with_hidden(ctx, Instant::now(), None);
    }

    pub(crate) fn begin_scroll_live(
        &mut self,
        region: Region,
        first_frame: Frame,
        ctx: &egui::Context,
    ) {
        if self.pending || !self.overlay.is_empty() {
            self.perf.end_capture();
        }
        self.pending_scroll_select = false;
        self.overlay_banner = None;
        self.generation = self.generation.wrapping_add(1);
        self.pending = false;
        self.overlay.clear();
        self.overlay.shrink_to_fit();
        self.raw_frames = Default::default();
        self.windows.clear();
        self.last_pointer = None;
        self.timing = None;
        self.selection = None;
        self.drag = DragState::Idle;
        self.overlay_shape_drag = None;
        self.editor = Editor::default();
        self.editing = false;
        self.scroll_live = Some(LiveScrollCapture::new(region, first_frame));
        ctx.request_repaint_of(ViewportId::ROOT);
        ctx.request_repaint();
    }

    pub(crate) fn cancel_scroll_live(&mut self) {
        if self.scroll_live.take().is_some() {
            let _ = crate::native::hide_scroll_hud();
            if std::mem::take(&mut self.restore_main_after_capture) {
                self.settings = true;
                self.focus_main = true;
            }
        }
    }

    pub(crate) fn finish_scroll_live(&mut self, ctx: &egui::Context) {
        let Some(live) = self.scroll_live.take() else {
            return;
        };
        let _ = crate::native::hide_scroll_hud();
        self.restore_main_after_capture = false;
        if live.session.frames.is_empty() {
            return;
        }
        self.scroll_review = Some(ScrollReviewState::new(live.session));
        self.settings = true;
        self.focus_main = true;
        ctx.send_viewport_cmd_to(settings_id(), ViewportCommand::Focus);
        ctx.request_repaint();
    }

    fn trigger_scroll_sample(live: &mut LiveScrollCapture, ctx: &egui::Context) {
        if live.in_flight.is_some() || live.session.limit_hit.is_some() {
            return;
        }
        live.last_sample = Instant::now();
        let region = live.session.region;
        let (tx, rx) = mpsc::channel();
        live.in_flight = Some(rx);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = capture_region_live(region);
            let _ = tx.send(res);
            ctx.request_repaint_of(ViewportId::ROOT);
        });
    }

    fn update_scroll_live(&mut self, ctx: &egui::Context) {
        let Some(mut live) = self.scroll_live.take() else {
            return;
        };
        let esc_down = crate::native::escape_key_down();
        if esc_down && !live.esc_was_down {
            self.scroll_live = Some(live);
            self.cancel_scroll_live();
            ctx.request_repaint();
            return;
        }
        live.esc_was_down = esc_down;

        let mut auto_finish = false;
        let now = Instant::now();

        // Collect completed capture sample and advance auto-scroll state if active.
        if let Some(rx) = &live.in_flight {
            match rx.try_recv() {
                Ok(Ok(frame)) => {
                    live.in_flight = None;
                    live.error = None;
                    let outcome = live.session.push_frame(frame);
                    let notches = live.wheel_notches();
                    if let AutoScrollPhase::Scrolling {
                        waiting_until,
                        awaiting_sample,
                        stall_count,
                        ..
                    } = &mut live.auto_phase
                    {
                        match outcome {
                            crate::scroll_capture::PushOutcome::Added => {
                                *stall_count = 0;
                                live.no_auto_scroll = false;
                                if live.session.limit_hit.is_some() {
                                    live.auto_phase = AutoScrollPhase::Paused;
                                } else {
                                    crate::native::send_wheel_down(notches);
                                    *waiting_until = Instant::now() + Duration::from_millis(380);
                                    *awaiting_sample = true;
                                }
                            }
                            crate::scroll_capture::PushOutcome::Duplicate => {
                                *stall_count = stall_count.saturating_add(1);
                                if *stall_count >= 2 {
                                    if live.session.frames.len() >= 2 {
                                        // Reached bottom of the scrollable page cleanly.
                                        auto_finish = true;
                                        live.auto_phase = AutoScrollPhase::Paused;
                                    } else {
                                        // First scroll produced no movement; hand off cleanly to manual scroll.
                                        live.no_auto_scroll = true;
                                        live.auto_phase = AutoScrollPhase::Paused;
                                    }
                                } else {
                                    crate::native::send_wheel_down(notches);
                                    *waiting_until = Instant::now() + Duration::from_millis(420);
                                    *awaiting_sample = true;
                                }
                            }
                            crate::scroll_capture::PushOutcome::LimitReached(_)
                            | crate::scroll_capture::PushOutcome::DimensionMismatch => {
                                live.auto_phase = AutoScrollPhase::Paused;
                            }
                        }
                    }
                }
                Ok(Err(err)) => {
                    live.in_flight = None;
                    live.error = Some(err);
                    live.auto_phase = AutoScrollPhase::Paused;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    live.in_flight = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if auto_finish {
            self.scroll_live = Some(live);
            self.finish_scroll_live(ctx);
            return;
        }

        // Advance auto-scroll or manual auto-capture sampling.
        match live.auto_phase {
            AutoScrollPhase::Armed { ready_at } => {
                if live.session.limit_hit.is_some() || crate::native::mouse_button_down() {
                    live.auto_phase = AutoScrollPhase::Paused;
                } else if now >= ready_at {
                    let cap = live.session.region;
                    let anchor = (
                        cap.x.saturating_add(cap.width as i32 / 2),
                        cap.y.saturating_add(cap.height as i32 / 2),
                    );
                    let _ = crate::native::set_cursor_pos(anchor.0, anchor.1);
                    let notches = live.wheel_notches();
                    crate::native::send_wheel_down(notches);
                    live.auto_phase = AutoScrollPhase::Scrolling {
                        anchor,
                        waiting_until: now + Duration::from_millis(380),
                        awaiting_sample: true,
                        stall_count: 0,
                    };
                }
            }
            AutoScrollPhase::Scrolling {
                anchor,
                waiting_until,
                awaiting_sample,
                ..
            } => {
                let user_interrupted = crate::native::mouse_button_down()
                    || crate::native::cursor_pos().is_some_and(|(mx, my)| {
                        (mx - anchor.0).abs() > 28 || (my - anchor.1).abs() > 28
                    });
                if user_interrupted || live.session.limit_hit.is_some() {
                    live.auto_phase = AutoScrollPhase::Paused;
                } else if awaiting_sample && now >= waiting_until && live.in_flight.is_none() {
                    if let AutoScrollPhase::Scrolling {
                        awaiting_sample: flag,
                        ..
                    } = &mut live.auto_phase
                    {
                        *flag = false;
                    }
                    Self::trigger_scroll_sample(&mut live, ctx);
                }
            }
            AutoScrollPhase::Paused => {
                if live.in_flight.is_none()
                    && live.session.limit_hit.is_none()
                    && live.last_sample.elapsed() >= Duration::from_millis(320)
                {
                    Self::trigger_scroll_sample(&mut live, ctx);
                }
            }
        }

        let size = ui::SCROLL_HUD_SIZE;
        let builder = egui::ViewportBuilder::default()
            .with_title(crate::native::SCROLL_HUD_TITLE)
            .with_inner_size(size)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_resizable(false)
            .with_visible(true);

        let action = ctx.show_viewport_immediate(scroll_hud_id(), builder, |vctx, _| {
            if !live.placed {
                let scale = crate::native::monitor_scale(live.work_area) * vctx.zoom_factor();
                live.placed = crate::native::place_scroll_hud_window(
                    crate::native::SCROLL_HUD_TITLE,
                    live.session.region,
                    live.work_area,
                    (size.x * scale).round() as i32,
                    (size.y * scale).round() as i32,
                )
                .is_ok();
            }
            if vctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                return Some(ui::ScrollHudAction::Cancel);
            }
            let action = ui::render_scroll_hud(
                vctx,
                &live,
                ui::palette(self.config.light_theme),
                &Strings::new(self.config.lang),
            );
            if let Some(ui::ScrollHudAction::Drag(grab)) = action {
                move_scroll_hud(vctx, grab);
            }
            action
        });

        use ui::ScrollHudAction;
        match action {
            Some(ScrollHudAction::Cancel) => {
                self.scroll_live = Some(live);
                self.cancel_scroll_live();
                ctx.request_repaint();
                return;
            }
            Some(ScrollHudAction::Finish) => {
                self.scroll_live = Some(live);
                self.finish_scroll_live(ctx);
                return;
            }
            Some(ScrollHudAction::Drag(_)) => live.auto_phase = AutoScrollPhase::Paused,
            Some(ScrollHudAction::ToggleAuto) if live.is_auto_scrolling() => {
                live.auto_phase = AutoScrollPhase::Paused;
            }
            Some(ScrollHudAction::ToggleAuto) => {
                live.no_auto_scroll = false;
                live.error = None;
                live.auto_phase = AutoScrollPhase::Armed {
                    ready_at: Instant::now() + Duration::from_millis(160),
                };
            }
            Some(ScrollHudAction::AddFrame) => Self::trigger_scroll_sample(&mut live, ctx),
            None => {}
        }
        self.scroll_live = Some(live);
        ctx.request_repaint_after(Duration::from_millis(60));
    }

    fn poll_scroll_review(&mut self, ctx: &egui::Context) {
        let outcome = match self
            .scroll_review
            .as_ref()
            .and_then(|r| r.exporting.as_ref())
        {
            Some(rx) => match rx.try_recv() {
                Ok(res) => Some(res),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Export worker stopped.".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            },
            None => None,
        };
        let Some(outcome) = outcome else {
            return;
        };
        let s = Strings::new(self.config.lang);
        match outcome {
            Ok(ScrollExportDone::Single(_path)) => {
                self.scroll_review = None;
                self.album.set_notice(s.saved_short());
                self.album.refresh_after_write(self.config.save_folder(), ctx);
                self.page = Page::Album;
            }
            Ok(ScrollExportDone::Split(paths)) => {
                let count = paths.len();
                self.scroll_review = None;
                self.album.set_notice(s.scroll_saved_split_notice(count));
                self.album.refresh_after_write(self.config.save_folder(), ctx);
                self.page = Page::Album;
            }
            Err(err) => {
                if let Some(review) = &mut self.scroll_review {
                    review.exporting = None;
                    review.error = Some(err);
                }
            }
        }
    }

    pub(crate) fn scroll_review_open_in_editor(&mut self, ctx: &egui::Context) {
        let Some(review) = &mut self.scroll_review else {
            return;
        };
        if review.exporting.is_some() {
            return;
        }
        match review.session.compose_full_frame() {
            Ok(frame) => {
                let w = frame.bounds.width;
                let h = frame.bounds.height;
                self.scroll_review = None;
                self.studio.load_captured_bgra(
                    frame.bgra,
                    [w, h],
                    edit::Shapes::default(),
                    1,
                    &self.config,
                    ctx,
                );
                self.page = Page::Editor;
                ctx.request_repaint();
            }
            Err(err) => {
                review.error = Some(err);
            }
        }
    }

    pub(crate) fn scroll_review_save_single(&mut self, ctx: &egui::Context) {
        let Some(review) = &mut self.scroll_review else {
            return;
        };
        if review.exporting.is_some() {
            return;
        }
        let Some(dir) = self.config.save_folder() else {
            review.error = Some("No save folder configured.".into());
            return;
        };
        let session = review.session.clone();
        let stamp = format!(
            "xscreen_scroll_{}",
            crate::native::format_date_ymd(std::time::SystemTime::now())
        );
        let (tx, rx) = mpsc::channel();
        review.exporting = Some(rx);
        review.error = None;
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = session
                .export_single_png(&dir, &stamp)
                .map(ScrollExportDone::Single);
            let _ = tx.send(res);
            ctx.request_repaint_of(ViewportId::ROOT);
        });
    }

    pub(crate) fn scroll_review_save_split(&mut self, ctx: &egui::Context) {
        let Some(review) = &mut self.scroll_review else {
            return;
        };
        if review.exporting.is_some() {
            return;
        }
        let Some(dir) = self.config.save_folder() else {
            review.error = Some("No save folder configured.".into());
            return;
        };
        let session = review.session.clone();
        let stamp = format!(
            "xscreen_scroll_{}",
            crate::native::format_date_ymd(std::time::SystemTime::now())
        );
        let (tx, rx) = mpsc::channel();
        review.exporting = Some(rx);
        review.error = None;
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = session
                .export_split_pngs(&dir, &stamp)
                .map(ScrollExportDone::Split);
            let _ = tx.send(res);
            ctx.request_repaint_of(ViewportId::ROOT);
        });
    }

    pub(crate) fn scroll_review_discard(&mut self) {
        if self
            .scroll_review
            .as_ref()
            .is_some_and(|r| r.exporting.is_some())
        {
            return;
        }
        self.scroll_review = None;
    }

    fn toggle_at(&mut self, ctx: &egui::Context, requested: Instant) {
        if self.editor_discard.is_some()
            || (self.settings && self.page == Page::Album && self.album.deletion.is_some())
        {
            self.focus_main = true;
            return;
        }
        self.cancel_hotkey_recording();
        if self.countdown.is_some() {
            self.cancel_countdown();
            return;
        }
        if self.scroll_live.is_some() {
            self.cancel_scroll_live();
            return;
        }
        if self.pending || !self.overlay.is_empty() {
            self.cancel();
            return;
        }
        self.pending_repeat_region = None;
        self.start_capture_with_hidden(ctx, requested, None);
    }

    fn start_capture_with_hidden(
        &mut self,
        ctx: &egui::Context,
        requested: Instant,
        extra_hidden: Option<isize>,
    ) {
        let studio = self.settings;
        let mut timing = self.perf.capture(requested, studio);
        let studio_handle = if studio {
            self.restore_main_after_capture = true;
            self.settings = false;
            self.focus_main = false;
            ctx.request_repaint_of(ViewportId::ROOT);
            crate::native::hide_studio()
        } else {
            None
        };
        let deadline = Instant::now() + Duration::from_millis(180);
        self.pending = true;
        self.generation = self.generation.wrapping_add(1);
        let generation = self.generation;
        let sender = self.frame_sender.clone();
        let ctx = ctx.clone();
        let include_cursor = self.config.include_cursor;
        thread::spawn(move || {
            let capture = || -> Result<FrozenDesktop, String> {
                if extra_hidden.is_some() {
                    crate::native::wait_for_window_hidden(extra_hidden, deadline);
                }
                if studio && !crate::native::wait_for_desktop(studio_handle, deadline) {
                    return Err("Studio is still visible".into());
                }
                timing.start = Instant::now();
                let cursor = if include_cursor {
                    CursorSnapshot::capture().map_err(|e| e.to_string())?
                } else {
                    None
                };
                let backend = DesktopCapture;
                let monitors = backend.monitors().map_err(|e| e.to_string())?;
                if monitors.is_empty() {
                    return Err("No active display.".into());
                }
                let (frames, windows) = thread::scope(|scope| {
                    let windows = scope.spawn(crate::native::capture_windows);
                    let workers: Vec<_> = monitors
                        .iter()
                        .map(|monitor| scope.spawn(move || DesktopCapture.frame(monitor)))
                        .collect();
                    workers
                        .into_iter()
                        .map(|worker| {
                            worker
                                .join()
                                .map_err(|_| "Capture thread stopped.".to_owned())?
                                .map_err(|e| e.to_string())
                        })
                        .collect::<Result<Vec<_>, String>>()
                        .map(|frames| (frames, windows.join().unwrap_or_default()))
                })?;
                timing.acquired = Instant::now();
                let current = backend.monitors().map_err(|e| e.to_string())?;
                if monitors.iter().map(|m| m.bounds).collect::<Vec<_>>()
                    != current.iter().map(|m| m.bounds).collect::<Vec<_>>()
                {
                    return Err("Display layout changed during capture. Try again.".into());
                }
                let screens = frames
                    .into_iter()
                    .map(|mut frame| {
                        if let Some(layer) =
                            cursor.as_ref().and_then(|c| c.layer(&frame).ok().flatten())
                        {
                            let dst_x = (layer.bounds.x - frame.bounds.x) as usize;
                            let dst_y = (layer.bounds.y - frame.bounds.y) as usize;
                            for row in 0..layer.bounds.height as usize {
                                let src_start = row * layer.bounds.width as usize * 4;
                                let src_end = src_start + layer.bounds.width as usize * 4;
                                let dst_start =
                                    ((dst_y + row) * frame.bounds.width as usize + dst_x) * 4;
                                let dst_end = dst_start + layer.bounds.width as usize * 4;
                                frame.bgra[dst_start..dst_end]
                                    .copy_from_slice(&layer.bgra[src_start..src_end]);
                            }
                        }
                        let image = color_image(&frame);
                        CapturedScreen { frame, image }
                    })
                    .collect();
                timing.converted = Instant::now();
                Ok(FrozenDesktop { screens, windows, timing })
            };
            let capture = capture();
            let _ = sender.send((generation, capture));
            ctx.request_repaint_of(ViewportId::ROOT);
        });
    }

    pub(crate) fn begin_hotkey_recording(&mut self, ctx: &egui::Context) {
        self.begin_hotkey_recording_for(HotkeyTarget::Capture, ctx);
    }

    pub(crate) fn begin_repeat_hotkey_recording(&mut self, ctx: &egui::Context) {
        self.begin_hotkey_recording_for(HotkeyTarget::Repeat, ctx);
    }

    fn begin_hotkey_recording_for(&mut self, target: HotkeyTarget, ctx: &egui::Context) {
        self.error = None;
        self.recording_hotkey = true;
        self.recording_target = target;
        self.recording_modifiers = 0;
        self.recording_started_frame = ctx.cumulative_frame_nr();
        self.native.set_hotkey_paused(true);
        let _ = crate::native::begin_hotkey_capture(ctx);
        ctx.request_repaint();
    }

    pub(crate) fn cancel_hotkey_recording(&mut self) {
        if !self.recording_hotkey {
            return;
        }
        self.recording_hotkey = false;
        self.recording_modifiers = 0;
        crate::native::end_hotkey_capture();
        self.native.set_hotkey_paused(false);
    }

    pub(crate) fn apply_hotkey(&mut self, hotkey: Hotkey) {
        self.recording_hotkey = false;
        self.recording_modifiers = 0;
        crate::native::end_hotkey_capture();
        self.error = None;
        self.draft = hotkey;
        self.applying = true;
        self.native.set_hotkey(hotkey);
    }

    pub(crate) fn apply_repeat_hotkey(&mut self, hotkey: Option<Hotkey>) {
        self.recording_hotkey = false;
        self.recording_modifiers = 0;
        crate::native::end_hotkey_capture();
        self.error = None;
        self.applying_repeat = true;
        self.native.set_repeat_hotkey(hotkey);
    }

    fn finish_captured_hotkey(&mut self, hotkey: Hotkey) {
        match self.recording_target {
            HotkeyTarget::Capture => self.apply_hotkey(hotkey),
            HotkeyTarget::Repeat => self.apply_repeat_hotkey(Some(hotkey)),
        }
    }

    pub(crate) fn poll_hotkey_recording(&mut self, ctx: &egui::Context) {
        if !self.recording_hotkey {
            return;
        }
        if self.page != Page::Settings || !self.settings {
            self.cancel_hotkey_recording();
            return;
        }
        let poll = crate::native::poll_hotkey_capture();
        if let Some(event) = poll.event {
            match event {
                crate::native::HotkeyCaptureEvent::Captured(hotkey) => {
                    self.finish_captured_hotkey(hotkey);
                }
                crate::native::HotkeyCaptureEvent::Cancelled => {
                    self.cancel_hotkey_recording();
                }
            }
            return;
        }
        if poll.attached {
            self.recording_modifiers = poll.live_modifiers;
            return;
        }
        // Fallback when no native Win32 main HWND is attached (e.g. headless unit tests).
        let mut captured = None;
        let mut cancelled = false;
        let live_mods = ctx.input(|i| {
            let mods = crate::native::egui_modifiers_to_win32(i.modifiers);
            for event in &i.events {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    let ev_mods = crate::native::egui_modifiers_to_win32(*modifiers);
                    if *key == egui::Key::Escape && ev_mods == 0 {
                        cancelled = true;
                        break;
                    }
                    if let Some(vk) = crate::native::egui_key_to_vk(*key)
                        && Hotkey::is_valid_key(vk)
                    {
                        captured = Some(Hotkey {
                            modifiers: ev_mods & Hotkey::MOD_MASK,
                            key: vk,
                        });
                        break;
                    }
                }
            }
            mods
        });
        if cancelled {
            self.cancel_hotkey_recording();
        } else if let Some(hotkey) = captured {
            self.finish_captured_hotkey(hotkey);
        } else {
            self.recording_modifiers = live_mods;
        }
    }

    fn persist(&mut self) {
        if let Err(error) = self.config.save() {
            tracing::error!(%error, "settings write failed");
            self.error = Some(
                crate::i18n::Strings::new(self.config.lang)
                    .err_save_settings()
                    .into(),
            );
        }
    }

    fn settings_ui(&mut self, ctx: &egui::Context) {
        let mut close = false;
        let want_focus = self.focus_main;
        let s = crate::i18n::Strings::new(self.config.lang);
        let page_title = match self.page {
            Page::Album => s.tab_album(),
            Page::Editor => s.tab_editor(),
            Page::Settings => s.tab_settings(),
        };
        let title = format!("{}{page_title}", crate::native::MAIN_WINDOW_PREFIX);
        let mut builder = egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([1020.0, 660.0])
            .with_min_inner_size([680.0, 460.0])
            .with_resizable(true);
        if let Some(pos) = self.restore_window_pos {
            builder = builder.with_position(pos);
        }
        ctx.show_viewport_immediate(settings_id(), builder, |ctx, _| {
            self.perf.input(ctx);
            let (outer, minimized) =
                ctx.input(|i| (i.viewport().outer_rect, i.viewport().minimized));
            if let Some(rect) = outer
                && minimized != Some(true)
                && rect.width() > 0.0
                && rect.height() > 0.0
            {
                self.main_window_pos = Some(rect.min);
            }
            if want_focus {
                if minimized == Some(true) {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                }
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                if !self.quitting() && self.page == Page::Album {
                    self.album.refresh(self.config.save_folder(), ctx, false);
                }
            }
            if self.applied_window_theme != Some(self.config.light_theme) {
                ctx.send_viewport_cmd(ViewportCommand::SetTheme(if self.config.light_theme {
                    egui::SystemTheme::Light
                } else {
                    egui::SystemTheme::Dark
                }));
                self.applied_window_theme = Some(self.config.light_theme);
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            if !close {
                ui::show(self, ctx);
            }
        });
        self.perf.painted(ctx);
        if want_focus && self.settings {
            self.focus_main = false;
            if !close {
                crate::native::focus_main_window();
            }
        }
        if close {
            self.cancel_hotkey_recording();
            self.settings = false;
            self.editor_discard = None;
            self.album.cancel_delete();
            ctx.request_repaint();
        }
    }

    fn pins_ui(&mut self, ctx: &egui::Context) {
        if self.pins.is_empty() {
            return;
        }
        if self.idle_power_mode {
            self.idle_power_mode = false;
            crate::native::set_idle_power_mode(false);
        }

        let i18n = Strings::new(self.config.lang);
        let light_theme = self.config.light_theme;
        let palette = capture_palette(light_theme);
        let menu_palette = ui::palette(light_theme);
        let pin_count = self.pins.len();

        let mut close_ids: Vec<u64> = Vec::new();
        let mut close_all = false;
        let mut copy_id: Option<u64> = None;
        let mut save_id: Option<u64> = None;
        let mut edit_id: Option<u64> = None;

        for pin in &mut self.pins {
            let scale = crate::native::monitor_scale(pin.initial_bounds);
            let init_pos = [
                pin.initial_bounds.x as f32 / scale,
                pin.initial_bounds.y as f32 / scale,
            ];
            let init_size = pin_logical_size(pin.width, pin.height, pin.zoom, scale);
            let level = if pin.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            };
            let builder = egui::ViewportBuilder::default()
                .with_title(&pin.title)
                .with_decorations(false)
                .with_transparent(pin.transparent)
                .with_resizable(false)
                .with_position(init_pos)
                .with_inner_size(init_size)
                .with_taskbar(false)
                .with_window_level(level)
                .with_visible(false);

            let mut resized = false;
            ctx.show_viewport_immediate(pin_id(pin.id), builder, |viewport_ctx, _| {
                self.perf.input(viewport_ctx);
                if pin.applied_theme != Some(light_theme) {
                    viewport_ctx.set_visuals(capture_visuals(palette));
                    viewport_ctx.style_mut(|style| {
                        style.spacing.button_padding = egui::vec2(6.0, 3.0);
                        style.spacing.interact_size.y = CAPTURE_ROW_H;
                        style.spacing.item_spacing = egui::vec2(4.0, 4.0);
                    });
                    pin.applied_theme = Some(light_theme);
                }

                if viewport_ctx.input(|i| i.viewport().close_requested()) {
                    close_ids.push(pin.id);
                }

                let popup_open = egui::Popup::is_any_open(viewport_ctx);
                let focused = viewport_ctx.input(|i| i.focused);

                if focused && !popup_open {
                    if viewport_ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close_ids.push(pin.id);
                    }
                    if viewport_ctx.input(|i| {
                        i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                            || (i.modifiers.command
                                && !i.modifiers.shift
                                && i.key_pressed(egui::Key::C))
                    }) {
                        copy_id = Some(pin.id);
                    }
                    if viewport_ctx.input(|i| {
                        i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::S)
                    }) {
                        save_id = Some(pin.id);
                    }
                    if viewport_ctx.input(|i| {
                        i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::E)
                    }) {
                        edit_id = Some(pin.id);
                    }
                    if viewport_ctx.input(|i| {
                        i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)
                    }) {
                        let next = step_pin_zoom(pin.zoom, 120.0);
                        if (next - pin.zoom).abs() > 1e-4 {
                            pin.zoom = next;
                            resized = true;
                        }
                    }
                    if viewport_ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
                        let next = step_pin_zoom(pin.zoom, -120.0);
                        if (next - pin.zoom).abs() > 1e-4 {
                            pin.zoom = next;
                            resized = true;
                        }
                    }
                    if viewport_ctx.input(|i| i.key_pressed(egui::Key::Num0))
                        && (pin.zoom - 1.0).abs() > 1e-3
                    {
                        pin.zoom = 1.0;
                        resized = true;
                    }
                }

                if !popup_open {
                    let (scroll_y, ctrl) =
                        viewport_ctx.input(|i| (i.raw_scroll_delta.y, i.modifiers.command));
                    if scroll_y != 0.0 {
                        if ctrl {
                            let delta = if scroll_y > 0.0 { 0.05 } else { -0.05 };
                            pin.opacity = (pin.opacity + delta).clamp(PIN_MIN_OPACITY, 1.0);
                        } else {
                            let next = step_pin_zoom(pin.zoom, scroll_y);
                            if next != pin.zoom {
                                if let Some((origin, cursor)) = viewport_ctx.input(|i| {
                                    Some((i.viewport().outer_rect?.min, i.pointer.hover_pos()?))
                                }) {
                                    let ppp = viewport_ctx.pixels_per_point();
                                    let before = pin_logical_size(pin.width, pin.height, pin.zoom, ppp);
                                    let after = pin_logical_size(pin.width, pin.height, next, ppp);
                                    viewport_ctx.send_viewport_cmd(ViewportCommand::OuterPosition(
                                        origin + cursor.to_vec2() * (egui::Vec2::splat(1.0) - after / before),
                                    ));
                                }
                                pin.zoom = next;
                                resized = true;
                            }
                        }
                    }
                }

                let win_hovered = viewport_ctx.input(|i| i.pointer.hover_pos().is_some());
                let mut img_drag_started = false;
                let mut img_dragged = false;
                let mut img_drag_delta = egui::Vec2::ZERO;
                let mut img_hovered = false;
                let mut win_rect = egui::Rect::ZERO;

                egui::CentralPanel::default().frame(egui::Frame::NONE).show(
                    viewport_ctx,
                    |ui| {
                        let rect = ui.max_rect();
                        win_rect = rect;
                        let resp = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                        ui.painter().image(
                            pin.texture.id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            if pin.transparent {
                                Color32::WHITE.gamma_multiply(pin.opacity)
                            } else {
                                Color32::WHITE
                            },
                        );

                        if win_hovered || focused {
                            ui.painter().rect_stroke(
                                rect,
                                0.0,
                                egui::Stroke::new(1.5_f32, with_alpha(palette.accent, 225)),
                                egui::StrokeKind::Inside,
                            );
                        } else {
                            ui.painter().rect_stroke(
                                rect,
                                0.0,
                                egui::Stroke::new(
                                    1.0_f32,
                                    Color32::from_rgba_unmultiplied(128, 134, 146, 155),
                                ),
                                egui::StrokeKind::Inside,
                            );
                        }

                        img_hovered = resp.hovered();
                        img_drag_started = resp.drag_started_by(egui::PointerButton::Primary);
                        img_dragged = resp.dragged_by(egui::PointerButton::Primary);
                        img_drag_delta = resp.drag_delta();

                        ui::compact_context_menu(&resp, 190.0, menu_palette, |ui| {
                            use ui::{UiIcon, context_menu_action, context_menu_separator};

                            let action = |ui: &mut egui::Ui, icon, text, shortcut| {
                                context_menu_action(ui, icon, text, shortcut, menu_palette)
                            };
                            if action(ui, UiIcon::Copy, i18n.copy_image(), Some("Ctrl+C")) {
                                copy_id = Some(pin.id);
                            }
                            if action(ui, UiIcon::Save, i18n.save(), Some("Ctrl+S")) {
                                save_id = Some(pin.id);
                            }
                            if action(ui, UiIcon::Editor, i18n.tab_editor(), Some("Ctrl+E")) {
                                edit_id = Some(pin.id);
                            }
                            context_menu_separator(ui);
                            if ui
                                .checkbox(&mut pin.always_on_top, i18n.pin_always_on_top())
                                .clicked()
                            {
                                ui.close();
                            }
                            let reset_zoom = ui
                                .add_enabled_ui((pin.zoom - 1.0).abs() > 0.01, |ui| {
                                    action(ui, UiIcon::Refresh, i18n.pin_zoom_reset(), None)
                                });
                            if reset_zoom.inner {
                                pin.zoom = 1.0;
                                resized = true;
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().button_padding.x = 4.0;
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(i18n.pin_opacity())
                                        .size(12.0)
                                        .color(menu_palette.muted),
                                );
                                for pct in [100u32, 80, 60, 40] {
                                    let val = pct as f32 / 100.0;
                                    let active = (pin.opacity - val).abs() < 0.05;
                                    if ui
                                        .selectable_label(active, format!("{pct}%"))
                                        .clicked()
                                    {
                                        pin.opacity = val;
                                        ui.close();
                                    }
                                }
                            });
                            context_menu_separator(ui);
                            if action(ui, UiIcon::Clear, i18n.pin_close(), None) {
                                close_ids.push(pin.id);
                            }
                            if pin_count > 1
                                && action(ui, UiIcon::Clear, i18n.pin_close_all(), None)
                            {
                                close_all = true;
                            }
                        });
                    },
                );

                let mut controls_rect: Option<egui::Rect> = None;
                if (win_hovered || popup_open) && win_rect.width() >= 34.0 && win_rect.height() >= 30.0
                {
                    let bar_area = egui::Area::new(egui::Id::new(("pin_controls", pin.id)))
                        .order(egui::Order::Foreground)
                        .movable(false)
                        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-6.0, 6.0))
                        .show(viewport_ctx, |ui| {
                            floating_surface_frame(palette, 4, egui::vec2(3.0, 3.0)).show(
                                ui,
                                |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 0.0);
                                        if win_rect.width() >= 66.0
                                            && pin_mini_btn(
                                                ui,
                                                Glyph::Pin,
                                                pin.always_on_top,
                                                false,
                                                i18n.pin_always_on_top(),
                                                palette,
                                            )
                                        {
                                            pin.always_on_top = !pin.always_on_top;
                                        }
                                        if win_rect.width() >= 98.0
                                            && pin_mini_btn(
                                                ui,
                                                Glyph::Copy,
                                                false,
                                                false,
                                                &format!("{} · Ctrl+C", i18n.copy_image()),
                                                palette,
                                            )
                                        {
                                            copy_id = Some(pin.id);
                                        }
                                        if win_rect.width() >= 156.0 {
                                            if pin_mini_btn(
                                                ui,
                                                Glyph::Save,
                                                false,
                                                false,
                                                i18n.save_tip(),
                                                palette,
                                            ) {
                                                save_id = Some(pin.id);
                                            }
                                            if pin_mini_btn(
                                                ui,
                                                Glyph::Studio,
                                                false,
                                                false,
                                                &format!("{} · Ctrl+E", i18n.tab_editor()),
                                                palette,
                                            ) {
                                                edit_id = Some(pin.id);
                                            }
                                        }
                                        if pin_mini_btn(
                                            ui,
                                            Glyph::Close,
                                            false,
                                            true,
                                            i18n.pin_close(),
                                            palette,
                                        ) {
                                            close_ids.push(pin.id);
                                        }
                                    });
                                },
                            );
                        });
                    controls_rect = Some(bar_area.response.rect);

                    let zoom_changed = (pin.zoom - 1.0).abs() > 0.01;
                    let opacity_changed = pin.opacity < 0.995;
                    if (zoom_changed || opacity_changed) && win_rect.width() >= 84.0 {
                        let status = match (zoom_changed, opacity_changed) {
                            (true, true) => format!(
                                "{:.0}% · {:.0}%",
                                pin.zoom * 100.0,
                                pin.opacity * 100.0
                            ),
                            (true, false) => format!("{:.0}%", pin.zoom * 100.0),
                            (false, true) => format!("{:.0}%", pin.opacity * 100.0),
                            (false, false) => String::new(),
                        };
                        egui::Area::new(egui::Id::new(("pin_badge", pin.id)))
                            .order(egui::Order::Foreground)
                            .interactable(false)
                            .movable(false)
                            .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(6.0, -6.0))
                            .show(viewport_ctx, |ui| {
                                floating_surface_frame(palette, 4, egui::vec2(6.0, 2.0)).show(
                                    ui,
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(status)
                                                .monospace()
                                                .size(10.5)
                                                .color(palette.text),
                                        );
                                    },
                                );
                            });
                    }
                }

                let over_controls = controls_rect.is_some_and(|r| {
                    viewport_ctx
                        .input(|i| i.pointer.latest_pos().is_some_and(|p| r.expand(2.0).contains(p)))
                });
                if !over_controls && !popup_open {
                    if img_hovered {
                        let down = viewport_ctx.input(|i| i.pointer.primary_down());
                        viewport_ctx.set_cursor_icon(if down {
                            egui::CursorIcon::Grabbing
                        } else {
                            egui::CursorIcon::Grab
                        });
                    }
                    if img_drag_started || (img_dragged && img_drag_delta.length_sq() > 0.0) {
                        viewport_ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }

                if resized {
                    let ppp = viewport_ctx.pixels_per_point();
                    let next_size = pin_logical_size(pin.width, pin.height, pin.zoom, ppp);
                    viewport_ctx.send_viewport_cmd(ViewportCommand::InnerSize(next_size));
                }
            });

            self.perf.painted(ctx);
            if !pin.placed {
                let _ = crate::native::place_pin_window(
                    &pin.title,
                    pin.initial_bounds,
                    pin.always_on_top,
                );
                pin.placed = true;
            }
            if !pin.shown {
                pin.shown = true;
                ctx.send_viewport_cmd_to(pin_id(pin.id), ViewportCommand::Visible(true));
                ctx.send_viewport_cmd_to(pin_id(pin.id), ViewportCommand::Focus);
                ctx.request_repaint();
            }
            if pin.always_on_top != pin.applied_topmost {
                pin.applied_topmost = pin.always_on_top;
                ctx.send_viewport_cmd_to(
                    pin_id(pin.id),
                    ViewportCommand::WindowLevel(if pin.always_on_top {
                        egui::WindowLevel::AlwaysOnTop
                    } else {
                        egui::WindowLevel::Normal
                    }),
                );
            }
            let target_alpha = (pin.opacity * 255.0).round().clamp(64.0, 255.0) as u8;
            if !pin.transparent && target_alpha != pin.applied_opacity {
                let _ = crate::native::set_pin_opacity(&pin.title, target_alpha);
                pin.applied_opacity = target_alpha;
            }
        }

        if let Some(id) = copy_id
            && let Some(pin) = self.pins.iter().find(|p| p.id == id)
        {
            self.export_pin_bgra(pin.bgra.clone(), pin.width, pin.height, Export::Copy);
        }
        if let Some(id) = save_id
            && let Some(pin) = self.pins.iter().find(|p| p.id == id)
        {
            self.export_pin_bgra(pin.bgra.clone(), pin.width, pin.height, Export::Save);
        }
        if let Some(id) = edit_id
            && self.editor_discard.is_none()
            && self.overlay.is_empty()
            && let Some(pin) = self.pins.iter().find(|p| p.id == id)
        {
            let action = ui::EditorDiscardAction::Pin((*pin.bgra).clone(), [pin.width, pin.height]);
            self.settings = true;
            self.page = Page::Editor;
            self.focus_main = true;
            ui::request_editor_action(self, action, ctx);
            ctx.request_repaint();
        }
        if close_all {
            self.pins.clear();
            self.idle_trim_frames = self.idle_trim_frames.max(2);
            ctx.request_repaint();
        } else if !close_ids.is_empty() {
            self.pins.retain(|p| !close_ids.contains(&p.id));
            self.idle_trim_frames = self.idle_trim_frames.max(2);
            ctx.request_repaint();
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.installs.is_none() {
            return; // Restart committed. Ignore queued capture and tray events during shutdown.
        }
        self.poll_updates(ctx);
        self.process_events(ctx);
        self.collect_exports(ctx);
        self.collect_image_jobs(ctx);
        let jobs = self.album.jobs()
            + self.capture_exports.len()
            + self.preparing_pins.len()
            + self.studio.jobs()
            + self.pending as usize;
        self.perf.active(
            self.settings
                || jobs > 0
                || !self.overlay.is_empty()
                || !self.pins.is_empty()
                || self.scroll_live.is_some(),
            jobs,
        );
        if self.quitting() {
            self.pins_ui(ctx);
            if self.advance_quit(ctx) {
                self.was_settings_open = true;
                self.settings_ui(ctx);
            }
            return;
        }
        self.receive_captures(ctx);
        self.update_countdown(ctx);
        self.update_scroll_live(ctx);
        self.poll_scroll_review(ctx);
        self.update_main_window(ctx);
        self.pins_ui(ctx);
        if std::mem::take(&mut self.install_requested)
            && self.can_install_update()
            && let Some(staged) = self.updater.take_ready()
            && let Some(installs) = self.installs.take()
        {
            match installs.send((staged, self.config.lang)) {
                Ok(()) => {
                    ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, ViewportCommand::Close);
                    return;
                }
                Err(mpsc::SendError((staged, _))) => {
                    self.installs = Some(installs);
                    self.updater = Updater::Available(
                        staged.release().clone(),
                        Some(crate::update::Failure::Worker),
                    );
                }
            }
        }
        if !self.overlay.is_empty() && self.editor_discard.is_none() {
            self.capture_viewports(ctx);
        }
        if self.focus_main && self.settings {
            ctx.request_repaint();
        }
        self.update_idle_state(ctx);
    }
}

/// The same pixel space can be a virtual desktop (negative origins, monitor DPI)
/// or a zoomed image inside the Studio canvas.
#[derive(Clone, Copy)]
struct DocumentView {
    origin: egui::Pos2,
    offset: (i32, i32),
    px_to_ui: f32,
}

impl DocumentView {
    fn document(self, pos: egui::Pos2) -> (i32, i32) {
        let delta = (pos - self.origin) / self.px_to_ui;
        (
            self.offset.0 + delta.x.round() as i32,
            self.offset.1 + delta.y.round() as i32,
        )
    }

    fn screen(self, pt: (i32, i32)) -> egui::Pos2 {
        self.origin
            + egui::vec2((pt.0 - self.offset.0) as f32, (pt.1 - self.offset.1) as f32)
                * self.px_to_ui
    }
}

struct CaptureInput {
    cursor_phys: Option<(i32, i32)>,
    changed: bool,
    window: Option<Region>,
    targets_x: Vec<i32>,
    targets_y: Vec<i32>,
}

impl CaptureInput {
    fn snap(&self, (x, y): (i32, i32)) -> (i32, i32) {
        (
            crate::native::snap_value(x, &self.targets_x, 6),
            crate::native::snap_value(y, &self.targets_y, 6),
        )
    }
}

struct CaptureHover {
    alt: bool,
    cursor: Option<(i32, i32)>,
    handle: Option<Handle>,
    shape_handle: Option<edit::ShapeHandle>,
    overlay_cursor: crate::native::OverlayCursor,
    over_existing_text: bool,
}

struct CaptureBars {
    monitor: Option<usize>,
    horizontal: Vec<BarEntry>,
    vertical: Vec<BarEntry>,
}

#[derive(Clone, Copy)]
struct Display {
    index: usize,
    bounds: Region,
    scale: f32,
}

impl Display {
    fn view(self) -> DocumentView {
        DocumentView {
            origin: egui::Pos2::ZERO,
            offset: (self.bounds.x, self.bounds.y),
            px_to_ui: 1.0 / self.scale,
        }
    }
}

fn selection_handles(sel: Region) -> [(Handle, i32, i32); 8] {
    [
        (Handle::TopLeft, sel.x, sel.y),
        (Handle::Top, sel.x + sel.width as i32 / 2, sel.y),
        (Handle::TopRight, sel.x + sel.width as i32, sel.y),
        (
            Handle::Right,
            sel.x + sel.width as i32,
            sel.y + sel.height as i32 / 2,
        ),
        (
            Handle::BottomRight,
            sel.x + sel.width as i32,
            sel.y + sel.height as i32,
        ),
        (
            Handle::Bottom,
            sel.x + sel.width as i32 / 2,
            sel.y + sel.height as i32,
        ),
        (Handle::BottomLeft, sel.x, sel.y + sel.height as i32),
        (Handle::Left, sel.x, sel.y + sel.height as i32 / 2),
    ]
}

impl App {
    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            if self.quitting()
                && matches!(
                    event,
                    Event::Activate
                        | Event::Toggle(_)
                        | Event::RepeatCapture(_)
                        | Event::DelayedCapture(_)
                        | Event::ScrollCapture
                        | Event::Settings
                        | Event::Album
                        | Event::Editor
                )
            {
                self.focus_main = true;
                continue;
            }
            match event {
                Event::Activate => {
                    self.restore_main_after_capture = false;
                    if self.pending || !self.overlay.is_empty() {
                        self.cancel();
                    }
                    if !self.settings {
                        self.settings = true;
                        if self.page == Page::Settings {
                            self.config.run_at_startup = crate::startup::is_set();
                        }
                        self.draft = self.hotkey.unwrap_or(self.config.hotkey);
                        self.folder_draft = self.config.save_dir.clone();
                    }
                    self.focus_main = true;
                    ctx.send_viewport_cmd_to(settings_id(), ViewportCommand::Focus);
                }
                Event::Toggle(at) => self.toggle_at(ctx, at),
                Event::RepeatCapture(at) => self.repeat_last_capture(ctx, at),
                Event::DelayedCapture(secs) => self.start_delayed_capture(ctx, secs, false),
                Event::ScrollCapture => self.start_scroll_capture_select(ctx),
                Event::Cancel => self.cancel(),
                Event::Settings => {
                    self.cancel();
                    self.settings = true;
                    self.page = Page::Settings;
                    self.config.run_at_startup = crate::startup::is_set();
                    self.draft = self.hotkey.unwrap_or(self.config.hotkey);
                    self.folder_draft = self.config.save_dir.clone();
                    self.focus_main = true;
                    ctx.send_viewport_cmd_to(settings_id(), ViewportCommand::Focus);
                }
                Event::Album => {
                    self.cancel();
                    self.settings = true;
                    self.page = Page::Album;
                    self.folder_draft = self.config.save_dir.clone();
                    self.draft = self.hotkey.unwrap_or(self.config.hotkey);
                    self.album.refresh(self.config.save_folder(), ctx, true);
                    self.focus_main = true;
                    ctx.send_viewport_cmd_to(settings_id(), ViewportCommand::Focus);
                }
                Event::Editor => {
                    self.cancel();
                    self.settings = true;
                    self.page = Page::Editor;
                    self.folder_draft = self.config.save_dir.clone();
                    self.draft = self.hotkey.unwrap_or(self.config.hotkey);
                    self.focus_main = true;
                    ctx.send_viewport_cmd_to(settings_id(), ViewportCommand::Focus);
                }
                Event::CaptureSaved => {
                    if self.settings {
                        self.album
                            .refresh_after_write(self.config.save_folder(), ctx);
                    }
                }
                Event::Quit => self.request_quit(ctx),
                Event::Hotkey(hotkey) => {
                    self.hotkey = hotkey;
                    if let Some(hk) = hotkey {
                        self.draft = hk;
                    }
                    if self.applying {
                        if let Some(hotkey) = hotkey {
                            self.config.hotkey = hotkey;
                            self.persist();
                        }
                        self.applying = false;
                    }
                }
                Event::RepeatHotkey(hotkey) => {
                    self.repeat_hotkey = hotkey;
                    if self.applying_repeat {
                        self.config.repeat_hotkey = hotkey;
                        self.persist();
                        self.applying_repeat = false;
                    }
                }
                Event::Error(error) => {
                    self.error = Some(error);
                    self.draft = self.hotkey.unwrap_or(self.config.hotkey);
                    self.applying = false;
                    self.applying_repeat = false;
                }
            }
        }
    }

    fn receive_captures(&mut self, ctx: &egui::Context) {
        while let Ok((generation, frame)) = self.frames.try_recv() {
            if generation != self.generation {
                continue;
            }
            self.pending = false;
            match frame {
                Ok(FrozenDesktop {
                    screens,
                    windows,
                    mut timing,
                }) => {
                    timing.received = Instant::now();
                    let mut raw_frames = Vec::with_capacity(screens.len());
                    let mut overlays = Vec::with_capacity(screens.len());
                    for (index, screen) in screens.into_iter().enumerate() {
                        let CapturedScreen { frame, image } = screen;
                        let bounds = frame.bounds;
                        raw_frames.push(frame);
                        overlays.push(Overlay {
                            bounds,
                            texture: ctx.load_texture(
                                format!("screen-{index}"),
                                image,
                                egui::TextureOptions::NEAREST,
                            ),
                            // Lazy allocation: only populated if user actually uses Blur tool!
                            blurs: Default::default(),
                            shown: false,
                            fitted_cursor: None,
                            applied_theme: None,
                            hwnd_bits: None,
                        });
                    }
                    let current_monitors: Vec<Region> =
                        raw_frames.iter().map(|f| f.bounds).collect();
                    self.raw_frames = Arc::new(raw_frames);
                    timing.queued = Instant::now();
                    self.overlay = overlays;
                    self.windows = windows;
                    self.timing = Some(timing);
                    if let Some(saved) = self.pending_repeat_region.take() {
                        if saved.matches_layout(&current_monitors) {
                            self.selection = Some(saved.region);
                            self.overlay_banner = None;
                        } else {
                            let msg = Strings::new(self.config.lang)
                                .layout_changed_no_repeat()
                                .to_owned();
                            self.selection = None;
                            self.overlay_banner = Some(msg.clone());
                            self.album.set_notice(msg);
                            Native::post(
                                self.native.hwnd_bits(),
                                crate::native::NOTIFY_LAYOUT_CHANGED,
                            );
                        }
                    } else if self.pending_scroll_select {
                        self.selection = None;
                        self.overlay_banner = Some(
                            Strings::new(self.config.lang)
                                .scroll_select_banner()
                                .to_owned(),
                        );
                    } else {
                        self.selection = None;
                        self.overlay_banner = None;
                    }
                    self.drag = DragState::Idle;
                    self.overlay_shape_drag = None;
                    self.editor = Editor::default();
                    self.editing = false;
                }
                Err(error) => {
                    tracing::error!(%error, "capture failed");
                    self.cancel();
                    self.native.error();
                }
            }
        }
    }

    fn update_main_window(&mut self, ctx: &egui::Context) {
        if self.settings {
            if self.idle_power_mode {
                self.idle_power_mode = false;
                crate::native::set_idle_power_mode(false);
            }
            self.was_settings_open = true;
            self.settings_ui(ctx);
        } else {
            self.restore_window_pos = self.main_window_pos;
            self.applied_window_theme = None;
            self.applied_ui_theme = None;
        }
        if self.was_settings_open && !self.settings {
            self.was_settings_open = false;
            if !self.restore_main_after_capture {
                self.album.release_idle_memory();
                self.studio.release_idle_memory();
                self.idle_trim_frames = self.idle_trim_frames.max(2);
                ctx.request_repaint();
            }
        }
    }

    fn update_idle_state(&mut self, ctx: &egui::Context) {
        let is_tray_idle = !self.settings
            && self.overlay.is_empty()
            && self.pins.is_empty()
            && self.countdown.is_none()
            && self.scroll_live.is_none()
            && !self.pending
            && !self.work_pending()
            && self.album.jobs() == 0
            && !matches!(
                self.updater,
                Updater::Checking(_) | Updater::Downloading(_, _, _)
            );

        if is_tray_idle {
            if !self.toolbar_warmed {
                self.toolbar_warmed = true;
                icons::warm_toolbar(ctx);
            }
            if self.idle_trim_frames > 0 {
                self.idle_trim_frames -= 1;
                if self.idle_trim_frames > 0 {
                    // Run one extra frame so egui_glow processes textures_delta.free before trimming.
                    ctx.request_repaint();
                } else {
                    crate::native::trim_working_set();
                }
            }
            if !self.idle_power_mode {
                self.idle_power_mode = true;
                crate::native::set_idle_power_mode(true);
                if self.idle_trim_frames == 0 {
                    crate::native::trim_working_set();
                }
            }
            if crate::capture::has_cached_contexts() {
                let now = std::time::Instant::now();
                if let Some(at) = self.dxgi_idle_evict_at {
                    if now >= at {
                        self.dxgi_idle_evict_at = None;
                        crate::capture::release_idle_contexts();
                        crate::native::trim_working_set();
                    } else {
                        ctx.request_repaint_after(at.saturating_duration_since(now));
                    }
                } else {
                    let wait = std::time::Duration::from_secs(90);
                    self.dxgi_idle_evict_at = Some(now + wait);
                    ctx.request_repaint_after(wait);
                }
            } else {
                self.dxgi_idle_evict_at = None;
            }
        } else {
            self.dxgi_idle_evict_at = None;
            if self.idle_power_mode {
                self.idle_power_mode = false;
                crate::native::set_idle_power_mode(false);
            }
        }
    }

    fn capture_input(&mut self) -> CaptureInput {
        let cursor_phys = crate::native::cursor_pos();
        let free = crate::native::free_selection();
        let pointer = cursor_phys.map(|pt| (pt, free));
        let changed = self.last_pointer != pointer;
        self.last_pointer = pointer;
        let cached_win = cursor_phys.and_then(|pt| crate::native::window_at(&self.windows, pt));

        let mut targets_x = Vec::with_capacity(self.overlay.len() * 2 + 2);
        let mut targets_y = Vec::with_capacity(self.overlay.len() * 2 + 2);
        if !free {
            for ov in &self.overlay {
                targets_x.push(ov.bounds.x);
                targets_x.push(ov.bounds.x + ov.bounds.width as i32);
                targets_y.push(ov.bounds.y);
                targets_y.push(ov.bounds.y + ov.bounds.height as i32);
            }
        }
        if !free && let Some(win) = cached_win {
            targets_x.push(win.x);
            targets_x.push(win.x + win.width as i32);
            targets_y.push(win.y);
            targets_y.push(win.y + win.height as i32);
        }

        let clip_selection = |selection| {
            clip_capture_selection(selection, self.raw_frames.iter().map(|frame| frame.bounds))
        };
        let window = cached_win
            .and_then(clip_selection)
            .filter(|r| r.width >= 8 && r.height >= 8);

        CaptureInput {
            cursor_phys,
            changed,
            window,
            targets_x,
            targets_y,
        }
    }

    fn capture_viewports(&mut self, ctx: &egui::Context) {
        if self.idle_power_mode {
            self.idle_power_mode = false;
            crate::native::set_idle_power_mode(false);
        }
        let input = self.capture_input();
        let mut actions = ToolbarActions::default();
        let toolbar_monitor = self
            .selection
            .filter(|_| matches!(self.drag, DragState::Idle))
            .filter(|s| s.width >= 8 && s.height >= 8)
            .and_then(|sel| {
                select_toolbar_monitor(&self.overlay, sel, self.config.capture_toolbar.corner)
            });
        let (bar_h_entries, bar_v_entries) = toolbar_monitor
            .map(|_| {
                build_capture_bar_entries(&self.config.capture_toolbar, self.editor.selected.is_some())
            })
            .unwrap_or_default();

        let bars = CaptureBars {
            monitor: toolbar_monitor,
            horizontal: bar_h_entries,
            vertical: bar_v_entries,
        };
        let mut all_visible = true;
        let monitor_count = self.overlay.len();

        // Apply the drag on its originating viewport before painting the other
        // monitors, including when the pointer has crossed a monitor boundary.
        let first = if monitor_count > 1 && !matches!(self.drag, DragState::Idle) {
            (0..monitor_count)
                .find(|&i| ctx.viewport_for(overlay_id(i), |v| v.input.pointer.primary_down()))
                .unwrap_or(0)
        } else {
            0
        };
        for (position, index) in (first..monitor_count).chain(0..first).enumerate() {
            let bounds = &self.overlay[index].bounds;
            let title = format!("XScreen · Display {} · Capture", index + 1);
            let scale = crate::native::monitor_scale(*bounds);
            let mut want_overlay_cursor = crate::native::OverlayCursor::Default;

            let display = Display {
                index,
                bounds: *bounds,
                scale,
            };
            let native_paste = self.overlay[index]
                .hwnd_bits
                .is_some_and(crate::native::take_paste_shortcut_for_hwnd);
            ctx.show_viewport_immediate(
                overlay_id(index),
                egui::ViewportBuilder::default()
                    .with_title(&title)
                    .with_decorations(false)
                    .with_transparent(false)
                    .with_resizable(false)
                    .with_position([bounds.x as f32 / scale, bounds.y as f32 / scale])
                    .with_inner_size([
                        (bounds.width as f32 + OVERLAY_BLEED) / scale,
                        (bounds.height as f32 + OVERLAY_BLEED) / scale,
                    ])
                    .with_taskbar(false)
                    .with_window_level(egui::WindowLevel::AlwaysOnTop)
                    .with_visible(false),
                |viewport_ctx, _| {
                    if !self.overlay[index].shown
                        && let Err(error) = crate::native::remove_overlay_frame(&title)
                    {
                        tracing::error!(%error, "overlay frame removal failed");
                    }
                    want_overlay_cursor = self.capture_display(
                        viewport_ctx,
                        display,
                        &input,
                        &bars,
                        native_paste,
                        &mut actions,
                    );
                },
            );

            let Overlay {
                shown,
                fitted_cursor,
                hwnd_bits,
                bounds,
                ..
            } = &mut self.overlay[index];
            if position + 1 == monitor_count
                && let Some(timing) = &mut self.timing
            {
                timing.uploaded.get_or_insert_with(Instant::now);
            }
            if !*shown || *fitted_cursor != Some(want_overlay_cursor) {
                if let Err(error) =
                    crate::native::fit_overlay(&title, *bounds, want_overlay_cursor, scale)
                {
                    tracing::error!(%error, "overlay placement failed");
                    actions.close = true;
                    self.native.error();
                } else {
                    *fitted_cursor = Some(want_overlay_cursor);
                }
            }
            if hwnd_bits.is_none() {
                *hwnd_bits = crate::native::attach_paste_shortcut_hook(&title, ctx);
            }
            if self.timing.is_some()
                && !actions.close
                && !crate::native::reveal_overlay(&title, !*shown)
            {
                all_visible = false;
            }
            if !*shown {
                *shown = true;
                ctx.send_viewport_cmd_to(overlay_id(index), ViewportCommand::Visible(true));
                if index == 0 {
                    ctx.send_viewport_cmd_to(overlay_id(index), ViewportCommand::Focus);
                }
                ctx.request_repaint();
            }
        }
        self.perf.painted(ctx);
        if let Some(timing) = &mut self.timing {
            if all_visible && !actions.close {
                let bytes = self.raw_frames.iter().map(|f| f.bgra.len()).sum();
                self.perf.visible(
                    self.timing.take().unwrap(),
                    self.overlay.len(),
                    bytes,
                    self.windows.len(),
                );
            } else if timing.received.elapsed() < Duration::from_secs(2) {
                ctx.request_repaint_after(Duration::from_millis(8));
            } else {
                self.timing = None;
                tracing::error!("overlay visibility timeout");
            }
        }

        self.apply_capture_actions(ctx, actions);
    }

    fn apply_capture_actions(&mut self, ctx: &egui::Context, actions: ToolbarActions) {
        let ToolbarActions {
            scroll_region,
            open_studio,
            pin,
            copy,
            save,
            close,
            edit_action,
        } = actions;
        if let Some(region) = scroll_region {
            let first = Frame::compose(&self.raw_frames, region);
            self.begin_scroll_live(region, first, ctx);
        } else if open_studio {
            self.open_selection_in_editor(ctx);
        } else if pin {
            self.pin_selection(ctx);
        } else if let Some(target) =
            Export::targets(copy, save || (copy && self.config.copy_and_save))
        {
            self.export_selection(target);
        } else if close {
            self.cancel();
            ctx.request_repaint();
        } else if let Some(action) = edit_action {
            match action {
                EditAction::Undo => {
                    self.editor.commit_text();
                    self.editor.undo();
                }
                EditAction::Redo => {
                    self.editor.commit_text();
                    self.editor.redo();
                }
                EditAction::DeleteSelected => {
                    self.editor.commit_text();
                    self.editor.delete_selected();
                }
                EditAction::CopySelected => {
                    self.editor.copy_selected();
                }
                EditAction::PasteCopied => {
                    self.editor.commit_text();
                    if self.editor.paste_copied_in(self.selection) {
                        self.editing = true;
                    }
                }
                EditAction::SelectAll => {
                    self.editor.commit_text();
                    if self.editor.select_all() {
                        self.editing = true;
                    }
                }
                EditAction::Group => {
                    self.editor.group_selected();
                }
                EditAction::Ungroup => {
                    self.editor.ungroup_selected();
                }
                EditAction::ToggleLock => {
                    self.editor.toggle_lock_selected();
                }
                EditAction::LayerOrder(order) => {
                    self.editor.reorder_selected(order);
                }
                EditAction::Nudge(dx, dy) => {
                    self.editor.nudge_selected(dx, dy);
                }
            }
            ctx.request_repaint();
        }
    }

    fn capture_display(
        &mut self,
        viewport_ctx: &egui::Context,
        display: Display,
        input: &CaptureInput,
        bars: &CaptureBars,
        native_paste: bool,
        actions: &mut ToolbarActions,
    ) -> crate::native::OverlayCursor {
        let index = display.index;
        let bounds = &display.bounds;
        let scale = display.scale;
        let applied_theme = &mut self.overlay[index].applied_theme;
        self.perf.input(viewport_ctx);
        let text_layout = edit::TextLayout {
            ctx: viewport_ctx,
            px_to_ui: 1.0 / scale,
        };
        let popup_was_open = egui::Popup::is_any_open(viewport_ctx);
        let palette = capture_palette(self.config.light_theme);
        if *applied_theme != Some(self.config.light_theme) {
            viewport_ctx.set_visuals(capture_visuals(palette));
            viewport_ctx.style_mut(|style| {
                style.visuals.panel_fill = Color32::TRANSPARENT;
                style.spacing.button_padding = egui::vec2(6.0, 3.0);
                style.spacing.interact_size.y = CAPTURE_ROW_H;
                style.spacing.item_spacing = egui::vec2(4.0, 4.0);
            });
            *applied_theme = Some(self.config.light_theme);
        }

        self.capture_shortcuts(viewport_ctx, native_paste, popup_was_open, actions);
        let hover = self.capture_pointer(viewport_ctx, display, input, popup_was_open, actions);
        let blurs = &mut self.overlay[index].blurs;
        if let Some(raw_frame) = self.raw_frames.get(index) {
            blurs.sync(viewport_ctx, *bounds, &raw_frame.bgra, &self.editor, true);
        }

        let alt = hover.alt;
        let window = input.window;
        let active_selection = match self.drag {
            DragState::Creating { preview, .. } => preview.or(self.selection),
            DragState::Idle if alt => window.or(self.selection),
            _ => self.selection,
        };

        let bar_h_entries = &bars.horizontal;
        let bar_v_entries = &bars.vertical;
        let bar_h_key = bar_entries_key(bar_h_entries);
        let bar_v_key = bar_entries_key(bar_v_entries);
        let toolbar_layout =
            if matches!(self.drag, DragState::Idle) && !alt && bars.monitor == Some(index) {
                self.perf.toolbar();
                self.selection
                    .filter(|s| s.width >= 8 && s.height >= 8)
                    .map(|sel| {
                        let local = (
                            (sel.x - bounds.x) as f32 / scale,
                            (sel.y - bounds.y) as f32 / scale,
                            sel.width as f32 / scale,
                            sel.height as f32 / scale,
                        );
                        let screen = (bounds.width as f32 / scale, bounds.height as f32 / scale);
                        let h_size = (!bar_h_entries.is_empty()).then(|| {
                            self.toolbar_h_measured
                                .filter(|(k, _)| *k == bar_h_key)
                                .map(|(_, sz)| (sz.x, sz.y))
                                .unwrap_or_else(|| estimate_bar_size(bar_h_entries, false))
                        });
                        let v_size = (!bar_v_entries.is_empty()).then(|| {
                            self.toolbar_v_measured
                                .filter(|(k, _)| *k == bar_v_key)
                                .map(|(_, sz)| (sz.x, sz.y))
                                .unwrap_or_else(|| estimate_bar_size(bar_v_entries, true))
                        });
                        compute_capture_bars_layout(
                            local,
                            screen,
                            self.config.capture_toolbar.corner,
                            h_size,
                            v_size,
                            8.0,
                        )
                    })
            } else {
                None
            };
        let mut toolbar_rects = Vec::with_capacity(2);
        if let Some(layout) = toolbar_layout {
            if let Some(r) = layout.horizontal {
                toolbar_rects.push(r);
            }
            if let Some(r) = layout.vertical {
                toolbar_rects.push(r);
            }
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(viewport_ctx, |ui| {
                self.paint_capture(
                    ui,
                    display,
                    &hover,
                    active_selection,
                    &toolbar_rects,
                    palette,
                );
            });
        let i18n = Strings::new(self.config.lang);
        if matches!(self.drag, DragState::Idle)
            && self
                .selection
                .is_some_and(|s| s.width >= 8 && s.height >= 8)
        {
            let screen = (bounds.width as f32 / scale, bounds.height as f32 / scale);
            if let Some(layout) = toolbar_layout {
                for (vertical, rect, entries, key, measured) in [
                    (
                        false,
                        layout.horizontal,
                        bar_h_entries,
                        bar_h_key,
                        &mut self.toolbar_h_measured,
                    ),
                    (
                        true,
                        layout.vertical,
                        bar_v_entries,
                        bar_v_key,
                        &mut self.toolbar_v_measured,
                    ),
                ] {
                    let Some(rect) = rect else { continue };
                    let id = if vertical { "tools_v" } else { "tools_h" };
                    let tools = egui::Area::new(egui::Id::new((id, index)))
                        .order(egui::Order::Foreground)
                        .movable(false)
                        .fixed_pos(rect.min)
                        .pivot(egui::Align2::LEFT_TOP)
                        .show(viewport_ctx, |ui| {
                            let shadow_idx = ui.painter().add(egui::Shape::Noop);
                            let resp = floating_surface_frame(
                                palette,
                                TOOLBAR_RADIUS,
                                egui::vec2(TOOLBAR_PAD, TOOLBAR_PAD),
                            )
                            .show(ui, |ui| {
                                render_capture_bar_entries(
                                    ui,
                                    entries,
                                    vertical,
                                    &mut self.editor,
                                    &mut self.editing,
                                    &i18n,
                                    palette,
                                    actions,
                                );
                            });
                            ui.painter().set(
                                shadow_idx,
                                contact_shadow_shape(resp.response.rect, TOOLBAR_RADIUS, palette),
                            );
                        });

                    *measured = Some((key, tools.response.rect.size()));
                }
            }
            if let Some(at) = self.editor.text_at
                && let Some(center_y) = self.editor.text_vertical_center(text_layout)
                && bounds.x <= at.0
                && at.0 < bounds.x + bounds.width as i32
                && bounds.y <= center_y
                && center_y < bounds.y + bounds.height as i32
            {
                self.editor.sync_text_origin(text_layout);
                let at = self.editor.text_at.unwrap_or(at);
                let font = self.editor.text_size() / scale;
                let ink = self.editor.color;
                let ink = Color32::from_rgba_unmultiplied(ink.r, ink.g, ink.b, ink.a);
                let pos = display.view().screen(at);
                if viewport_ctx
                    .input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
                {
                    self.editor.commit_text();
                } else {
                    let out = studio::live_text_input(
                        viewport_ctx,
                        egui::Id::new(("text", index, self.editor.text_session_id)),
                        pos,
                        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(screen.0, screen.1)),
                        1.0 / scale,
                        &mut self.editor.text,
                        font,
                        ink,
                        palette.accent,
                        i18n.text_placeholder(),
                    );
                    if out.drag_delta_px != (0, 0) {
                        let min_x = bounds.x;
                        let max_x = bounds.x + (bounds.width as i32).saturating_sub(1);
                        let min_y = bounds.y;
                        let max_y = bounds.y + (bounds.height as i32).saturating_sub(1);
                        let clamped_dx =
                            (at.0.saturating_add(out.drag_delta_px.0)).clamp(min_x, max_x) - at.0;
                        let clamped_dy = (center_y.saturating_add(out.drag_delta_px.1))
                            .clamp(min_y, max_y)
                            - center_y;
                        self.editor.translate_active_text(clamped_dx, clamped_dy);
                        viewport_ctx.request_repaint();
                    }
                    out.ensure_focus(viewport_ctx, self.editor.text_at.is_some());
                }
            }
        }

        hover.overlay_cursor
    }

    fn capture_shortcuts(
        &mut self,
        viewport_ctx: &egui::Context,
        native_paste: bool,
        popup_was_open: bool,
        actions: &mut ToolbarActions,
    ) {
        let focused = viewport_ctx.input(|i| i.focused);
        if viewport_ctx.input(|i| i.viewport().close_requested()) {
            actions.close = true;
        }
        if focused
            && !popup_was_open
            && viewport_ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            if self.editor.text_at.is_some() {
                self.editor.commit_text();
            } else if self.editor.draft.is_some() {
                self.editor.cancel_draft();
                self.editing = false;
            } else if self.editor.selected.is_some() {
                self.editor.select_shape_index(None);
            } else if self.editing {
                self.editing = false;
            } else {
                actions.close = true;
            }
        }
        if self.pending_scroll_select {
            return;
        }
        if focused
            && !popup_was_open
            && self.editor.text_at.is_none()
            && viewport_ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
        {
            if self.editor.selection_count() == 1
                && let Some(sel_idx) = self.editor.selected
                && !self.editor.is_locked(sel_idx)
                && matches!(self.editor.shapes.get(sel_idx), Some(Shape::Text { .. }))
            {
                self.editing = true;
                self.editor.begin_edit_existing_text(sel_idx);
            } else {
                actions.copy = true;
            }
        }
        if focused && self.editor.text_at.is_none() {
            if self.editor.selection_count() == 1
                && let Some(sel_idx) = self.editor.selected
                && !self.editor.is_locked(sel_idx)
                && matches!(self.editor.shapes.get(sel_idx), Some(Shape::Text { .. }))
                && viewport_ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2))
            {
                self.editing = true;
                self.editor.begin_edit_existing_text(sel_idx);
            }
            if !popup_was_open
                && !egui::Popup::is_any_open(viewport_ctx)
                && viewport_ctx.input(|i| {
                    i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                        || (i.modifiers.command
                            && !i.modifiers.shift
                            && i.key_pressed(egui::Key::C))
                })
            {
                if self.editor.selected.is_some() {
                    actions.edit_action = Some(EditAction::CopySelected);
                } else if self
                    .selection
                    .is_some_and(|s| s.width >= 8 && s.height >= 8)
                {
                    actions.copy = true;
                }
            }
            if !popup_was_open
                && !egui::Popup::is_any_open(viewport_ctx)
                && (native_paste
                    || viewport_ctx.input(|i| {
                        i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))
                            || (i.modifiers.command
                                && !i.modifiers.shift
                                && i.key_pressed(egui::Key::V))
                    }))
                && self.editor.has_copied_shape()
            {
                actions.edit_action = Some(EditAction::PasteCopied);
            }
            if viewport_ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                actions.save = true;
                actions.copy |= viewport_ctx.input(|i| i.modifiers.shift);
            }
            if viewport_ctx
                .input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::E))
            {
                actions.open_studio = true;
            }
            if viewport_ctx
                .input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::P))
            {
                actions.pin = true;
            }
            if viewport_ctx
                .input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                && self.editor.selected.is_some()
            {
                actions.edit_action = Some(EditAction::DeleteSelected);
            }
            if viewport_ctx
                .input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::A))
                && !self.editor.shapes.is_empty()
            {
                actions.edit_action = Some(EditAction::SelectAll);
            }
            if viewport_ctx
                .input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::G))
            {
                actions.edit_action = Some(EditAction::Ungroup);
            } else if viewport_ctx
                .input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::G))
            {
                actions.edit_action = Some(EditAction::Group);
            }
            if viewport_ctx
                .input(|i| i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::L))
                && self.editor.selection_count() > 0
            {
                actions.edit_action = Some(EditAction::ToggleLock);
            }
            if viewport_ctx.input(|i| {
                i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::CloseBracket)
            }) {
                actions.edit_action = Some(EditAction::LayerOrder(edit::LayerOrder::Front));
            } else if viewport_ctx.input(|i| {
                i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::CloseBracket)
            }) {
                actions.edit_action = Some(EditAction::LayerOrder(edit::LayerOrder::Forward));
            }
            if viewport_ctx.input(|i| {
                i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::OpenBracket)
            }) {
                actions.edit_action = Some(EditAction::LayerOrder(edit::LayerOrder::Back));
            } else if viewport_ctx.input(|i| {
                i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::OpenBracket)
            }) {
                actions.edit_action = Some(EditAction::LayerOrder(edit::LayerOrder::Backward));
            }
            if self.editor.selection_count() > 0 {
                let step = if viewport_ctx.input(|i| i.modifiers.shift) {
                    10
                } else {
                    1
                };
                let (mut dx, mut dy) = (0, 0);
                if viewport_ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                    dx -= step;
                }
                if viewport_ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    dx += step;
                }
                if viewport_ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    dy -= step;
                }
                if viewport_ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    dy += step;
                }
                if (dx, dy) != (0, 0) {
                    actions.edit_action = Some(EditAction::Nudge(dx, dy));
                }
            }
            if viewport_ctx
                .input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z) && !i.modifiers.shift)
            {
                actions.edit_action = Some(EditAction::Undo);
            }
            if self.editor.can_redo()
                && viewport_ctx.input(|i| {
                    i.modifiers.command
                        && (i.key_pressed(egui::Key::Y)
                            || (i.key_pressed(egui::Key::Z) && i.modifiers.shift))
                })
            {
                actions.edit_action = Some(EditAction::Redo);
            }
        }

        if native_paste
            && !focused
            && !popup_was_open
            && !egui::Popup::is_any_open(viewport_ctx)
            && self.editor.text_at.is_none()
            && self.editor.has_copied_shape()
        {
            actions.edit_action = Some(EditAction::PasteCopied);
        }
    }

    fn capture_pointer(
        &mut self,
        viewport_ctx: &egui::Context,
        display: Display,
        input: &CaptureInput,
        popup_was_open: bool,
        actions: &mut ToolbarActions,
    ) -> CaptureHover {
        let bounds = &display.bounds;
        let scale = display.scale;
        let cursor_phys = input.cursor_phys;
        let window = input.window;
        let changed = input.changed;
        let mut overlay_cursor = crate::native::OverlayCursor::Default;
        let mut over_existing_text = false;
        let text_layout = edit::TextLayout {
            ctx: viewport_ctx,
            px_to_ui: 1.0 / scale,
        };
        let alt = viewport_ctx.input(|i| i.modifiers.alt);

        let physical = |pos| display.view().document(pos);
        let (press, release, shift) = viewport_ctx.input(|i| {
            let release = edit::primary_event(i, false);
            (
                edit::primary_event(i, true).map(|e| physical(e.0)),
                release.map(|e| physical(e.0)),
                release.map_or(i.modifiers.shift, |e| e.1),
            )
        });
        let hit_pos = press.or(cursor_phys);
        let drag_pos = release.or(cursor_phys);
        let ui_hit = capture_ui_hit(viewport_ctx, popup_was_open);
        let primary_pressed = viewport_ctx.input(|i| i.pointer.primary_pressed());
        let secondary_clicked = viewport_ctx.input(|i| i.pointer.secondary_clicked());
        let primary_down = viewport_ctx.input(|i| i.pointer.primary_down());
        let primary_released = viewport_ctx.input(|i| i.pointer.primary_released());
        let scroll = viewport_ctx.input(|i| i.raw_scroll_delta.y);
        let double_click = viewport_ctx.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        });

        let is_cursor_on_this_monitor = if let Some((cx, cy)) = hit_pos {
            bounds.x <= cx
                && cx < bounds.x + bounds.width as i32
                && bounds.y <= cy
                && cy < bounds.y + bounds.height as i32
        } else {
            false
        };

        let mut hovered_obj_handle = None;

        if is_cursor_on_this_monitor
            && !ui_hit
            && let Some((cx, cy)) = hit_pos
        {
            let hovered_sel_handle = self.selection.and_then(|s| hit_test_handle(s, cx, cy, 8));
            let is_inside_sel = self.selection.is_some_and(|s| {
                s.x <= cx && cx < s.x + s.width as i32 && s.y <= cy && cy < s.y + s.height as i32
            });

            // Right-click any drawn shape on overlay to select it immediately!
            let hit_tol = (6.5 * scale).max(4.0);
            let hovered_obj = if is_inside_sel
                && (secondary_clicked
                    || (self.editing
                        && self.editor.tool == Tool::Select
                        && self.overlay_shape_drag.is_none()))
            {
                self.editor.shapes.hit((cx, cy), hit_tol, text_layout)
            } else {
                None
            };
            let hovered_text = if is_inside_sel
                && self.editing
                && self.editor.tool == Tool::Text
                && self.editor.text_at.is_none()
                && self.overlay_shape_drag.is_none()
            {
                edit::hit_text(&self.editor.shapes, (cx, cy), text_layout)
            } else {
                None
            };
            over_existing_text = hovered_text.is_some();
            if secondary_clicked {
                if is_inside_sel
                    && let Some(hit_idx) = hovered_obj
                {
                    self.editor.commit_text();
                    self.editor.select_tool(Tool::Select);
                    if !self.editor.is_selected(hit_idx) {
                        self.editor.select_shape_index(Some(hit_idx));
                    }
                    self.editing = true;
                } else if self.editor.text_at.is_some() {
                    self.editor.commit_text();
                    viewport_ctx.request_repaint();
                }
            }

            hovered_obj_handle = if self.editor.selection_count() == 1 {
                self.editor
                    .selected
                    .filter(|&i| !self.editor.is_locked(i))
                    .and_then(|i| self.editor.shapes.get(i))
                    .and_then(|sh| {
                        edit::hit_shape_handle(sh, (cx, cy), (8.0 * scale) as i32, text_layout)
                    })
            } else {
                None
            };

            if self.editor.text_at.is_some() {
                viewport_ctx.set_cursor_icon(egui::CursorIcon::Default);
            } else if let Some(oh) = hovered_obj_handle {
                viewport_ctx.set_cursor_icon(studio::cursor_for_shape_handle(oh));
            } else if let Some(handle) = hovered_sel_handle {
                viewport_ctx.set_cursor_icon(cursor_for_handle(handle));
            } else if self.editing {
                if self.editor.tool == Tool::Select {
                    viewport_ctx.set_cursor_icon(
                        if hovered_obj.is_some() || self.overlay_shape_drag.is_some() {
                            egui::CursorIcon::Move
                        } else {
                            egui::CursorIcon::Default
                        },
                    );
                } else if self.editor.tool == Tool::Text {
                    if self.overlay_shape_drag.is_some() {
                        viewport_ctx.set_cursor_icon(egui::CursorIcon::Move);
                    } else if is_inside_sel && over_existing_text {
                        viewport_ctx.set_cursor_icon(egui::CursorIcon::Text);
                    } else if is_inside_sel {
                        viewport_ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                        overlay_cursor = crate::native::OverlayCursor::TextPinpoint;
                    } else {
                        viewport_ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                        overlay_cursor = crate::native::OverlayCursor::Crosshair;
                    }
                } else {
                    viewport_ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                    overlay_cursor = crate::native::OverlayCursor::Crosshair;
                }
            } else if is_inside_sel
                && matches!(self.drag, DragState::Idle | DragState::Moving { .. })
            {
                viewport_ctx.set_cursor_icon(egui::CursorIcon::Move);
            } else {
                viewport_ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                overlay_cursor = crate::native::OverlayCursor::Crosshair;
            }

            if primary_pressed {
                if let Some(handle) = hovered_obj_handle {
                    self.overlay_shape_drag = ShapeDrag::handle(&mut self.editor, handle, (cx, cy));
                } else if let Some(handle) = hovered_sel_handle {
                    if let Some(origin) = self.selection {
                        self.editor.commit_text();
                        self.editing = false;
                        self.drag = DragState::Resizing {
                            handle,
                            start_mouse: (cx, cy),
                            origin,
                        };
                    }
                } else if self.editing && is_inside_sel {
                    self.overlay_shape_drag = ShapeDrag::press(
                        &mut self.editor,
                        (cx, cy),
                        true,
                        hovered_obj,
                        text_layout,
                        shift,
                    );
                } else if self.editor.text_at.is_some() {
                    // Clicking outside the capture selection while typing commits and closes
                    // the live text box without starting a new selection drag.
                    self.editor.commit_text();
                    viewport_ctx.request_repaint();
                } else if alt {
                    if let Some(win) = window {
                        if self.pending_scroll_select {
                            if win.width >= 32 && win.height >= 32 {
                                actions.scroll_region = Some(win);
                            }
                            self.drag = DragState::Idle;
                            self.editing = false;
                        } else {
                            self.selection = Some(win);
                            self.drag = DragState::Idle;
                            self.editing = false;
                        }
                    }
                } else if is_inside_sel {
                    self.drag = DragState::Moving {
                        start_mouse: (cx, cy),
                        origin: self.selection.unwrap(),
                    };
                } else {
                    self.drag = DragState::Creating {
                        start: input.snap((cx, cy)),
                        start_cursor: (cx, cy),
                        preview: None,
                    };
                }
            }

            // Double-click fires on pointer release in egui, so handle it outside primary_pressed!
            if double_click && is_inside_sel && self.editor.text_at.is_none() {
                if self.editing {
                    if let Some(idx) = edit::hit_text(&self.editor.shapes, (cx, cy), text_layout)
                        && !self.editor.is_locked(idx)
                    {
                        self.editor.finish_drag();
                        self.overlay_shape_drag = None;
                        self.editor.begin_edit_existing_text(idx);
                    }
                } else if hovered_sel_handle.is_none() && matches!(self.drag, DragState::Idle) {
                    actions.copy = true;
                }
            }
        }

        let drag_input = primary_released || (primary_down && (changed || primary_pressed));
        if self.editing && drag_input && self.editor.draft.is_some() {
            if let Some(pt) = drag_pos {
                self.editor.update_draft(pt, shift, primary_released);
            }
            viewport_ctx.request_repaint();
        }

        if drag_input
            && let Some(sd) = &mut self.overlay_shape_drag
            && let Some((cx, cy)) = drag_pos
        {
            sd.update(&mut self.editor, (cx, cy), text_layout, shift);
            if matches!(sd, ShapeDrag::Rotating { .. }) {
                viewport_ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            viewport_ctx.request_repaint();
        }

        if primary_released && let Some(finished) = self.overlay_shape_drag.take() {
            finished.finish(&mut self.editor, self.editing);
        }

        if (self.editing || self.editor.text_at.is_some())
            && is_cursor_on_this_monitor
            && !popup_was_open
            && !egui::Popup::is_any_open(viewport_ctx)
            && (!ui_hit || self.editor.text_at.is_some())
            && adjust_capture_size_from_scroll(&mut self.editor, scroll)
        {
            viewport_ctx.request_repaint();
        }

        self.update_selection_drag(
            viewport_ctx,
            input,
            drag_pos,
            drag_input,
            primary_released,
            actions,
        );
        if primary_released && self.editor.draft.is_some() {
            self.editor.commit();
            viewport_ctx.request_repaint();
        }
        let hovered_handle = if !alt
            && self.editor.text_at.is_none()
            && matches!(self.drag, DragState::Idle)
            && is_cursor_on_this_monitor
            && !ui_hit
        {
            cursor_phys
                .and_then(|(cx, cy)| self.selection.and_then(|s| hit_test_handle(s, cx, cy, 8)))
        } else {
            None
        };

        CaptureHover {
            alt,
            cursor: cursor_phys.filter(|_| is_cursor_on_this_monitor && !ui_hit),
            handle: hovered_handle,
            shape_handle: hovered_obj_handle,
            overlay_cursor,
            over_existing_text,
        }
    }

    fn update_selection_drag(
        &mut self,
        viewport_ctx: &egui::Context,
        input: &CaptureInput,
        drag_pos: Option<(i32, i32)>,
        drag_input: bool,
        primary_released: bool,
        actions: &mut ToolbarActions,
    ) {
        let targets_x = &input.targets_x;
        let targets_y = &input.targets_y;
        let clip_selection = |selection| {
            clip_capture_selection(selection, self.raw_frames.iter().map(|frame| frame.bounds))
        };
        if drag_input
            && let DragState::Creating {
                start,
                start_cursor,
                preview,
            } = &mut self.drag
        {
            if let Some(cursor) = drag_pos {
                // Snapping can change between press and release even if the mouse didn't move.
                *preview = (cursor != *start_cursor)
                    .then(|| edit::norm_rect(*start, input.snap(cursor)))
                    .and_then(clip_selection)
                    .filter(|region| region.width >= 8 && region.height >= 8);
            }
        } else if drag_input
            && let Some((cx, cy)) = drag_pos
            && !matches!(self.drag, DragState::Idle)
            && !self.editing
        {
            match self.drag {
                DragState::Moving {
                    start_mouse,
                    origin,
                } => {
                    self.selection = clip_selection(Region {
                        x: if cx == start_mouse.0 {
                            origin.x
                        } else {
                            crate::native::snap_edge(
                                origin.x + cx - start_mouse.0,
                                origin.width,
                                targets_x,
                            )
                        },
                        y: if cy == start_mouse.1 {
                            origin.y
                        } else {
                            crate::native::snap_edge(
                                origin.y + cy - start_mouse.1,
                                origin.height,
                                targets_y,
                            )
                        },
                        width: origin.width,
                        height: origin.height,
                    });
                }
                DragState::Resizing {
                    handle,
                    start_mouse,
                    origin,
                } => {
                    let dx = cx - start_mouse.0;
                    let dy = cy - start_mouse.1;
                    let mut l = origin.x;
                    let mut r = origin.x + origin.width as i32;
                    let mut t = origin.y;
                    let mut b = origin.y + origin.height as i32;
                    match handle {
                        Handle::TopLeft => {
                            l += dx;
                            t += dy;
                        }
                        Handle::Top => t += dy,
                        Handle::TopRight => {
                            r += dx;
                            t += dy;
                        }
                        Handle::Right => r += dx,
                        Handle::BottomRight => {
                            r += dx;
                            b += dy;
                        }
                        Handle::Bottom => b += dy,
                        Handle::BottomLeft => {
                            l += dx;
                            b += dy;
                        }
                        Handle::Left => l += dx,
                    }
                    if l != origin.x {
                        l = crate::native::snap_value(l, targets_x, 6);
                    }
                    if r != origin.x + origin.width as i32 {
                        r = crate::native::snap_value(r, targets_x, 6);
                    }
                    if t != origin.y {
                        t = crate::native::snap_value(t, targets_y, 6);
                    }
                    if b != origin.y + origin.height as i32 {
                        b = crate::native::snap_value(b, targets_y, 6);
                    }
                    self.selection = clip_selection(edit::norm_rect((l, t), (r, b)));
                }
                DragState::Idle | DragState::Creating { .. } => {}
            }
        }
        if primary_released && !matches!(self.drag, DragState::Idle) {
            match self.drag {
                DragState::Creating {
                    preview: Some(region),
                    ..
                } => {
                    if self.pending_scroll_select {
                        if region.width >= 32 && region.height >= 32 {
                            actions.scroll_region = Some(region);
                        } else {
                            self.selection = None;
                            self.editing = false;
                        }
                    } else {
                        self.selection = Some(region);
                        self.editing = false;
                    }
                }
                DragState::Creating { preview: None, .. } => {}
                _ if self.selection.is_some_and(|s| s.width < 8 || s.height < 8) => {
                    self.selection = None;
                    self.editing = false;
                }
                _ => {}
            }
            self.drag = DragState::Idle;
            viewport_ctx.request_repaint();
        }
    }

    fn paint_capture(
        &mut self,
        ui: &egui::Ui,
        display: Display,
        hover: &CaptureHover,
        active_selection: Option<Region>,
        toolbar_rects: &[egui::Rect],
        palette: CapturePalette,
    ) {
        let index = display.index;
        let bounds = &display.bounds;
        let scale = display.scale;
        let texture = &self.overlay[index].texture;
        let blurs = &self.overlay[index].blurs;
        let viewport_ctx = ui.ctx();
        let alt = hover.alt;
        let hovered_handle = hover.handle;
        let hovered_obj_handle = hover.shape_handle;
        let text_layout = edit::TextLayout {
            ctx: viewport_ctx,
            px_to_ui: 1.0 / scale,
        };
        let screen_rect = egui::Rect::from_min_size(
            ui.max_rect().min,
            egui::vec2(bounds.width as f32 / scale, bounds.height as f32 / scale),
        );
        if index == 0
            && let Some(timing) = &mut self.timing
        {
            timing.mark_upload(ui.painter(), screen_rect);
        }
        ui.painter().image(
            texture.id(),
            screen_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );

        let drawn_badge_rect = self.paint_selection_mask(
            ui,
            display,
            screen_rect,
            active_selection,
            toolbar_rects,
            alt,
        );

        if index == 0
            && let Some(banner) = &self.overlay_banner
        {
            let galley = ui.painter().layout_no_wrap(
                banner.clone(),
                egui::FontId::proportional(12.5),
                Color32::WHITE,
            );
            let pad = egui::vec2(14.0, 7.0);
            let sz = galley.size() + pad * 2.0;
            let rect = egui::Rect::from_center_size(
                egui::pos2(screen_rect.center().x, screen_rect.min.y + 28.0),
                sz,
            );
            ui.painter()
                .rect_filled(rect, 7.0, Color32::from_rgba_unmultiplied(20, 24, 32, 232));
            ui.painter().rect_stroke(
                rect,
                7.0,
                egui::Stroke::new(1.0_f32, Color32::from_rgb(245, 158, 11)),
                egui::StrokeKind::Inside,
            );
            ui.painter().galley(
                rect.center() - galley.size() * 0.5,
                galley,
                Color32::WHITE,
            );
        }
        paint_shapes_view(
            ui.painter(),
            bounds,
            egui::Pos2::ZERO,
            1.0 / scale,
            &self.editor,
            blurs,
            None,
        );

        if let Some(Shape::Blur { a, b, .. }) = &self.editor.draft
            && let Some(r) = intersect(*bounds, edit::norm_rect(*a, *b))
        {
            let rect = egui::Rect::from_min_max(
                display.view().screen((r.x, r.y)),
                display
                    .view()
                    .screen((r.x + r.width as i32, r.y + r.height as i32)),
            );
            studio::paint_dashed_rect(ui.painter(), rect, palette.accent);
        }

        // Selected shape(s) dashed outline, circular resize handles, and Rotate knob!
        if self.editor.text_at.is_none() && self.editor.selection_count() > 0 {
            let sel = self.editor.selected_indices();
            let rotating_angle = if sel.len() == 1 {
                let sel_idx = sel[0];
                matches!(
                    self.overlay_shape_drag,
                    Some(ShapeDrag::Rotating { index, .. }) if index == sel_idx
                )
                .then(|| self.editor.shapes.get(sel_idx).and_then(Shape::angle))
                .flatten()
            } else {
                None
            };
            studio::paint_editor_selection(
                ui.painter(),
                &self.editor,
                hovered_obj_handle,
                rotating_angle,
                palette.accent,
                text_layout,
                |pt| display.view().screen(pt),
            );
        }

        if self.editing
            && self.editor.text_at.is_none()
            && hover.handle.is_none()
            && hover.shape_handle.is_none()
            && self.overlay_shape_drag.is_none()
            && let Some((cx, cy)) = hover.cursor
        {
            let inside_sel = active_selection.is_some_and(|s| {
                s.x <= cx && cx < s.x + s.width as i32 && s.y <= cy && cy < s.y + s.height as i32
            });
            if inside_sel || self.editor.draft.is_some() {
                let center = egui::pos2(
                    ((cx - bounds.x) as f32 + 0.5) / scale,
                    ((cy - bounds.y) as f32 + 0.5) / scale,
                );
                paint_capture_tool_cursor(
                    ui.painter(),
                    &self.editor,
                    center,
                    scale,
                    text_layout,
                    hover.over_existing_text,
                );
            }
        }

        // Selection resize handles
        if !alt
            && self.editor.text_at.is_none()
            && matches!(self.drag, DragState::Idle)
            && let Some(sel) = self.selection
        {
            for (kind, hx, hy) in selection_handles(sel) {
                if bounds.x <= hx
                    && hx <= bounds.x + bounds.width as i32
                    && bounds.y <= hy
                    && hy <= bounds.y + bounds.height as i32
                {
                    let pt = egui::pos2(
                        (hx - bounds.x) as f32 / scale,
                        (hy - bounds.y) as f32 / scale,
                    );
                    let hot = hovered_handle == Some(kind);
                    let r = if hot { 4.6 } else { 3.7 };
                    ui.painter().circle_stroke(
                        pt,
                        r + 0.9,
                        egui::Stroke::new(1.5_f32, Color32::from_black_alpha(155)),
                    );
                    ui.painter().circle_filled(pt, r, Color32::WHITE);
                    ui.painter().circle_stroke(
                        pt,
                        r,
                        egui::Stroke::new(
                            if hot { 1.5_f32 } else { 1.0_f32 },
                            if hot { palette.accent } else { HANDLE_INK },
                        ),
                    );
                }
            }
        }

        // Optional compact pixel magnifier (opt-in from Settings)

        if self.config.show_magnifier
            && let Some((cx, cy)) = hover.cursor
        {
            let show_magnifier = match self.drag {
                DragState::Creating { .. } | DragState::Resizing { .. } => true,
                DragState::Idle => self.selection.is_none() && !alt,
                _ => false,
            };
            if show_magnifier {
                let px_x = cx - bounds.x;
                let px_y = cy - bounds.y;
                let rgb = self
                    .raw_frames
                    .iter()
                    .find(|f| f.bounds == *bounds)
                    .and_then(|f| {
                        if px_x >= 0
                            && px_x < bounds.width as i32
                            && px_y >= 0
                            && px_y < bounds.height as i32
                        {
                            let idx = (px_y as usize * bounds.width as usize + px_x as usize) * 4;
                            Some((f.bgra[idx + 2], f.bgra[idx + 1], f.bgra[idx]))
                        } else {
                            None
                        }
                    })
                    .unwrap_or((0, 0, 0));
                paint_compact_magnifier(
                    ui.painter(),
                    texture.id(),
                    *bounds,
                    scale,
                    (cx, cy),
                    rgb,
                    screen_rect,
                    drawn_badge_rect,
                    palette,
                );
            }
        }
    }

    fn paint_selection_mask(
        &self,
        ui: &egui::Ui,
        display: Display,
        screen_rect: egui::Rect,
        active_selection: Option<Region>,
        toolbar_rects: &[egui::Rect],
        alt: bool,
    ) -> Option<egui::Rect> {
        let palette = capture_palette(self.config.light_theme);
        let view = display.view();
        let intersection = active_selection
            .and_then(|sel| intersect(display.bounds, sel))
            .map(|r| {
                egui::Rect::from_min_max(
                    view.screen((r.x, r.y)),
                    view.screen((r.x + r.width as i32, r.y + r.height as i32)),
                )
            });
        let scrim_tint = Color32::from_rgba_unmultiplied(10, 12, 16, 148);
        let mut drawn_badge_rect = None;
        if let Some(local_rect) = intersection {
            if local_rect.min.y > screen_rect.min.y {
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        screen_rect.min,
                        egui::pos2(screen_rect.max.x, local_rect.min.y),
                    ),
                    0.0,
                    scrim_tint,
                );
            }
            if local_rect.max.y < screen_rect.max.y {
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(screen_rect.min.x, local_rect.max.y),
                        screen_rect.max,
                    ),
                    0.0,
                    scrim_tint,
                );
            }
            if local_rect.min.x > screen_rect.min.x {
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(screen_rect.min.x, local_rect.min.y),
                        egui::pos2(local_rect.min.x, local_rect.max.y),
                    ),
                    0.0,
                    scrim_tint,
                );
            }
            if local_rect.max.x < screen_rect.max.x {
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(local_rect.max.x, local_rect.min.y),
                        egui::pos2(screen_rect.max.x, local_rect.max.y),
                    ),
                    0.0,
                    scrim_tint,
                );
            }

            let window_pick = alt && matches!(self.drag, DragState::Idle);
            if window_pick {
                ui.painter()
                    .rect_filled(local_rect, 0.0, with_alpha(palette.accent, 22));
                ui.painter().rect_stroke(
                    local_rect.expand(0.5),
                    0.0,
                    egui::Stroke::new(1.0_f32, Color32::from_black_alpha(120)),
                    egui::StrokeKind::Outside,
                );
                ui.painter().rect_stroke(
                    local_rect,
                    0.0,
                    egui::Stroke::new(1.5_f32, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
            } else {
                ui.painter().rect_stroke(
                    local_rect.expand(0.5),
                    0.0,
                    egui::Stroke::new(1.0_f32, Color32::from_black_alpha(115)),
                    egui::StrokeKind::Outside,
                );
                ui.painter().rect_stroke(
                    local_rect,
                    0.0,
                    egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 238)),
                    egui::StrokeKind::Inside,
                );
            }

            if let Some(sel) = active_selection.filter(|s| s.width >= 8 && s.height >= 8) {
                let (badge_text, font, left_pad) = if window_pick {
                    (
                        crate::i18n::Strings::new(self.config.lang)
                            .window_pick_badge(sel.width, sel.height),
                        egui::FontId::proportional(11.5),
                        16.0,
                    )
                } else {
                    (
                        format!("{} × {}", sel.width, sel.height),
                        egui::FontId::monospace(11.5),
                        8.0,
                    )
                };
                let galley = ui.painter().layout_no_wrap(badge_text, font, palette.text);
                let badge_size = galley.size() + egui::vec2(left_pad + 8.0, 6.0);
                let badge_pos =
                    dimension_badge_pos(local_rect, badge_size, screen_rect, toolbar_rects);
                let badge_rect = egui::Rect::from_min_size(badge_pos, badge_size);
                drawn_badge_rect = Some(badge_rect);
                paint_floating_shadow(ui.painter(), badge_rect, 4, palette, true);
                ui.painter().rect_filled(badge_rect, 4.0, palette.surface);
                ui.painter().rect_stroke(
                    badge_rect,
                    4.0_f32,
                    egui::Stroke::new(1.0_f32, palette.hairline),
                    egui::StrokeKind::Inside,
                );
                if window_pick {
                    ui.painter().circle_filled(
                        egui::pos2(badge_rect.left() + 9.0, badge_rect.center().y),
                        2.5,
                        palette.accent,
                    );
                }
                ui.painter().galley(
                    badge_rect.min + egui::vec2(left_pad, 3.0),
                    galley,
                    palette.text,
                );
            }
        } else {
            ui.painter().rect_filled(screen_rect, 0.0, scrim_tint);
        }

        drawn_badge_rect
    }
}

enum EditAction {
    Undo,
    Redo,
    DeleteSelected,
    CopySelected,
    PasteCopied,
    SelectAll,
    Group,
    Ungroup,
    ToggleLock,
    LayerOrder(edit::LayerOrder),
    Nudge(i32, i32),
}

#[derive(Default)]
struct ToolbarActions {
    scroll_region: Option<Region>,
    open_studio: bool,
    pin: bool,
    copy: bool,
    save: bool,
    close: bool,
    edit_action: Option<EditAction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarEntry {
    Item(CaptureToolItem),
    DeleteSelected,
}

impl BarEntry {
    fn group(self) -> u8 {
        match self {
            Self::Item(item) => item.group(),
            Self::DeleteSelected => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct CaptureBarsLayout {
    horizontal: Option<egui::Rect>,
    vertical: Option<egui::Rect>,
}

fn select_toolbar_monitor(
    overlays: &[Overlay],
    sel: Region,
    corner: ToolbarCorner,
) -> Option<usize> {
    let ax = if corner.is_right() {
        sel.x + sel.width as i32 - 1
    } else {
        sel.x
    };
    let ay = if corner.is_bottom() {
        sel.y + sel.height as i32 - 1
    } else {
        sel.y
    };
    if let Some(idx) = overlays.iter().position(|ov| {
        ov.bounds.x <= ax
            && ax < ov.bounds.x + ov.bounds.width as i32
            && ov.bounds.y <= ay
            && ay < ov.bounds.y + ov.bounds.height as i32
    }) {
        return Some(idx);
    }
    overlays
        .iter()
        .enumerate()
        .filter_map(|(idx, ov)| {
            let inter = intersect(ov.bounds, sel)?;
            Some((idx, u64::from(inter.width) * u64::from(inter.height)))
        })
        .max_by_key(|&(_, area)| area)
        .map(|(idx, _)| idx)
}

fn build_capture_bar_entries(
    cfg: &CaptureToolbarConfig,
    has_selected: bool,
) -> (Vec<BarEntry>, Vec<BarEntry>) {
    let mut h: Vec<BarEntry> = cfg.horizontal.iter().copied().map(BarEntry::Item).collect();
    let mut v: Vec<BarEntry> = cfg.vertical.iter().copied().map(BarEntry::Item).collect();
    if has_selected {
        let mut inserted = false;
        for anchor in [
            CaptureToolItem::Redo,
            CaptureToolItem::Undo,
            CaptureToolItem::Select,
        ] {
            if let Some(pos) = h.iter().position(|&e| e == BarEntry::Item(anchor)) {
                h.insert(pos + 1, BarEntry::DeleteSelected);
                inserted = true;
                break;
            }
            if let Some(pos) = v.iter().position(|&e| e == BarEntry::Item(anchor)) {
                v.insert(pos + 1, BarEntry::DeleteSelected);
                inserted = true;
                break;
            }
        }
        if !inserted {
            if !h.is_empty() {
                h.push(BarEntry::DeleteSelected);
            } else if !v.is_empty() {
                v.push(BarEntry::DeleteSelected);
            }
        }
    }
    (h, v)
}

fn bar_entries_key(entries: &[BarEntry]) -> (usize, usize) {
    let mut seps = 0usize;
    let mut prev = None;
    for entry in entries {
        let g = entry.group();
        if prev.is_some_and(|pg| pg != g) {
            seps += 1;
        }
        prev = Some(g);
    }
    (entries.len(), seps)
}

fn estimate_bar_size(entries: &[BarEntry], vertical: bool) -> (f32, f32) {
    let (count, seps) = bar_entries_key(entries);
    if count == 0 {
        return (0.0, 0.0);
    }
    let widgets = count + seps;
    let main = count as f32 * TOOL_SIZE
        + seps as f32 * SEP_W
        + widgets.saturating_sub(1) as f32 * 1.5
        + TOOLBAR_PAD * 2.0
        + 2.0;
    let cross = TOOLBAR_H;
    if vertical {
        (cross, main)
    } else {
        (main, cross)
    }
}

fn compute_capture_bars_layout(
    sel_local: (f32, f32, f32, f32),
    screen: (f32, f32),
    corner: ToolbarCorner,
    h_size: Option<(f32, f32)>,
    v_size: Option<(f32, f32)>,
    gap: f32,
) -> CaptureBarsLayout {
    let (sx, sy, sw_sel, sh_sel) = sel_local;
    let sel_l = sx;
    let sel_t = sy;
    let sel_r = sx + sw_sel;
    let sel_b = sy + sh_sel;
    let (sw, sh) = screen;
    let margin = 4.0;
    let clamp_x = |x: f32, w: f32| x.clamp(margin, (sw - w - margin).max(margin));
    let clamp_y = |y: f32, h: f32| y.clamp(margin, (sh - h - margin).max(margin));

    let horizontal = h_size.map(|(hw, hh)| {
        let below = sel_b + gap;
        let above = sel_t - gap - hh;
        let hy = if corner.is_bottom() {
            if below + hh <= sh - margin {
                below
            } else if above >= margin {
                above
            } else {
                clamp_y(sel_b.min(sh) - hh - margin, hh)
            }
        } else if above >= margin {
            above
        } else if below + hh <= sh - margin {
            below
        } else {
            clamp_y(sel_t.max(0.0) + margin, hh)
        };
        let hx = if corner.is_right() {
            clamp_x(sel_r - hw, hw)
        } else {
            clamp_x(sel_l, hw)
        };
        egui::Rect::from_min_size(egui::pos2(hx, hy), egui::vec2(hw, hh))
    });

    let mut vertical = v_size.map(|(vw, vh)| {
        let right = sel_r + gap;
        let left = sel_l - gap - vw;
        let vx = if corner.is_right() {
            if right + vw <= sw - margin {
                right
            } else if left >= margin {
                left
            } else {
                clamp_x(sel_r.min(sw) - vw - margin, vw)
            }
        } else if left >= margin {
            left
        } else if right + vw <= sw - margin {
            right
        } else {
            clamp_x(sel_l.max(0.0) + margin, vw)
        };
        let vy = if corner.is_bottom() {
            clamp_y(sel_b - vh, vh)
        } else {
            clamp_y(sel_t, vh)
        };
        egui::Rect::from_min_size(egui::pos2(vx, vy), egui::vec2(vw, vh))
    });

    // If both bars exist and would overlap (e.g., fullscreen selection where both clamped inside),
    // shift the vertical bar cleanly above or below the horizontal bar.
    if let (Some(hr), Some(vr)) = (horizontal, vertical)
        && hr.expand(2.0).intersects(vr)
    {
        let vh = vr.height();
        let prefer_above = hr.center().y >= sh * 0.5;
        let above_y = hr.min.y - gap - vh;
        let below_y = hr.max.y + gap;
        let next_y = if prefer_above {
            if above_y >= margin {
                above_y
            } else if below_y + vh <= sh - margin {
                below_y
            } else {
                clamp_y(above_y, vh)
            }
        } else if below_y + vh <= sh - margin {
            below_y
        } else if above_y >= margin {
            above_y
        } else {
            clamp_y(below_y, vh)
        };
        vertical = Some(egui::Rect::from_min_size(
            egui::pos2(vr.min.x, next_y),
            vr.size(),
        ));
    }

    CaptureBarsLayout {
        horizontal,
        vertical,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_capture_bar_entries(
    ui: &mut egui::Ui,
    entries: &[BarEntry],
    vertical: bool,
    editor: &mut Editor,
    editing: &mut bool,
    i18n: &Strings,
    palette: CapturePalette,
    actions: &mut ToolbarActions,
) {
    ui.spacing_mut().button_padding = egui::vec2(0.0, 0.0);
    let body = |ui: &mut egui::Ui| {
        let mut prev_group: Option<u8> = None;
        for &entry in entries {
            let group = entry.group();
            if prev_group.is_some_and(|pg| pg != group) {
                if vertical {
                    bar_sep_h(ui, palette);
                } else {
                    bar_sep(ui, palette);
                }
            }
            prev_group = Some(group);

            match entry {
                BarEntry::Item(CaptureToolItem::Select) => {
                    render_simple_tool_btn(ui, Tool::Select, editor, editing, i18n, palette);
                }
                BarEntry::Item(CaptureToolItem::Arrow) => {
                    render_simple_tool_btn(ui, Tool::Arrow, editor, editing, i18n, palette);
                }
                BarEntry::Item(CaptureToolItem::Line) => {
                    render_simple_tool_btn(ui, Tool::Line, editor, editing, i18n, palette);
                }
                BarEntry::Item(CaptureToolItem::Shapes) => {
                    let mut shape_popup = false;
                    let shape_selected = *editing && editor.tool.is_shape();
                    let shape_tip = editor.shape_tool.label_i18n(i18n);
                    let shape_resp = tool_icon(
                        ui,
                        editor.shape_tool,
                        shape_selected,
                        true,
                        shape_tip,
                        palette,
                    );
                    if shape_resp.secondary_clicked()
                        || (shape_selected && shape_resp.clicked())
                    {
                        shape_popup = true;
                    } else if shape_resp.clicked() {
                        editor.commit_text();
                        editor.select_shape(editor.shape_tool);
                        *editing = true;
                    }
                    egui::Popup::from_response(&shape_resp)
                        .gap(6.0)
                        .width(156.0)
                        .open_memory(shape_popup.then_some(egui::SetOpenCommand::Toggle))
                        .frame(floating_popup_frame(palette, egui::vec2(5.0, 5.0)))
                        .show(|ui| {
                            ui.set_min_width(144.0);
                            ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                            for kind in Tool::SHAPES {
                                if shape_option(
                                    ui,
                                    kind,
                                    editor.shape_tool == kind,
                                    i18n,
                                    palette,
                                ) {
                                    editor.commit_text();
                                    editor.select_shape(kind);
                                    *editing = true;
                                    ui.close();
                                }
                            }
                        });
                }
                BarEntry::Item(CaptureToolItem::Pen) => {
                    render_simple_tool_btn(ui, Tool::Pen, editor, editing, i18n, palette);
                }
                BarEntry::Item(CaptureToolItem::Marker) => {
                    render_simple_tool_btn(ui, Tool::Marker, editor, editing, i18n, palette);
                }
                BarEntry::Item(CaptureToolItem::Text) => {
                    render_simple_tool_btn(ui, Tool::Text, editor, editing, i18n, palette);
                }
                BarEntry::Item(CaptureToolItem::Number) => {
                    let mut number_popup = false;
                    let selected = *editing && editor.tool == Tool::Number;
                    let tip = format!("{} (#{})", Tool::Number.label_i18n(i18n), editor.next_number);
                    let resp = tool_icon(ui, Tool::Number, selected, true, &tip, palette);
                    if resp.secondary_clicked() || (selected && resp.clicked()) {
                        number_popup = true;
                    } else if resp.clicked() {
                        editor.commit_text();
                        editor.select_tool(Tool::Number);
                        *editing = true;
                    }
                    egui::Popup::from_response(&resp)
                        .gap(6.0)
                        .width(220.0)
                        .open_memory(number_popup.then_some(egui::SetOpenCommand::Toggle))
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .frame(floating_popup_frame(palette, egui::vec2(8.0, 6.0)))
                        .show(|ui| {
                            ui.set_min_width(204.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                ui.spacing_mut().button_padding = egui::vec2(0.0, 0.0);
                                ui.spacing_mut().interact_size = egui::vec2(40.0, 24.0);
                                ui.label(
                                    egui::RichText::new(i18n.prop_number_start())
                                        .size(11.5)
                                        .color(palette.muted),
                                );
                                if ui
                                    .add_sized(
                                        [24.0, 24.0],
                                        egui::Button::new(egui::RichText::new("−").size(13.0)),
                                    )
                                    .clicked()
                                {
                                    let next = editor.next_number.saturating_sub(1).max(1);
                                    editor.set_next_number(next);
                                }
                                let mut val = editor.next_number;
                                let dv = ui.add_sized(
                                    [40.0, 24.0],
                                    egui::DragValue::new(&mut val).range(1..=999).speed(0.2),
                                );
                                if dv.changed() {
                                    editor.set_next_number(val);
                                }
                                if ui
                                    .add_sized(
                                        [24.0, 24.0],
                                        egui::Button::new(egui::RichText::new("+").size(13.0)),
                                    )
                                    .clicked()
                                {
                                    editor.set_next_number(editor.next_number + 1);
                                }
                                if editor.next_number != 1
                                    && ui
                                        .add_sized(
                                            [24.0, 24.0],
                                            egui::Button::new(egui::RichText::new("1").size(12.0)),
                                        )
                                        .on_hover_text(i18n.prop_number_reset_tip())
                                        .clicked()
                                {
                                    editor.set_next_number(1);
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                ui.label(
                                    egui::RichText::new(i18n.prop_stroke())
                                        .size(11.5)
                                        .color(palette.muted),
                                );
                                let mut sz = editor.number_size;
                                let sl = ui.add(
                                    egui::Slider::new(
                                        &mut sz,
                                        edit::NUMBER_MIN_SIZE..=edit::NUMBER_MAX_SIZE,
                                    )
                                    .show_value(false),
                                );
                                if sl.changed() {
                                    editor.apply_number_size(sz.round());
                                }
                                if sl.drag_stopped() {
                                    editor.break_coalesce();
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{:>3.0} px",
                                        editor.number_size.round()
                                    ))
                                    .monospace()
                                    .size(11.0)
                                    .color(palette.text),
                                );
                            });
                        });
                }
                BarEntry::Item(CaptureToolItem::Blur) => {
                    let mut blur_popup = false;
                    let selected = *editing && editor.tool == Tool::Blur;
                    let tip = if selected && editor.blur == BlurKind::Redact {
                        i18n.redact_tip()
                    } else {
                        Tool::Blur.label_i18n(i18n)
                    };
                    let resp = tool_icon(ui, Tool::Blur, selected, true, tip, palette);
                    if resp.secondary_clicked() || (selected && resp.clicked()) {
                        blur_popup = true;
                    } else if resp.clicked() {
                        editor.commit_text();
                        editor.select_tool(Tool::Blur);
                        *editing = true;
                    }
                    egui::Popup::from_response(&resp)
                        .gap(6.0)
                        .width(176.0)
                        .open_memory(blur_popup.then_some(egui::SetOpenCommand::Toggle))
                        .frame(floating_popup_frame(palette, egui::vec2(5.0, 5.0)))
                        .show(|ui| {
                            ui.set_min_width(164.0);
                            ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
                            let current = editor
                                .selected
                                .and_then(|i| editor.shapes.get(i))
                                .and_then(Shape::blur_kind)
                                .unwrap_or(editor.blur);
                            for kind in BlurKind::ALL {
                                if blur_option(ui, kind, current == kind, i18n, palette) {
                                    editor.commit_text();
                                    editor.select_blur(kind);
                                    *editing = true;
                                    ui.close();
                                }
                            }
                        });
                }
                BarEntry::Item(CaptureToolItem::Color) => {
                    let current = editor.active_color();
                    let mut picked = current;
                    color_chip(
                        ui,
                        &mut picked,
                        &mut editor.custom,
                        &mut editor.custom_open,
                        i18n.color_tip(),
                        palette,
                    );
                    if picked != current {
                        editor.apply_color(picked);
                    }
                }
                BarEntry::Item(CaptureToolItem::Undo) => {
                    if icon_btn(
                        ui,
                        Icon::Undo,
                        editor.can_undo(),
                        i18n.undo_tip(),
                        CellStyle::Default,
                        palette,
                    ) {
                        actions.edit_action = Some(EditAction::Undo);
                    }
                }
                BarEntry::Item(CaptureToolItem::Redo) => {
                    if icon_btn(
                        ui,
                        Icon::Redo,
                        editor.can_redo(),
                        i18n.redo_tip(),
                        CellStyle::Default,
                        palette,
                    ) {
                        actions.edit_action = Some(EditAction::Redo);
                    }
                }
                BarEntry::DeleteSelected => {
                    if icon_btn(
                        ui,
                        Icon::Delete,
                        true,
                        i18n.prop_delete_item(),
                        CellStyle::Danger,
                        palette,
                    ) {
                        actions.edit_action = Some(EditAction::DeleteSelected);
                    }
                }
                BarEntry::Item(CaptureToolItem::Studio) => {
                    if icon_btn(
                        ui,
                        Icon::Studio,
                        true,
                        &format!("{} · Ctrl+E", i18n.tab_editor()),
                        CellStyle::Default,
                        palette,
                    ) {
                        actions.open_studio = true;
                    }
                }
                BarEntry::Item(CaptureToolItem::Pin) => {
                    if icon_btn(
                        ui,
                        Icon::Pin,
                        true,
                        i18n.pin_tip(),
                        CellStyle::Default,
                        palette,
                    ) {
                        actions.pin = true;
                    }
                }
                BarEntry::Item(CaptureToolItem::Copy) => {
                    if icon_btn(
                        ui,
                        Icon::Copy,
                        true,
                        &format!("{} · Enter", i18n.copy_image()),
                        CellStyle::Primary,
                        palette,
                    ) {
                        actions.copy = true;
                    }
                }
                BarEntry::Item(CaptureToolItem::Save) => {
                    if icon_btn(
                        ui,
                        Icon::Save,
                        true,
                        i18n.save_tip(),
                        CellStyle::Default,
                        palette,
                    ) {
                        actions.save = true;
                    }
                }
                BarEntry::Item(CaptureToolItem::Close) => {
                    if icon_btn(
                        ui,
                        Icon::Close,
                        true,
                        &format!("{} · Esc", i18n.cancel()),
                        CellStyle::Danger,
                        palette,
                    ) {
                        actions.close = true;
                    }
                }
            }
        }
    };

    if vertical {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 1.5);
        ui.vertical(body);
    } else {
        ui.spacing_mut().item_spacing = egui::vec2(1.5, 0.0);
        ui.horizontal(body);
    }
}

fn render_simple_tool_btn(
    ui: &mut egui::Ui,
    tool: Tool,
    editor: &mut Editor,
    editing: &mut bool,
    i18n: &Strings,
    palette: CapturePalette,
) {
    let selected = *editing && editor.tool == tool;
    let tip = tool.label_i18n(i18n);
    let resp = tool_icon(ui, tool, selected, false, tip, palette);
    if resp.clicked() {
        editor.commit_text();
        editor.select_tool(tool);
        *editing = true;
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Undo,
    Redo,
    Delete,
    Studio,
    Pin,
    Copy,
    Save,
    Close,
}

fn pin_mini_btn(
    ui: &mut egui::Ui,
    glyph: Glyph,
    active: bool,
    danger: bool,
    tip: &str,
    p: CapturePalette,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.08);
    if active {
        ui.painter().rect_filled(rect, TOOL_RADIUS, p.accent_solid);
        ui.painter().rect_stroke(
            rect,
            TOOL_RADIUS,
            egui::Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    } else if hover_t > 0.01 {
        let fill = if danger {
            p.surface.lerp_to_gamma(with_alpha(p.err, 52), hover_t)
        } else {
            p.surface.lerp_to_gamma(p.hover, hover_t)
        };
        ui.painter().rect_filled(rect, TOOL_RADIUS, fill);
    }
    let ink = if active {
        Color32::WHITE
    } else if danger {
        p.text.lerp_to_gamma(p.err, hover_t)
    } else {
        p.text.lerp_to_gamma(p.primary, hover_t)
    };
    icons::paint_glyph(&ui.painter().with_clip_rect(rect), rect, 13.0, glyph, ink);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, tip));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CellStyle {
    Default,
    Primary,
    Danger,
}

fn floating_surface_frame(p: CapturePalette, radius: u8, margin: egui::Vec2) -> egui::Frame {
    egui::Frame::NONE
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0_f32, p.hairline))
        .corner_radius(radius)
        .shadow(egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: p.shadow,
        })
        .inner_margin(margin)
}

fn floating_popup_frame(p: CapturePalette, margin: egui::Vec2) -> egui::Frame {
    egui::Frame::NONE
        .fill(p.popup)
        .stroke(egui::Stroke::new(1.0_f32, p.hairline))
        .corner_radius(6)
        .shadow(egui::epaint::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: p.shadow,
        })
        .inner_margin(margin)
}

fn contact_shadow_shape(rect: egui::Rect, radius: u8, p: CapturePalette) -> egui::Shape {
    egui::Shape::Rect(
        egui::epaint::Shadow {
            offset: [0, 2],
            blur: 6,
            spread: 0,
            color: if p.light {
                Color32::from_black_alpha(22)
            } else {
                Color32::from_black_alpha(90)
            },
        }
        .as_shape(rect, egui::CornerRadius::same(radius)),
    )
}

fn paint_floating_shadow(
    painter: &egui::Painter,
    rect: egui::Rect,
    radius: u8,
    p: CapturePalette,
    compact: bool,
) {
    let ambient = egui::epaint::Shadow {
        offset: [0, if compact { 3 } else { 6 }],
        blur: if compact { 10 } else { 18 },
        spread: 0,
        color: if compact && !p.light {
            Color32::from_black_alpha(96)
        } else {
            p.shadow
        },
    };
    painter.add(egui::Shape::Rect(
        ambient.as_shape(rect, egui::CornerRadius::same(radius)),
    ));
    painter.add(contact_shadow_shape(rect, radius, p));
}

fn dimension_badge_pos(
    sel_local: egui::Rect,
    badge_size: egui::Vec2,
    screen: egui::Rect,
    toolbar_rects: &[egui::Rect],
) -> egui::Pos2 {
    let gap = 8.0;
    let margin = 6.0;
    let clamp_x = |x: f32| {
        x.clamp(
            screen.min.x + margin,
            (screen.max.x - badge_size.x - margin).max(screen.min.x + margin),
        )
    };
    let clamp_y = |y: f32| {
        y.clamp(
            screen.min.y + margin,
            (screen.max.y - badge_size.y - margin).max(screen.min.y + margin),
        )
    };
    let fits_screen = |pos: egui::Pos2| {
        let r = egui::Rect::from_min_size(pos, badge_size);
        r.min.x >= screen.min.x + margin - 0.5
            && r.max.x <= screen.max.x - margin + 0.5
            && r.min.y >= screen.min.y + margin - 0.5
            && r.max.y <= screen.max.y - margin + 0.5
    };
    let clear_of_toolbars = |pos: egui::Pos2| {
        let candidate = egui::Rect::from_min_size(pos, badge_size);
        toolbar_rects
            .iter()
            .all(|tb| !candidate.intersects(tb.expand(4.0)))
    };

    let above_left = egui::pos2(
        clamp_x(sel_local.min.x),
        sel_local.min.y - badge_size.y - gap,
    );
    let above_right = egui::pos2(
        clamp_x(sel_local.max.x - badge_size.x),
        sel_local.min.y - badge_size.y - gap,
    );
    let below_left = egui::pos2(clamp_x(sel_local.min.x), sel_local.max.y + gap);
    let below_right = egui::pos2(
        clamp_x(sel_local.max.x - badge_size.x),
        sel_local.max.y + gap,
    );
    let inside_top_left = egui::pos2(clamp_x(sel_local.min.x + 8.0), sel_local.min.y + 8.0);
    let inside_top_right = egui::pos2(
        clamp_x(sel_local.max.x - badge_size.x - 8.0),
        sel_local.min.y + 8.0,
    );
    let inside_bottom_left = egui::pos2(
        clamp_x(sel_local.min.x + 8.0),
        sel_local.max.y - badge_size.y - 8.0,
    );
    let mut candidates = vec![
        above_left,
        above_right,
        below_left,
        below_right,
        inside_top_left,
        inside_top_right,
        inside_bottom_left,
    ];
    for tb in toolbar_rects {
        candidates.push(egui::pos2(
            clamp_x(tb.min.x - badge_size.x - gap),
            clamp_y(sel_local.min.y - badge_size.y - gap),
        ));
    }
    for pos in candidates {
        if fits_screen(pos) && clear_of_toolbars(pos) {
            return pos;
        }
    }
    egui::pos2(
        clamp_x(sel_local.min.x + 8.0),
        clamp_y(sel_local.min.y + 8.0),
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_compact_magnifier(
    painter: &egui::Painter,
    texture_id: egui::TextureId,
    bounds: Region,
    scale: f32,
    cursor_phys: (i32, i32),
    rgb: (u8, u8, u8),
    screen_rect: egui::Rect,
    badge_rect: Option<egui::Rect>,
    palette: CapturePalette,
) {
    const COLS: i32 = 11;
    const ROWS: i32 = 9;
    const CELL: f32 = 7.0;
    const PAD: f32 = 3.0;
    const FOOTER_H: f32 = 19.0;

    let zoom_w = COLS as f32 * CELL; // 77.0
    let zoom_h = ROWS as f32 * CELL; // 63.0
    let card_w = zoom_w + PAD * 2.0; // 83.0
    let card_h = PAD + zoom_h + FOOTER_H; // 85.0
    let card_sz = egui::vec2(card_w, card_h);

    let local_cx = (cursor_phys.0 - bounds.x) as f32 / scale;
    let local_cy = (cursor_phys.1 - bounds.y) as f32 / scale;
    let candidates = [
        egui::pos2(local_cx + 16.0, local_cy + 16.0),
        egui::pos2(local_cx - card_w - 14.0, local_cy + 16.0),
        egui::pos2(local_cx + 16.0, local_cy - card_h - 14.0),
        egui::pos2(local_cx - card_w - 14.0, local_cy - card_h - 14.0),
    ];
    let safe_screen = screen_rect.shrink(6.0);
    let picked = candidates
        .into_iter()
        .find(|&pos| {
            let r = egui::Rect::from_min_size(pos, card_sz);
            safe_screen.contains_rect(r) && badge_rect.is_none_or(|b| !r.intersects(b.expand(4.0)))
        })
        .unwrap_or_else(|| {
            let mut p = candidates[0];
            if p.x + card_w > safe_screen.max.x {
                p.x = local_cx - card_w - 14.0;
            }
            if p.y + card_h > safe_screen.max.y {
                p.y = local_cy - card_h - 14.0;
            }
            egui::pos2(
                p.x.clamp(
                    safe_screen.min.x,
                    (safe_screen.max.x - card_w).max(safe_screen.min.x),
                ),
                p.y.clamp(
                    safe_screen.min.y,
                    (safe_screen.max.y - card_h).max(safe_screen.min.y),
                ),
            )
        });

    let card_rect = egui::Rect::from_min_size(picked, card_sz);
    paint_floating_shadow(painter, card_rect, LOUPE_RADIUS as u8, palette, true);
    painter.rect_filled(card_rect, LOUPE_RADIUS, palette.card);
    painter.rect_stroke(
        card_rect,
        LOUPE_RADIUS,
        egui::Stroke::new(1.0_f32, palette.hairline),
        egui::StrokeKind::Inside,
    );

    let zoom_rect = egui::Rect::from_min_size(
        card_rect.min + egui::vec2(PAD, PAD),
        egui::vec2(zoom_w, zoom_h),
    );
    painter.rect_filled(zoom_rect, 2.0, Color32::from_rgb(14, 15, 18));

    let px_x = cursor_phys.0 - bounds.x;
    let px_y = cursor_phys.1 - bounds.y;
    let half_x = COLS / 2; // 5
    let half_y = ROWS / 2; // 4
    let win_x0 = px_x - half_x;
    let win_y0 = px_y - half_y;
    let sx0 = win_x0.max(0);
    let sy0 = win_y0.max(0);
    let sx1 = (px_x + half_x + 1).min(bounds.width as i32);
    let sy1 = (px_y + half_y + 1).min(bounds.height as i32);

    if sx1 > sx0 && sy1 > sy0 && bounds.width > 0 && bounds.height > 0 {
        let dst_min =
            zoom_rect.min + egui::vec2((sx0 - win_x0) as f32 * CELL, (sy0 - win_y0) as f32 * CELL);
        let dst_size = egui::vec2((sx1 - sx0) as f32 * CELL, (sy1 - sy0) as f32 * CELL);
        let uv = egui::Rect::from_min_max(
            egui::pos2(
                sx0 as f32 / bounds.width as f32,
                sy0 as f32 / bounds.height as f32,
            ),
            egui::pos2(
                sx1 as f32 / bounds.width as f32,
                sy1 as f32 / bounds.height as f32,
            ),
        );
        painter.image(
            texture_id,
            egui::Rect::from_min_size(dst_min, dst_size),
            uv,
            Color32::WHITE,
        );
    }

    // Subtle 1px pixel grid so individual pixels stay readable even on flat dark/light surfaces
    let grid_col = Color32::from_rgba_unmultiplied(145, 155, 170, 22);
    for col in 1..COLS {
        let x = zoom_rect.left() + col as f32 * CELL;
        painter.line_segment(
            [
                egui::pos2(x, zoom_rect.top() + 1.0),
                egui::pos2(x, zoom_rect.bottom() - 1.0),
            ],
            egui::Stroke::new(1.0_f32, grid_col),
        );
    }
    for row in 1..ROWS {
        let y = zoom_rect.top() + row as f32 * CELL;
        painter.line_segment(
            [
                egui::pos2(zoom_rect.left() + 1.0, y),
                egui::pos2(zoom_rect.right() - 1.0, y),
            ],
            egui::Stroke::new(1.0_f32, grid_col),
        );
    }

    let c = zoom_rect.center();
    let half_cell = CELL * 0.5;
    let cross_line = with_alpha(palette.accent, 115);
    for (p0, p1) in [
        (
            egui::pos2(zoom_rect.left() + 1.0, c.y),
            egui::pos2(c.x - half_cell - 1.0, c.y),
        ),
        (
            egui::pos2(c.x + half_cell + 1.0, c.y),
            egui::pos2(zoom_rect.right() - 1.0, c.y),
        ),
        (
            egui::pos2(c.x, zoom_rect.top() + 1.0),
            egui::pos2(c.x, c.y - half_cell - 1.0),
        ),
        (
            egui::pos2(c.x, c.y + half_cell + 1.0),
            egui::pos2(c.x, zoom_rect.bottom() - 1.0),
        ),
    ] {
        painter.line_segment([p0, p1], egui::Stroke::new(1.0_f32, cross_line));
    }

    let reticle = egui::Rect::from_center_size(c, egui::vec2(CELL, CELL));
    painter.rect_stroke(
        reticle.expand(1.0),
        1.0,
        egui::Stroke::new(1.0_f32, Color32::from_black_alpha(165)),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        reticle,
        1.0,
        egui::Stroke::new(1.0_f32, palette.accent),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        zoom_rect,
        2.0_f32,
        egui::Stroke::new(1.0_f32, palette.edge),
        egui::StrokeKind::Inside,
    );

    let footer_cy = (zoom_rect.bottom() + card_rect.bottom()) * 0.5;
    let swatch = egui::Rect::from_center_size(
        egui::pos2(card_rect.left() + 9.5, footer_cy),
        egui::vec2(9.0, 9.0),
    );
    painter.rect_filled(swatch, 2.0, Color32::from_rgb(rgb.0, rgb.1, rgb.2));
    painter.rect_stroke(
        swatch,
        2.0,
        egui::Stroke::new(1.0_f32, palette.swatch_edge),
        egui::StrokeKind::Inside,
    );
    painter.text(
        egui::pos2(swatch.right() + 5.0, footer_cy),
        egui::Align2::LEFT_CENTER,
        format!("#{:02X}{:02X}{:02X}", rgb.0, rgb.1, rgb.2),
        egui::FontId::monospace(10.5),
        palette.text,
    );
}

fn parse_hex_rgb(input: &str) -> Option<(u8, u8, u8)> {
    let hex = input.trim().strip_prefix('#').unwrap_or(input.trim());
    match hex.len() {
        6 => Some((
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        )),
        3 => {
            let expand = |s: &str| u8::from_str_radix(s, 16).ok().map(|v| v * 17);
            Some((
                expand(&hex[0..1])?,
                expand(&hex[1..2])?,
                expand(&hex[2..3])?,
            ))
        }
        _ => None,
    }
}

fn paint_submenu_caret(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let tip = egui::pos2(rect.right() - 2.6, rect.bottom() - 2.6);
    painter.add(egui::Shape::convex_polygon(
        vec![
            tip + egui::vec2(-3.0, 0.0),
            tip + egui::vec2(0.0, -3.0),
            tip,
        ],
        color,
        egui::Stroke::NONE,
    ));
}

fn tool_icon(
    ui: &mut egui::Ui,
    tool: Tool,
    on: bool,
    submenu: bool,
    tip: &str,
    p: CapturePalette,
) -> egui::Response {
    icon_cell(
        ui,
        on,
        true,
        tip,
        CellStyle::Default,
        p,
        |paint, r, ink, _| {
            draw_tool(paint, r, tool, ink);
            if submenu {
                let cue = if on {
                    with_alpha(Color32::WHITE, 220)
                } else {
                    with_alpha(p.muted, 195)
                };
                paint_submenu_caret(paint, r, cue);
            }
        },
    )
}

fn icon_cell(
    ui: &mut egui::Ui,
    on: bool,
    enabled: bool,
    tip: &str,
    style: CellStyle,
    p: CapturePalette,
    draw: impl FnOnce(&egui::Painter, egui::Rect, Color32, Color32),
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(TOOL_SIZE, TOOL_SIZE), egui::Sense::click());
    let hovered = enabled && resp.hovered();
    let hover_t = ui.ctx().animate_bool_with_time(resp.id, hovered, 0.08);
    let backdrop = match style {
        CellStyle::Primary => p.accent_solid.lerp_to_gamma(Color32::WHITE, hover_t * 0.12),
        CellStyle::Danger => {
            if hover_t > 0.0 {
                p.surface.lerp_to_gamma(with_alpha(p.err, 45), hover_t)
            } else {
                p.surface
            }
        }
        CellStyle::Default => {
            if on {
                p.accent_solid
            } else if hover_t > 0.0 {
                p.surface.lerp_to_gamma(p.hover, hover_t)
            } else {
                p.surface
            }
        }
    };
    if style == CellStyle::Primary || on {
        ui.painter().rect_filled(rect, TOOL_RADIUS, backdrop);
        ui.painter().rect_stroke(
            rect,
            TOOL_RADIUS,
            egui::Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    } else if hover_t > 0.01 {
        ui.painter().rect_filled(rect, TOOL_RADIUS, backdrop);
    }
    let ink = if !enabled {
        with_alpha(p.muted, 130)
    } else if style == CellStyle::Primary || on {
        Color32::WHITE
    } else if style == CellStyle::Danger {
        p.text.lerp_to_gamma(p.err, hover_t)
    } else if resp.has_focus() {
        p.primary
    } else {
        p.text.lerp_to_gamma(p.primary, hover_t)
    };
    if enabled && resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            TOOL_RADIUS - 0.5,
            egui::Stroke::new(1.5_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    }
    draw(&ui.painter().with_clip_rect(rect), rect, ink, backdrop);
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), on, tip)
    });
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip)
    } else {
        resp
    }
}

fn icon_btn(
    ui: &mut egui::Ui,
    icon: Icon,
    enabled: bool,
    tip: &str,
    style: CellStyle,
    p: CapturePalette,
) -> bool {
    icon_cell(
        ui,
        false,
        enabled,
        tip,
        style,
        p,
        |painter, r, ink, backdrop| draw_icon(painter, r, icon, ink, backdrop),
    )
    .clicked()
}

fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

pub(super) fn draw_tool(painter: &egui::Painter, rect: egui::Rect, tool: Tool, ink: Color32) {
    let glyph = match tool {
        Tool::Select => Glyph::Select,
        Tool::Arrow => Glyph::Arrow,
        Tool::Line => Glyph::Line,
        Tool::Rect => Glyph::Rect,
        Tool::Ellipse => Glyph::Ellipse,
        Tool::Triangle => Glyph::Triangle,
        Tool::Pen => Glyph::Pen,
        Tool::Marker => Glyph::Marker,
        Tool::Text => Glyph::Text,
        Tool::Number => Glyph::Number,
        Tool::Blur => Glyph::Blur,
    };
    let size = if rect.width().min(rect.height()) <= 20.0 {
        15.0
    } else {
        16.0
    };
    icons::paint_glyph(painter, rect, size, glyph, ink);
}

fn popup_option_row(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    selected: bool,
    p: CapturePalette,
    draw_icon: impl FnOnce(&egui::Painter, egui::Pos2, Color32),
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(width, CAPTURE_ROW_H), egui::Sense::click());
    let hovered = resp.hovered();
    let hover_t = ui.ctx().animate_bool_with_time(resp.id, hovered, 0.08);
    if selected {
        ui.painter().rect_filled(rect, 4.0, p.select);
    } else if hover_t > 0.01 {
        ui.painter()
            .rect_filled(rect, 4.0, p.popup.lerp_to_gamma(p.hover, hover_t));
    }
    let ink = if hovered || selected {
        p.primary
    } else {
        p.text
    };
    let icon = egui::pos2(rect.left() + 14.0, rect.center().y);
    draw_icon(&ui.painter().with_clip_rect(rect), icon, ink);
    ui.painter().text(
        egui::pos2(rect.left() + 28.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        ink,
    );
    if selected {
        check_mark(
            &ui.painter().with_clip_rect(rect),
            egui::pos2(rect.right() - 12.0, rect.center().y),
            p.accent,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn shape_option(
    ui: &mut egui::Ui,
    kind: Tool,
    selected: bool,
    i18n: &Strings,
    p: CapturePalette,
) -> bool {
    popup_option_row(
        ui,
        144.0,
        kind.label_i18n(i18n),
        selected,
        p,
        |painter, pos, ink| {
            let icon_rect = egui::Rect::from_center_size(pos, egui::vec2(18.0, 18.0));
            draw_tool(painter, icon_rect, kind, ink);
        },
    )
}

fn blur_option(
    ui: &mut egui::Ui,
    kind: BlurKind,
    selected: bool,
    i18n: &Strings,
    p: CapturePalette,
) -> bool {
    popup_option_row(
        ui,
        164.0,
        kind.label_i18n(i18n),
        selected,
        p,
        |painter, pos, ink| {
            blur_kind_icon(painter, pos, kind, ink);
        },
    )
}

fn blur_kind_icon(painter: &egui::Painter, c: egui::Pos2, kind: BlurKind, ink: Color32) {
    let glyph = match kind {
        BlurKind::Soft => Glyph::BlurSoft,
        BlurKind::Mosaic => Glyph::BlurMosaic,
        BlurKind::Heavy => Glyph::BlurHeavy,
        BlurKind::Redact => {
            let bar = egui::Rect::from_center_size(c, egui::vec2(15.0, 9.0));
            painter.rect_filled(bar, 1.0, ink);
            return;
        }
    };
    let rect = egui::Rect::from_center_size(c, egui::vec2(16.0, 16.0));
    icons::paint_glyph(painter, rect, 15.0, glyph, ink);
}

fn check_mark(painter: &egui::Painter, c: egui::Pos2, ink: Color32) {
    let rect = egui::Rect::from_center_size(c, egui::vec2(14.0, 14.0));
    icons::paint_glyph(painter, rect, 13.0, Glyph::Check, ink);
}

fn draw_icon(
    painter: &egui::Painter,
    rect: egui::Rect,
    icon: Icon,
    ink: Color32,
    _backdrop: Color32,
) {
    let glyph = match icon {
        Icon::Undo => Glyph::Undo,
        Icon::Redo => Glyph::Redo,
        Icon::Delete => Glyph::Delete,
        Icon::Studio => Glyph::Studio,
        Icon::Pin => Glyph::Pin,
        Icon::Copy => Glyph::Copy,
        Icon::Save => Glyph::Save,
        Icon::Close => Glyph::Close,
    };
    icons::paint_glyph(painter, rect, 16.0, glyph, ink);
}

pub(super) fn return_arrow(painter: &egui::Painter, c: egui::Pos2, undo: bool, ink: Color32) {
    let glyph = if undo { Glyph::Undo } else { Glyph::Redo };
    let rect = egui::Rect::from_center_size(c, egui::vec2(16.0, 16.0));
    icons::paint_glyph(painter, rect, 14.0, glyph, ink);
}

fn bar_sep(ui: &mut egui::Ui, p: CapturePalette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(SEP_W, TOOL_SIZE), egui::Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [
            egui::pos2(x, rect.top() + 6.0),
            egui::pos2(x, rect.bottom() - 6.0),
        ],
        egui::Stroke::new(1.0_f32, p.edge),
    );
}

fn bar_sep_h(ui: &mut egui::Ui, p: CapturePalette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(TOOL_SIZE, SEP_W), egui::Sense::hover());
    let y = rect.center().y;
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 6.0, y),
            egui::pos2(rect.right() - 6.0, y),
        ],
        egui::Stroke::new(1.0_f32, p.edge),
    );
}

#[derive(Clone, Default)]
struct HexDraft {
    text: String,
    last_color: Option<edit::Rgba>,
}

fn push_custom_color(custom: &mut [Option<edit::Rgba>; 8], picked: edit::Rgba) {
    if !custom.iter().flatten().any(|c| *c == picked) {
        custom.rotate_right(1);
        custom[0] = Some(picked);
    }
}

pub(super) fn color_chip(
    ui: &mut egui::Ui,
    color: &mut edit::Rgba,
    custom: &mut [Option<edit::Rgba>; 8],
    custom_open: &mut bool,
    tip: &str,
    p: CapturePalette,
) {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(TOOL_SIZE, TOOL_SIZE), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tip));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.08);
    if open {
        ui.painter().rect_filled(rect, TOOL_RADIUS, p.select);
        ui.painter().rect_stroke(
            rect,
            TOOL_RADIUS,
            egui::Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    } else {
        let fill = p.raised.lerp_to_gamma(p.hover, hover_t);
        ui.painter().rect_filled(rect, TOOL_RADIUS, fill);
        ui.painter().rect_stroke(
            rect,
            TOOL_RADIUS,
            egui::Stroke::new(1.0_f32, p.edge),
            egui::StrokeKind::Inside,
        );
    }

    let swatch_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(14.0, 14.0));
    ui.painter().rect_filled(
        swatch_rect,
        3.5,
        Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a),
    );
    ui.painter().rect_stroke(
        swatch_rect,
        3.5,
        egui::Stroke::new(1.0_f32, p.swatch_edge),
        egui::StrokeKind::Inside,
    );
    // Unified corner dropdown caret matching Shapes and Blur
    let caret_col = if open {
        p.accent
    } else {
        with_alpha(p.muted, 195)
    };
    paint_submenu_caret(ui.painter(), rect, caret_col);
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip);
    if resp.clicked() && !open {
        *custom_open = false;
    }

    egui::Popup::menu(&resp)
        .gap(6.0)
        .width(240.0)
        .frame(floating_popup_frame(p, egui::vec2(10.0, 10.0)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(216.0);
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            egui::Grid::new("palette")
                .spacing(egui::vec2(4.0, 4.0))
                .min_col_width(23.0)
                .max_col_width(23.0)
                .min_row_height(23.0)
                .show(ui, |ui| {
                    for (index, swatch) in edit::PALETTE.iter().enumerate() {
                        if palette_cell(ui, *color, Some(*swatch), p, false) {
                            *color = *swatch;
                            ui.close();
                        }
                        if (index + 1) % 8 == 0 {
                            ui.end_row();
                        }
                    }
                });

            ui.add_space(4.0);
            egui::Grid::new("custom-colors")
                .spacing(egui::vec2(4.0, 4.0))
                .min_col_width(23.0)
                .max_col_width(23.0)
                .min_row_height(23.0)
                .show(ui, |ui| {
                    for slot in custom.iter() {
                        if palette_cell(ui, *color, *slot, p, true) {
                            if let Some(swatch) = slot {
                                *color = *swatch;
                                ui.close();
                            } else {
                                *custom_open = true;
                            }
                        }
                    }
                });

            ui.add_space(4.0);
            if custom_color_row(ui, *color, *custom_open, p) {
                *custom_open = !*custom_open;
            }
            if *custom_open {
                ui.add_space(4.0);
                let hex_id = egui::Id::new("capture_hex_draft");
                let mut hex_draft = ui
                    .ctx()
                    .data_mut(|d| d.get_temp::<HexDraft>(hex_id).unwrap_or_default());
                if hex_draft.last_color != Some(*color) {
                    hex_draft.text = format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
                    hex_draft.last_color = Some(*color);
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Hex").size(11.0).color(p.muted));
                    ui.add_space(4.0);
                    let hex_resp = ui.add_sized(
                        [82.0, 22.0],
                        egui::TextEdit::singleline(&mut hex_draft.text)
                            .font(egui::FontId::monospace(11.5))
                            .margin(egui::Margin::symmetric(6, 3)),
                    );
                    if hex_resp.changed()
                        && let Some((r, g, b)) = parse_hex_rgb(&hex_draft.text)
                    {
                        *color = edit::Rgba::rgb(r, g, b);
                        hex_draft.last_color = Some(*color);
                    }
                    let enter =
                        hex_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if hex_resp.lost_focus() || enter {
                        if let Some((r, g, b)) = parse_hex_rgb(&hex_draft.text) {
                            *color = edit::Rgba::rgb(r, g, b);
                            push_custom_color(custom, *color);
                        }
                        hex_draft.text = format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
                        hex_draft.last_color = Some(*color);
                    }
                });
                ui.add_space(2.0);
                ui.spacing_mut().slider_width = 144.0;
                ui.spacing_mut().interact_size.y = 18.0;
                let mut changed = false;
                let mut settled = false;
                for (label, value) in [
                    ("R", &mut color.r),
                    ("G", &mut color.g),
                    ("B", &mut color.b),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(label).size(11.0).color(p.muted));
                        let resp = ui.add(
                            egui::Slider::new(value, 0..=255)
                                .show_value(true)
                                .trailing_fill(false),
                        );
                        changed |= resp.changed();
                        settled |= resp.drag_stopped() || resp.lost_focus();
                    });
                }
                if changed {
                    color.a = 255;
                    hex_draft.text = format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
                    hex_draft.last_color = Some(*color);
                }
                if settled {
                    push_custom_color(custom, *color);
                }
                ui.ctx().data_mut(|d| d.insert_temp(hex_id, hex_draft));
            }
        });
}

fn custom_color_row(ui: &mut egui::Ui, color: edit::Rgba, open: bool, p: CapturePalette) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(216.0, CAPTURE_ROW_H), egui::Sense::click());
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.08);
    if hover_t > 0.01 {
        ui.painter()
            .rect_filled(rect, 4.0, p.popup.lerp_to_gamma(p.hover, hover_t));
    }
    let swatch = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::vec2(13.0, 13.0),
    );
    ui.painter().rect_filled(
        swatch,
        3.0,
        Color32::from_rgba_unmultiplied(color.r, color.g, color.b, color.a),
    );
    ui.painter().rect_stroke(
        swatch,
        3.0,
        egui::Stroke::new(1.0_f32, p.swatch_edge),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "RGB / Hex",
        egui::FontId::proportional(12.0),
        p.text,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 24.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b),
        egui::FontId::monospace(10.5),
        p.muted,
    );
    let sign_center = egui::pos2(rect.right() - 10.0, rect.center().y);
    let stroke = egui::Stroke::new(1.25_f32, p.muted);
    ui.painter().line_segment(
        [
            sign_center + egui::vec2(-3.0, 0.0),
            sign_center + egui::vec2(3.0, 0.0),
        ],
        stroke,
    );
    if !open {
        ui.painter().line_segment(
            [
                sign_center + egui::vec2(0.0, -3.0),
                sign_center + egui::vec2(0.0, 3.0),
            ],
            stroke,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn palette_cell(
    ui: &mut egui::Ui,
    current: edit::Rgba,
    swatch: Option<edit::Rgba>,
    p: CapturePalette,
    empty_opens: bool,
) -> bool {
    let (cell, resp) = ui.allocate_exact_size(egui::vec2(23.0, 23.0), egui::Sense::click());
    let fill = egui::Rect::from_center_size(cell.center(), egui::vec2(19.0, 19.0));
    match swatch {
        Some(swatch) => {
            ui.painter().rect_filled(
                fill,
                3.5,
                Color32::from_rgba_unmultiplied(swatch.r, swatch.g, swatch.b, swatch.a),
            );
            ui.painter().rect_stroke(
                fill,
                3.5,
                egui::Stroke::new(1.0_f32, with_alpha(p.swatch_edge, 48)),
                egui::StrokeKind::Inside,
            );
            if current.r == swatch.r && current.g == swatch.g && current.b == swatch.b {
                ui.painter().rect_stroke(
                    fill.expand(2.0),
                    4.5,
                    egui::Stroke::new(1.8_f32, p.accent),
                    egui::StrokeKind::Inside,
                );
            } else if resp.hovered() {
                ui.painter().rect_stroke(
                    fill.expand(1.5),
                    4.0,
                    egui::Stroke::new(1.0_f32, p.muted),
                    egui::StrokeKind::Inside,
                );
            }
        }
        None => {
            ui.painter().rect_stroke(
                fill,
                3.5,
                egui::Stroke::new(1.0_f32, if resp.hovered() { p.muted } else { p.edge }),
                egui::StrokeKind::Inside,
            );
            let c = fill.center();
            let plus = egui::Stroke::new(1.2_f32, if resp.hovered() { p.primary } else { p.muted });
            ui.painter()
                .line_segment([c + egui::vec2(-3.0, 0.0), c + egui::vec2(3.0, 0.0)], plus);
            ui.painter()
                .line_segment([c + egui::vec2(0.0, -3.0), c + egui::vec2(0.0, 3.0)], plus);
        }
    }
    if resp.hovered() {
        resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    resp.clicked() && (swatch.is_some() || empty_opens)
}

fn paint_capture_tool_cursor(
    painter: &egui::Painter,
    editor: &Editor,
    center: egui::Pos2,
    scale: f32,
    text_layout: edit::TextLayout<'_>,
    over_existing_text: bool,
) {
    if editor.tool == Tool::Text {
        if over_existing_text {
            return;
        }
        let line_h = (text_layout.line_height(editor.text_size()) / scale).clamp(14.0, 180.0);
        let half_h = line_h * 0.5;
        let serif = (half_h * 0.30).clamp(3.0, 7.0);
        let top = center.y - half_h;
        let bottom = center.y + half_h;
        let halo = egui::Stroke::new(3.0_f32, Color32::from_black_alpha(180));
        let core = egui::Stroke::new(1.2_f32, Color32::WHITE);
        let segments = [
            [egui::pos2(center.x, top), egui::pos2(center.x, bottom)],
            [
                egui::pos2(center.x - serif, top),
                egui::pos2(center.x + serif, top),
            ],
            [
                egui::pos2(center.x - serif, bottom),
                egui::pos2(center.x + serif, bottom),
            ],
            [
                egui::pos2(center.x - 2.5, center.y),
                egui::pos2(center.x + 2.5, center.y),
            ],
        ];
        for seg in segments {
            painter.line_segment(seg, halo);
        }
        for seg in segments {
            painter.line_segment(seg, core);
        }
        return;
    }

    let diameter = match editor.tool {
        Tool::Arrow
        | Tool::Line
        | Tool::Rect
        | Tool::Ellipse
        | Tool::Triangle
        | Tool::Pen => editor.width / scale,
        Tool::Marker => edit::MARKER_WIDTH / scale,
        Tool::Number => editor.number_size / scale,
        Tool::Select | Tool::Blur | Tool::Text => 0.0,
    };
    if diameter > 0.0 {
        let radius = (diameter * 0.5).clamp(2.0, 64.0);
        painter.circle_stroke(
            center,
            radius + 1.0,
            egui::Stroke::new(1.5_f32, Color32::from_black_alpha(180)),
        );
        painter.circle_stroke(
            center,
            radius,
            egui::Stroke::new(1.0_f32, Color32::WHITE),
        );
        painter.circle_filled(center, 1.0, Color32::WHITE);
    }
}

fn adjust_capture_size_from_scroll(editor: &mut Editor, scroll_y: f32) -> bool {
    if scroll_y == 0.0 {
        return false;
    }
    let delta = -scroll_y.signum();
    if editor.text_at.is_some() {
        let next = (editor.width + delta).clamp(1.6, 48.0);
        editor.set_width(next);
        return true;
    }
    let selected_is_number = editor
        .selected
        .and_then(|i| editor.shapes.get(i))
        .is_some_and(|sh| matches!(sh, Shape::Number { .. }));
    let selected_is_text = editor
        .selected
        .and_then(|i| editor.shapes.get(i))
        .is_some_and(|sh| matches!(sh, Shape::Text { .. }));
    let number_size_ctx = editor.tool == Tool::Number || selected_is_number;
    let text_size_ctx = editor.tool == Tool::Text || selected_is_text;
    let width_tool = matches!(
        editor.tool,
        Tool::Select
            | Tool::Arrow
            | Tool::Line
            | Tool::Rect
            | Tool::Ellipse
            | Tool::Triangle
            | Tool::Pen
            | Tool::Text
    );
    if !width_tool && !number_size_ctx && !text_size_ctx {
        return false;
    }
    if number_size_ctx {
        let next = (editor.number_size + delta * 2.0)
            .clamp(edit::NUMBER_MIN_SIZE, edit::NUMBER_MAX_SIZE);
        editor.apply_number_size(next);
    } else if text_size_ctx {
        let next = (editor.width + delta).clamp(1.6, 48.0);
        editor.set_width(next);
    } else {
        let next = (editor.width + delta).clamp(1.0, 24.0);
        editor.set_width(next);
    }
    true
}

fn capture_ui_hit(ctx: &egui::Context, popup_was_open: bool) -> bool {
    popup_was_open
        || egui::Popup::is_any_open(ctx)
        || ctx.dragged_id().is_some()
        || ctx
            .input(|i| {
                edit::primary_event(i, true)
                    .map(|e| e.0)
                    .or(i.pointer.interact_pos())
            })
            .is_some_and(|pos| {
                ctx.layer_id_at(pos)
                    .is_some_and(|layer| layer.order != egui::Order::Background)
            })
}

pub(crate) fn intersect(frame: Region, selection: Region) -> Option<Region> {
    let left = frame.x.max(selection.x);
    let top = frame.y.max(selection.y);
    let right = (i64::from(frame.x) + i64::from(frame.width))
        .min(i64::from(selection.x) + i64::from(selection.width));
    let bottom = (i64::from(frame.y) + i64::from(frame.height))
        .min(i64::from(selection.y) + i64::from(selection.height));
    if right <= i64::from(left) || bottom <= i64::from(top) {
        return None;
    }
    Some(Region {
        x: left,
        y: top,
        width: (right - i64::from(left)) as u32,
        height: (bottom - i64::from(top)) as u32,
    })
}

fn clip_capture_selection(selection: Region, screens: impl Iterator<Item = Region>) -> Option<Region> {
    // Bound the output by the selected pixels on actual screens. The desktop's
    // overall bounds can include empty space alongside staggered monitors.
    screens
        .filter_map(|screen| intersect(screen, selection))
        .reduce(|a, b| {
            let left = a.x.min(b.x);
            let top = a.y.min(b.y);
            let right = (i64::from(a.x) + i64::from(a.width))
                .max(i64::from(b.x) + i64::from(b.width));
            let bottom = (i64::from(a.y) + i64::from(a.height))
                .max(i64::from(b.y) + i64::from(b.height));
            Region {
                x: left,
                y: top,
                width: (right - i64::from(left)) as u32,
                height: (bottom - i64::from(top)) as u32,
            }
        })
}

pub(super) fn paint_shapes_view(
    painter: &egui::Painter,
    bounds: &Region,
    origin_ui: egui::Pos2,
    px_to_ui: f32,
    editor: &Editor,
    blurs: &crate::blur::Cache,
    checker_light: Option<bool>,
) {
    let paint = |shape: &Shape, patch: Option<&egui::TextureHandle>| {
        // A blur patch already contains the composited layers below it. Replace
        // the area on the same checkerboard instead of blending those layers twice.
        if let Some(light) = checker_light
            && patch.is_some()
            && let Shape::Blur { a, b, .. } = shape
            && let Some(r) = intersect(*bounds, edit::norm_rect(*a, *b))
        {
            let min = map_view(bounds, origin_ui, px_to_ui, (r.x, r.y));
            let size = egui::vec2(r.width as f32, r.height as f32) * px_to_ui;
            let clip = egui::Rect::from_min_size(min, size).intersect(painter.clip_rect());
            if clip.is_positive() {
                studio::paint_checkerboard(
                    &painter.with_clip_rect(clip),
                    painter.clip_rect(),
                    light,
                );
            }
        }
        paint_shape_mapped(painter, bounds, origin_ui, px_to_ui, shape, patch);
    };
    let shapes = &editor.shapes;
    let info = shapes.analysis();
    let mut blur_i = 0;
    for (idx, shape) in shapes.iter().enumerate() {
        if shape.redaction().is_some() {
            continue;
        }
        let patch = if matches!(shape, Shape::Blur { .. }) {
            let tex = blurs.texture(blur_i);
            blur_i += 1;
            tex
        } else {
            None
        };
        if editor.editing_text_index == Some(idx) {
            continue;
        }
        if let Some(r) = info.bounds[idx] {
            let min = map_view(bounds, origin_ui, px_to_ui, (r.x, r.y));
            let size = egui::vec2(r.width as f32, r.height as f32) * px_to_ui;
            if !painter.clip_rect().intersects(egui::Rect::from_min_size(min, size).expand(6.0)) { continue; }
        }
        if matches!(shape, Shape::Marker { .. }) {
            paint_marker_cached(painter, bounds, origin_ui, px_to_ui, shape, info.keys[idx], 1.0);
        } else {
            paint(shape, patch);
        }
    }
    let id = egui::Id::new("live-marker");
    if let Some(Shape::Marker {
        points,
        color,
        width,
    }) = &editor.draft
    {
        let state = painter.ctx().data_mut(|d| {
            d.get_temp_mut_or_default::<Arc<std::sync::Mutex<LiveMarker>>>(id)
                .clone()
        });
        let mut marker = state.lock().unwrap();
        marker.update(painter.ctx(), editor.stroke_id, points, *color, *width);
        marker.paint(painter, bounds, origin_ui, px_to_ui);
    } else {
        painter
            .ctx()
            .data_mut(|d| d.remove::<Arc<std::sync::Mutex<LiveMarker>>>(id));
        if let Some(shape) = &editor.draft
            && shape.redaction().is_none()
        {
            paint(shape, blurs.draft_texture());
        }
    }

    // The same topmost, opaque rectangles as in the flattened output. No texture
    // readback or image-sized allocation is needed while dragging a redaction.
    let draft = editor
        .draft
        .as_ref()
        .and_then(Shape::redaction)
        .filter(|r| r.width >= 2 && r.height >= 2);
    for area in info.redactions.iter().map(|&(_, r)| r).chain(draft) {
        if let Some(r) = intersect(*bounds, area) {
            let min = map_view(bounds, origin_ui, px_to_ui, (r.x, r.y));
            let size = egui::vec2(r.width as f32, r.height as f32) * px_to_ui;
            painter.rect_filled(egui::Rect::from_min_size(min, size), 0.0, Color32::BLACK);
        }
    }
}

fn map_view(bounds: &Region, origin_ui: egui::Pos2, px_to_ui: f32, p: (i32, i32)) -> egui::Pos2 {
    egui::pos2(
        origin_ui.x + (p.0 - bounds.x) as f32 * px_to_ui,
        origin_ui.y + (p.1 - bounds.y) as f32 * px_to_ui,
    )
}

fn map_view_f32(
    bounds: &Region,
    origin_ui: egui::Pos2,
    px_to_ui: f32,
    p: (f32, f32),
) -> egui::Pos2 {
    egui::pos2(
        origin_ui.x + (p.0 - bounds.x as f32) * px_to_ui,
        origin_ui.y + (p.1 - bounds.y as f32) * px_to_ui,
    )
}

// A single sparse mask per stroke. Each tile is updated by max coverage,
// never by blending two translucent segments onto each other.
const TILE: i32 = 128;
#[derive(Default)]
struct LiveMarker {
    tiles: std::collections::HashMap<(i32, i32), MarkerTile>,
    id: u64,
    count: usize,
    last: Option<(i32, i32)>,
    style: Option<(edit::Rgba, f32)>,
}
#[derive(Default)]
struct MarkerTile {
    mask: Vec<u8>,
    texture: Option<egui::TextureHandle>,
}
impl LiveMarker {
    fn update(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        points: &[(i32, i32)],
        color: edit::Rgba,
        width: f32,
    ) {
        let style = Some((color, width));
        if id != self.id
            || style != self.style
            || self.count > points.len()
            || (self.count > 0 && self.last != points.get(self.count - 1).copied())
        {
            *self = Self {
                id,
                style,
                ..Default::default()
            };
        }
        if points.len() == self.count {
            return;
        }
        let radius = (width * 0.5).max(0.5);
        let pad = radius.ceil() as i32 + 2;
        let size = [TILE as usize; 2];
        let mut dirty = std::collections::HashMap::new();
        for i in self.count..points.len() {
            let a = points[i.saturating_sub(1)];
            let b = points[i];
            // Split large jumps into short spans for tile discovery only.
            let spans =
                a.0.abs_diff(b.0)
                    .max(a.1.abs_diff(b.1))
                    .div_ceil(TILE as u32)
                    .max(1);
            let mut seen = std::collections::HashSet::new();
            let mut p = a;
            for step in 1..=spans {
                let lerp =
                    |x: i32, y: i32| x + ((y - x) as i64 * step as i64 / spans as i64) as i32;
                let q = (lerp(a.0, b.0), lerp(a.1, b.1));
                for y in
                    (p.1.min(q.1) - pad).div_euclid(TILE)..=(p.1.max(q.1) + pad).div_euclid(TILE)
                {
                    for x in (p.0.min(q.0) - pad).div_euclid(TILE)
                        ..=(p.0.max(q.0) + pad).div_euclid(TILE)
                    {
                        let origin = (x * TILE, y * TILE);
                        if !seen.insert(origin) {
                            continue;
                        }
                        let tile = self.tiles.entry(origin).or_default();
                        tile.mask.resize((TILE * TILE) as usize, 0);
                        if let Some((lo, hi)) =
                            edit::stamp_marker(&mut tile.mask, size, origin, 1.0, radius, &[a, b])
                        {
                            let (min, max) = dirty.entry(origin).or_insert((lo, hi));
                            for axis in 0..2 {
                                min[axis] = min[axis].min(lo[axis]);
                                max[axis] = max[axis].max(hi[axis]);
                            }
                        }
                    }
                }
                p = q;
            }
        }
        for (origin, ([x, y], [right, bottom])) in dirty {
            let tile = self.tiles.get_mut(&origin).unwrap();
            let opts = egui::TextureOptions::NEAREST;
            if let Some(tex) = &mut tile.texture {
                let width = right - x;
                let height = bottom - y;
                let pixels = tile
                    .mask
                    .chunks_exact(size[0])
                    .skip(y)
                    .take(height)
                    .flat_map(|row| row[x..right].iter().copied());
                let image =
                    egui::ColorImage::new([width, height], edit::marker_pixels(pixels, color));
                tex.set_partial([x, y], image, opts);
                crate::perf::upload(ctx, width * height * 4, Duration::ZERO);
            } else {
                let image = egui::ColorImage::new(
                    size,
                    edit::marker_pixels(tile.mask.iter().copied(), color),
                );
                tile.texture = Some(ctx.load_texture("marker-draft", image, opts));
                crate::perf::upload(ctx, tile.mask.len() * 4, Duration::ZERO);
            }
        }
        self.count = points.len();
        self.last = points.last().copied();
    }
    fn paint(&self, painter: &egui::Painter, bounds: &Region, origin: egui::Pos2, scale: f32) {
        for (&(x, y), tile) in &self.tiles {
            let rect = egui::Rect::from_min_max(
                map_view(bounds, origin, scale, (x, y)),
                map_view(bounds, origin, scale, (x + TILE, y + TILE)),
            );
            if painter.clip_rect().intersects(rect)
                && let Some(tex) = &tile.texture
            {
                painter.image(
                    tex.id(),
                    rect,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }
    }
}

#[derive(Clone, Default)]
struct MarkerTexCache {
    bytes: usize,
    entries: std::collections::HashMap<u64, (Region, egui::TextureHandle)>,
    order: std::collections::VecDeque<u64>,
}

fn paint_marker_cached(
    painter: &egui::Painter,
    bounds: &Region,
    origin_ui: egui::Pos2,
    px_to_ui: f32,
    shape: &Shape,
    key: u64,
    opacity: f32,
) {
    let Shape::Marker {
        points,
        color,
        width,
    } = shape
    else {
        return;
    };
    if points.is_empty() || color.a == 0 {
        return;
    }
    let ctx = painter.ctx();
    let cache_id = egui::Id::new("xscreen_marker_tex_cache");
    let cached = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<MarkerTexCache>(cache_id).entries.get(&key).cloned()
    });

    let (world_rect, tex) = if let Some(hit) = cached {
        hit
    } else {
        let Some((world_rect, size, pixels)) = edit::rasterize_marker_rgba(points, *color, *width, 1024)
        else {
            return;
        };
        let image = egui::ColorImage::new(size, pixels);
        let tex = ctx.load_texture(
            format!("marker-{key:016x}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<MarkerTexCache>(cache_id);
            cache.bytes += tex.byte_size();
            while cache.bytes > 32 * 1024 * 1024 {
                if let Some(old) = cache.order.pop_front() {
                    if let Some((_, old)) = cache.entries.remove(&old) { cache.bytes -= old.byte_size(); }
                } else {
                    break;
                }
            }
            cache.order.push_back(key);
            cache.entries.insert(key, (world_rect, tex.clone()));
        });
        (world_rect, tex)
    };

    let min = map_view(bounds, origin_ui, px_to_ui, (world_rect.x, world_rect.y));
    let max = map_view(
        bounds,
        origin_ui,
        px_to_ui,
        (
            world_rect.x + world_rect.width as i32,
            world_rect.y + world_rect.height as i32,
        ),
    );
    painter.image(
        tex.id(),
        egui::Rect::from_min_max(min, max),
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE.gamma_multiply(opacity),
    );
}

fn stroke_open_polyline(painter: &egui::Painter, pts: &[egui::Pos2], stroke: egui::Stroke) {
    if pts.is_empty() {
        return;
    }
    let cap = stroke.width * 0.5;
    for pair in pts.windows(2) {
        painter.line_segment([pair[0], pair[1]], stroke);
    }
    for &p in pts {
        painter.circle_filled(p, cap, stroke.color);
    }
}

fn stroke_closed_polygon(painter: &egui::Painter, pts: &[egui::Pos2], stroke: egui::Stroke) {
    if pts.len() < 2 {
        return;
    }
    let cap = stroke.width * 0.5;
    for i in 0..pts.len() {
        painter.line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
    }
    for &p in pts {
        painter.circle_filled(p, cap, stroke.color);
    }
}

pub(super) fn paint_shape_mapped(
    painter: &egui::Painter,
    bounds: &Region,
    origin_ui: egui::Pos2,
    px_to_ui: f32,
    shape: &Shape,
    blur_texture: Option<&egui::TextureHandle>,
) {
    paint_shape_mapped_with_opacity(painter, bounds, origin_ui, px_to_ui, shape, blur_texture, 1.0);
}

pub(super) fn paint_shape_mapped_with_opacity(
    painter: &egui::Painter,
    bounds: &Region,
    origin_ui: egui::Pos2,
    px_to_ui: f32,
    shape: &Shape,
    blur_texture: Option<&egui::TextureHandle>,
    opacity: f32,
) {
    let opacity = opacity.clamp(0.0, 1.0);
    let color_of = |c: edit::Rgba| {
        let a = (c.a as f32 * opacity).round().clamp(0.0, 255.0) as u8;
        Color32::from_rgba_unmultiplied(c.r, c.g, c.b, a)
    };
    let map = |p: (i32, i32)| map_view(bounds, origin_ui, px_to_ui, p);
    let map_f = |p: (f32, f32)| map_view_f32(bounds, origin_ui, px_to_ui, p);
    match shape {
        Shape::Line { a, b, color, width } => {
            painter.line_segment(
                [map(*a), map(*b)],
                egui::Stroke::new((*width * px_to_ui).max(1.0), color_of(*color)),
            );
        }
        Shape::Arrow { a, b, color, width } => {
            let af = (a.0 as f32, a.1 as f32);
            let bf = (b.0 as f32, b.1 as f32);
            let ink = color_of(*color);
            if let Some(g) = edit::arrow_geometry_f32(af, bf, *width) {
                let stroke_w = (*width * px_to_ui).max(1.0);
                if let Some(shaft_end) = g.shaft_end {
                    let p_start = map_f(af);
                    let p_end = map_f(shaft_end);
                    painter.line_segment([p_start, p_end], egui::Stroke::new(stroke_w, ink));
                    if stroke_w >= 2.5 {
                        painter.circle_filled(p_start, stroke_w * 0.5, ink);
                    }
                }
                painter.add(egui::Shape::convex_polygon(
                    vec![map_f(g.tip), map_f(g.wing_left), map_f(g.wing_right)],
                    ink,
                    egui::Stroke::NONE,
                ));
            }
        }
        Shape::Rect {
            a,
            b,
            color,
            width,
            filled,
            angle,
        } => {
            if a == b {
                return;
            }
            let r = edit::norm_rect(*a, *b);
            let stroke_w = (*width * px_to_ui).max(1.0);
            let ink = color_of(*color);
            if angle.abs() < 1e-4 {
                let rect = egui::Rect::from_min_max(
                    map((r.x, r.y)),
                    map((r.x + r.width as i32, r.y + r.height as i32)),
                );
                if *filled || rect.width() <= stroke_w * 2.0 || rect.height() <= stroke_w * 2.0 {
                    let filled_r = egui::Rect::from_min_max(
                        rect.min,
                        egui::pos2(
                            rect.max.x.max(rect.min.x + 1.0),
                            rect.max.y.max(rect.min.y + 1.0),
                        ),
                    );
                    painter.rect_filled(filled_r, 0.0, ink);
                } else {
                    painter.rect_stroke(
                        rect,
                        0.0,
                        egui::Stroke::new(stroke_w, ink),
                        egui::StrokeKind::Inside,
                    );
                }
            } else {
                let outer = edit::rect_corners_f32(*a, *b, *angle).map(map_f);
                let rw_ui = r.width as f32 * px_to_ui;
                let rh_ui = r.height as f32 * px_to_ui;
                if *filled || rw_ui <= stroke_w * 2.0 || rh_ui <= stroke_w * 2.0 {
                    painter.add(egui::Shape::convex_polygon(
                        outer.to_vec(),
                        ink,
                        egui::Stroke::NONE,
                    ));
                } else {
                    let t_img = stroke_w / px_to_ui.max(1e-4);
                    let l = r.x as f32 + t_img;
                    let t = r.y as f32 + t_img;
                    let rr = (r.x + r.width as i32) as f32 - t_img;
                    let bb = (r.y + r.height as i32) as f32 - t_img;
                    let c = (
                        r.x as f32 + r.width as f32 * 0.5,
                        r.y as f32 + r.height as f32 * 0.5,
                    );
                    let inner = [
                        map_f(edit::rotate_pt((l, t), c, *angle)),
                        map_f(edit::rotate_pt((rr, t), c, *angle)),
                        map_f(edit::rotate_pt((rr, bb), c, *angle)),
                        map_f(edit::rotate_pt((l, bb), c, *angle)),
                    ];
                    for i in 0..4 {
                        let j = (i + 1) % 4;
                        painter.add(egui::Shape::convex_polygon(
                            vec![outer[i], outer[j], inner[j], inner[i]],
                            ink,
                            egui::Stroke::NONE,
                        ));
                    }
                }
            }
        }
        Shape::Ellipse {
            a,
            b,
            color,
            width,
            filled,
            angle,
        } => {
            if a == b {
                return;
            }
            let r = edit::norm_rect(*a, *b);
            let ink = color_of(*color);
            let stroke = egui::Stroke::new((*width * px_to_ui).max(1.0), ink);
            if angle.abs() < 1e-4 {
                let rect = egui::Rect::from_min_max(
                    map((r.x, r.y)),
                    map((r.x + r.width as i32, r.y + r.height as i32)),
                );
                if *filled {
                    painter.add(egui::Shape::ellipse_filled(
                        rect.center(),
                        rect.size() * 0.5,
                        ink,
                    ));
                    return;
                }
                if rect.width() < 2.0 || rect.height() < 2.0 {
                    stroke_open_polyline(painter, &[rect.min, rect.max], stroke);
                } else {
                    let min_dim = rect.width().min(rect.height());
                    let max_dim = rect.width().max(rect.height());
                    if min_dim < (stroke.width * 2.5).max(6.0) || max_dim > min_dim * 2.5 {
                        const SEGMENTS: usize = 48;
                        let c = rect.center();
                        let rx = rect.width() * 0.5;
                        let ry = rect.height() * 0.5;
                        let pts: Vec<egui::Pos2> = (0..SEGMENTS)
                            .map(|i| {
                                let t = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
                                egui::pos2(c.x + rx * t.cos(), c.y + ry * t.sin())
                            })
                            .collect();
                        stroke_closed_polygon(painter, &pts, stroke);
                    } else {
                        painter.add(egui::Shape::ellipse_stroke(
                            rect.center(),
                            rect.size() * 0.5,
                            stroke,
                        ));
                    }
                }
            } else {
                const SEGMENTS: usize = 64;
                let rx = r.width as f32 * 0.5;
                let ry = r.height as f32 * 0.5;
                let c = (r.x as f32 + rx, r.y as f32 + ry);
                let pts: Vec<egui::Pos2> = (0..SEGMENTS)
                    .map(|i| {
                        let t = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
                        let pt = edit::rotate_pt((c.0 + rx * t.cos(), c.1 + ry * t.sin()), c, *angle);
                        map_f(pt)
                    })
                    .collect();
                if *filled {
                    painter.add(egui::Shape::convex_polygon(pts, ink, egui::Stroke::NONE));
                } else {
                    let min_dim = (r.width.min(r.height) as f32) * px_to_ui;
                    let max_dim = (r.width.max(r.height) as f32) * px_to_ui;
                    if min_dim < (stroke.width * 2.5).max(6.0) || max_dim > min_dim * 2.5 {
                        stroke_closed_polygon(painter, &pts, stroke);
                    } else {
                        painter.add(egui::Shape::closed_line(pts, stroke));
                    }
                }
            }
        }
        Shape::Triangle {
            a,
            b,
            color,
            width,
            filled,
            angle,
        } => {
            if a == b {
                return;
            }
            let ink = color_of(*color);
            let pts: [egui::Pos2; 3] = edit::triangle_points_f32(*a, *b, *angle).map(map_f);
            if *filled {
                painter.add(egui::Shape::convex_polygon(
                    pts.to_vec(),
                    ink,
                    egui::Stroke::NONE,
                ));
            } else {
                let stroke = egui::Stroke::new((*width * px_to_ui).max(1.0), ink);
                stroke_closed_polygon(painter, &pts, stroke);
            }
        }
        Shape::Pen {
            points,
            color,
            width,
        } => {
            if points.len() >= 2 {
                let mut pts = Vec::new();
                for (i, p) in points.iter().copied().map(map).enumerate() {
                    if i + 1 == points.len() || pts.last().is_none_or(|prev| p.distance_sq(*prev) >= 1.0) {
                        pts.push(p);
                    }
                }
                stroke_open_polyline(
                    painter,
                    &pts,
                    egui::Stroke::new((*width * px_to_ui).max(1.0), color_of(*color)),
                );
            }
        }
        Shape::Marker { .. } => {
            let mut hash = DefaultHasher::new();
            studio::hash_shape(shape, &mut hash);
            paint_marker_cached(painter, bounds, origin_ui, px_to_ui, shape, hash.finish(), opacity);
        }
        Shape::Text {
            at,
            text,
            color,
            size,
        } => {
            let text_layout = edit::TextLayout {
                ctx: painter.ctx(),
                px_to_ui,
            };
            painter.galley(map(*at), text_layout.galley(text, *size), color_of(*color));
        }
        Shape::Number {
            at,
            n,
            color,
            size,
        } => {
            let c = map(*at);
            let radius = (*size * 0.5 * px_to_ui).max(4.0);
            painter.circle_filled(c, radius, color_of(*color));
            let font_px = edit::number_font_size(*size, *n);
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                n.to_string(),
                egui::FontId::proportional((font_px * px_to_ui).max(6.0)),
                color_of(color.contrast_text()),
            );
        }
        Shape::Blur { a, b, .. } => {
            if opacity < 0.999 {
                let r = edit::norm_rect(*a, *b);
                if r.width >= 2 && r.height >= 2 {
                    let rect = egui::Rect::from_min_max(
                        map((r.x, r.y)),
                        map((r.x + r.width as i32, r.y + r.height as i32)),
                    );
                    let alpha = (90.0 * opacity).round().clamp(0.0, 255.0) as u8;
                    painter.rect_filled(
                        rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(150, 165, 185, alpha),
                    );
                }
                return;
            }
            let Some(blur_texture) = blur_texture else {
                return;
            };
            let Some(r) = intersect(*bounds, edit::norm_rect(*a, *b)) else {
                return;
            };
            let rect = egui::Rect::from_min_max(
                map((r.x, r.y)),
                map((r.x + r.width as i32, r.y + r.height as i32)),
            );
            painter.image(
                blur_texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_input_separates_canvas_controls_and_popup_dismissal() {
        let ctx = egui::Context::default();
        let draw = |ctx: &egui::Context| {
            egui::CentralPanel::default().show(ctx, |_| {});
            egui::Area::new(egui::Id::new("test-toolbar"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(100.0, 100.0))
                .movable(false)
                .show(ctx, |ui| {
                    ui.add_sized([100.0, 34.0], egui::Button::new("Tool"));
                });
        };
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), draw);
        }
        for (pos, over_control) in [
            (egui::pos2(20.0, 20.0), false),
            (egui::pos2(120.0, 115.0), true),
        ] {
            let input = egui::RawInput {
                events: vec![egui::Event::PointerMoved(pos)],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                assert_eq!(capture_ui_hit(ctx, false), over_control);
                assert!(
                    capture_ui_hit(ctx, true),
                    "popup dismissal must not reach canvas"
                );
                draw(ctx);
            });
        }
    }

    #[test]
    fn capture_theme_switches_every_surface() {
        let light = capture_palette(true);
        let dark = capture_palette(false);
        assert!(light.light);
        assert!(!dark.light);
        assert_eq!(capture_visuals(light).panel_fill, light.panel);
        assert_eq!(capture_visuals(dark).panel_fill, dark.panel);
        assert!(light.panel.r() > light.text.r());
        assert!(dark.panel.r() < dark.text.r());
        assert_ne!(light.surface, dark.surface);
        assert_ne!(light.popup, dark.popup);
        assert_ne!(light.swatch_edge, dark.swatch_edge);
    }

    #[test]
    fn handle_hit_test_matches_corner_and_edge_points() {
        let region = Region {
            x: 100,
            y: 100,
            width: 200,
            height: 100,
        };
        assert_eq!(hit_test_handle(region, 102, 98, 8), Some(Handle::TopLeft));
        assert_eq!(hit_test_handle(region, 200, 100, 8), Some(Handle::Top));
        assert_eq!(hit_test_handle(region, 305, 95, 8), Some(Handle::TopRight));
        assert_eq!(hit_test_handle(region, 300, 150, 8), Some(Handle::Right));
        assert_eq!(
            hit_test_handle(region, 300, 200, 8),
            Some(Handle::BottomRight)
        );
        assert_eq!(hit_test_handle(region, 200, 200, 8), Some(Handle::Bottom));
        assert_eq!(
            hit_test_handle(region, 100, 200, 8),
            Some(Handle::BottomLeft)
        );
        assert_eq!(hit_test_handle(region, 100, 150, 8), Some(Handle::Left));
        assert_eq!(hit_test_handle(region, 200, 150, 8), None);
    }

    #[test]
    fn intersect_drops_frame_outside_selection() {
        let frame = Region {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        };
        let selection = Region {
            x: 80,
            y: 90,
            width: 40,
            height: 20,
        };
        assert_eq!(
            intersect(frame, selection),
            Some(Region {
                x: 80,
                y: 90,
                width: 20,
                height: 10,
            })
        );
    }

    #[test]
    fn capture_selection_clips_to_screen_edges_and_rejects_empty_space() {
        let screen = edit::norm_rect((-100, -80), (0, 0));
        let selection = edit::norm_rect((20, 15), (-120, -95));
        assert_eq!(
            clip_capture_selection(selection, [screen].into_iter()),
            Some(screen)
        );

        let outside = edit::norm_rect((-100, -100), (0, -80));
        assert_eq!(clip_capture_selection(outside, [screen].into_iter()), None);
    }

    #[test]
    fn capture_selection_clips_against_the_selected_parts_of_staggered_screens() {
        let left = edit::norm_rect((-100, 0), (0, 100));
        let right = edit::norm_rect((0, 40), (100, 140));
        let screens = [left, right];

        let across = edit::norm_rect((-30, -10), (50, 150));
        assert_eq!(
            clip_capture_selection(across, screens.into_iter()),
            Some(edit::norm_rect((-30, 0), (50, 140)))
        );

        let above_right = edit::norm_rect((20, 0), (50, 60));
        assert_eq!(
            clip_capture_selection(above_right, screens.into_iter()),
            Some(edit::norm_rect((20, 40), (50, 60)))
        );
    }

    #[test]
    fn dimension_badge_avoids_toolbar_overlap_when_flipped_above() {
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
        let sel = egui::Rect::from_min_size(egui::pos2(300.0, 720.0), egui::vec2(180.0, 60.0));
        let badge_size = egui::vec2(76.0, 24.0);
        let toolbar = egui::Rect::from_min_size(egui::pos2(100.0, 676.0), egui::vec2(380.0, 36.0));
        let pos = dimension_badge_pos(sel, badge_size, screen, &[toolbar]);
        let badge = egui::Rect::from_min_size(pos, badge_size);
        assert!(
            !badge.intersects(toolbar),
            "badge should not overlap toolbar"
        );
        assert!(screen.contains_rect(badge), "badge must stay on screen");
    }

    #[test]
    fn parse_hex_rgb_accepts_full_and_short_hex() {
        assert_eq!(parse_hex_rgb("#D4A94E"), Some((212, 169, 78)));
        assert_eq!(parse_hex_rgb("1b1d22"), Some((27, 29, 34)));
        assert_eq!(parse_hex_rgb("#f80"), Some((255, 136, 0)));
        assert_eq!(parse_hex_rgb("0Af"), Some((0, 170, 255)));
        assert_eq!(parse_hex_rgb("#12345"), None);
        assert_eq!(parse_hex_rgb("zzzzzz"), None);
    }

    fn stub_app() -> App {
        let (_ev_tx, events) = mpsc::channel();
        let (frame_sender, frames) = mpsc::channel();
        App {
            native: Native::stub(),
            events,
            frames,
            frame_sender,
            generation: 0,
            pending: false,
            overlay: Vec::new(),
            pins: Vec::new(),
            next_pin_id: 1,
            raw_frames: Default::default(),
            preparing_pins: Default::default(),
            selection: None,
            drag: DragState::Idle,
            overlay_shape_drag: None,
            editor: Editor::default(),
            editing: false,
            timing: None,
            perf: Default::default(),
            settings: true,
            hotkey: None,
            repeat_hotkey: Some(Hotkey::default_repeat()),
            draft: Hotkey::default(),
            recording_hotkey: false,
            recording_target: HotkeyTarget::Capture,
            recording_modifiers: 0,
            recording_started_frame: 0,
            config: Config::default(),
            folder_draft: String::new(),
            error: None,
            applying: false,
            applying_repeat: false,
            toolbar_h_measured: None,
            toolbar_v_measured: None,
            page: Page::Album,
            album: crate::album::Album::default(),
            studio: ImageStudio::default(),
            updater: Updater::default(),
            next_update_check: Instant::now(),
            last_update_ui_tag: None,
            scroll_updates_frames: 0,
            install_requested: false,
            installs: Some(mpsc::channel().0),
            capture_exports: Vec::new(),
            editor_discard: None,
            restore_main_after_capture: false,
            focus_main: false,
            main_window_pos: None,
            restore_window_pos: None,
            applied_window_theme: None,
            applied_ui_theme: None,
            was_settings_open: false,
            idle_power_mode: false,
            idle_trim_frames: 0,
            toolbar_warmed: false,
            dxgi_idle_evict_at: None,
            windows: Vec::new(),
            last_pointer: None,
            recovery_available: false,
            countdown: None,
            pending_repeat_region: None,
            overlay_banner: None,
            pending_scroll_select: false,
            scroll_live: None,
            scroll_review: None,
        }
    }

    fn studio_raw_input() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1020.0, 660.0),
            )),
            ..Default::default()
        }
    }

    #[test]
    fn capture_and_studio_produce_identical_edits_at_different_scales() {
        let capture_ctx = egui::Context::default();
        let studio_ctx = egui::Context::default();
        ui::install_fonts(&studio_ctx);
        let mut app = stub_app();
        app.page = Page::Editor;
        app.studio
            .load_raw_bgra(None, vec![255; 600 * 400 * 4], [600, 400], &studio_ctx);
        app.studio.fit_mode = false;
        app.studio.zoom = 1.25;
        let display = Display {
            index: 0,
            bounds: Region {
                x: -600,
                y: -100,
                width: 600,
                height: 400,
            },
            scale: 1.5,
        };
        app.selection = Some(display.bounds);
        app.editing = true;
        let anchor = egui::pos2(450., 350.);
        for _ in 0..2 {
            let mut input = studio_raw_input();
            input.events.push(egui::Event::PointerMoved(anchor));
            let _ = studio_ctx.run(input, |ctx| ui::show(&mut app, ctx));
        }
        let (x, y) = app.studio.cursor_img_pos.unwrap();
        for (tool, start, end) in [
            (Tool::Rect, (0, 0), (80, 60)),
            (Tool::Select, (80, 60), (92, 72)),
            // Stay clear of the top-middle resize handle at both DPI scales.
            (Tool::Select, (24, 0), (36, 16)),
            (Tool::Pen, (-40, -40), (-20, -24)),
            (Tool::Blur, (-60, -60), (40, 40)),
        ] {
            app.editor.select_tool(tool);
            app.studio.editor.select_tool(tool);
            for ((dx, dy), pressed) in [(start, true), (end, false)] {
                let event = |pos| egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                };
                let pt = (x + dx - 600, y + dy - 100);
                let mut input = studio_raw_input();
                input.events.push(event(egui::pos2(
                    (x + dx) as f32 / 1.5,
                    (y + dy) as f32 / 1.5,
                )));
                let _ = capture_ctx.run(input, |ctx| {
                    app.capture_pointer(
                        ctx,
                        display,
                        &CaptureInput {
                            cursor_phys: Some(pt),
                            changed: true,
                            window: None,
                            targets_x: vec![],
                            targets_y: vec![],
                        },
                        false,
                        &mut ToolbarActions::default(),
                    );
                });
                let mut input = studio_raw_input();
                input
                    .events
                    .push(event(anchor + egui::vec2(dx as f32, dy as f32) * 1.25));
                let _ = studio_ctx.run(input, |ctx| ui::show(&mut app, ctx));
            }
            let mut normalized = app.editor.shapes.to_vec();
            for shape in &mut normalized {
                edit::translate_shape(shape, 600, 100);
            }
            assert_eq!(normalized.as_slice(), app.studio.editor.shapes.as_slice());
            assert_eq!(app.editor.selected, app.studio.editor.selected);
        }
        assert!(
            matches!(app.editor.shapes.as_slice(), [Shape::Rect { a, b, .. }, Shape::Pen { .. }, Shape::Blur { .. }]
            if *a == (x - 600 + 12, y - 100 + 16) && *b == (x - 600 + 104, y - 100 + 88))
        );
    }

    #[test]
    fn redaction_can_be_selected_from_capture_and_compact_studio_controls() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.config.lang = crate::i18n::Lang::Tr;
        app.page = Page::Editor;
        app.studio
            .load_raw_bgra(None, vec![255; 80 * 80 * 4], [80, 80], &ctx);
        app.studio.editor.select_tool(Tool::Blur);
        let button = |pos, button, pressed| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Default::default(),
                },
            ]
        };
        let mut bar = egui::Rect::NOTHING;
        let mut frame = |studio: bool, events, bar: &mut egui::Rect| {
            let mut input = studio_raw_input();
            input.screen_rect.as_mut().unwrap().max.x = 680.0;
            input.events = events;
            ctx.run(input, |ctx| {
                if studio {
                    ui::show(&mut app, ctx);
                } else {
                    *bar = egui::Area::new(egui::Id::new("blur-menu"))
                        .fixed_pos(egui::pos2(120., 80.))
                        .movable(false)
                        .show(ctx, |ui| {
                            render_capture_bar_entries(
                                ui,
                                &[BarEntry::Item(CaptureToolItem::Blur)],
                                false,
                                &mut app.editor,
                                &mut app.editing,
                                &Strings::new(app.config.lang),
                                capture_palette(false),
                                &mut ToolbarActions::default(),
                            );
                        })
                        .response
                        .rect;
                }
            })
        };
        for studio in [false, true] {
            frame(studio, vec![], &mut bar);
            if !studio {
                frame(false, vec![], &mut bar);
                let pos = bar.center();
                frame(false, vec![egui::Event::PointerMoved(pos)], &mut bar);
                for down in [true, false] {
                    let events = button(pos, egui::PointerButton::Secondary, down);
                    frame(false, events, &mut bar);
                }
            }
            frame(studio, vec![], &mut bar);
            let output = frame(studio, vec![], &mut bar);
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Karart" => {
                        let rect = t.visual_bounding_rect();
                        assert!(s.clip_rect.contains_rect(rect) && rect.right() <= 680.0);
                        Some(rect.center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Karart missing: studio={studio}"));
            for down in [true, false] {
                let events = button(pos, egui::PointerButton::Primary, down);
                frame(studio, events, &mut bar);
            }
        }
        assert!(app.editing);
        assert_eq!(app.editor.tool, Tool::Blur);
        assert_eq!(app.editor.blur, BlurKind::Redact);
        assert_eq!(app.studio.editor.blur, BlurKind::Redact);
    }

    #[test]
    fn redaction_survives_capture_transfer_and_png_copy_without_saving_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = stub_app();
        app.config.save_dir = dir.path().to_string_lossy().into_owned();
        assert!(!app.config.save_original);
        let bounds = edit::norm_rect((-30, -5), (-10, 7));
        app.selection = Some(bounds);
        app.raw_frames = Arc::new(vec![Frame {
            bounds,
            bgra: [51, 102, 240, 0].repeat(20 * 12),
        }]);
        app.editor.select_blur(BlurKind::Redact);
        app.editor.begin((-14, 5));
        app.editor.update_draft((-35, -3), false, true);
        let frame = app.selection_snapshot().unwrap().render();
        for (i, pixel) in frame.bgra.as_chunks::<4>().0.iter().enumerate() {
            let hidden = i % 20 < 16 && (2..10).contains(&(i / 20));
            let expected = if hidden {
                [0, 0, 0, 255]
            } else {
                [51, 102, 240, 255]
            };
            assert_eq!(*pixel, expected);
        }
        let mut copied = false;
        let failed = Export::Copy.attempt(&frame, None, true, |png| {
            let (decoded, size) = crate::png_image::decode_bytes(&png.unwrap()).unwrap();
            assert_eq!(size, [20, 12]);
            assert_eq!(decoded, frame.bgra);
            copied = true;
            Ok(())
        });
        assert!(copied && failed.is_none());
        let ctx = egui::Context::default();
        app.transfer_selection(&ctx);
        assert!(!app.studio.saving && app.studio.source_path.is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
        assert_eq!(app.studio.snapshot().unwrap().render().bgra, frame.bgra);
        app.studio.editor.select_shape_index(Some(0));
        app.studio.editor.select_blur(BlurKind::Mosaic);
        assert_ne!(app.studio.snapshot().unwrap().render().bgra, frame.bgra);
        app.studio.undo(&ctx);
        assert_eq!(app.studio.snapshot().unwrap().render().bgra, frame.bgra);
    }

    #[test]
    fn redaction_preview_covers_later_ink_at_zoom_without_filter_textures() {
        let ctx = egui::Context::default();
        let canvas = edit::norm_rect((-30, 0), (70, 80));
        let mut editor = Editor::default();
        let mut cache = crate::blur::Cache::default();
        editor.select_blur(BlurKind::Redact);
        editor.begin((-35, 12));
        editor.update_draft((10, 42), false, false);
        for committed in [false, true] {
            if committed {
                assert!(editor.commit());
                editor.push(Shape::Line {
                    a: (-25, 24),
                    b: (20, 24),
                    color: edit::Rgba::rgb(255, 255, 255),
                    width: 4.0,
                });
            }
            cache.sync(&ctx, canvas, &vec![255; 100 * 80 * 4], &editor, false);
            assert!(cache.draft_texture().is_none() && cache.texture(0).is_none());
            let output = ctx.run(studio_raw_input(), |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::background());
                let origin = egui::pos2(20., 10.);
                paint_shapes_view(&painter, &canvas, origin, 1.5, &editor, &cache, None);
            });
            let egui::Shape::Rect(rect) = &output.shapes.last().unwrap().shape else {
                panic!("expected a topmost opaque mask");
            };
            assert_eq!(rect.fill, Color32::BLACK);
            assert_eq!(
                rect.rect,
                egui::Rect::from_min_max(egui::pos2(20., 28.), egui::pos2(80., 73.))
            );
        }
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.5,
        };
        assert_eq!(editor.shapes.hit((-10, 24), 5.0, layout), Some(0));
    }

    #[test]
    fn export_commits_live_text_exactly_once_on_both_surfaces() {
        let mut app = stub_app();
        let bounds = Region {
            x: 0,
            y: 0,
            width: 240,
            height: 100,
        };
        let pixels = vec![255; 240 * 100 * 4];
        app.selection = Some(bounds);
        app.raw_frames = Arc::new(vec![Frame {
            bounds,
            bgra: pixels.clone(),
        }]);
        app.studio
            .load_raw_bgra(None, pixels.clone(), [240, 100], &egui::Context::default());
        for editor in [&mut app.editor, &mut app.studio.editor] {
            editor.begin_text((12, 16));
            editor.text = "İstanbul".into();
        }
        for _ in 0..2 {
            let capture = app.selection_snapshot().unwrap();
            let studio = app.studio.snapshot().unwrap();
            assert!(
                matches!(capture.shapes.as_slice(), [Shape::Text { text, .. }] if &**text == "İstanbul")
            );
            assert_eq!(capture.shapes.as_slice(), studio.shapes.as_slice());
            let rendered = capture.render().bgra;
            assert_ne!(rendered, pixels);
            assert_eq!(rendered, studio.render().bgra);
        }
    }

    #[test]
    fn studio_uses_button_positions_even_if_the_pointer_moves_after_release() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.page = Page::Editor;
        app.studio
            .load_raw_bgra(None, vec![255; 600 * 400 * 4], [600, 400], &ctx);
        app.studio.fit_mode = false;
        app.studio.zoom = 1.0;
        let frame = |app: &mut App, events| {
            let mut input = studio_raw_input();
            input.events = events;
            let _ = ctx.run(input, |ctx| ui::show(app, ctx));
        };
        let start = egui::pos2(450.0, 350.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        let moved = egui::Event::PointerMoved;
        frame(&mut app, vec![moved(start)]);
        frame(&mut app, vec![moved(start)]);
        let (x, y) = app.studio.cursor_img_pos.unwrap();
        for (tool, dx, dy) in [(Tool::Arrow, 4, 2), (Tool::Pen, 1, 0), (Tool::Rect, 40, 40)] {
            app.studio.editor.select_shape_index(None);
            app.studio.editor.select_tool(tool);
            let end = start + egui::vec2(dx as f32, dy as f32);
            frame(
                &mut app,
                vec![
                    button(start, true),
                    button(end, false),
                    moved(end + egui::vec2(20., 20.)),
                ],
            );
            match app.studio.editor.shapes.last().unwrap() {
                Shape::Arrow { a, b, .. } | Shape::Rect { a, b, .. } => {
                    assert_eq!((*a, *b), ((x, y), (x + dx, y + dy)));
                }
                Shape::Pen { points, .. } => assert_eq!(points.as_slice(), &[(x, y), (x + 1, y)]),
                _ => panic!(),
            }
        }
        let corner = start + egui::vec2(40., 40.);
        frame(&mut app, vec![button(corner, true)]);
        frame(
            &mut app,
            vec![button(corner + egui::vec2(12., 15.), false), moved(start)],
        );
        assert!(
            matches!(app.studio.editor.shapes.last(), Some(Shape::Rect { b, .. }) if *b == (x + 52, y + 55))
        );
    }

    #[test]
    fn incremental_marker_matches_full_mask_at_tile_seams_and_crossings() {
        let ctx = egui::Context::default();
        let mut live = LiveMarker::default();
        let color = edit::MARKER_YELLOW;
        let points = [(-10, 10), (200, 200), (0, 200), (200, 10), (-10, 10)];
        for count in 1..=points.len() {
            live.update(&ctx, 10, &points[..count], color, 12.0);
        }
        let mut reference = vec![0; 384 * 256];
        edit::stamp_marker(&mut reference, [384, 256], (-128, 0), 1.0, 6.0, &points);
        for (i, &pixel) in reference.iter().enumerate() {
            let x = (i % 384) as i32 - 128;
            let y = (i / 384) as i32;
            let pos = (x.div_euclid(TILE) * TILE, y.div_euclid(TILE) * TILE);
            let actual = live
                .tiles
                .get(&pos)
                .map_or(0, |t| t.mask[((y - pos.1) * TILE + x - pos.0) as usize]);
            assert_eq!(actual, pixel, "{x},{y}");
        }
        let _ = ctx.tex_manager().write().take_delta();
        live.update(&ctx, 10, &points, color, 12.0);
        assert!(ctx.tex_manager().write().take_delta().set.is_empty());
        live.update(&ctx, 11, &[(1000, 1000)], color, 12.0);
        assert!(!live.tiles.contains_key(&(0, 0)));
        let _ = ctx.tex_manager().write().take_delta();
        live.update(&ctx, 11, &[(1000, 1000), (1004, 1000)], color, 12.0);
        let delta = ctx.tex_manager().write().take_delta();
        assert_eq!(delta.set.len(), 1);
        assert!(delta.set[0].1.pos.is_some());
        assert!(delta.set[0].1.image.size().iter().product::<usize>() < 256);
    }

    #[test]
    #[ignore = "release benchmark: three 30-second synthetic Studio drags, no OS input or display"]
    fn studio_drag_benchmark() {
        if cfg!(debug_assertions) {
            panic!("run with --release");
        }
        let startup = Instant::now();
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.page = Page::Editor;
        app.studio
            .load_raw_bgra(None, vec![255; 3840 * 2160 * 4], [3840, 2160], &ctx);
        app.studio.editor.push(Shape::Blur {
            a: (0, 0),
            b: (500, 400),
            kind: BlurKind::Heavy,
        });
        for round in 1..=3 {
            app.studio.editor.select_tool(Tool::Marker);
            let mut frame = |pos, button: Option<bool>| {
                let mut input = studio_raw_input();
                input.events.push(egui::Event::PointerMoved(pos));
                if let Some(pressed) = button {
                    input.events.push(egui::Event::PointerButton {
                        pos,
                        pressed,
                        button: egui::PointerButton::Primary,
                        modifiers: Default::default(),
                    });
                }
                let out = ctx.run(input, |ctx| ui::show(&mut app, ctx));
                std::hint::black_box(ctx.tessellate(out.shapes, out.pixels_per_point));
                out.textures_delta.set.iter().map(|(_, delta)| {
                    delta.image.size().iter().product::<usize>() * 4
                }).sum::<usize>()
            };
            let start = egui::pos2(450.0, 350.0);
            let cold = Instant::now();
            frame(start, None);
            let toolbar = cold.elapsed();
            let first_frame = (round == 1).then(|| startup.elapsed().as_secs_f64() * 1000.0);
            frame(start, Some(true));
            let mut samples = Vec::new();
            let mut uploaded = 0;
            let begin = Instant::now();
            let mut prev = begin;
            let mut last = start;
            while begin.elapsed() < Duration::from_secs(30) {
                let t = begin.elapsed().as_secs_f32();
                last = start + egui::vec2((t * 3.0).sin() * 180.0, (t * 6.0).sin() * 110.0);
                let before = Instant::now();
                uploaded += frame(last, None);
                let now = Instant::now();
                samples.push((
                    (now - prev).as_secs_f64() * 1000.0,
                    (now - before).as_secs_f64() * 1000.0,
                ));
                prev = now;
                std::thread::sleep(Duration::from_millis(5));
            }
            frame(last, Some(false));
            assert!(
                matches!(app.studio.editor.shapes.last(),Some(Shape::Marker {points,..}) if points.len()>100)
            );
            samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let n = samples.len();
            let p95 = samples[n * 95 / 100].0;
            let p99 = samples[n * 99 / 100].0;
            let slow = samples.iter().filter(|v| v.0 > 33.0).count();
            samples.sort_unstable_by(|a, b| a.1.total_cmp(&b.1));
            println!(
                "XSCREEN_BENCH {}",
                serde_json::json!({
                    "round": round, "n": n, "toolbar_ms": toolbar.as_secs_f64() * 1000.0,
                    "studio_first_frame_ms": first_frame, "p95_ms": p95, "p99_ms": p99,
                    "over_33ms": slow, "upload_bytes": uploaded,
                    "cpu_frame_p95_ms": samples[n * 95 / 100].1,
                    "peak_working_set_bytes": crate::perf::peak_working_set(),
                })
            );
            app.studio.editor.undo();
        }
    }

    fn studio_key_frame(app: &mut App, ctx: &egui::Context, key: egui::Key, pressed: bool) {
        let mut input = studio_raw_input();
        input.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(input, |ctx| ui::show(app, ctx));
    }

    #[test]
    fn partial_export_retries_only_the_failed_destination() {
        let dir = tempfile::tempdir().unwrap();
        let folder = Some(dir.path());
        let frame = Frame {
            bounds: Region {
                x: 0,
                y: 0,
                width: 8,
                height: 8,
            },
            bgra: [20, 30, 40, 255].repeat(64),
        };
        let retry = Export::Both.attempt(&frame, folder, true, |_| {
            Err(windows::core::Error::from_hresult(
                windows::Win32::Foundation::E_FAIL,
            ))
        });
        assert_eq!(retry, Some(Export::Copy));
        let path = std::fs::read_dir(dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(crate::album::decode_bgra(&path).unwrap().0, frame.bgra);
        let mut copied = false;
        let failed = retry.unwrap().attempt(&frame, folder, true, |png| {
            copied = png.is_some();
            Ok(())
        });
        assert!(copied && failed.is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        // A regular file cannot serve as the destination directory.
        let mut copied = false;
        let retry = Export::Both.attempt(&frame, Some(&path), true, |png| {
            copied = png.is_some();
            Ok(())
        });
        assert!(copied);
        assert_eq!(retry, Some(Export::Save));
        let failed = retry
            .unwrap()
            .attempt(&frame, folder, true, |_| panic!("duplicate copy"));
        assert!(failed.is_none());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn cancelled_capture_transfer_keeps_selection_and_active_studio_text() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        app.studio
            .load_raw_bgra(Some("existing.png".into()), vec![255; 1024], [16, 16], &ctx);
        app.studio.editor.begin_text((1, 2));
        app.studio.editor.text = "unsaved".into();
        let bounds = Region {
            x: 15,
            y: 20,
            width: 8,
            height: 8,
        };
        app.selection = Some(bounds);
        Arc::make_mut(&mut app.raw_frames).push(Frame {
            bounds,
            bgra: vec![42; 256],
        });
        app.editor.place_number((17, 22));
        app.open_selection_in_editor(&ctx);
        assert!(matches!(
            app.editor_discard,
            Some(ui::EditorDiscardAction::Capture)
        ));
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(app.editor_discard.is_none() && !app.settings);
        assert_eq!(app.selection, Some(bounds));
        assert_eq!(app.raw_frames[0].bgra, vec![42; 256]);
        assert_eq!(app.editor.shapes.len(), 1);
        assert!(
            matches!(&app.studio.editor.shapes[0], Shape::Text { text, .. } if &**text == "unsaved")
        );

        app.open_selection_in_editor(&ctx);
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, false);
        studio_key_frame(&mut app, &ctx, egui::Key::Tab, true);
        studio_key_frame(&mut app, &ctx, egui::Key::Enter, true);
        assert!(app.selection.is_none());
        assert_eq!(*app.studio.base_bgra, [42, 42, 42, 255].repeat(64));
        assert!(matches!(
            app.studio.editor.shapes[0],
            Shape::Number { at: (2, 2), .. }
        ));
        assert!(app.studio.is_modified() && !app.studio.saving);
    }

    #[test]
    fn pending_pin_transfer_waits_for_a_successful_save() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let dir = tempfile::tempdir().unwrap();
        app.page = Page::Editor;
        app.studio
            .load_raw_bgra(None, vec![255; 1024], [16, 16], &ctx);
        let invalid = dir.path().join("file");
        std::fs::write(&invalid, b"occupied").unwrap();
        app.studio
            .save_image(false, Some(invalid), app.config.lang, &ctx);
        let pin = ui::EditorDiscardAction::Pin(vec![33; 256], [8, 8]);
        ui::request_editor_action(&mut app, pin, &ctx);
        let wait = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.studio.saving {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
                app.collect_image_jobs(&ctx);
                let _ = ctx.run(studio_raw_input(), |ctx| ui::show(app, ctx));
            }
        };
        wait(&mut app);
        assert!(app.editor_discard.is_some() && app.studio.error.is_some());
        assert_eq!(*app.studio.base_bgra, vec![255; 1024]);
        app.config.save_dir = dir.path().to_string_lossy().into_owned();
        // Cancel has initial focus. Tab past Discard to Save.
        for _ in 0..2 {
            studio_key_frame(&mut app, &ctx, egui::Key::Tab, true);
            studio_key_frame(&mut app, &ctx, egui::Key::Tab, false);
        }
        studio_key_frame(&mut app, &ctx, egui::Key::Enter, true);
        assert!(app.studio.saving);
        wait(&mut app);
        assert!(app.editor_discard.is_none());
        assert_eq!(*app.studio.base_bgra, vec![33; 256]);
        assert!(app.studio.is_modified());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn editor_escape_protects_drawings_and_ignores_key_repeat() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.studio.load_raw_bgra(
                Some("saved.png".into()),
                vec![120; 200 * 120 * 4],
                [200, 120],
                ctx,
            );
        });
        app.page = Page::Editor;
        app.studio.editor.select_tool(Tool::Pen);
        app.studio.editor.begin((20, 20));
        app.studio.editor.extend((70, 60));
        assert!(app.studio.editor.commit());
        app.studio.crop_mode = true;

        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(!app.studio.crop_mode);
        assert!(app.editor_discard.is_none());
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(app.editor_discard.is_none(), "repeat must not open dialog");
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, false);
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(matches!(
            app.editor_discard,
            Some(ui::EditorDiscardAction::ReturnToAlbum)
        ));
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(app.editor_discard.is_some(), "repeat must not close dialog");

        studio_key_frame(&mut app, &ctx, egui::Key::Enter, true);
        assert!(app.editor_discard.is_none(), "Enter defaults to No");
        assert!(app.page == Page::Editor);
        assert_eq!(app.studio.editor.shapes.len(), 1);
        studio_key_frame(&mut app, &ctx, egui::Key::Enter, false);
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, false);

        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(app.editor_discard.is_some());
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, false);
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(app.editor_discard.is_none(), "Esc cancels dialog");
        assert_eq!(app.studio.editor.shapes.len(), 1);
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, false);

        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        studio_key_frame(&mut app, &ctx, egui::Key::Tab, true);
        studio_key_frame(&mut app, &ctx, egui::Key::Enter, true);
        assert!(app.editor_discard.is_none());
        assert!(app.page == Page::Album, "Yes returns to Album");
        assert!(!app.studio.has_image());
    }

    #[test]
    fn editor_escape_closes_clean_image_and_returns_to_album_without_prompt() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.studio.load_raw_bgra(
                Some("saved.png".into()),
                vec![120; 200 * 120 * 4],
                [200, 120],
                ctx,
            );
        });
        app.page = Page::Editor;
        app.studio.editor.select_tool(Tool::Select);
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(app.page == Page::Album);
        assert!(app.editor_discard.is_none());
        assert!(
            !app.studio.has_image(),
            "closing a clean image from Editor must clear it so reopening Editor tab starts clean"
        );
    }

    #[test]
    fn tray_exit_protects_active_capture_and_studio_edits() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        app.studio
            .load_raw_bgra(Some("saved.png".into()), vec![255; 4096], [32, 32], &ctx);
        app.studio.editor.begin_text((1, 2));
        app.studio.editor.text = "unfinished".into();
        app.editor.select_tool(Tool::Pen);
        app.editor.begin((2, 2));
        app.editor.extend((20, 10));
        app.selection = Some(Region {
            x: 0,
            y: 0,
            width: 32,
            height: 32,
        });
        app.settings = false;
        app.request_quit(&ctx);
        assert!(app.advance_quit(&ctx));
        assert!(matches!(
            app.editor_discard,
            Some(ui::EditorDiscardAction::QuitCapture)
        ));
        let _ = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
        studio_key_frame(&mut app, &ctx, egui::Key::Tab, true);
        studio_key_frame(&mut app, &ctx, egui::Key::Enter, true);
        assert!(matches!(
            app.editor_discard,
            Some(ui::EditorDiscardAction::Quit)
        ));
        assert!(app.advance_quit(&ctx));
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(!app.quitting());
        assert!(
            matches!(&app.studio.editor.shapes[0], Shape::Text { text, .. } if &**text == "unfinished")
        );
        assert!(matches!(app.editor.shapes[0], Shape::Pen { .. }));
        assert!(app.selection.is_some());
    }

    #[test]
    fn tray_exit_waits_for_hidden_studio_save_and_rechecks_newer_edits() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut app = stub_app();
        app.config.save_dir = dir.path().to_string_lossy().into_owned();
        let pixels: Vec<u8> = (0..1920 * 1080_u32)
            .flat_map(|i| [i as u8, (i >> 8) as u8, (i >> 16) as u8, 255])
            .collect();
        app.studio
            .load_raw_bgra(None, pixels.clone(), [1920, 1080], &ctx);
        let save = |app: &mut App| {
            app.studio
                .save_image(false, app.config.save_folder(), app.config.lang, &ctx);
            app.settings = false;
            app.studio.release_idle_memory();
            app.request_quit(&ctx);
            assert!(app.advance_quit(&ctx) && app.settings);
        };
        let wait = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while app.studio.saving {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
                app.collect_image_jobs(&ctx);
            }
        };
        save(&mut app);
        wait(&mut app);
        assert!(!app.advance_quit(&ctx));
        let path = app.studio.source_path.clone().unwrap();
        let (saved, size) = crate::album::decode_bgra(&path).unwrap();
        assert_eq!(size, [1920, 1080]);
        assert!(saved == pixels);

        app.cancel_quit(&ctx);
        app.studio.editor.place_number((50, 50));
        app.studio.save_image(false, None, app.config.lang, &ctx);
        app.studio.editor.select_tool(Tool::Arrow);
        app.studio.editor.begin((20, 30));
        app.studio.editor.extend((60, 80));
        app.request_quit(&ctx);
        assert!(app.advance_quit(&ctx));
        wait(&mut app);
        assert!(app.advance_quit(&ctx) && app.studio.is_modified());
        assert_eq!(app.studio.editor.shapes.len(), 2);
    }

    #[test]
    fn failed_save_or_export_keeps_exit_cancellable() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, b"occupied").unwrap();
        app.studio
            .load_raw_bgra(None, vec![255; 1024], [16, 16], &ctx);
        app.studio
            .save_image(false, Some(blocked), app.config.lang, &ctx);
        app.request_quit(&ctx);
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.studio.saving {
            assert!(app.advance_quit(&ctx) && Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
            app.collect_image_jobs(&ctx);
            let _ = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
        }
        assert!(app.studio.error.is_some() && app.advance_quit(&ctx));
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(!app.quitting() && app.studio.is_modified());

        let (tx, rx) = mpsc::channel();
        app.capture_exports.push(rx);
        app.request_quit(&ctx);
        app.collect_exports(&ctx);
        assert!(app.advance_quit(&ctx) && app.work_pending());
        tx.send(Err(())).unwrap();
        while app.work_pending() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
            app.collect_exports(&ctx);
        }
        assert!(!app.quitting() && app.error.is_some());
    }

    #[test]
    fn update_install_waits_for_an_idle_and_saved_editor() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        assert!(app.can_install_update());
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.studio.load_raw_bgra(
                Some("saved.png".into()),
                vec![120; 200 * 120 * 4],
                [200, 120],
                ctx,
            );
        });
        app.studio.editor.select_tool(Tool::Pen);
        app.studio.editor.begin((20, 20));
        assert!(
            !app.can_install_update(),
            "an uncommitted draft blocks the restart"
        );
        app.studio.editor.cancel_draft();
        assert!(app.can_install_update());
        app.studio.editor.place_number((20, 20));
        assert!(
            !app.can_install_update(),
            "unsaved changes block the restart"
        );
        app.studio.discard_image();
        app.studio.saving = true;
        assert!(!app.can_install_update(), "image saves must finish first");
        app.studio.saving = false;
        app.pending = true;
        assert!(
            !app.can_install_update(),
            "active capture blocks the restart"
        );
    }

    #[test]
    fn ui_show_smoke_all_pages_themes_and_languages() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        let raw_input = studio_raw_input();
        for frame in 0..6 {
            if frame == 1 {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            let out = ctx.run(raw_input.clone(), |ctx| {
                app.collect_image_jobs(ctx);
                ui::show(&mut app, ctx);
            });
            let delay = out
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay);
            if frame >= 3 {
                assert!(
                    delay.is_some_and(|d| d >= std::time::Duration::from_millis(500)),
                    "steady-state ui::show must not spin repaints (frame {frame}: {delay:?})"
                );
            }
        }
        // Load an image + shapes into Studio and verify Editor, Album, Settings across EN/TR and Dark/Light
        let _ = ctx.run(raw_input.clone(), |ctx| {
            app.studio
                .load_raw_bgra(None, vec![120u8; 200 * 120 * 4], [200, 120], ctx);
            app.studio.editor.push(Shape::Arrow {
                a: (20, 20),
                b: (150, 90),
                color: edit::Rgba::rgb(235, 59, 46),
                width: 4.0,
            });
            app.studio.editor.select_shape_index(Some(0));
        });
        for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Tr] {
            for light in [false, true] {
                app.config.lang = lang;
                app.config.light_theme = light;
                for page in [Page::Album, Page::Editor, Page::Settings] {
                    app.page = page;
                    let _ = ctx.run(raw_input.clone(), |ctx| {
                        ui::show(&mut app, ctx);
                    });
                }
            }
        }
    }

    #[test]
    fn album_tile_menu_and_preview_all_require_confirmation_and_allow_escape() {
        use egui::{Event, PointerButton};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.png");
        let png = crate::native::encode_png(4, 4, &[80u8; 64]).unwrap();
        std::fs::write(&path, &png).unwrap();
        for source in ["tile", "menu", "preview"] {
            let ctx = egui::Context::default();
            ui::install_fonts(&ctx);
            let mut app = stub_app();
            let s = Strings::new(app.config.lang);
            app.album.entries.push(crate::album::Entry {
                path: path.clone(),
                name: "test.png".into(),
                name_lower: "test.png".into(),
                bytes: png.len() as u64,
                modified: std::fs::metadata(&path).unwrap().modified().unwrap(),
            });
            let render = |app: &mut App, events| {
                let mut input = studio_raw_input();
                input.events = events;
                ctx.run(input, |ctx| ui::show(app, ctx))
            };
            let click = |app: &mut App, pos, button| {
                render(app, vec![Event::PointerMoved(pos)]);
                for pressed in [true, false] {
                    render(
                        app,
                        vec![Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        }],
                    );
                }
            };
            let tile = egui::pos2(80.0, 100.0);
            render(&mut app, vec![Event::PointerMoved(tile)]);
            let grid = render(&mut app, vec![]);
            let target = match source {
                "tile" => grid
                    .shapes
                    .iter()
                    .find_map(|item| match &item.shape {
                        egui::Shape::Rect(r)
                            if r.fill == Color32::from_rgba_unmultiplied(20, 22, 26, 225) =>
                        {
                            Some(r.rect.right_center() - egui::vec2(13.0, 0.0))
                        }
                        _ => None,
                    })
                    .expect("quick delete button"),
                "menu" => {
                    click(&mut app, tile, PointerButton::Secondary);
                    render(&mut app, vec![]);
                    render(&mut app, vec![])
                        .shapes
                        .iter()
                        .find_map(|item| match &item.shape {
                            egui::Shape::Text(t) if t.galley.text() == s.delete() => {
                                Some(t.visual_bounding_rect().center())
                            }
                            _ => None,
                        })
                        .expect("menu delete button")
                }
                _ => {
                    app.album.open_preview(path.clone(), &ctx);
                    let deadline = Instant::now() + Duration::from_secs(5);
                    while app.album.preview.as_ref().is_some_and(|p| p.loading) {
                        assert!(Instant::now() < deadline);
                        app.album.poll(&ctx, &s, true);
                        thread::yield_now();
                    }
                    render(&mut app, vec![]);
                    render(&mut app, vec![]);
                    egui::pos2(955.0, 22.0)
                }
            };
            click(&mut app, target, PointerButton::Primary);
            assert!(
                matches!(
                    app.album.deletion,
                    Some(crate::album::DeleteState::Confirm(_))
                ),
                "{source} {target:?}"
            );
            assert_eq!(std::fs::read(&path).unwrap(), png);
            studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
            assert!(app.album.deletion.is_none() && app.settings);
            assert_eq!(app.album.preview.is_some(), source == "preview");
            assert_eq!(std::fs::read(&path).unwrap(), png);
        }
    }

    #[test]
    fn album_preview_opens_without_entering_editor_and_closes_on_escape() {
        let dir = std::env::temp_dir().join(format!("xscreen-preview-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shot.png");
        let png = crate::native::encode_png(4, 4, &[80u8; 4 * 4 * 4]).unwrap();
        std::fs::write(&path, png).unwrap();

        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.page = Page::Album;
        app.album.entries.push(crate::album::Entry {
            path: path.clone(),
            name: "shot.png".into(),
            name_lower: "shot.png".into(),
            bytes: 64,
            modified: std::time::SystemTime::now(),
        });
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.album.open_preview(path.clone(), ctx);
            ui::show(&mut app, ctx);
        });
        assert!(app.album.preview.is_some());
        assert!(app.page == Page::Album, "preview must stay on Album, not open Editor");
        assert!(app.settings);

        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(app.album.preview.is_none(), "Esc closes lightbox preview first");
        assert!(app.settings, "Esc on lightbox must not hide main window");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn album_preview_blocks_background_hover_and_keeps_panned_image_in_view() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        for name in ["first.png", "second.png"] {
            app.album.entries.push(crate::album::Entry {
                path: name.into(),
                name: name.into(),
                name_lower: name.into(),
                bytes: 64,
                modified: std::time::SystemTime::now(),
            });
        }

        let pointer = egui::pos2(240.0, 110.0);
        let render = |app: &mut App, events| {
            let mut input = studio_raw_input();
            input.events = events;
            ctx.run(input, |ctx| ui::show(app, ctx))
        };
        let quick_actions_visible = |out: &egui::FullOutput| {
            out.shapes.iter().any(|clipped| {
                matches!(&clipped.shape, egui::Shape::Rect(rect)
                    if rect.fill == Color32::from_rgba_unmultiplied(20, 22, 26, 225))
            })
        };
        assert!(quick_actions_visible(&render(
            &mut app,
            vec![egui::Event::PointerMoved(pointer)],
        )));

        let texture = ctx.load_texture(
            "test-album-preview",
            egui::ColorImage::filled([640, 160], Color32::WHITE),
            egui::TextureOptions::LINEAR,
        );
        app.album.preview = Some(crate::album::AlbumPreview {
            transparent: false,
            path: "first.png".into(),
            texture: Some(texture),
            size: Some([640, 160]),
            loading: false,
            error: None,
            zoom: 2.0,
            fit_mode: false,
            pan: egui::vec2(5000.0, -5000.0),
        });
        let out = render(&mut app, vec![egui::Event::PointerMoved(pointer)]);
        assert!(!quick_actions_visible(&out));
        assert_eq!(
            app.album.preview.as_ref().unwrap().pan,
            egui::vec2((640.0 * 2.0 - 1020.0) * 0.5, 0.0),
        );

        let mouse_button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let center = egui::pos2(510.0, 350.0);
        let _ = render(&mut app, vec![egui::Event::PointerMoved(center)]);
        let _ = render(&mut app, vec![mouse_button(center, true)]);
        let far_left = egui::pos2(5.0, 220.0);
        let _ = render(&mut app, vec![egui::Event::PointerMoved(far_left)]);
        let _ = render(&mut app, vec![mouse_button(far_left, false)]);
        assert_eq!(
            app.album.preview.as_ref().unwrap().pan,
            egui::vec2(-(640.0 * 2.0 - 1020.0) * 0.5, 0.0),
        );

        let _ = render(&mut app, vec![egui::Event::PointerMoved(center)]);
        let _ = render(
            &mut app,
            vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -1.0),
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let preview = app.album.preview.as_ref().unwrap();
        assert!(preview.zoom < 2.0);
        assert!(preview.pan.x.abs() <= (640.0 * preview.zoom - 1020.0) * 0.5);

        // This point is over another tile and outside the previewed image.
        let _ = render(&mut app, vec![egui::Event::PointerMoved(pointer)]);
        for pressed in [true, false] {
            let _ = render(&mut app, vec![mouse_button(pointer, pressed)]);
        }
        assert!(app.album.preview.is_none());
        assert!(app.page == Page::Album);
    }

    #[test]
    fn album_preview_tag_row_is_usable_and_the_grid_stays_in_place() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        let s = crate::i18n::Strings::new(app.config.lang);
        for name in ["first.png", "second.png"] {
            app.album.entries.push(crate::album::Entry {
                path: name.into(),
                name: name.into(),
                name_lower: name.into(),
                bytes: 64,
                modified: std::time::SystemTime::now(),
            });
        }
        let render = |app: &mut App, events| {
            let mut input = studio_raw_input();
            input.events = events;
            ctx.run(input, |ctx| ui::show(app, ctx))
        };
        // The grid is painted before the preview, so the first match is the one behind it.
        let text_at = |out: &egui::FullOutput, text: &str| {
            out.shapes.iter().find_map(|item| match &item.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
        };
        let click = |app: &mut App, pos| {
            render(app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
        };

        render(&mut app, vec![]);
        let grid = render(&mut app, vec![]);
        let behind = ["second.png", s.favorites_only(), s.date_all(), s.select_all_label()];
        let before = behind.map(|text| text_at(&grid, text).expect(text));

        let preview = |path: &str| crate::album::AlbumPreview {
            transparent: false,
            path: path.into(),
            texture: Some(ctx.load_texture(
                "test-album-tags",
                egui::ColorImage::filled([64, 64], Color32::WHITE),
                egui::TextureOptions::LINEAR,
            )),
            size: Some([64, 64]),
            loading: false,
            error: None,
            zoom: 1.0,
            fit_mode: true,
            pan: egui::Vec2::ZERO,
        };
        app.album.preview = Some(preview("first.png"));
        render(&mut app, vec![]);
        let open = render(&mut app, vec![]);
        assert_eq!(behind.map(|text| text_at(&open, text).expect(text)), before);

        let input = text_at(&open, s.tag_add_hint()).expect("tag input");
        click(&mut app, input);
        assert!(app.album.preview.is_some(), "clicking the tag input closed the preview");
        render(&mut app, vec![egui::Event::Text("iş".into())]);
        assert_eq!(app.album.preview_tag_draft, "iş");

        // Arrow keys move the text cursor instead of switching images while typing.
        studio_key_frame(&mut app, &ctx, egui::Key::ArrowRight, true);
        let current = |app: &App| app.album.preview.as_ref().unwrap().path.clone();
        assert_eq!(current(&app), std::path::Path::new("first.png"));

        let out = render(&mut app, vec![]);
        click(&mut app, text_at(&out, s.tag_add_btn()).expect("tag button"));
        assert!(app.album.preview.is_some(), "clicking the tag button closed the preview");
        assert_eq!(app.album.tags_for(std::path::Path::new("first.png")), ["iş"]);
        assert!(app.album.preview_tag_draft.is_empty());

        // The tag can be removed from its chip, and the space beside the image still closes.
        render(&mut app, vec![]);
        let out = render(&mut app, vec![]);
        click(&mut app, text_at(&out, "#iş ×").expect("tag chip"));
        assert!(app.album.tags_for(std::path::Path::new("first.png")).is_empty());
        assert!(app.album.preview.is_some());
        click(&mut app, egui::pos2(200.0, 400.0));
        assert!(app.album.preview.is_none());

        // Date dropdown.
        render(&mut app, vec![]);
        click(&mut app, before[2]);
        render(&mut app, vec![]);
        let out = render(&mut app, vec![]);
        click(&mut app, text_at(&out, s.date_last_7()).expect("date option"));
        assert!(app.album.date_range == crate::album::DateRangeFilter::Last7Days);
    }

    #[test]
    fn degenerate_and_flat_shapes_keep_bounded_tessellation_geometry() {
        let ctx = egui::Context::default();
        let bounds = Region {
            x: 0,
            y: 0,
            width: 500,
            height: 500,
        };
        let color = edit::Rgba::rgb(255, 80, 60);
        let mut cases = Vec::new();
        for d in [0, 1, 2] {
            for width in [3.0_f32, 12.0] {
                for (a, b) in [((100, 100), (300, 100 + d)), ((100, 100), (100 + d, 300))] {
                    cases.push(Shape::Triangle {
                        a,
                        b,
                        color,
                        width,
                        filled: false,
                        angle: 0.0,
                    });
                    cases.push(Shape::Ellipse {
                        a,
                        b,
                        color,
                        width,
                        filled: false,
                        angle: 0.0,
                    });
                    cases.push(Shape::Rect {
                        a,
                        b,
                        color,
                        width,
                        filled: false,
                        angle: 0.0,
                    });
                }
            }
        }
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(500.0, 500.0),
            )),
            ..Default::default()
        };
        let out = ctx.run(raw_input, |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("flat_shapes_test"),
            ));
            for shape in &cases {
                paint_shape_mapped(&painter, &bounds, egui::Pos2::ZERO, 1.0, shape, None);
            }
        });
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        let mut vertex_count = 0usize;
        for clipped in primitives {
            if let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive {
                for v in &mesh.vertices {
                    vertex_count += 1;
                    assert!(
                        v.pos.x.is_finite()
                            && v.pos.y.is_finite()
                            && (90.0..=310.0).contains(&v.pos.x)
                            && (90.0..=310.0).contains(&v.pos.y),
                        "vertex out of expected bounds [90..=310]: {:?}",
                        v.pos
                    );
                }
            }
        }
        assert!(vertex_count > 0, "expected tessellated vertices for shapes");
    }

    #[test]
    fn dashed_text_selection_surrounds_rendered_glyphs() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let bounds = Region {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let shape = Shape::Text {
            at: (-1800, 240),
            text: "ENESSSSSSSSSSSSSSSSSSSS".into(),
            color: edit::Rgba::rgb(255, 64, 48),
            size: 60.0,
        };
        for scale in [1.0, 1.5, 2.0] {
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Background,
                    egui::Id::new("text_selection_test"),
                ));
                paint_shape_mapped(
                    &painter,
                    &bounds,
                    egui::Pos2::ZERO,
                    1.0 / scale,
                    &shape,
                    None,
                );
                studio::paint_shape_selection(
                    &painter,
                    &shape,
                    None,
                    Color32::LIGHT_BLUE,
                    edit::TextLayout {
                        ctx,
                        px_to_ui: 1.0 / scale,
                    },
                    |pt| map_view(&bounds, egui::Pos2::ZERO, 1.0 / scale, pt),
                );
            });
            let glyphs = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(text) => Some(text.visual_bounding_rect()),
                    _ => None,
                })
                .expect("rendered glyphs");
            let handles = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Circle(circle) if circle.fill == Color32::WHITE => {
                        Some(circle.center)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(handles.len(), 4);
            let frame = egui::Rect::from_two_pos(handles[0], handles[2]);
            assert!(
                frame.contains_rect(glyphs),
                "selection frame {frame:?} clips glyphs {glyphs:?}"
            );
            assert!(
                frame.right() - glyphs.right() < 10.0,
                "frame should end near the last glyph"
            );
            assert!(
                out.shapes.iter().any(|s| matches!(s.shape,
                    egui::Shape::LineSegment { points, .. }
                        if points.iter().all(|p| p.x == frame.right())
                )),
                "right dashed edge should align with the handles"
            );
        }
    }

    #[test]
    fn compact_magnifier_renders_cleanly_at_monitor_edges_and_near_badge() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let bounds = Region {
            x: 0,
            y: 0,
            width: 320,
            height: 200,
        };
        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 200.0));
        let badge = egui::Rect::from_min_size(egui::pos2(16.0, 16.0), egui::vec2(72.0, 22.0));
        let raw_input = egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        };
        let out = ctx.run(raw_input, |ctx| {
            let tex = ctx.load_texture(
                "mag-test",
                egui::ColorImage::new([320, 200], vec![Color32::from_rgb(12, 12, 12); 320 * 200]),
                egui::TextureOptions::NEAREST,
            );
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("mag_test_layer"),
            ));
            for &(cx, cy) in &[(0, 0), (319, 199), (10, 10), (160, 100)] {
                paint_compact_magnifier(
                    &painter,
                    tex.id(),
                    bounds,
                    1.0,
                    (cx, cy),
                    (12, 12, 12),
                    screen_rect,
                    Some(badge),
                    capture_palette(false),
                );
            }
        });
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!primitives.is_empty());
    }

    #[test]
    fn hotkey_recorder_captures_arbitrary_combo_and_escape_cancels_without_closing_window() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.page = Page::Settings;
        app.hotkey = Some(Hotkey::default());

        // Start recording and render both idle-recording and live-modifier states
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.begin_hotkey_recording(ctx);
            ui::show(&mut app, ctx);
        });
        assert!(app.recording_hotkey);

        // Escape must cancel recording without hiding the Settings window
        studio_key_frame(&mut app, &ctx, egui::Key::Escape, true);
        assert!(!app.recording_hotkey, "Esc cancels shortcut recording");
        assert!(app.settings, "Esc while recording must keep Settings window open");
        assert!(!app.applying);

        // Record Ctrl+Shift+S
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.begin_hotkey_recording(ctx);
            app.recording_modifiers = 6;
            ui::show(&mut app, ctx);
        });
        let mut input = studio_raw_input();
        input.modifiers = egui::Modifiers {
            ctrl: true,
            shift: true,
            ..Default::default()
        };
        input.events.push(egui::Event::Key {
            key: egui::Key::S,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: input.modifiers,
        });
        let _ = ctx.run(input, |ctx| ui::show(&mut app, ctx));

        assert!(!app.recording_hotkey);
        assert!(app.applying);
        assert_eq!(
            app.draft,
            Hotkey {
                modifiers: 6,
                key: 0x53,
            }
        );
    }

    #[test]
    fn automatic_update_checks_are_opt_in_even_after_the_interval() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        assert!(!app.config.auto_check_updates);
        for elapsed in [Duration::ZERO, UPDATE_CHECK_INTERVAL] {
            let due = Instant::now() - elapsed;
            app.next_update_check = due;
            app.poll_updates(&ctx);
            assert!(matches!(app.updater, Updater::Idle));
            assert_eq!(app.next_update_check, due);
        }
    }

    #[test]
    fn hidden_studio_collects_copy_and_save_then_reloads_on_demand() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let dir = tempfile::tempdir().unwrap();
        app.config.save_dir = dir.path().to_string_lossy().into_owned();
        let pixels = [220, 44, 60, 0, 75, 155, 20, 128].repeat(32);
        app.studio.load_raw_bgra(None, pixels.clone(), [8, 8], &ctx);
        app.settings = false;
        app.restore_main_after_capture = true;
        app.studio.copy_to_clipboard(true, app.config.lang, &ctx);
        app.collect_image_jobs(&ctx);
        assert_eq!(app.studio.pending_copies, 0);
        assert!(app.album.active_notice().is_some());
        app.restore_main_after_capture = false;
        app.studio
            .save_image(false, app.config.save_folder(), app.config.lang, &ctx);
        app.studio.release_idle_memory();
        let drain = |app: &mut App| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while app.studio.jobs() + app.album.jobs() != 0 {
                assert!(Instant::now() < deadline);
                app.collect_image_jobs(&ctx);
                thread::yield_now();
            }
        };
        drain(&mut app);
        assert_eq!(app.album.entries.len(), 1);
        assert!(!app.studio.has_image() && app.studio.texture.is_none());
        app.settings = true;
        app.page = Page::Editor;
        app.studio.ensure_ready(&ctx);
        drain(&mut app);
        assert_eq!(*app.studio.base_bgra, pixels);
        assert!(app.studio.texture.is_none());
        app.studio.ensure_ready(&ctx);
        assert!(app.studio.transparent && app.studio.texture.is_some());
    }

    #[test]
    fn transparent_pin_preserves_pixels_and_uses_alpha_in_texture() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let pixels = [40, 60, 90, 0, 25, 100, 190, 128].repeat(2);
        app.studio.load_raw_bgra(None, pixels.clone(), [2, 2], &ctx);
        let snapshot = app.studio.snapshot().unwrap();
        let bounds = snapshot.bounds;
        app.prepare_pin(snapshot, bounds, 1.0, &ctx);
        let pin = app.preparing_pins.pop_front().unwrap().join().unwrap();
        assert!(pin.transparent);
        assert_eq!(pin.frame.bgra, pixels);
        assert_eq!(pin.image.pixels[0], Color32::TRANSPARENT);
        assert_eq!(
            pin.image.pixels[1],
            Color32::from_rgba_unmultiplied(190, 100, 25, 128)
        );
    }

    #[test]
    fn update_notice_from_background_check_opens_updates_from_album() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        let (tx, rx) = mpsc::channel();
        app.updater = Updater::Checking(rx);

        let notice = Strings::new(app.config.lang).update_notice();
        let notice_rect = |out: &egui::FullOutput| {
            out.shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == notice => {
                    Some(text.visual_bounding_rect())
                }
                _ => None,
            })
        };
        let render = |app: &mut App, events| {
            let mut input = studio_raw_input();
            input.events = events;
            ctx.run(input, |ctx| {
                app.poll_updates(ctx);
                ui::show(app, ctx);
            })
        };

        assert!(notice_rect(&render(&mut app, vec![])).is_none());
        let release = crate::update::Release::for_test("v9.0.0", 1024);
        assert!(tx.send(Ok(crate::update::Checked::Available(release))).is_ok());

        let rect = notice_rect(&render(&mut app, vec![])).expect("update notice in the top bar");
        assert!(rect.bottom() < 38.0);
        assert!(app.page == Page::Album);

        let pos = rect.center();
        for pressed in [true, false] {
            let _ = render(
                &mut app,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(app.page == Page::Settings);
        assert!(app.scroll_updates_frames > 0);
    }

    #[test]
    fn settings_updates_expansion_scrolls_status_and_progress_bar_above_status_bar() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.page = Page::Settings;
        let status_bar_top = 660.0 - 24.0;

        fn walk_shapes(
            shapes: &[egui::epaint::ClippedShape],
            f: &mut impl FnMut(&egui::Shape, egui::Rect),
        ) {
            fn visit(
                shape: &egui::Shape,
                clip: egui::Rect,
                f: &mut impl FnMut(&egui::Shape, egui::Rect),
            ) {
                if let egui::Shape::Vec(items) = shape {
                    for item in items {
                        visit(item, clip, f);
                    }
                } else {
                    f(shape, clip);
                }
            }
            for cs in shapes {
                visit(&cs.shape, cs.clip_rect, f);
            }
        }
        let find_text = |out: &egui::FullOutput, needle: &str| -> Option<(egui::Rect, egui::Rect)> {
            let mut found = None;
            walk_shapes(&out.shapes, &mut |shape, clip| {
                if found.is_none()
                    && let egui::Shape::Text(t) = shape
                    && t.galley.text().contains(needle)
                {
                    found = Some((t.visual_bounding_rect(), clip));
                }
            });
            found
        };

        let mut sim_time = 0.0_f64;
        let mut run_frame = |app: &mut App| -> egui::FullOutput {
            sim_time += 0.05;
            let mut input = studio_raw_input();
            input.time = Some(sim_time);
            ctx.run(input, |ctx| ui::show(app, ctx))
        };

        // Initial Idle frames
        for _ in 0..2 {
            let _ = run_frame(&mut app);
        }

        // Transition to Checking (simulates clicking "Check for updates")
        let (_check_tx, check_rx) = mpsc::channel();
        app.updater = crate::update::Updater::Checking(check_rx);
        app.last_update_ui_tag = Some(0);
        let mut out = run_frame(&mut app);
        for _ in 0..10 {
            out = run_frame(&mut app);
        }
        let mut texts = Vec::new();
        walk_shapes(&out.shapes, &mut |shape, clip| {
            if let egui::Shape::Text(t) = shape {
                texts.push((t.galley.text().to_owned(), t.visual_bounding_rect(), clip));
            }
        });
        let (checking_rect, checking_clip) = find_text(&out, "Checking GitHub")
            .unwrap_or_else(|| panic!("checking status text must render; saw: {texts:?}"));
        assert!(
            checking_rect.max.y <= status_bar_top && checking_rect.max.y <= checking_clip.max.y,
            "checking status {checking_rect:?} must be completely visible above status bar ({status_bar_top}) and clip {checking_clip:?}"
        );

        // Transition to Available (with Release notes below status)
        let release = crate::update::Release::for_test("v0.2.3", 5 * 1024 * 1024);
        app.updater = crate::update::Updater::Available(release.clone(), None);
        for _ in 0..10 {
            out = run_frame(&mut app);
        }
        let (avail_rect, avail_clip) =
            find_text(&out, "v0.2.3 is available").expect("available status must render");
        let (notes_rect, notes_clip) =
            find_text(&out, "Release notes").expect("release notes link must render");
        assert!(
            avail_rect.max.y <= status_bar_top && avail_rect.max.y <= avail_clip.max.y,
            "available status {avail_rect:?} must not be clipped by status bar"
        );
        assert!(
            notes_rect.max.y <= status_bar_top && notes_rect.max.y <= notes_clip.max.y,
            "release notes {notes_rect:?} must not be clipped by status bar"
        );
        let delay = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.repaint_delay);
        assert!(
            delay.is_some_and(|d| d >= std::time::Duration::from_millis(500)),
            "steady-state Available updates view must not spin repaints: {delay:?}"
        );

        // Transition to Downloading with 45% progress
        let progress = crate::update::DownloadProgress::new(release.bytes());
        progress.set_downloaded((release.bytes() * 45) / 100);
        let (_dl_tx, dl_rx) = mpsc::channel();
        app.updater = crate::update::Updater::Downloading(release, progress, dl_rx);
        for _ in 0..10 {
            out = run_frame(&mut app);
        }
        let (pct_rect, pct_clip) =
            find_text(&out, "45%").expect("download percentage must render");
        assert!(
            pct_rect.max.y <= status_bar_top && pct_rect.max.y <= pct_clip.max.y,
            "download percentage {pct_rect:?} must be visible above status bar"
        );
        let mut bar_fill = None;
        walk_shapes(&out.shapes, &mut |shape, clip| {
            if bar_fill.is_none()
                && let egui::Shape::Rect(r) = shape
                && (r.rect.height() - 7.0).abs() < 0.5
                && r.fill == Color32::from_rgb(64, 160, 245)
            {
                bar_fill = Some((r.rect, clip));
            }
        });
        let (bar_rect, bar_clip) = bar_fill.expect("download progress bar fill must render");
        assert!(
            bar_rect.width() > 100.0
                && bar_rect.max.y <= status_bar_top
                && bar_rect.max.y <= bar_clip.max.y,
            "progress bar {bar_rect:?} must be wide and completely visible above status bar"
        );
    }

    #[test]
    fn capture_bars_layout_supports_all_four_corners_edge_flips_and_fullscreen() {
        let screen = (1920.0, 1080.0);
        let sel = (400.0, 250.0, 497.0, 520.0);
        let h_sz = (140.0, TOOLBAR_H);
        let v_sz = (TOOLBAR_H, 240.0);
        let gap = 8.0;

        for corner in ToolbarCorner::ALL {
            let layout = compute_capture_bars_layout(sel, screen, corner, Some(h_sz), Some(v_sz), gap);
            let hr = layout.horizontal.expect("horizontal rect");
            let vr = layout.vertical.expect("vertical rect");
            assert!(
                !hr.intersects(vr),
                "horizontal {hr:?} and vertical {vr:?} must not intersect for {corner:?}"
            );
            if corner.is_bottom() {
                assert!((hr.min.y - (sel.1 + sel.3 + gap)).abs() < 0.5);
                assert!((vr.max.y - (sel.1 + sel.3)).abs() < 0.5);
            } else {
                assert!((hr.max.y - (sel.1 - gap)).abs() < 0.5);
                assert!((vr.min.y - sel.1).abs() < 0.5);
            }
            if corner.is_right() {
                assert!((hr.max.x - (sel.0 + sel.2)).abs() < 0.5);
                assert!((vr.min.x - (sel.0 + sel.2 + gap)).abs() < 0.5);
            } else {
                assert!((hr.min.x - sel.0).abs() < 0.5);
                assert!((vr.max.x - (sel.0 - gap)).abs() < 0.5);
            }
        }

        // Edge flips: near bottom-right edge, horizontal flips above and vertical flips left
        let near_br = (1760.0, 1020.0, 150.0, 50.0);
        let flipped = compute_capture_bars_layout(
            near_br,
            screen,
            ToolbarCorner::BottomRight,
            Some(h_sz),
            Some(v_sz),
            gap,
        );
        let fhr = flipped.horizontal.unwrap();
        let fvr = flipped.vertical.unwrap();
        assert!(fhr.max.y <= near_br.1, "horizontal flips above when below clips");
        assert!(fvr.max.x <= near_br.0, "vertical flips left when right clips");

        // Fullscreen selection: both bars stay inside screen and do not overlap
        let full = (0.0, 0.0, 1920.0, 1080.0);
        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
        for corner in ToolbarCorner::ALL {
            let layout =
                compute_capture_bars_layout(full, screen, corner, Some(h_sz), Some(v_sz), gap);
            let hr = layout.horizontal.expect("fullscreen horizontal rect");
            let vr = layout.vertical.expect("fullscreen vertical rect");
            assert!(screen_rect.contains_rect(hr), "hr {hr:?} must stay on screen");
            assert!(screen_rect.contains_rect(vr), "vr {vr:?} must stay on screen");
            assert!(
                !hr.intersects(vr),
                "fullscreen bars must not overlap for {corner:?}: hr={hr:?}, vr={vr:?}"
            );
        }

        // Top-left L-layout: dimension badge moves clear of both horizontal and vertical bars
        let tl_layout = compute_capture_bars_layout(
            sel,
            screen,
            ToolbarCorner::TopLeft,
            Some(h_sz),
            Some(v_sz),
            gap,
        );
        let rects = [tl_layout.horizontal.unwrap(), tl_layout.vertical.unwrap()];
        let badge_sz = egui::vec2(82.0, 24.0);
        let sel_rect = egui::Rect::from_min_size(egui::pos2(sel.0, sel.1), egui::vec2(sel.2, sel.3));
        let badge_pos = dimension_badge_pos(sel_rect, badge_sz, screen_rect, &rects);
        let badge = egui::Rect::from_min_size(badge_pos, badge_sz);
        for tb in rects {
            assert!(!badge.intersects(tb), "badge {badge:?} must avoid {tb:?}");
        }
    }

    #[test]
    fn capture_bar_entries_respect_hidden_items_and_attach_contextual_delete() {
        let mut cfg = CaptureToolbarConfig::l_layout(ToolbarCorner::BottomRight);
        cfg.set_slot(CaptureToolItem::Blur, crate::config::ToolbarSlot::Hidden);
        cfg.set_slot(CaptureToolItem::Redo, crate::config::ToolbarSlot::Hidden);

        let (h, v) = build_capture_bar_entries(&cfg, false);
        assert!(!h.contains(&BarEntry::Item(CaptureToolItem::Blur)));
        assert!(!v.contains(&BarEntry::Item(CaptureToolItem::Blur)));
        assert!(!h.contains(&BarEntry::DeleteSelected));
        assert!(!v.contains(&BarEntry::DeleteSelected));

        // When a shape is selected and Redo is hidden, DeleteSelected attaches right after Undo on the vertical bar
        let (h2, v2) = build_capture_bar_entries(&cfg, true);
        assert!(!h2.contains(&BarEntry::DeleteSelected));
        let undo_idx = v2
            .iter()
            .position(|&e| e == BarEntry::Item(CaptureToolItem::Undo))
            .expect("Undo present on vertical bar");
        assert_eq!(v2.get(undo_idx + 1), Some(&BarEntry::DeleteSelected));

        // When all tools are hidden, neither bar renders
        let empty = CaptureToolbarConfig {
            corner: ToolbarCorner::BottomRight,
            horizontal: Vec::new(),
            vertical: Vec::new(),
        };
        let (eh, ev) = build_capture_bar_entries(&empty, true);
        assert!(eh.is_empty() && ev.is_empty());
    }

    #[test]
    fn capture_toolbar_renders_vertical_and_horizontal_bars_without_panic() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let cfg = CaptureToolbarConfig::l_layout(ToolbarCorner::BottomLeft);
        let (h_entries, v_entries) = build_capture_bar_entries(&cfg, true);
        let mut editor = Editor::default();
        let mut editing = true;
        let i18n = Strings::new(crate::i18n::Lang::Tr);
        let palette = capture_palette(false);

        let mut h_size = egui::Vec2::ZERO;
        let mut v_size = egui::Vec2::ZERO;
        let mut out = egui::FullOutput::default();
        for _ in 0..2 {
            out = ctx.run(studio_raw_input(), |ctx| {
                let mut actions = ToolbarActions::default();
                let h_area = egui::Area::new(egui::Id::new("test_h"))
                    .fixed_pos(egui::pos2(200.0, 400.0))
                    .show(ctx, |ui| {
                        render_capture_bar_entries(
                            ui,
                            &h_entries,
                            false,
                            &mut editor,
                            &mut editing,
                            &i18n,
                            palette,
                            &mut actions,
                        );
                    });
                let v_area = egui::Area::new(egui::Id::new("test_v"))
                    .fixed_pos(egui::pos2(140.0, 120.0))
                    .show(ctx, |ui| {
                        render_capture_bar_entries(
                            ui,
                            &v_entries,
                            true,
                            &mut editor,
                            &mut editing,
                            &i18n,
                            palette,
                            &mut actions,
                        );
                    });
                h_size = h_area.response.rect.size();
                v_size = v_area.response.rect.size();
            });
        }
        let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!primitives.is_empty());
        assert!(
            h_size.x > h_size.y,
            "horizontal bar should be wider than tall: {h_size:?}"
        );
        assert!(
            v_size.y > v_size.x,
            "vertical bar should be taller than wide: {v_size:?}"
        );
    }

    #[test]
    fn number_popup_keeps_constant_size_across_values_and_languages() {
        for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Tr] {
            let ctx = egui::Context::default();
            ui::install_fonts(&ctx);
            let palette = capture_palette(false);
            ctx.set_visuals(capture_visuals(palette));
            ctx.style_mut(|style| {
                style.spacing.button_padding = egui::vec2(6.0, 3.0);
                style.spacing.interact_size.y = CAPTURE_ROW_H;
                style.spacing.item_spacing = egui::vec2(4.0, 4.0);
            });
            let i18n = Strings::new(lang);
            let entries = [BarEntry::Item(CaptureToolItem::Number)];
            let mut editor = Editor::default();
            editor.select_tool(Tool::Number);
            let mut editing = true;
            let bar_id = egui::Id::new(("num_bar", lang as u8));

            let run_frame = |ctx: &egui::Context,
                             editor: &mut Editor,
                             editing: &mut bool,
                             events: Vec<egui::Event>| {
                let mut raw = studio_raw_input();
                raw.events = events;
                let mut bar_rect = egui::Rect::NOTHING;
                let mut popup_size = egui::Vec2::ZERO;
                let _ = ctx.run(raw, |ctx| {
                    let mut actions = ToolbarActions::default();
                    let area = egui::Area::new(bar_id)
                        .fixed_pos(egui::pos2(200.0, 200.0))
                        .show(ctx, |ui| {
                            render_capture_bar_entries(
                                ui,
                                &entries,
                                false,
                                editor,
                                editing,
                                &i18n,
                                palette,
                                &mut actions,
                            );
                        });
                    bar_rect = area.response.rect;
                    ctx.memory(|mem| {
                        for layer in mem.areas().visible_layer_ids() {
                            if let Some(rect) = mem.area_rect(layer.id)
                                && layer.id != bar_id && rect.width() < 500.0 {
                                popup_size = rect.size();
                            }
                        }
                    });
                });
                (bar_rect, popup_size)
            };

            // Warmup & right-click Number button to open popup
            let (bar_rect, _) = run_frame(&ctx, &mut editor, &mut editing, vec![]);
            let c = bar_rect.center();
            let _ = run_frame(
                &ctx,
                &mut editor,
                &mut editing,
                vec![egui::Event::PointerMoved(c)],
            );
            let _ = run_frame(
                &ctx,
                &mut editor,
                &mut editing,
                vec![
                    egui::Event::PointerMoved(c),
                    egui::Event::PointerButton {
                        pos: c,
                        button: egui::PointerButton::Secondary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );
            let _ = run_frame(
                &ctx,
                &mut editor,
                &mut editing,
                vec![
                    egui::Event::PointerMoved(c),
                    egui::Event::PointerButton {
                        pos: c,
                        button: egui::PointerButton::Secondary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
            );

            let mut measure = |next_num: u32, num_sz: f32| -> egui::Vec2 {
                editor.set_next_number(next_num);
                editor.number_size = num_sz;
                let mut sz = egui::Vec2::ZERO;
                for _ in 0..3 {
                    sz = run_frame(&ctx, &mut editor, &mut editing, vec![]).1;
                }
                sz
            };

            let s1 = measure(1, 24.0);
            let s2 = measure(2, 24.0);
            let s10 = measure(10, 24.0);
            let s999 = measure(999, 24.0);
            let s_min = measure(1, edit::NUMBER_MIN_SIZE);
            let s_max = measure(999, edit::NUMBER_MAX_SIZE);
            assert!(s1.x > 100.0 && s1.y > 40.0, "popup must be open: {s1:?}");
            assert_eq!(s1, s2, "lang={lang:?} size changed 1->2: {s1:?} vs {s2:?}");
            assert_eq!(s1, s10, "lang={lang:?} size changed 1->10: {s1:?} vs {s10:?}");
            assert_eq!(
                s1, s999,
                "lang={lang:?} size changed 1->999: {s1:?} vs {s999:?}"
            );
            assert_eq!(
                s1, s_min,
                "lang={lang:?} size changed 24px->min: {s1:?} vs {s_min:?}"
            );
            assert_eq!(
                s1, s_max,
                "lang={lang:?} size changed 24px->max: {s1:?} vs {s_max:?}"
            );
        }
    }

    #[test]
    fn top_bar_has_theme_switch_and_no_language_chip_while_settings_switches_language() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.page = Page::Settings;
        app.config.lang = crate::i18n::Lang::En;
        app.config.light_theme = false;

        let out = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
        let texts: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(
            !texts.iter().any(|t| t == "EN" || t == "TR"),
            "top bar must not render EN/TR language badge anymore: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "English") && texts.iter().any(|t| t == "Türkçe"),
            "Settings must keep English / Türkçe language controls"
        );
    }

    #[test]
    fn settings_capture_toolbar_customization_renders_cleanly_in_all_themes_and_languages() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.page = Page::Settings;
        for (light, lang, cfg) in [
            (false, crate::i18n::Lang::En, CaptureToolbarConfig::default()),
            (
                true,
                crate::i18n::Lang::Tr,
                CaptureToolbarConfig::l_layout(ToolbarCorner::TopLeft),
            ),
            (
                false,
                crate::i18n::Lang::Tr,
                CaptureToolbarConfig {
                    corner: ToolbarCorner::BottomLeft,
                    horizontal: Vec::new(),
                    vertical: Vec::new(),
                },
            ),
        ] {
            app.config.light_theme = light;
            app.config.lang = lang;
            app.config.capture_toolbar = cfg;
            let out = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
            let primitives = ctx.tessellate(out.shapes, out.pixels_per_point);
            assert!(!primitives.is_empty());
        }
    }

    #[test]
    fn capture_scroll_size_direction_is_reversed_for_stroke_text_and_numbers() {
        let mut ed = Editor::default();

        // Line / stroke width: positive scroll shrinks, negative scroll grows
        ed.select_tool(Tool::Line);
        ed.set_width(5.0);
        assert!(adjust_capture_size_from_scroll(&mut ed, 120.0));
        assert_eq!(ed.width, 4.0);
        assert!(adjust_capture_size_from_scroll(&mut ed, -120.0));
        assert_eq!(ed.width, 5.0);
        assert!(adjust_capture_size_from_scroll(&mut ed, -120.0));
        assert_eq!(ed.width, 6.0);

        // Text size follows editor.width in the same reversed direction
        ed.select_tool(Tool::Text);
        let before_text = ed.text_size();
        assert!(adjust_capture_size_from_scroll(&mut ed, 120.0));
        assert!(ed.text_size() < before_text);
        assert!(adjust_capture_size_from_scroll(&mut ed, -120.0));
        assert_eq!(ed.text_size(), before_text);

        // Step number size: positive scroll shrinks by 2, negative scroll grows by 2
        ed.select_tool(Tool::Number);
        ed.apply_number_size(30.0);
        assert!(adjust_capture_size_from_scroll(&mut ed, 120.0));
        assert_eq!(ed.number_size, 28.0);
        assert!(adjust_capture_size_from_scroll(&mut ed, -120.0));
        assert_eq!(ed.number_size, 30.0);
        assert!(adjust_capture_size_from_scroll(&mut ed, -120.0));
        assert_eq!(ed.number_size, 32.0);

        // Zero scroll or unsupported tool does nothing
        assert!(!adjust_capture_size_from_scroll(&mut ed, 0.0));
        ed.select_tool(Tool::Blur);
        assert!(!adjust_capture_size_from_scroll(&mut ed, 120.0));
    }

    #[test]
    fn studio_ctrl_c_and_ctrl_v_copy_paste_selected_shape_and_fallback_to_image_copy() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.studio.load_raw_bgra(
                Some("saved.png".into()),
                vec![120; 240 * 160 * 4],
                [240, 160],
                ctx,
            );
        });
        app.page = Page::Editor;
        app.studio.editor.push(Shape::Arrow {
            a: (20, 25),
            b: (90, 75),
            color: edit::Rgba::rgb(235, 59, 46),
            width: 4.0,
        });
        app.studio.editor.select_tool(Tool::Select);
        app.studio.editor.select_shape_index(Some(0));

        let send_cmd_key = |app: &mut App, key: egui::Key, extra_event: Option<egui::Event>| {
            let mut input = studio_raw_input();
            input.modifiers = egui::Modifiers::COMMAND;
            input.events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            });
            if let Some(ev) = extra_event {
                input.events.push(ev);
            }
            let _ = ctx.run(input, |ctx| ui::show(app, ctx));
        };

        // Ctrl+C with a selected shape copies the shape (not the canvas image)
        send_cmd_key(&mut app, egui::Key::C, Some(egui::Event::Copy));
        assert!(app.studio.editor.has_copied_shape());
        assert_eq!(app.studio.editor.shapes.len(), 1);
        assert_eq!(app.album.active_notice(), Some("Item copied"));

        // Ctrl+V pastes a copy of the shape without opening the discard-image dialog
        send_cmd_key(&mut app, egui::Key::V, Some(egui::Event::Paste("ignored".into())));
        assert!(app.editor_discard.is_none());
        assert_eq!(app.studio.editor.shapes.len(), 2);
        assert_eq!(app.studio.editor.selected, Some(1));
        assert!(matches!(
            app.studio.editor.shapes[1],
            Shape::Arrow {
                a: (36, 41),
                b: (106, 91),
                ..
            }
        ));

        // Second Ctrl+V via native Win32 hook with empty egui events (simulates real egui-winit
        // swallowing Ctrl+V when its internal text clipboard is empty or holds an image)
        crate::native::inject_test_main_paste_shortcut();
        let _ = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
        assert_eq!(app.studio.editor.shapes.len(), 3);
        assert!(matches!(
            app.studio.editor.shapes[2],
            Shape::Arrow {
                a: (52, 57),
                b: (122, 107),
                ..
            }
        ));

        // While actively typing in a TextEdit box, native Ctrl+V must be drained without pasting
        // shapes and must not leak onto the next frame after committing text
        app.studio.editor.begin_text((40, 40));
        crate::native::inject_test_main_paste_shortcut();
        let _ = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
        assert_eq!(app.studio.editor.shapes.len(), 3);
        app.studio.editor.text.clear();
        app.studio.editor.commit_text();
        let _ = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
        assert_eq!(app.studio.editor.shapes.len(), 3);

        // With nothing selected, Ctrl+C falls back to copying the image (clearing copied shape)
        app.studio.editor.select_shape_index(None);
        send_cmd_key(&mut app, egui::Key::C, Some(egui::Event::Copy));
        assert!(!app.studio.editor.has_copied_shape());
        assert_eq!(app.studio.editor.shapes.len(), 3);
        app.collect_image_jobs(&ctx);
        let _ = ctx.run(studio_raw_input(), |ctx| ui::show(&mut app, ctx));
        assert_eq!(app.album.active_notice(), Some("Copied to clipboard"));

        // With no copied shape left, Ctrl+V falls back to clipboard image paste confirmation
        send_cmd_key(&mut app, egui::Key::V, None);
        assert!(matches!(
            app.editor_discard,
            Some(ui::EditorDiscardAction::Paste)
        ));
    }

    fn wait_for_pins(app: &mut App, ctx: &egui::Context) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !app.preparing_pins.is_empty() {
            assert!(Instant::now() < deadline);
            app.collect_exports(ctx);
            thread::yield_now();
        }
    }

    #[test]
    fn pin_selection_creates_topmost_pinned_window_with_baked_annotations_and_clears_overlay() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        let bounds = Region {
            x: 100,
            y: 50,
            width: 300,
            height: 200,
        };
        let raw_bgra = vec![240u8; (bounds.width * bounds.height * 4) as usize];
        let selection = Region {
            x: 140,
            y: 80,
            width: 120,
            height: 90,
        };
        Arc::make_mut(&mut app.raw_frames).push(Frame {
            bounds,
            bgra: raw_bgra.clone(),
        });
        app.selection = Some(selection);
        // Draw a red filled rectangle inside the selection so we verify annotations are baked into the pin
        app.editor.push(Shape::Rect {
            a: (160, 100),
            b: (220, 140),
            color: edit::Rgba::rgb(220, 30, 30),
            width: 3.0,
            filled: true,
            angle: 0.0,
        });

        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.pin_selection(ctx);
        });

        assert!(app.overlay.is_empty());
        assert!(app.raw_frames.is_empty());
        assert!(app.selection.is_none());
        wait_for_pins(&mut app, &ctx);
        assert_eq!(app.pins.len(), 1);

        let pin = &app.pins[0];
        assert_eq!(pin.width, selection.width);
        assert_eq!(pin.height, selection.height);
        assert_eq!(pin.initial_bounds, selection);
        assert!(pin.always_on_top);
        assert_eq!(pin.zoom, 1.0);
        assert_eq!(pin.opacity, 1.0);
        // Center pixel of the baked red rect (local 50, 40) should be red (BGRA: B=30, G=30, R=220)
        let idx = (40 * pin.width as usize + 50) * 4;
        assert_eq!(pin.bgra[idx + 2], 220);
        assert_eq!(pin.bgra[idx + 1], 30);
        assert_eq!(pin.bgra[idx], 30);

        // Pinning a second selection produces a distinct id & title
        Arc::make_mut(&mut app.raw_frames).push(Frame {
            bounds,
            bgra: raw_bgra,
        });
        app.selection = Some(Region {
            x: 110,
            y: 60,
            width: 80,
            height: 60,
        });
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.pin_selection(ctx);
        });
        wait_for_pins(&mut app, &ctx);
        assert_eq!(app.pins.len(), 2);
        assert_ne!(app.pins[0].id, app.pins[1].id);
        assert_ne!(app.pins[0].title, app.pins[1].title);
    }

    #[test]
    fn pin_zoom_and_work_area_fitting_preserve_aspect_ratio_and_bounds() {
        // Step zoom up, down, clamp, and snap near 100%
        let up = step_pin_zoom(1.0, 120.0);
        assert!((up - 1.1).abs() < 1e-4);
        let back = step_pin_zoom(up, -120.0);
        assert_eq!(back, 1.0);
        assert_eq!(step_pin_zoom(PIN_MAX_ZOOM, 120.0), PIN_MAX_ZOOM);
        assert_eq!(step_pin_zoom(PIN_MIN_ZOOM, -120.0), PIN_MIN_ZOOM);

        // Exact DPI scaling and minimum logical size floor
        let exact = pin_logical_size(300, 150, 1.0, 1.5);
        assert_eq!(exact, egui::vec2(200.0, 100.0));
        let tiny = pin_logical_size(24, 12, 1.0, 1.0);
        assert_eq!(tiny, egui::vec2(48.0, 24.0));

        // Oversized 4K image fits cleanly inside 1920x1080 work area with cascade offset
        let work = Region {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let (r0, z0) = fit_pin_in_work_area(3840, 2160, work, 0);
        assert!(z0 < 1.0);
        assert!(r0.width <= (work.width as f32 * 0.85).ceil() as u32);
        assert!(r0.height <= (work.height as f32 * 0.85).ceil() as u32);
        assert!(r0.x >= work.x && r0.y >= work.y);
        let (r1, z1) = fit_pin_in_work_area(3840, 2160, work, 1);
        assert_eq!(z0, z1);
        assert!(r1.x >= r0.x && r1.y >= r0.y);
    }

    #[test]
    fn studio_ctrl_p_pins_flattened_editor_image() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        let _ = ctx.run(studio_raw_input(), |ctx| {
            app.studio.load_raw_bgra(
                None,
                vec![200u8; 160 * 120 * 4],
                [160, 120],
                ctx,
            );
        });
        app.page = Page::Editor;
        app.studio.editor.push(Shape::Rect {
            a: (20, 20),
            b: (100, 80),
            color: edit::Rgba::rgb(25, 160, 80),
            width: 2.0,
            filled: true,
            angle: 0.0,
        });

        let mut input = studio_raw_input();
        input.modifiers = egui::Modifiers::COMMAND;
        input.events.push(egui::Event::Key {
            key: egui::Key::P,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        });
        let _ = ctx.run(input, |ctx| ui::show(&mut app, ctx));

        app.studio.editor.clear_all();
        wait_for_pins(&mut app, &ctx);
        assert_eq!(app.pins.len(), 1);
        let pin = &app.pins[0];
        assert_eq!(pin.width, 160);
        assert_eq!(pin.height, 120);
        assert!(pin.always_on_top);
        let idx = (50 * pin.width as usize + 60) * 4;
        assert_eq!(pin.bgra[idx + 2], 25);
        assert_eq!(pin.bgra[idx + 1], 160);
        assert_eq!(pin.bgra[idx], 80);
    }

    #[test]
    fn repeat_last_region_checks_monitor_layout_and_delayed_countdown_cancels() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let mon_1080 = Region {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let saved_sel = Region {
            x: 200,
            y: 150,
            width: 500,
            height: 320,
        };
        app.config.last_capture = Some(crate::config::LastCaptureRegion::new(
            saved_sel,
            vec![mon_1080],
        ));

        let send_screen = |app: &mut App, bounds: Region| {
            app.pending = true;
            app.generation = app.generation.wrapping_add(1);
            let generation = app.generation;
            let frame = Frame {
                bounds,
                bgra: vec![40u8; 16 * 16 * 4],
            };
            let image = egui::ColorImage::filled([16, 16], Color32::BLACK);
            let desktop = FrozenDesktop {
                screens: vec![CapturedScreen { frame, image }],
                windows: Vec::new(),
                timing: app.perf.capture(Instant::now(), false),
            };
            app.frame_sender.send((generation, Ok(desktop))).unwrap();
            app.receive_captures(&ctx);
        };

        // Matching monitor layout applies the previous selection automatically
        app.pending_repeat_region = app.config.last_capture.clone();
        send_screen(&mut app, mon_1080);
        assert_eq!(app.selection, Some(saved_sel));
        assert!(app.overlay_banner.is_none());

        // Changed monitor layout MUST NOT auto-apply the old selection and sets banner
        app.cancel();
        app.pending_repeat_region = app.config.last_capture.clone();
        send_screen(
            &mut app,
            Region {
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
            },
        );
        assert!(app.selection.is_none());
        assert!(app.overlay_banner.is_some());

        // Delayed capture for 3, 5, and 10 seconds hides Studio and can be cancelled cleanly
        for secs in [3u8, 5, 10] {
            app.cancel();
            app.settings = true;
            app.start_delayed_capture(&ctx, secs, false);
            assert!(!app.settings);
            assert!(app.restore_main_after_capture);
            let cd = app.countdown.as_ref().unwrap();
            assert_eq!(cd.total_secs, secs);
            assert_eq!(cd.remaining_secs(Instant::now()), secs);
            // Pressing capture hotkey again (toggle_at) cancels countdown and restores Studio
            app.toggle_at(&ctx, Instant::now());
            assert!(app.countdown.is_none());
            assert!(app.settings);
            assert!(!app.pending);
        }
    }

    #[test]
    fn scroll_hud_drag_respects_scaled_secondary_monitor_work_area() {
        let work = Region {
            x: -1920,
            y: -120,
            width: 1920,
            height: 1080,
        };
        let grab = egui::pos2(40.0, 20.0);
        let position = |cursor| scroll_hud_drag_position(cursor, grab, work, 1.5) * 1.5;
        assert_eq!(position((-900, 300)), egui::pos2(-960.0, 270.0));
        assert_eq!(position((-1920, -120)), egui::pos2(-1920.0, -120.0));
        assert_eq!(position((-1, 959)) + ui::SCROLL_HUD_SIZE * 1.5, egui::pos2(0.0, 960.0));
    }

    #[test]
    fn scroll_hud_drag_keeps_grab_point_and_leaves_buttons_clickable() {
        use egui::{Event, PointerButton, pos2};
        use ui::ScrollHudAction;

        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let bounds = Region {
            x: 0,
            y: 0,
            width: 32,
            height: 32,
        };
        let frame = Frame {
            bounds,
            bgra: vec![255; 32 * 32 * 4],
        };
        let live = LiveScrollCapture::new(bounds, frame);
        let s = Strings::new(crate::i18n::Lang::Tr);
        let render = |events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, ui::SCROLL_HUD_SIZE)),
                events,
                ..Default::default()
            };
            let mut action = None;
            let _ = ctx.run(input, |ctx| {
                action = ui::render_scroll_hud(ctx, &live, ui::palette(false), &s);
            });
            action
        };
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let finish = pos2(425.0, 63.0);
        for grab in [pos2(48.0, 17.0), pos2(120.0, 34.0), pos2(460.0, 26.0)] {
            render(vec![Event::PointerMoved(grab)]);
            render(vec![press(grab, true)]);
            assert_eq!(
                render(vec![Event::PointerMoved(finish)]),
                Some(ScrollHudAction::Drag(grab))
            );
            assert_eq!(render(vec![press(finish, false)]), None);
        }
        assert_eq!(render(vec![press(finish, true)]), None);
        assert_eq!(
            render(vec![press(finish, false)]),
            Some(ScrollHudAction::Finish)
        );
    }

    #[test]
    fn scroll_hud_fits_viewport_without_alignment_warnings() {
        use crate::i18n::Lang;
        use crate::scroll_capture::ScrollLimitReason;

        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let region = Region {
            x: 0,
            y: 0,
            width: 160,
            height: 120,
        };
        let frame = Frame {
            bounds: region,
            bgra: vec![255; 160 * 120 * 4],
        };
        let mut live = LiveScrollCapture::new(region, frame);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, ui::SCROLL_HUD_SIZE);
        for (lang, light) in [(Lang::Tr, true), (Lang::En, false)] {
            let s = Strings::new(lang);
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
                let mut input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                for (auto, stalled, limit) in [
                    (true, false, None),
                    (false, false, None),
                    (false, true, None),
                    (false, false, Some(ScrollLimitReason::MemoryBudget)),
                    (false, false, Some(ScrollLimitReason::MaxFrames)),
                    (false, false, Some(ScrollLimitReason::OutputSizeLimit)),
                ] {
                    live.auto_phase = if auto {
                        AutoScrollPhase::Armed {
                            ready_at: Instant::now(),
                        }
                    } else {
                        AutoScrollPhase::Paused
                    };
                    live.no_auto_scroll = stalled;
                    live.session.limit_hit = limit;
                    let out = ctx.run(input.clone(), |ctx| {
                        ui::render_scroll_hud(ctx, &live, ui::palette(light), &s);
                    });
                    let mut labels = Vec::new();
                    for shape in &out.shapes {
                        match &shape.shape {
                            egui::Shape::Text(t) => {
                                let text = t.galley.text();
                                assert_ne!(text, "Unaligned", "{scale}× at {:?}", t.pos);
                                assert!(!t.galley.elided, "{scale}× truncated {text}");
                                let bounds = t.visual_bounding_rect();
                                assert!(screen.contains_rect(bounds), "{text} outside HUD");
                                labels.push((text, bounds));
                            }
                            egui::Shape::Rect(r) => {
                                assert!(screen.contains_rect(r.rect), "HUD overflow: {:?}", r.rect);
                            }
                            _ => {}
                        }
                    }
                    let bounds = |label: &str| {
                        labels.iter().find(|(text, _)| *text == label).unwrap().1
                    };
                    let finish = bounds(s.scroll_finish());
                    assert!(bounds(s.cancel()).right() < finish.left());
                    let toggle = if auto {
                        s.scroll_auto_pause()
                    } else {
                        s.scroll_auto_start()
                    };
                    assert!((bounds(toggle).center().y - finish.center().y).abs() < 2.0);
                    if !auto {
                        assert!(bounds(s.scroll_add_frame()).right() < bounds(s.cancel()).left());
                    }
                }
            }
        }
    }

    #[test]
    fn scroll_capture_flow_opens_review_and_loads_stitched_frame_into_editor() {
        let ctx = egui::Context::default();
        let mut app = stub_app();
        let region = Region {
            x: 50,
            y: 50,
            width: 160,
            height: 120,
        };

        // Build two overlapping scrolled frames with distinct row textures
        let make_row = |y: u32, x: u32| -> [u8; 4] {
            [
                ((y * 17 + x * 5) & 0xff) as u8,
                (((y * 31) ^ (x * 11)) & 0xff) as u8,
                ((y * 47 + x * 3) & 0xff) as u8,
                255,
            ]
        };
        let build_frame = |scroll_y: u32| -> Frame {
            let mut bgra = Vec::with_capacity(160 * 120 * 4);
            for y in 0..120u32 {
                for x in 0..160u32 {
                    bgra.extend_from_slice(&make_row(scroll_y + y, x));
                }
            }
            Frame {
                bounds: region,
                bgra,
            }
        };

        app.begin_scroll_live(region, build_frame(0), &ctx);
        assert!(app.scroll_live.is_some());
        {
            let live = app.scroll_live.as_mut().unwrap();
            let outcome = live
                .session
                .push_frame(crate::scroll_capture::ScrollFrame::from_frame(build_frame(70)));
            assert_eq!(outcome, crate::scroll_capture::PushOutcome::Added);
            assert_eq!(live.session.stitched_height(), 190);
        }

        // Finishing transitions to interactive review and opens Studio
        app.finish_scroll_live(&ctx);
        assert!(app.scroll_live.is_none());
        assert!(app.scroll_review.is_some());
        assert!(app.settings);

        // User trims 5 extra duplicate rows in review and opens directly in Editor
        app.scroll_review
            .as_mut()
            .unwrap()
            .session
            .set_seam_overlap(0, 55);
        assert_eq!(
            app.scroll_review.as_ref().unwrap().session.stitched_height(),
            185
        );
        app.scroll_review_open_in_editor(&ctx);
        assert!(app.scroll_review.is_none());
        assert!(app.page == Page::Editor);
        assert_eq!((app.studio.width, app.studio.height), (160, 185));
    }

    #[test]
    fn scroll_capture_overlay_selection_defers_start_without_panicking() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut app = stub_app();
        app.pending_scroll_select = true;

        // Deliver two monitors through receive_captures and verify the scroll banner survives.
        let b0 = Region {
            x: 0,
            y: 0,
            width: 400,
            height: 300,
        };
        let b1 = Region {
            x: 400,
            y: 0,
            width: 400,
            height: 300,
        };
        let make_screen = |bounds: Region| {
            let frame = Frame {
                bounds,
                bgra: vec![120; bounds.width as usize * bounds.height as usize * 4],
            };
            let image = color_image(&frame);
            CapturedScreen { frame, image }
        };
        app.generation = 7;
        app.pending = true;
        let timing = app.perf.capture(Instant::now(), false);
        let _ = app.frame_sender.send((
            7,
            Ok(FrozenDesktop {
                screens: vec![make_screen(b0), make_screen(b1)],
                windows: Vec::new(),
                timing,
            }),
        ));
        app.receive_captures(&ctx);
        assert_eq!(app.overlay.len(), 2);
        assert!(app.overlay_banner.is_some());

        let bars = CaptureBars {
            monitor: None,
            horizontal: Vec::new(),
            vertical: Vec::new(),
        };
        let d0 = Display {
            index: 0,
            bounds: b0,
            scale: 1.0,
        };
        let d1 = Display {
            index: 1,
            bounds: b1,
            scale: 1.0,
        };

        // 1) A tiny drag (< 32x32) stays in scroll-select mode without activating normal selection.
        let mut actions = ToolbarActions::default();
        for ((x, y), pressed) in [((40, 40), true), ((55, 55), false)] {
            let mut raw = studio_raw_input();
            raw.events.push(egui::Event::PointerButton {
                pos: egui::pos2(x as f32, y as f32),
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            });
            let _ = ctx.run(raw, |vctx| {
                app.capture_display(
                    vctx,
                    d0,
                    &CaptureInput {
                        cursor_phys: Some((x, y)),
                        changed: true,
                        window: None,
                        targets_x: vec![],
                        targets_y: vec![],
                    },
                    &bars,
                    false,
                    &mut actions,
                );
            });
        }
        assert!(actions.scroll_region.is_none());
        assert!(app.selection.is_none());
        assert!(app.pending_scroll_select);
        assert_eq!(app.overlay.len(), 2);

        // 2) Dragging a >= 32x32 region on monitor 0 must NOT clear self.overlay inside
        //    capture_display (which previously panicked on self.overlay[index]), and monitor 1
        //    must still render cleanly in the same frame before apply_capture_actions runs.
        let ctx1 = egui::Context::default();
        ui::install_fonts(&ctx1);
        for ((x, y), pressed) in [((20, 30), true), ((220, 190), false)] {
            let mut raw = studio_raw_input();
            raw.events.push(egui::Event::PointerButton {
                pos: egui::pos2(x as f32, y as f32),
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            });
            let _ = ctx.run(raw, |vctx| {
                app.capture_display(
                    vctx,
                    d0,
                    &CaptureInput {
                        cursor_phys: Some((x, y)),
                        changed: true,
                        window: None,
                        targets_x: vec![],
                        targets_y: vec![],
                    },
                    &bars,
                    false,
                    &mut actions,
                );
            });
            let _ = ctx1.run(studio_raw_input(), |vctx| {
                app.capture_display(
                    vctx,
                    d1,
                    &CaptureInput {
                        cursor_phys: Some((x, y)),
                        changed: false,
                        window: None,
                        targets_x: vec![],
                        targets_y: vec![],
                    },
                    &bars,
                    false,
                    &mut actions,
                );
            });
        }

        let expected = Region {
            x: 20,
            y: 30,
            width: 200,
            height: 160,
        };
        assert_eq!(actions.scroll_region, Some(expected));
        assert_eq!(app.overlay.len(), 2);

        app.apply_capture_actions(&ctx, actions);
        assert!(app.overlay.is_empty());
        assert!(!app.pending_scroll_select);
        let live = app.scroll_live.as_ref().expect("scroll_live started");
        assert_eq!(live.session.region, expected);
        assert_eq!(live.session.frames.len(), 1);
        assert_eq!(live.session.width(), 200);
        assert_eq!(live.session.stitched_height(), 160);

        // 3) cancel() cleanly tears down an active scroll_live session.
        app.cancel();
        assert!(app.scroll_live.is_none());
    }

    #[test]
    fn scroll_review_seam_closeup_fraction_stays_centered_on_wide_captures() {
        let ctx = egui::Context::default();
        let w = 2000u32;
        let h = 200u32;
        let make_frame = |seed: u8| {
            let mut bgra = vec![0u8; w as usize * h as usize * 4];
            for y in 0..h {
                for x in 0..w {
                    let o = (y as usize * w as usize + x as usize) * 4;
                    bgra[o] = seed.wrapping_add((y & 0xff) as u8);
                    bgra[o + 1] = ((x * 3 + y * 7) & 0xff) as u8;
                    bgra[o + 2] = 200;
                    bgra[o + 3] = 255;
                }
            }
            crate::scroll_capture::ScrollFrame {
                width: w,
                height: h,
                bgra,
            }
        };
        let mut session = crate::scroll_capture::ScrollSession::new(Region {
            x: 0,
            y: 0,
            width: w,
            height: h,
        });
        session.push_frame(make_frame(10));
        session.push_frame(make_frame(90));
        let mut review = ScrollReviewState::new(session);
        review.ensure_seam_closeup(&ctx);
        let (_, _, seam_frac, tex) = review
            .seam_closeup
            .as_ref()
            .expect("closeup texture built");
        // Closeup crops horizontally around center to preserve aspect ratio without vertical stretching.
        assert!(tex.size()[0] <= 290);
        assert!(
            (*seam_frac - 0.5).abs() < 0.05,
            "expected centered seam fraction, got {seam_frac}"
        );

        // Render the full scroll review UI in both EN/TR and light/dark themes (collapsed & expanded).
        let mut app = stub_app();
        app.scroll_review = Some(review);
        for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Tr] {
            for light in [false, true] {
                for expanded in [false, true] {
                    app.config.lang = lang;
                    app.config.light_theme = light;
                    app.scroll_review.as_mut().unwrap().show_adjustments = expanded;
                    let out = ctx.run(studio_raw_input(), |vctx| ui::show(&mut app, vctx));
                    for shape in out.shapes {
                        if let egui::Shape::Text(t) = shape.shape {
                            assert_ne!(t.galley.text(), "Unaligned", "review at {:?}", t.pos);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn capture_outside_click_commits_and_closes_live_text_without_starting_drag() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let mut app = stub_app();
        let b0 = Region {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        let b1 = Region {
            x: 800,
            y: 0,
            width: 800,
            height: 600,
        };
        let make_overlay = |bounds: Region, name: &str| Overlay {
            bounds,
            texture: ctx.load_texture(
                name,
                egui::ColorImage::new([4, 4], vec![Color32::BLACK; 16]),
                egui::TextureOptions::NEAREST,
            ),
            blurs: Default::default(),
            shown: true,
            fitted_cursor: None,
            applied_theme: None,
            hwnd_bits: None,
        };
        app.overlay = vec![make_overlay(b0, "ov0"), make_overlay(b1, "ov1")];
        let sel = Region {
            x: 150,
            y: 120,
            width: 300,
            height: 220,
        };
        app.selection = Some(sel);
        app.editing = true;
        app.editor.select_tool(Tool::Text);
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        app.editor.begin_text_centered((220, 200), layout);
        app.editor.text = "Dışarı tıkla".into();

        let d0 = Display {
            index: 0,
            bounds: b0,
            scale: 1.0,
        };
        let d1 = Display {
            index: 1,
            bounds: b1,
            scale: 1.0,
        };
        let bars = CaptureBars {
            monitor: None,
            horizontal: vec![],
            vertical: vec![],
        };
        let mut actions = ToolbarActions::default();

        // Click outside selection on the same monitor -> commits and closes text box, no new drag.
        let mut raw = studio_raw_input();
        raw.events.push(egui::Event::PointerButton {
            pos: egui::pos2(30.0, 40.0),
            pressed: true,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        });
        let _ = ctx.run(raw, |vctx| {
            app.capture_display(
                vctx,
                d0,
                &CaptureInput {
                    cursor_phys: Some((30, 40)),
                    changed: true,
                    window: None,
                    targets_x: vec![],
                    targets_y: vec![],
                },
                &bars,
                false,
                &mut actions,
            );
        });
        assert!(
            app.editor.text_at.is_none(),
            "outside click must close live text box"
        );
        assert!(
            matches!(app.drag, DragState::Idle),
            "dismiss click must not start selection drag"
        );
        assert_eq!(app.selection, Some(sel));
        assert_eq!(app.editor.shapes.len(), 1);
        assert!(
            matches!(&app.editor.shapes[0], Shape::Text { text, .. } if &**text == "Dışarı tıkla")
        );

        // Open a second text box, then click on another monitor -> also commits and closes it.
        app.editor.begin_text_centered((240, 240), layout);
        app.editor.text = "İkinci ekran".into();
        let ctx1 = egui::Context::default();
        ui::install_fonts(&ctx1);
        let mut raw1 = studio_raw_input();
        raw1.events.push(egui::Event::PointerButton {
            pos: egui::pos2(100.0, 100.0),
            pressed: true,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        });
        let _ = ctx1.run(raw1, |vctx| {
            app.capture_display(
                vctx,
                d1,
                &CaptureInput {
                    cursor_phys: Some((900, 100)),
                    changed: true,
                    window: None,
                    targets_x: vec![],
                    targets_y: vec![],
                },
                &bars,
                false,
                &mut actions,
            );
        });
        assert!(app.editor.text_at.is_none());
        assert!(matches!(app.drag, DragState::Idle));
        assert_eq!(app.editor.shapes.len(), 2);
    }

    #[test]
    fn capture_escape_then_enter_reopens_text_and_scroll_resizes_live_text() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let mut app = stub_app();
        let b0 = Region {
            x: 0,
            y: 0,
            width: 800,
            height: 600,
        };
        app.overlay = vec![Overlay {
            bounds: b0,
            texture: ctx.load_texture(
                "ov0",
                egui::ColorImage::new([4, 4], vec![Color32::BLACK; 16]),
                egui::TextureOptions::NEAREST,
            ),
            blurs: Default::default(),
            shown: true,
            fitted_cursor: None,
            applied_theme: None,
            hwnd_bits: None,
        }];
        app.selection = Some(Region {
            x: 100,
            y: 100,
            width: 400,
            height: 300,
        });
        app.editing = true;
        app.editor.select_tool(Tool::Text);
        let layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        app.editor.begin_text_centered((200, 200), layout);
        app.editor.text = "Satır 1".into();

        // Scroll while live text is open must resize text even if tool was Blur or Number.
        app.editor.tool = Tool::Blur;
        let before_sz = app.editor.text_size();
        assert!(adjust_capture_size_from_scroll(&mut app.editor, -120.0));
        assert!(app.editor.text_size() > before_sz);

        let d0 = Display {
            index: 0,
            bounds: b0,
            scale: 1.0,
        };
        let bars = CaptureBars {
            monitor: None,
            horizontal: vec![],
            vertical: vec![],
        };
        let mut actions = ToolbarActions::default();

        // Press Escape -> commits text and leaves it selected.
        let mut raw_esc = studio_raw_input();
        raw_esc.focused = true;
        raw_esc.events.push(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(raw_esc, |vctx| {
            app.capture_display(
                vctx,
                d0,
                &CaptureInput {
                    cursor_phys: Some((200, 200)),
                    changed: false,
                    window: None,
                    targets_x: vec![],
                    targets_y: vec![],
                },
                &bars,
                false,
                &mut actions,
            );
        });
        assert!(app.editor.text_at.is_none());
        assert_eq!(app.editor.selected, Some(0));

        // Even if editing was turned off, pressing Enter on selected text re-opens live editing.
        app.editing = false;
        let mut raw_enter = studio_raw_input();
        raw_enter.focused = true;
        raw_enter.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let _ = ctx.run(raw_enter, |vctx| {
            app.capture_display(
                vctx,
                d0,
                &CaptureInput {
                    cursor_phys: Some((200, 200)),
                    changed: false,
                    window: None,
                    targets_x: vec![],
                    targets_y: vec![],
                },
                &bars,
                false,
                &mut actions,
            );
        });
        assert!(app.editing);
        assert!(app.editor.text_at.is_some());
        assert_eq!(app.editor.text, "Satır 1");
        assert!(!actions.copy);
    }

    #[test]
    fn capture_text_cursor_guide_is_symmetric_and_hidden_over_existing_text() {
        let ctx = egui::Context::default();
        ui::install_fonts(&ctx);
        let mut ed = Editor::default();
        ed.select_tool(Tool::Text);
        ed.set_width(8.0); // 40px text
        let center = egui::pos2(160.5, 140.5);
        let out = ctx.run(studio_raw_input(), |vctx| {
            let painter = vctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("text_cursor_guide_test"),
            ));
            let layout = edit::TextLayout {
                ctx: vctx,
                px_to_ui: 1.0,
            };
            paint_capture_tool_cursor(&painter, &ed, center, 1.0, layout, false);
        });
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut seg_count = 0;
        for s in &out.shapes {
            if let egui::Shape::LineSegment { points, .. } = s.shape {
                seg_count += 1;
                for p in points {
                    min_x = min_x.min(p.x);
                    max_x = max_x.max(p.x);
                    min_y = min_y.min(p.y);
                    max_y = max_y.max(p.y);
                }
            }
        }
        assert!(seg_count >= 4, "expected I-beam line segments");
        assert!(
            ((min_x + max_x) * 0.5 - center.x).abs() < 1e-3,
            "I-beam must be horizontally centered at {}",
            center.x
        );
        assert!(
            ((min_y + max_y) * 0.5 - center.y).abs() < 1e-3,
            "I-beam must be vertically centered at {}",
            center.y
        );

        // Hovering existing text suppresses the new-text placement guide.
        let hidden = ctx.run(studio_raw_input(), |vctx| {
            let painter = vctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("text_cursor_guide_hidden"),
            ));
            let layout = edit::TextLayout {
                ctx: vctx,
                px_to_ui: 1.0,
            };
            paint_capture_tool_cursor(&painter, &ed, center, 1.0, layout, true);
        });
        assert!(hidden.shapes.is_empty());
    }
}
