use crate::{capture::Region, i18n::Strings};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub const HISTORY_LIMIT: usize = 50;
const HISTORY_BYTES: usize = 32 * 1024 * 1024;

/// A later PointerMoved in the same input batch must not move either endpoint.
pub fn primary_event(input: &egui::InputState, pressed: bool) -> Option<(egui::Pos2, bool)> {
    input.events.iter().rev().find_map(|event| match event {
        egui::Event::PointerButton {
            button: egui::PointerButton::Primary,
            pos,
            pressed: down,
            modifiers,
        } if *down == pressed => Some((*pos, modifiers.shift)),
        _ => None,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlurKind {
    Soft,
    Mosaic,
    Heavy,
    Redact,
}

impl BlurKind {
    pub const ALL: [Self; 4] = [Self::Soft, Self::Mosaic, Self::Heavy, Self::Redact];

    pub fn radius(self) -> usize {
        match self {
            Self::Soft => BLUR_RADIUS,
            Self::Heavy => HEAVY_BLUR_RADIUS,
            Self::Mosaic | Self::Redact => 0,
        }
    }

    pub fn label_i18n(self, s: &Strings) -> &'static str {
        match self {
            Self::Soft => s.blur_soft(),
            Self::Mosaic => s.blur_mosaic(),
            Self::Heavy => s.blur_heavy(),
            Self::Redact => s.blur_redact(),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
        points: Arc<Vec<(i32, i32)>>,
        color: Rgba,
        width: f32,
    },
    Marker {
        points: Arc<Vec<(i32, i32)>>,
        color: Rgba,
        width: f32,
    },
    Text {
        at: (i32, i32),
        text: Arc<str>,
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
            Self::Blur { kind, .. } => kind.label_i18n(s),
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
            Self::Text { size, .. } => Some((*size / 5.0).clamp(1.6, 64.0)),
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

    pub fn redaction(&self) -> Option<Region> {
        match self {
            Self::Blur {
                a,
                b,
                kind: BlurKind::Redact,
            } => Some(norm_rect(*a, *b)),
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

/// Per-shape non-visual metadata (locking & grouping).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShapeMeta {
    #[serde(default)]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignMode {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
    DistributeH,
    DistributeV,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerOrder {
    Front,
    Forward,
    Backward,
    Back,
}

/// History and export snapshots share immutable geometry. Even indexed edits
/// have to pass through DerefMut, invalidating the derived data once.
#[derive(Clone, Debug, Default)]
pub struct Shapes {
    items: Arc<Vec<Shape>>,
    meta: Arc<Vec<ShapeMeta>>,
    analysis: OnceLock<Arc<Analysis>>,
}

#[derive(Debug)]
pub struct Analysis {
    pub signature: u64,
    pub keys: Vec<u64>,
    pub bounds: Vec<Option<Region>>,
    pub blurs: Vec<usize>,
    pub redactions: Vec<(usize, Region)>,
}

impl From<Vec<Shape>> for Shapes {
    fn from(items: Vec<Shape>) -> Self {
        let len = items.len();
        Self {
            items: Arc::new(items),
            meta: Arc::new(vec![ShapeMeta::default(); len]),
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
    pub fn from_parts(items: Vec<Shape>, mut meta: Vec<ShapeMeta>) -> Self {
        meta.resize(items.len(), ShapeMeta::default());
        Self {
            items: Arc::new(items),
            meta: Arc::new(meta),
            analysis: OnceLock::new(),
        }
    }

    pub fn meta(&self, idx: usize) -> ShapeMeta {
        self.meta.get(idx).copied().unwrap_or_default()
    }

    pub fn is_locked(&self, idx: usize) -> bool {
        self.meta(idx).locked
    }

    pub fn group_id(&self, idx: usize) -> Option<u64> {
        self.meta(idx).group_id
    }

    pub fn group_members(&self, group_id: u64) -> Vec<usize> {
        (0..self.items.len())
            .filter(|&i| self.group_id(i) == Some(group_id))
            .collect()
    }

    pub fn max_group_id(&self) -> u64 {
        (0..self.items.len())
            .filter_map(|i| self.group_id(i))
            .max()
            .unwrap_or(0)
    }

    pub fn set_meta(&mut self, idx: usize, meta: ShapeMeta) {
        if idx >= self.items.len() {
            return;
        }
        let len = self.items.len();
        let m = Arc::make_mut(&mut self.meta);
        if m.len() < len {
            m.resize(len, ShapeMeta::default());
        }
        m[idx] = meta;
    }

    pub fn push_with_meta(&mut self, shape: Shape, meta: ShapeMeta) {
        self.analysis.take();
        let items = Arc::make_mut(&mut self.items);
        let prev_len = items.len();
        items.push(shape);
        let m = Arc::make_mut(&mut self.meta);
        if m.len() != prev_len {
            m.resize(prev_len, ShapeMeta::default());
        }
        m.push(meta);
    }

    pub fn remove_with_meta(&mut self, idx: usize) -> (Shape, ShapeMeta) {
        self.analysis.take();
        let items = Arc::make_mut(&mut self.items);
        let prev_len = items.len();
        let shape = items.remove(idx);
        let m = Arc::make_mut(&mut self.meta);
        if m.len() != prev_len {
            m.resize(prev_len, ShapeMeta::default());
        }
        let meta = m.remove(idx);
        (shape, meta)
    }

    pub fn clear_with_meta(&mut self) {
        self.analysis.take();
        Arc::make_mut(&mut self.items).clear();
        Arc::make_mut(&mut self.meta).clear();
    }

    pub fn reorder(&mut self, order: &[usize]) {
        debug_assert_eq!(order.len(), self.items.len());
        let new_items = order.iter().map(|&i| self.items[i].clone()).collect();
        let new_meta = order.iter().map(|&i| self.meta(i)).collect();
        self.items = Arc::new(new_items);
        self.meta = Arc::new(new_meta);
        self.analysis.take();
    }

    pub fn meta_signature(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        self.items.len().hash(&mut h);
        for i in 0..self.items.len() {
            self.meta(i).hash(&mut h);
        }
        h.finish()
    }

    pub fn clone_snapshot(&self) -> Self {
        Self {
            items: self.items.clone(),
            meta: self.meta.clone(),
            analysis: OnceLock::new(),
        }
    }
    pub fn analysis(&self) -> &Analysis {
        use std::hash::{DefaultHasher, Hash, Hasher};
        self.analysis.get_or_init(|| {
            let mut keys = Vec::with_capacity(self.len());
            let mut bounds = Vec::with_capacity(self.len());
            let mut blurs = Vec::new();
            let mut redactions = Vec::new();
            for (i, shape) in self.iter().enumerate() {
                let mut hash = DefaultHasher::new();
                crate::studio::hash_shape(shape, &mut hash);
                keys.push(hash.finish());
                bounds.push(ink_bounds(shape));
                if let Some(area) = shape.redaction() {
                    redactions.push((i, area));
                } else if matches!(shape, Shape::Blur { .. }) {
                    blurs.push(i);
                }
            }
            let mut all = DefaultHasher::new();
            keys.hash(&mut all);
            Arc::new(Analysis {
                keys,
                bounds,
                blurs,
                redactions,
                signature: all.finish(),
            })
        })
    }

    pub fn hit(&self, p: (i32, i32), tolerance: f32, layout: TextLayout<'_>) -> Option<usize> {
        let info = self.analysis();
        // Redactions are always painted on top, regardless of insertion order.
        if let Some(&(index, _)) = info.redactions.iter().rev().find(|(_, r)| contains(*r, p)) {
            return Some(index);
        }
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
            for &(x, y) in points.iter() {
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
    canvas: Option<Region>,
    shapes: Shapes,
    next_number: u32,
    next_group_id: u64,
    selected: Option<usize>,
    selected_indices: Vec<usize>,
}

// Bound the retained geometry of both stacks. Count a shared stroke/string only
// once, even when it occurs in every snapshot. Derived analysis is disposable.
fn trim_history(near: &mut Vec<Snapshot>, other: &mut Vec<Snapshot>, mut budget: usize) {
    let mut seen = std::collections::HashSet::new();
    let mut added = Vec::new();
    for stack in [near, other] {
        let mut keep = 0;
        for entry in stack.iter().rev().take(HISTORY_LIMIT) {
            let mut bytes = size_of::<Snapshot>()
                + entry.shapes.capacity() * (size_of::<Shape>() + size_of::<ShapeMeta>());
            added.clear();
            for shape in entry.shapes.iter() {
                let (ptr, size) = match shape {
                    Shape::Pen { points, .. } | Shape::Marker { points, .. } => (
                        Arc::as_ptr(points).cast::<u8>(),
                        points.capacity() * size_of::<(i32, i32)>() + size_of::<Vec<(i32, i32)>>(),
                    ),
                    Shape::Text { text, .. } => (text.as_ptr(), text.len()),
                    _ => continue,
                };
                if seen.insert(ptr) {
                    added.push(ptr);
                    bytes += size + 2 * size_of::<usize>(); // Arc counters
                }
            }
            if bytes > budget {
                for ptr in &added {
                    seen.remove(ptr);
                }
                break;
            }
            budget -= bytes;
            keep += 1;
        }
        stack.drain(..stack.len() - keep);
    }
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
    pub selected_indices: Vec<usize>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    pub canvas: Option<Region>,
    drag_start: Option<(Vec<usize>, Snapshot)>,
    pub next_number: u32,
    pub next_group_id: u64,
    pub draft: Option<Shape>,
    pub text: String,
    pub text_at: Option<(i32, i32)>,
    text_anchor_y: Option<i32>,
    pub editing_text_index: Option<usize>,
    pub text_session_id: u64,
    pub custom: [Option<Rgba>; 8],
    pub custom_open: bool,
    prop_coalesce_key: Option<Vec<usize>>,
    copied_shapes: Vec<(Shape, ShapeMeta)>,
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
            selected_indices: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            canvas: None,
            drag_start: None,
            next_number: 1,
            next_group_id: 1,
            draft: None,
            text: String::new(),
            text_at: None,
            text_anchor_y: None,
            editing_text_index: None,
            text_session_id: 0,
            custom: [None; 8],
            custom_open: false,
            prop_coalesce_key: None,
            copied_shapes: Vec::new(),
            paste_count: 0,
        }
    }
}

impl Editor {
    pub fn clear_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.drag_start = None;
        self.prop_coalesce_key = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn current_snapshot(&self) -> Snapshot {
        Snapshot {
            canvas: self.canvas,
            shapes: self.shapes.clone_snapshot(),
            next_number: self.next_number,
            next_group_id: self.next_group_id,
            selected: self.selected,
            selected_indices: self.selected_indices(),
        }
    }

    pub fn record_snapshot(&mut self) {
        self.finish_drag();
        self.push_history(self.current_snapshot());
    }

    fn push_history(&mut self, snapshot: Snapshot) {
        self.prop_coalesce_key = None;
        self.undo_stack.push(snapshot);
        self.redo_stack.clear();
        trim_history(&mut self.undo_stack, &mut self.redo_stack, HISTORY_BYTES);
    }

    // A drag is a preview until release. Returning to the origin must not
    // discard redo entries or evict the oldest undo entry at the history limit.
    pub fn begin_drag(&mut self, index: usize) {
        self.begin_drag_many(vec![index]);
    }

    pub fn begin_drag_many(&mut self, indices: Vec<usize>) {
        self.finish_drag();
        self.drag_start = Some((indices, self.current_snapshot()));
    }

    pub fn finish_drag(&mut self) {
        if let Some((indices, before)) = self.drag_start.take()
            && indices
                .iter()
                .any(|&idx| before.shapes.get(idx) != self.shapes.get(idx))
        {
            self.push_history(before);
        }
    }

    pub fn break_coalesce(&mut self) {
        self.prop_coalesce_key = None;
    }

    fn record_coalesced_prop(&mut self, indices: &[usize]) {
        if self.prop_coalesce_key.as_deref() != Some(indices) {
            self.record_snapshot();
            self.prop_coalesce_key = Some(indices.to_vec());
        }
    }

    /// Canonical sorted, deduplicated valid selection indices.
    /// Respects direct `self.selected` writes used in older tests.
    pub fn selected_indices(&self) -> Vec<usize> {
        let len = self.shapes.len();
        let mut out: Vec<usize> = self
            .selected_indices
            .iter()
            .copied()
            .filter(|&i| i < len)
            .collect();
        if let Some(p) = self.selected.filter(|&i| i < len) {
            if out.is_empty() {
                out.push(p);
            } else if !out.contains(&p) {
                // Direct `self.selected = Some(x)` assignment without updating `selected_indices`.
                out = vec![p];
            }
        } else if !out.is_empty() {
            // Direct `self.selected = None` assignment.
            out.clear();
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn is_selected(&self, idx: usize) -> bool {
        self.selected_indices().contains(&idx)
    }

    pub fn selection_count(&self) -> usize {
        self.selected_indices().len()
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.selected_indices.clear();
        self.prop_coalesce_key = None;
    }

    fn expand_group(&self, idx: usize) -> Vec<usize> {
        if idx >= self.shapes.len() {
            return Vec::new();
        }
        if let Some(gid) = self.shapes.group_id(idx) {
            let members = self.shapes.group_members(gid);
            if !members.is_empty() {
                return members;
            }
        }
        vec![idx]
    }

    pub fn set_selection(&mut self, mut indices: Vec<usize>, primary: Option<usize>) {
        let len = self.shapes.len();
        indices.retain(|&i| i < len);
        indices.sort_unstable();
        indices.dedup();
        self.selected_indices = indices;
        self.selected = primary
            .filter(|p| self.selected_indices.contains(p))
            .or_else(|| self.selected_indices.last().copied());
        self.prop_coalesce_key = None;
        self.sync_tool_from_primary();
    }

    fn sync_tool_from_primary(&mut self) {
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

    pub fn active_color(&self) -> Rgba {
        if self.text_at.is_some() {
            return self.color;
        }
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
        let Some(idx) = idx.filter(|&i| i < self.shapes.len()) else {
            self.clear_selection();
            return;
        };
        let members = self.expand_group(idx);
        self.set_selection(members, Some(idx));
    }

    /// Shift+click toggle: adds or removes the shape (and its whole group if grouped).
    pub fn toggle_select_shape_index(&mut self, idx: usize) {
        if idx >= self.shapes.len() {
            return;
        }
        let target = self.expand_group(idx);
        let mut current = self.selected_indices();
        let all_present = target.iter().all(|t| current.contains(t));
        if all_present {
            current.retain(|i| !target.contains(i));
            let next_primary = self.selected.filter(|p| current.contains(p));
            self.set_selection(current, next_primary);
        } else {
            current.extend(target);
            self.set_selection(current, Some(idx));
        }
    }

    pub fn select_all(&mut self) -> bool {
        if self.shapes.is_empty() {
            return false;
        }
        let all: Vec<usize> = (0..self.shapes.len()).collect();
        let last = all.last().copied();
        self.tool = Tool::Select;
        self.set_selection(all, last);
        true
    }

    pub fn is_locked(&self, idx: usize) -> bool {
        self.shapes.is_locked(idx)
    }

    /// Returns `(any_locked, all_locked)` for the current selection.
    pub fn selection_locked_state(&self) -> (bool, bool) {
        let sel = self.selected_indices();
        if sel.is_empty() {
            return (false, false);
        }
        let locked_count = sel.iter().filter(|&&i| self.shapes.is_locked(i)).count();
        (locked_count > 0, locked_count == sel.len())
    }

    pub fn unlocked_selected_indices(&self) -> Vec<usize> {
        self.selected_indices()
            .into_iter()
            .filter(|&i| !self.shapes.is_locked(i))
            .collect()
    }

    pub fn set_selected_locked(&mut self, locked: bool) -> bool {
        let sel = self.selected_indices();
        if sel.is_empty() || sel.iter().all(|&i| self.shapes.is_locked(i) == locked) {
            return false;
        }
        self.record_snapshot();
        for i in sel {
            let mut m = self.shapes.meta(i);
            m.locked = locked;
            self.shapes.set_meta(i, m);
        }
        true
    }

    pub fn toggle_lock_selected(&mut self) -> bool {
        let (_, all_locked) = self.selection_locked_state();
        self.set_selected_locked(!all_locked)
    }

    pub fn can_group_selected(&self) -> bool {
        let sel = self.selected_indices();
        if sel.len() < 2 {
            return false;
        }
        let first_group = self.shapes.group_id(sel[0]);
        !(first_group.is_some()
            && sel
                .iter()
                .all(|&i| self.shapes.group_id(i) == first_group))
    }

    pub fn can_ungroup_selected(&self) -> bool {
        self.selected_indices()
            .iter()
            .any(|&i| self.shapes.group_id(i).is_some())
    }

    pub fn group_selected(&mut self) -> bool {
        if !self.can_group_selected() {
            return false;
        }
        let sel = self.selected_indices();
        self.record_snapshot();
        let gid = self.next_group_id.max(1);
        self.next_group_id = gid.saturating_add(1);
        for i in sel {
            let mut m = self.shapes.meta(i);
            m.group_id = Some(gid);
            self.shapes.set_meta(i, m);
        }
        true
    }

    pub fn ungroup_selected(&mut self) -> bool {
        if !self.can_ungroup_selected() {
            return false;
        }
        let sel = self.selected_indices();
        let mut group_ids: Vec<u64> = sel
            .iter()
            .filter_map(|&i| self.shapes.group_id(i))
            .collect();
        group_ids.sort_unstable();
        group_ids.dedup();
        self.record_snapshot();
        for i in 0..self.shapes.len() {
            if let Some(gid) = self.shapes.group_id(i)
                && group_ids.contains(&gid)
            {
                let mut m = self.shapes.meta(i);
                m.group_id = None;
                self.shapes.set_meta(i, m);
            }
        }
        true
    }

    pub fn nudge_selected(&mut self, dx: i32, dy: i32) -> bool {
        if dx == 0 && dy == 0 {
            return false;
        }
        let movable = self.unlocked_selected_indices();
        if movable.is_empty() {
            return false;
        }
        self.record_snapshot();
        for i in movable {
            translate_shape(&mut self.shapes[i], dx, dy);
        }
        true
    }

    /// Align or distribute selected shapes/groups as a single undo step.
    /// Locked shapes (and groups containing a locked shape) stay anchored.
    pub fn align_selected(
        &mut self,
        mode: AlignMode,
        text_layout: Option<TextLayout<'_>>,
        canvas: Option<Region>,
    ) -> bool {
        let sel = self.selected_indices();
        if sel.is_empty() {
            return false;
        }
        let bounds_of = |shape: &Shape| -> Option<Region> {
            match text_layout {
                Some(tl) => shape_bounds(shape, tl),
                None => shape_approx_bounds(shape),
            }
        };

        // Partition selection into units: each distinct group_id is one unit so internal layout stays intact.
        struct Unit {
            indices: Vec<usize>,
            bounds: Region,
            locked: bool,
        }
        let mut units: Vec<Unit> = Vec::new();
        let mut group_map: HashMap<u64, usize> = HashMap::new();
        for idx in sel {
            let Some(b) = bounds_of(&self.shapes[idx]) else {
                continue;
            };
            let locked = self.shapes.is_locked(idx);
            if let Some(gid) = self.shapes.group_id(idx) {
                if let Some(&u_idx) = group_map.get(&gid) {
                    let u = &mut units[u_idx];
                    u.indices.push(idx);
                    u.bounds = union_region(u.bounds, b);
                    u.locked |= locked;
                } else {
                    group_map.insert(gid, units.len());
                    units.push(Unit {
                        indices: vec![idx],
                        bounds: b,
                        locked,
                    });
                }
            } else {
                units.push(Unit {
                    indices: vec![idx],
                    bounds: b,
                    locked,
                });
            }
        }
        if units.is_empty() {
            return false;
        }

        let mut moves: Vec<(usize, i32, i32)> = Vec::new();
        match mode {
            AlignMode::DistributeH | AlignMode::DistributeV => {
                if units.len() < 3 {
                    return false;
                }
                let horizontal = mode == AlignMode::DistributeH;
                let mut order: Vec<usize> = (0..units.len()).collect();
                order.sort_by_key(|&u| {
                    let r = units[u].bounds;
                    if horizontal {
                        r.x * 2 + r.width as i32
                    } else {
                        r.y * 2 + r.height as i32
                    }
                });
                let first = units[order[0]].bounds;
                let last = units[*order.last().unwrap()].bounds;
                let total_span = if horizontal {
                    (last.x + last.width as i32) - first.x
                } else {
                    (last.y + last.height as i32) - first.y
                };
                let sum_sizes: i32 = order
                    .iter()
                    .map(|&u| {
                        if horizontal {
                            units[u].bounds.width as i32
                        } else {
                            units[u].bounds.height as i32
                        }
                    })
                    .sum();
                let gap = (total_span - sum_sizes) as f32 / (order.len() - 1) as f32;
                let mut cursor = if horizontal {
                    (first.x + first.width as i32) as f32 + gap
                } else {
                    (first.y + first.height as i32) as f32 + gap
                };
                for &u_idx in &order[1..order.len() - 1] {
                    let u = &units[u_idx];
                    let target = cursor.round() as i32;
                    let (dx, dy) = if horizontal {
                        (target - u.bounds.x, 0)
                    } else {
                        (0, target - u.bounds.y)
                    };
                    if !u.locked && (dx != 0 || dy != 0) {
                        for &idx in &u.indices {
                            moves.push((idx, dx, dy));
                        }
                    }
                    cursor += if horizontal {
                        u.bounds.width as f32 + gap
                    } else {
                        u.bounds.height as f32 + gap
                    };
                }
            }
            _ => {
                let target_frame = if units.len() >= 2 {
                    units
                        .iter()
                        .map(|u| u.bounds)
                        .reduce(union_region)
                        .unwrap()
                } else if let Some(c) = canvas.filter(|c| c.width > 0 && c.height > 0) {
                    c
                } else {
                    return false;
                };
                let ref_left = target_frame.x;
                let ref_right = target_frame.x + target_frame.width as i32;
                let ref_cx = target_frame.x as f32 + target_frame.width as f32 * 0.5;
                let ref_top = target_frame.y;
                let ref_bottom = target_frame.y + target_frame.height as i32;
                let ref_cy = target_frame.y as f32 + target_frame.height as f32 * 0.5;

                for u in &units {
                    if u.locked {
                        continue;
                    }
                    let b = u.bounds;
                    let (dx, dy) = match mode {
                        AlignMode::Left => (ref_left - b.x, 0),
                        AlignMode::CenterH => {
                            let cx = b.x as f32 + b.width as f32 * 0.5;
                            ((ref_cx - cx).round() as i32, 0)
                        }
                        AlignMode::Right => (ref_right - (b.x + b.width as i32), 0),
                        AlignMode::Top => (0, ref_top - b.y),
                        AlignMode::CenterV => {
                            let cy = b.y as f32 + b.height as f32 * 0.5;
                            (0, (ref_cy - cy).round() as i32)
                        }
                        AlignMode::Bottom => (0, ref_bottom - (b.y + b.height as i32)),
                        AlignMode::DistributeH | AlignMode::DistributeV => unreachable!(),
                    };
                    if dx != 0 || dy != 0 {
                        for &idx in &u.indices {
                            moves.push((idx, dx, dy));
                        }
                    }
                }
            }
        }

        if moves.is_empty() {
            return false;
        }
        self.record_snapshot();
        for (idx, dx, dy) in moves {
            translate_shape(&mut self.shapes[idx], dx, dy);
        }
        true
    }

    pub fn reorder_selected(&mut self, order: LayerOrder) -> bool {
        let sel = self.selected_indices();
        let len = self.shapes.len();
        if sel.is_empty() || len < 2 || sel.len() == len {
            return false;
        }
        let mut is_sel = vec![false; len];
        for &i in &sel {
            is_sel[i] = true;
        }
        let mut perm: Vec<usize> = (0..len).collect();
        match order {
            LayerOrder::Front => {
                perm.retain(|&i| !is_sel[i]);
                perm.extend(sel.iter().copied());
            }
            LayerOrder::Back => {
                let mut next = sel.clone();
                next.extend((0..len).filter(|&i| !is_sel[i]));
                perm = next;
            }
            LayerOrder::Forward => {
                for pos in (0..len - 1).rev() {
                    if is_sel[perm[pos]] && !is_sel[perm[pos + 1]] {
                        perm.swap(pos, pos + 1);
                    }
                }
            }
            LayerOrder::Backward => {
                for pos in 1..len {
                    if is_sel[perm[pos]] && !is_sel[perm[pos - 1]] {
                        perm.swap(pos, pos - 1);
                    }
                }
            }
        }
        if perm.iter().enumerate().all(|(new_i, &old_i)| new_i == old_i) {
            return false;
        }
        let old_primary = self.selected;
        self.record_snapshot();
        self.shapes.reorder(&perm);
        let mut new_sel = Vec::with_capacity(sel.len());
        let mut new_primary = None;
        for (new_i, &old_i) in perm.iter().enumerate() {
            if is_sel[old_i] {
                new_sel.push(new_i);
                if old_primary == Some(old_i) {
                    new_primary = Some(new_i);
                }
            }
        }
        self.set_selection(new_sel, new_primary);
        true
    }

    pub fn select_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.prop_coalesce_key = None;
        if tool != Tool::Select {
            self.clear_selection();
        }
        if tool.is_shape() {
            self.shape_tool = tool;
        }
    }

    pub fn select_shape(&mut self, tool: Tool) {
        if tool.is_shape() {
            self.shape_tool = tool;
            self.tool = tool;
            self.clear_selection();
        }
    }

    pub fn select_blur(&mut self, kind: BlurKind) {
        self.blur = kind;
        let targets: Vec<usize> = self
            .unlocked_selected_indices()
            .into_iter()
            .filter(|&i| self.shapes[i].blur_kind().is_some())
            .collect();
        if !targets.is_empty() {
            if targets
                .iter()
                .any(|&i| self.shapes[i].blur_kind() != Some(kind))
            {
                self.record_snapshot();
                for i in targets {
                    self.shapes[i].set_blur_kind(kind);
                }
            }
            return;
        }
        if self.selection_count() > 0 {
            return;
        }
        self.tool = Tool::Blur;
        self.clear_selection();
    }

    pub fn apply_color(&mut self, color: Rgba) {
        if self.text_at.is_some() {
            self.color = color;
            return;
        }
        let targets: Vec<usize> = self
            .unlocked_selected_indices()
            .into_iter()
            .filter(|&i| self.shapes[i].color().is_some())
            .collect();
        if !targets.is_empty() {
            let primary_is_marker = self
                .selected
                .and_then(|i| self.shapes.get(i))
                .is_some_and(|sh| matches!(sh, Shape::Marker { .. }));
            if primary_is_marker {
                self.marker_color = color;
            } else {
                self.color = color;
            }
            self.record_coalesced_prop(&targets);
            for i in targets {
                self.shapes[i].set_color(color);
            }
        } else if self.selection_count() == 0 {
            if self.tool == Tool::Marker {
                self.marker_color = color;
            } else {
                self.color = color;
            }
        }
    }

    pub fn set_next_number(&mut self, n: u32) {
        self.next_number = n.clamp(1, 999);
    }

    pub fn apply_number(&mut self, n: u32) {
        let clamped = n.clamp(1, 999);
        let targets: Vec<usize> = self
            .unlocked_selected_indices()
            .into_iter()
            .filter(|&i| matches!(self.shapes[i], Shape::Number { .. }))
            .collect();
        if !targets.is_empty() {
            self.record_coalesced_prop(&targets);
            for i in targets {
                self.shapes[i].set_number_value(clamped);
            }
        } else if self.selection_count() == 0 {
            self.next_number = clamped;
        }
    }

    pub fn apply_number_size(&mut self, size: f32) {
        let clamped = size.clamp(NUMBER_MIN_SIZE, NUMBER_MAX_SIZE);
        self.number_size = clamped;
        let targets: Vec<usize> = self
            .unlocked_selected_indices()
            .into_iter()
            .filter(|&i| matches!(self.shapes[i], Shape::Number { .. }))
            .collect();
        if !targets.is_empty() {
            self.record_coalesced_prop(&targets);
            for i in targets {
                self.shapes[i].set_number_size(clamped);
            }
        }
    }

    pub fn reset_selected_angle(&mut self) {
        let targets: Vec<usize> = self
            .unlocked_selected_indices()
            .into_iter()
            .filter(|&i| self.shapes[i].angle().is_some_and(|a| a.abs() > 1e-4))
            .collect();
        if !targets.is_empty() {
            self.record_snapshot();
            for i in targets {
                self.shapes[i].set_angle(0.0);
            }
        }
    }

    pub fn apply_filled(&mut self, filled: bool) {
        self.filled = filled;
        let targets: Vec<usize> = self
            .unlocked_selected_indices()
            .into_iter()
            .filter(|&i| self.shapes[i].filled().is_some())
            .collect();
        if !targets.is_empty() {
            self.record_coalesced_prop(&targets);
            for i in targets {
                self.shapes[i].set_filled(filled);
            }
        }
    }

    pub fn text_size(&self) -> f32 {
        (self.width * 5.0).clamp(8.0, 320.0)
    }

    #[cfg(test)]
    pub fn begin_text(&mut self, at: (i32, i32)) {
        self.editing_text_index = None;
        self.clear_selection();
        self.text_anchor_y = None;
        self.text_at = Some(at);
        self.text.clear();
        self.text_session_id = self.text_session_id.wrapping_add(1);
    }

    /// Start a new text annotation whose left-middle point is aligned with `click`.
    pub fn begin_text_centered(&mut self, click: (i32, i32), text_layout: TextLayout<'_>) {
        self.editing_text_index = None;
        self.clear_selection();
        self.text_anchor_y = Some(click.1);
        self.text_at = Some(text_layout.left_middle_origin(click, self.text_size()));
        self.text.clear();
        self.text_session_id = self.text_session_id.wrapping_add(1);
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
        if self.shapes.is_locked(idx) {
            return;
        }
        if let Some(Shape::Text {
            at,
            text,
            color,
            size,
        }) = self.shapes.get(idx).cloned()
        {
            self.color = color;
            self.width = (size / 5.0).clamp(1.6, 64.0);
            self.text = text.to_string();
            self.text_anchor_y = None;
            self.text_at = Some(at);
            self.editing_text_index = Some(idx);
            self.text_session_id = self.text_session_id.wrapping_add(1);
            self.clear_selection();
        }
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = width;
        let targets: Vec<usize> = self
            .unlocked_selected_indices()
            .into_iter()
            .filter(|&i| self.shapes[i].stroke_width().is_some())
            .collect();
        if !targets.is_empty() {
            self.record_coalesced_prop(&targets);
            for i in targets {
                self.shapes[i].set_stroke_width(width);
            }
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
        let sel = self.selected_indices();
        if sel.is_empty() {
            self.clear_selection();
            return false;
        }
        let removable: Vec<usize> = sel
            .iter()
            .copied()
            .filter(|&i| !self.shapes.is_locked(i))
            .collect();
        if removable.is_empty() {
            return false;
        }
        self.record_snapshot();
        let mut removed_number = false;
        for &idx in removable.iter().rev() {
            let (removed, _) = self.shapes.remove_with_meta(idx);
            if matches!(removed, Shape::Number { .. }) {
                removed_number = true;
            }
        }
        let remaining_locked: Vec<usize> = sel
            .into_iter()
            .filter(|i| !removable.contains(i))
            .map(|i| i - removable.iter().filter(|&&r| r < i).count())
            .collect();
        if remaining_locked.is_empty() {
            self.clear_selection();
        } else {
            let primary = remaining_locked.last().copied();
            self.set_selection(remaining_locked, primary);
        }
        if removed_number {
            self.recompute_next_number();
        }
        true
    }

    fn insert_copies(
        &mut self,
        sources: Vec<(Shape, ShapeMeta)>,
        offset: i32,
        canvas: Option<Region>,
    ) {
        let mut group_remap: HashMap<u64, u64> = HashMap::new();
        let mut copies: Vec<(Shape, ShapeMeta)> = Vec::with_capacity(sources.len());
        let union = sources
            .iter()
            .filter_map(|(sh, _)| shape_approx_bounds(sh))
            .reduce(union_region);
        let (dx, dy) = match (canvas.filter(|c| c.width > 0 && c.height > 0), union) {
            (Some(bounds), Some(sb)) => (
                fit_axis_into_bounds(sb.x, sb.width, offset, bounds.x, bounds.width),
                fit_axis_into_bounds(sb.y, sb.height, offset, bounds.y, bounds.height),
            ),
            _ => (offset, offset),
        };
        for (mut shape, mut meta) in sources {
            translate_shape(&mut shape, dx, dy);
            if let Shape::Number { n, .. } = &mut shape {
                *n = self.next_number;
                self.next_number = self.next_number.saturating_add(1);
            }
            meta.locked = false;
            if let Some(old_gid) = meta.group_id {
                let new_gid = *group_remap.entry(old_gid).or_insert_with(|| {
                    let g = self.next_group_id.max(1);
                    self.next_group_id = g.saturating_add(1);
                    g
                });
                meta.group_id = Some(new_gid);
            }
            copies.push((shape, meta));
        }
        let start_idx = self.shapes.len();
        for (shape, meta) in copies {
            self.shapes.push_with_meta(shape, meta);
        }
        let new_indices: Vec<usize> = (start_idx..self.shapes.len()).collect();
        let primary = new_indices.last().copied();
        self.set_selection(new_indices, primary);
    }

    pub fn duplicate_selected_in(&mut self, canvas: Option<Region>) -> bool {
        let sel = self.selected_indices();
        if sel.is_empty() {
            return false;
        }
        let sources: Vec<(Shape, ShapeMeta)> = sel
            .iter()
            .map(|&i| (self.shapes[i].clone(), self.shapes.meta(i)))
            .collect();
        self.record_snapshot();
        self.insert_copies(sources, 16, canvas);
        true
    }

    pub fn has_copied_shape(&self) -> bool {
        !self.copied_shapes.is_empty()
    }

    pub fn clear_copied_shape(&mut self) {
        self.copied_shapes.clear();
        self.paste_count = 0;
    }

    pub fn translate_copied_shape(&mut self, dx: i32, dy: i32) {
        for (shape, _) in &mut self.copied_shapes {
            translate_shape(shape, dx, dy);
        }
    }

    pub fn copy_selected(&mut self) -> bool {
        let sel = self.selected_indices();
        if sel.is_empty() {
            return false;
        }
        self.copied_shapes = sel
            .iter()
            .map(|&i| (self.shapes[i].clone(), self.shapes.meta(i)))
            .collect();
        self.paste_count = 0;
        true
    }

    #[cfg(test)]
    pub fn paste_copied(&mut self) -> bool {
        self.paste_copied_in(None)
    }

    pub fn paste_copied_in(&mut self, canvas: Option<Region>) -> bool {
        if self.copied_shapes.is_empty() {
            return false;
        }
        let sources = self.copied_shapes.clone();
        self.record_snapshot();
        self.paste_count = self.paste_count.saturating_add(1);
        let offset = self.paste_count.saturating_mul(16);
        self.tool = Tool::Select;
        self.insert_copies(sources, offset, canvas);
        true
    }

    pub fn clear_all(&mut self) {
        if self.shapes.is_empty() {
            return;
        }
        self.record_snapshot();
        self.shapes.clear_with_meta();
        self.clear_selection();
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
        self.finish_drag();
        self.prop_coalesce_key = None;
        if let Some(prev) = self.undo_stack.pop() {
            let cur = self.current_snapshot();
            self.redo_stack.push(cur);
            self.restore_snapshot(prev);
            trim_history(&mut self.redo_stack, &mut self.undo_stack, HISTORY_BYTES);
        }
    }

    pub fn redo(&mut self) {
        self.finish_drag();
        self.prop_coalesce_key = None;
        if let Some(next) = self.redo_stack.pop() {
            let cur = self.current_snapshot();
            self.undo_stack.push(cur);
            self.restore_snapshot(next);
            trim_history(&mut self.undo_stack, &mut self.redo_stack, HISTORY_BYTES);
        }
    }

    fn restore_snapshot(&mut self, snapshot: Snapshot) {
        if let (Some(from), Some(to)) = (self.canvas, snapshot.canvas)
            && from != to
        {
            self.translate_copied_shape(from.x - to.x, from.y - to.y);
        }
        self.canvas = snapshot.canvas;
        self.shapes = snapshot.shapes;
        self.next_number = snapshot.next_number;
        self.next_group_id = snapshot.next_group_id;
        let len = self.shapes.len();
        let mut indices: Vec<usize> = snapshot
            .selected_indices
            .into_iter()
            .filter(|&i| i < len)
            .collect();
        let primary = snapshot.selected.filter(|&i| i < len);
        if indices.is_empty()
            && let Some(p) = primary
        {
            indices.push(p);
        }
        self.selected_indices = indices;
        self.selected = primary.or_else(|| self.selected_indices.last().copied());
    }

    pub fn push(&mut self, shape: Shape) {
        self.record_snapshot();
        self.shapes.push_with_meta(shape, ShapeMeta::default());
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
        self.clear_selection();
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
                points: Arc::new(vec![at]),
                color,
                width,
            },
            Tool::Marker => Shape::Marker {
                points: Arc::new(vec![at]),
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

    #[cfg(test)]
    pub fn extend_with_shift(&mut self, at: (i32, i32), shift: bool) {
        self.update_draft(at, shift, false);
    }

    pub fn update_draft(&mut self, at: (i32, i32), shift: bool, released: bool) {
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
                let points = Arc::make_mut(points);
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
                    // Thin intermediate samples, never the final distinct pixel.
                    let dx = target.0.abs_diff(last.0);
                    let dy = target.1.abs_diff(last.1);
                    if target != last && (released || dx.max(dy) >= 2) {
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
                let last = self.shapes.len() - 1;
                self.set_selection(vec![last], Some(last));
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
        let text: Arc<str> = text.trim().into();
        if let Some(idx) = editing_idx {
            if idx < self.shapes.len() {
                if text.is_empty() {
                    self.record_snapshot();
                    self.shapes.remove_with_meta(idx);
                    self.clear_selection();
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
                    self.select_shape_index(Some(idx));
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
        let last = self.shapes.len() - 1;
        self.set_selection(vec![last], Some(last));
    }
}

pub fn union_region(a: Region, b: Region) -> Region {
    let min_x = a.x.min(b.x);
    let min_y = a.y.min(b.y);
    let max_x = (a.x + a.width as i32).max(b.x + b.width as i32);
    let max_y = (a.y + a.height as i32).max(b.y + b.height as i32);
    Region {
        x: min_x,
        y: min_y,
        width: (max_x - min_x).max(0) as u32,
        height: (max_y - min_y).max(0) as u32,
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

fn contains(r: Region, p: (i32, i32)) -> bool {
    p.0 >= r.x && p.0 < r.x + r.width as i32 && p.1 >= r.y && p.1 < r.y + r.height as i32
}

pub fn hit_text(shapes: &[Shape], p: (i32, i32), text_layout: TextLayout<'_>) -> Option<usize> {
    if shapes
        .iter()
        .filter_map(Shape::redaction)
        .any(|r| contains(r, p))
    {
        return None;
    }
    shapes.iter().enumerate().rev().find_map(|(index, shape)| {
        let b = text_layout.bounds(shape)?;
        contains(b, p).then_some(index)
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
            for &(x, y) in points.iter() {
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
            for pt in Arc::make_mut(points) {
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
                for pt in Arc::make_mut(points) {
                    let tx = (pt.0 - orig_r.x) as f32 / ow;
                    let ty = (pt.1 - orig_r.y) as f32 / oh;
                    pt.0 = (na.0 as f32 + tx * nw).round() as i32;
                    pt.1 = (na.1 as f32 + ty * nh).round() as i32;
                }
            }
        }
        Shape::Text { .. } => {
            if let Some(orig_r) = text_layout.bounds(origin) {
                let (na, nb) = resize_region_by_handle(orig_r, handle, dx, dy);
                let ow = (orig_r.width as f32).max(8.0);
                let oh = (orig_r.height as f32).max(8.0);
                let nw = (nb.0 - na.0).max(10) as f32;
                let nh = (nb.1 - na.1).max(10) as f32;
                let rx = nw / ow;
                let ry = nh / oh;
                let raw_ratio = if (rx - 1.0).abs() > (ry - 1.0).abs() {
                    rx
                } else {
                    ry
                };
                let ratio = raw_ratio.clamp(0.25, 6.0);
                if let Shape::Text { size, .. } = &mut out {
                    *size = (*size * ratio).clamp(8.0, 320.0);
                }
                let anchor_right = matches!(handle, ShapeHandle::TopLeft | ShapeHandle::BottomLeft);
                let anchor_bottom = matches!(handle, ShapeHandle::TopLeft | ShapeHandle::TopRight);
                if (anchor_right || anchor_bottom)
                    && let Some(new_r) = text_layout.bounds(&out)
                {
                    let orig_right = orig_r.x + orig_r.width as i32;
                    let orig_bottom = orig_r.y + orig_r.height as i32;
                    let new_right = new_r.x + new_r.width as i32;
                    let new_bottom = new_r.y + new_r.height as i32;
                    if let Shape::Text { at, .. } = &mut out {
                        if anchor_right {
                            at.0 += orig_right - new_right;
                        }
                        if anchor_bottom {
                            at.1 += orig_bottom - new_bottom;
                        }
                    }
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
    // Blur premultiplied channels so hidden RGB cannot bleed into visible pixels.
    let transparent = crate::album::has_alpha(bgra);
    if transparent {
        for px in bgra.as_chunks_mut::<4>().0 {
            let a = u16::from(px[3]);
            for channel in &mut px[..3] {
                *channel = ((u16::from(*channel) * a + 127) / 255) as u8;
            }
        }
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
    if transparent {
        for px in bgra.as_chunks_mut::<4>().0 {
            let a = u16::from(px[3]).max(1);
            for channel in &mut px[..3] {
                *channel = ((u16::from(*channel) * 255 + a / 2) / a) as u8;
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
    let redactions: Vec<_> = shapes
        .iter()
        .filter_map(Shape::redaction)
        .map(|r| map_region(r, origin, scale))
        .collect();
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
                if *kind == BlurKind::Redact {
                    continue;
                }
                let r = map_region(norm_rect(*a, *b), origin, scale);
                // Never let a filter spread hidden source pixels into adjacent output.
                let pad = kind.radius() as i32;
                let window = expand(r, pad);
                for &mask in &redactions {
                    if let Some(area) = crate::app::intersect(window, mask) {
                        redact(bgra, width, height, area);
                    }
                }
                apply_blur(bgra, width, height, r, *kind, scale);
                if capture_blurs {
                    patches.push(copy_patch(bgra, width, height, r));
                }
            }
        }
    }
    // Final pass: no later annotation, transparency or filter can alter the mask.
    for area in redactions {
        redact(bgra, width, height, area);
    }
    patches
}

pub fn redact(bgra: &mut [u8], width: i32, height: i32, area: Region) {
    fill_rect(bgra, width, height, area, Rgba::rgb(0, 0, 0));
}

fn map_region(r: Region, origin: (i32, i32), scale: i32) -> Region {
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
    match kind {
        BlurKind::Redact => redact(bgra, width, height, r),
        BlurKind::Mosaic => {
            let block = if scale <= 1 { MOSAIC_BLOCK } else { 3 };
            pixelate_region(bgra, width, height, r, block);
        }
        BlurKind::Soft | BlurKind::Heavy if scale <= 1 => {
            blur_region(bgra, width, height, r, kind.radius());
        }
        BlurKind::Soft | BlurKind::Heavy => {
            blur_region(bgra, width, height, r, 1);
            if kind == BlurKind::Heavy {
                blur_region(bgra, width, height, r, 1);
            }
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
    blend_over(&mut bgra[i..i + 4], color, alpha);
}

fn put(bgra: &mut [u8], width: i32, height: i32, x: i32, y: i32, color: Rgba) {
    if x < 0 || y < 0 || x >= width || y >= height || color.a == 0 {
        return;
    }
    let i = (y as usize * width as usize + x as usize) * 4;
    blend_over(&mut bgra[i..i + 4], color, u32::from(color.a));
}

/// Source-over on straight BGRA. `a` includes coverage and is nonzero.
fn blend_over(dst: &mut [u8], color: Rgba, a: u32) {
    if a == 255 {
        dst.copy_from_slice(&[color.b, color.g, color.r, 255]);
        return;
    }
    let background = u32::from(dst[3]) * (255 - a);
    let foreground = a * 255;
    let total = foreground + background;
    let src = [color.b, color.g, color.r];
    for c in 0..3 {
        dst[c] = ((u32::from(src[c]) * foreground + u32::from(dst[c]) * background) / total) as u8;
    }
    dst[3] = ((total + 127) / 255) as u8;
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
            let i = ((y0 as usize + y) * width as usize + (x0 as usize + x)) * 4;
            blend_over(&mut bgra[i..i + 4], color, a);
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
                    let mut alpha = 0u32;
                    let mut count = 0u32;
                    for y in top..bottom {
                        for x in left..right {
                            let i = y as usize * stride + x as usize * 4;
                            for (c, sum) in sums.iter_mut().enumerate() {
                                *sum += u32::from(bgra[i + c]) * u32::from(bgra[i + 3]);
                            }
                            alpha += u32::from(bgra[i + 3]);
                            count += 1;
                        }
                    }
                    let avg = [
                        (sums[0] / alpha.max(1)) as u8,
                        (sums[1] / alpha.max(1)) as u8,
                        (sums[2] / alpha.max(1)) as u8,
                        (alpha / count) as u8,
                    ];
                    for y in top..bottom {
                        for x in left..right {
                            let i = y as usize * stride + x as usize * 4;
                            bgra[i..i + 4].copy_from_slice(&avg);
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
    fn long_stroke_history_preserves_geometry_and_selection() {
        let mut ed = Editor::default();
        let mut buffers = std::collections::HashSet::new();
        let mut retained = 0;
        for y in 0..50 {
            let before = retained;
            ed.push(Shape::Pen {
                points: Arc::new((0..10_000).map(|x| (x, y)).collect()),
                color: PALETTE[0],
                width: 2.0,
            });
            ed.selected = Some(y as usize);
            for shape in ed.shapes.iter() {
                let Shape::Pen { points, .. } = shape else {
                    unreachable!()
                };
                if buffers.insert(points.as_ptr()) {
                    retained += points.capacity() * size_of::<(i32, i32)>();
                }
            }
            if matches!(y, 0 | 24 | 49) {
                eprintln!(
                    "stroke {}: +{} bytes, retained {}",
                    y + 1,
                    retained - before,
                    retained
                );
            }
        }
        assert_eq!(buffers.len(), 50);
        for n in (0..50).rev() {
            ed.undo();
            assert_eq!(ed.shapes.len(), n);
            assert_eq!(ed.selected, n.checked_sub(1));
        }
        for n in 0..50 {
            ed.redo();
            assert_eq!(ed.selected, Some(n));
            let Shape::Pen { points, .. } = &ed.shapes[n] else {
                unreachable!()
            };
            assert!(
                points
                    .iter()
                    .copied()
                    .eq((0..10_000).map(|x| (x, n as i32)))
            );
        }
    }

    #[test]
    fn history_budget_drops_distant_entries_and_isolates_stroke_edits() {
        let mut ed = Editor::default();
        ed.push(Shape::Pen {
            points: Arc::new(vec![(10, 10); 1024]),
            color: PALETTE[0],
            width: 2.0,
        });
        ed.selected = Some(0);
        for _ in 0..3 {
            ed.record_snapshot();
            translate_shape(&mut ed.shapes[0], 1, 0);
        }
        ed.undo();
        trim_history(&mut ed.redo_stack, &mut ed.undo_stack, 20 * 1024);
        assert_eq!((ed.undo_stack.len(), ed.redo_stack.len()), (1, 1));
        for (step, x) in [
            (Editor::undo as fn(&mut Editor), 11),
            (Editor::redo, 12),
            (Editor::redo, 13),
        ] {
            step(&mut ed);
            assert_eq!(ed.selected, Some(0));
            assert!(matches!(&ed.shapes[0], Shape::Pen { points, .. } if points[0] == (x, 10)));
        }
    }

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
        assert_eq!(points.as_slice(), &[(0, 0), (8, 0)]);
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
        assert_eq!(points.as_slice(), &[(10, 10), (30, 10)]);
        assert_eq!(*width, MARKER_WIDTH);
        assert_eq!(color.a, MARKER_ALPHA);
        assert_eq!((color.r, color.g, color.b), (255, 255, 0));
    }

    #[test]
    fn transparent_ink_and_filters_ignore_hidden_colors() {
        let mut pixels = [255, 0, 0, 0, 0, 0, 255, 128];
        let ink = Rgba {
            r: 0,
            g: 255,
            b: 0,
            a: 128,
        };
        put(&mut pixels, 2, 1, 0, 0, ink);
        put_coverage(&mut pixels, 2, 1, 1, 0, ink, 1.0);
        assert_eq!(pixels, [0, 255, 0, 128, 0, 170, 84, 192]);
        let mut blur = [255, 0, 0, 0, 0, 0, 255, 255].repeat(2);
        let mut mosaic = blur.clone();
        box_blur(&mut blur, 2, 2, 1);
        pixelate_region(&mut mosaic, 2, 2, norm_rect((0, 0), (2, 2)), 2);
        assert_eq!(blur, [0, 0, 255, 127].repeat(4));
        assert_eq!(mosaic, blur);
    }

    #[test]
    fn marker_bakes_uniform_alpha_once() {
        let sel = Region {
            x: 0,
            y: 0,
            width: 32,
            height: 8,
        };
        let mut px = [0, 0, 0, 255].repeat(32 * 8);
        bake(
            &mut px,
            sel,
            &[Shape::Marker {
                points: Arc::new(vec![(0, 4), (31, 4), (0, 4)]),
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
        let mut px = [0, 0, 0, 255].repeat(3 * 3);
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
    fn active_text_color_ignores_marker_tool_and_corner_resize_pins_opposite_corner() {
        let ctx = egui::Context::default();
        crate::app::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        let layout = TextLayout {
            ctx: &ctx,
            px_to_ui: 1.0,
        };
        let mut ed = Editor::default();
        ed.begin_text((100, 120));
        ed.text = "Merhaba\nDünya".into();
        ed.color = Rgba::rgb(255, 40, 40);
        ed.commit_text();

        // Switch to Marker tool, then re-open existing text for editing.
        ed.select_tool(Tool::Marker);
        let marker_before = ed.marker_color;
        ed.begin_edit_existing_text(0);
        assert_eq!(ed.active_color(), Rgba::rgb(255, 40, 40));
        let next_color = Rgba::rgb(30, 160, 255);
        ed.apply_color(next_color);
        assert_eq!(ed.marker_color, marker_before);
        assert_eq!(ed.active_color(), next_color);
        ed.commit_text();
        assert_eq!(ed.shapes[0].color(), Some(next_color));

        // Corner resize from BottomLeft horizontally must scale font and pin the right edge.
        let origin = ed.shapes[0].clone();
        let orig_r = layout.bounds(&origin).expect("orig text bounds");
        let orig_right = orig_r.x + orig_r.width as i32;
        let orig_top = orig_r.y;
        let resized = resize_shape_from_origin_opts(
            &origin,
            ShapeHandle::BottomLeft,
            (orig_r.x, orig_r.y + orig_r.height as i32),
            (orig_r.x - 40, orig_r.y + orig_r.height as i32),
            layout,
            false,
        );
        let new_r = layout.bounds(&resized).expect("resized text bounds");
        let new_right = new_r.x + new_r.width as i32;
        assert!(
            new_r.width > orig_r.width && new_r.height > orig_r.height,
            "horizontal drag on BottomLeft should scale text up"
        );
        assert!(
            (new_right - orig_right).abs() <= 2,
            "right edge must stay pinned ({new_right} vs {orig_right})"
        );
        assert!(
            (new_r.y - orig_top).abs() <= 2,
            "top edge must stay pinned ({} vs {orig_top})",
            new_r.y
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
        assert!(matches!(&ed.shapes[0], Shape::Text { text, .. } if &**text == "Güncel"));
        ed.undo();
        assert!(matches!(&ed.shapes[0], Shape::Text { text, .. } if &**text == "Merhaba"));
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
            }) if text.as_ref() == "hello" && (*size - 24.0).abs() < 1e-4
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

    #[test]
    fn multi_select_nudge_align_group_order_and_lock_single_undo() {
        let mut ed = Editor {
            tool: Tool::Select,
            ..Default::default()
        };
        let r0 = Shape::Rect {
            a: (10, 20),
            b: (50, 40),
            color: PALETTE[0],
            width: 2.0,
            filled: false,
            angle: 0.0,
        };
        let r1 = Shape::Rect {
            a: (80, 50),
            b: (140, 90),
            color: PALETTE[1],
            width: 2.0,
            filled: false,
            angle: 0.0,
        };
        let r2 = Shape::Rect {
            a: (200, 10),
            b: (240, 50),
            color: PALETTE[2],
            width: 2.0,
            filled: false,
            angle: 0.0,
        };
        ed.push(r0.clone());
        ed.push(r1.clone());
        ed.push(r2.clone());

        // Shift+toggle multi-selection
        ed.select_shape_index(Some(0));
        ed.toggle_select_shape_index(1);
        assert_eq!(ed.selected_indices(), vec![0, 1]);
        assert!(ed.nudge_selected(15, -5));
        assert!(matches!(ed.shapes[0], Shape::Rect { a: (25, 15), b: (65, 35), .. }));
        assert!(matches!(ed.shapes[1], Shape::Rect { a: (95, 45), b: (155, 85), .. }));
        assert_eq!(ed.shapes[2], r2);
        // Single undo restores both shapes
        ed.undo();
        assert_eq!(ed.shapes[0], r0);
        assert_eq!(ed.shapes[1], r1);
        assert_eq!(ed.selected_indices(), vec![0, 1]);

        // Group [0, 1] as a single undo step; selecting 0 selects the whole group
        assert!(ed.can_group_selected());
        assert!(ed.group_selected());
        let gid = ed.shapes.group_id(0).unwrap();
        assert_eq!(ed.shapes.group_id(1), Some(gid));
        assert_eq!(ed.shapes.group_id(2), None);
        ed.select_shape_index(Some(0));
        assert_eq!(ed.selected_indices(), vec![0, 1]);

        // Align group [0, 1] and standalone shape 2 to Left:
        // group's internal offset between shape 0 and shape 1 must stay preserved!
        ed.toggle_select_shape_index(2);
        assert_eq!(ed.selected_indices(), vec![0, 1, 2]);
        assert!(ed.align_selected(AlignMode::Left, None, None));
        assert!(matches!(ed.shapes[0], Shape::Rect { a: (10, 20), .. }));
        assert!(matches!(ed.shapes[1], Shape::Rect { a: (80, 50), .. }));
        assert!(matches!(ed.shapes[2], Shape::Rect { a: (10, 10), b: (50, 50), .. }));
        // Single undo reverts alignment
        ed.undo();
        assert_eq!(ed.shapes[2], r2);

        // Undo group restores ungrouped state in one step
        ed.undo();
        assert_eq!(ed.shapes.group_id(0), None);
        assert_eq!(ed.shapes.group_id(1), None);

        // Distribute horizontally across 3 ungrouped shapes (single undo)
        ed.select_all();
        assert!(ed.align_selected(AlignMode::DistributeH, None, None));
        // Span x: 10..240 (230 px), widths: 40 + 60 + 40 = 140 -> gap = 45 -> middle starts at 10+40+45 = 95
        assert!(matches!(ed.shapes[1], Shape::Rect { a: (95, 50), b: (155, 90), .. }));
        ed.undo();
        assert_eq!(ed.shapes[1], r1);

        // Layer ordering: Front, Back, Forward, Backward
        ed.select_shape_index(Some(0));
        assert!(ed.reorder_selected(LayerOrder::Forward));
        assert_eq!(ed.selected_indices(), vec![1]);
        assert_eq!(ed.shapes[1], r0);
        assert!(ed.reorder_selected(LayerOrder::Front));
        assert_eq!(ed.selected_indices(), vec![2]);
        assert_eq!(ed.shapes[2], r0);
        assert!(ed.reorder_selected(LayerOrder::Back));
        assert_eq!(ed.selected_indices(), vec![0]);
        assert_eq!(ed.shapes[0], r0);
        assert!(ed.reorder_selected(LayerOrder::Front));
        assert!(ed.reorder_selected(LayerOrder::Backward));
        assert_eq!(ed.selected_indices(), vec![1]);
        assert_eq!(ed.shapes[1], r0);

        // Lock prevents nudge, delete, and alignment movement; unlock restores editability
        assert!(ed.toggle_lock_selected());
        assert!(ed.is_locked(1));
        assert!(!ed.nudge_selected(10, 10));
        assert!(!ed.delete_selected());
        assert_eq!(ed.shapes.len(), 3);
        ed.select_all();
        // Shape 1 is locked, shapes 0 and 2 are unlocked -> align moves unlocked shapes only
        let locked_before = ed.shapes[1].clone();
        assert!(ed.align_selected(AlignMode::Right, None, None));
        assert_eq!(ed.shapes[1], locked_before);
        // Delete removes only unlocked shapes, leaving locked shape intact
        assert!(ed.delete_selected());
        assert_eq!(ed.shapes.len(), 1);
        assert!(ed.is_locked(0));
        assert!(ed.toggle_lock_selected());
        assert!(!ed.is_locked(0));
        assert!(ed.delete_selected());
        assert!(ed.shapes.is_empty());
    }

    #[test]
    fn duplicate_and_paste_group_creates_independent_unlocked_group() {
        let mut ed = Editor::default();
        ed.push(Shape::Rect {
            a: (10, 10),
            b: (30, 30),
            color: PALETTE[0],
            width: 2.0,
            filled: false,
            angle: 0.0,
        });
        ed.push(Shape::Arrow {
            a: (30, 20),
            b: (60, 20),
            color: PALETTE[0],
            width: 2.0,
        });
        ed.select_all();
        assert!(ed.group_selected());
        assert!(ed.toggle_lock_selected());
        let orig_gid = ed.shapes.group_id(0).unwrap();

        assert!(ed.duplicate_selected_in(None));
        assert_eq!(ed.shapes.len(), 4);
        assert_eq!(ed.selected_indices(), vec![2, 3]);
        let dup_gid = ed.shapes.group_id(2).unwrap();
        assert_ne!(dup_gid, orig_gid);
        assert_eq!(ed.shapes.group_id(3), Some(dup_gid));
        assert!(!ed.is_locked(2));
        assert!(!ed.is_locked(3));
        // Single undo removes both duplicated shapes
        ed.undo();
        assert_eq!(ed.shapes.len(), 2);
    }
}
