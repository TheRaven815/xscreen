use crate::{capture::Region, i18n::Strings};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use eframe::egui;
use std::sync::{Arc, OnceLock};

pub const HISTORY_LIMIT: usize = 50;
/// Kalem noktası seyreltme: kare mesafe eşiği (fiziksel piksel).
pub const PEN_MIN_DIST2: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlurKind {
    Soft,
    Mosaic,
    Heavy,
}

impl BlurKind {
    pub fn label_i18n(self, s: &Strings) -> &'static str {
        match self {
            Self::Soft => s.blur_soft(),
            Self::Mosaic => s.blur_mosaic(),
            Self::Heavy => s.blur_heavy(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Arrow,
    Line,
    Rect,
    Ellipse,
    Triangle,
    Pen,
    Marker,
    Text,
    Number,
    Blur,
}

impl Tool {
    pub const SHAPES: [Self; 3] = [Self::Rect, Self::Ellipse, Self::Triangle];

    pub fn is_shape(self) -> bool {
        matches!(self, Self::Rect | Self::Ellipse | Self::Triangle)
    }

    pub fn label_i18n(self, s: &Strings) -> &'static str {
        match self {
            Self::Select => s.tool_select(),
            Self::Arrow => s.tool_arrow(),
            Self::Line => s.tool_line(),
            Self::Rect => s.tool_rect(),
            Self::Ellipse => s.tool_ellipse(),
            Self::Triangle => s.tool_triangle(),
            Self::Pen => s.tool_pen(),
            Self::Marker => s.tool_marker(),
            Self::Text => s.tool_text(),
            Self::Number => s.tool_number(),
            Self::Blur => s.tool_blur(),
        }
    }

    pub fn is_drag(self) -> bool {
        matches!(
            self,
            Self::Arrow
                | Self::Rect
                | Self::Ellipse
                | Self::Triangle
                | Self::Line
                | Self::Pen
                | Self::Marker
                | Self::Blur
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeHandle {
    Start,
    End,
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Rotate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Pick black or white ink that stays readable on this fill.
    pub fn contrast_text(self) -> Self {
        let channel = |v: u8| {
            let s = f32::from(v) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        let luminance =
            0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b);
        if luminance > 0.3 {
            Self::rgb(0, 0, 0)
        } else {
            Self::rgb(255, 255, 255)
        }
    }
}

pub const PALETTE: [Rgba; 32] = [
    Rgba::rgb(235, 59, 46),
    Rgba::rgb(255, 140, 0),
    Rgba::rgb(250, 204, 21),
    Rgba::rgb(34, 197, 94),
    Rgba::rgb(14, 112, 192),
    Rgba::rgb(168, 85, 247),
    Rgba::rgb(255, 255, 255),
    Rgba::rgb(24, 24, 27),
    Rgba::rgb(255, 214, 10),
    Rgba::rgb(48, 209, 88),
    Rgba::rgb(0, 199, 190),
    Rgba::rgb(56, 189, 248),
    Rgba::rgb(99, 102, 241),
    Rgba::rgb(244, 63, 94),
    Rgba::rgb(236, 72, 153),
    Rgba::rgb(162, 132, 94),
    Rgba::rgb(142, 142, 147),
    Rgba::rgb(99, 99, 102),
    Rgba::rgb(64, 64, 64),
    Rgba::rgb(198, 198, 200),
    Rgba::rgb(0, 0, 0),
    Rgba::rgb(120, 120, 128),
    Rgba::rgb(174, 82, 255),
    Rgba::rgb(255, 159, 10),
    Rgba::rgb(100, 210, 255),
    Rgba::rgb(200, 255, 100),
    Rgba::rgb(255, 230, 160),
    Rgba::rgb(255, 170, 200),
    Rgba::rgb(110, 80, 60),
    Rgba::rgb(0, 90, 160),
    Rgba::rgb(0, 128, 96),
    Rgba::rgb(150, 40, 120),
];

pub const WIDTHS: [f32; 4] = [2.0, 4.0, 8.0, 14.0];

/// Lightshot-style marker: a wide, translucent yellow highlighter.
pub const MARKER_WIDTH: f32 = 20.0;
pub const MARKER_ALPHA: u8 = 128;
pub const MARKER_YELLOW: Rgba = Rgba::rgb(255, 255, 0);

pub const NUMBER_DEFAULT_SIZE: f32 = 24.0;
pub const NUMBER_MIN_SIZE: f32 = 16.0;
pub const NUMBER_MAX_SIZE: f32 = 120.0;

pub fn number_font_size(badge_size: f32, n: u32) -> f32 {
    let factor = if n >= 100 {
        0.40
    } else if n >= 10 {
        0.48
    } else {
        0.52
    };
    (badge_size * factor).max(6.0)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Arrow {
        a: (i32, i32),
        b: (i32, i32),
        color: Rgba,
        width: f32,
    },
    Line {
        a: (i32, i32),
        b: (i32, i32),
        color: Rgba,
        width: f32,
    },
    Rect {
        a: (i32, i32),
        b: (i32, i32),
        color: Rgba,
        width: f32,
        filled: bool,
        angle: f32,
    },
    Ellipse {
        a: (i32, i32),
        b: (i32, i32),
        color: Rgba,
        width: f32,
        filled: bool,
        angle: f32,
    },
    Triangle {
        a: (i32, i32),
        b: (i32, i32),
        color: Rgba,
        width: f32,
        filled: bool,
        angle: f32,
    },
    Pen {
        points: Vec<(i32, i32)>,
        color: Rgba,
        width: f32,
    },
    Marker {
        points: Vec<(i32, i32)>,
        color: Rgba,
        width: f32,
    },
    Text {
        at: (i32, i32),
        text: String,
        color: Rgba,
        size: f32,
    },
    Number {
        at: (i32, i32),
        n: u32,
        color: Rgba,
        size: f32,
    },
    Blur {
        a: (i32, i32),
        b: (i32, i32),
        kind: BlurKind,
    },
}

impl Shape {
    pub fn kind_name(&self, s: &Strings) -> &'static str {
        match self {
            Self::Arrow { .. } => s.tool_arrow(),
            Self::Line { .. } => s.tool_line(),
            Self::Rect { .. } => s.tool_rect(),
            Self::Ellipse { .. } => s.tool_ellipse(),
            Self::Triangle { .. } => s.tool_triangle(),
            Self::Pen { .. } => s.tool_pen(),
            Self::Marker { .. } => s.tool_marker(),
            Self::Text { .. } => s.tool_text(),
            Self::Number { .. } => s.tool_number(),
            Self::Blur { .. } => s.tool_blur(),
        }
    }

    pub fn color(&self) -> Option<Rgba> {
        match self {
            Self::Arrow { color, .. }
            | Self::Line { color, .. }
            | Self::Rect { color, .. }
            | Self::Ellipse { color, .. }
            | Self::Triangle { color, .. }
            | Self::Pen { color, .. }
            | Self::Text { color, .. }
            | Self::Number { color, .. } => Some(*color),
            Self::Marker { color, .. } => Some(Rgba::rgb(color.r, color.g, color.b)),
            Self::Blur { .. } => None,
        }
    }

    pub fn set_color(&mut self, next: Rgba) {
        match self {
            Self::Arrow { color, .. }
            | Self::Line { color, .. }
            | Self::Rect { color, .. }
            | Self::Ellipse { color, .. }
            | Self::Triangle { color, .. }
            | Self::Pen { color, .. }
            | Self::Text { color, .. }
            | Self::Number { color, .. } => *color = Rgba::rgb(next.r, next.g, next.b),
            Self::Marker { color, .. } => {
                *color = Rgba {
                    r: next.r,
                    g: next.g,
                    b: next.b,
                    a: MARKER_ALPHA,
                };
            }
            Self::Blur { .. } => {}
        }
    }

    pub fn stroke_width(&self) -> Option<f32> {
        match self {
            Self::Arrow { width, .. }
            | Self::Line { width, .. }
            | Self::Rect { width, .. }
            | Self::Ellipse { width, .. }
            | Self::Triangle { width, .. }
            | Self::Pen { width, .. }
            | Self::Marker { width, .. } => Some(*width),
            Self::Text { size, .. } => Some((*size / 5.0).clamp(1.5, 24.0)),
            Self::Number { .. } | Self::Blur { .. } => None,
        }
    }

    pub fn set_stroke_width(&mut self, w: f32) {
        match self {
            Self::Arrow { width, .. }
            | Self::Line { width, .. }
            | Self::Rect { width, .. }
            | Self::Ellipse { width, .. }
            | Self::Triangle { width, .. }
            | Self::Pen { width, .. } => *width = w.clamp(1.0, 32.0),
            Self::Marker { width, .. } => *width = w.clamp(6.0, 48.0),
            Self::Text { size, .. } => *size = (w * 5.0).clamp(8.0, 320.0),
            Self::Number { .. } | Self::Blur { .. } => {}
        }
    }

    pub fn filled(&self) -> Option<bool> {
        match self {
            Self::Rect { filled, .. }
            | Self::Ellipse { filled, .. }
            | Self::Triangle { filled, .. } => Some(*filled),
            _ => None,
        }
    }

    pub fn set_filled(&mut self, next: bool) {
        if let Self::Rect { filled, .. }
        | Self::Ellipse { filled, .. }
        | Self::Triangle { filled, .. } = self
        {
            *filled = next;
        }
    }

    pub fn blur_kind(&self) -> Option<BlurKind> {
        match self {
            Self::Blur { kind, .. } => Some(*kind),
            _ => None,
        }
    }

    pub fn set_blur_kind(&mut self, next: BlurKind) {
        if let Self::Blur { kind, .. } = self {
            *kind = next;
        }
    }

    pub fn angle(&self) -> Option<f32> {
        match self {
            Self::Rect { angle, .. }
            | Self::Ellipse { angle, .. }
            | Self::Triangle { angle, .. } => Some(*angle),
            _ => None,
        }
    }

    pub fn set_angle(&mut self, next: f32) {
        if let Self::Rect { angle, .. }
        | Self::Ellipse { angle, .. }
        | Self::Triangle { angle, .. } = self
        {
            // Normalize to (-PI, PI]
            let tau = std::f32::consts::TAU;
            let pi = std::f32::consts::PI;
            let mut a = (next + pi).rem_euclid(tau) - pi;
            if a <= -pi {
                a = pi;
            }
            *angle = if a.abs() < 1e-4 { 0.0 } else { a };
        }
    }

    pub fn center_f32(&self) -> Option<(f32, f32)> {
        match self {
            Self::Rect { a, b, .. }
            | Self::Ellipse { a, b, .. }
            | Self::Triangle { a, b, .. } => {
                let r = norm_rect(*a, *b);
                Some((
                    r.x as f32 + r.width as f32 * 0.5,
                    r.y as f32 + r.height as f32 * 0.5,
                ))
            }
            _ => None,
        }
    }

    pub fn number_value(&self) -> Option<u32> {
        match self {
            Self::Number { n, .. } => Some(*n),
            _ => None,
        }
    }

    pub fn set_number_value(&mut self, next: u32) {
        if let Self::Number { n, .. } = self {
            *n = next.clamp(1, 999);
        }
    }

    pub fn number_size(&self) -> Option<f32> {
        match self {
            Self::Number { size, .. } => Some(*size),
            _ => None,
        }
    }

    pub fn set_number_size(&mut self, next: f32) {
        if let Self::Number { size, .. } = self {
            *size = next.clamp(NUMBER_MIN_SIZE, NUMBER_MAX_SIZE);
        }
    }
}

pub fn rotate_pt(p: (f32, f32), c: (f32, f32), angle: f32) -> (f32, f32) {
    if angle.abs() < 1e-6 {
        return p;
    }
    let (sin, cos) = angle.sin_cos();
    let dx = p.0 - c.0;
    let dy = p.1 - c.1;
    (c.0 + dx * cos - dy * sin, c.1 + dx * sin + dy * cos)
}

pub fn rotate_pt_i32(p: (f32, f32), c: (f32, f32), angle: f32) -> (i32, i32) {
    let r = rotate_pt(p, c, angle);
    (r.0.round() as i32, r.1.round() as i32)
}

pub fn rect_corners_f32(a: (i32, i32), b: (i32, i32), angle: f32) -> [(f32, f32); 4] {
    let r = norm_rect(a, b);
    let l = r.x as f32;
    let t = r.y as f32;
    let rr = (r.x + r.width as i32) as f32;
    let bb = (r.y + r.height as i32) as f32;
    let c = ((l + rr) * 0.5, (t + bb) * 0.5);
    [
        rotate_pt((l, t), c, angle),
        rotate_pt((rr, t), c, angle),
        rotate_pt((rr, bb), c, angle),
        rotate_pt((l, bb), c, angle),
    ]
}

pub fn triangle_points_f32(a: (i32, i32), b: (i32, i32), angle: f32) -> [(f32, f32); 3] {
    let r = norm_rect(a, b);
    let l = r.x as f32;
    let t = r.y as f32;
    let rr = (r.x + r.width as i32) as f32;
    let bb = (r.y + r.height as i32) as f32;
    let c = ((l + rr) * 0.5, (t + bb) * 0.5);
    [
        rotate_pt(((l + rr) * 0.5, t), c, angle),
        rotate_pt((rr, bb), c, angle),
        rotate_pt((l, bb), c, angle),
    ]
}

/// Snap endpoint `b` relative to anchor `a` to the nearest 45° increment (0°, 45°, 90°, ...).
pub fn snap_angle_45(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    let dx = (b.0 - a.0) as f32;
    let dy = (b.1 - a.1) as f32;
    let len = dx.hypot(dy);
    if len < 0.5 {
        return b;
    }
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (dy.atan2(dx) / step).round() * step;
    (
        a.0 + (len * angle.cos()).round() as i32,
        a.1 + (len * angle.sin()).round() as i32,
    )
}

/// Snap `b` relative to `a` to a 1:1 square bounding box (preserving quadrant).
pub fn snap_square(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let side = dx.abs().max(dy.abs());
    (
        a.0 + if dx < 0 { -side } else { side },
        a.1 + if dy < 0 { -side } else { side },
    )
}

pub fn norm_rect(a: (i32, i32), b: (i32, i32)) -> Region {
    let x = a.0.min(b.0);
    let y = a.1.min(b.1);
    Region {
        x,
        y,
        width: a.0.abs_diff(b.0),
        height: a.1.abs_diff(b.1),
    }
}

/// History and export snapshots share immutable geometry. Even indexed edits
/// have to pass through DerefMut, invalidating the derived data once.
#[derive(Clone, Debug, Default)]
pub struct Shapes {
    items: Arc<Vec<Shape>>,
    analysis: OnceLock<Arc<Analysis>>,
}

#[derive(Debug)]
pub struct Analysis {
    pub signature: u64,
    pub keys: Vec<u64>,
    pub bounds: Vec<Option<Region>>,
    pub blurs: Vec<usize>,
}

impl From<Vec<Shape>> for Shapes {
    fn from(items: Vec<Shape>) -> Self {
        Self {
            items: Arc::new(items),
            analysis: OnceLock::new(),
        }
    }
}

impl std::ops::Deref for Shapes {
    type Target = Vec<Shape>;
    fn deref(&self) -> &Self::Target {
        &self.items
    }
}
impl std::ops::DerefMut for Shapes {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.analysis.take();
        Arc::make_mut(&mut self.items)
    }
}

impl Shapes {
    pub fn analysis(&self) -> &Analysis {
        use std::hash::{DefaultHasher, Hash, Hasher};
        self.analysis.get_or_init(|| {
            let mut keys = Vec::with_capacity(self.len());
            let mut bounds = Vec::with_capacity(self.len());
            let mut blurs = Vec::new();
            for (i, shape) in self.iter().enumerate() {
                let mut hash = DefaultHasher::new();
                crate::studio::hash_shape(shape, &mut hash);
                keys.push(hash.finish());
                bounds.push(ink_bounds(shape));
                if matches!(shape, Shape::Blur { .. }) {
                    blurs.push(i);
                }
            }
            let mut all = DefaultHasher::new();
            keys.hash(&mut all);
            Arc::new(Analysis {
                keys,
                bounds,
                blurs,
                signature: all.finish(),
            })
        })
    }

    pub fn hit(&self, p: (i32, i32), tolerance: f32, layout: TextLayout<'_>) -> Option<usize> {
        let info = self.analysis();
        let pad = tolerance.max(4.0).ceil() as i32;
        self.iter().enumerate().rev().find_map(|(i, shape)| {
            if let Some(b) = info.bounds[i]
                && (p.0 < b.x - pad
                    || p.1 < b.y - pad
                    || p.0 > b.x + b.width as i32 + pad
                    || p.1 > b.y + b.height as i32 + pad)
            {
                return None;
            }
            hit_shape(std::slice::from_ref(shape), p, tolerance, layout).map(|_| i)
        })
    }
}

pub fn expand(r: Region, pad: i32) -> Region {
    Region {
        x: r.x - pad,
        y: r.y - pad,
        width: r.width + 2 * pad as u32,
        height: r.height + 2 * pad as u32,
    }
}

fn ink_bounds(shape: &Shape) -> Option<Region> {
    let pad = shape.stroke_width().unwrap_or(0.0).ceil() as i32 + 2;
    let r = match shape {
        Shape::Blur { a, b, .. } => return Some(norm_rect(*a, *b)),
        Shape::Arrow { a, b, .. } => return Some(expand(norm_rect(*a, *b), pad * 2 + 6)),
        Shape::Line { a, b, .. } => norm_rect(*a, *b),
        Shape::Rect { a, b, angle, .. }
        | Shape::Ellipse { a, b, angle, .. }
        | Shape::Triangle { a, b, angle, .. } => {
            let corners = rect_corners_f32(*a, *b, *angle);
            let min = corners.iter().fold((i32::MAX, i32::MAX), |(x, y), p| {
                (x.min(p.0.floor() as i32), y.min(p.1.floor() as i32))
            });
            let max = corners.iter().fold((i32::MIN, i32::MIN), |(x, y), p| {
                (x.max(p.0.ceil() as i32), y.max(p.1.ceil() as i32))
            });
            norm_rect(min, max)
        }
        Shape::Text { .. } => return None,
        Shape::Number { at, size, .. } => {
            return Some(expand(norm_rect(*at, *at), size.ceil() as i32 + 2));
        }
        Shape::Pen { points, .. } | Shape::Marker { points, .. } => {
            let mut min = *points.first()?;
            let mut max = min;
            for &(x, y) in points {
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            }
            norm_rect(min, max)
        }
    };
    Some(expand(r, pad))
}

#[derive(Clone, Debug)]
struct Snapshot {
    shapes: Shapes,
    next_number: u32,
    selected: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub tool: Tool,
    pub shape_tool: Tool,
    pub color: Rgba,
    pub marker_color: Rgba,
    pub width: f32,
    pub number_size: f32,
    pub filled: bool,
    pub blur: BlurKind,
    pub shapes: Shapes,
    pub stroke_id: u64,
    pub selected: Option<usize>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    pub next_number: u32,
    pub draft: Option<Shape>,
    pub text: String,
    pub text_at: Option<(i32, i32)>,
    text_anchor_y: Option<i32>,
    pub editing_text_index: Option<usize>,
    pub custom: [Option<Rgba>; 8],
    pub custom_open: bool,
    prop_coalesce_idx: Option<usize>,
    copied_shape: Option<Shape>,
    paste_count: i32,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            tool: Tool::Arrow,
            shape_tool: Tool::Rect,
            color: PALETTE[0],
            marker_color: MARKER_YELLOW,
            width: WIDTHS[1],
            number_size: NUMBER_DEFAULT_SIZE,
            filled: false,
            blur: BlurKind::Soft,
            shapes: Shapes::default(),
            stroke_id: 0,
            selected: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            next_number: 1,
            draft: None,
            text: String::new(),
            text_at: None,
            text_anchor_y: None,
            editing_text_index: None,
            custom: [None; 8],
            custom_open: false,
            prop_coalesce_idx: None,
            copied_shape: None,
            paste_count: 0,
        }
    }
}

impl Editor {
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn current_snapshot(&self) -> Snapshot {
        Snapshot {
            shapes: self.shapes.clone(),
            next_number: self.next_number,
            selected: self.selected,
        }
    }

    pub fn record_snapshot(&mut self) {
        self.prop_coalesce_idx = None;
        if self.undo_stack.len() >= HISTORY_LIMIT {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.current_snapshot());
        self.redo_stack.clear();
    }

    pub fn break_coalesce(&mut self) {
        self.prop_coalesce_idx = None;
    }

    fn record_coalesced_prop(&mut self, idx: usize) {
        if self.prop_coalesce_idx != Some(idx) {
            self.record_snapshot();
            self.prop_coalesce_idx = Some(idx);
        }
    }

    pub fn active_color(&self) -> Rgba {
        if let Some(shape) = self.selected.and_then(|i| self.shapes.get(i))
            && let Some(c) = shape.color()
        {
            return c;
        }
        if self.tool == Tool::Marker {
            self.marker_color
        } else {
            self.color
        }
    }

    pub fn select_shape_index(&mut self, idx: Option<usize>) {
        self.selected = idx.filter(|&i| i < self.shapes.len());
        self.prop_coalesce_idx = None;
        if let Some(shape) = self.selected.and_then(|i| self.shapes.get(i)) {
            if let Some(c) = shape.color() {
                if matches!(shape, Shape::Marker { .. }) {
                    self.marker_color = c;
                } else {
                    self.color = c;
                }
            }
            if let Some(w) = shape.stroke_width() {
                self.width = w;
            }
            if let Some(sz) = shape.number_size() {
                self.number_size = sz;
            }
            if let Some(f) = shape.filled() {
                self.filled = f;
            }
            if let Some(b) = shape.blur_kind() {
                self.blur = b;
            }
        }
    }

    pub fn select_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.prop_coalesce_idx = None;
        if tool != Tool::Select {
            self.selected = None;
        }
        if tool.is_shape() {
            self.shape_tool = tool;
        }
    }

    pub fn select_shape(&mut self, tool: Tool) {
        if tool.is_shape() {
            self.shape_tool = tool;
            self.tool = tool;
            self.selected = None;
            self.prop_coalesce_idx = None;
        }
    }

    pub fn select_blur(&mut self, kind: BlurKind) {
        self.blur = kind;
        if let Some(idx) = self.selected
            && self
                .shapes
                .get(idx)
                .is_some_and(|s| matches!(s, Shape::Blur { .. }))
        {
            self.record_coalesced_prop(idx);
            if let Some(s) = self.shapes.get_mut(idx) {
                s.set_blur_kind(kind);
            }
            return;
        }
        self.tool = Tool::Blur;
        self.selected = None;
    }

    pub fn apply_color(&mut self, color: Rgba) {
        if let Some(idx) = self.selected
            && idx < self.shapes.len()
        {
            let is_marker = matches!(self.shapes[idx], Shape::Marker { .. });
            if is_marker {
                self.marker_color = color;
            } else {
                self.color = color;
            }
            self.record_coalesced_prop(idx);
            self.shapes[idx].set_color(color);
        } else if self.tool == Tool::Marker {
            self.marker_color = color;
        } else {
            self.color = color;
        }
    }

    pub fn set_next_number(&mut self, n: u32) {
        self.next_number = n.clamp(1, 999);
    }

    pub fn apply_number(&mut self, n: u32) {
        let clamped = n.clamp(1, 999);
        if let Some(idx) = self.selected
            && idx < self.shapes.len()
            && matches!(self.shapes[idx], Shape::Number { .. })
        {
            self.record_coalesced_prop(idx);
            self.shapes[idx].set_number_value(clamped);
        } else {
            self.next_number = clamped;
        }
    }

    pub fn apply_number_size(&mut self, size: f32) {
        let clamped = size.clamp(NUMBER_MIN_SIZE, NUMBER_MAX_SIZE);
        self.number_size = clamped;
        if let Some(idx) = self.selected
            && idx < self.shapes.len()
            && matches!(self.shapes[idx], Shape::Number { .. })
        {
            self.record_coalesced_prop(idx);
            self.shapes[idx].set_number_size(clamped);
        }
    }

    pub fn reset_selected_angle(&mut self) {
        if let Some(idx) = self.selected
            && idx < self.shapes.len()
            && self.shapes[idx].angle().is_some_and(|a| a.abs() > 1e-4)
        {
            self.record_snapshot();
            self.shapes[idx].set_angle(0.0);
        }
    }

    pub fn apply_filled(&mut self, filled: bool) {
        self.filled = filled;
        if let Some(idx) = self.selected
            && idx < self.shapes.len()
            && self.shapes[idx].filled().is_some()
        {
            self.record_coalesced_prop(idx);
            self.shapes[idx].set_filled(filled);
        }
    }

    pub fn text_size(&self) -> f32 {
        (self.width * 5.0).clamp(8.0, 400.0)
    }

    #[cfg(test)]
    pub fn begin_text(&mut self, at: (i32, i32)) {
        self.editing_text_index = None;
        self.selected = None;
        self.text_anchor_y = None;
        self.text_at = Some(at);
        self.text.clear();
    }

    /// Start a new text annotation whose left-middle point is aligned with `click`.
    pub fn begin_text_centered(&mut self, click: (i32, i32), text_layout: TextLayout<'_>) {
        self.editing_text_index = None;
        self.selected = None;
        self.text_anchor_y = Some(click.1);
        self.text_at = Some(text_layout.left_middle_origin(click, self.text_size()));
        self.text.clear();
    }

    /// Keep a new text annotation vertically centered on its click point if font size changes.
    pub fn sync_text_origin(&mut self, text_layout: TextLayout<'_>) {
        let size = self.text_size();
        if let (Some(at), Some(anchor_y)) = (&mut self.text_at, self.text_anchor_y) {
            at.1 = text_layout.left_middle_origin((at.0, anchor_y), size).1;
        }
    }

    /// Move the currently open live text box by `(dx, dy)` in canvas pixels.
    pub fn translate_active_text(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        if let Some(at) = &mut self.text_at {
            at.0 = at.0.saturating_add(dx);
            at.1 = at.1.saturating_add(dy);
        }
        if let Some(anchor_y) = &mut self.text_anchor_y {
            *anchor_y = anchor_y.saturating_add(dy);
        }
    }

    /// Vertical center of the active text input in canvas pixels.
    pub fn text_vertical_center(&self, text_layout: TextLayout<'_>) -> Option<i32> {
        self.text_anchor_y.or_else(|| {
            let at = self.text_at?;
            let half = (text_layout.line_height(self.text_size()) * 0.5).round() as i32;
            Some(at.1 + half)
        })
    }

    /// Re-open an existing `Shape::Text` in-place for editing.
    pub fn begin_edit_existing_text(&mut self, idx: usize) {
        if let Some(Shape::Text {
            at,
            text,
            color,
            size,
        }) = self.shapes.get(idx).cloned()
        {
            self.color = color;
            self.width = (size / 5.0).clamp(1.6, 48.0);
            self.text = text;
            self.text_anchor_y = None;
            self.text_at = Some(at);
            self.editing_text_index = Some(idx);
            self.selected = None;
        }
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = width;
        if let Some(idx) = self.selected
            && idx < self.shapes.len()
        {
            self.record_coalesced_prop(idx);
            self.shapes[idx].set_stroke_width(width);
        }
        if let Some(shape) = &mut self.draft {
            match shape {
                Shape::Arrow { width: w, .. }
                | Shape::Line { width: w, .. }
                | Shape::Rect { width: w, .. }
                | Shape::Ellipse { width: w, .. }
                | Shape::Triangle { width: w, .. }
                | Shape::Pen { width: w, .. } => *w = width,
                Shape::Marker { .. }
                | Shape::Text { .. }
                | Shape::Number { .. }
                | Shape::Blur { .. } => {}
            }
        }
    }

    pub fn delete_selected(&mut self) -> bool {
        let Some(idx) = self.selected else {
            return false;
        };
        if idx >= self.shapes.len() {
            self.selected = None;
            return false;
        }
        self.record_snapshot();
        let removed = self.shapes.remove(idx);
        self.selected = None;
        if matches!(removed, Shape::Number { .. }) {
            self.recompute_next_number();
        }
        true
    }

    pub fn duplicate_selected_in(&mut self, canvas: Option<Region>) -> bool {
        let Some(idx) = self.selected else {
            return false;
        };
        let Some(mut copy) = self.shapes.get(idx).cloned() else {
            return false;
        };
        self.record_snapshot();
        translate_shape_fitted(&mut copy, 16, 16, canvas);
        if let Shape::Number { n, .. } = &mut copy {
            *n = self.next_number;
            self.next_number = self.next_number.saturating_add(1);
        }
        self.shapes.push(copy);
        self.selected = Some(self.shapes.len() - 1);
        true
    }

    pub fn has_copied_shape(&self) -> bool {
        self.copied_shape.is_some()
    }

    pub fn clear_copied_shape(&mut self) {
        self.copied_shape = None;
        self.paste_count = 0;
    }

    pub fn translate_copied_shape(&mut self, dx: i32, dy: i32) {
        if let Some(shape) = &mut self.copied_shape {
            translate_shape(shape, dx, dy);
        }
    }

    pub fn copy_selected(&mut self) -> bool {
        let Some(idx) = self.selected else {
            return false;
        };
        let Some(shape) = self.shapes.get(idx).cloned() else {
            return false;
        };
        self.copied_shape = Some(shape);
        self.paste_count = 0;
        true
    }

    #[cfg(test)]
    pub fn paste_copied(&mut self) -> bool {
        self.paste_copied_in(None)
    }

    pub fn paste_copied_in(&mut self, canvas: Option<Region>) -> bool {
        let Some(mut copy) = self.copied_shape.clone() else {
            return false;
        };
        self.record_snapshot();
        self.paste_count = self.paste_count.saturating_add(1);
        let offset = self.paste_count.saturating_mul(16);
        translate_shape_fitted(&mut copy, offset, offset, canvas);
        if let Shape::Number { n, .. } = &mut copy {
            *n = self.next_number;
            self.next_number = self.next_number.saturating_add(1);
        }
        self.shapes.push(copy);
        let new_idx = self.shapes.len() - 1;
        self.tool = Tool::Select;
        self.select_shape_index(Some(new_idx));
        true
    }

    pub fn bring_selected_to_front(&mut self) -> bool {
        let Some(idx) = self.selected else {
            return false;
        };
        if idx + 1 >= self.shapes.len() {
            return false;
        }
        self.record_snapshot();
        let item = self.shapes.remove(idx);
        self.shapes.push(item);
        self.selected = Some(self.shapes.len() - 1);
        true
    }

    pub fn clear_all(&mut self) {
        if self.shapes.is_empty() {
            return;
        }
        self.record_snapshot();
        self.shapes.clear();
        self.selected = None;
        self.next_number = 1;
    }

    fn recompute_next_number(&mut self) {
        self.next_number = self
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Number { n, .. } => Some(*n),
                _ => None,
            })
            .max()
            .map(|n| n + 1)
            .unwrap_or(1);
    }

    pub fn undo(&mut self) {
        self.prop_coalesce_idx = None;
        if let Some(prev) = self.undo_stack.pop() {
            let cur = self.current_snapshot();
            self.redo_stack.push(cur);
            self.shapes = prev.shapes;
            self.next_number = prev.next_number;
            self.selected = prev.selected.filter(|&i| i < self.shapes.len());
        }
    }

    pub fn redo(&mut self) {
        self.prop_coalesce_idx = None;
        if let Some(next) = self.redo_stack.pop() {
            let cur = self.current_snapshot();
            if self.undo_stack.len() >= HISTORY_LIMIT {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(cur);
            self.shapes = next.shapes;
            self.next_number = next.next_number;
            self.selected = next.selected.filter(|&i| i < self.shapes.len());
        }
    }

    pub fn push(&mut self, shape: Shape) {
        self.record_snapshot();
        self.shapes.push(shape);
    }

    pub fn cancel_draft(&mut self) {
        self.draft = None;
    }

    pub fn begin(&mut self, at: (i32, i32)) {
        static STROKE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.stroke_id = STROKE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if !self.tool.is_drag() {
            return;
        }
        self.selected = None;
        let color = self.color;
        let marker_color = self.marker_color;
        let width = self.width;
        let filled = self.filled;
        self.draft = Some(match self.tool {
            Tool::Arrow => Shape::Arrow {
                a: at,
                b: at,
                color,
                width,
            },
            Tool::Line => Shape::Line {
                a: at,
                b: at,
                color,
                width,
            },
            Tool::Rect => Shape::Rect {
                a: at,
                b: at,
                color,
                width,
                filled,
                angle: 0.0,
            },
            Tool::Ellipse => Shape::Ellipse {
                a: at,
                b: at,
                color,
                width,
                filled,
                angle: 0.0,
            },
            Tool::Triangle => Shape::Triangle {
                a: at,
                b: at,
                color,
                width,
                filled,
                angle: 0.0,
            },
            Tool::Pen => Shape::Pen {
                points: vec![at],
                color,
                width,
            },
            Tool::Marker => Shape::Marker {
                points: vec![at],
                color: Rgba {
                    a: MARKER_ALPHA,
                    ..marker_color
                },
                width: MARKER_WIDTH,
            },
            Tool::Blur => Shape::Blur {
                a: at,
                b: at,
                kind: self.blur,
            },
            Tool::Select | Tool::Text | Tool::Number => unreachable!(),
        });
    }

    #[cfg(test)]
    pub fn extend(&mut self, at: (i32, i32)) {
        self.extend_with_shift(at, false);
    }

    pub fn extend_with_shift(&mut self, at: (i32, i32), shift: bool) {
        match &mut self.draft {
            Some(Shape::Arrow { a, b, .. } | Shape::Line { a, b, .. }) => {
                *b = if shift { snap_angle_45(*a, at) } else { at };
            }
            Some(
                Shape::Rect { a, b, .. }
                | Shape::Ellipse { a, b, .. }
                | Shape::Triangle { a, b, .. },
            ) => {
                *b = if shift { snap_square(*a, at) } else { at };
            }
            Some(Shape::Blur { b, .. }) => *b = at,
            Some(Shape::Pen { points, .. } | Shape::Marker { points, .. }) => {
                if shift && !points.is_empty() {
                    let snapped = snap_angle_45(points[0], at);
                    if points.len() <= 2 {
                        if points.len() == 1 {
                            if snapped != points[0] {
                                points.push(snapped);
                            }
                        } else {
                            points[1] = snapped;
                        }
                        return;
                    }
                }
                if let Some(last) = points.last().copied() {
                    let target = if shift { snap_angle_45(last, at) } else { at };
                    let dx = target.0 - last.0;
                    let dy = target.1 - last.1;
                    if dx * dx + dy * dy >= PEN_MIN_DIST2 {
                        points.push(target);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn commit(&mut self) -> bool {
        let Some(shape) = self.draft.take() else {
            return false;
        };
        let auto_select = matches!(
            shape,
            Shape::Rect { .. }
                | Shape::Ellipse { .. }
                | Shape::Triangle { .. }
                | Shape::Arrow { .. }
                | Shape::Line { .. }
        );
        let keep = match &shape {
            Shape::Arrow { a, b, .. } | Shape::Line { a, b, .. } => a != b,
            Shape::Rect { a, b, .. }
            | Shape::Ellipse { a, b, .. }
            | Shape::Triangle { a, b, .. }
            | Shape::Blur { a, b, .. } => {
                let r = norm_rect(*a, *b);
                r.width >= 2 && r.height >= 2
            }
            Shape::Pen { points, .. } | Shape::Marker { points, .. } => points.len() >= 2,
            _ => true,
        };
        if keep {
            self.push(shape);
            if auto_select {
                self.selected = Some(self.shapes.len() - 1);
            }
        }
        keep
    }

    pub fn place_number(&mut self, at: (i32, i32)) {
        let n = self.next_number;
        self.push(Shape::Number {
            at,
            n,
            color: self.color,
            size: self.number_size,
        });
        self.next_number = self.next_number.saturating_add(1);
    }

    pub fn commit_text(&mut self) {
        self.text_anchor_y = None;
        let Some(at) = self.text_at.take() else {
            return;
        };
        let editing_idx = self.editing_text_index.take();
        let text = std::mem::take(&mut self.text);
        let text = text.trim().to_owned();
        if let Some(idx) = editing_idx {
            if idx < self.shapes.len() {
                if text.is_empty() {
                    self.record_snapshot();
                    self.shapes.remove(idx);
                    self.selected = None;
                } else {
                    let next_shape = Shape::Text {
                        at,
                        text,
                        color: self.color,
                        size: self.text_size(),
                    };
                    if self.shapes[idx] != next_shape {
                        self.record_snapshot();
                        self.shapes[idx] = next_shape;
                    }
                    self.selected = Some(idx);
                }
            }
            return;
        }
        if text.is_empty() {
            return;
        }
        self.push(Shape::Text {
            at,
            text,
            color: self.color,
            size: self.text_size(),
        });
        self.selected = Some(self.shapes.len() - 1);
    }
}

/// Lay out annotations with the viewport's actual font and scale, not export metrics.
#[derive(Clone, Copy)]
pub struct TextLayout<'a> {
    pub ctx: &'a egui::Context,
    pub px_to_ui: f32,
}

impl TextLayout<'_> {
    pub fn galley(self, text: &str, size: f32) -> Arc<egui::Galley> {
        self.ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional((size * self.px_to_ui).max(1.0)),
                egui::Color32::PLACEHOLDER,
            )
        })
    }

    /// Single-line height of a text annotation in canvas pixels.
    pub fn line_height(self, size: f32) -> f32 {
        let font = egui::FontId::proportional((size * self.px_to_ui).max(1.0));
        let height_ui = self.ctx.fonts_mut(|fonts| fonts.row_height(&font));
        height_ui / self.px_to_ui.max(1e-6)
    }

    /// Convert a click point (left-middle anchor) to the top-left origin stored in `Shape::Text`.
    pub fn left_middle_origin(self, click: (i32, i32), size: f32) -> (i32, i32) {
        (click.0, click.1 - (self.line_height(size) * 0.5).round() as i32)
    }

    /// The same layout used for painting, converted back to canvas pixels.
    pub fn bounds(self, shape: &Shape) -> Option<Region> {
        let Shape::Text { at, text, size, .. } = shape else {
            return None;
        };
        let galley = self.galley(text, *size);
        let rect = galley.rect.union(galley.mesh_bounds);
        let pad = 4;
        let left = (rect.min.x / self.px_to_ui).floor() as i32 - pad;
        let top = (rect.min.y / self.px_to_ui).floor() as i32 - pad;
        let right = (rect.max.x / self.px_to_ui).ceil() as i32 + pad;
        let bottom = (rect.max.y / self.px_to_ui).ceil() as i32 + pad;
        Some(Region {
            x: at.0 + left,
            y: at.1 + top,
            width: (right - left).max(12) as u32,
            height: (bottom - top).max(12) as u32,
        })
    }
}

pub fn hit_text(shapes: &[Shape], p: (i32, i32), text_layout: TextLayout<'_>) -> Option<usize> {
    shapes.iter().enumerate().rev().find_map(|(index, shape)| {
        let b = text_layout.bounds(shape)?;
        (p.0 >= b.x && p.0 < b.x + b.width as i32 && p.1 >= b.y && p.1 < b.y + b.height as i32)
            .then_some(index)
    })
}

/// Compute tight bounding box of any shape in pixel coordinates.
pub fn shape_bounds(shape: &Shape, text_layout: TextLayout<'_>) -> Option<Region> {
    match shape {
        Shape::Arrow { a, b, .. }
        | Shape::Line { a, b, .. }
        | Shape::Rect { a, b, .. }
        | Shape::Ellipse { a, b, .. }
        | Shape::Triangle { a, b, .. }
        | Shape::Blur { a, b, .. } => Some(norm_rect(*a, *b)),
        Shape::Pen { points, .. } | Shape::Marker { points, .. } => {
            let first = *points.first()?;
            let (mut min_x, mut min_y) = first;
            let (mut max_x, mut max_y) = first;
            for &(x, y) in points {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            Some(Region {
                x: min_x,
                y: min_y,
                width: (max_x - min_x).max(4) as u32,
                height: (max_y - min_y).max(4) as u32,
            })
        }
        Shape::Text { .. } => text_layout.bounds(shape),
        Shape::Number { at, size, .. } => {
            let r = (*size * 0.5).ceil().max(1.0) as i32 + 1;
            Some(Region {
                x: at.0 - r,
                y: at.1 - r,
                width: (r * 2) as u32,
                height: (r * 2) as u32,
            })
        }
    }
}

pub fn rect_eight_handles(r: Region) -> Vec<(ShapeHandle, (i32, i32))> {
    let l = r.x;
    let t = r.y;
    let rr = r.x + r.width as i32;
    let b = r.y + r.height as i32;
    let mx = r.x + r.width as i32 / 2;
    let my = r.y + r.height as i32 / 2;
    vec![
        (ShapeHandle::TopLeft, (l, t)),
        (ShapeHandle::Top, (mx, t)),
        (ShapeHandle::TopRight, (rr, t)),
        (ShapeHandle::Right, (rr, my)),
        (ShapeHandle::BottomRight, (rr, b)),
        (ShapeHandle::Bottom, (mx, b)),
        (ShapeHandle::BottomLeft, (l, b)),
        (ShapeHandle::Left, (l, my)),
    ]
}

/// Distance in image pixels above top-center handle where the Word-style Rotate handle sits.
pub fn rotate_stem_px(px_to_ui: f32) -> f32 {
    (26.0 / px_to_ui.max(0.05)).clamp(12.0, 220.0)
}

fn rotated_shape_handles(
    r: Region,
    angle: f32,
    px_to_ui: f32,
) -> Vec<(ShapeHandle, (i32, i32))> {
    let l = r.x as f32;
    let t = r.y as f32;
    let rr = (r.x + r.width as i32) as f32;
    let b = (r.y + r.height as i32) as f32;
    let cx = (l + rr) * 0.5;
    let cy = (t + b) * 0.5;
    let c = (cx, cy);
    let stem = rotate_stem_px(px_to_ui);
    vec![
        (ShapeHandle::Rotate, rotate_pt_i32((cx, t - stem), c, angle)),
        (ShapeHandle::TopLeft, rotate_pt_i32((l, t), c, angle)),
        (ShapeHandle::Top, rotate_pt_i32((cx, t), c, angle)),
        (ShapeHandle::TopRight, rotate_pt_i32((rr, t), c, angle)),
        (ShapeHandle::Right, rotate_pt_i32((rr, cy), c, angle)),
        (ShapeHandle::BottomRight, rotate_pt_i32((rr, b), c, angle)),
        (ShapeHandle::Bottom, rotate_pt_i32((cx, b), c, angle)),
        (ShapeHandle::BottomLeft, rotate_pt_i32((l, b), c, angle)),
        (ShapeHandle::Left, rotate_pt_i32((l, cy), c, angle)),
    ]
}

/// Interactive handles for a selected shape.
pub fn shape_handles(shape: &Shape, text_layout: TextLayout<'_>) -> Vec<(ShapeHandle, (i32, i32))> {
    match shape {
        Shape::Arrow { a, b, .. } | Shape::Line { a, b, .. } => {
            vec![(ShapeHandle::Start, *a), (ShapeHandle::End, *b)]
        }
        Shape::Rect { a, b, angle, .. }
        | Shape::Ellipse { a, b, angle, .. }
        | Shape::Triangle { a, b, angle, .. } => {
            rotated_shape_handles(norm_rect(*a, *b), *angle, text_layout.px_to_ui)
        }
        Shape::Blur { .. } | Shape::Pen { .. } | Shape::Marker { .. } => {
            shape_bounds(shape, text_layout)
                .map(rect_eight_handles)
                .unwrap_or_default()
        }
        Shape::Text { .. } => {
            let Some(r) = text_layout.bounds(shape) else {
                return Vec::new();
            };
            let l = r.x;
            let t = r.y;
            let rr = r.x + r.width as i32;
            let b = r.y + r.height as i32;
            vec![
                (ShapeHandle::TopLeft, (l, t)),
                (ShapeHandle::TopRight, (rr, t)),
                (ShapeHandle::BottomRight, (rr, b)),
                (ShapeHandle::BottomLeft, (l, b)),
            ]
        }
        Shape::Number { .. } => {
            let Some(r) = shape_bounds(shape, text_layout) else {
                return Vec::new();
            };
            let l = r.x;
            let t = r.y;
            let rr = r.x + r.width as i32;
            let b = r.y + r.height as i32;
            vec![
                (ShapeHandle::TopLeft, (l, t)),
                (ShapeHandle::TopRight, (rr, t)),
                (ShapeHandle::BottomRight, (rr, b)),
                (ShapeHandle::BottomLeft, (l, b)),
            ]
        }
    }
}

pub fn hit_shape_handle(
    shape: &Shape,
    p: (i32, i32),
    radius: i32,
    text_layout: TextLayout<'_>,
) -> Option<ShapeHandle> {
    let base_r = radius.max(4);
    let rot_r = ((base_r as f32 * 1.45).ceil() as i32).max(base_r + 3);
    shape_handles(shape, text_layout)
        .into_iter()
        .find(|(h, (hx, hy))| {
            let r = if *h == ShapeHandle::Rotate {
                rot_r
            } else {
                base_r
            };
            let dx = i64::from(p.0 - *hx);
            let dy = i64::from(p.1 - *hy);
            dx * dx + dy * dy <= i64::from(r) * i64::from(r)
        })
        .map(|(h, _)| h)
}

fn dist_to_segment_f32(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let vx = b.0 - a.0;
    let vy = b.1 - a.1;
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-4 {
        return (p.0 - a.0).hypot(p.1 - a.1);
    }
    let t = (((p.0 - a.0) * vx + (p.1 - a.1) * vy) / len2).clamp(0.0, 1.0);
    let proj_x = a.0 + t * vx;
    let proj_y = a.1 + t * vy;
    (p.0 - proj_x).hypot(p.1 - proj_y)
}

fn dist_to_segment(p: (i32, i32), a: (i32, i32), b: (i32, i32)) -> f32 {
    dist_to_segment_f32(
        (p.0 as f32, p.1 as f32),
        (a.0 as f32, a.1 as f32),
        (b.0 as f32, b.1 as f32),
    )
}

fn point_in_triangle_f32(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let edge = |p0: (f32, f32), p1: (f32, f32), q: (f32, f32)| -> f32 {
        (q.0 - p0.0) * (p1.1 - p0.1) - (q.1 - p0.1) * (p1.0 - p0.0)
    };
    let w0 = edge(b, c, p);
    let w1 = edge(c, a, p);
    let w2 = edge(a, b, p);
    (w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0) || (w0 <= 0.0 && w1 <= 0.0 && w2 <= 0.0)
}

/// Hit-test shapes from top to bottom. `tolerance` is in image/canvas pixels.
pub fn hit_shape(
    shapes: &[Shape],
    p: (i32, i32),
    tolerance: f32,
    text_layout: TextLayout<'_>,
) -> Option<usize> {
    let tol = tolerance.max(4.0);
    let pf = (p.0 as f32, p.1 as f32);
    shapes.iter().enumerate().rev().find_map(|(idx, shape)| {
        let hit = match shape {
            Shape::Line { a, b, width, .. } => dist_to_segment(p, *a, *b) <= *width * 0.5 + tol,
            Shape::Arrow { a, b, width, .. } => {
                let on_shaft = dist_to_segment(p, *a, *b) <= *width * 0.5 + tol;
                let on_head = arrow_geometry_f32(
                    (a.0 as f32, a.1 as f32),
                    (b.0 as f32, b.1 as f32),
                    *width,
                )
                .is_some_and(|g| point_in_triangle_f32(pf, g.tip, g.wing_left, g.wing_right));
                on_shaft || on_head
            }
            Shape::Rect {
                a,
                b,
                width,
                filled,
                angle,
                ..
            } => {
                let r = norm_rect(*a, *b);
                let l = r.x as f32;
                let t = r.y as f32;
                let rr = (r.x + r.width as i32) as f32;
                let bb = (r.y + r.height as i32) as f32;
                let c = ((l + rr) * 0.5, (t + bb) * 0.5);
                let lp = rotate_pt(pf, c, -*angle);
                if *filled {
                    lp.0 >= l && lp.0 <= rr && lp.1 >= t && lp.1 <= bb
                } else {
                    let band = *width * 0.5 + tol;
                    dist_to_segment_f32(lp, (l, t), (rr, t)) <= band
                        || dist_to_segment_f32(lp, (rr, t), (rr, bb)) <= band
                        || dist_to_segment_f32(lp, (rr, bb), (l, bb)) <= band
                        || dist_to_segment_f32(lp, (l, bb), (l, t)) <= band
                }
            }
            Shape::Ellipse {
                a,
                b,
                width,
                filled,
                angle,
                ..
            } => {
                let r = norm_rect(*a, *b);
                let rx = (r.width as f32 * 0.5).max(1.0);
                let ry = (r.height as f32 * 0.5).max(1.0);
                let cx = r.x as f32 + rx;
                let cy = r.y as f32 + ry;
                let lp = rotate_pt(pf, (cx, cy), -*angle);
                let nx = (lp.0 - cx) / rx;
                let ny = (lp.1 - cy) / ry;
                let dist_norm = (nx * nx + ny * ny).sqrt();
                if *filled {
                    dist_norm <= 1.0 + tol / rx.min(ry)
                } else {
                    (dist_norm - 1.0).abs() * rx.min(ry) <= *width * 0.5 + tol
                }
            }
            Shape::Triangle {
                a,
                b,
                width,
                filled,
                angle,
                ..
            } => {
                let pts = triangle_points_f32(*a, *b, *angle);
                let band = *width * 0.5 + tol;
                let on_edge = dist_to_segment_f32(pf, pts[0], pts[1]) <= band
                    || dist_to_segment_f32(pf, pts[1], pts[2]) <= band
                    || dist_to_segment_f32(pf, pts[2], pts[0]) <= band;
                on_edge || (*filled && point_in_triangle_f32(pf, pts[0], pts[1], pts[2]))
            }
            Shape::Pen { points, width, .. } | Shape::Marker { points, width, .. } => {
                let band = *width * 0.5 + tol;
                if points.len() == 1 {
                    dist_to_segment(p, points[0], points[0]) <= band
                } else {
                    points
                        .windows(2)
                        .any(|pair| dist_to_segment(p, pair[0], pair[1]) <= band)
                }
            }
            Shape::Text { .. } => text_layout.bounds(shape).is_some_and(|b| {
                let pad = tol as i32;
                p.0 >= b.x - pad
                    && p.0 <= b.x + b.width as i32 + pad
                    && p.1 >= b.y - pad
                    && p.1 <= b.y + b.height as i32 + pad
            }),
            Shape::Number { at, size, .. } => {
                let dx = (p.0 - at.0) as f32;
                let dy = (p.1 - at.1) as f32;
                dx.hypot(dy) <= *size * 0.5 + 1.0 + tol
            }
            Shape::Blur { a, b, .. } => {
                let r = norm_rect(*a, *b);
                p.0 >= r.x
                    && p.0 <= r.x + r.width as i32
                    && p.1 >= r.y
                    && p.1 <= r.y + r.height as i32
            }
        };
        hit.then_some(idx)
    })
}

pub fn translate_shape(shape: &mut Shape, dx: i32, dy: i32) {
    match shape {
        Shape::Arrow { a, b, .. }
        | Shape::Line { a, b, .. }
        | Shape::Rect { a, b, .. }
        | Shape::Ellipse { a, b, .. }
        | Shape::Triangle { a, b, .. }
        | Shape::Blur { a, b, .. } => {
            a.0 += dx;
            a.1 += dy;
            b.0 += dx;
            b.1 += dy;
        }
        Shape::Pen { points, .. } | Shape::Marker { points, .. } => {
            for pt in points {
                pt.0 += dx;
                pt.1 += dy;
            }
        }
        Shape::Text { at, .. } | Shape::Number { at, .. } => {
            at.0 += dx;
            at.1 += dy;
        }
    }
}

fn shape_approx_bounds(shape: &Shape) -> Option<Region> {
    let aabb_pts = |pts: &[(f32, f32)]| -> Option<Region> {
        let first = *pts.first()?;
        let (mut min_x, mut min_y) = first;
        let (mut max_x, mut max_y) = first;
        for &(x, y) in pts.iter().skip(1) {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let x0 = min_x.floor() as i32;
        let y0 = min_y.floor() as i32;
        let x1 = max_x.ceil() as i32;
        let y1 = max_y.ceil() as i32;
        Some(Region {
            x: x0,
            y: y0,
            width: (x1 - x0).max(1) as u32,
            height: (y1 - y0).max(1) as u32,
        })
    };
    match shape {
        Shape::Arrow { a, b, .. } | Shape::Line { a, b, .. } | Shape::Blur { a, b, .. } => {
            Some(norm_rect(*a, *b))
        }
        Shape::Rect { a, b, angle, .. } | Shape::Ellipse { a, b, angle, .. } => {
            if angle.abs() < 1e-4 {
                Some(norm_rect(*a, *b))
            } else {
                aabb_pts(&rect_corners_f32(*a, *b, *angle))
            }
        }
        Shape::Triangle { a, b, angle, .. } => {
            if angle.abs() < 1e-4 {
                Some(norm_rect(*a, *b))
            } else {
                aabb_pts(&triangle_points_f32(*a, *b, *angle))
            }
        }
        Shape::Pen { points, .. } | Shape::Marker { points, .. } => {
            let first = *points.first()?;
            let (mut min_x, mut min_y) = first;
            let (mut max_x, mut max_y) = first;
            for &(x, y) in points.iter().skip(1) {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            Some(Region {
                x: min_x,
                y: min_y,
                width: (max_x - min_x).max(4) as u32,
                height: (max_y - min_y).max(4) as u32,
            })
        }
        Shape::Text { at, text, size, .. } => {
            let lines = text.lines().count().max(1);
            let max_chars = text.lines().map(|l| l.chars().count()).max().unwrap_or(1).max(1);
            let width = (max_chars as f32 * *size * 0.58).ceil().max(*size) as u32;
            let height = (lines as f32 * *size * 1.25).ceil().max(*size) as u32;
            Some(Region {
                x: at.0,
                y: at.1,
                width,
                height,
            })
        }
        Shape::Number { at, size, .. } => {
            let r = (*size * 0.5).ceil().max(1.0) as i32 + 1;
            Some(Region {
                x: at.0 - r,
                y: at.1 - r,
                width: (r * 2) as u32,
                height: (r * 2) as u32,
            })
        }
    }
}

fn fit_axis_into_bounds(
    origin: i32,
    size: u32,
    delta: i32,
    min_bound: i32,
    bound_size: u32,
) -> i32 {
    let desired = origin.saturating_add(delta);
    let shape_len = size as i32;
    let canvas_len = bound_size as i32;
    if shape_len <= canvas_len {
        let avail = canvas_len - shape_len;
        let max_pos = min_bound + avail;
        let target = if desired < min_bound {
            min_bound
        } else if desired > max_pos {
            min_bound + (desired - min_bound).rem_euclid(avail + 1)
        } else {
            desired
        };
        target - origin
    } else {
        let min_pos = min_bound + canvas_len - shape_len;
        let max_pos = min_bound;
        desired.clamp(min_pos, max_pos) - origin
    }
}

fn translate_shape_fitted(shape: &mut Shape, dx: i32, dy: i32, canvas: Option<Region>) {
    let (actual_dx, actual_dy) = match (canvas.filter(|c| c.width > 0 && c.height > 0), shape_approx_bounds(shape)) {
        (Some(bounds), Some(sb)) => (
            fit_axis_into_bounds(sb.x, sb.width, dx, bounds.x, bounds.width),
            fit_axis_into_bounds(sb.y, sb.height, dy, bounds.y, bounds.height),
        ),
        _ => (dx, dy),
    };
    translate_shape(shape, actual_dx, actual_dy);
}

fn resize_region_by_handle(
    r: Region,
    handle: ShapeHandle,
    dx: i32,
    dy: i32,
) -> ((i32, i32), (i32, i32)) {
    let mut l = r.x;
    let mut rr = r.x + r.width as i32;
    let mut t = r.y;
    let mut b = r.y + r.height as i32;
    match handle {
        ShapeHandle::TopLeft => {
            l += dx;
            t += dy;
        }
        ShapeHandle::Top => t += dy,
        ShapeHandle::TopRight => {
            rr += dx;
            t += dy;
        }
        ShapeHandle::Right => rr += dx,
        ShapeHandle::BottomRight => {
            rr += dx;
            b += dy;
        }
        ShapeHandle::Bottom => b += dy,
        ShapeHandle::BottomLeft => {
            l += dx;
            b += dy;
        }
        ShapeHandle::Left => l += dx,
        ShapeHandle::Start | ShapeHandle::End | ShapeHandle::Rotate => {}
    }
    let min_x = l.min(rr);
    let max_x = l.max(rr).max(min_x + 4);
    let min_y = t.min(b);
    let max_y = t.max(b).max(min_y + 4);
    ((min_x, min_y), (max_x, max_y))
}

fn resize_rotated_region(
    r: Region,
    angle: f32,
    handle: ShapeHandle,
    dx: i32,
    dy: i32,
) -> ((i32, i32), (i32, i32)) {
    if angle.abs() < 1e-5 {
        return resize_region_by_handle(r, handle, dx, dy);
    }
    let (sin, cos) = (-angle).sin_cos();
    let ldx = dx as f32 * cos - dy as f32 * sin;
    let ldy = dx as f32 * sin + dy as f32 * cos;
    let old_l = r.x as f32;
    let old_rr = (r.x + r.width as i32) as f32;
    let old_t = r.y as f32;
    let old_b = (r.y + r.height as i32) as f32;
    let old_cx = (old_l + old_rr) * 0.5;
    let old_cy = (old_t + old_b) * 0.5;
    let (mut l, mut rr, mut t, mut b) = (old_l, old_rr, old_t, old_b);
    match handle {
        ShapeHandle::TopLeft => {
            l += ldx;
            t += ldy;
        }
        ShapeHandle::Top => t += ldy,
        ShapeHandle::TopRight => {
            rr += ldx;
            t += ldy;
        }
        ShapeHandle::Right => rr += ldx,
        ShapeHandle::BottomRight => {
            rr += ldx;
            b += ldy;
        }
        ShapeHandle::Bottom => b += ldy,
        ShapeHandle::BottomLeft => {
            l += ldx;
            b += ldy;
        }
        ShapeHandle::Left => l += ldx,
        ShapeHandle::Start | ShapeHandle::End | ShapeHandle::Rotate => {}
    }
    let new_min_x = l.min(rr);
    let new_max_x = l.max(rr).max(new_min_x + 4.0);
    let new_min_y = t.min(b);
    let new_max_y = t.max(b).max(new_min_y + 4.0);
    let new_w = new_max_x - new_min_x;
    let new_h = new_max_y - new_min_y;
    let shift_lx = (new_min_x + new_max_x) * 0.5 - old_cx;
    let shift_ly = (new_min_y + new_max_y) * 0.5 - old_cy;
    let (sin_f, cos_f) = angle.sin_cos();
    let new_cx = old_cx + shift_lx * cos_f - shift_ly * sin_f;
    let new_cy = old_cy + shift_lx * sin_f + shift_ly * cos_f;
    (
        (
            (new_cx - new_w * 0.5).round() as i32,
            (new_cy - new_h * 0.5).round() as i32,
        ),
        (
            (new_cx + new_w * 0.5).round() as i32,
            (new_cy + new_h * 0.5).round() as i32,
        ),
    )
}

/// Non-destructively derive a resized shape from `origin` and pointer delta.
pub fn resize_shape_from_origin(
    origin: &Shape,
    handle: ShapeHandle,
    start_mouse: (i32, i32),
    current_mouse: (i32, i32),
    text_layout: TextLayout<'_>,
) -> Shape {
    resize_shape_from_origin_opts(origin, handle, start_mouse, current_mouse, text_layout, false)
}

pub fn resize_shape_from_origin_opts(
    origin: &Shape,
    handle: ShapeHandle,
    start_mouse: (i32, i32),
    current_mouse: (i32, i32),
    text_layout: TextLayout<'_>,
    shift: bool,
) -> Shape {
    let dx = current_mouse.0 - start_mouse.0;
    let dy = current_mouse.1 - start_mouse.1;
    let mut out = origin.clone();
    match &mut out {
        Shape::Arrow { a, b, .. } | Shape::Line { a, b, .. } => match handle {
            ShapeHandle::Start => {
                let target = (a.0 + dx, a.1 + dy);
                *a = if shift { snap_angle_45(*b, target) } else { target };
            }
            ShapeHandle::End => {
                let target = (b.0 + dx, b.1 + dy);
                *b = if shift { snap_angle_45(*a, target) } else { target };
            }
            _ => {}
        },
        Shape::Rect { a, b, angle, .. }
        | Shape::Ellipse { a, b, angle, .. }
        | Shape::Triangle { a, b, angle, .. } => {
            let r = norm_rect(*a, *b);
            let (na, nb) = resize_rotated_region(r, *angle, handle, dx, dy);
            *a = na;
            *b = nb;
        }
        Shape::Blur { a, b, .. } => {
            let r = norm_rect(*a, *b);
            let (na, nb) = resize_region_by_handle(r, handle, dx, dy);
            *a = na;
            *b = nb;
        }
        Shape::Pen { points, .. } | Shape::Marker { points, .. } => {
            if let Some(orig_r) = shape_bounds(origin, text_layout) {
                let (na, nb) = resize_region_by_handle(orig_r, handle, dx, dy);
                let ow = (orig_r.width as f32).max(1.0);
                let oh = (orig_r.height as f32).max(1.0);
                let nw = (nb.0 - na.0) as f32;
                let nh = (nb.1 - na.1) as f32;
                for pt in points {
                    let tx = (pt.0 - orig_r.x) as f32 / ow;
                    let ty = (pt.1 - orig_r.y) as f32 / oh;
                    pt.0 = (na.0 as f32 + tx * nw).round() as i32;
                    pt.1 = (na.1 as f32 + ty * nh).round() as i32;
                }
            }
        }
        Shape::Text { at, size, .. } => {
            if let Some(orig_r) = text_layout.bounds(origin) {
                let (na, nb) = resize_region_by_handle(orig_r, handle, dx, dy);
                let oh = (orig_r.height as f32).max(8.0);
                let nh = (nb.1 - na.1).max(10) as f32;
                let ratio = (nh / oh).clamp(0.25, 6.0);
                *size = (*size * ratio).clamp(8.0, 320.0);
                if matches!(handle, ShapeHandle::TopLeft | ShapeHandle::BottomLeft) {
                    at.0 += na.0 - orig_r.x;
                }
                if matches!(handle, ShapeHandle::TopLeft | ShapeHandle::TopRight) {
                    at.1 += na.1 - orig_r.y;
                }
            }
        }
        Shape::Number { at, size, .. } => {
            let d_start = ((start_mouse.0 - at.0) as f32)
                .hypot((start_mouse.1 - at.1) as f32)
                .max(4.0);
            let d_cur = ((current_mouse.0 - at.0) as f32).hypot((current_mouse.1 - at.1) as f32);
            *size = (*size * (d_cur / d_start)).clamp(NUMBER_MIN_SIZE, NUMBER_MAX_SIZE);
        }
    }
    out
}

/// Crop top-down BGRA buffer to `crop` (clamped to `[0..width, 0..height]`).
pub fn crop_bgra(
    bgra: &[u8],
    width: u32,
    height: u32,
    crop: Region,
) -> Option<(Vec<u8>, [u32; 2])> {
    let x0 = crop.x.max(0) as u32;
    let y0 = crop.y.max(0) as u32;
    let x1 = (crop.x.saturating_add(crop.width as i32).max(0) as u32).min(width);
    let y1 = (crop.y.saturating_add(crop.height as i32).max(0) as u32).min(height);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let cw = (x1 - x0) as usize;
    let ch = (y1 - y0) as usize;
    let stride = width as usize * 4;
    let mut out = vec![0u8; cw * ch * 4];
    for row in 0..ch {
        let src = (y0 as usize + row) * stride + x0 as usize * 4;
        let dst = row * cw * 4;
        out[dst..dst + cw * 4].copy_from_slice(&bgra[src..src + cw * 4]);
    }
    Some((out, [cw as u32, ch as u32]))
}

#[derive(Clone, Copy, Debug)]
pub struct ArrowGeometry {
    pub tip: (f32, f32),
    pub wing_left: (f32, f32),
    pub wing_right: (f32, f32),
    pub shaft_end: Option<(f32, f32)>,
}

/// High-precision floating-point arrow geometry.
/// Shaft terminates cleanly inside the arrowhead base so it never protrudes past the sides or tip.
pub fn arrow_geometry_f32(a: (f32, f32), b: (f32, f32), width: f32) -> Option<ArrowGeometry> {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = dx.hypot(dy);
    if len < 0.5 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;
    let desired_head = (width * 3.8).max(11.0);
    let head_len = desired_head.min(len);
    let half_w = (head_len * 0.44).max(width * 1.1);
    let base_x = b.0 - ux * head_len;
    let base_y = b.1 - uy * head_len;
    let wing_left = (base_x + px * half_w, base_y + py * half_w);
    let wing_right = (base_x - px * half_w, base_y - py * half_w);
    let stop_back = head_len * 0.82;
    let shaft_end =
        (len > stop_back + width * 0.5).then_some((b.0 - ux * stop_back, b.1 - uy * stop_back));
    Some(ArrowGeometry {
        tip: b,
        wing_left,
        wing_right,
        shaft_end,
    })
}

pub fn box_blur(bgra: &mut [u8], width: usize, height: usize, radius: usize) {
    box_blur_into(bgra, width, height, radius, &mut Vec::new());
}

pub fn box_blur_into(
    bgra: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    tmp: &mut Vec<u8>,
) {
    if width == 0 || height == 0 || bgra.len() < width * height * 4 || radius == 0 {
        return;
    }
    let src = &*bgra;
    tmp.resize(src.len(), 0);
    let mut sums = [0u32; 4];

    for y in 0..height {
        let row = y * width * 4;
        let first_right = radius.min(width - 1);
        for (c, sum) in sums.iter_mut().enumerate() {
            *sum = (0..=first_right)
                .map(|x| u32::from(src[row + x * 4 + c]))
                .sum();
        }
        for x in 0..width {
            let left = x.saturating_sub(radius);
            let right = (x + radius + 1).min(width);
            let n = (right - left) as u32;
            for (c, sum) in sums.iter().enumerate() {
                tmp[row + x * 4 + c] = (sum / n) as u8;
            }
            let add = x + radius + 1;
            if add < width {
                for (c, sum) in sums.iter_mut().enumerate() {
                    *sum += u32::from(src[row + add * 4 + c]);
                }
            }
            let remove = x as isize - radius as isize;
            if remove >= 0 {
                let remove = remove as usize;
                for (c, sum) in sums.iter_mut().enumerate() {
                    *sum -= u32::from(src[row + remove * 4 + c]);
                }
            }
        }
    }

    for x in 0..width {
        let first_bottom = radius.min(height - 1);
        for (c, sum) in sums.iter_mut().enumerate() {
            *sum = (0..=first_bottom)
                .map(|y| u32::from(tmp[(y * width + x) * 4 + c]))
                .sum();
        }
        for y in 0..height {
            let top = y.saturating_sub(radius);
            let bottom = (y + radius + 1).min(height);
            let n = (bottom - top) as u32;
            let dst = (y * width + x) * 4;
            for (c, sum) in sums.iter().enumerate() {
                bgra[dst + c] = (sum / n) as u8;
            }
            let add = y + radius + 1;
            if add < height {
                for (c, sum) in sums.iter_mut().enumerate() {
                    *sum += u32::from(tmp[(add * width + x) * 4 + c]);
                }
            }
            let remove = y as isize - radius as isize;
            if remove >= 0 {
                let remove = remove as usize;
                for (c, sum) in sums.iter_mut().enumerate() {
                    *sum -= u32::from(tmp[(remove * width + x) * 4 + c]);
                }
            }
        }
    }
}

pub const BLUR_RADIUS: usize = 4;
pub const HEAVY_BLUR_RADIUS: usize = 10;
pub const MOSAIC_BLOCK: i32 = 12;

pub fn bake(bgra: &mut [u8], sel: Region, shapes: &[Shape]) {
    let _ = apply_shapes(
        bgra,
        sel.width as i32,
        sel.height as i32,
        (sel.x, sel.y),
        1,
        shapes,
        false,
    );
}

#[cfg_attr(not(test), allow(dead_code))]
pub struct BlurPatch {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[cfg(test)]
pub fn blur_patches(
    source: &[u8],
    width: i32,
    height: i32,
    origin: (i32, i32),
    scale: i32,
    shapes: &[Shape],
) -> Vec<BlurPatch> {
    if width <= 0 || height <= 0 || source.len() < width as usize * height as usize * 4 {
        return Vec::new();
    }
    let mut bgra = source.to_vec();
    apply_shapes(&mut bgra, width, height, origin, scale, shapes, true)
}

fn apply_shapes(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    origin: (i32, i32),
    scale: i32,
    shapes: &[Shape],
    capture_blurs: bool,
) -> Vec<BlurPatch> {
    if width <= 0 || height <= 0 || bgra.len() < width as usize * height as usize * 4 {
        return Vec::new();
    }
    let scale = scale.max(1);
    let map = |p: (i32, i32)| {
        (
            (p.0 - origin.0).div_euclid(scale),
            (p.1 - origin.1).div_euclid(scale),
        )
    };
    let thick = |w: f32| {
        if scale == 1 {
            w
        } else {
            (w / scale as f32).max(1.0)
        }
    };
    let font = ui_font();
    let mut patches = Vec::new();
    for shape in shapes {
        match shape {
            Shape::Line {
                a,
                b,
                color,
                width: w,
            } => {
                stroke_line(bgra, width, height, map(*a), map(*b), *color, thick(*w));
            }
            Shape::Arrow {
                a,
                b,
                color,
                width: w,
            } => {
                let a = map(*a);
                let b = map(*b);
                let stroke = thick(*w);
                let af = (a.0 as f32, a.1 as f32);
                let bf = (b.0 as f32, b.1 as f32);
                if let Some(g) = arrow_geometry_f32(af, bf, stroke) {
                    if let Some(shaft_end) = g.shaft_end {
                        stroke_line_f32(bgra, width, height, af, shaft_end, *color, stroke, false);
                    }
                    fill_triangle_f32_aa(
                        bgra,
                        width,
                        height,
                        g.tip,
                        g.wing_left,
                        g.wing_right,
                        *color,
                    );
                }
            }
            Shape::Rect {
                a,
                b,
                color,
                width: w,
                filled,
                angle,
            } => {
                let r = norm_rect(map(*a), map(*b));
                if angle.abs() < 1e-4 {
                    if *filled {
                        fill_rect(bgra, width, height, r, *color);
                    } else {
                        stroke_rect(bgra, width, height, r, *color, thick(*w));
                    }
                } else if *filled {
                    fill_rect_rotated(bgra, width, height, r, *angle, *color);
                } else {
                    stroke_rect_rotated(bgra, width, height, r, *angle, *color, thick(*w));
                }
            }
            Shape::Ellipse {
                a,
                b,
                color,
                width: w,
                filled,
                angle,
            } => {
                let r = norm_rect(map(*a), map(*b));
                if angle.abs() < 1e-4 {
                    if *filled {
                        fill_ellipse(bgra, width, height, r, *color);
                    } else {
                        stroke_ellipse(bgra, width, height, r, *color, thick(*w));
                    }
                } else if *filled {
                    fill_ellipse_rotated(bgra, width, height, r, *angle, *color);
                } else {
                    stroke_ellipse_rotated(bgra, width, height, r, *angle, *color, thick(*w));
                }
            }
            Shape::Triangle {
                a,
                b,
                color,
                width: w,
                filled,
                angle,
            } => {
                let pts = triangle_points_f32(map(*a), map(*b), *angle);
                if *filled {
                    fill_triangle_f32_aa(bgra, width, height, pts[0], pts[1], pts[2], *color);
                } else {
                    let stroke = thick(*w);
                    stroke_line_f32(bgra, width, height, pts[0], pts[1], *color, stroke, true);
                    stroke_line_f32(bgra, width, height, pts[1], pts[2], *color, stroke, true);
                    stroke_line_f32(bgra, width, height, pts[2], pts[0], *color, stroke, true);
                }
            }
            Shape::Pen {
                points,
                color,
                width: w,
            } => {
                let pts: Vec<_> = points.iter().copied().map(map).collect();
                let stroke = thick(*w);
                for pair in pts.windows(2) {
                    stroke_line(bgra, width, height, pair[0], pair[1], *color, stroke);
                }
            }
            Shape::Marker {
                points,
                color,
                width: w,
            } => {
                let pts: Vec<_> = points.iter().copied().map(map).collect();
                stroke_marker(bgra, width, height, &pts, *color, thick(*w));
            }
            Shape::Text {
                at,
                text,
                color,
                size,
            } => {
                if let Some(ref font) = font {
                    let size = if scale == 1 {
                        *size
                    } else {
                        (*size / scale as f32).max(6.0)
                    };
                    bake_text(bgra, width, height, map(*at), text, *color, size, font);
                }
            }
            Shape::Number { at, n, color, size } => {
                let c = map(*at);
                let radius = if scale == 1 {
                    (*size * 0.5).max(2.0)
                } else {
                    (*size * 0.5 / scale as f32).max(2.0)
                };
                fill_circle(bgra, width, height, c, radius, *color);
                if scale == 1 {
                    let ink = color.contrast_text();
                    let label = n.to_string();
                    if let Some(ref font) = font {
                        bake_centered_text(
                            bgra,
                            width,
                            height,
                            c,
                            &label,
                            ink,
                            number_font_size(*size, *n),
                            font,
                        );
                    } else {
                        let px_scale = (*size / NUMBER_DEFAULT_SIZE).round().max(1.0) as i32;
                        stamp_digits(bgra, width, height, c, *n, ink, px_scale);
                    }
                }
            }
            Shape::Blur { a, b, kind } => {
                let r = mapped_blur_rect(*a, *b, origin, scale);
                apply_blur(bgra, width, height, r, *kind, scale);
                if capture_blurs {
                    patches.push(copy_patch(bgra, width, height, r));
                }
            }
        }
    }
    patches
}

fn mapped_blur_rect(a: (i32, i32), b: (i32, i32), origin: (i32, i32), scale: i32) -> Region {
    let r = norm_rect(a, b);
    if scale <= 1 {
        return Region {
            x: r.x - origin.0,
            y: r.y - origin.1,
            width: r.width,
            height: r.height,
        };
    }
    let f = scale as f32;
    let left = ((r.x - origin.0) as f32 / f).floor() as i32;
    let top = ((r.y - origin.1) as f32 / f).floor() as i32;
    let right = ((r.x + r.width as i32 - origin.0) as f32 / f).ceil() as i32;
    let bottom = ((r.y + r.height as i32 - origin.1) as f32 / f).ceil() as i32;
    if right <= left || bottom <= top {
        return Region {
            x: left,
            y: top,
            width: 0,
            height: 0,
        };
    }
    Region {
        x: left,
        y: top,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    }
}

fn apply_blur(bgra: &mut [u8], width: i32, height: i32, r: Region, kind: BlurKind, scale: i32) {
    if scale <= 1 {
        match kind {
            BlurKind::Soft => blur_region(bgra, width, height, r, BLUR_RADIUS),
            BlurKind::Heavy => blur_region(bgra, width, height, r, HEAVY_BLUR_RADIUS),
            BlurKind::Mosaic => pixelate_region(bgra, width, height, r, MOSAIC_BLOCK),
        }
    } else {
        match kind {
            BlurKind::Soft => blur_region(bgra, width, height, r, 1),
            BlurKind::Heavy => {
                blur_region(bgra, width, height, r, 1);
                blur_region(bgra, width, height, r, 1);
            }
            BlurKind::Mosaic => pixelate_region(bgra, width, height, r, 3),
        }
    }
}

fn copy_patch(bgra: &[u8], width: i32, height: i32, r: Region) -> BlurPatch {
    let x0 = r.x.max(0);
    let y0 = r.y.max(0);
    let x1 = (r.x + r.width as i32).min(width).max(x0);
    let y1 = (r.y + r.height as i32).min(height).max(y0);
    let pw = (x1 - x0) as usize;
    let ph = (y1 - y0) as usize;
    if pw == 0 || ph == 0 {
        return BlurPatch {
            width: 1,
            height: 1,
            bgra: vec![0, 0, 0, 255],
        };
    }
    let mut out = vec![0u8; pw * ph * 4];
    for row in 0..ph {
        let src = ((y0 as usize + row) * width as usize + x0 as usize) * 4;
        let dst = row * pw * 4;
        out[dst..dst + pw * 4].copy_from_slice(&bgra[src..src + pw * 4]);
    }
    BlurPatch {
        width: pw as u32,
        height: ph as u32,
        bgra: out,
    }
}

/// Read and cache the Windows UI font (`Segoe UI`, with system fallbacks) once per process
/// so both `egui` UI rendering and `ab_glyph` text baking share the exact same static bytes.
pub fn segoe_ui_bytes() -> Option<&'static [u8]> {
    static BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    BYTES
        .get_or_init(|| {
            [
                r"C:\Windows\Fonts\segoeui.ttf",
                r"C:\Windows\Fonts\arial.ttf",
                r"C:\Windows\Fonts\tahoma.ttf",
            ]
            .into_iter()
            .find_map(|path| std::fs::read(path).ok())
        })
        .as_deref()
}

fn ui_font() -> Option<FontRef<'static>> {
    segoe_ui_bytes().and_then(|bytes| FontRef::try_from_slice(bytes).ok())
}

#[allow(clippy::too_many_arguments)]
fn bake_centered_text(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    center: (i32, i32),
    text: &str,
    color: Rgba,
    size: f32,
    font: &FontRef<'_>,
) {
    let scale = PxScale::from(size.max(6.0));
    let scaled = font.as_scaled(scale);
    let mut caret = 0.0_f32;
    let mut outlined_glyphs = Vec::new();
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        let glyph = id.with_scale_and_position(scale, point(caret, 0.0));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            min_x = min_x.min(b.min.x);
            max_x = max_x.max(b.max.x);
            min_y = min_y.min(b.min.y);
            max_y = max_y.max(b.max.y);
            outlined_glyphs.push(outlined);
        }
        caret += scaled.h_advance(id);
    }
    if outlined_glyphs.is_empty() {
        return;
    }
    let ox = (center.0 as f32 - (min_x + max_x) * 0.5).round() as i32;
    let oy = (center.1 as f32 - (min_y + max_y) * 0.5).round() as i32;
    for outlined in outlined_glyphs {
        let bounds = outlined.px_bounds();
        outlined.draw(|x, y, coverage| {
            put_coverage(
                bgra,
                width,
                height,
                ox + bounds.min.x as i32 + x as i32,
                oy + bounds.min.y as i32 + y as i32,
                color,
                coverage,
            );
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn bake_text(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    at: (i32, i32),
    text: &str,
    color: Rgba,
    size: f32,
    font: &FontRef<'_>,
) {
    let scale = PxScale::from(size.max(6.0));
    let scaled = font.as_scaled(scale);
    let line_height = scaled.height() + scaled.line_gap();
    let mut baseline = at.1 as f32 + scaled.ascent();
    let mut caret = at.0 as f32;
    for ch in text.chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            caret = at.0 as f32;
            baseline += line_height;
            continue;
        }
        let id = font.glyph_id(ch);
        let glyph = id.with_scale_and_position(scale, point(caret, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|x, y, coverage| {
                put_coverage(
                    bgra,
                    width,
                    height,
                    bounds.min.x as i32 + x as i32,
                    bounds.min.y as i32 + y as i32,
                    color,
                    coverage,
                );
            });
        }
        caret += scaled.h_advance(id);
    }
}

fn put_coverage(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    color: Rgba,
    coverage: f32,
) {
    if x < 0 || y < 0 || x >= width || y >= height || coverage <= 0.0 {
        return;
    }
    let alpha = (f32::from(color.a) * coverage.clamp(0.0, 1.0)).round() as u32;
    if alpha == 0 {
        return;
    }
    let i = (y as usize * width as usize + x as usize) * 4;
    let inv = 255 - alpha;
    let src = [color.b, color.g, color.r];
    for c in 0..3 {
        bgra[i + c] = ((u32::from(src[c]) * alpha + u32::from(bgra[i + c]) * inv) / 255) as u8;
    }
    bgra[i + 3] = 255;
}

fn put(bgra: &mut [u8], width: i32, height: i32, x: i32, y: i32, color: Rgba) {
    if x < 0 || y < 0 || x >= width || y >= height || color.a == 0 {
        return;
    }
    let i = (y as usize * width as usize + x as usize) * 4;
    let a = u32::from(color.a);
    if a == 255 {
        bgra[i] = color.b;
        bgra[i + 1] = color.g;
        bgra[i + 2] = color.r;
        bgra[i + 3] = 255;
        return;
    }
    let inv = 255 - a;
    let src = [color.b, color.g, color.r];
    for c in 0..3 {
        bgra[i + c] = ((u32::from(src[c]) * a + u32::from(bgra[i + c]) * inv) / 255) as u8;
    }
    bgra[i + 3] = 255;
}

/// Fast single-pass capsule segment rasterizer (zero pixel overdraw, smooth AA outer edge).
fn stroke_line(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    a: (i32, i32),
    b: (i32, i32),
    color: Rgba,
    thick: f32,
) {
    stroke_line_f32(
        bgra,
        width,
        height,
        (a.0 as f32, a.1 as f32),
        (b.0 as f32, b.1 as f32),
        color,
        thick,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
fn stroke_line_f32(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    a: (f32, f32),
    b: (f32, f32),
    color: Rgba,
    thick: f32,
    round_end_b: bool,
) {
    if width <= 0 || height <= 0 || color.a == 0 {
        return;
    }
    let r = (thick * 0.5).max(0.5);
    let pad = r.ceil() as i32 + 2;
    let x0 = (a.0.min(b.0).floor() as i32 - pad).max(0);
    let y0 = (a.1.min(b.1).floor() as i32 - pad).max(0);
    let x1 = (a.0.max(b.0).ceil() as i32 + pad).min(width - 1);
    let y1 = (a.1.max(b.1).ceil() as i32 + pad).min(height - 1);
    if x1 < x0 || y1 < y0 {
        return;
    }
    let ax = a.0;
    let ay = a.1;
    let vx = b.0 - a.0;
    let vy = b.1 - a.1;
    let len2 = vx * vx + vy * vy;
    let r_outer = r + 0.5;
    let r_inner = (r - 0.5).max(0.0);
    let r_outer2 = r_outer * r_outer;

    for y in y0..=y1 {
        let py = y as f32;
        for x in x0..=x1 {
            let px = x as f32;
            let d2 = if len2 <= 1e-5 {
                (px - ax) * (px - ax) + (py - ay) * (py - ay)
            } else {
                let raw_t = ((px - ax) * vx + (py - ay) * vy) / len2;
                if !round_end_b && raw_t > 1.0 {
                    continue;
                }
                let t = raw_t.clamp(0.0, 1.0);
                let dx = px - (ax + t * vx);
                let dy = py - (ay + t * vy);
                dx * dx + dy * dy
            };
            if d2 <= r_outer2 {
                let d = d2.sqrt();
                if d <= r_inner {
                    put(bgra, width, height, x, y, color);
                } else {
                    let cov = (r_outer - d).clamp(0.0, 1.0);
                    put_coverage(bgra, width, height, x, y, color, cov);
                }
            }
        }
    }
}

/// Rasterize a highlighter polyline into a single-pass anti-aliased RGBA image.
/// Guarantees uniform translucency (zero dark overlaps) and zero miter artifacts on tight/tiny shapes.
pub fn rasterize_marker_rgba(
    points: &[(i32, i32)],
    color: Rgba,
    thick: f32,
    max_dim: u32,
) -> Option<(Region, [usize; 2], Vec<egui::Color32>)> {
    if points.is_empty() || color.a == 0 {
        return None;
    }
    let r = (thick * 0.5).max(0.5);
    let pad = r.ceil() as i32 + 2;
    let (mut min_x, mut min_y) = points[0];
    let (mut max_x, mut max_y) = points[0];
    for p in points {
        min_x = min_x.min(p.0);
        min_y = min_y.min(p.1);
        max_x = max_x.max(p.0);
        max_y = max_y.max(p.1);
    }
    let x0 = min_x - pad;
    let y0 = min_y - pad;
    let ww = (max_x - min_x + 2 * pad + 1).max(1) as u32;
    let wh = (max_y - min_y + 2 * pad + 1).max(1) as u32;
    let scale = (max_dim as f32 / ww.max(wh) as f32).min(1.0);
    let mw = ((ww as f32 * scale).ceil() as usize).max(1);
    let mh = ((wh as f32 * scale).ceil() as usize).max(1);
    let s = (mw as f32 / ww as f32).min(mh as f32 / wh as f32);

    let mut mask = vec![0u8; mw * mh];
    stamp_marker(&mut mask, [mw, mh], (x0, y0), s, r, points);
    let pixels = marker_pixels(mask, color);
    Some((
        Region {
            x: x0,
            y: y0,
            width: ww,
            height: wh,
        },
        [mw, mh],
        pixels,
    ))
}

pub fn stamp_marker(
    mask: &mut [u8],
    [mw, mh]: [usize; 2],
    (x0, y0): (i32, i32),
    s: f32,
    r: f32,
    points: &[(i32, i32)],
) -> Option<([usize; 2], [usize; 2])> {
    let mut min = [mw, mh];
    let mut max = [0, 0];
    let rs = (r * s).max(0.5);
    let aa = 0.65_f32;
    let r_outer = rs + aa;
    let r_inner = (rs - aa).max(0.0);
    let r_outer2 = r_outer * r_outer;
    let r_inner2 = r_inner * r_inner;
    let inv_aa = 1.0 / (r_outer - r_inner).max(1e-4);

    let mut stamp_seg = |p0: (i32, i32), p1: (i32, i32)| {
        let ax = (p0.0 - x0) as f32 * s;
        let ay = (p0.1 - y0) as f32 * s;
        let bx = (p1.0 - x0) as f32 * s;
        let by = (p1.1 - y0) as f32 * s;
        let vx = bx - ax;
        let vy = by - ay;
        let len2 = vx * vx + vy * vy;
        let sx0 = ((ax.min(bx) - r_outer - 1.0).floor() as isize).max(0) as usize;
        let sy0 = ((ay.min(by) - r_outer - 1.0).floor() as isize).max(0) as usize;
        let sx1 = ((ax.max(bx) + r_outer + 1.0).ceil() as usize).min(mw);
        let sy1 = ((ay.max(by) + r_outer + 1.0).ceil() as usize).min(mh);
        for y in sy0..sy1 {
            let py = y as f32 + 0.5;
            let row = y * mw;
            for x in sx0..sx1 {
                let px = x as f32 + 0.5;
                let d2 = if len2 <= 1e-5 {
                    let dx = px - ax;
                    let dy = py - ay;
                    dx * dx + dy * dy
                } else {
                    let t = (((px - ax) * vx + (py - ay) * vy) / len2).clamp(0.0, 1.0);
                    let dx = px - (ax + t * vx);
                    let dy = py - (ay + t * vy);
                    dx * dx + dy * dy
                };
                if d2 <= r_outer2 {
                    let cov = if d2 <= r_inner2 {
                        255u8
                    } else {
                        ((r_outer - d2.sqrt()) * inv_aa * 255.0)
                            .clamp(0.0, 255.0)
                            .round() as u8
                    };
                    let slot = &mut mask[row + x];
                    if cov > *slot {
                        *slot = cov;
                        min[0] = min[0].min(x);
                        min[1] = min[1].min(y);
                        max[0] = max[0].max(x + 1);
                        max[1] = max[1].max(y + 1);
                    }
                }
            }
        }
    };

    if points.len() == 1 {
        stamp_seg(points[0], points[0]);
    } else {
        for pair in points.windows(2) {
            stamp_seg(pair[0], pair[1]);
        }
    }
    (min[0] < max[0]).then_some((min, max))
}

pub fn marker_pixels(mask: impl IntoIterator<Item = u8>, color: Rgba) -> Vec<egui::Color32> {
    mask.into_iter()
        .map(|cov| {
            let a = ((u32::from(color.a) * u32::from(cov) + 127) / 255) as u8;
            egui::Color32::from_rgba_unmultiplied(color.r, color.g, color.b, a)
        })
        .collect()
}

fn stroke_marker(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    points: &[(i32, i32)],
    color: Rgba,
    thick: f32,
) {
    if width <= 0 || height <= 0 || points.is_empty() || color.a == 0 {
        return;
    }
    let r = (thick * 0.5).max(0.5);
    let r_outer = r + 0.5;
    let r_inner = (r - 0.5).max(0.0);
    let r_outer2 = r_outer * r_outer;
    let r_inner2 = r_inner * r_inner;
    let inv_aa = 1.0 / (r_outer - r_inner).max(1e-4);
    let pad = r.ceil() as i32 + 2;
    let (mut min_x, mut min_y) = points[0];
    let (mut max_x, mut max_y) = points[0];
    for p in points {
        min_x = min_x.min(p.0);
        min_y = min_y.min(p.1);
        max_x = max_x.max(p.0);
        max_y = max_y.max(p.1);
    }
    let x0 = (min_x - pad).max(0);
    let y0 = (min_y - pad).max(0);
    let x1 = (max_x + pad + 1).min(width);
    let y1 = (max_y + pad + 1).min(height);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let pw = (x1 - x0) as usize;
    let ph = (y1 - y0) as usize;
    let mut mask = vec![0u8; pw * ph];
    let mut stamp_seg = |p0: (i32, i32), p1: (i32, i32)| {
        let ax = (p0.0 - x0) as f32;
        let ay = (p0.1 - y0) as f32;
        let bx = (p1.0 - x0) as f32;
        let by = (p1.1 - y0) as f32;
        let vx = bx - ax;
        let vy = by - ay;
        let len2 = vx * vx + vy * vy;
        let sx0 = ((ax.min(bx) - r_outer - 1.0).floor() as isize).max(0) as usize;
        let sy0 = ((ay.min(by) - r_outer - 1.0).floor() as isize).max(0) as usize;
        let sx1 = ((ax.max(bx) + r_outer + 1.0).ceil() as isize).min(pw as isize) as usize;
        let sy1 = ((ay.max(by) + r_outer + 1.0).ceil() as isize).min(ph as isize) as usize;
        for y in sy0..sy1 {
            let py = y as f32;
            let row = y * pw;
            for x in sx0..sx1 {
                let px = x as f32;
                let d2 = if len2 <= 1e-5 {
                    let dx = px - ax;
                    let dy = py - ay;
                    dx * dx + dy * dy
                } else {
                    let t = (((px - ax) * vx + (py - ay) * vy) / len2).clamp(0.0, 1.0);
                    let dx = px - (ax + t * vx);
                    let dy = py - (ay + t * vy);
                    dx * dx + dy * dy
                };
                if d2 <= r_outer2 {
                    let cov = if d2 <= r_inner2 {
                        255u8
                    } else {
                        ((r_outer - d2.sqrt()) * inv_aa * 255.0)
                            .clamp(0.0, 255.0)
                            .round() as u8
                    };
                    let slot = &mut mask[row + x];
                    if cov > *slot {
                        *slot = cov;
                    }
                }
            }
        }
    };
    if points.len() == 1 {
        stamp_seg(points[0], points[0]);
    } else {
        for pair in points.windows(2) {
            stamp_seg(pair[0], pair[1]);
        }
    }
    let src = [color.b, color.g, color.r];
    for y in 0..ph {
        for x in 0..pw {
            let cov = mask[y * pw + x];
            if cov == 0 {
                continue;
            }
            let a = (u32::from(color.a) * u32::from(cov) + 127) / 255;
            if a == 0 {
                continue;
            }
            let inv = 255 - a;
            let i = ((y0 as usize + y) * width as usize + (x0 as usize + x)) * 4;
            for c in 0..3 {
                bgra[i + c] = ((u32::from(src[c]) * a + u32::from(bgra[i + c]) * inv) / 255) as u8;
            }
            bgra[i + 3] = 255;
        }
    }
}

fn fill_rect(bgra: &mut [u8], width: i32, height: i32, r: Region, color: Rgba) {
    let x0 = r.x.max(0);
    let y0 = r.y.max(0);
    let x1 = (r.x + r.width as i32).min(width);
    let y1 = (r.y + r.height as i32).min(height);
    for y in y0..y1 {
        for x in x0..x1 {
            put(bgra, width, height, x, y, color);
        }
    }
}

fn stroke_rect(bgra: &mut [u8], width: i32, height: i32, r: Region, color: Rgba, thick: f32) {
    let t = thick.round().max(1.0) as i32;
    let right = r.x + r.width as i32;
    let bottom = r.y + r.height as i32;
    for y in r.y.max(0)..bottom.min(height) {
        for x in r.x.max(0)..right.min(width) {
            if x < r.x + t || x >= right - t || y < r.y + t || y >= bottom - t {
                put(bgra, width, height, x, y, color);
            }
        }
    }
}

fn fill_ellipse(bgra: &mut [u8], width: i32, height: i32, r: Region, color: Rgba) {
    if r.width < 2 || r.height < 2 {
        return;
    }
    let rx = r.width as f32 * 0.5;
    let ry = r.height as f32 * 0.5;
    let cx = r.x as f32 + rx;
    let cy = r.y as f32 + ry;
    let right = (r.x + r.width as i32).min(width);
    let bottom = (r.y + r.height as i32).min(height);
    for y in r.y.max(0)..bottom {
        for x in r.x.max(0)..right {
            let nx = (x as f32 + 0.5 - cx) / rx;
            let ny = (y as f32 + 0.5 - cy) / ry;
            if nx * nx + ny * ny <= 1.0 {
                put(bgra, width, height, x, y, color);
            }
        }
    }
}

fn stroke_ellipse(bgra: &mut [u8], width: i32, height: i32, r: Region, color: Rgba, thick: f32) {
    if r.width < 2 || r.height < 2 {
        return;
    }
    let rx = r.width as f32 * 0.5;
    let ry = r.height as f32 * 0.5;
    let cx = r.x as f32 + rx;
    let cy = r.y as f32 + ry;
    let inner = (1.0 - thick / rx.min(ry)).max(0.0);
    let right = (r.x + r.width as i32).min(width);
    let bottom = (r.y + r.height as i32).min(height);
    for y in r.y.max(0)..bottom {
        for x in r.x.max(0)..right {
            let nx = (x as f32 + 0.5 - cx) / rx;
            let ny = (y as f32 + 0.5 - cy) / ry;
            let d = nx * nx + ny * ny;
            if d <= 1.0 && d >= inner * inner {
                put(bgra, width, height, x, y, color);
            }
        }
    }
}

fn fill_circle(bgra: &mut [u8], width: i32, height: i32, c: (i32, i32), radius: f32, color: Rgba) {
    let r = radius.max(0.5);
    let r_outer = r + 0.5;
    let r_inner = (r - 0.5).max(0.0);
    let pad = r_outer.ceil() as i32;
    for y in (c.1 - pad).max(0)..=(c.1 + pad).min(height - 1) {
        for x in (c.0 - pad).max(0)..=(c.0 + pad).min(width - 1) {
            let d = ((x - c.0) as f32).hypot((y - c.1) as f32);
            if d <= r_inner {
                put(bgra, width, height, x, y, color);
            } else if d <= r_outer {
                put_coverage(bgra, width, height, x, y, color, r_outer - d);
            }
        }
    }
}

fn rotated_region_aabb(r: Region, angle: f32, width: i32, height: i32) -> Option<(i32, i32, i32, i32)> {
    let corners = rect_corners_f32(
        (r.x, r.y),
        (r.x + r.width as i32, r.y + r.height as i32),
        angle,
    );
    let min_x = corners
        .iter()
        .map(|p| p.0)
        .fold(f32::INFINITY, f32::min)
        .floor() as i32
        - 2;
    let max_x = corners
        .iter()
        .map(|p| p.0)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i32
        + 2;
    let min_y = corners
        .iter()
        .map(|p| p.1)
        .fold(f32::INFINITY, f32::min)
        .floor() as i32
        - 2;
    let max_y = corners
        .iter()
        .map(|p| p.1)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i32
        + 2;
    let x0 = min_x.max(0);
    let y0 = min_y.max(0);
    let x1 = max_x.min(width - 1);
    let y1 = max_y.min(height - 1);
    (x1 >= x0 && y1 >= y0).then_some((x0, y0, x1, y1))
}

fn fill_rect_rotated(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    r: Region,
    angle: f32,
    color: Rgba,
) {
    let Some((x0, y0, x1, y1)) = rotated_region_aabb(r, angle, width, height) else {
        return;
    };
    let hx = r.width as f32 * 0.5;
    let hy = r.height as f32 * 0.5;
    let cx = r.x as f32 + hx;
    let cy = r.y as f32 + hy;
    let (sin, cos) = (-angle).sin_cos();
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let lx = (dx * cos - dy * sin).abs() - hx;
            let ly = (dx * sin + dy * cos).abs() - hy;
            let sd = lx.max(0.0).hypot(ly.max(0.0)) + lx.max(ly).min(0.0);
            if sd <= 0.5 {
                let cov = (0.5 - sd).clamp(0.0, 1.0);
                put_coverage(bgra, width, height, x, y, color, cov);
            }
        }
    }
}

fn stroke_rect_rotated(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    r: Region,
    angle: f32,
    color: Rgba,
    thick: f32,
) {
    let Some((x0, y0, x1, y1)) = rotated_region_aabb(r, angle, width, height) else {
        return;
    };
    let hx = r.width as f32 * 0.5;
    let hy = r.height as f32 * 0.5;
    let cx = r.x as f32 + hx;
    let cy = r.y as f32 + hy;
    let t = thick.max(1.0);
    let ihx = (hx - t).max(0.0);
    let ihy = (hy - t).max(0.0);
    let (sin, cos) = (-angle).sin_cos();
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let ax = (dx * cos - dy * sin).abs();
            let ay = (dx * sin + dy * cos).abs();
            let ox = ax - hx;
            let oy = ay - hy;
            let sd_outer = ox.max(0.0).hypot(oy.max(0.0)) + ox.max(oy).min(0.0);
            if sd_outer > 0.5 {
                continue;
            }
            let cov = if ihx <= 0.0 || ihy <= 0.0 {
                (0.5 - sd_outer).clamp(0.0, 1.0)
            } else {
                let ix = ax - ihx;
                let iy = ay - ihy;
                let sd_inner = ix.max(0.0).hypot(iy.max(0.0)) + ix.max(iy).min(0.0);
                let sd_band = sd_outer.max(-sd_inner);
                (0.5 - sd_band).clamp(0.0, 1.0)
            };
            if cov > 0.0 {
                put_coverage(bgra, width, height, x, y, color, cov);
            }
        }
    }
}

fn fill_ellipse_rotated(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    r: Region,
    angle: f32,
    color: Rgba,
) {
    if r.width < 2 || r.height < 2 {
        return;
    }
    let Some((x0, y0, x1, y1)) = rotated_region_aabb(r, angle, width, height) else {
        return;
    };
    let rx = r.width as f32 * 0.5;
    let ry = r.height as f32 * 0.5;
    let cx = r.x as f32 + rx;
    let cy = r.y as f32 + ry;
    let min_r = rx.min(ry).max(1.0);
    let (sin, cos) = (-angle).sin_cos();
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let lx = (dx * cos - dy * sin) / rx;
            let ly = (dx * sin + dy * cos) / ry;
            let d = (lx * lx + ly * ly).sqrt();
            let sd = (d - 1.0) * min_r;
            if sd <= 0.5 {
                put_coverage(bgra, width, height, x, y, color, (0.5 - sd).clamp(0.0, 1.0));
            }
        }
    }
}

fn stroke_ellipse_rotated(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    r: Region,
    angle: f32,
    color: Rgba,
    thick: f32,
) {
    if r.width < 2 || r.height < 2 {
        return;
    }
    let Some((x0, y0, x1, y1)) = rotated_region_aabb(r, angle, width, height) else {
        return;
    };
    let rx = r.width as f32 * 0.5;
    let ry = r.height as f32 * 0.5;
    let cx = r.x as f32 + rx;
    let cy = r.y as f32 + ry;
    let min_r = rx.min(ry).max(1.0);
    let half_t = thick.max(1.0) * 0.5;
    let (sin, cos) = (-angle).sin_cos();
    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let lx = (dx * cos - dy * sin) / rx;
            let ly = (dx * sin + dy * cos) / ry;
            let d = (lx * lx + ly * ly).sqrt();
            let sd = ((d - 1.0).abs() * min_r) - half_t;
            if sd <= 0.5 {
                put_coverage(bgra, width, height, x, y, color, (0.5 - sd).clamp(0.0, 1.0));
            }
        }
    }
}

fn fill_triangle_f32_aa(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
    color: Rgba,
) {
    let min_x = (a.0.min(b.0).min(c.0).floor() as i32 - 1).max(0);
    let max_x = (a.0.max(b.0).max(c.0).ceil() as i32 + 1).min(width - 1);
    let min_y = (a.1.min(b.1).min(c.1).floor() as i32 - 1).max(0);
    let max_y = (a.1.max(b.1).max(c.1).ceil() as i32 + 1).min(height - 1);
    if max_x < min_x || max_y < min_y {
        return;
    }
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let p = (px, py);
            let inside = point_in_triangle_f32(p, a, b, c);
            let edge_d = dist_to_segment_f32(p, a, b)
                .min(dist_to_segment_f32(p, b, c))
                .min(dist_to_segment_f32(p, c, a));
            let sd = if inside { -edge_d } else { edge_d };
            if sd <= 0.5 {
                let cov = (0.5 - sd).clamp(0.0, 1.0);
                put_coverage(bgra, width, height, x, y, color, cov);
            }
        }
    }
}

pub fn blur_region(bgra: &mut [u8], width: i32, height: i32, r: Region, radius: usize) {
    if r.width < 2 || r.height < 2 || radius == 0 {
        return;
    }
    let x0 = r.x.max(0);
    let y0 = r.y.max(0);
    let x1 = (r.x + r.width as i32).min(width);
    let y1 = (r.y + r.height as i32).min(height);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let pad = radius as i32;
    let sx0 = (x0 - pad).max(0);
    let sy0 = (y0 - pad).max(0);
    let sx1 = (x1 + pad).min(width);
    let sy1 = (y1 + pad).min(height);
    let sw = (sx1 - sx0) as usize;
    let sh = (sy1 - sy0) as usize;
    let stride = width as usize * 4;
    let mut patch = vec![0u8; sw * sh * 4];
    for row in 0..sh {
        let src = (sy0 as usize + row) * stride + sx0 as usize * 4;
        patch[row * sw * 4..(row + 1) * sw * 4].copy_from_slice(&bgra[src..src + sw * 4]);
    }
    box_blur(&mut patch, sw, sh, radius);
    let rw = (x1 - x0) as usize;
    let rh = (y1 - y0) as usize;
    let off_x = (x0 - sx0) as usize;
    let off_y = (y0 - sy0) as usize;
    for row in 0..rh {
        let src = ((off_y + row) * sw + off_x) * 4;
        let dst = (y0 as usize + row) * stride + x0 as usize * 4;
        bgra[dst..dst + rw * 4].copy_from_slice(&patch[src..src + rw * 4]);
    }
}

pub fn pixelate_region(bgra: &mut [u8], width: i32, height: i32, r: Region, block: i32) {
    if block < 2 || r.width < 2 || r.height < 2 {
        return;
    }
    let x0 = r.x.max(0);
    let y0 = r.y.max(0);
    let x1 = (r.x + r.width as i32).min(width);
    let y1 = (r.y + r.height as i32).min(height);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let stride = width as usize * 4;
    let start_y = y0 - y0.rem_euclid(block);
    let start_x = x0 - x0.rem_euclid(block);
    let mut by = start_y;
    while by < y1 {
        let top = by.max(y0);
        let bottom = (by + block).min(y1);
        if bottom > top {
            let mut bx = start_x;
            while bx < x1 {
                let left = bx.max(x0);
                let right = (bx + block).min(x1);
                if right > left {
                    let mut sums = [0u32; 3];
                    let mut count = 0u32;
                    for y in top..bottom {
                        for x in left..right {
                            let i = y as usize * stride + x as usize * 4;
                            for (c, sum) in sums.iter_mut().enumerate() {
                                *sum += u32::from(bgra[i + c]);
                            }
                            count += 1;
                        }
                    }
                    let count = count.max(1);
                    let avg = [
                        (sums[0] / count) as u8,
                        (sums[1] / count) as u8,
                        (sums[2] / count) as u8,
                    ];
                    for y in top..bottom {
                        for x in left..right {
                            let i = y as usize * stride + x as usize * 4;
                            bgra[i..i + 3].copy_from_slice(&avg);
                            bgra[i + 3] = 255;
                        }
                    }
                }
                bx += block;
            }
        }
        by += block;
    }
}

fn stamp_digits(
    bgra: &mut [u8],
    width: i32,
    height: i32,
    center: (i32, i32),
    n: u32,
    ink: Rgba,
    px_scale: i32,
) {
    let s = px_scale.max(1);
    let digits = n.to_string();
    let glyph_w = 4 * s;
    let total = digits.len() as i32 * glyph_w - s;
    let mut x = center.0 - total / 2;
    let y = center.1 - (5 * s) / 2;
    for ch in digits.bytes() {
        let bits = DIGITS[usize::from(ch - b'0')];
        for (row, bits) in bits.iter().enumerate() {
            for col in 0..3i32 {
                if bits & (1 << (2 - col)) != 0 {
                    for dy in 0..s {
                        for dx in 0..s {
                            put(
                                bgra,
                                width,
                                height,
                                x + col * s + dx,
                                y + row as i32 * s + dy,
                                ink,
                            );
                        }
                    }
                }
            }
        }
        x += glyph_w;
    }
}

const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_caps_at_limit_and_drops_redo_on_push() {
        let mut ed = Editor::default();
        ed.push(Shape::Blur {
            a: (0, 0),
            b: (8, 8),
            kind: ed.blur,
        });
        for n in 1..60 {
            ed.place_number((n, 0));
        }
        assert_eq!(ed.shapes.len(), 60);
        assert_eq!(ed.undo_stack.len(), HISTORY_LIMIT);
        assert!(matches!(ed.shapes[0], Shape::Blur { .. }));
        ed.undo();
        assert_eq!(ed.shapes.len(), 59);
        assert_eq!(ed.next_number, 59);
        assert!(matches!(ed.shapes[0], Shape::Blur { .. }));
        assert!(ed.can_redo());
        ed.push(Shape::Arrow {
            a: (0, 0),
            b: (1, 1),
            color: PALETTE[0],
            width: 2.0,
        });
        assert!(!ed.can_redo());
    }

    #[test]
    fn select_move_resize_recolor_delete_and_undo() {
        let ctx = egui::Context::default();
        let text_layout = TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let mut ed = Editor::default();
        ed.push(Shape::Line {
            a: (20, 20),
            b: (120, 20),
            color: Rgba::rgb(255, 0, 0),
            width: 4.0,
        });
        ed.push(Shape::Rect {
            a: (40, 50),
            b: (140, 110),
            color: Rgba::rgb(0, 255, 0),
            width: 3.0,
            filled: false,
            angle: 0.0,
        });

        // Hit-test line and rect edge
        assert_eq!(hit_shape(&ed.shapes, (70, 21), 5.0, text_layout), Some(0));
        assert_eq!(hit_shape(&ed.shapes, (40, 80), 5.0, text_layout), Some(1));
        // Hollow interior should not hit rect
        assert_eq!(hit_shape(&ed.shapes, (90, 80), 5.0, text_layout), None);

        // Select line, drag End handle, recolor, and delete; verify full undo chain
        ed.select_shape_index(Some(0));
        assert_eq!(
            hit_shape_handle(&ed.shapes[0], (120, 20), 8, text_layout),
            Some(ShapeHandle::End)
        );
        ed.record_snapshot();
        let origin = ed.shapes[0].clone();
        ed.shapes[0] =
            resize_shape_from_origin(&origin, ShapeHandle::End, (120, 20), (160, 60), text_layout);
        assert!(matches!(ed.shapes[0], Shape::Line { b: (160, 60), .. }));

        ed.apply_color(Rgba::rgb(0, 100, 250));
        assert_eq!(ed.shapes[0].color(), Some(Rgba::rgb(0, 100, 250)));

        assert!(ed.delete_selected());
        assert_eq!(ed.shapes.len(), 1);
        ed.undo();
        assert_eq!(ed.shapes.len(), 2);
        ed.undo();
        assert_eq!(ed.shapes[0].color(), Some(Rgba::rgb(255, 0, 0)));
        ed.undo();
        assert!(matches!(ed.shapes[0], Shape::Line { b: (120, 20), .. }));
    }

    #[test]
    fn pen_thins_points_before_commit() {
        let mut ed = Editor {
            tool: Tool::Pen,
            ..Editor::default()
        };
        ed.begin((0, 0));
        ed.extend((1, 0));
        ed.extend((8, 0));
        ed.commit();
        let Shape::Pen { points, .. } = &ed.shapes[0] else {
            panic!("pen");
        };
        assert_eq!(points, &[(0, 0), (8, 0)]);
    }

    #[test]
    fn selecting_marker_preserves_main_color_and_uses_marker_color() {
        let mut ed = Editor::default();
        let initial = ed.color;
        ed.select_tool(Tool::Marker);
        assert_eq!(ed.tool, Tool::Marker);
        assert_eq!(ed.active_color(), MARKER_YELLOW);
        assert_eq!(ed.color, initial, "main tool color must not be overwritten");
        ed.select_tool(Tool::Arrow);
        assert_eq!(ed.active_color(), initial, "switching back restores previous color");
    }

    #[test]
    fn marker_is_wide_and_translucent() {
        let mut ed = Editor {
            tool: Tool::Marker,
            marker_color: MARKER_YELLOW,
            ..Editor::default()
        };
        ed.begin((10, 10));
        ed.extend((30, 10));
        assert!(ed.commit());
        let Shape::Marker {
            points,
            color,
            width,
        } = &ed.shapes[0]
        else {
            panic!("marker");
        };
        assert_eq!(points, &[(10, 10), (30, 10)]);
        assert_eq!(*width, MARKER_WIDTH);
        assert_eq!(color.a, MARKER_ALPHA);
        assert_eq!((color.r, color.g, color.b), (255, 255, 0));
    }

    #[test]
    fn marker_bakes_uniform_alpha_once() {
        let sel = Region {
            x: 0,
            y: 0,
            width: 32,
            height: 8,
        };
        let mut px = vec![0u8; 32 * 8 * 4];
        bake(
            &mut px,
            sel,
            &[Shape::Marker {
                points: vec![(0, 4), (31, 4), (0, 4)],
                color: Rgba {
                    a: MARKER_ALPHA,
                    ..MARKER_YELLOW
                },
                width: 6.0,
            }],
        );
        let i = (4 * 32 + 10) * 4;
        assert_eq!(&px[i..i + 3], &[0, 128, 128]);
        assert_eq!(px[i + 3], 255);
    }

    #[test]
    fn redo_restores_multiple_shapes() {
        let mut ed = Editor::default();
        ed.place_number((1, 1));
        ed.place_number((2, 2));
        ed.undo();
        ed.undo();
        assert!(ed.shapes.is_empty());
        ed.redo();
        ed.redo();
        assert_eq!(ed.shapes.len(), 2);
        assert!(!ed.can_redo());
    }

    #[test]
    fn number_resets_counter_on_undo() {
        let mut ed = Editor::default();
        ed.place_number((1, 1));
        ed.place_number((2, 2));
        assert_eq!(ed.next_number, 3);
        ed.undo();
        assert_eq!(ed.next_number, 2);
    }

    #[test]
    fn blur_patch_keeps_stroke_underneath_and_excludes_later_stroke() {
        let (w, h) = (16, 16);
        let source = vec![255u8; w * h * 4];
        let under = Shape::Line {
            a: (0, 8),
            b: (15, 8),
            color: Rgba::rgb(0, 255, 0),
            width: 2.0,
        };
        let blur = Shape::Blur {
            a: (0, 4),
            b: (16, 12),
            kind: BlurKind::Soft,
        };
        let over = Shape::Line {
            a: (0, 8),
            b: (15, 8),
            color: Rgba::rgb(255, 0, 0),
            width: 2.0,
        };
        let kept = blur_patches(
            &source,
            w as i32,
            h as i32,
            (0, 0),
            1,
            &[under, blur.clone()],
        );
        assert_eq!(kept.len(), 1);
        assert!(
            kept[0].bgra.chunks(4).any(|p| p[1] > p[0]),
            "blur must keep the green stroke, not replace it with the source"
        );
        let later = blur_patches(&source, w as i32, h as i32, (0, 0), 1, &[blur, over]);
        assert!(
            later[0]
                .bgra
                .chunks(4)
                .all(|p| p[0] == 255 && p[1] == 255 && p[2] == 255),
            "a stroke drawn after the blur must not be baked into that blur"
        );
    }

    #[test]
    fn bake_strokes_line_and_blurs_rect() {
        let sel = Region {
            x: 10,
            y: 20,
            width: 8,
            height: 8,
        };
        let mut px = vec![255u8; 8 * 8 * 4];
        px[2 * 8 * 4..2 * 8 * 4 + 4].copy_from_slice(&[0, 0, 0, 255]);
        bake(
            &mut px,
            sel,
            &[
                Shape::Line {
                    a: (10, 20),
                    b: (17, 20),
                    color: Rgba::rgb(0, 255, 0),
                    width: 1.0,
                },
                Shape::Blur {
                    a: (10, 22),
                    b: (18, 28),
                    kind: BlurKind::Soft,
                },
            ],
        );
        assert_eq!(&px[1..3], &[255, 0]);
        assert!(px[2 * 8 * 4] > 0);
    }

    #[test]
    fn box_blur_averages_neighbors() {
        let mut px = vec![0u8; 3 * 3 * 4];
        px[4 * 4..4 * 5].copy_from_slice(&[255, 0, 0, 255]);
        box_blur(&mut px, 3, 3, 1);
        assert!(px[0] > 0 && px[0] < 255);
        assert!(px[4 * 4] > 0 && px[4 * 4] < 255);
    }

    #[test]
    fn mosaic_makes_each_block_uniform() {
        let mut px = vec![0u8; 20 * 20 * 4];
        for y in 0..20 {
            for x in 0..20 {
                let i = (y * 20 + x) * 4;
                let v = if (x + y) % 2 == 0 { 0 } else { 255 };
                px[i..i + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        pixelate_region(
            &mut px,
            20,
            20,
            Region {
                x: 0,
                y: 0,
                width: 20,
                height: 20,
            },
            5,
        );
        for block_y in 0..4 {
            for block_x in 0..4 {
                let first = ((block_y * 5 * 20) + block_x * 5) * 4;
                for y in block_y * 5..block_y * 5 + 5 {
                    for x in block_x * 5..block_x * 5 + 5 {
                        let i = (y * 20 + x) * 4;
                        assert_eq!(&px[i..i + 3], &px[first..first + 3]);
                    }
                }
            }
        }
    }

    #[test]
    fn text_bounds_and_handles_follow_the_full_annotation() {
        let ctx = egui::Context::default();
        crate::app::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            for px_to_ui in [0.4, 2.0 / 3.0, 1.0, 2.5] {
                let layout = TextLayout { ctx, px_to_ui };
                let at = (-100, 100);
                let size = 60.0;
                let text = "ENESSSSSSSSSSSSSSSSSSSS";
                let shapes = [Shape::Text {
                    at,
                    text: text.into(),
                    color: Rgba::rgb(255, 255, 255),
                    size,
                }];
                let b = layout.bounds(&shapes[0]).expect("text box");
                let ink = layout.galley(text, size).mesh_bounds;
                let last_glyph = (
                    at.0 + ((ink.right() - 2.0) / px_to_ui).floor() as i32,
                    at.1 + (ink.center().y / px_to_ui).round() as i32,
                );
                assert_eq!(hit_text(&shapes, last_glyph, layout), Some(0));
                assert_eq!(hit_shape(&shapes, last_glyph, 4.0, layout), Some(0));
                let handle = (b.x + b.width as i32, b.y + b.height as i32);
                assert_eq!(
                    hit_shape_handle(&shapes[0], handle, 4, layout),
                    Some(ShapeHandle::BottomRight)
                );
                let resized = resize_shape_from_origin(
                    &shapes[0],
                    ShapeHandle::BottomRight,
                    handle,
                    (handle.0, handle.1 + 40),
                    layout,
                );
                assert!(layout.bounds(&resized).unwrap().width > b.width);
            }
        });
    }

    #[test]
    fn width_updates_the_draft_shape() {
        let mut ed = Editor {
            tool: Tool::Line,
            ..Editor::default()
        };
        ed.begin((10, 10));
        ed.set_width(12.0);
        let Shape::Line { width, .. } = ed.draft.as_ref().unwrap() else {
            panic!("line draft");
        };
        assert_eq!(*width, 12.0);
        assert_eq!(ed.text_size(), 60.0);
    }

    #[test]
    fn shape_group_tracks_triangle_and_bakes_edges() {
        let mut ed = Editor::default();
        assert_eq!(ed.shape_tool, Tool::Rect);
        ed.select_shape(Tool::Triangle);
        assert_eq!(ed.shape_tool, Tool::Triangle);
        assert_eq!(ed.tool, Tool::Triangle);

        ed.begin((10, 10));
        ed.extend((30, 30));
        assert!(ed.commit());
        assert!(matches!(ed.shapes[0], Shape::Triangle { .. }));

        let sel = Region {
            x: 0,
            y: 0,
            width: 40,
            height: 40,
        };
        let mut px = vec![0u8; 40 * 40 * 4];
        bake(&mut px, sel, &ed.shapes);
        let at = |x: usize, y: usize| {
            let i = (y * 40 + x) * 4;
            px[i + 2] > 0
        };
        assert!(at(20, 10));
        assert!(at(10, 30));
        assert!(at(30, 30));
    }

    #[test]
    fn crop_bgra_extracts_exact_subregion() {
        let mut src = vec![0u8; 4 * 4 * 4];
        // Mark pixel (2, 1) with red (B=0, G=0, R=200, A=255)
        let idx = (4 + 2) * 4;
        src[idx..idx + 4].copy_from_slice(&[0, 0, 200, 255]);
        let (cropped, sz) = crop_bgra(
            &src,
            4,
            4,
            Region {
                x: 1,
                y: 1,
                width: 2,
                height: 2,
            },
        )
        .unwrap();
        assert_eq!(sz, [2, 2]);
        assert_eq!(&cropped[4..8], &[0, 0, 200, 255]);
    }

    #[test]
    fn arrow_shaft_stops_inside_head_and_never_protrudes_past_tip() {
        for width in [2.0_f32, 6.0, 14.0] {
            let g = arrow_geometry_f32((10.0, 50.0), (150.0, 50.0), width).unwrap();
            let shaft_end = g.shaft_end.expect("long arrow has shaft");
            assert!(
                shaft_end.0 < g.tip.0 - width,
                "shaft must terminate well behind the arrow tip"
            );
            assert!(
                point_in_triangle_f32(shaft_end, g.tip, g.wing_left, g.wing_right),
                "shaft end must lie strictly inside arrowhead triangle"
            );
            // Symmetric wings on horizontal arrow
            assert!((g.wing_left.0 - g.wing_right.0).abs() < 1e-4);
            assert!(((g.wing_left.1 + g.wing_right.1) * 0.5 - g.tip.1).abs() < 1e-4);
        }
        // Very short thick arrow should not emit a protruding shaft
        let short = arrow_geometry_f32((10.0, 10.0), (20.0, 10.0), 14.0).unwrap();
        assert!(short.shaft_end.is_none());
    }

    #[test]
    fn shift_snaps_lines_to_45_deg_increments_and_shapes_to_squares() {
        assert_eq!(snap_angle_45((100, 100), (200, 106)), (200, 100));
        assert_eq!(snap_angle_45((100, 100), (105, 200)), (100, 200));
        let diag = snap_angle_45((100, 100), (180, 175));
        assert_eq!(diag.0 - 100, diag.1 - 100);
        assert_eq!(snap_square((10, 20), (60, 40)), (60, 70));

        let mut ed = Editor {
            tool: Tool::Line,
            ..Editor::default()
        };
        ed.begin((50, 50));
        ed.extend_with_shift((150, 58), true);
        assert!(matches!(ed.draft, Some(Shape::Line { b: (150, 50), .. })));
    }

    #[test]
    fn rotated_rect_exposes_rotate_handle_hits_rotated_edges_and_bakes() {
        let ctx = egui::Context::default();
        let layout = TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let rect = Shape::Rect {
            a: (40, 40),
            b: (120, 80),
            color: Rgba::rgb(255, 0, 0),
            width: 4.0,
            filled: true,
            angle: std::f32::consts::FRAC_PI_2, // 90 deg rotation -> becomes 40x80 tall centered at (80, 60)
        };
        let handles = shape_handles(&rect, layout);
        assert!(handles.iter().any(|(h, _)| *h == ShapeHandle::Rotate));
        // Point at (80, 95) is outside unrotated (40..120, 40..80), but INSIDE 90-deg rotated rect (60..100, 20..100)!
        assert_eq!(
            hit_shape(std::slice::from_ref(&rect), (80, 95), 2.0, layout),
            Some(0)
        );
        // Point at (45, 60) was inside unrotated rect, now OUTSIDE 90-deg rotated rect!
        assert_eq!(
            hit_shape(std::slice::from_ref(&rect), (45, 60), 2.0, layout),
            None
        );

        let mut bgra = vec![0u8; 160 * 140 * 4];
        bake(
            &mut bgra,
            Region {
                x: 0,
                y: 0,
                width: 160,
                height: 140,
            },
            &[rect],
        );
        let px_in = (95 * 160 + 80) * 4;
        let px_out = (60 * 160 + 45) * 4;
        assert!(bgra[px_in + 2] > 200, "rotated pixel must be red");
        assert_eq!(bgra[px_out + 2], 0, "unrotated area outside must stay empty");
    }

    #[test]
    fn tiny_marker_rasterizes_uniformly_without_dark_overdraw() {
        // Tiny dense spiral/scribble with self-overlaps
        let pts = vec![(20, 20), (22, 20), (22, 22), (20, 22), (20, 20), (21, 21)];
        let color = Rgba {
            a: MARKER_ALPHA,
            ..MARKER_YELLOW
        };
        let (region, size, pixels) = rasterize_marker_rgba(&pts, color, MARKER_WIDTH, 1024).unwrap();
        assert!(region.width > 0 && region.height > 0);
        assert_eq!(pixels.len(), size[0] * size[1]);
        let max_alpha = pixels.iter().map(|c| c.a()).max().unwrap_or(0);
        assert_eq!(
            max_alpha, MARKER_ALPHA,
            "self-overlapping tiny marker stroke must never exceed MARKER_ALPHA"
        );
    }

    #[test]
    fn existing_text_edit_updates_in_place_and_skips_noop_undo() {
        let mut ed = Editor::default();
        ed.begin_text((30, 40));
        ed.text = "Merhaba".into();
        ed.commit_text();
        assert_eq!(ed.shapes.len(), 1);
        assert_eq!(ed.selected, Some(0));

        // Open and commit unchanged -> no duplicate undo entry
        ed.begin_edit_existing_text(0);
        ed.commit_text();
        assert_eq!(ed.shapes.len(), 1);

        // Open and edit text -> updates in place and supports undo
        ed.begin_edit_existing_text(0);
        ed.text = "Güncel".into();
        ed.commit_text();
        assert!(matches!(&ed.shapes[0], Shape::Text { text, .. } if text == "Güncel"));
        ed.undo();
        assert!(matches!(&ed.shapes[0], Shape::Text { text, .. } if text == "Merhaba"));
    }

    #[test]
    fn custom_start_number_and_selected_number_edit() {
        let mut ed = Editor::default();
        ed.set_next_number(7);
        ed.place_number((10, 10));
        ed.place_number((30, 10));
        assert!(matches!(ed.shapes[0], Shape::Number { n: 7, .. }));
        assert!(matches!(ed.shapes[1], Shape::Number { n: 8, .. }));
        assert_eq!(ed.next_number, 9);

        ed.select_shape_index(Some(0));
        ed.apply_number(42);
        assert!(matches!(ed.shapes[0], Shape::Number { n: 42, .. }));
    }

    #[test]
    fn number_size_controls_placement_selection_handles_hit_test_and_bake() {
        let ctx = egui::Context::default();
        let layout = TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let mut ed = Editor::default();
        assert_eq!(ed.number_size, NUMBER_DEFAULT_SIZE);

        ed.apply_number_size(60.0);
        ed.place_number((80, 80));
        assert!(matches!(
            ed.shapes[0],
            Shape::Number {
                at: (80, 80),
                n: 1,
                size,
                ..
            } if (size - 60.0).abs() < 1e-4
        ));

        // Hit-test scales with badge radius (30px + 1px), so 25px away hits while 45px away misses.
        assert_eq!(hit_shape(&ed.shapes, (105, 80), 2.0, layout), Some(0));
        assert_eq!(hit_shape(&ed.shapes, (125, 80), 2.0, layout), None);

        // Selecting a number exposes 4 corner handles and supports drag-resizing + undo.
        ed.select_shape_index(Some(0));
        let handles = shape_handles(&ed.shapes[0], layout);
        assert_eq!(handles.len(), 4);
        let (_, br) = handles
            .iter()
            .copied()
            .find(|(h, _)| *h == ShapeHandle::BottomRight)
            .expect("BottomRight handle");
        assert_eq!(
            hit_shape_handle(&ed.shapes[0], br, 6, layout),
            Some(ShapeHandle::BottomRight)
        );
        let resized = resize_shape_from_origin(
            &ed.shapes[0],
            ShapeHandle::BottomRight,
            br,
            (br.0 + 15, br.1 + 15),
            layout,
        );
        assert!(
            resized.number_size().unwrap() > 80.0,
            "dragging corner outward must enlarge badge"
        );

        // Slider/property edit on selected number updates size and supports undo.
        ed.apply_number_size(40.0);
        assert_eq!(ed.shapes[0].number_size(), Some(40.0));
        ed.undo();
        assert_eq!(ed.shapes[0].number_size(), Some(60.0));

        // Selecting another smaller number syncs editor.number_size.
        ed.select_shape_index(None);
        ed.apply_number_size(20.0);
        ed.place_number((20, 20));
        ed.select_shape_index(Some(0));
        assert_eq!(ed.number_size, 60.0);

        // Baking a 60px badge fills pixels at distance 26 from center and stamps contrast ink inside.
        let mut bgra = vec![0u8; 160 * 160 * 4];
        let badge = Shape::Number {
            at: (80, 80),
            n: 8,
            color: Rgba::rgb(220, 20, 20),
            size: 60.0,
        };
        bake(
            &mut bgra,
            Region {
                x: 0,
                y: 0,
                width: 160,
                height: 160,
            },
            &[badge],
        );
        let ring_px = (80 * 160 + 106) * 4;
        assert!(
            bgra[ring_px + 2] > 180 && bgra[ring_px + 1] < 60,
            "pixel 26px from center must be filled with red badge color"
        );
        let outside_px = (80 * 160 + 118) * 4;
        assert_eq!(bgra[outside_px + 2], 0, "pixel outside 30px radius must remain empty");

        let mut has_contrast_ink = false;
        for y in 65..95 {
            for x in 65..95 {
                let i = (y * 160 + x) * 4;
                if bgra[i] > 180 && bgra[i + 1] > 180 && bgra[i + 2] > 180 {
                    has_contrast_ink = true;
                    break;
                }
            }
        }
        assert!(has_contrast_ink, "baked large badge must render white digit ink inside");
    }

    #[test]
    fn copy_and_paste_supports_arrows_text_numbers_and_undo() {
        let mut ed = Editor::default();
        assert!(!ed.copy_selected());
        assert!(!ed.paste_copied());

        // Arrow copy + repeated paste offsets progressively and supports undo
        ed.push(Shape::Arrow {
            a: (10, 20),
            b: (60, 80),
            color: Rgba::rgb(255, 0, 0),
            width: 4.0,
        });
        ed.select_shape_index(Some(0));
        assert!(ed.copy_selected());
        assert!(ed.has_copied_shape());

        ed.select_tool(Tool::Pen);
        assert!(ed.paste_copied());
        assert_eq!(ed.tool, Tool::Select);
        assert_eq!(ed.shapes.len(), 2);
        assert_eq!(ed.selected, Some(1));
        assert!(matches!(
            ed.shapes[1],
            Shape::Arrow {
                a: (26, 36),
                b: (76, 96),
                ..
            }
        ));

        assert!(ed.paste_copied());
        assert_eq!(ed.shapes.len(), 3);
        assert!(matches!(
            ed.shapes[2],
            Shape::Arrow {
                a: (42, 52),
                b: (92, 112),
                ..
            }
        ));

        ed.undo();
        assert_eq!(ed.shapes.len(), 2);

        // Text copy + delete original + paste restores text at offset
        ed.push(Shape::Text {
            at: (100, 120),
            text: "hello".into(),
            color: Rgba::rgb(20, 20, 20),
            size: 24.0,
        });
        let text_idx = ed.shapes.len() - 1;
        ed.select_shape_index(Some(text_idx));
        assert!(ed.copy_selected());
        assert!(ed.delete_selected());
        assert!(ed.paste_copied());
        assert!(matches!(
            ed.shapes.last(),
            Some(Shape::Text {
                at: (116, 136),
                text,
                size,
                ..
            }) if text == "hello" && (*size - 24.0).abs() < 1e-4
        ));

        // Number copy + paste auto-increments step number
        ed.place_number((50, 50));
        let num_idx = ed.shapes.len() - 1;
        ed.select_shape_index(Some(num_idx));
        assert!(ed.copy_selected());
        assert!(ed.paste_copied());
        assert!(matches!(
            ed.shapes.last(),
            Some(Shape::Number {
                at: (66, 66),
                n: 2,
                ..
            })
        ));

        ed.clear_copied_shape();
        assert!(!ed.has_copied_shape());
        assert!(!ed.paste_copied());
    }

    #[test]
    fn smart_paste_and_duplicate_keep_shapes_inside_canvas_bounds() {
        let canvas = Region {
            x: 0,
            y: 0,
            width: 300,
            height: 200,
        };
        let mut ed = Editor::default();
        ed.push(Shape::Triangle {
            a: (200, 120),
            b: (280, 180),
            color: Rgba::rgb(235, 59, 46),
            width: 4.0,
            filled: false,
            angle: 0.0,
        });
        ed.select_shape_index(Some(0));
        assert!(ed.copy_selected());

        // Repeatedly pasting 12 times must keep every copy strictly inside canvas bounds
        // and never pile consecutive copies onto the exact same coordinates.
        let mut prev_pos = None;
        for _ in 0..12 {
            assert!(ed.paste_copied_in(Some(canvas)));
            let pasted = ed.shapes.last().unwrap();
            let b = shape_approx_bounds(pasted).unwrap();
            assert!(b.x >= canvas.x, "x={} escaped left edge", b.x);
            assert!(b.y >= canvas.y, "y={} escaped top edge", b.y);
            assert!(
                b.x + b.width as i32 <= canvas.x + canvas.width as i32,
                "right={} escaped canvas width",
                b.x + b.width as i32
            );
            assert!(
                b.y + b.height as i32 <= canvas.y + canvas.height as i32,
                "bottom={} escaped canvas height",
                b.y + b.height as i32
            );
            assert_ne!(prev_pos, Some((b.x, b.y)), "consecutive pastes must stay distinct");
            prev_pos = Some((b.x, b.y));
        }

        // Duplicate near bottom-right corner also stays inside canvas
        ed.select_shape_index(Some(0));
        assert!(ed.duplicate_selected_in(Some(canvas)));
        let dup_b = shape_approx_bounds(ed.shapes.last().unwrap()).unwrap();
        assert!(dup_b.x >= 0 && dup_b.x + dup_b.width as i32 <= 300);
        assert!(dup_b.y >= 0 && dup_b.y + dup_b.height as i32 <= 200);
    }

    #[test]
    fn bake_multiline_text_draws_ink_on_multiple_rows() {
        let region = Region {
            x: 0,
            y: 0,
            width: 200,
            height: 120,
        };
        let mut bgra = vec![0u8; 200 * 120 * 4];
        let shapes = [Shape::Text {
            at: (20, 16),
            text: "AAA\nBBB".into(),
            color: Rgba::rgb(255, 255, 255),
            size: 24.0,
        }];
        bake(&mut bgra, region, &shapes);
        let row_ink = |y_range: std::ops::Range<usize>| -> usize {
            let mut count = 0;
            for y in y_range {
                for x in 0..200usize {
                    if bgra[(y * 200 + x) * 4 + 2] > 128 {
                        count += 1;
                    }
                }
            }
            count
        };
        assert!(row_ink(16..42) > 20, "first line should have rendered ink");
        assert!(row_ink(42..80) > 20, "second line should have rendered ink");
    }
}
