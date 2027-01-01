use super::{App, Page};
use crate::{
    capture::Region,
    config::{CaptureToolItem, CaptureToolbarConfig, ToolbarCorner, ToolbarSlot},
    edit::{self, BlurKind, Rgba, Shape, Tool},
    i18n::{Lang, Strings},
    studio::{self, CropDrag, ShapeDrag},
    update::Updater,
};
use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Stroke, Vec2};
use std::path::PathBuf;
use std::time::SystemTime;

const SECTION_SIZE: f32 = 14.0;
const BODY_SIZE: f32 = 13.0;
const LABEL_SIZE: f32 = 12.0;
const CAPTION_SIZE: f32 = 12.0;

const CONTROL_H: f32 = 26.0;
const TOP_BAR_H: f32 = 38.0;
const EDITOR_BAR_H: f32 = 34.0;
const PROP_BAR_H: f32 = 32.0;
const STATUS_BAR_H: f32 = 24.0;
const BAR_DIVIDER_W: f32 = 7.0;
const ALBUM_SEARCH_MIN_W: f32 = 90.0;
const ALBUM_SEARCH_GAP: f32 = 6.0;
const MENU_ROW_H: f32 = 22.0;

const RADIUS_SM: f32 = 3.0;
const RADIUS_SM_U8: u8 = 3;
const RADIUS_MD: f32 = 4.0;
const RADIUS_MD_U8: u8 = 4;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub light: bool,
    pub canvas: Color32,
    pub bg: Color32,
    pub bar: Color32,
    pub panel: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub hover: Color32,
    pub select: Color32,
    pub accent: Color32,
    pub accent_bright: Color32,
    pub accent_fg: Color32,
    pub success: Color32,
    pub err: Color32,
    pub err_soft: Color32,
}

pub(super) fn palette(light: bool) -> Palette {
    let c = Color32::from_rgb;
    if light {
        Palette {
            light: true,
            canvas: c(222, 226, 232),
            bg: c(243, 244, 246),
            bar: c(255, 255, 255),
            panel: c(248, 249, 251),
            text: c(22, 25, 30),
            muted: c(82, 88, 102),
            line: c(208, 213, 221),
            hover: c(233, 236, 241),
            select: c(219, 234, 254),
            accent: c(0, 103, 192),
            accent_bright: c(0, 103, 192),
            accent_fg: c(255, 255, 255),
            success: c(26, 127, 55),
            err: c(207, 34, 46),
            err_soft: Color32::from_rgba_unmultiplied(207, 34, 46, 20),
        }
    } else {
        Palette {
            light: false,
            canvas: c(21, 22, 25),
            bg: c(28, 29, 33),
            bar: c(36, 38, 43),
            panel: c(43, 46, 52),
            text: c(236, 238, 242),
            muted: c(150, 157, 168),
            line: c(56, 60, 69),
            hover: c(54, 58, 67),
            select: c(30, 66, 104),
            accent: c(14, 112, 192),
            accent_bright: c(64, 160, 245),
            accent_fg: c(255, 255, 255),
            success: c(35, 134, 54),
            err: c(229, 83, 75),
            err_soft: Color32::from_rgba_unmultiplied(229, 83, 75, 28),
        }
    }
}

fn consolas_bytes() -> Option<&'static [u8]> {
    static BYTES: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    BYTES
        .get_or_init(|| {
            [
                r"C:\Windows\Fonts\consola.ttf",
                r"C:\Windows\Fonts\cour.ttf",
                r"C:\Windows\Fonts\lucon.ttf",
            ]
            .into_iter()
            .find_map(|path| std::fs::read(path).ok())
        })
        .as_deref()
}

pub(super) fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::empty();
    let has_segoe = if let Some(bytes) = crate::edit::segoe_ui_bytes() {
        fonts
            .font_data
            .insert("Segoe UI".into(), egui::FontData::from_static(bytes).into());
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push("Segoe UI".into());
        true
    } else {
        false
    };
    if let Some(bytes) = consolas_bytes() {
        fonts
            .font_data
            .insert("Consolas".into(), egui::FontData::from_static(bytes).into());
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push("Consolas".into());
    }
    if has_segoe {
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push("Segoe UI".into());
    }
    ctx.set_fonts(fonts);
}

fn style(ctx: &egui::Context, light: bool) {
    let p = palette(light);
    ctx.style_mut(|s| {
        s.spacing.interact_size.y = CONTROL_H;
        s.spacing.button_padding = egui::vec2(9.0, 4.0);
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.icon_width = 15.0;
        s.spacing.icon_width_inner = 9.0;
        s.text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(BODY_SIZE));
        s.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::proportional(LABEL_SIZE),
        );
        s.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::proportional(CAPTION_SIZE),
        );
        s.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::monospace(CAPTION_SIZE),
        );
        s.visuals = if light {
            egui::Visuals::light()
        } else {
            egui::Visuals::dark()
        };
        let v = &mut s.visuals;
        v.override_text_color = Some(p.text);
        v.panel_fill = p.bg;
        v.window_fill = p.bar;
        v.extreme_bg_color = p.canvas;
        v.faint_bg_color = p.bar;
        v.selection.bg_fill = p.select;
        v.selection.stroke = Stroke::new(1.0_f32, p.accent_bright);
        v.window_corner_radius = CornerRadius::same(RADIUS_MD_U8);
        v.menu_corner_radius = CornerRadius::same(RADIUS_MD_U8);
        v.window_stroke = Stroke::new(1.0_f32, p.line);
        v.widgets.noninteractive.bg_fill = p.panel;
        v.widgets.noninteractive.weak_bg_fill = p.panel;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.muted);
        v.widgets.noninteractive.corner_radius = CornerRadius::same(RADIUS_SM_U8);
        for (w, fill, border) in [
            (&mut v.widgets.inactive, p.panel, p.line),
            (&mut v.widgets.hovered, p.hover, p.muted),
            (&mut v.widgets.active, p.select, p.accent_bright),
            (&mut v.widgets.open, p.select, p.accent_bright),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0_f32, border);
            w.fg_stroke = Stroke::new(1.0_f32, p.text);
            w.corner_radius = CornerRadius::same(RADIUS_SM_U8);
            w.expansion = 0.0;
        }
    });
}

#[derive(Clone, Copy)]
pub(super) enum UiIcon {
    Album,
    Preview,
    Editor,
    Settings,
    Capture,
    Search,
    Refresh,
    Update,
    Folder,
    Copy,
    Pin,
    Save,
    SaveCopy,
    Paste,
    Open,
    Delete,
    Sun,
    Moon,
    Clear,
    Crop,
    Undo,
    Redo,
    Check,
    Duplicate,
    Lock,
    Unlock,
    Group,
    Align,
    Layers,
    Project,
    Timer,
    ChevronDown,
    Star,
    StarFilled,
    Tag,
    Scroll,
}

pub(super) fn draw_ui_icon(painter: &egui::Painter, rect: Rect, icon: UiIcon, color: Color32) {
    let s = (rect.width().min(rect.height()) / 16.0).max(0.75);
    let c = rect.center();
    let stroke = Stroke::new(1.45 * s, color);
    let pt = |dx: f32, dy: f32| c + egui::vec2(dx * s, dy * s);

    match icon {
        UiIcon::Album => {
            let gap = 1.3 * s;
            let cell = 4.5 * s;
            for (ox, oy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let min = egui::pos2(
                    c.x + if ox < 0.0 {
                        -gap * 0.5 - cell
                    } else {
                        gap * 0.5
                    },
                    c.y + if oy < 0.0 {
                        -gap * 0.5 - cell
                    } else {
                        gap * 0.5
                    },
                );
                painter.rect_stroke(
                    Rect::from_min_size(min, egui::vec2(cell, cell)),
                    1.0 * s,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }
        UiIcon::Preview => {
            painter.add(egui::Shape::closed_line(
                vec![
                    pt(-6.0, 0.0),
                    pt(-3.0, -3.2),
                    pt(0.0, -4.0),
                    pt(3.0, -3.2),
                    pt(6.0, 0.0),
                    pt(3.0, 3.2),
                    pt(0.0, 4.0),
                    pt(-3.0, 3.2),
                ],
                stroke,
            ));
            painter.circle_stroke(c, 1.7 * s, stroke);
        }
        UiIcon::Editor => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(13.5),
                crate::icons::Glyph::Studio,
                color,
            );
        }
        UiIcon::Settings => {
            for (y, kx) in [(-4.0, -2.0), (0.0, 2.4), (4.0, -1.0)] {
                painter.line_segment([pt(-5.5, y), pt(5.5, y)], stroke);
                painter.circle_filled(pt(kx, y), 1.75 * s, color);
            }
        }
        UiIcon::Capture => {
            let d = 5.2;
            let arm = 2.5;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let corner = pt(sx * d, sy * d);
                painter.line_segment([corner, pt(sx * (d - arm), sy * d)], stroke);
                painter.line_segment([corner, pt(sx * d, sy * (d - arm))], stroke);
            }
            painter.circle_filled(c, 1.7 * s, color);
        }
        UiIcon::Search => {
            painter.circle_stroke(pt(-1.2, -1.2), 4.1 * s, stroke);
            painter.line_segment([pt(1.8, 1.8), pt(5.4, 5.4)], stroke);
        }
        UiIcon::Refresh => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(13.5),
                crate::icons::Glyph::Refresh,
                color,
            );
        }
        UiIcon::Update => {
            painter.line_segment([pt(0.0, -5.0), pt(0.0, 2.0)], stroke);
            painter.add(egui::Shape::line(
                vec![pt(-3.0, -1.0), pt(0.0, 2.0), pt(3.0, -1.0)],
                stroke,
            ));
            painter.add(egui::Shape::line(
                vec![pt(-5.0, 2.0), pt(-5.0, 5.0), pt(5.0, 5.0), pt(5.0, 2.0)],
                stroke,
            ));
        }
        UiIcon::Folder => {
            let box_rect = Rect::from_center_size(pt(0.0, 0.9), egui::vec2(11.4 * s, 8.2 * s));
            painter.rect_stroke(box_rect, 1.2 * s, stroke, egui::StrokeKind::Middle);
            painter.line_segment(
                [pt(-5.0, -3.4), pt(-1.4, -3.4)],
                Stroke::new(1.9 * s, color),
            );
        }
        UiIcon::Copy => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(13.5),
                crate::icons::Glyph::Copy,
                color,
            );
        }
        UiIcon::Pin => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(13.5),
                crate::icons::Glyph::Pin,
                color,
            );
        }
        UiIcon::Save => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(13.5),
                crate::icons::Glyph::Save,
                color,
            );
        }
        UiIcon::SaveCopy => {
            let outer = Rect::from_min_size(pt(-5.4, -3.6), egui::vec2(8.8 * s, 8.8 * s));
            painter.rect_stroke(outer, 1.2 * s, stroke, egui::StrokeKind::Middle);
            painter.line_segment([pt(-2.4, -5.4), pt(5.2, -5.4)], stroke);
            painter.line_segment([pt(5.2, -5.4), pt(5.2, 2.2)], stroke);
            painter.line_segment([pt(-1.0, -1.2), pt(-1.0, 2.8)], stroke);
            painter.line_segment([pt(-3.0, 0.8), pt(1.0, 0.8)], stroke);
        }
        UiIcon::Paste => {
            let board = Rect::from_min_max(pt(-4.6, -3.8), pt(4.6, 5.4));
            painter.rect_stroke(board, 1.2 * s, stroke, egui::StrokeKind::Middle);
            let clip = Rect::from_min_max(pt(-2.2, -5.4), pt(2.2, -2.8));
            painter.rect_filled(clip, 0.8 * s, color);
        }
        UiIcon::Open => {
            painter.line_segment([pt(-0.5, -4.8), pt(-5.0, -4.8)], stroke);
            painter.line_segment([pt(-5.0, -4.8), pt(-5.0, 4.8)], stroke);
            painter.line_segment([pt(-5.0, 4.8), pt(4.8, 4.8)], stroke);
            painter.line_segment([pt(4.8, 4.8), pt(4.8, 0.5)], stroke);
            painter.line_segment([pt(-0.5, 0.5), pt(5.0, -5.0)], stroke);
            painter.line_segment([pt(1.2, -5.0), pt(5.0, -5.0)], stroke);
            painter.line_segment([pt(5.0, -5.0), pt(5.0, -1.2)], stroke);
        }
        UiIcon::Delete => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(13.5),
                crate::icons::Glyph::Delete,
                color,
            );
        }
        UiIcon::Sun => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(12.0),
                crate::icons::Glyph::Sun,
                color,
            );
        }
        UiIcon::Moon => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(12.0),
                crate::icons::Glyph::Moon,
                color,
            );
        }
        UiIcon::Clear => {
            painter.line_segment([pt(-3.6, -3.6), pt(3.6, 3.6)], stroke);
            painter.line_segment([pt(3.6, -3.6), pt(-3.6, 3.6)], stroke);
        }
        UiIcon::Crop => {
            painter.line_segment([pt(-3.4, -6.0), pt(-3.4, 3.4)], stroke);
            painter.line_segment([pt(-3.4, 3.4), pt(6.0, 3.4)], stroke);
            painter.line_segment([pt(-6.0, -3.4), pt(3.4, -3.4)], stroke);
            painter.line_segment([pt(3.4, -3.4), pt(3.4, 6.0)], stroke);
        }
        UiIcon::Undo => super::return_arrow(painter, c, true, color),
        UiIcon::Redo => super::return_arrow(painter, c, false, color),
        UiIcon::Check => {
            crate::icons::paint_glyph(
                painter,
                rect,
                rect.width().min(rect.height()).max(13.5),
                crate::icons::Glyph::Check,
                color,
            );
        }
        UiIcon::Duplicate => {
            let a = Rect::from_min_max(pt(-5.2, -5.2), pt(1.8, 1.8));
            let b = Rect::from_min_max(pt(-1.8, -1.8), pt(5.2, 5.2));
            painter.rect_stroke(a, 1.0 * s, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(b, 1.0 * s, stroke, egui::StrokeKind::Middle);
        }
        UiIcon::Lock => {
            let body = Rect::from_min_max(pt(-4.4, -0.6), pt(4.4, 5.2));
            painter.rect_stroke(body, 1.4 * s, stroke, egui::StrokeKind::Middle);
            let shackle = [
                pt(-2.5, -0.6),
                pt(-2.5, -3.4),
                pt(-1.3, -4.8),
                pt(1.3, -4.8),
                pt(2.5, -3.4),
                pt(2.5, -0.6),
            ];
            painter.add(egui::Shape::line(shackle.to_vec(), stroke));
        }
        UiIcon::Unlock => {
            let body = Rect::from_min_max(pt(-4.4, -0.6), pt(4.4, 5.2));
            painter.rect_stroke(body, 1.4 * s, stroke, egui::StrokeKind::Middle);
            let shackle = [
                pt(-2.5, -0.6),
                pt(-2.5, -3.4),
                pt(-1.3, -4.8),
                pt(1.4, -4.8),
                pt(2.6, -3.5),
            ];
            painter.add(egui::Shape::line(shackle.to_vec(), stroke));
        }
        UiIcon::Group => {
            let a = Rect::from_min_max(pt(-5.2, -5.2), pt(0.6, 0.6));
            let b = Rect::from_min_max(pt(-0.6, -0.6), pt(5.2, 5.2));
            painter.rect_stroke(a, 1.0 * s, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(b, 1.0 * s, stroke, egui::StrokeKind::Middle);
            for (x, y) in [(-5.8, -5.8), (5.8, -5.8), (-5.8, 5.8), (5.8, 5.8)] {
                painter.circle_filled(pt(x, y), 1.1 * s, color);
            }
        }
        UiIcon::Align => {
            painter.line_segment([pt(-5.0, -5.2), pt(-5.0, 5.2)], stroke);
            let top = Rect::from_min_max(pt(-2.6, -3.6), pt(4.8, -0.8));
            let bot = Rect::from_min_max(pt(-2.6, 0.8), pt(2.2, 3.6));
            painter.rect_stroke(top, 0.8 * s, stroke, egui::StrokeKind::Middle);
            painter.rect_stroke(bot, 0.8 * s, stroke, egui::StrokeKind::Middle);
        }
        UiIcon::Layers => {
            let top = [pt(0.0, -5.2), pt(5.4, -2.0), pt(0.0, 1.2), pt(-5.4, -2.0), pt(0.0, -5.2)];
            painter.add(egui::Shape::line(top.to_vec(), stroke));
            let mid = [pt(-5.4, 1.2), pt(0.0, 4.2), pt(5.4, 1.2)];
            painter.add(egui::Shape::line(mid.to_vec(), stroke));
        }
        UiIcon::Project => {
            let page = [
                pt(-4.4, -5.4),
                pt(1.4, -5.4),
                pt(4.4, -2.4),
                pt(4.4, 5.4),
                pt(-4.4, 5.4),
                pt(-4.4, -5.4),
            ];
            painter.add(egui::Shape::line(page.to_vec(), stroke));
            painter.line_segment([pt(1.4, -5.4), pt(1.4, -2.4)], stroke);
            painter.line_segment([pt(1.4, -2.4), pt(4.4, -2.4)], stroke);
            painter.line_segment([pt(-2.2, 0.6), pt(2.2, 0.6)], stroke);
            painter.line_segment([pt(-2.2, 3.0), pt(1.4, 3.0)], stroke);
        }
        UiIcon::Timer => {
            painter.circle_stroke(pt(0.0, 0.8), 4.6 * s, stroke);
            painter.line_segment([pt(-1.8, -5.2), pt(1.8, -5.2)], stroke);
            painter.line_segment([pt(0.0, 0.8), pt(0.0, -1.8)], stroke);
            painter.line_segment([pt(0.0, 0.8), pt(2.4, 2.0)], stroke);
        }
        UiIcon::ChevronDown => {
            let v = [pt(-3.6, -1.6), pt(0.0, 2.2), pt(3.6, -1.6)];
            painter.add(egui::Shape::line(v.to_vec(), stroke));
        }
        UiIcon::Star | UiIcon::StarFilled => {
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { 5.8 } else { 2.5 };
                pts.push(pt(ang.cos() * r, ang.sin() * r));
            }
            if matches!(icon, UiIcon::StarFilled) {
                painter.add(egui::Shape::convex_polygon(
                    pts.clone(),
                    color,
                    Stroke::NONE,
                ));
                // Overlay stroke for crisp star tips
                pts.push(pts[0]);
                painter.add(egui::Shape::line(pts, Stroke::new(1.0 * s, color)));
            } else {
                pts.push(pts[0]);
                painter.add(egui::Shape::line(pts, stroke));
            }
        }
        UiIcon::Tag => {
            let outline = [
                pt(-5.0, -5.0),
                pt(0.2, -5.0),
                pt(5.2, 0.0),
                pt(0.2, 5.0),
                pt(-5.0, 0.0),
                pt(-5.0, -5.0),
            ];
            painter.add(egui::Shape::line(outline.to_vec(), stroke));
            painter.circle_filled(pt(-2.5, -2.5), 1.1 * s, color);
        }
        UiIcon::Scroll => {
            let r = Rect::from_min_max(pt(-4.2, -5.4), pt(4.2, 5.4));
            painter.rect_stroke(r, 1.5 * s, stroke, egui::StrokeKind::Middle);
            painter.line_segment([pt(0.0, -3.4), pt(0.0, 3.4)], stroke);
            let down = [pt(-2.2, 1.4), pt(0.0, 3.6), pt(2.2, 1.4)];
            painter.add(egui::Shape::line(down.to_vec(), stroke));
        }
    }
}

pub(super) fn compact_context_menu(
    response: &egui::Response,
    width: f32,
    p: Palette,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let frame = egui::Frame::new()
        .inner_margin(4)
        .corner_radius(RADIUS_MD_U8)
        .fill(p.bar)
        .stroke(Stroke::new(1.0_f32, p.line))
        .shadow(egui::Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: Color32::from_black_alpha(if p.light { 36 } else { 72 }),
        });
    egui::Popup::context_menu(response)
        .width(width + 10.0)
        .frame(frame)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(width);
            let style = ui.style_mut();
            style.spacing.interact_size = egui::vec2(0.0, MENU_ROW_H);
            style.spacing.button_padding = egui::vec2(6.0, 2.0);
            style.spacing.item_spacing = egui::vec2(4.0, 1.0);
            style.text_styles.insert(
                egui::TextStyle::Button,
                egui::FontId::proportional(LABEL_SIZE),
            );
            let visuals = &mut style.visuals;
            visuals.override_text_color = Some(p.text);
            visuals.selection.bg_fill = p.select;
            visuals.selection.stroke = Stroke::new(1.0_f32, p.accent_bright);
            let widgets = &mut visuals.widgets;
            widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
            widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            widgets.inactive.bg_stroke = Stroke::NONE;
            widgets.inactive.fg_stroke.color = p.text;
            widgets.hovered.weak_bg_fill = p.hover;
            widgets.hovered.bg_stroke = Stroke::NONE;
            widgets.hovered.fg_stroke.color = p.text;
            widgets.active.weak_bg_fill = p.hover;
            widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent_bright);
            widgets.active.fg_stroke.color = p.text;
            for widget in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
                widget.corner_radius = CornerRadius::same(RADIUS_SM_U8);
                widget.expansion = 0.0;
            }
            contents(ui);
        });
}

pub(super) fn context_menu_action(
    ui: &mut egui::Ui,
    icon: UiIcon,
    text: &str,
    shortcut: Option<&str>,
    p: Palette,
) -> bool {
    let danger = matches!(icon, UiIcon::Delete);
    let danger_text = if p.light {
        p.err
    } else {
        p.err.lerp_to_gamma(p.text, 0.4)
    };
    let icon_id = egui::Id::new("menu-action-icon");
    let label = RichText::new(text).color(if danger { danger_text } else { p.text });
    let mut button = egui::Button::new((egui::Atom::custom(icon_id, Vec2::splat(14.0)), label))
        .frame(true)
        .frame_when_inactive(false);
    if let Some(shortcut) = shortcut {
        let color = p.muted.lerp_to_gamma(p.text, 0.15);
        button = button.right_text(RichText::new(shortcut).size(11.0).color(color));
    }
    let row = button.atom_ui(ui);
    if let Some(rect) = row.rect(icon_id) {
        let icon_color = if danger { danger_text } else { p.muted };
        draw_ui_icon(ui.painter(), rect, icon, icon_color);
    }
    if row.response.clicked() {
        ui.close();
        return true;
    }
    false
}

pub(super) fn context_menu_separator(ui: &mut egui::Ui) {
    ui.add(egui::Separator::default().spacing(5.0));
}

fn focus_ring(ui: &egui::Ui, response: &egui::Response, p: Palette) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(1.5),
            RADIUS_SM + 1.0,
            Stroke::new(1.5_f32, p.accent_bright),
            egui::StrokeKind::Outside,
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Subtle,
    Notice,
    SolidAccent,
    SolidSuccess,
    Danger,
    ActiveTool,
}

fn compact_btn(
    ui: &mut egui::Ui,
    icon: Option<UiIcon>,
    label: Option<&str>,
    a11y: &str,
    enabled: bool,
    kind: BtnKind,
    p: Palette,
) -> egui::Response {
    let font = egui::FontId::proportional(LABEL_SIZE);
    let fg = match kind {
        _ if !enabled => with_alpha(p.muted, 130),
        BtnKind::SolidAccent | BtnKind::SolidSuccess | BtnKind::ActiveTool => p.accent_fg,
        BtnKind::Danger => p.err,
        BtnKind::Subtle | BtnKind::Notice => p.text,
    };
    let galley = label.map(|l| ui.painter().layout_no_wrap(l.to_owned(), font, fg));
    let w = match (&icon, &galley) {
        (Some(_), Some(g)) => g.size().x + 30.0,
        (None, Some(g)) => g.size().x + 16.0,
        _ => CONTROL_H,
    };
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, CONTROL_H), sense);
    let hovered = enabled && resp.hovered();

    let (fill, border) = if !enabled {
        (with_alpha(p.panel, 140), with_alpha(p.line, 140))
    } else {
        match kind {
            BtnKind::SolidAccent => (
                if hovered {
                    lerp_color(p.accent, Color32::WHITE, 0.12)
                } else {
                    p.accent
                },
                p.accent_bright,
            ),
            BtnKind::SolidSuccess => (
                if hovered {
                    lerp_color(p.success, Color32::WHITE, 0.12)
                } else {
                    p.success
                },
                p.success,
            ),
            BtnKind::ActiveTool => (p.accent, p.accent_bright),
            BtnKind::Danger => (
                if hovered { p.err_soft } else { p.panel },
                if hovered { p.err } else { p.line },
            ),
            BtnKind::Notice => (p.select, if hovered { p.accent_bright } else { p.line }),
            BtnKind::Subtle => (
                if hovered { p.hover } else { p.panel },
                if hovered { p.muted } else { p.line },
            ),
        }
    };

    ui.painter().rect_filled(rect, RADIUS_SM, fill);
    ui.painter().rect_stroke(
        rect,
        RADIUS_SM,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );

    if let Some(ic) = icon {
        let ic_x = if galley.is_some() {
            rect.left() + 12.5
        } else {
            rect.center().x
        };
        let ic_rect =
            Rect::from_center_size(egui::pos2(ic_x, rect.center().y), egui::vec2(13.5, 13.5));
        let ic_col = if kind == BtnKind::Notice && enabled {
            p.accent_bright
        } else if kind == BtnKind::Subtle && enabled && !hovered && galley.is_some() {
            p.muted
        } else {
            fg
        };
        draw_ui_icon(ui.painter(), ic_rect, ic, ic_col);
    }
    if let Some(g) = galley {
        let tx = if icon.is_some() {
            rect.left() + 23.0
        } else {
            rect.left() + 8.0
        };
        ui.painter()
            .galley(egui::pos2(tx, rect.center().y - g.size().y * 0.5), g, fg);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, a11y));
    if enabled && hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    focus_ring(ui, &resp, p);
    resp
}

fn compact_btn_width(ui: &egui::Ui, has_icon: bool, label: Option<&str>) -> f32 {
    let font = egui::FontId::proportional(LABEL_SIZE);
    match (has_icon, label) {
        (true, Some(l)) => {
            ui.painter()
                .layout_no_wrap(l.to_owned(), font, Color32::WHITE)
                .size()
                .x
                + 30.0
        }
        (false, Some(l)) => {
            ui.painter()
                .layout_no_wrap(l.to_owned(), font, Color32::WHITE)
                .size()
                .x
                + 16.0
        }
        _ => CONTROL_H,
    }
}

fn compact_slider(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    width: f32,
    a11y: &str,
    p: Palette,
) -> egui::Response {
    let (rect, mut resp) =
        ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::click_and_drag());
    let min_v = *range.start();
    let max_v = *range.end();
    let pad = 6.0;
    let x0 = rect.left() + pad;
    let x1 = (rect.right() - pad).max(x0 + 1.0);

    if (resp.dragged() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let t = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        let next = (min_v + t * (max_v - min_v)).round();
        if (next - *value).abs() > 1e-3 {
            *value = next;
            resp.mark_changed();
        }
    }

    let frac = ((*value - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
    let thumb_x = egui::lerp(x0..=x1, frac);
    let track_rect = Rect::from_min_max(
        egui::pos2(x0, rect.center().y - 2.0),
        egui::pos2(x1, rect.center().y + 2.0),
    );
    ui.painter().rect_filled(track_rect, 2.0, p.panel);
    ui.painter().rect_stroke(
        track_rect,
        2.0,
        Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );
    let fill_rect = Rect::from_min_max(
        track_rect.min,
        egui::pos2(thumb_x.max(x0 + 2.0), track_rect.max.y),
    );
    ui.painter().rect_filled(fill_rect, 2.0, p.accent);

    let thumb_center = egui::pos2(thumb_x, rect.center().y);
    let thumb_r = if resp.hovered() || resp.dragged() {
        6.0
    } else {
        5.2
    };
    ui.painter()
        .circle_filled(thumb_center, thumb_r, Color32::WHITE);
    ui.painter()
        .circle_stroke(thumb_center, thumb_r, Stroke::new(1.5_f32, p.accent_bright));
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| egui::WidgetInfo::slider(true, *value as f64, a11y));
    focus_ring(ui, &resp, p);
    resp
}

fn editor_tool_cell(
    ui: &mut egui::Ui,
    tool: Tool,
    active: bool,
    tip: &str,
    p: Palette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    let hovered = resp.hovered();
    if active {
        ui.painter().rect_filled(rect, RADIUS_SM, p.accent);
        ui.painter().rect_stroke(
            rect,
            RADIUS_SM,
            Stroke::new(1.0_f32, p.accent_bright),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter().rect_filled(rect, RADIUS_SM, p.hover);
        ui.painter().rect_stroke(
            rect,
            RADIUS_SM,
            Stroke::new(1.0_f32, p.line),
            egui::StrokeKind::Inside,
        );
    }
    let ink = if active {
        p.accent_fg
    } else if hovered {
        p.text
    } else {
        lerp_color(p.text, p.muted, 0.2)
    };
    super::draw_tool(&ui.painter().with_clip_rect(rect), rect, tool, ink);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, tip));
    focus_ring(ui, &resp, p);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn bar_divider(ui: &mut egui::Ui, height: f32, p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(BAR_DIVIDER_W, height), egui::Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [
            egui::pos2(x, rect.top() + 5.0),
            egui::pos2(x, rect.bottom() - 5.0),
        ],
        Stroke::new(1.0_f32, p.line),
    );
}

fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix =
        |x: u8, y: u8| -> u8 { (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn confirmation_frame(p: Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(p.bar)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(RADIUS_MD_U8))
        .inner_margin(Margin::same(16))
}

fn render_delete_dialog(app: &mut App, ctx: &egui::Context, p: Palette, s: &Strings) {
    use crate::album::DeleteState::*;
    let Some(state) = &app.album.deletion else {
        return;
    };
    let (title, file, message, action) = match state {
        Confirm(e) => (s.delete(), Some(&e.name), None, Some(s.recycle())),
        ConfirmPermanent(e) => (
            s.delete_permanently(),
            Some(&e.name),
            Some(s.recycle_failed()),
            Some(s.delete_permanently()),
        ),
        Running(e) => (s.deleting(), Some(&e.name), None, None),
        Failed(error) => (s.delete(), None, Some(error.as_str()), None),
    };
    // Separate widget identities keep a double click or held key from authorizing
    // permanent deletion when recycling fails immediately.
    let id = egui::Id::new(("album_delete", std::mem::discriminant(state)));
    let escape = fresh_escape(ctx);
    let (cancel, confirm) = egui::Modal::new(id)
        .frame(confirmation_frame(p))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            ui.heading(RichText::new(title).size(15.0).color(p.text));
            if let Some(name) = file {
                ui.add(egui::Label::new(RichText::new(name).size(BODY_SIZE).color(p.text)).wrap());
            }
            if let Some(msg) = message {
                ui.label(RichText::new(msg).size(BODY_SIZE).color(p.err));
            }
            if matches!(state, Running(_)) {
                ui.spinner();
                return (false, false);
            }
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if action.is_some() {
                    s.cancel()
                } else {
                    s.dismiss()
                };
                let cancel = compact_btn(ui, None, Some(label), label, true, BtnKind::Subtle, p);
                let confirm = action.map(|label| {
                    compact_btn(ui, None, Some(label), label, true, BtnKind::Danger, p)
                });
                if !cancel.has_focus() && !confirm.as_ref().is_some_and(|r| r.has_focus()) {
                    cancel.request_focus();
                    focus_ring(ui, &cancel, p);
                }
                (cancel.clicked(), confirm.is_some_and(|r| r.clicked()))
            })
            .inner
        })
        .inner;
    if cancel || escape {
        app.album.cancel_delete();
    } else if confirm {
        app.album.confirm_delete(ctx);
    }
}

pub(super) enum EditorDiscardAction {
    Quit,
    QuitCapture,
    ReturnToAlbum,
    OpenFile(PathBuf),
    OpenProject(PathBuf),
    RecoverProject,
    Paste,
    Capture,
    Pin(Vec<u8>, [u32; 2]),
}

fn run_editor_action(app: &mut App, action: EditorDiscardAction, ctx: &egui::Context) {
    match action {
        EditorDiscardAction::Quit => {
            crate::project::clear_recovery();
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        }
        EditorDiscardAction::QuitCapture => {
            app.editor_discard = Some(EditorDiscardAction::Quit);
        }
        EditorDiscardAction::ReturnToAlbum => {
            app.studio.discard_image();
            app.page = Page::Album;
            app.album.refresh(app.config.save_folder(), ctx, false);
        }
        EditorDiscardAction::OpenFile(path) => {
            app.studio.open_file(path, ctx);
            app.page = Page::Editor;
        }
        EditorDiscardAction::OpenProject(path) => {
            app.studio.open_project_file(path, ctx);
            app.page = Page::Editor;
        }
        EditorDiscardAction::RecoverProject => {
            if let Some(path) = crate::project::recovery_path() {
                app.studio.open_recovery_file(path, ctx);
                app.page = Page::Editor;
            } else {
                app.recovery_available = false;
            }
        }
        EditorDiscardAction::Paste => {
            app.studio.paste_from_clipboard(app.config.lang, ctx);
            app.page = Page::Editor;
        }
        EditorDiscardAction::Capture => app.transfer_selection(ctx),
        EditorDiscardAction::Pin(bgra, size) => {
            app.studio
                .load_captured_bgra(bgra, size, Vec::new(), 1, &app.config, ctx);
            app.page = Page::Editor;
        }
    }
    ctx.request_repaint();
}

pub(super) fn request_editor_action(
    app: &mut App,
    action: EditorDiscardAction,
    ctx: &egui::Context,
) {
    if app.editor_discard.is_some() {
        return;
    }
    app.studio.editor.finish_drag();
    app.studio.editor.commit_text();
    app.studio.editor.commit();
    if app.studio.saving || app.studio.loading || app.studio.is_modified() {
        app.studio.shape_drag = None;
        app.editor_discard = Some(action);
    } else {
        run_editor_action(app, action, ctx);
    }
}

fn consume_copy_shortcut(ctx: &egui::Context) -> bool {
    ctx.input_mut(|i| {
        let had_key = i.consume_key(egui::Modifiers::COMMAND, egui::Key::C);
        let mut had_event = false;
        i.events.retain(|e| {
            if matches!(e, egui::Event::Copy) {
                had_event = true;
                false
            } else {
                true
            }
        });
        had_key || had_event
    })
}

fn consume_paste_shortcut(ctx: &egui::Context, native_paste: bool) -> bool {
    let egui_paste = ctx.input_mut(|i| {
        let had_key = i.consume_key(egui::Modifiers::COMMAND, egui::Key::V);
        let mut had_event = false;
        i.events.retain(|e| {
            if matches!(e, egui::Event::Paste(_)) {
                had_event = true;
                false
            } else {
                true
            }
        });
        had_key || had_event
    });
    egui_paste || native_paste
}

fn fresh_escape(ctx: &egui::Context) -> bool {
    // Holding Esc must not cascade through editor states or dismiss a newly opened dialog.
    ctx.input_mut(|i| {
        let mut fresh = false;
        i.events.retain(|event| {
            if let egui::Event::Key {
                key: egui::Key::Escape,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && modifiers.matches_logically(egui::Modifiers::NONE)
            {
                fresh |= !repeat;
                false
            } else {
                true
            }
        });
        fresh
    })
}

fn render_editor_discard(
    app: &mut App,
    ctx: &egui::Context,
    p: Palette,
    s: &Strings,
    opening: bool,
) {
    let Some(action) = app.editor_discard.as_ref() else {
        return;
    };
    let message = match action {
        EditorDiscardAction::Quit => s.save_before_exit(),
        EditorDiscardAction::QuitCapture => s.save_capture_before_exit(),
        EditorDiscardAction::ReturnToAlbum => s.discard_to_album(),
        _ => s.discard_to_replace(),
    };
    let quitting = app.quitting();
    let capture = matches!(action, EditorDiscardAction::QuitCapture);
    let busy = if quitting {
        app.work_pending()
    } else {
        app.studio.saving || app.studio.loading
    };
    let cancel_key = !opening && fresh_escape(ctx);
    let id = egui::Id::new(("xscreen_editor_discard", capture));
    let (discard, cancel, save) = egui::Modal::new(id)
        .frame(confirmation_frame(p))
        .show(ctx, |ui| {
            ui.set_width(360.0);
            let waiting = quitting && busy;
            let title = if waiting {
                s.tray_exit()
            } else {
                s.unsaved_changes()
            };
            ui.heading(RichText::new(title).size(15.0).color(p.text));
            ui.add_space(4.0);
            ui.label(
                RichText::new(if waiting {
                    s.finishing_exports()
                } else {
                    message
                })
                .size(BODY_SIZE)
                .color(p.text),
            );
            if busy && !waiting {
                let status = if app.studio.saving {
                    s.saving_image()
                } else {
                    s.loading_thumb()
                };
                ui.label(RichText::new(status).size(LABEL_SIZE).color(p.muted));
            } else if !capture && let Some(error) = &app.studio.error {
                ui.label(RichText::new(error).size(LABEL_SIZE).color(p.err));
            }
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let cancel = compact_btn(
                    ui,
                    None,
                    Some(s.cancel()),
                    s.cancel(),
                    true,
                    BtnKind::Subtle,
                    p,
                );
                if waiting {
                    cancel.request_focus();
                    return (false, cancel.clicked(), false);
                }
                let discard = compact_btn(
                    ui,
                    None,
                    Some(s.discard_changes()),
                    s.discard_changes(),
                    !busy,
                    BtnKind::Danger,
                    p,
                );
                let save = compact_btn(
                    ui,
                    None,
                    Some(s.save()),
                    s.save(),
                    !busy
                        && if capture {
                            app.selection.is_some_and(|r| r.width >= 8 && r.height >= 8)
                        } else {
                            app.studio.has_image()
                        },
                    BtnKind::SolidAccent,
                    p,
                );
                // egui clears focus on Esc before widgets run, even on key repeat.
                if opening || (!cancel.has_focus() && !discard.has_focus() && !save.has_focus()) {
                    cancel.request_focus();
                    focus_ring(ui, &cancel, p);
                }
                let cancel = cancel.clicked()
                    || (cancel.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                (discard.clicked(), cancel, save.clicked())
            })
            .inner
        })
        .inner;
    if opening {
        return;
    }
    if cancel_key || cancel {
        if quitting {
            app.cancel_quit(ctx);
            return;
        }
        if matches!(action, EditorDiscardAction::Capture) {
            app.settings = false;
            ctx.request_repaint();
        }
        app.editor_discard = None;
    } else if save && !busy && capture {
        if let Some(frame) = app.selection_snapshot() {
            app.export_frame(frame, super::Export::Save);
            app.editor_discard = Some(EditorDiscardAction::Quit);
            ctx.request_repaint();
        }
    } else if save && !busy {
        app.studio
            .save_image(false, app.config.save_folder(), app.config.lang, ctx);
    } else if discard
        && !busy
        && let Some(action) = app.editor_discard.take()
    {
        run_editor_action(app, action, ctx);
    }
}

pub(super) fn show(app: &mut App, ctx: &egui::Context) {
    crate::native::ensure_main_paste_shortcut_hook(ctx);
    let native_paste = crate::native::take_main_paste_shortcut();
    if app.applied_ui_theme != Some(app.config.light_theme) {
        style(ctx, app.config.light_theme);
        app.applied_ui_theme = Some(app.config.light_theme);
    }
    let p = palette(app.config.light_theme);
    let s = Strings::new(app.config.lang);
    let confirmation_was_open = app.editor_discard.is_some();

    if app.page == Page::Album && app.album.entries.is_empty() && !app.album.loading {
        app.album.refresh(app.config.save_folder(), ctx, false);
    }
    if app.page == Page::Editor && (!app.quitting() || app.studio.has_image()) {
        app.studio.ensure_ready(ctx);
    }

    // An in-flight save can finish with newer edits still on the canvas.
    // Only continue when the exact current document is safely on disk.
    if confirmation_was_open
        && !app.quitting()
        && !app.studio.saving
        && !app.studio.loading
        && app.studio.error.is_none()
        && !app.studio.is_modified()
        && let Some(action) = app.editor_discard.take()
    {
        run_editor_action(app, action, ctx);
    }
    if app.album.active_notice().is_some() || app.studio.recently_saved().is_some() {
        ctx.request_repaint_after(std::time::Duration::from_secs(3));
    }

    // Poll active shortcut recording BEFORE global Escape handling so Esc cancels recording first.
    let was_recording_hotkey = app.recording_hotkey;
    app.poll_hotkey_recording(ctx);

    // Global window Escape behavior (when not caught by Editor canvas/crop/text or shortcut recorder)
    if !confirmation_was_open
        && app.album.deletion.is_none()
        && !was_recording_hotkey
        && !app.recording_hotkey
        && (app.scroll_review.is_some() || app.page != Page::Editor)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        if app.scroll_review.is_some() {
            app.scroll_review_discard();
        } else if app.page == Page::Album && app.album.batch_modal.is_some() {
            app.album.close_batch_modal();
        } else if app.page == Page::Album && app.album.preview.is_some() {
            app.album.close_preview();
        } else if app.page == Page::Album && app.album.selected_count() > 0 {
            app.album.clear_selection();
        } else {
            app.cancel_hotkey_recording();
            app.settings = false;
        }
    }

    // Pre-sync fit zoom before status bar so initial frame zoom readout is immediately accurate
    if app.page == Page::Editor && app.studio.fit_mode && app.studio.has_image() {
        let win = ctx.content_rect();
        let approx_w = (win.width() - 56.0).max(32.0);
        let approx_h =
            (win.height() - TOP_BAR_H - STATUS_BAR_H - EDITOR_BAR_H - PROP_BAR_H - 56.0).max(32.0);
        app.studio.zoom = ((approx_w / app.studio.width as f32)
            .min(approx_h / app.studio.height as f32))
        .clamp(0.05, 1.0);
    }

    render_top_bar(app, ctx, p, &s);
    render_status_bar(app, ctx, p, &s);

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(if app.page == Page::Editor {
            p.canvas
        } else {
            p.bg
        }))
        .show(ctx, |ui| {
            let active_err = app.error.clone().or_else(|| {
                if app.page == Page::Editor {
                    app.studio.error.clone()
                } else {
                    None
                }
            });
            if let Some(error) = active_err {
                egui::Frame::NONE
                    .fill(p.err_soft)
                    .stroke(Stroke::new(1.0_f32, p.err))
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(error).size(LABEL_SIZE).color(p.err));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if compact_btn(
                                        ui,
                                        Some(UiIcon::Clear),
                                        Some(s.dismiss()),
                                        s.dismiss(),
                                        true,
                                        BtnKind::Subtle,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        app.error = None;
                                        app.studio.error = None;
                                    }
                                },
                            );
                        });
                    });
            }

            if app.recovery_available && app.config.effective_auto_recovery() {
                egui::Frame::NONE
                    .fill(p.select)
                    .stroke(Stroke::new(1.0_f32, p.accent))
                    .inner_margin(Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(s.recovery_banner_text())
                                    .size(LABEL_SIZE)
                                    .color(p.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if compact_btn(
                                        ui,
                                        Some(UiIcon::Clear),
                                        Some(s.discard()),
                                        s.discard(),
                                        true,
                                        BtnKind::Subtle,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        crate::project::clear_recovery();
                                        app.recovery_available = false;
                                    }
                                    if compact_btn(
                                        ui,
                                        Some(UiIcon::Project),
                                        Some(s.recovery_recover()),
                                        s.recovery_recover(),
                                        true,
                                        BtnKind::SolidAccent,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        request_editor_action(
                                            app,
                                            EditorDiscardAction::RecoverProject,
                                            ctx,
                                        );
                                    }
                                },
                            );
                        });
                    });
            }

            if app.scroll_review.is_some() {
                render_scroll_review(app, ui, p, &s);
            } else {
                match app.page {
                    Page::Album => {
                        egui::Frame::NONE
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| gallery_view(app, ui, p, &s));
                    }
                    Page::Editor => {
                        editor_view(app, ui, p, &s, native_paste);
                    }
                    Page::Settings => {
                        egui::ScrollArea::vertical()
                            .id_salt("settings_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                egui::Frame::NONE
                                    .inner_margin(Margin {
                                        left: 18,
                                        right: 18,
                                        top: 14,
                                        bottom: 24,
                                    })
                                    .show(ui, |ui| {
                                        let avail_w = ui.available_width();
                                        let col_w = avail_w.min(660.0);
                                        let pad_x = ((avail_w - col_w) * 0.5).max(0.0);
                                        ui.with_layout(
                                            egui::Layout::left_to_right(egui::Align::TOP),
                                            |ui| {
                                                ui.spacing_mut().item_spacing.x = 0.0;
                                                if pad_x > 0.0 {
                                                    ui.add_space(pad_x);
                                                }
                                                ui.allocate_ui_with_layout(
                                                    egui::vec2(col_w, 0.0),
                                                    egui::Layout::top_down(egui::Align::LEFT),
                                                    |ui| settings_view(app, ui, p, &s),
                                                );
                                            },
                                        );
                                    });
                            });
                    }
                }
            }
        });
    render_editor_discard(app, ctx, p, &s, !confirmation_was_open);
    if app.page == Page::Album && app.editor_discard.is_none() {
        render_delete_dialog(app, ctx, p, &s);
        render_album_batch_modal(app, ctx, p, &s);
    }
}

fn render_top_bar(app: &mut App, ctx: &egui::Context, p: Palette, s: &Strings) {
    let resp = egui::TopBottomPanel::top("top_command_bar")
        .exact_height(TOP_BAR_H)
        .frame(
            egui::Frame::NONE
                .fill(p.bar)
                .inner_margin(Margin::symmetric(10, 5)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;

                // Compact viewfinder mark + brand text
                let (mark_rect, _) =
                    ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                draw_ui_icon(ui.painter(), mark_rect, UiIcon::Capture, p.accent_bright);
                ui.label(RichText::new("XScreen").size(SECTION_SIZE).strong().color(p.text));
                bar_divider(ui, CONTROL_H, p);

                // Segmented top tabs: Album · Editor · Settings
                let album_label = if app.album.entries.is_empty() {
                    s.tab_album().to_owned()
                } else {
                    format!("{} ({})", s.tab_album(), app.album.entries.len())
                };
                let editor_label = if app.studio.is_modified() {
                    format!("{} •", s.tab_editor())
                } else {
                    s.tab_editor().to_owned()
                };

                let reviewing_scroll = app.scroll_review.is_some();
                for (page, icon, text) in [
                    (Page::Album, UiIcon::Album, album_label),
                    (Page::Editor, UiIcon::Editor, editor_label),
                    (
                        Page::Settings,
                        UiIcon::Settings,
                        s.tab_settings().to_owned(),
                    ),
                ] {
                    let active = !reviewing_scroll && app.page == page;
                    let resp = compact_btn(
                        ui,
                        Some(icon),
                        Some(&text),
                        &text,
                        !reviewing_scroll,
                        if active {
                            BtnKind::ActiveTool
                        } else {
                            BtnKind::Subtle
                        },
                        p,
                    );
                    if resp.clicked() {
                        switch_page(app, page, ui.ctx());
                    }
                }

                // Right-aligned global actions first so center gets remaining space cleanly
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;

                    let cap_menu_btn = compact_btn(
                        ui,
                        Some(UiIcon::ChevronDown),
                        None,
                        s.capture_options_tip(),
                        true,
                        BtnKind::Subtle,
                        p,
                    )
                    .on_hover_text(s.capture_options_tip());
                    egui::Popup::menu(&cap_menu_btn)
                        .id(egui::Id::new("capture_options_menu"))
                        .frame(
                            egui::Frame::new()
                                .inner_margin(4)
                                .corner_radius(RADIUS_MD_U8)
                                .fill(p.bar)
                                .stroke(Stroke::new(1.0_f32, p.line)),
                        )
                        .show(|ui| {
                            ui.set_min_width(228.0);
                            let repeat_sc = app.repeat_hotkey.map(|h| h.label());
                            let has_last = app.config.last_capture.is_some();
                            ui.add_enabled_ui(has_last, |ui| {
                                if context_menu_action(
                                    ui,
                                    UiIcon::Capture,
                                    s.repeat_last_region(),
                                    repeat_sc.as_deref(),
                                    p,
                                ) {
                                    app.repeat_last_capture(ui.ctx(), std::time::Instant::now());
                                }
                            });
                            if context_menu_action(
                                ui,
                                UiIcon::Scroll,
                                s.scroll_capture(),
                                None,
                                p,
                            ) {
                                app.start_scroll_capture_select(ui.ctx());
                            }
                            context_menu_separator(ui);
                            for secs in [3u8, 5, 10] {
                                let lbl = s.delay_seconds(secs);
                                if context_menu_action(ui, UiIcon::Timer, &lbl, None, p) {
                                    app.start_delayed_capture(ui.ctx(), secs, false);
                                }
                            }
                            if has_last {
                                context_menu_separator(ui);
                                for secs in [3u8, 5, 10] {
                                    let lbl = s.delay_repeat_seconds(secs);
                                    if context_menu_action(ui, UiIcon::Timer, &lbl, None, p) {
                                        app.start_delayed_capture(ui.ctx(), secs, true);
                                    }
                                }
                            }
                        });

                    let cap_tip = match &app.hotkey {
                        Some(hk) => format!("{} ({})", s.new_capture_tip(), hk.label()),
                        None => s.new_capture_tip().to_owned(),
                    };
                    if compact_btn(
                        ui,
                        Some(UiIcon::Capture),
                        Some(s.new_capture()),
                        s.new_capture(),
                        true,
                        BtnKind::SolidAccent,
                        p,
                    )
                    .on_hover_text(cap_tip)
                    .clicked()
                    {
                        app.toggle(ui.ctx());
                    }

                    if theme_switch(ui, &mut app.config.light_theme, s.switch_theme_tip(), p)
                        .on_hover_text(s.switch_theme_tip())
                        .changed()
                    {
                        app.native.set_theme(app.config.light_theme);
                        app.persist();
                    }

                    let release = match &app.updater {
                        Updater::Available(release, _) | Updater::Downloading(release, _, _) => {
                            Some(release)
                        }
                        Updater::Ready(staged) => Some(staged.release()),
                        _ => None,
                    };
                    if let Some(release) = release {
                        let label = s.update_notice();
                        let tooltip = format!("{label}: {}", release.tag());
                        let reserved = if app.page == Page::Album {
                            2.0 * CONTROL_H
                                + ALBUM_SEARCH_MIN_W
                                + BAR_DIVIDER_W
                                + ALBUM_SEARCH_GAP
                                + 4.0 * ui.spacing().item_spacing.x
                        } else {
                            0.0
                        };
                        let show_label = ui.available_width()
                            >= compact_btn_width(ui, true, Some(label)) + reserved;
                        if compact_btn(
                            ui,
                            Some(UiIcon::Update),
                            show_label.then_some(label),
                            &tooltip,
                            true,
                            BtnKind::Notice,
                            p,
                        )
                        .on_hover_text(tooltip)
                        .clicked()
                        {
                            switch_page(app, Page::Settings, ui.ctx());
                            app.scroll_updates_frames = 3;
                        }
                    }

                    // Contextual middle controls per page
                    if app.scroll_review.is_none() && app.page == Page::Album {
                        bar_divider(ui, CONTROL_H, p);
                        if compact_btn(
                            ui,
                            Some(UiIcon::Folder),
                            None,
                            s.open_folder_tip(),
                            true,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.open_folder_tip())
                        .clicked()
                        {
                            app.native.open_folder(app.config.save_folder().as_deref());
                        }
                        if compact_btn(
                            ui,
                            Some(UiIcon::Refresh),
                            None,
                            s.refresh(),
                            true,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.refresh())
                        .clicked()
                        {
                            app.album.refresh(app.config.save_folder(), ui.ctx(), true);
                        }
                        let search_w = (ui.available_width() - ALBUM_SEARCH_GAP).min(220.0);
                        if search_w >= ALBUM_SEARCH_MIN_W {
                            search_input(ui, &mut app.album.query, search_w, p, s);
                        }
                    } else if app.page == Page::Editor && app.studio.has_image() {
                        bar_divider(ui, CONTROL_H, p);
                        let src_name = app
                            .studio
                            .source_path
                            .as_ref()
                            .and_then(|path| path.file_name())
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| {
                                if app.studio.from_capture {
                                    s.new_capture_source().to_owned()
                                } else {
                                    s.clipboard_source().to_owned()
                                }
                            });
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width().max(40.0), CONTROL_H),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(src_name).size(LABEL_SIZE).color(p.muted),
                                    )
                                    .truncate(),
                                );
                                if app.studio.is_modified() {
                                    ui.label(
                                        RichText::new(format!("· {}", s.unsaved_badge()))
                                            .size(CAPTION_SIZE)
                                            .color(p.accent_bright),
                                    );
                                } else if app.studio.recently_saved().is_some() {
                                    ui.label(
                                        RichText::new(format!("· {}", s.saved_short()))
                                            .size(CAPTION_SIZE)
                                            .strong()
                                            .color(p.success),
                                    );
                                    let (icon_rect, _) = ui.allocate_exact_size(
                                        egui::vec2(12.0, 12.0),
                                        egui::Sense::hover(),
                                    );
                                    draw_ui_icon(ui.painter(), icon_rect, UiIcon::Check, p.success);
                                }
                            },
                        );
                    }
                });
            });
        });

    let r = resp.response.rect;
    ctx.layer_painter(resp.response.layer_id).line_segment(
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0_f32, p.line),
    );
}

fn switch_page(app: &mut App, page: Page, ctx: &egui::Context) {
    if app.page == page {
        return;
    }
    app.cancel_hotkey_recording();
    app.studio.editor.commit_text();
    if page != Page::Album {
        app.album.close_preview();
    }
    app.page = page;
    if page == Page::Album {
        app.album.refresh(app.config.save_folder(), ctx, false);
    } else if page == Page::Settings {
        app.config.run_at_startup = crate::startup::is_set();
    }
}

fn search_input(ui: &mut egui::Ui, query: &mut String, width: f32, p: Palette, s: &Strings) {
    let id = ui.make_persistent_id("album_search_focus");
    let was_focused = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(id))
        .unwrap_or(false);
    let border = if was_focused {
        Stroke::new(1.2_f32, p.accent_bright)
    } else {
        Stroke::new(1.0_f32, p.line)
    };
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, CONTROL_H), egui::Sense::hover());
    ui.painter().rect_filled(rect, RADIUS_SM, p.panel);
    ui.painter()
        .rect_stroke(rect, RADIUS_SM, border, egui::StrokeKind::Inside);

    let ic_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::vec2(12.0, 12.0),
    );
    draw_ui_icon(
        ui.painter(),
        ic_rect,
        UiIcon::Search,
        if was_focused {
            p.accent_bright
        } else {
            p.muted
        },
    );

    let clear_w = if query.is_empty() { 0.0 } else { 20.0 };
    let text_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 22.0, rect.top() + 2.0),
        egui::pos2(rect.right() - 4.0 - clear_w, rect.bottom() - 2.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let te_resp = child.add_sized(
        text_rect.size(),
        egui::TextEdit::singleline(query)
            .frame(false)
            .hint_text(s.search_hint())
            .font(egui::FontId::proportional(LABEL_SIZE))
            .vertical_align(egui::Align::Center)
            .margin(Margin::symmetric(2, 1)),
    );
    let focused = te_resp.has_focus();
    ui.ctx().data_mut(|d| d.insert_temp(id, focused));

    if !query.is_empty() {
        let clear_rect = Rect::from_center_size(
            egui::pos2(rect.right() - 11.0, rect.center().y),
            egui::vec2(16.0, 16.0),
        );
        let clear_resp = ui.interact(
            clear_rect,
            ui.make_persistent_id("album_search_clear"),
            egui::Sense::click(),
        );
        if clear_resp.hovered() {
            ui.painter().rect_filled(clear_rect, 2.0, p.hover);
        }
        draw_ui_icon(
            ui.painter(),
            clear_rect.shrink(3.5),
            UiIcon::Clear,
            if clear_resp.hovered() {
                p.text
            } else {
                p.muted
            },
        );
        if clear_resp.on_hover_text(s.clear_search()).clicked() {
            query.clear();
        }
    }
}

fn render_status_bar(app: &mut App, ctx: &egui::Context, p: Palette, s: &Strings) {
    let resp = egui::TopBottomPanel::bottom("status_bar")
        .exact_height(STATUS_BAR_H)
        .frame(
            egui::Frame::NONE
                .fill(p.bar)
                .inner_margin(Margin::symmetric(10, 2)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some(notice) = app.album.active_notice() {
                    let (dot, _) =
                        ui.allocate_exact_size(egui::vec2(6.0, 12.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot.center(), 2.5, p.accent_bright);
                    ui.label(RichText::new(notice).size(CAPTION_SIZE).color(p.text));
                } else {
                    let hk = app
                        .hotkey
                        .map(|h| h.label())
                        .unwrap_or_else(|| s.none().to_owned());
                    ui.label(
                        RichText::new(format!(
                            "{} {}  ·  v{}  ·  {}",
                            s.active_prefix(),
                            hk,
                            env!("CARGO_PKG_VERSION"),
                            s.status_tray_hint()
                        ))
                        .size(CAPTION_SIZE)
                        .color(p.muted),
                    );
                }

                if app.page == Page::Editor && app.studio.has_image() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if status_chip(ui, s.fit_view(), app.studio.fit_mode, p).clicked() {
                            app.studio.fit_mode = true;
                            app.studio.pan = Vec2::ZERO;
                        }
                        if status_chip(ui, "+", false, p).clicked() {
                            app.studio.fit_mode = false;
                            app.studio.zoom = (app.studio.zoom * 1.25).clamp(0.05, 8.0);
                        }
                        let zoom_lbl = format!("{:.0}%", app.studio.zoom * 100.0);
                        if status_chip(
                            ui,
                            &zoom_lbl,
                            !app.studio.fit_mode && (app.studio.zoom - 1.0).abs() < 0.01,
                            p,
                        )
                        .on_hover_text("100%")
                        .clicked()
                        {
                            app.studio.fit_mode = false;
                            app.studio.zoom = 1.0;
                            app.studio.pan = Vec2::ZERO;
                        }
                        if status_chip(ui, "−", false, p).clicked() {
                            app.studio.fit_mode = false;
                            app.studio.zoom = (app.studio.zoom / 1.25).clamp(0.05, 8.0);
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} × {} px",
                                app.studio.width, app.studio.height
                            ))
                            .monospace()
                            .size(CAPTION_SIZE)
                            .color(p.muted),
                        );
                        if let Some((cx, cy)) = app.studio.cursor_img_pos {
                            ui.label(
                                RichText::new(format!("({cx}, {cy})"))
                                    .monospace()
                                    .size(CAPTION_SIZE)
                                    .color(p.muted),
                            );
                        }
                        if app.studio.project_path.is_some() {
                            let badge = if app.studio.has_hidden_raw_pixels() {
                                s.project_raw_badge()
                            } else {
                                s.project_badge()
                            };
                            ui.label(
                                RichText::new(badge)
                                    .size(CAPTION_SIZE)
                                    .color(if app.studio.has_hidden_raw_pixels() {
                                        Color32::from_rgb(245, 158, 11)
                                    } else {
                                        p.accent_bright
                                    }),
                            )
                            .on_hover_text(s.project_raw_hint());
                        }
                    });
                }
            });
        });

    let r = resp.response.rect;
    ctx.layer_painter(resp.response.layer_id)
        .line_segment([r.left_top(), r.right_top()], Stroke::new(1.0_f32, p.line));
}

fn status_chip_with_icon(
    ui: &mut egui::Ui,
    text: &str,
    icon: UiIcon,
    active: bool,
    p: Palette,
) -> egui::Response {
    let font = egui::FontId::proportional(CAPTION_SIZE);
    let fg = if active { p.accent_fg } else { p.text };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let galley_size = galley.size();
    let icon_sz = 11.0;
    let gap = 4.0;
    let w = (galley_size.x + gap + icon_sz + 12.0).max(28.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 18.0), egui::Sense::click());
    let fill = if active {
        p.accent
    } else if resp.hovered() {
        p.hover
    } else {
        p.panel
    };
    let border = if active { p.accent_bright } else { p.line };
    ui.painter().rect_filled(rect, 2.5, fill);
    ui.painter().rect_stroke(
        rect,
        2.5,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let content_w = galley_size.x + gap + icon_sz;
    let start_x = rect.center().x - content_w * 0.5;
    ui.painter().galley(
        egui::pos2(start_x, rect.center().y - galley_size.y * 0.5),
        galley,
        fg,
    );
    let icon_rect = Rect::from_center_size(
        egui::pos2(start_x + galley_size.x + gap + icon_sz * 0.5, rect.center().y),
        egui::vec2(icon_sz, icon_sz),
    );
    draw_ui_icon(ui.painter(), icon_rect, icon, fg);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn status_chip(ui: &mut egui::Ui, text: &str, active: bool, p: Palette) -> egui::Response {
    let font = egui::FontId::proportional(CAPTION_SIZE);
    let fg = if active { p.accent_fg } else { p.text };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let w = (galley.size().x + 12.0).max(18.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 18.0), egui::Sense::click());
    let fill = if active {
        p.accent
    } else if resp.hovered() {
        p.hover
    } else {
        p.panel
    };
    let border = if active { p.accent_bright } else { p.line };
    ui.painter().rect_filled(rect, 2.5, fill);
    ui.painter().rect_stroke(
        rect,
        2.5,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn gallery_view(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    let preview_open = app.album.preview.is_some();
    if !preview_open && let Some(error) = &app.album.error {
        egui::Frame::NONE
            .fill(p.err_soft)
            .stroke(Stroke::new(1.0_f32, p.err))
            .corner_radius(CornerRadius::same(RADIUS_MD_U8))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.colored_label(p.err, error);
            });
        return;
    }
    if !preview_open && app.album.loading && app.album.entries.is_empty() {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(s.loading_captures()).color(p.muted));
            });
        });
        return;
    }
    if !preview_open && app.album.entries.is_empty() {
        ui.add_space((ui.available_height() * 0.25).max(20.0));
        ui.vertical_centered(|ui| {
            let (mark, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
            draw_ui_icon(ui.painter(), mark, UiIcon::Capture, p.muted);
            ui.add_space(10.0);
            ui.label(
                RichText::new(s.empty_album_title())
                    .size(15.0)
                    .strong()
                    .color(p.text),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(s.empty_album_sub())
                    .size(LABEL_SIZE)
                    .color(p.muted),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let total_w = compact_btn_width(ui, true, Some(s.new_capture()))
                    + ui.spacing().item_spacing.x
                    + compact_btn_width(ui, true, Some(s.paste_short()));
                ui.add_space(((ui.available_width() - total_w) * 0.5).max(0.0));
                if compact_btn(
                    ui,
                    Some(UiIcon::Capture),
                    Some(s.new_capture()),
                    s.new_capture(),
                    true,
                    BtnKind::SolidAccent,
                    p,
                )
                .clicked()
                {
                    app.toggle(ui.ctx());
                }
                if compact_btn(
                    ui,
                    Some(UiIcon::Paste),
                    Some(s.paste_short()),
                    s.paste_clipboard(),
                    true,
                    BtnKind::Subtle,
                    p,
                )
                .clicked()
                {
                    request_editor_action(app, EditorDiscardAction::Paste, ui.ctx());
                }
            });
        });
        return;
    }

    // Keyboard shortcut: Ctrl+A selects all visible/filtered album items when not typing.
    if !preview_open
        && app.album.batch_modal.is_none()
        && app.album.deletion.is_none()
        && !ui.ctx().wants_keyboard_input()
        && ui
            .ctx()
            .input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A))
    {
        app.album.select_all_filtered();
    }

    // Compact filter bar: Favorites toggle, Date range, Tag filter, Select all.
    // It stays behind the preview so the grid does not move; the modal blocks its input.
    render_album_filter_bar(app, ui, p, s);
    if app.album.selected_count() > 0 {
        ui.add_space(6.0);
        render_album_batch_bar(app, ui, p, s);
    }
    ui.add_space(6.0);

    let total = app.album.update_filter();
    if !preview_open && total == 0 {
        ui.add_space(48.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(s.no_matches())
                    .size(SECTION_SIZE)
                    .strong()
                    .color(p.text),
            );
            ui.add_space(8.0);
            if compact_btn(
                ui,
                Some(UiIcon::Clear),
                Some(s.clear_filters()),
                s.clear_filters(),
                true,
                BtnKind::Subtle,
                p,
            )
            .clicked()
            {
                app.album.clear_filters();
            }
        });
        return;
    }

    let gap = 8.0;
    let columns = ((ui.available_width() + gap) / 188.0).floor().max(1.0) as usize;
    let width =
        ((ui.available_width() - (columns - 1) as f32 * gap - 8.0) / columns as f32).max(120.0);
    let meta_h = 30.0;
    let well_h = (width * 0.58).round();
    let height = well_h + meta_h;
    let rows = total.div_ceil(columns);

    let mut preview_path: Option<PathBuf> = None;
    let mut open_in_editor: Option<PathBuf> = None;
    let mut copy_path: Option<PathBuf> = None;
    let mut open_ext_path: Option<PathBuf> = None;
    let mut delete_path: Option<PathBuf> = None;
    let mut star_toggle_path: Option<PathBuf> = None;
    let mut select_toggle_path: Option<PathBuf> = None;
    let mut select_range_path: Option<PathBuf> = None;
    let any_selected = app.album.selected_count() > 0;

    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, height, rows, |ui, range| {
            app.album.visible_range(range.start * columns..(range.end * columns).min(total));
            for row in range {
                ui.horizontal(|ui| {
                    for pos in row * columns..((row + 1) * columns).min(total) {
                        let entry_idx = app.album.filtered_index(pos);
                        let entry = app.album.entries[entry_idx].clone();
                        let sense = if preview_open {
                            egui::Sense::hover()
                        } else {
                            egui::Sense::click()
                        };
                        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), sense);

                        let well_rect = Rect::from_min_size(
                            rect.min + egui::vec2(1.0, 1.0),
                            egui::vec2(width - 2.0, well_h - 1.0),
                        );

                        // Hover quick actions at top-right of thumbnail
                        let pointer_in_tile = !preview_open && ui.rect_contains_pointer(rect);
                        let is_selected = app.album.is_selected(&entry.path);
                        let is_starred = app.album.is_starred(&entry.path);
                        let highlighted =
                            !preview_open && (response.has_focus() || pointer_in_tile || is_selected);

                        let border_col = if is_selected {
                            p.accent_bright
                        } else if highlighted {
                            p.accent
                        } else {
                            p.line
                        };
                        ui.painter().rect_filled(
                            rect,
                            RADIUS_MD,
                            if is_selected { p.select } else { p.bar },
                        );
                        ui.painter().rect_filled(well_rect, RADIUS_SM, p.canvas);

                        match app.album.thumbnails.get(&entry.path) {
                            Some(Ok(picture)) => {
                                let fit = picture.texture.size_vec2().max(egui::vec2(1.0, 1.0));
                                let scale = ((well_rect.width() - 6.0) / fit.x)
                                    .min((well_rect.height() - 6.0) / fit.y)
                                    .max(0.01);
                                let dest = Rect::from_center_size(well_rect.center(), fit * scale);
                                egui::Image::new(egui::load::SizedTexture::new(
                                    picture.texture.id(),
                                    dest.size(),
                                ))
                                .paint_at(ui, dest);
                            }
                            Some(Err(_)) => {
                                ui.painter().text(
                                    well_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    s.preview_unavailable(),
                                    egui::FontId::proportional(CAPTION_SIZE),
                                    p.muted,
                                );
                            }
                            None => {
                                ui.painter().text(
                                    well_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    s.loading_thumb(),
                                    egui::FontId::proportional(CAPTION_SIZE),
                                    p.muted,
                                );
                                app.album.request_thumb(&entry.path, ui.ctx());
                            }
                        }

                        // Compact single-line footer inside tile
                        let footer_rect = Rect::from_min_max(
                            egui::pos2(rect.left() + 7.0, well_rect.bottom()),
                            egui::pos2(rect.right() - 7.0, rect.bottom()),
                        );
                        let size_str = file_size(entry.bytes);
                        let size_galley = ui.painter().layout_no_wrap(
                            size_str,
                            egui::FontId::proportional(CAPTION_SIZE),
                            p.muted,
                        );
                        let size_w = size_galley.size().x;
                        ui.painter().galley(
                            egui::pos2(
                                footer_rect.right() - size_w,
                                footer_rect.center().y - size_galley.size().y * 0.5,
                            ),
                            size_galley,
                            p.muted,
                        );
                        let name_max_w = (footer_rect.width() - size_w - 8.0).max(24.0);
                        let name_galley = ui.painter().layout_no_wrap(
                            entry.name.clone(),
                            egui::FontId::proportional(LABEL_SIZE),
                            p.text,
                        );
                        ui.painter()
                            .with_clip_rect(Rect::from_min_size(
                                egui::pos2(footer_rect.left(), footer_rect.top()),
                                egui::vec2(name_max_w, footer_rect.height()),
                            ))
                            .galley(
                                egui::pos2(
                                    footer_rect.left(),
                                    footer_rect.center().y - name_galley.size().y * 0.5,
                                ),
                                name_galley,
                                p.text,
                            );

                        // Hover quick action overlay bar (Edit, Copy, Open, Delete)
                        let mut quick_clicked = false;
                        // Top-left selection checkbox and favorite star
                        if !preview_open && (pointer_in_tile || is_selected || any_selected || is_starred) {
                            let mut left_x = well_rect.left() + 5.0;
                            if pointer_in_tile || is_selected || any_selected {
                                let cb_rect = Rect::from_min_size(
                                    egui::pos2(left_x, well_rect.top() + 5.0),
                                    egui::vec2(18.0, 18.0),
                                );
                                let cb_resp = ui.interact(
                                    cb_rect,
                                    ui.make_persistent_id(("tile_sel", &entry.path)),
                                    egui::Sense::click(),
                                );
                                let cb_fill = if is_selected {
                                    p.accent
                                } else {
                                    Color32::from_rgba_unmultiplied(20, 22, 26, 200)
                                };
                                ui.painter().rect_filled(cb_rect, 4.0, cb_fill);
                                ui.painter().rect_stroke(
                                    cb_rect,
                                    4.0,
                                    Stroke::new(
                                        1.0_f32,
                                        if is_selected {
                                            p.accent_bright
                                        } else {
                                            Color32::from_white_alpha(120)
                                        },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                if is_selected {
                                    draw_ui_icon(
                                        ui.painter(),
                                        cb_rect.shrink(3.5),
                                        UiIcon::Check,
                                        Color32::WHITE,
                                    );
                                }
                                if cb_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(s.select_card_tip())
                                    .clicked()
                                {
                                    quick_clicked = true;
                                    if ui.input(|i| i.modifiers.shift) {
                                        select_range_path = Some(entry.path.clone());
                                    } else {
                                        select_toggle_path = Some(entry.path.clone());
                                    }
                                }
                                left_x += 22.0;
                            }
                            if pointer_in_tile || is_starred {
                                let star_rect = Rect::from_min_size(
                                    egui::pos2(left_x, well_rect.top() + 4.0),
                                    egui::vec2(20.0, 20.0),
                                );
                                let star_resp = ui.interact(
                                    star_rect,
                                    ui.make_persistent_id(("tile_star", &entry.path)),
                                    egui::Sense::click(),
                                );
                                ui.painter().rect_filled(
                                    star_rect,
                                    4.0,
                                    Color32::from_rgba_unmultiplied(20, 22, 26, 205),
                                );
                                let star_col = if is_starred {
                                    Color32::from_rgb(245, 190, 40)
                                } else {
                                    Color32::from_rgb(220, 224, 232)
                                };
                                draw_ui_icon(
                                    ui.painter(),
                                    star_rect.shrink(3.0),
                                    if is_starred {
                                        UiIcon::StarFilled
                                    } else {
                                        UiIcon::Star
                                    },
                                    star_col,
                                );
                                if star_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(s.star_toggle_tip(is_starred))
                                    .clicked()
                                {
                                    quick_clicked = true;
                                    star_toggle_path = Some(entry.path.clone());
                                }
                            }
                        }

                        // Compact tag badges along bottom-left of thumbnail well
                        let tags = app.album.tags_for(&entry.path);
                        if !tags.is_empty() {
                            let mut tx = well_rect.left() + 5.0;
                            let max_x = well_rect.right() - 5.0;
                            let ty = well_rect.bottom() - 19.0;
                            for (ti, tag) in tags.iter().enumerate() {
                                let label = if ti == 2 && tags.len() > 3 {
                                    format!("+{}", tags.len() - 2)
                                } else {
                                    format!("#{tag}")
                                };
                                let g = ui.painter().layout_no_wrap(
                                    label,
                                    egui::FontId::proportional(10.0),
                                    Color32::from_rgb(236, 240, 248),
                                );
                                let pill_w = g.size().x + 8.0;
                                if tx + pill_w > max_x {
                                    break;
                                }
                                let pill = Rect::from_min_size(
                                    egui::pos2(tx, ty),
                                    egui::vec2(pill_w, 15.0),
                                );
                                ui.painter().rect_filled(
                                    pill,
                                    3.0,
                                    Color32::from_rgba_unmultiplied(18, 22, 30, 215),
                                );
                                ui.painter().galley(
                                    egui::pos2(pill.left() + 4.0, pill.center().y - g.size().y * 0.5),
                                    g,
                                    Color32::from_rgb(236, 240, 248),
                                );
                                tx += pill_w + 3.0;
                                if ti == 2 {
                                    break;
                                }
                            }
                        }

                        if pointer_in_tile {
                            let btn_sz = 22.0;
                            let strip_w = btn_sz * 4.0 + 7.0;
                            let strip_rect = Rect::from_min_size(
                                egui::pos2(
                                    well_rect.right() - strip_w - 4.0,
                                    well_rect.top() + 4.0,
                                ),
                                egui::vec2(strip_w, btn_sz + 4.0),
                            );
                            ui.painter().rect_filled(
                                strip_rect,
                                RADIUS_SM,
                                Color32::from_rgba_unmultiplied(20, 22, 26, 225),
                            );
                            ui.painter().rect_stroke(
                                strip_rect,
                                RADIUS_SM,
                                Stroke::new(1.0_f32, Color32::from_white_alpha(40)),
                                egui::StrokeKind::Inside,
                            );
                            for (slot, (ic, tip, danger)) in [
                                (UiIcon::Editor, s.edit_image(), false),
                                (UiIcon::Copy, s.copy_image(), false),
                                (UiIcon::Open, s.open_external(), false),
                                (UiIcon::Delete, s.delete(), true),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                let cell_r = Rect::from_min_size(
                                    egui::pos2(
                                        strip_rect.left() + 2.0 + slot as f32 * (btn_sz + 1.0),
                                        strip_rect.top() + 2.0,
                                    ),
                                    egui::vec2(btn_sz, btn_sz),
                                );
                                let q_resp = ui.interact(
                                    cell_r,
                                    ui.make_persistent_id(("tile_q", &entry.path, slot)),
                                    egui::Sense::click(),
                                );
                                if q_resp.hovered() {
                                    ui.painter().rect_filled(
                                        cell_r,
                                        2.0,
                                        if danger {
                                            Color32::from_rgb(190, 45, 45)
                                        } else {
                                            Color32::from_white_alpha(38)
                                        },
                                    );
                                }
                                draw_ui_icon(
                                    ui.painter(),
                                    cell_r.shrink(4.0),
                                    ic,
                                    Color32::from_rgb(240, 242, 245),
                                );
                                if q_resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    quick_clicked = true;
                                    match slot {
                                        0 => open_in_editor = Some(entry.path.clone()),
                                        1 => copy_path = Some(entry.path.clone()),
                                        2 => open_ext_path = Some(entry.path.clone()),
                                        3 => delete_path = Some(entry.path.clone()),
                                        _ => {}
                                    }
                                }
                            }
                        }

                        ui.painter().rect_stroke(
                            rect,
                            RADIUS_MD,
                            Stroke::new(if highlighted { 1.6_f32 } else { 1.0_f32 }, border_col),
                            egui::StrokeKind::Inside,
                        );

                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &entry.name)
                        });

                        compact_context_menu(&response, 156.0, p, |ui| {
                            let action = |ui: &mut egui::Ui, icon, text| {
                                context_menu_action(ui, icon, text, None, p)
                            };
                            if action(ui, UiIcon::Preview, s.preview_image()) {
                                preview_path = Some(entry.path.clone());
                            }
                            if action(ui, UiIcon::Editor, s.edit_image()) {
                                open_in_editor = Some(entry.path.clone());
                            }
                            if action(ui, UiIcon::Copy, s.copy_image()) {
                                copy_path = Some(entry.path.clone());
                            }
                            if action(ui, UiIcon::Open, s.open_external()) {
                                open_ext_path = Some(entry.path.clone());
                            }
                            context_menu_separator(ui);
                            if action(
                                ui,
                                if is_starred {
                                    UiIcon::StarFilled
                                } else {
                                    UiIcon::Star
                                },
                                s.star_toggle_tip(is_starred),
                            ) {
                                star_toggle_path = Some(entry.path.clone());
                            }
                            if action(ui, UiIcon::Check, s.select_card_tip()) {
                                select_toggle_path = Some(entry.path.clone());
                            }
                            context_menu_separator(ui);
                            if action(ui, UiIcon::Delete, s.delete()) {
                                delete_path = Some(entry.path.clone());
                            }
                        });

                        let dims_label = match app.album.thumbnails.get(&entry.path) {
                            Some(Ok(pic)) => format!(" · {}×{}", pic.size[0], pic.size[1]),
                            _ => String::new(),
                        };
                        let hover_tip = format!(
                            "{}{} · {} · {}",
                            entry.name,
                            dims_label,
                            format_modified(entry.modified, s),
                            s.preview_image()
                        );
                        if !preview_open
                            && !quick_clicked
                            && response
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(hover_tip)
                                .clicked()
                        {
                            let mods = ui.input(|i| i.modifiers);
                            if mods.shift {
                                select_range_path = Some(entry.path.clone());
                            } else if mods.command || mods.ctrl {
                                select_toggle_path = Some(entry.path.clone());
                            } else {
                                preview_path = Some(entry.path.clone());
                            }
                        }
                    }
                });
            }
        });

    if let Some(path) = star_toggle_path {
        app.album.toggle_star(&path);
    }
    if let Some(path) = select_toggle_path {
        app.album.toggle_select(&path);
    }
    if let Some(path) = select_range_path {
        app.album.select_range_to(&path);
    }
    if let Some(path) = preview_path {
        app.album.open_preview(path, ui.ctx());
    }
    if app.album.preview.is_some() {
        render_album_preview(
            app,
            ui.ctx(),
            total,
            p,
            s,
            &mut open_in_editor,
            &mut copy_path,
            &mut open_ext_path,
            &mut delete_path,
        );
    }
    if let Some(path) = copy_path {
        app.album.copy(path, app.config.copy_png, ui.ctx(), s);
    }
    if let Some(path) = open_ext_path {
        app.native.open_path(&path);
    }
    if let Some(path) = delete_path {
        app.album.request_delete(&path);
    }
    if let Some(path) = open_in_editor {
        app.album.close_preview();
        request_editor_action(app, EditorDiscardAction::OpenFile(path), ui.ctx());
    }
}

/// A dropdown that matches the `compact_btn` controls beside it.
fn filter_dropdown(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    p: Palette,
    options: impl FnOnce(&mut egui::Ui),
) {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::proportional(LABEL_SIZE),
        p.text,
    );
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 32.0, CONTROL_H),
        egui::Sense::click(),
    );
    let id = egui::Id::new(id);
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let lit = open || resp.hovered();
    ui.painter()
        .rect_filled(rect, RADIUS_SM, if lit { p.hover } else { p.panel });
    ui.painter().rect_stroke(
        rect,
        RADIUS_SM,
        Stroke::new(1.0_f32, if lit { p.muted } else { p.line }),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 8.0, rect.center().y - galley.size().y * 0.5),
        galley,
        p.text,
    );
    draw_ui_icon(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(rect.right() - 13.0, rect.center().y),
            Vec2::splat(13.5),
        ),
        UiIcon::ChevronDown,
        if lit { p.text } else { p.muted },
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, label));
    focus_ring(ui, &resp, p);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    egui::Popup::menu(&resp)
        .id(id)
        .frame(
            egui::Frame::new()
                .inner_margin(4)
                .corner_radius(RADIUS_MD_U8)
                .fill(p.bar)
                .stroke(Stroke::new(1.0_f32, p.line)),
        )
        .show(|ui| {
            ui.set_min_width(rect.width().max(132.0));
            egui::ScrollArea::vertical().max_height(280.0).show(ui, options);
        });
}

fn filter_option(ui: &mut egui::Ui, selected: bool, text: &str) -> bool {
    let clicked = ui.add(egui::Button::selectable(selected, text)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn render_album_filter_bar(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    use crate::album::DateRangeFilter;
    let starred_count = app.album.starred_count();
    let all_tags = app.album.all_tags();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);

        let fav_label = if starred_count > 0 {
            format!("{} ({starred_count})", s.favorites_only())
        } else {
            s.favorites_only().to_owned()
        };
        if compact_btn(
            ui,
            Some(if app.album.only_starred {
                UiIcon::StarFilled
            } else {
                UiIcon::Star
            }),
            Some(&fav_label),
            s.favorites_only(),
            true,
            if app.album.only_starred {
                BtnKind::ActiveTool
            } else {
                BtnKind::Subtle
            },
            p,
        )
        .clicked()
        {
            app.album.only_starred = !app.album.only_starred;
        }

        let date_label = match app.album.date_range {
            DateRangeFilter::All => s.date_all(),
            DateRangeFilter::Today => s.date_today(),
            DateRangeFilter::Last7Days => s.date_last_7(),
            DateRangeFilter::Last30Days => s.date_last_30(),
            DateRangeFilter::Custom => s.date_custom(),
        };
        filter_dropdown(ui, "album_date_filter", date_label, p, |ui| {
            for (val, text) in [
                (DateRangeFilter::All, s.date_all()),
                (DateRangeFilter::Today, s.date_today()),
                (DateRangeFilter::Last7Days, s.date_last_7()),
                (DateRangeFilter::Last30Days, s.date_last_30()),
                (DateRangeFilter::Custom, s.date_custom()),
            ] {
                if filter_option(ui, app.album.date_range == val, text) {
                    app.album.date_range = val;
                }
            }
        });

        if app.album.date_range == DateRangeFilter::Custom {
            ui.add_sized(
                egui::vec2(104.0, 24.0),
                egui::TextEdit::singleline(&mut app.album.custom_date_from)
                    .hint_text(s.date_from_hint())
                    .font(egui::FontId::monospace(CAPTION_SIZE)),
            );
            ui.label(RichText::new("–").color(p.muted));
            ui.add_sized(
                egui::vec2(104.0, 24.0),
                egui::TextEdit::singleline(&mut app.album.custom_date_to)
                    .hint_text(s.date_to_hint())
                    .font(egui::FontId::monospace(CAPTION_SIZE)),
            );
            let (_, _, invalid) = app.album.custom_date_bounds();
            if invalid {
                ui.label(RichText::new(s.date_invalid()).size(CAPTION_SIZE).color(p.err));
            }
        }

        if !all_tags.is_empty() || app.album.active_tag.is_some() {
            let tag_selected_text = app
                .album
                .active_tag
                .as_ref()
                .map(|t| format!("#{t}"))
                .unwrap_or_else(|| s.all_tags_label().to_owned());
            filter_dropdown(ui, "album_tag_filter", &tag_selected_text, p, |ui| {
                if filter_option(ui, app.album.active_tag.is_none(), s.all_tags_label()) {
                    app.album.active_tag = None;
                }
                for (tag, count) in &all_tags {
                    let active = app
                        .album
                        .active_tag
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(tag));
                    if filter_option(ui, active, &format!("#{tag} ({count})")) {
                        app.album.active_tag = Some(tag.clone());
                    }
                }
            });
        }

        if app.album.has_active_filters()
            && compact_btn(
                ui,
                Some(UiIcon::Clear),
                Some(s.clear_filters()),
                s.clear_filters(),
                true,
                BtnKind::Subtle,
                p,
            )
            .clicked()
        {
            app.album.clear_filters();
        }

        if app.album.selected_count() == 0
            && compact_btn(
                ui,
                Some(UiIcon::Check),
                Some(s.select_all_label()),
                s.select_all_label(),
                !app.album.entries.is_empty(),
                BtnKind::Subtle,
                p,
            )
            .clicked()
        {
            app.album.select_all_filtered();
        }
    });
}

fn render_album_batch_bar(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    let selected_paths: Vec<PathBuf> = app
        .album
        .selected_entries_ordered()
        .into_iter()
        .map(|e| e.path)
        .collect();
    let count = selected_paths.len();
    let all_starred = !selected_paths.is_empty()
        && selected_paths.iter().all(|path| app.album.is_starred(path));

    egui::Frame::NONE
        .fill(p.select)
        .stroke(Stroke::new(1.0_f32, p.accent))
        .corner_radius(CornerRadius::same(RADIUS_MD_U8))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                ui.label(
                    RichText::new(s.album_selected_count(count))
                        .size(LABEL_SIZE)
                        .strong()
                        .color(p.text),
                );
                if compact_btn(
                    ui,
                    None,
                    Some(s.select_all_label()),
                    s.select_all_label(),
                    true,
                    BtnKind::Subtle,
                    p,
                )
                .clicked()
                {
                    app.album.select_all_filtered();
                }
                if compact_btn(
                    ui,
                    Some(UiIcon::Clear),
                    Some(s.clear_selection_label()),
                    s.clear_selection_label(),
                    true,
                    BtnKind::Subtle,
                    p,
                )
                .clicked()
                {
                    app.album.clear_selection();
                }
                bar_divider(ui, 22.0, p);

                if compact_btn(
                    ui,
                    Some(if all_starred {
                        UiIcon::Star
                    } else {
                        UiIcon::StarFilled
                    }),
                    Some(if all_starred {
                        s.batch_unstar()
                    } else {
                        s.batch_star()
                    }),
                    s.batch_star(),
                    true,
                    BtnKind::Subtle,
                    p,
                )
                .clicked()
                {
                    app.album.set_star_many(&selected_paths, !all_starred);
                }

                let te = ui.add_sized(
                    egui::vec2(148.0, 24.0),
                    egui::TextEdit::singleline(&mut app.album.batch_tag_draft)
                        .hint_text(s.tag_add_hint())
                        .font(egui::FontId::proportional(CAPTION_SIZE)),
                );
                let add_tags = (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                    || compact_btn(
                        ui,
                        Some(UiIcon::Tag),
                        Some(s.tag_add_btn()),
                        s.tag_add_btn(),
                        !app.album.batch_tag_draft.trim().is_empty(),
                        BtnKind::Subtle,
                        p,
                    )
                    .clicked();
                if add_tags && !app.album.batch_tag_draft.trim().is_empty() {
                    let raw = std::mem::take(&mut app.album.batch_tag_draft);
                    app.album.add_tags(&selected_paths, &raw);
                }

                bar_divider(ui, 22.0, p);
                if compact_btn(
                    ui,
                    Some(UiIcon::Editor),
                    Some(s.batch_rename()),
                    s.batch_rename(),
                    true,
                    BtnKind::Subtle,
                    p,
                )
                .clicked()
                {
                    app.album.open_batch_rename();
                }
                if compact_btn(
                    ui,
                    Some(UiIcon::Folder),
                    Some(s.batch_move()),
                    s.batch_move(),
                    true,
                    BtnKind::Subtle,
                    p,
                )
                .clicked()
                {
                    app.album.open_batch_move();
                }
                if compact_btn(
                    ui,
                    Some(UiIcon::Delete),
                    Some(s.batch_delete()),
                    s.batch_delete(),
                    true,
                    BtnKind::Danger,
                    p,
                )
                .clicked()
                {
                    app.album.open_batch_delete();
                }
            });
        });
}

fn render_album_batch_modal(app: &mut App, ctx: &egui::Context, p: Palette, s: &Strings) {
    use crate::album::{BatchModal, BatchRowStatus};
    let Some(modal_kind) = app.album.batch_modal.clone() else {
        return;
    };
    let screen = ctx.content_rect();
    let backdrop = if p.light {
        Color32::from_rgba_unmultiplied(15, 23, 42, 110)
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 170)
    };
    egui::Area::new(egui::Id::new("album_batch_modal_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, egui::Sense::click());
            ui.painter().rect_filled(screen, 0.0, backdrop);
            if resp.clicked() && !app.album.batch_running() {
                app.album.close_batch_modal();
            }
        });

    let modal_w = (screen.width() - 48.0).clamp(360.0, 680.0);
    let mut should_close = false;
    let mut run_rename = false;
    let mut run_move = false;
    let mut run_delete = false;
    let mut pick_folder = false;

    egui::Area::new(egui::Id::new("album_batch_modal_card"))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(p.panel)
                .stroke(Stroke::new(1.0_f32, p.line))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(16))
                .shadow(egui::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(120),
                })
                .show(ui, |ui| {
                    ui.set_width(modal_w);
                    match modal_kind {
                        BatchModal::Rename(mut st) => {
                            let plan = app.album.plan_batch_rename(&st);
                            let ready = plan
                                .iter()
                                .filter(|r| r.status == BatchRowStatus::Ready)
                                .count();
                            let conflicts =
                                plan.iter().filter(|r| r.status.is_conflict()).count();

                            ui.label(
                                RichText::new(s.batch_rename_title(plan.len()))
                                    .size(SECTION_SIZE)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(8.0);

                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                                ui.label(RichText::new(s.batch_rename_pattern()).size(LABEL_SIZE).color(p.muted));
                                ui.add_sized(
                                    egui::vec2(200.0, 24.0),
                                    egui::TextEdit::singleline(&mut st.pattern)
                                        .font(egui::FontId::monospace(LABEL_SIZE)),
                                );
                                ui.label(RichText::new(s.batch_rename_start()).size(LABEL_SIZE).color(p.muted));
                                ui.add(
                                    egui::DragValue::new(&mut st.start_index)
                                        .range(0..=99999)
                                        .speed(1),
                                );
                            });
                            ui.label(
                                RichText::new(s.batch_rename_pattern_hint())
                                    .size(CAPTION_SIZE)
                                    .color(p.muted),
                            );
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                                ui.label(RichText::new(s.batch_rename_find()).size(LABEL_SIZE).color(p.muted));
                                ui.add_sized(
                                    egui::vec2(140.0, 24.0),
                                    egui::TextEdit::singleline(&mut st.find),
                                );
                                ui.label(RichText::new(s.batch_rename_replace()).size(LABEL_SIZE).color(p.muted));
                                ui.add_sized(
                                    egui::vec2(140.0, 24.0),
                                    egui::TextEdit::singleline(&mut st.replace),
                                );
                            });

                            ui.add_space(10.0);
                            render_batch_preview_table(ui, &plan, p, s);
                            ui.add_space(8.0);

                            ui.label(
                                RichText::new(s.batch_summary(ready, conflicts))
                                    .size(LABEL_SIZE)
                                    .color(if conflicts > 0 { p.err } else { p.muted }),
                            );
                            if conflicts > 0 {
                                ui.label(
                                    RichText::new(s.batch_resolve_conflicts_hint())
                                        .size(CAPTION_SIZE)
                                        .color(p.err),
                                );
                            }
                            if let Some(err) = &st.error {
                                ui.label(RichText::new(err).size(CAPTION_SIZE).color(p.err));
                            }

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let can_apply = !st.running && ready > 0 && conflicts == 0;
                                    if compact_btn(
                                        ui,
                                        Some(UiIcon::Check),
                                        Some(s.batch_apply()),
                                        s.batch_apply(),
                                        can_apply,
                                        BtnKind::SolidAccent,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        run_rename = true;
                                    }
                                    if compact_btn(
                                        ui,
                                        None,
                                        Some(s.cancel()),
                                        s.cancel(),
                                        !st.running,
                                        BtnKind::Subtle,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        should_close = true;
                                    }
                                });
                            });
                            if let Some(BatchModal::Rename(cur)) = &mut app.album.batch_modal {
                                cur.pattern = st.pattern;
                                cur.start_index = st.start_index;
                                cur.find = st.find;
                                cur.replace = st.replace;
                            }
                        }
                        BatchModal::Move(mut st) => {
                            let target_path = PathBuf::from(st.target_dir.trim());
                            let plan = if st.target_dir.trim().is_empty() {
                                Vec::new()
                            } else {
                                app.album.plan_batch_move(&target_path)
                            };
                            let ready = plan
                                .iter()
                                .filter(|r| r.status == BatchRowStatus::Ready)
                                .count();
                            let conflicts =
                                plan.iter().filter(|r| r.status.is_conflict()).count();

                            ui.label(
                                RichText::new(s.batch_move_title(app.album.selected_count()))
                                    .size(SECTION_SIZE)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(8.0);

                            ui.horizontal(|ui| {
                                ui.label(RichText::new(s.batch_move_dest()).size(LABEL_SIZE).color(p.muted));
                                let te_w = (modal_w - 230.0).max(160.0);
                                ui.add_sized(
                                    egui::vec2(te_w, 24.0),
                                    egui::TextEdit::singleline(&mut st.target_dir)
                                        .font(egui::FontId::monospace(CAPTION_SIZE)),
                                );
                                if compact_btn(
                                    ui,
                                    Some(UiIcon::Folder),
                                    Some(s.batch_move_browse()),
                                    s.batch_move_browse(),
                                    !st.picking_folder && !st.running,
                                    BtnKind::Subtle,
                                    p,
                                )
                                .clicked()
                                {
                                    pick_folder = true;
                                }
                            });

                            ui.add_space(6.0);
                            ui.checkbox(&mut st.skip_conflicts, s.batch_move_skip_conflicts());
                            ui.add_space(8.0);
                            render_batch_preview_table(ui, &plan, p, s);
                            ui.add_space(8.0);

                            ui.label(
                                RichText::new(s.batch_summary(ready, conflicts))
                                    .size(LABEL_SIZE)
                                    .color(if conflicts > 0 && !st.skip_conflicts {
                                        p.err
                                    } else {
                                        p.muted
                                    }),
                            );
                            if conflicts > 0 && !st.skip_conflicts {
                                ui.label(
                                    RichText::new(s.batch_resolve_conflicts_hint())
                                        .size(CAPTION_SIZE)
                                        .color(p.err),
                                );
                            }
                            if let Some(err) = &st.error {
                                ui.label(RichText::new(err).size(CAPTION_SIZE).color(p.err));
                            }

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let can_apply = !st.running
                                        && !st.target_dir.trim().is_empty()
                                        && ready > 0
                                        && (conflicts == 0 || st.skip_conflicts);
                                    if compact_btn(
                                        ui,
                                        Some(UiIcon::Check),
                                        Some(s.batch_apply()),
                                        s.batch_apply(),
                                        can_apply,
                                        BtnKind::SolidAccent,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        run_move = true;
                                    }
                                    if compact_btn(
                                        ui,
                                        None,
                                        Some(s.cancel()),
                                        s.cancel(),
                                        !st.running,
                                        BtnKind::Subtle,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        should_close = true;
                                    }
                                });
                            });
                            if let Some(BatchModal::Move(cur)) = &mut app.album.batch_modal {
                                cur.target_dir = st.target_dir;
                                cur.skip_conflicts = st.skip_conflicts;
                            }
                        }
                        BatchModal::Delete(st) => {
                            ui.label(
                                RichText::new(s.batch_delete_title(st.paths.len()))
                                    .size(SECTION_SIZE)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(8.0);
                            egui::ScrollArea::vertical()
                                .max_height(180.0)
                                .show(ui, |ui| {
                                    for path in &st.paths {
                                        let name = path
                                            .file_name()
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_default();
                                        ui.label(RichText::new(name).size(CAPTION_SIZE).color(p.muted));
                                    }
                                });
                            if let Some(err) = &st.error {
                                ui.add_space(6.0);
                                ui.label(RichText::new(err).size(CAPTION_SIZE).color(p.err));
                            }
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if compact_btn(
                                        ui,
                                        Some(UiIcon::Delete),
                                        Some(s.delete()),
                                        s.delete(),
                                        !st.running,
                                        BtnKind::Danger,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        run_delete = true;
                                    }
                                    if compact_btn(
                                        ui,
                                        None,
                                        Some(s.cancel()),
                                        s.cancel(),
                                        !st.running,
                                        BtnKind::Subtle,
                                        p,
                                    )
                                    .clicked()
                                    {
                                        should_close = true;
                                    }
                                });
                            });
                        }
                    }
                });
        });

    if should_close {
        app.album.close_batch_modal();
    } else if pick_folder {
        app.album.pick_batch_move_folder(ctx, s.batch_move_dest());
    } else if run_rename {
        app.album.execute_batch_rename(ctx);
    } else if run_move {
        app.album.execute_batch_move(ctx);
    } else if run_delete {
        app.album.execute_batch_delete(ctx);
    }
}

fn render_batch_preview_table(
    ui: &mut egui::Ui,
    rows: &[crate::album::BatchPreviewRow],
    p: Palette,
    s: &Strings,
) {
    use crate::album::BatchRowStatus;
    egui::Frame::NONE
        .fill(p.bg)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(CornerRadius::same(RADIUS_SM_U8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let col_src = (avail_w * 0.34).max(90.0);
            let col_dst = (avail_w * 0.36).max(90.0);
            ui.horizontal(|ui| {
                ui.allocate_ui(egui::vec2(col_src, 18.0), |ui| {
                    ui.label(RichText::new(s.batch_col_source()).size(CAPTION_SIZE).strong().color(p.muted));
                });
                ui.allocate_ui(egui::vec2(col_dst, 18.0), |ui| {
                    ui.label(RichText::new(s.batch_col_target()).size(CAPTION_SIZE).strong().color(p.muted));
                });
                ui.label(RichText::new(s.batch_col_status()).size(CAPTION_SIZE).strong().color(p.muted));
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(210.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for row in rows {
                        let (status_text, status_col) = match &row.status {
                            BatchRowStatus::Ready => (s.batch_status_ready().to_owned(), p.success),
                            BatchRowStatus::Unchanged => {
                                (s.batch_status_unchanged().to_owned(), p.muted)
                            }
                            BatchRowStatus::SameFolder => {
                                (s.batch_status_same_folder().to_owned(), p.muted)
                            }
                            BatchRowStatus::ConflictExists => {
                                (s.batch_status_conflict_exists().to_owned(), p.err)
                            }
                            BatchRowStatus::ConflictDuplicate => {
                                (s.batch_status_conflict_dup().to_owned(), p.err)
                            }
                            BatchRowStatus::InvalidName(reason) => {
                                (format!("{}: {reason}", s.batch_status_invalid()), p.err)
                            }
                        };
                        ui.horizontal(|ui| {
                            ui.allocate_ui(egui::vec2(col_src, 18.0), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&row.source_name)
                                            .monospace()
                                            .size(CAPTION_SIZE)
                                            .color(p.muted),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.allocate_ui(egui::vec2(col_dst, 18.0), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&row.target_name)
                                            .monospace()
                                            .size(CAPTION_SIZE)
                                            .color(if row.status.is_conflict() {
                                                p.err
                                            } else {
                                                p.text
                                            }),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.add(
                                egui::Label::new(
                                    RichText::new(status_text)
                                        .size(CAPTION_SIZE)
                                        .color(status_col),
                                )
                                .truncate(),
                            );
                        });
                    }
                });
        });
}

const HUD_TEXT_H: f32 = 18.0;
const HUD_ACTION_GAP: f32 = 6.0;
const HUD_PAD_Y: i8 = 7;
const HUD_BORDER: f32 = 1.0;
pub(super) const SCROLL_HUD_SIZE: Vec2 = egui::vec2(
    480.0,
    2.0 * (HUD_BORDER + HUD_PAD_Y as f32 + HUD_TEXT_H) + HUD_ACTION_GAP + CONTROL_H,
);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ScrollHudAction {
    Drag(Pos2),
    ToggleAuto,
    AddFrame,
    Cancel,
    Finish,
}

pub(super) fn render_scroll_hud(
    ctx: &egui::Context,
    live: &super::LiveScrollCapture,
    p: Palette,
    s: &Strings,
) -> Option<ScrollHudAction> {
    use ScrollHudAction::*;
    use crate::scroll_capture::ScrollLimitReason;

    let session = &live.session;
    let auto = live.is_auto_scrolling();
    let can_capture = session.limit_hit.is_none();
    let status = s.scroll_hud_status(
        session.frames.len(),
        session.width(),
        session.stitched_height(),
        session.memory_used_bytes() as f32 / (1024.0 * 1024.0),
        session.memory_limit_bytes as f32 / (1024.0 * 1024.0),
    );
    let (hint, ink, dot) = match (session.limit_hit, live.error.as_deref()) {
        (Some(ScrollLimitReason::MemoryBudget), _) => (s.scroll_limit_memory(), p.err, p.err),
        (Some(ScrollLimitReason::OutputSizeLimit), _) => (s.scroll_limit_output(), p.err, p.err),
        (Some(ScrollLimitReason::MaxFrames), _) => (s.scroll_limit_frames(), p.err, p.err),
        (_, Some(err)) => (err, p.err, p.err),
        _ if auto => (s.scroll_auto_scrolling_hint(), p.muted, p.success),
        _ if live.no_auto_scroll => (s.scroll_auto_no_movement(), p.text, p.accent_bright),
        _ => (s.scroll_hud_hint(), p.muted, p.accent_bright),
    };

    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(p.bar)
                .stroke(Stroke::new(HUD_BORDER, p.line))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, HUD_PAD_Y)),
        )
        .show(ctx, |ui| {
            // Keep all spacing local to this viewport. The two text rows share a leading edge.
            *ui.visuals_mut() = super::capture_visuals(super::capture_palette(p.light));
            let dot_size = 8.0;
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
            ui.spacing_mut().interact_size.y = HUD_TEXT_H;
            let mut header = ctx.content_rect();
            header.max.y = ui.max_rect().top() + 2.0 * HUD_TEXT_H;
            let grip = egui::pos2(ui.max_rect().right() - 6.0, ui.max_rect().top() + HUD_TEXT_H);
            ui.horizontal(|ui| {
                ui.set_max_width(ui.available_width() - 22.0);
                let (indicator, _) =
                    ui.allocate_exact_size(Vec2::splat(dot_size), egui::Sense::hover());
                ui.painter().circle_filled(indicator.center(), dot_size / 2.0, dot);
                ui.add(
                    egui::Label::new(RichText::new(status).size(BODY_SIZE).strong().color(p.text))
                        .selectable(false)
                        .truncate(),
                );
            });
            ui.horizontal(|ui| {
                ui.set_max_width(ui.available_width() - 22.0);
                ui.add_space(dot_size + ui.spacing().item_spacing.x);
                ui.add(
                    egui::Label::new(RichText::new(hint).size(CAPTION_SIZE).color(ink))
                        .selectable(false)
                        .truncate(),
                );
            });

            let drag = ui
                .interact(header, ui.id().with("hud_drag"), egui::Sense::drag())
                .on_hover_cursor(egui::CursorIcon::Grab)
                .on_hover_text(s.scroll_hud_move());
            let dragging = drag.dragged_by(egui::PointerButton::Primary);
            let grip_ink = if drag.hovered() || dragging {
                p.accent_bright
            } else {
                p.muted
            };
            for x in [-2.5, 2.5] {
                for y in [-5.0, 0.0, 5.0] {
                    ui.painter().circle_filled(grip + egui::vec2(x, y), 1.25, grip_ink);
                }
            }
            if dragging {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }

            ui.add_space(HUD_ACTION_GAP);
            ui.spacing_mut().interact_size.y = CONTROL_H;
            let mut action = if dragging {
                ctx.input(|i| i.pointer.press_origin()).map(Drag)
            } else {
                None
            };
            let mut button = |ui: &mut egui::Ui, kind, text: &str, enabled| {
                let primary = kind == Finish;
                let width = if kind == ToggleAuto { 112.0 } else { 76.0 };
                let fg = if primary { p.accent_fg } else { p.text };
                let mut btn = egui::Button::new(RichText::new(text).size(LABEL_SIZE).color(fg))
                    .min_size(egui::vec2(width, CONTROL_H))
                    .corner_radius(RADIUS_MD);
                if primary {
                    btn = btn.fill(p.accent).stroke(Stroke::NONE);
                }
                if ui.add_enabled(enabled, btn).clicked() {
                    action = Some(kind);
                }
            };
            ui.horizontal(|ui| {
                let toggle = if auto {
                    s.scroll_auto_pause()
                } else {
                    s.scroll_auto_start()
                };
                button(ui, ToggleAuto, toggle, can_capture);
                if !auto {
                    button(ui, AddFrame, s.scroll_add_frame(), can_capture);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    button(ui, Finish, s.scroll_finish(), true);
                    button(ui, Cancel, s.cancel(), true);
                });
            });
            action
        })
        .inner
}

fn render_scroll_review(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    let ctx = ui.ctx().clone();
    let Some(review) = &mut app.scroll_review else {
        return;
    };
    review.ensure_preview_textures(&ctx);
    if review.show_adjustments {
        review.ensure_seam_closeup(&ctx);
    }

    let width = review.session.width();
    let total_h = review.session.stitched_height();
    let total_mp = review.session.stitched_pixels() as f64 / 1_000_000.0;
    let frames_count = review.session.frames.len();
    let exceeds = review.session.exceeds_album_limit();
    let has_low_conf = review.session.has_low_confidence_seams();
    let split_ranges = review.session.recommended_split_ranges();
    let split_parts = split_ranges.len();
    let seams = review.session.seam_y_positions();
    let exporting = review.exporting.is_some();

    let mut do_open_editor = false;
    let mut do_save_single = false;
    let mut do_save_split = false;
    let mut do_discard = false;

    let full_action_btn = |ui: &mut egui::Ui,
                           icon: UiIcon,
                           label: &str,
                           enabled: bool,
                           primary: bool|
     -> egui::Response {
        let btn_w = ui.available_width();
        let (fill, border, fg) = if !enabled {
            (p.panel, p.line, p.muted)
        } else if primary {
            (p.accent, p.accent, p.accent_fg)
        } else {
            (p.panel, p.line, p.text)
        };
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(btn_w, 30.0),
            if enabled {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        );
        let fill = if enabled && resp.hovered() {
            if primary { p.accent_bright } else { p.hover }
        } else {
            fill
        };
        ui.painter().rect_filled(rect, RADIUS_MD, fill);
        ui.painter()
            .rect_stroke(rect, RADIUS_MD, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
        let font = egui::FontId::proportional(LABEL_SIZE);
        let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
        let icon_sz = 13.0_f32;
        let gap = 7.0_f32;
        let content_w = icon_sz + gap + galley.size().x;
        let start_x = (rect.center().x - content_w * 0.5).max(rect.left() + 10.0);
        let icon_rect = Rect::from_center_size(
            egui::pos2(start_x + icon_sz * 0.5, rect.center().y),
            egui::vec2(icon_sz, icon_sz),
        );
        draw_ui_icon(ui.painter(), icon_rect, icon, fg);
        ui.painter().galley(
            egui::pos2(start_x + icon_sz + gap, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );
        resp
    };

    egui::SidePanel::right("scroll_review_controls")
        .resizable(false)
        .exact_width(320.0)
        .frame(
            egui::Frame::NONE
                .fill(p.bar)
                .stroke(Stroke::new(1.0_f32, p.line))
                .inner_margin(Margin::same(14)),
        )
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("scroll_review_sidebar")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let sidebar_w = ui.available_width();
                    ui.spacing_mut().slider_width = (sidebar_w - 72.0).max(110.0);

                    ui.label(
                        RichText::new(s.scroll_review_title())
                            .size(SECTION_SIZE)
                            .strong()
                            .color(p.text),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(format!(
                            "{width} × {total_h} px · {total_mp:.1} MP · {frames_count}"
                        ))
                        .monospace()
                        .size(CAPTION_SIZE)
                        .color(p.muted),
                    );
                    ui.add_space(10.0);

                    // Automatic stitch status pill
                    let (badge_fill, badge_stroke, badge_dot, badge_text, badge_fg) =
                        if has_low_conf {
                            (
                                Color32::from_rgba_unmultiplied(240, 175, 45, 24),
                                Color32::from_rgb(240, 175, 45),
                                Color32::from_rgb(240, 175, 45),
                                s.scroll_review_needs_check(),
                                Color32::from_rgb(240, 175, 45),
                            )
                        } else {
                            (
                                Color32::from_rgba_unmultiplied(34, 197, 94, 22),
                                Color32::from_rgba_unmultiplied(34, 197, 94, 130),
                                Color32::from_rgb(34, 197, 94),
                                s.scroll_review_auto_ok(),
                                p.text,
                            )
                        };
                    egui::Frame::NONE
                        .fill(badge_fill)
                        .stroke(Stroke::new(1.0_f32, badge_stroke))
                        .corner_radius(CornerRadius::same(RADIUS_MD_U8))
                        .inner_margin(Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width((sidebar_w - 22.0).max(120.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let (dot_r, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot_r.center(), 4.0, badge_dot);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(badge_text)
                                            .size(CAPTION_SIZE)
                                            .color(badge_fg),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    ui.add_space(10.0);

                    if exceeds {
                        egui::Frame::NONE
                            .fill(p.err_soft)
                            .stroke(Stroke::new(1.0_f32, p.err))
                            .corner_radius(CornerRadius::same(RADIUS_MD_U8))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.scroll_exceeds_album_limit(split_parts))
                                            .size(CAPTION_SIZE)
                                            .color(p.err),
                                    )
                                    .wrap(),
                                );
                            });
                        ui.add_space(10.0);
                    }

                    // Primary full-width action stack — clean, zero horizontal overflow
                    if exceeds {
                        let split_lbl = s.scroll_save_split(split_parts);
                        if full_action_btn(ui, UiIcon::Save, &split_lbl, !exporting, true).clicked()
                        {
                            do_save_split = true;
                        }
                    } else {
                        if full_action_btn(
                            ui,
                            UiIcon::Editor,
                            s.scroll_open_editor(),
                            !exporting,
                            true,
                        )
                        .clicked()
                        {
                            do_open_editor = true;
                        }
                        ui.add_space(6.0);
                        if full_action_btn(
                            ui,
                            UiIcon::Save,
                            s.scroll_save_single(),
                            !exporting,
                            false,
                        )
                        .clicked()
                        {
                            do_save_single = true;
                        }
                        if split_parts > 1 {
                            ui.add_space(6.0);
                            let split_lbl = s.scroll_save_split(split_parts);
                            if full_action_btn(ui, UiIcon::SaveCopy, &split_lbl, !exporting, false)
                                .clicked()
                            {
                                do_save_split = true;
                            }
                        }
                    }

                    ui.add_space(6.0);
                    if full_action_btn(ui, UiIcon::Clear, s.scroll_discard(), !exporting, false)
                        .clicked()
                    {
                        do_discard = true;
                    }

                    if let Some(err) = &review.error {
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(RichText::new(err).size(CAPTION_SIZE).color(p.err))
                                .wrap(),
                        );
                    }

                    // Optional manual fine-tune disclosure (collapsed by default when auto-stitch is clean)
                    ui.add_space(12.0);
                    ui.separator();
                    ui.add_space(8.0);
                    let arrow = if review.show_adjustments { "▾" } else { "▸" };
                    let toggle_lbl = format!("{arrow}  {}", s.scroll_adjust_toggle());
                    let (t_rect, t_resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 26.0),
                        egui::Sense::click(),
                    );
                    if t_resp.hovered() {
                        ui.painter().rect_filled(t_rect, RADIUS_SM, p.hover);
                    }
                    ui.painter().text(
                        egui::pos2(t_rect.left() + 6.0, t_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        toggle_lbl,
                        egui::FontId::proportional(LABEL_SIZE),
                        p.text,
                    );
                    if t_resp.clicked() {
                        review.show_adjustments = !review.show_adjustments;
                        ctx.request_repaint();
                    }

                    if review.show_adjustments {
                        ui.add_space(8.0);
                        // Sticky header & footer trim controls
                        let max_top = review.session.max_sticky_top();
                        let mut top_val = review.session.sticky_top_px;
                        ui.label(
                            RichText::new(s.scroll_sticky_header())
                                .size(CAPTION_SIZE)
                                .color(p.muted),
                        );
                        ui.add_enabled(
                            max_top > 0,
                            egui::Slider::new(&mut top_val, 0..=max_top.max(1)).suffix(" px"),
                        );
                        if top_val != review.session.sticky_top_px {
                            review.session.set_sticky_top(top_val);
                            ctx.request_repaint();
                        }

                        ui.add_space(6.0);
                        let max_bot = review.session.max_sticky_bottom();
                        let mut bot_val = review.session.sticky_bottom_px;
                        ui.label(
                            RichText::new(s.scroll_sticky_footer())
                                .size(CAPTION_SIZE)
                                .color(p.muted),
                        );
                        ui.add_enabled(
                            max_bot > 0,
                            egui::Slider::new(&mut bot_val, 0..=max_bot.max(1)).suffix(" px"),
                        );
                        if bot_val != review.session.sticky_bottom_px {
                            review.session.set_sticky_bottom(bot_val);
                            ctx.request_repaint();
                        }

                        // Seam & duplicate-row fine tuning
                        if !review.session.joins.is_empty() {
                            ui.add_space(10.0);
                            ui.separator();
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(s.scroll_seam_section())
                                    .size(LABEL_SIZE)
                                    .strong()
                                    .color(p.text),
                            );
                            ui.add_space(6.0);
                            let join_count = review.session.joins.len();
                            let active = review.active_seam.min(join_count - 1);
                            review.active_seam = active;
                            let cur_join = review.session.joins[active];

                            // Properly aligned seam switcher: fixed prev/next buttons + centered label
                            let row_w = ui.available_width();
                            ui.allocate_ui_with_layout(
                                egui::vec2(row_w, 26.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if ui
                                        .add_enabled(
                                            active > 0,
                                            egui::Button::new("◀")
                                                .min_size(egui::vec2(26.0, 24.0)),
                                        )
                                        .clicked()
                                    {
                                        review.active_seam = active.saturating_sub(1);
                                        ctx.request_repaint();
                                    }
                                    let mid_w = (row_w - 64.0).max(80.0);
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(mid_w, 24.0),
                                        egui::Layout::centered_and_justified(
                                            egui::Direction::LeftToRight,
                                        ),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(s.scroll_seam_label(
                                                        active + 1,
                                                        join_count,
                                                        cur_join.confidence,
                                                    ))
                                                    .size(CAPTION_SIZE)
                                                    .color(if cur_join.confidence < 0.75 {
                                                        Color32::from_rgb(240, 175, 45)
                                                    } else {
                                                        p.text
                                                    }),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                    if ui
                                        .add_enabled(
                                            active + 1 < join_count,
                                            egui::Button::new("▶")
                                                .min_size(egui::vec2(26.0, 24.0)),
                                        )
                                        .clicked()
                                    {
                                        review.active_seam = (active + 1).min(join_count - 1);
                                        ctx.request_repaint();
                                    }
                                },
                            );

                            if cur_join.confidence < 0.75 {
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(s.scroll_low_confidence_hint())
                                            .size(CAPTION_SIZE)
                                            .color(Color32::from_rgb(240, 175, 45)),
                                    )
                                    .wrap(),
                                );
                            }

                            // Undistorted zoomed seam close-up strip
                            review.ensure_seam_closeup(&ctx);
                            if let Some((_, _, seam_frac, tex)) = &review.seam_closeup {
                                ui.add_space(6.0);
                                let tex_sz = tex.size_vec2().max(egui::vec2(1.0, 1.0));
                                let avail_w = ui.available_width().max(120.0);
                                let aspect = (tex_sz.y / tex_sz.x).clamp(0.25, 0.85);
                                let draw_h = (avail_w * aspect).clamp(64.0, 140.0);
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(avail_w, draw_h),
                                    egui::Sense::hover(),
                                );
                                egui::Image::new(egui::load::SizedTexture::new(
                                    tex.id(),
                                    rect.size(),
                                ))
                                .paint_at(ui, rect);
                                let sy = rect.top() + rect.height() * seam_frac.clamp(0.0, 1.0);
                                ui.painter().line_segment(
                                    [egui::pos2(rect.left(), sy), egui::pos2(rect.right(), sy)],
                                    Stroke::new(1.5_f32, p.accent_bright),
                                );
                                ui.painter().rect_stroke(
                                    rect,
                                    3.0,
                                    Stroke::new(1.0_f32, p.line),
                                    egui::StrokeKind::Inside,
                                );
                            }

                            ui.add_space(8.0);
                            let max_ov = review.session.max_overlap_px();
                            let mut ov = cur_join.overlap_px;
                            ui.label(
                                RichText::new(s.scroll_overlap_px())
                                    .size(CAPTION_SIZE)
                                    .color(p.muted),
                            );
                            ui.add_enabled(
                                max_ov > 0,
                                egui::Slider::new(&mut ov, 0..=max_ov.max(1)).suffix(" px"),
                            );
                            ui.add_space(4.0);
                            // Evenly divided 4-button nudge row — never overflows sidebar width
                            let nudge_w = ((ui.available_width() - 18.0) / 4.0).max(40.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                for (lbl, delta) in [("-10", -10i32), ("-1", -1), ("+1", 1), ("+10", 10)]
                                {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(lbl).size(CAPTION_SIZE),
                                            )
                                            .min_size(egui::vec2(nudge_w, 24.0)),
                                        )
                                        .clicked()
                                    {
                                        ov = (ov as i32 + delta).clamp(0, max_ov as i32) as u32;
                                    }
                                }
                            });
                            if ov != review.session.joins[active].overlap_px {
                                review.session.set_seam_overlap(active, ov);
                                ctx.request_repaint();
                            }

                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(s.scroll_reset_auto()).size(CAPTION_SIZE),
                                    )
                                    .min_size(egui::vec2(ui.available_width(), 24.0)),
                                )
                                .clicked()
                            {
                                review.session.reset_seam_overlap(active);
                                ctx.request_repaint();
                            }

                            ui.add_space(6.0);
                            let drop_label = s.scroll_drop_frame(active + 2);
                            if full_action_btn(
                                ui,
                                UiIcon::Delete,
                                &drop_label,
                                !exporting && review.session.frames.len() > 1,
                                false,
                            )
                            .clicked()
                            {
                                review.session.remove_frame(active + 1);
                                review.active_seam =
                                    active.min(review.session.joins.len().saturating_sub(1));
                                ctx.request_repaint();
                            }
                        }
                    }
                });
        });

    // Main scrollable tiled stitched preview — mathematically centered with zero scrollbar shift
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(p.canvas).inner_margin(Margin::same(14)))
        .show_inside(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("scroll_review_canvas")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let inner_w = ui.available_width().max(160.0);
                    let avail_w = (inner_w - 16.0).max(120.0);
                    let display_w = (width as f32).min(avail_w);
                    let scale = display_w / width.max(1) as f32;
                    let total_display_h = (total_h as f32 * scale).max(1.0);
                    let (row_rect, _) = ui.allocate_exact_size(
                        egui::vec2(inner_w, total_display_h),
                        egui::Sense::hover(),
                    );
                    let stage_left = (row_rect.center().x - display_w * 0.5).floor();
                    let stage_rect = Rect::from_min_size(
                        egui::pos2(stage_left, row_rect.top()),
                        egui::vec2(display_w, total_display_h),
                    );
                    let resp = ui.interact(
                        stage_rect,
                        ui.id().with("scroll_review_stage"),
                        egui::Sense::click(),
                    );

                    for (y0, y1, tex) in &review.tile_textures {
                        let r = Rect::from_min_max(
                            egui::pos2(stage_rect.left(), stage_rect.top() + *y0 as f32 * scale),
                            egui::pos2(stage_rect.right(), stage_rect.top() + *y1 as f32 * scale),
                        );
                        egui::Image::new(egui::load::SizedTexture::new(tex.id(), r.size()))
                            .paint_at(ui, r);
                    }
                    ui.painter().rect_stroke(
                        stage_rect,
                        0.0,
                        Stroke::new(1.0_f32, p.line),
                        egui::StrokeKind::Outside,
                    );

                    // Only overlay seam guides when the user expands manual adjustments (or low confidence opened it)
                    if review.show_adjustments {
                        for (idx, &seam_y) in seams.iter().enumerate() {
                            let y_screen = stage_rect.top() + seam_y as f32 * scale;
                            let is_active = idx == review.active_seam;
                            let low_conf = review
                                .session
                                .joins
                                .get(idx)
                                .is_some_and(|j| j.confidence < 0.75);
                            let col = if is_active {
                                p.accent_bright
                            } else if low_conf {
                                Color32::from_rgb(240, 175, 45)
                            } else {
                                Color32::from_rgba_unmultiplied(120, 180, 255, 190)
                            };
                            ui.painter().line_segment(
                                [
                                    egui::pos2(stage_rect.left(), y_screen),
                                    egui::pos2(stage_rect.right(), y_screen),
                                ],
                                Stroke::new(if is_active { 2.0_f32 } else { 1.0_f32 }, col),
                            );
                            let badge_y = (y_screen - 9.0)
                                .clamp(stage_rect.top() + 2.0, (stage_rect.bottom() - 20.0).max(stage_rect.top() + 2.0));
                            let badge = Rect::from_min_size(
                                egui::pos2(stage_rect.left() + 6.0, badge_y),
                                egui::vec2(28.0, 18.0),
                            );
                            ui.painter().rect_filled(badge, 4.0, col);
                            ui.painter().text(
                                badge.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("#{}", idx + 1),
                                egui::FontId::proportional(10.0),
                                Color32::BLACK,
                            );
                        }
                        if resp.clicked()
                            && let Some(pos) = resp.interact_pointer_pos()
                            && !seams.is_empty()
                        {
                            let doc_y = ((pos.y - stage_rect.top()) / scale).max(0.0);
                            if let Some((nearest, _)) = seams.iter().enumerate().min_by(|a, b| {
                                ((*a.1 as f32 - doc_y).abs())
                                    .total_cmp(&((*b.1 as f32 - doc_y).abs()))
                            }) {
                                review.active_seam = nearest;
                                ctx.request_repaint();
                            }
                        }
                    }
                });
        });

    if do_discard {
        app.scroll_review_discard();
    } else if do_open_editor {
        app.scroll_review_open_in_editor(&ctx);
    } else if do_save_single {
        app.scroll_review_save_single(&ctx);
    } else if do_save_split {
        app.scroll_review_save_split(&ctx);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_album_preview(
    app: &mut App,
    ctx: &egui::Context,
    total: usize,
    p: Palette,
    s: &Strings,
    open_in_editor: &mut Option<PathBuf>,
    copy_path: &mut Option<PathBuf>,
    open_ext_path: &mut Option<PathBuf>,
    delete_path: &mut Option<PathBuf>,
) {
    let Some(cur_path) = app.album.preview.as_ref().map(|pv| pv.path.clone()) else {
        return;
    };
    let cur_pos = app.album.position(&cur_path);
    let entry_at = |pos| &app.album.entries[app.album.filtered_index(pos)];
    let prev_target = cur_pos
        .and_then(|pos| pos.checked_sub(1))
        .map(|pos| entry_at(pos).path.clone());
    let next_target = cur_pos
        .filter(|&pos| pos + 1 < total)
        .map(|pos| entry_at(pos + 1).path.clone());

    let entry_meta = cur_pos.map(|pos| entry_at(pos).clone());

    // Keep drawing the preview while a keyboard navigation request is handled.
    let mut nav_to = None;
    let tag_input = egui::Id::new("xscreen_album_lightbox_tag");
    let typing_tag = ctx.memory(|m| m.has_focus(tag_input));
    if app.album.deletion.is_none() && !typing_tag {
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
            nav_to = prev_target.clone();
        } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
            nav_to = next_target.clone();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::C)) {
            *copy_path = Some(cur_path.clone());
        }
    }

    let screen = ctx.content_rect();
    let mut close_now = false;
    let id = egui::Id::new("xscreen_album_lightbox");
    let backdrop = if p.light {
        Color32::from_rgba_unmultiplied(18, 20, 26, 224)
    } else {
        Color32::from_rgba_unmultiplied(10, 11, 15, 236)
    };
    egui::Modal::new(id)
        .area(egui::Modal::default_area(id).anchor(egui::Align2::LEFT_TOP, Vec2::ZERO))
        .backdrop_color(backdrop)
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            ui.set_max_size(screen.size());

            let header_h = 44.0;
            let header_rect = Rect::from_min_size(screen.min, egui::vec2(screen.width(), header_h));
            ui.painter().rect_filled(header_rect, 0.0, p.bar);
            ui.painter().line_segment(
                [header_rect.left_bottom(), header_rect.right_bottom()],
                Stroke::new(1.0_f32, p.line),
            );

            // Header bar controls
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(header_rect.shrink2(egui::vec2(12.0, 0.0)))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let name = entry_meta
                        .as_ref()
                        .map(|e| e.name.as_str())
                        .or_else(|| cur_path.file_name().and_then(|n| n.to_str()))
                        .unwrap_or("");
                    ui.label(RichText::new(name).size(BODY_SIZE).strong().color(p.text));
                    if let Some(sz) = app.album.preview.as_ref().and_then(|pv| pv.size) {
                        ui.label(
                            RichText::new(format!("{} × {} px", sz[0], sz[1]))
                                .monospace()
                                .size(CAPTION_SIZE)
                                .color(p.muted),
                        );
                    }
                    if let Some(meta) = &entry_meta {
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                file_size(meta.bytes),
                                format_modified(meta.modified, s)
                            ))
                            .size(CAPTION_SIZE)
                            .color(p.muted),
                        );
                    }
                    if let Some(pos) = cur_pos {
                        ui.label(
                            RichText::new(format!("{} / {}", pos + 1, total))
                                .monospace()
                                .size(CAPTION_SIZE)
                                .color(p.muted),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if compact_btn(
                            ui,
                            Some(UiIcon::Clear),
                            None,
                            s.close_preview(),
                            true,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.close_preview())
                        .clicked()
                        {
                            close_now = true;
                        }
                        bar_divider(ui, 24.0, p);
                        if compact_btn(
                            ui,
                            Some(UiIcon::Delete),
                            None,
                            s.delete(),
                            true,
                            BtnKind::Danger,
                            p,
                        )
                        .on_hover_text(s.delete())
                        .clicked()
                        {
                            *delete_path = Some(cur_path.clone());
                        }
                        if compact_btn(
                            ui,
                            Some(UiIcon::Open),
                            None,
                            s.open_external(),
                            true,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.open_external())
                        .clicked()
                        {
                            *open_ext_path = Some(cur_path.clone());
                        }
                        if compact_btn(
                            ui,
                            Some(UiIcon::Copy),
                            Some(s.copy_image()),
                            s.copy_image(),
                            true,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.copy_tip())
                        .clicked()
                        {
                            *copy_path = Some(cur_path.clone());
                        }
                        if compact_btn(
                            ui,
                            Some(UiIcon::Editor),
                            Some(s.edit_image()),
                            s.edit_image(),
                            true,
                            BtnKind::SolidAccent,
                            p,
                        )
                        .clicked()
                        {
                            *open_in_editor = Some(cur_path.clone());
                        }
                        let pv_starred = app.album.is_starred(&cur_path);
                        if compact_btn(
                            ui,
                            Some(if pv_starred {
                                UiIcon::StarFilled
                            } else {
                                UiIcon::Star
                            }),
                            None,
                            s.star_toggle_tip(pv_starred),
                            true,
                            if pv_starred {
                                BtnKind::ActiveTool
                            } else {
                                BtnKind::Subtle
                            },
                            p,
                        )
                        .on_hover_text(s.star_toggle_tip(pv_starred))
                        .clicked()
                        {
                            app.album.toggle_star(&cur_path);
                        }
                    });
                },
            );

            // Tag row: its own strip under the header, above the image stage.
            let tags_bg = ui.painter().add(egui::Shape::Noop);
            let tags_area = Rect::from_min_max(
                header_rect.left_bottom() + egui::vec2(12.0, 6.0),
                egui::pos2(screen.right() - 12.0, screen.bottom()),
            );
            let tags_layout =
                egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
            let tags_bottom = ui
                .scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(Rect::from_min_size(
                            tags_area.min,
                            egui::vec2(tags_area.width(), CONTROL_H),
                        ))
                        .layout(tags_layout),
                    |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
                        let existing_tags: Vec<String> = app.album.tags_for(&cur_path).to_vec();
                        let mut remove_tag_name: Option<String> = None;
                        for tag in &existing_tags {
                            let label = format!("#{tag} ×");
                            if compact_btn(ui, None, Some(&label), &label, true, BtnKind::Subtle, p)
                                .clicked()
                            {
                                remove_tag_name = Some(tag.clone());
                            }
                        }
                        if let Some(t) = remove_tag_name {
                            app.album.remove_tag(std::slice::from_ref(&cur_path), &t);
                        }
                        let te = ui.add_sized(
                            egui::vec2(200.0, CONTROL_H),
                            egui::TextEdit::singleline(&mut app.album.preview_tag_draft)
                                .id(tag_input)
                                .hint_text(RichText::new(s.tag_add_hint()).color(p.muted))
                                .margin(Margin::symmetric(8, 2))
                                .vertical_align(egui::Align::Center)
                                .font(egui::FontId::proportional(CAPTION_SIZE)),
                        );
                        let submit = compact_btn(
                            ui,
                            Some(UiIcon::Tag),
                            Some(s.tag_add_btn()),
                            s.tag_add_btn(),
                            !app.album.preview_tag_draft.trim().is_empty(),
                            BtnKind::Subtle,
                            p,
                        )
                        .clicked()
                            || (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        if submit && !app.album.preview_tag_draft.trim().is_empty() {
                            let raw = std::mem::take(&mut app.album.preview_tag_draft);
                            app.album.add_tags(std::slice::from_ref(&cur_path), &raw);
                        }
                    },
                )
                .response
                .rect
                .bottom()
                + 6.0;
            let tags_rect = Rect::from_min_max(
                header_rect.left_bottom(),
                egui::pos2(screen.right(), tags_bottom),
            );
            ui.painter()
                .set(tags_bg, egui::Shape::rect_filled(tags_rect, 0.0, p.bar));
            ui.painter().line_segment(
                [tags_rect.left_bottom(), tags_rect.right_bottom()],
                Stroke::new(1.0_f32, p.line),
            );

            // Center image stage. It starts below the tag row so it cannot take its clicks.
            let stage_rect =
                Rect::from_min_max(egui::pos2(screen.min.x, tags_rect.max.y), screen.max);
            let stage_resp = ui.interact(
                stage_rect,
                egui::Id::new("xscreen_album_lightbox_stage"),
                egui::Sense::click_and_drag(),
            );

            let tex_info: Option<(egui::TextureId, Vec2)> = app
                .album
                .preview
                .as_ref()
                .and_then(|pv| {
                    if let Some(tex) = &pv.texture {
                        Some((tex.id(), tex.size_vec2()))
                    } else if let Some(Ok(thumb)) = app.album.thumbnails.get(&pv.path) {
                        let sz = pv
                            .size
                            .map(|[w, h]| egui::vec2(w as f32, h as f32))
                            .unwrap_or_else(|| thumb.texture.size_vec2());
                        Some((thumb.texture.id(), sz))
                    } else {
                        None
                    }
                });

            let mut img_rect_drawn: Option<Rect> = None;
            if let Some(pv) = &mut app.album.preview {
                if let Some((tex_id, natural)) = tex_info {
                    let natural = natural.max(egui::vec2(1.0, 1.0));
                    let pad = 44.0;
                    let fit_zoom = (((stage_rect.width() - pad * 2.0).max(40.0) / natural.x)
                        .min((stage_rect.height() - pad * 2.0).max(40.0) / natural.y))
                    .clamp(0.05, 1.0);

                    if pv.fit_mode {
                        pv.zoom = fit_zoom;
                        pv.pan = Vec2::ZERO;
                    }

                    // Scroll wheel zoom inside lightbox
                    let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                    if stage_resp.hovered() && scroll_y != 0.0 {
                        let old_z = pv.zoom;
                        let new_z = studio::wheel_zoom(old_z, scroll_y, 0.05, 8.0);
                        if new_z != old_z {
                            if let Some(cursor) = ctx.input(|i| i.pointer.interact_pos()) {
                                let rel = cursor - (stage_rect.center() + pv.pan);
                                pv.pan += rel * (1.0 - new_z / old_z);
                            }
                            pv.zoom = new_z;
                            pv.fit_mode = false;
                        }
                    }

                    // Drag to pan when zoomed
                    if stage_resp.dragged() && !pv.fit_mode {
                        pv.pan += stage_resp.drag_delta();
                        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                    }

                    // Double-click image toggles Fit / 100%
                    let center = stage_rect.center();
                    if stage_resp.double_clicked()
                        && ctx
                            .input(|i| i.pointer.interact_pos())
                            .is_some_and(|pt| {
                                Rect::from_center_size(center + pv.pan, natural * pv.zoom)
                                    .contains(pt)
                            })
                    {
                        pv.fit_mode = !pv.fit_mode;
                        pv.zoom = if pv.fit_mode { fit_zoom } else { 1.0 };
                        pv.pan = Vec2::ZERO;
                    }

                    // Center axes that fit; on oversized axes stop when the image edge meets the stage.
                    let image_size = natural * pv.zoom;
                    let max_pan = ((image_size - stage_rect.size()) * 0.5).max(Vec2::ZERO);
                    pv.pan = pv.pan.max(-max_pan).min(max_pan);
                    let img_rect = Rect::from_center_size(center + pv.pan, image_size);
                    img_rect_drawn = Some(img_rect);

                    let painter = ui.painter().with_clip_rect(stage_rect);
                    let visible_img = img_rect.intersect(stage_rect);
                    if pv.transparent && visible_img.is_positive() {
                        studio::paint_checkerboard(&painter, visible_img, p.light);
                    }
                    painter.image(
                        tex_id,
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    painter.rect_stroke(
                        img_rect,
                        0.0,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(45)),
                        egui::StrokeKind::Outside,
                    );

                    // Bottom-center floating zoom pill
                    let zoom_lbl = if pv.fit_mode {
                        format!("{:.0}% · {}", pv.zoom * 100.0, s.fit_view())
                    } else {
                        format!("{:.0}%", pv.zoom * 100.0)
                    };
                    let pill_w = 104.0;
                    let pill_rect = Rect::from_center_size(
                        egui::pos2(stage_rect.center().x, stage_rect.bottom() - 22.0),
                        egui::vec2(pill_w, 24.0),
                    );
                    let pill_resp = ui.interact(
                        pill_rect,
                        egui::Id::new("xscreen_album_lightbox_zoom_pill"),
                        egui::Sense::click(),
                    );
                    painter.rect_filled(
                        pill_rect,
                        12.0,
                        Color32::from_rgba_unmultiplied(24, 26, 32, 220),
                    );
                    painter.rect_stroke(
                        pill_rect,
                        12.0,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(45)),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        pill_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        zoom_lbl,
                        egui::FontId::monospace(CAPTION_SIZE),
                        Color32::WHITE,
                    );
                    if pill_resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        pv.fit_mode = !pv.fit_mode;
                        pv.zoom = if pv.fit_mode { fit_zoom } else { 1.0 };
                        pv.pan = Vec2::ZERO;
                    }
                } else if pv.loading {
                    ui.painter().text(
                        stage_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        s.loading_thumb(),
                        egui::FontId::proportional(BODY_SIZE),
                        Color32::WHITE,
                    );
                } else if let Some(err) = &pv.error {
                    ui.painter().text(
                        stage_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        err,
                        egui::FontId::proportional(BODY_SIZE),
                        p.err,
                    );
                }
            }

            // Left / Right navigation buttons
            let mut nav_clicked = false;
            for (is_prev, target, tip) in [
                (true, prev_target, s.prev_image()),
                (false, next_target, s.next_image()),
            ] {
                if let Some(path) = target {
                    let cx = if is_prev {
                        stage_rect.left() + 26.0
                    } else {
                        stage_rect.right() - 26.0
                    };
                    let btn_rect = Rect::from_center_size(
                        egui::pos2(cx, stage_rect.center().y),
                        egui::vec2(34.0, 48.0),
                    );
                    let resp = ui.interact(
                        btn_rect,
                        egui::Id::new(("xscreen_album_nav", is_prev)),
                        egui::Sense::click(),
                    );
                    let bg = if resp.hovered() {
                        Color32::from_rgba_unmultiplied(46, 50, 60, 235)
                    } else {
                        Color32::from_rgba_unmultiplied(24, 26, 32, 195)
                    };
                    ui.painter().rect_filled(btn_rect, 6.0, bg);
                    ui.painter().rect_stroke(
                        btn_rect,
                        6.0,
                        Stroke::new(1.0_f32, Color32::from_white_alpha(55)),
                        egui::StrokeKind::Inside,
                    );
                    let c = btn_rect.center();
                    let dir = if is_prev { 1.0 } else { -1.0 };
                    let st = Stroke::new(2.0_f32, Color32::WHITE);
                    ui.painter().line_segment(
                        [c + egui::vec2(dir * 4.0, -7.0), c + egui::vec2(-dir * 3.0, 0.0)],
                        st,
                    );
                    ui.painter().line_segment(
                        [c + egui::vec2(-dir * 3.0, 0.0), c + egui::vec2(dir * 4.0, 7.0)],
                        st,
                    );
                    if resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        nav_to = Some(path);
                        nav_clicked = true;
                    }
                }
            }

            // Clicking outside the image on the dimmed backdrop closes the preview
            if !nav_clicked
                && stage_resp.clicked()
                && let Some(pos) = stage_resp.interact_pointer_pos()
                && img_rect_drawn.is_none_or(|r| !r.contains(pos))
            {
                close_now = true;
            }
        });

    if let Some(path) = nav_to {
        app.album.open_preview(path, ctx);
        ctx.request_repaint();
    } else if close_now {
        app.album.close_preview();
        ctx.request_repaint();
    }
}

fn editor_view(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings, native_paste: bool) {
    editor_shortcuts(app, ui.ctx(), s, native_paste);
    if app.studio.loading || !app.studio.has_image() {
        editor_placeholder(app, ui, p, s);
        return;
    }
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    editor_toolbar(app, ui, p, s);
    editor_properties(app, ui, p, s);
    render_editor_canvas(app, ui, p, s);
}

fn editor_shortcuts(app: &mut App, ctx: &egui::Context, s: &Strings, native_paste: bool) {
    let text_editing = app.studio.editor.text_at.is_some();
    if app.editor_discard.is_none() && text_editing && fresh_escape(ctx) {
        app.studio.editor.commit_text();
    }

    // Editor keyboard shortcuts (active whenever not typing inside a text box or popup)
    if app.editor_discard.is_none()
        && !app.studio.loading
        && !text_editing
        && !egui::Popup::is_any_open(ctx)
    {
        if consume_paste_shortcut(ctx, native_paste)
            && !(app.studio.has_image() && app.studio.paste_copied_shape(ctx))
        {
            request_editor_action(app, EditorDiscardAction::Paste, ctx);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            app.studio
                .pick_and_open_project(app.config.save_folder(), app.config.lang, ctx);
        }
        if app.editor_discard.is_none() && !app.studio.loading && app.studio.has_image() {
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::ALT, egui::Key::S)
            }) {
                app.studio
                    .save_project_or_pick(app.config.save_folder(), app.config.lang, ctx);
            } else if ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::S,
                )
            }) {
                app.studio
                    .save_image(true, app.config.save_folder(), app.config.lang, ctx);
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
                app.studio
                    .save_image(false, app.config.save_folder(), app.config.lang, ctx);
            }
            if consume_copy_shortcut(ctx) {
                if app.studio.editor.selected.is_some() && app.studio.copy_selected_shape() {
                    app.album.set_notice(s.shape_copied_notice());
                } else {
                    app.studio
                        .copy_to_clipboard(app.config.copy_png, app.config.lang, ctx);
                }
            }
            if ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::Z,
                ) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
            }) {
                app.studio.redo(ctx);
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z)) {
                app.studio.undo(ctx);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::P)) {
                app.pin_studio_image(ctx);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::D))
                && app
                    .studio
                    .editor
                    .duplicate_selected_in(app.studio.image_bounds())
            {
                app.studio.sync_blurs(ctx);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A))
                && !app.studio.crop_mode
            {
                app.studio.editor.select_all();
            }
            if ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::G,
                )
            }) {
                app.studio.editor.ungroup_selected();
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::G)) {
                app.studio.editor.group_selected();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::L)) {
                app.studio.editor.toggle_lock_selected();
            }
            let layer_order = if ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::CloseBracket,
                )
            }) {
                Some(edit::LayerOrder::Front)
            } else if ctx
                .input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::CloseBracket))
            {
                Some(edit::LayerOrder::Forward)
            } else if ctx.input_mut(|i| {
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::OpenBracket,
                )
            }) {
                Some(edit::LayerOrder::Back)
            } else if ctx
                .input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::OpenBracket))
            {
                Some(edit::LayerOrder::Backward)
            } else {
                None
            };
            if let Some(order) = layer_order
                && app.studio.editor.reorder_selected(order)
            {
                app.studio.sync_blurs(ctx);
            }
            if !app.studio.crop_mode && app.studio.editor.selection_count() > 0 {
                let mut nudge = (0i32, 0i32);
                let step = if ctx.input(|i| i.modifiers.shift) {
                    10
                } else {
                    1
                };
                if ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                        || i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowLeft)
                }) {
                    nudge.0 -= step;
                }
                if ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                        || i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowRight)
                }) {
                    nudge.0 += step;
                }
                if ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                        || i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowUp)
                }) {
                    nudge.1 -= step;
                }
                if ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                        || i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowDown)
                }) {
                    nudge.1 += step;
                }
                if nudge != (0, 0) && app.studio.editor.nudge_selected(nudge.0, nudge.1) {
                    app.studio.sync_blurs(ctx);
                }
            }
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            }) && app.studio.editor.delete_selected()
            {
                app.studio.sync_blurs(ctx);
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
                if app.studio.crop_mode && app.studio.crop_rect.is_some() {
                    app.studio.apply_crop(ctx);
                } else if app.studio.editor.selection_count() == 1
                    && let Some(sel_idx) = app.studio.editor.selected
                    && !app.studio.editor.is_locked(sel_idx)
                    && matches!(
                        app.studio.editor.shapes.get(sel_idx),
                        Some(Shape::Text { .. })
                    )
                {
                    app.studio.editor.begin_edit_existing_text(sel_idx);
                }
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F2))
                && app.studio.editor.selection_count() == 1
                && let Some(sel_idx) = app.studio.editor.selected
                && !app.studio.editor.is_locked(sel_idx)
                && matches!(
                    app.studio.editor.shapes.get(sel_idx),
                    Some(Shape::Text { .. })
                )
            {
                app.studio.editor.begin_edit_existing_text(sel_idx);
            }
            if fresh_escape(ctx) {
                if app.studio.crop_mode {
                    app.studio.crop_mode = false;
                    app.studio.crop_rect = None;
                    app.studio.crop_drag = None;
                } else if app.studio.editor.draft.is_some() {
                    app.studio.editor.cancel_draft();
                } else if app.studio.is_modified() {
                    request_editor_action(app, EditorDiscardAction::ReturnToAlbum, ctx);
                } else if app.studio.editor.selected.is_some() {
                    app.studio.editor.select_shape_index(None);
                } else if app.studio.editor.tool != Tool::Select {
                    app.studio.editor.select_tool(Tool::Select);
                } else {
                    request_editor_action(app, EditorDiscardAction::ReturnToAlbum, ctx);
                }
            }

            // Single-key tool hotkeys (ShareX / standard graphics editor shortcuts)
            for (key, tool) in [
                (egui::Key::V, Some(Tool::Select)),
                (egui::Key::A, Some(Tool::Arrow)),
                (egui::Key::L, Some(Tool::Line)),
                (egui::Key::R, Some(Tool::Rect)),
                (egui::Key::E, Some(Tool::Ellipse)),
                (egui::Key::P, Some(Tool::Pen)),
                (egui::Key::H, Some(Tool::Marker)),
                (egui::Key::T, Some(Tool::Text)),
                (egui::Key::N, Some(Tool::Number)),
                (egui::Key::B, Some(Tool::Blur)),
            ] {
                if app.editor_discard.is_none()
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                    && let Some(t) = tool
                {
                    app.studio.crop_mode = false;
                    app.studio.crop_rect = None;
                    app.studio.editor.select_tool(t);
                }
            }
            if app.editor_discard.is_none()
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::C))
            {
                app.studio.editor.select_shape_index(None);
                app.studio.crop_mode = !app.studio.crop_mode;
                app.studio.crop_rect = None;
            }
        } else if !app.studio.loading && fresh_escape(ctx) {
            app.page = Page::Album;
            app.album.refresh(app.config.save_folder(), ctx, false);
        }
    }
}

fn editor_placeholder(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    if app.studio.loading {
        ui.centered_and_justified(|ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.spinner();
                ui.label(RichText::new(s.loading_thumb()).color(p.muted));
            });
        });
        return;
    }
    ui.add_space((ui.available_height() * 0.28).max(28.0));
    ui.vertical_centered(|ui| {
        let (ic_r, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
        draw_ui_icon(ui.painter(), ic_r, UiIcon::Editor, p.muted);
        ui.add_space(10.0);
        ui.label(
            RichText::new(s.editor_empty_title())
                .size(15.0)
                .strong()
                .color(p.text),
        );
        ui.add_space(5.0);
        ui.label(
            RichText::new(s.editor_empty_sub())
                .size(LABEL_SIZE)
                .color(p.muted),
        );
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let row_w = compact_btn_width(ui, true, Some(s.browse_album()))
                + ui.spacing().item_spacing.x
                + compact_btn_width(ui, true, Some(s.paste_clipboard()))
                + ui.spacing().item_spacing.x
                + compact_btn_width(ui, true, Some(s.project_open()));
            ui.add_space(((ui.available_width() - row_w) * 0.5).max(0.0));
            if compact_btn(
                ui,
                Some(UiIcon::Album),
                Some(s.browse_album()),
                s.browse_album(),
                true,
                BtnKind::SolidAccent,
                p,
            )
            .clicked()
            {
                app.page = Page::Album;
            }
            if compact_btn(
                ui,
                Some(UiIcon::Paste),
                Some(s.paste_clipboard()),
                s.paste_clipboard(),
                true,
                BtnKind::Subtle,
                p,
            )
            .clicked()
            {
                request_editor_action(app, EditorDiscardAction::Paste, ui.ctx());
            }
            if compact_btn(
                ui,
                Some(UiIcon::Project),
                Some(s.project_open()),
                s.project_open(),
                true,
                BtnKind::Subtle,
                p,
            )
            .clicked()
            {
                app.studio.pick_and_open_project(
                    app.config.save_folder(),
                    app.config.lang,
                    ui.ctx(),
                );
            }
        });
    });
}

fn editor_toolbar(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    let ctx = ui.ctx().clone();
    let row1 = egui::Frame::NONE
        .fill(p.bar)
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), EDITOR_BAR_H - 8.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let has_img = app.studio.has_image() && !app.studio.loading;

                    for tool in [
                        Tool::Select,
                        Tool::Rect,
                        Tool::Ellipse,
                        Tool::Triangle,
                        Tool::Line,
                        Tool::Arrow,
                        Tool::Pen,
                        Tool::Marker,
                        Tool::Text,
                        Tool::Number,
                        Tool::Blur,
                    ] {
                        let active =
                            has_img && !app.studio.crop_mode && app.studio.editor.tool == tool;
                        let resp = editor_tool_cell(ui, tool, active, tool.label_i18n(s), p);
                        if resp.clicked() && has_img {
                            app.studio.editor.commit_text();
                            app.studio.crop_mode = false;
                            app.studio.crop_rect = None;
                            app.studio.editor.select_tool(tool);
                        }
                    }

                    bar_divider(ui, 26.0, p);

                    // Crop button
                    if compact_btn(
                        ui,
                        Some(UiIcon::Crop),
                        None,
                        s.tool_crop(),
                        has_img,
                        if app.studio.crop_mode {
                            BtnKind::ActiveTool
                        } else {
                            BtnKind::Subtle
                        },
                        p,
                    )
                    .on_hover_text(s.tool_crop())
                    .clicked()
                    {
                        app.studio.editor.commit_text();
                        app.studio.editor.select_shape_index(None);
                        app.studio.crop_mode = !app.studio.crop_mode;
                        app.studio.crop_rect = None;
                    }

                    bar_divider(ui, 26.0, p);

                    // Undo / Redo / Clear / Paste
                    if compact_btn(
                        ui,
                        Some(UiIcon::Undo),
                        None,
                        s.undo_tip(),
                        has_img && app.studio.can_undo(),
                        BtnKind::Subtle,
                        p,
                    )
                    .on_hover_text(s.undo_tip())
                    .clicked()
                    {
                        app.studio.undo(&ctx);
                    }
                    if compact_btn(
                        ui,
                        Some(UiIcon::Redo),
                        None,
                        s.redo_tip(),
                        has_img && app.studio.can_redo(),
                        BtnKind::Subtle,
                        p,
                    )
                    .on_hover_text(s.redo_tip())
                    .clicked()
                    {
                        app.studio.redo(&ctx);
                    }
                    if compact_btn(
                        ui,
                        Some(UiIcon::Delete),
                        None,
                        s.clear_annotations_tip(),
                        has_img && !app.studio.editor.shapes.is_empty(),
                        BtnKind::Subtle,
                        p,
                    )
                    .on_hover_text(s.clear_annotations_tip())
                    .clicked()
                    {
                        app.studio.editor.commit_text();
                        app.studio.editor.clear_all();
                        app.studio.sync_blurs(&ctx);
                    }
                    if compact_btn(
                        ui,
                        Some(UiIcon::Paste),
                        None,
                        s.paste_clipboard(),
                        !app.studio.loading,
                        BtnKind::Subtle,
                        p,
                    )
                    .on_hover_text(s.paste_clipboard())
                    .clicked()
                    {
                        request_editor_action(app, EditorDiscardAction::Paste, &ctx);
                    }
                    let proj_btn = compact_btn(
                        ui,
                        Some(UiIcon::Project),
                        None,
                        s.project_menu(),
                        !app.studio.loading,
                        if app.studio.project_path.is_some() {
                            BtnKind::ActiveTool
                        } else {
                            BtnKind::Subtle
                        },
                        p,
                    )
                    .on_hover_text(s.project_menu_tip());
                    egui::Popup::menu(&proj_btn)
                        .id(egui::Id::new("editor_project_menu"))
                        .frame(
                            egui::Frame::new()
                                .inner_margin(4)
                                .corner_radius(RADIUS_MD_U8)
                                .fill(p.bar)
                                .stroke(Stroke::new(1.0_f32, p.line)),
                        )
                        .show(|ui| {
                            ui.set_min_width(230.0);
                            if context_menu_action(
                                ui,
                                UiIcon::Open,
                                s.project_open(),
                                Some("Ctrl+O"),
                                p,
                            ) {
                                app.studio.pick_and_open_project(
                                    app.config.save_folder(),
                                    app.config.lang,
                                    &ctx,
                                );
                            }
                            if has_img && !app.studio.saving {
                                if context_menu_action(
                                    ui,
                                    UiIcon::Project,
                                    s.project_save(),
                                    Some("Ctrl+Alt+S"),
                                    p,
                                ) {
                                    app.studio.save_project_or_pick(
                                        app.config.save_folder(),
                                        app.config.lang,
                                        &ctx,
                                    );
                                }
                                if context_menu_action(
                                    ui,
                                    UiIcon::SaveCopy,
                                    s.project_save_as(),
                                    None,
                                    p,
                                ) {
                                    app.studio.pick_and_save_project(
                                        app.config.save_folder(),
                                        app.config.lang,
                                        &ctx,
                                    );
                                }
                            }
                            context_menu_separator(ui);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(s.project_raw_hint())
                                        .size(11.0)
                                        .color(p.muted),
                                )
                                .wrap(),
                            );
                        });

                    // Right-aligned Discard / Pin / Copy / Save / Save Copy (collapses to icon-only below 960px so 680px fits cleanly)
                    let compact_row1 = ui.max_rect().width() < 960.0;
                    let just_saved = app.studio.recently_saved();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if compact_btn(
                            ui,
                            Some(UiIcon::SaveCopy),
                            (!compact_row1).then_some(s.save_copy()),
                            s.save_copy(),
                            has_img && !app.studio.saving,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.save_copy_tip())
                        .clicked()
                        {
                            app.studio.save_image(
                                true,
                                app.config.save_folder(),
                                app.config.lang,
                                &ctx,
                            );
                        }
                        let (save_icon, save_lbl) = if app.studio.saving {
                            (UiIcon::Save, s.saving_short())
                        } else if just_saved == Some(false) {
                            (UiIcon::Check, s.saved_short())
                        } else {
                            (UiIcon::Save, s.save())
                        };
                        if compact_btn(
                            ui,
                            Some(save_icon),
                            (!compact_row1 || just_saved == Some(false)).then_some(save_lbl),
                            save_lbl,
                            has_img && !app.studio.saving,
                            BtnKind::SolidSuccess,
                            p,
                        )
                        .on_hover_text(s.save_tip())
                        .clicked()
                        {
                            app.studio.save_image(
                                false,
                                app.config.save_folder(),
                                app.config.lang,
                                &ctx,
                            );
                        }
                        if compact_btn(
                            ui,
                            Some(UiIcon::Copy),
                            (!compact_row1).then_some(s.copy_image()),
                            s.copy_image(),
                            has_img,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.copy_tip())
                        .clicked()
                        {
                            app.studio.copy_to_clipboard(
                                app.config.copy_png,
                                app.config.lang,
                                &ctx,
                            );
                        }
                        if compact_btn(
                            ui,
                            Some(UiIcon::Pin),
                            (!compact_row1).then_some(s.pin_short()),
                            s.pin_short(),
                            has_img,
                            BtnKind::Subtle,
                            p,
                        )
                        .on_hover_text(s.pin_tip())
                        .clicked()
                        {
                            app.pin_studio_image(&ctx);
                        }
                        let is_dirty = app.studio.is_modified();
                        let close_lbl = if is_dirty {
                            s.discard()
                        } else {
                            s.close_image()
                        };
                        let close_tip = if is_dirty {
                            s.discard_tip()
                        } else {
                            s.close_image_tip()
                        };
                        if compact_btn(
                            ui,
                            Some(UiIcon::Clear),
                            (!compact_row1).then_some(close_lbl),
                            close_lbl,
                            has_img && !app.studio.saving,
                            if is_dirty {
                                BtnKind::Danger
                            } else {
                                BtnKind::Subtle
                            },
                            p,
                        )
                        .on_hover_text(close_tip)
                        .clicked()
                        {
                            request_editor_action(app, EditorDiscardAction::ReturnToAlbum, &ctx);
                        }
                    });
                },
            );
        });
    ui.painter().line_segment(
        [
            row1.response.rect.left_bottom(),
            row1.response.rect.right_bottom(),
        ],
        Stroke::new(1.0_f32, p.line),
    );
}

fn editor_properties(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    let ctx = ui.ctx().clone();
    let row2 = egui::Frame::NONE
        .fill(lerp_color(p.bar, p.bg, 0.35))
        .inner_margin(Margin::symmetric(10, 3))
        .show(ui, |ui| {
            let full_w = ui.available_width();
            let compact_row2 = full_w < 880.0;
            ui.set_min_width(full_w);
            ui.allocate_ui_with_layout(
                egui::vec2(full_w, PROP_BAR_H - 6.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = if compact_row2 { 4.0 } else { 6.0 };

                    if app.studio.crop_mode {
                        if let Some(cr) = app.studio.crop_rect {
                            ui.label(
                                RichText::new(format!(
                                    "{}  {} × {} px",
                                    s.tool_crop(),
                                    cr.width,
                                    cr.height
                                ))
                                .monospace()
                                .size(LABEL_SIZE)
                                .color(p.text),
                            );
                            if compact_btn(
                                ui,
                                Some(UiIcon::Check),
                                Some(s.crop_apply()),
                                s.crop_apply(),
                                cr.width >= 4 && cr.height >= 4,
                                BtnKind::SolidSuccess,
                                p,
                            )
                            .clicked()
                            {
                                app.studio.apply_crop(&ctx);
                            }
                        } else {
                            ui.label(RichText::new(s.crop_hint()).size(LABEL_SIZE).color(p.muted));
                        }
                        if app.studio.has_crop_root()
                            && compact_btn(
                                ui,
                                Some(UiIcon::Refresh),
                                Some(s.crop_reset()),
                                s.crop_reset(),
                                true,
                                BtnKind::Subtle,
                                p,
                            )
                            .clicked()
                        {
                            app.studio.reset_crop(&ctx);
                        }
                        if compact_btn(
                            ui,
                            Some(UiIcon::Clear),
                            Some(s.cancel()),
                            s.cancel(),
                            true,
                            BtnKind::Subtle,
                            p,
                        )
                        .clicked()
                        {
                            app.studio.crop_mode = false;
                            app.studio.crop_rect = None;
                            app.studio.crop_drag = None;
                        }
                        return;
                    }

                    let sel_indices = app.studio.editor.selected_indices();
                    let sel_count = sel_indices.len();
                    let (any_locked, all_locked) = app.studio.editor.selection_locked_state();
                    let sel_shape = if sel_count == 1 {
                        app.studio.editor.shapes.get(sel_indices[0]).cloned()
                    } else {
                        None
                    };

                    // Context indicator badge
                    if sel_count > 1 {
                        let mut ctx_text = s.multi_selected(sel_count);
                        if any_locked {
                            ctx_text.push_str(" · ");
                            ctx_text.push_str(s.prop_locked_badge());
                        }
                        ui.label(
                            RichText::new(ctx_text)
                                .size(LABEL_SIZE)
                                .strong()
                                .color(if any_locked {
                                    Color32::from_rgb(245, 158, 11)
                                } else {
                                    p.accent_bright
                                }),
                        );
                    } else if let Some(sh) = &sel_shape {
                        let mut ctx_text = if compact_row2 {
                            sh.kind_name(s).to_owned()
                        } else {
                            format!("{} {}", s.prop_selected(), sh.kind_name(s))
                        };
                        if all_locked {
                            ctx_text.push_str(" · ");
                            ctx_text.push_str(s.prop_locked_badge());
                        }
                        ui.label(
                            RichText::new(ctx_text)
                                .size(LABEL_SIZE)
                                .strong()
                                .color(if all_locked {
                                    Color32::from_rgb(245, 158, 11)
                                } else {
                                    p.accent_bright
                                }),
                        );
                    } else if app.studio.editor.text_at.is_some() {
                        ui.label(
                            RichText::new(Tool::Text.label_i18n(s))
                                .size(LABEL_SIZE)
                                .strong()
                                .color(p.accent_bright),
                        );
                    } else {
                        let label = if app.studio.editor.tool == Tool::Blur && compact_row2 {
                            app.studio.editor.blur.label_i18n(s)
                        } else {
                            app.studio.editor.tool.label_i18n(s)
                        };
                        ui.label(
                            RichText::new(label)
                                .size(LABEL_SIZE)
                                .strong()
                                .color(p.text),
                        );
                    }

                    bar_divider(ui, 22.0, p);

                    // Determine which contextual controls apply
                    let editing_live_text = app.studio.editor.text_at.is_some();
                    let show_color = if editing_live_text {
                        true
                    } else if sel_count > 1 {
                        !all_locked
                            && sel_indices
                                .iter()
                                .any(|&i| app.studio.editor.shapes[i].color().is_some())
                    } else {
                        match &sel_shape {
                            Some(sh) => !all_locked && sh.color().is_some(),
                            None => !matches!(app.studio.editor.tool, Tool::Select | Tool::Blur),
                        }
                    };
                    let show_width = if editing_live_text {
                        true
                    } else if sel_count > 1 {
                        false
                    } else {
                        match &sel_shape {
                            Some(sh) => !all_locked && sh.stroke_width().is_some(),
                            None => matches!(
                                app.studio.editor.tool,
                                Tool::Arrow
                                    | Tool::Line
                                    | Tool::Rect
                                    | Tool::Ellipse
                                    | Tool::Triangle
                                    | Tool::Pen
                                    | Tool::Text
                            ),
                        }
                    };
                    let is_text_ctx = if editing_live_text {
                        true
                    } else {
                        match &sel_shape {
                            Some(Shape::Text { .. }) => true,
                            Some(_) => false,
                            None => app.studio.editor.tool == Tool::Text,
                        }
                    };
                    let show_fill = !editing_live_text
                        && match &sel_shape {
                            Some(sh) => !all_locked && sh.filled().is_some(),
                            None => sel_count == 0 && app.studio.editor.tool.is_shape(),
                        };
                    let show_blur = !editing_live_text
                        && match &sel_shape {
                            Some(Shape::Blur { .. }) => !all_locked,
                            Some(_) => false,
                            None => sel_count == 0 && app.studio.editor.tool == Tool::Blur,
                        };
                    let show_number = !editing_live_text
                        && match &sel_shape {
                            Some(Shape::Number { .. }) => !all_locked,
                            Some(_) => false,
                            None => sel_count == 0 && app.studio.editor.tool == Tool::Number,
                        };

                    if show_color {
                        // Full color popover button + quick swatches
                        let cap_pal = super::capture_palette(app.config.light_theme);
                        let current_col = app.studio.editor.active_color();
                        let mut picked_col = current_col;
                        super::color_chip(
                            ui,
                            &mut picked_col,
                            &mut app.studio.editor.custom,
                            &mut app.studio.editor.custom_open,
                            s.color_tip(),
                            cap_pal,
                        );
                        if picked_col != current_col {
                            app.studio.editor.apply_color(picked_col);
                        }
                        let sw_count = if full_w < 820.0 { 4 } else { 8 };
                        let unselected_edge = if p.light {
                            Color32::from_black_alpha(70)
                        } else {
                            Color32::from_white_alpha(70)
                        };
                        for sw in &edit::PALETTE[..sw_count] {
                            let (r, resp) = ui
                                .allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
                            let selected_sw = current_col.r == sw.r
                                && current_col.g == sw.g
                                && current_col.b == sw.b;
                            ui.painter()
                                .rect_filled(r, 3.0, Color32::from_rgb(sw.r, sw.g, sw.b));
                            ui.painter().rect_stroke(
                                r,
                                3.0,
                                Stroke::new(
                                    if selected_sw { 1.8_f32 } else { 1.0_f32 },
                                    if selected_sw {
                                        p.accent_bright
                                    } else {
                                        unselected_edge
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                app.studio.editor.break_coalesce();
                                app.studio.editor.apply_color(*sw);
                            }
                        }
                    }

                    if show_width {
                        if show_color {
                            bar_divider(ui, 22.0, p);
                        }
                        let size_lbl = if is_text_ctx {
                            s.prop_text_size()
                        } else {
                            s.prop_stroke()
                        };
                        if !compact_row2 {
                            ui.label(RichText::new(size_lbl).size(CAPTION_SIZE).color(p.muted));
                        }
                        let mut w = app.studio.editor.width;
                        let width_range = if is_text_ctx { 1.6..=48.0 } else { 1.0..=24.0 };
                        let sl = compact_slider(
                            ui,
                            &mut w,
                            width_range,
                            if compact_row2 { 64.0 } else { 88.0 },
                            size_lbl,
                            p,
                        );
                        if sl.changed() {
                            app.studio.editor.set_width(w);
                        }
                        if sl.drag_stopped() {
                            app.studio.editor.break_coalesce();
                        }
                        let unit_val = if is_text_ctx {
                            format!("{:.0} px", app.studio.editor.text_size())
                        } else {
                            format!("{:.0} px", app.studio.editor.width)
                        };
                        ui.label(
                            RichText::new(unit_val)
                                .monospace()
                                .size(CAPTION_SIZE)
                                .color(p.text),
                        );
                    }

                    if show_fill {
                        bar_divider(ui, 22.0, p);
                        let cur_filled = app.studio.editor.filled;
                        for (val, title) in [(false, s.prop_outline()), (true, s.prop_fill())] {
                            if compact_btn(
                                ui,
                                None,
                                Some(title),
                                title,
                                true,
                                if cur_filled == val {
                                    BtnKind::ActiveTool
                                } else {
                                    BtnKind::Subtle
                                },
                                p,
                            )
                            .clicked()
                                && cur_filled != val
                            {
                                app.studio.editor.break_coalesce();
                                app.studio.editor.apply_filled(val);
                            }
                        }
                    }

                    if show_blur {
                        let cur_blur = sel_shape
                            .as_ref()
                            .and_then(|sh| sh.blur_kind())
                            .unwrap_or(app.studio.editor.blur);
                        for kind in BlurKind::ALL {
                            let lbl = kind.label_i18n(s);
                            let response = compact_btn(
                                ui,
                                None,
                                Some(lbl),
                                lbl,
                                true,
                                if cur_blur == kind {
                                    BtnKind::ActiveTool
                                } else {
                                    BtnKind::Subtle
                                },
                                p,
                            );
                            if response.clicked() && cur_blur != kind {
                                app.studio.editor.select_blur(kind);
                                app.studio.sync_blurs(&ctx);
                            }
                            if kind == BlurKind::Redact {
                                response.on_hover_text(s.redact_tip());
                            }
                        }
                    }

                    if show_number {
                        if show_color {
                            bar_divider(ui, 22.0, p);
                        }
                        if !compact_row2 {
                            ui.label(
                                RichText::new(s.prop_stroke())
                                    .size(CAPTION_SIZE)
                                    .color(p.muted),
                            );
                        }
                        let mut sz = sel_shape
                            .as_ref()
                            .and_then(|sh| sh.number_size())
                            .unwrap_or(app.studio.editor.number_size);
                        let sl = compact_slider(
                            ui,
                            &mut sz,
                            edit::NUMBER_MIN_SIZE..=edit::NUMBER_MAX_SIZE,
                            if compact_row2 { 64.0 } else { 88.0 },
                            s.prop_stroke(),
                            p,
                        );
                        if sl.changed() {
                            app.studio.editor.apply_number_size(sz.round());
                        }
                        if sl.drag_stopped() {
                            app.studio.editor.break_coalesce();
                        }
                        ui.label(
                            RichText::new(format!("{:.0} px", sz.round()))
                                .monospace()
                                .size(CAPTION_SIZE)
                                .color(p.text),
                        );

                        bar_divider(ui, 22.0, p);
                        let editing_selected = matches!(sel_shape, Some(Shape::Number { .. }));
                        let lbl = if editing_selected {
                            s.prop_number_value()
                        } else {
                            s.prop_number_start()
                        };
                        ui.label(RichText::new(lbl).size(CAPTION_SIZE).color(p.muted));
                        let current_n = sel_shape
                            .as_ref()
                            .and_then(|sh| sh.number_value())
                            .unwrap_or(app.studio.editor.next_number);
                        if status_chip(ui, "−", false, p).clicked() {
                            app.studio.editor.break_coalesce();
                            app.studio
                                .editor
                                .apply_number(current_n.saturating_sub(1).max(1));
                        }
                        let mut val = current_n;
                        let dv = ui.add(egui::DragValue::new(&mut val).range(1..=999).speed(0.2));
                        if dv.changed() {
                            app.studio.editor.apply_number(val);
                        }
                        if dv.drag_stopped() || dv.lost_focus() {
                            app.studio.editor.break_coalesce();
                        }
                        if status_chip(ui, "+", false, p).clicked() {
                            app.studio.editor.break_coalesce();
                            app.studio
                                .editor
                                .apply_number(current_n.saturating_add(1).min(999));
                        }
                        if !editing_selected
                            && current_n != 1
                            && status_chip(ui, "1", false, p)
                                .on_hover_text(s.prop_number_reset_tip())
                                .clicked()
                        {
                            app.studio.editor.set_next_number(1);
                        }
                    }

                    // Explicit Edit text button when an unlocked single Text annotation is selected
                    if sel_count == 1
                        && !all_locked
                        && let Some(sel_idx) = app.studio.editor.selected
                        && matches!(sel_shape, Some(Shape::Text { .. }))
                    {
                        bar_divider(ui, 22.0, p);
                        if compact_btn(
                            ui,
                            Some(UiIcon::Editor),
                            Some(s.prop_edit_text()),
                            s.prop_edit_text(),
                            true,
                            BtnKind::SolidAccent,
                            p,
                        )
                        .on_hover_text(s.prop_edit_text_tip())
                        .clicked()
                        {
                            app.studio.editor.begin_edit_existing_text(sel_idx);
                        }
                    }

                    // Show rotation angle chip & quick 0° reset when selected unlocked shape is rotated
                    if sel_count == 1
                        && !all_locked
                        && let Some(angle) = sel_shape.as_ref().and_then(|sh| sh.angle())
                        && angle.abs() > 1e-3
                    {
                        bar_divider(ui, 22.0, p);
                        let deg = angle.to_degrees().round() as i32;
                        if status_chip_with_icon(ui, &format!("{deg}°"), UiIcon::Refresh, false, p)
                            .on_hover_text(s.prop_rotate_reset_tip())
                            .clicked()
                        {
                            app.studio.editor.reset_selected_angle();
                        }
                    }

                    if sel_count == 0 && app.studio.editor.tool == Tool::Select {
                        ui.label(
                            RichText::new(s.prop_select_hint())
                                .size(CAPTION_SIZE)
                                .color(p.muted),
                        );
                    }

                    // Right-side Selected Item(s) quick actions
                    if sel_count > 0 {
                        let img_bounds = app.studio.image_bounds();
                        let text_layout = edit::TextLayout {
                            ctx: &ctx,
                            px_to_ui: app.studio.zoom.max(0.05),
                        };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if compact_btn(
                                ui,
                                Some(UiIcon::Delete),
                                (!compact_row2 && sel_count == 1).then_some(s.prop_delete_item()),
                                s.prop_delete_item(),
                                !all_locked,
                                BtnKind::Danger,
                                p,
                            )
                            .on_hover_text(s.prop_delete_item())
                            .clicked()
                                && app.studio.editor.delete_selected()
                            {
                                app.studio.sync_blurs(&ctx);
                            }
                            if compact_btn(
                                ui,
                                Some(UiIcon::Duplicate),
                                None,
                                s.prop_duplicate(),
                                true,
                                BtnKind::Subtle,
                                p,
                            )
                            .on_hover_text(s.prop_duplicate())
                            .clicked()
                                && app.studio.editor.duplicate_selected_in(img_bounds)
                            {
                                app.studio.sync_blurs(&ctx);
                            }

                            // Layer Order popup button
                            let layers_btn = compact_btn(
                                ui,
                                Some(UiIcon::Layers),
                                None,
                                s.prop_layers(),
                                app.studio.editor.shapes.len() > 1,
                                BtnKind::Subtle,
                                p,
                            )
                            .on_hover_text(s.prop_layers_tip());
                            egui::Popup::menu(&layers_btn)
                                .id(egui::Id::new("editor_layers_menu"))
                                .frame(
                                    egui::Frame::new()
                                        .inner_margin(4)
                                        .corner_radius(RADIUS_MD_U8)
                                        .fill(p.bar)
                                        .stroke(Stroke::new(1.0_f32, p.line)),
                                )
                                .show(|ui| {
                                    ui.set_min_width(210.0);
                                    for (label, sc, order) in [
                                        (s.layer_front(), "Ctrl+Shift+]", edit::LayerOrder::Front),
                                        (s.layer_forward(), "Ctrl+]", edit::LayerOrder::Forward),
                                        (s.layer_backward(), "Ctrl+[", edit::LayerOrder::Backward),
                                        (s.layer_back(), "Ctrl+Shift+[", edit::LayerOrder::Back),
                                    ] {
                                        if context_menu_action(
                                            ui,
                                            UiIcon::Layers,
                                            label,
                                            Some(sc),
                                            p,
                                        ) && app.studio.editor.reorder_selected(order)
                                        {
                                            app.studio.sync_blurs(&ctx);
                                        }
                                    }
                                });

                            // Align popup button
                            let align_btn = compact_btn(
                                ui,
                                Some(UiIcon::Align),
                                None,
                                s.prop_align(),
                                !all_locked && (sel_count >= 2 || img_bounds.is_some()),
                                BtnKind::Subtle,
                                p,
                            )
                            .on_hover_text(s.prop_align_tip());
                            egui::Popup::menu(&align_btn)
                                .id(egui::Id::new("editor_align_menu"))
                                .frame(
                                    egui::Frame::new()
                                        .inner_margin(4)
                                        .corner_radius(RADIUS_MD_U8)
                                        .fill(p.bar)
                                        .stroke(Stroke::new(1.0_f32, p.line)),
                                )
                                .show(|ui| {
                                    ui.set_min_width(192.0);
                                    for (label, mode) in [
                                        (s.align_left(), edit::AlignMode::Left),
                                        (s.align_center_h(), edit::AlignMode::CenterH),
                                        (s.align_right(), edit::AlignMode::Right),
                                        (s.align_top(), edit::AlignMode::Top),
                                        (s.align_center_v(), edit::AlignMode::CenterV),
                                        (s.align_bottom(), edit::AlignMode::Bottom),
                                    ] {
                                        if context_menu_action(ui, UiIcon::Align, label, None, p)
                                            && app.studio.editor.align_selected(
                                                mode,
                                                Some(text_layout),
                                                img_bounds,
                                            )
                                        {
                                            app.studio.sync_blurs(&ctx);
                                        }
                                    }
                                    if sel_count >= 3 {
                                        context_menu_separator(ui);
                                        for (label, mode) in [
                                            (s.distribute_h(), edit::AlignMode::DistributeH),
                                            (s.distribute_v(), edit::AlignMode::DistributeV),
                                        ] {
                                            if context_menu_action(ui, UiIcon::Align, label, None, p)
                                                && app.studio.editor.align_selected(
                                                    mode,
                                                    Some(text_layout),
                                                    img_bounds,
                                                )
                                            {
                                                app.studio.sync_blurs(&ctx);
                                            }
                                        }
                                    }
                                });

                            // Group / Ungroup button
                            if app.studio.editor.can_group_selected() {
                                if compact_btn(
                                    ui,
                                    Some(UiIcon::Group),
                                    (!compact_row2).then_some(s.prop_group()),
                                    s.prop_group(),
                                    true,
                                    BtnKind::Subtle,
                                    p,
                                )
                                .on_hover_text(s.prop_group_tip())
                                .clicked()
                                {
                                    app.studio.editor.group_selected();
                                }
                            } else if app.studio.editor.can_ungroup_selected()
                                && compact_btn(
                                    ui,
                                    Some(UiIcon::Group),
                                    (!compact_row2).then_some(s.prop_ungroup()),
                                    s.prop_ungroup(),
                                    true,
                                    BtnKind::ActiveTool,
                                    p,
                                )
                                .on_hover_text(s.prop_ungroup_tip())
                                .clicked()
                            {
                                app.studio.editor.ungroup_selected();
                            }

                            // Lock / Unlock button
                            let (lock_icon, lock_lbl, lock_tip) = if all_locked {
                                (UiIcon::Lock, s.prop_unlock(), s.prop_unlock_tip())
                            } else {
                                (UiIcon::Unlock, s.prop_lock(), s.prop_lock_tip())
                            };
                            if compact_btn(
                                ui,
                                Some(lock_icon),
                                (!compact_row2).then_some(lock_lbl),
                                lock_lbl,
                                true,
                                if all_locked {
                                    BtnKind::ActiveTool
                                } else {
                                    BtnKind::Subtle
                                },
                                p,
                            )
                            .on_hover_text(lock_tip)
                            .clicked()
                            {
                                app.studio.editor.toggle_lock_selected();
                            }
                        });
                    }
                },
            );
        });
    ui.painter().line_segment(
        [
            row2.response.rect.left_bottom(),
            row2.response.rect.right_bottom(),
        ],
        Stroke::new(1.0_f32, p.line),
    );
}

#[derive(Clone, Copy)]
struct CanvasView {
    canvas: Rect,
    image: Rect,
    transform: super::DocumentView,
}

fn render_editor_canvas(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    let ctx = ui.ctx().clone();
    let avail = ui.available_size().max(egui::vec2(64.0, 64.0));
    let (canvas_rect, canvas_resp) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());

    let view = editor_navigation(app, ui, canvas_rect);
    let handle = editor_pointer(app, ui, &canvas_resp, view);
    if !app.studio.crop_mode
        && app.studio.editor.text_at.is_none()
        && app.studio.editor.selection_count() > 0
    {
        let img_bounds = app.studio.image_bounds();
        let text_layout = edit::TextLayout {
            ctx: &ctx,
            px_to_ui: view.transform.px_to_ui,
        };
        let (_, all_locked) = app.studio.editor.selection_locked_state();
        let can_group = app.studio.editor.can_group_selected();
        let can_ungroup = app.studio.editor.can_ungroup_selected();
        let sel_count = app.studio.editor.selection_count();
        compact_context_menu(&canvas_resp, 224.0, p, |ui| {
            let (lock_icon, lock_lbl) = if all_locked {
                (UiIcon::Unlock, s.prop_unlock())
            } else {
                (UiIcon::Lock, s.prop_lock())
            };
            if context_menu_action(ui, lock_icon, lock_lbl, Some("Ctrl+L"), p) {
                app.studio.editor.toggle_lock_selected();
            }
            if can_group && context_menu_action(ui, UiIcon::Group, s.prop_group(), Some("Ctrl+G"), p)
            {
                app.studio.editor.group_selected();
            }
            if can_ungroup
                && context_menu_action(ui, UiIcon::Group, s.prop_ungroup(), Some("Ctrl+Shift+G"), p)
            {
                app.studio.editor.ungroup_selected();
            }
            if !all_locked && sel_count >= 2 {
                context_menu_separator(ui);
                for (lbl, mode) in [
                    (s.align_left(), edit::AlignMode::Left),
                    (s.align_center_h(), edit::AlignMode::CenterH),
                    (s.align_right(), edit::AlignMode::Right),
                    (s.align_top(), edit::AlignMode::Top),
                    (s.align_center_v(), edit::AlignMode::CenterV),
                    (s.align_bottom(), edit::AlignMode::Bottom),
                ] {
                    if context_menu_action(ui, UiIcon::Align, lbl, None, p) {
                        app.studio
                            .editor
                            .align_selected(mode, Some(text_layout), img_bounds);
                    }
                }
            }
            if app.studio.editor.shapes.len() > 1 {
                context_menu_separator(ui);
                for (lbl, sc, order) in [
                    (s.layer_front(), "Ctrl+Shift+]", edit::LayerOrder::Front),
                    (s.layer_forward(), "Ctrl+]", edit::LayerOrder::Forward),
                    (s.layer_backward(), "Ctrl+[", edit::LayerOrder::Backward),
                    (s.layer_back(), "Ctrl+Shift+[", edit::LayerOrder::Back),
                ] {
                    if context_menu_action(ui, UiIcon::Layers, lbl, Some(sc), p) {
                        app.studio.editor.reorder_selected(order);
                    }
                }
            }
            context_menu_separator(ui);
            if context_menu_action(ui, UiIcon::Duplicate, s.prop_duplicate(), Some("Ctrl+D"), p) {
                app.studio.editor.duplicate_selected_in(img_bounds);
            }
            if !all_locked
                && context_menu_action(ui, UiIcon::Delete, s.prop_delete_item(), Some("Del"), p)
            {
                app.studio.editor.delete_selected();
            }
        });
    }
    app.studio.sync_blurs(&ctx);
    paint_editor_canvas(app, ui, p, view, handle);
    editor_live_text(app, &ctx, p, s, view);
}

fn editor_navigation(app: &mut App, ui: &egui::Ui, canvas_rect: Rect) -> CanvasView {
    let ctx = ui.ctx();
    let iw = app.studio.width as f32;
    let ih = app.studio.height as f32;
    let pad = 28.0;
    let fit_zoom = (((canvas_rect.width() - pad * 2.0).max(32.0) / iw)
        .min((canvas_rect.height() - pad * 2.0).max(32.0) / ih))
    .clamp(0.05, 1.0);

    if app.studio.fit_mode {
        app.studio.zoom = fit_zoom;
        app.studio.pan = Vec2::ZERO;
    }

    let blocked = app.editor_discard.is_some() || egui::Popup::is_any_open(ctx);

    let pointer_pos = ui.input(editor_pointer_pos);
    let in_canvas = pointer_pos.is_some_and(|pos| canvas_rect.contains(pos)) && !blocked;

    // Zoom with Scroll wheel around pointer
    let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
    if in_canvas && scroll_y != 0.0 && app.studio.editor.text_at.is_none() {
        let old_zoom = app.studio.zoom;
        let new_zoom = studio::wheel_zoom(old_zoom, scroll_y, 0.05, 8.0);
        if new_zoom != old_zoom {
            if let Some(cursor) = pointer_pos {
                let rel = cursor - (canvas_rect.center() + app.studio.pan);
                app.studio.pan += rel * (1.0 - new_zoom / old_zoom);
            }
            app.studio.zoom = new_zoom;
            app.studio.fit_mode = false;
        }
    }

    // Pan with Middle Mouse button or Space + Drag
    let space_down =
        ui.input(|i| i.key_down(egui::Key::Space)) && app.studio.editor.text_at.is_none();
    let middle_down = ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle));
    let panning =
        in_canvas && (middle_down || (space_down && ui.input(|i| i.pointer.primary_down())));
    if panning {
        let delta = ui.input(|i| i.pointer.delta());
        app.studio.pan += delta;
        app.studio.fit_mode = false;
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if in_canvas && space_down {
        ctx.set_cursor_icon(egui::CursorIcon::Grab);
    }

    let zoom = app.studio.zoom;
    app.studio.sync_zoom_filter(ctx);
    let img_size = egui::vec2(iw * zoom, ih * zoom);
    let img_rect = Rect::from_center_size(canvas_rect.center() + app.studio.pan, img_size);

    CanvasView {
        canvas: canvas_rect,
        image: img_rect,
        transform: super::DocumentView {
            origin: img_rect.min,
            offset: (0, 0),
            px_to_ui: zoom,
        },
    }
}

fn editor_pointer_pos(input: &egui::InputState) -> Option<Pos2> {
    edit::primary_event(input, true)
        .map(|e| e.0)
        .or(input.pointer.interact_pos())
}

fn editor_pointer(
    app: &mut App,
    ui: &egui::Ui,
    canvas_resp: &egui::Response,
    view: CanvasView,
) -> Option<edit::ShapeHandle> {
    let ctx = ui.ctx();
    let zoom = view.transform.px_to_ui;
    let img_rect = view.image;
    let pointer_pos = ui.input(editor_pointer_pos);
    let release = ui.input(|i| edit::primary_event(i, false));
    let to_img = |pos| view.transform.document(pos);
    let to_img_clamped = |pos: Pos2| -> (i32, i32) {
        let (x, y) = to_img(pos);
        (
            x.clamp(0, app.studio.width as i32),
            y.clamp(0, app.studio.height as i32),
        )
    };
    app.studio.cursor_img_pos = pointer_pos.filter(|p| img_rect.contains(*p)).map(to_img);

    let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
    let primary_down = ui.input(|i| i.pointer.primary_down());
    let primary_released = ui.input(|i| i.pointer.primary_released());
    let secondary_clicked = canvas_resp.secondary_clicked();
    let double_clicked = ui.input(|i| {
        i.pointer
            .button_double_clicked(egui::PointerButton::Primary)
    });
    let shift = release.map_or_else(|| ui.input(|i| i.modifiers.shift), |e| e.1);

    let handle_tol_px = (7.5 / zoom).ceil().max(4.0) as i32;
    let hit_tol_px = (6.5 / zoom).max(3.0);
    let text_layout = edit::TextLayout {
        ctx,
        px_to_ui: zoom,
    };

    let mut hovered_shape_handle = None;

    // Handle interaction when not panning

    if app.editor_discard.is_none()
        && !egui::Popup::is_any_open(ctx)
        && let Some(pos) = pointer_pos.filter(|p| view.canvas.contains(*p))
        && !ui.input(|i| {
            i.pointer.button_down(egui::PointerButton::Middle)
                || (i.key_down(egui::Key::Space) && app.studio.editor.text_at.is_none())
        })
    {
        let pt = to_img(pos);
        let pt_clamped = to_img_clamped(pos);

        if app.studio.crop_mode {
            let hovered_crop_handle = app
                .studio
                .crop_rect
                .and_then(|cr| hit_crop_handle(cr, pt, handle_tol_px));
            let inside_crop = app.studio.crop_rect.is_some_and(|cr| {
                pt.0 >= cr.x
                    && pt.0 <= cr.x + cr.width as i32
                    && pt.1 >= cr.y
                    && pt.1 <= cr.y + cr.height as i32
            });

            if let Some(ch) = hovered_crop_handle {
                ctx.set_cursor_icon(studio::cursor_for_shape_handle(ch));
            } else if inside_crop {
                ctx.set_cursor_icon(egui::CursorIcon::Move);
            } else {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            }

            if primary_pressed {
                if let (Some(ch), Some(origin)) = (hovered_crop_handle, app.studio.crop_rect) {
                    app.studio.crop_drag = Some(CropDrag::Resizing {
                        handle: ch,
                        start_mouse: pt_clamped,
                        origin,
                    });
                } else if inside_crop && let Some(origin) = app.studio.crop_rect {
                    app.studio.crop_drag = Some(CropDrag::Moving {
                        start_mouse: pt_clamped,
                        origin,
                    });
                } else {
                    app.studio.crop_drag = Some(CropDrag::Creating { start: pt_clamped });
                    app.studio.crop_rect = None;
                }
            }
        } else {
            let over_text_input = app.studio.editor.text_at.is_some()
                && ctx
                    .data_mut(|d| {
                        d.get_temp::<studio::LiveTextHitAreas>(egui::Id::new(
                            "studio_text_edit_rect",
                        ))
                    })
                    .is_some_and(|hit| hit.contains(pos));

            // Right-click anywhere on an annotation immediately selects it and switches to Select!
            let hovered_shape = if secondary_clicked
                || (app.studio.editor.tool == Tool::Select && app.studio.shape_drag.is_none())
            {
                app.studio.editor.shapes.hit(pt, hit_tol_px, text_layout)
            } else {
                None
            };
            if secondary_clicked && !over_text_input {
                if let Some(hit_idx) = hovered_shape {
                    app.studio.editor.commit_text();
                    app.studio.editor.select_tool(Tool::Select);
                    if !app.studio.editor.is_selected(hit_idx) {
                        app.studio.editor.select_shape_index(Some(hit_idx));
                    }
                } else if app.studio.editor.text_at.is_some() {
                    app.studio.editor.commit_text();
                }
            }

            hovered_shape_handle = if app.studio.editor.selection_count() == 1 {
                app.studio
                    .editor
                    .selected
                    .filter(|&idx| !app.studio.editor.is_locked(idx))
                    .and_then(|idx| app.studio.editor.shapes.get(idx))
                    .and_then(|sh| edit::hit_shape_handle(sh, pt, handle_tol_px, text_layout))
            } else {
                None
            };

            // Cursor feedback
            if app.studio.editor.text_at.is_some() && !over_text_input {
                ctx.set_cursor_icon(egui::CursorIcon::Default);
            } else if let Some(sh_h) = hovered_shape_handle {
                ctx.set_cursor_icon(studio::cursor_for_shape_handle(sh_h));
            } else if app.studio.editor.tool == Tool::Select {
                if let Some(h) = hovered_shape {
                    ctx.set_cursor_icon(if app.studio.editor.is_locked(h) {
                        egui::CursorIcon::Default
                    } else {
                        egui::CursorIcon::Move
                    });
                } else if app.studio.shape_drag.is_some() {
                    ctx.set_cursor_icon(egui::CursorIcon::Move);
                } else {
                    ctx.set_cursor_icon(egui::CursorIcon::Default);
                }
            } else if app.studio.editor.tool == Tool::Text {
                ctx.set_cursor_icon(if app.studio.shape_drag.is_some() {
                    egui::CursorIcon::Move
                } else {
                    egui::CursorIcon::Text
                });
            } else if img_rect.contains(pos) {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            }

            // Primary press interaction (only if not clicking inside active TextEdit or its move handle/border)
            if primary_pressed && !over_text_input {
                app.studio.shape_drag = if let Some(handle) = hovered_shape_handle {
                    ShapeDrag::handle(&mut app.studio.editor, handle, pt)
                } else {
                    ShapeDrag::press(
                        &mut app.studio.editor,
                        pt,
                        img_rect.contains(pos),
                        hovered_shape,
                        text_layout,
                        shift,
                    )
                };
            }

            // Double-click fires on pointer release in egui — handle outside primary_pressed!
            if double_clicked
                && !over_text_input
                && app.studio.editor.text_at.is_none()
                && let Some(idx) = edit::hit_text(&app.studio.editor.shapes, pt, text_layout)
                && !app.studio.editor.is_locked(idx)
            {
                app.studio.editor.finish_drag();
                app.studio.shape_drag = None;
                app.studio.editor.begin_edit_existing_text(idx);
            }
        }
    }

    // Ongoing drag updates
    if app.editor_discard.is_none()
        && (primary_down || primary_released)
        && let Some(pos) = release
            .map(|e| e.0)
            .or_else(|| ui.input(|i| i.pointer.interact_pos()))
    {
        let pt = to_img(pos);
        let pt_clamped = to_img_clamped(pos);

        if let Some(cd) = app.studio.crop_drag.clone() {
            update_crop(&mut app.studio, cd, pt_clamped, text_layout);
        } else if let Some(sd) = &mut app.studio.shape_drag {
            sd.update(&mut app.studio.editor, pt, text_layout, shift);
            if matches!(sd, ShapeDrag::Rotating { .. }) {
                ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            }
        } else if app.studio.editor.draft.is_some() {
            app.studio
                .editor
                .update_draft(pt_clamped, shift, primary_released);
        }
    }

    if app.editor_discard.is_none() && primary_released {
        app.studio.crop_drag = None;
        if let Some(finished) = app.studio.shape_drag.take() {
            finished.finish(&mut app.studio.editor, true);
        }
        if app.studio.editor.draft.is_some() {
            app.studio.editor.commit();
        }
    }

    hovered_shape_handle
}

fn update_crop(
    studio: &mut studio::ImageStudio,
    cd: CropDrag,
    pt_clamped: (i32, i32),
    text_layout: edit::TextLayout<'_>,
) {
    let max_w = studio.width as i32;
    let max_h = studio.height as i32;
    match cd {
        CropDrag::Creating { start } => {
            studio.crop_rect = Some(edit::norm_rect(start, pt_clamped));
        }
        CropDrag::Moving {
            start_mouse,
            origin,
        } => {
            let dx = pt_clamped.0 - start_mouse.0;
            let dy = pt_clamped.1 - start_mouse.1;
            let nx = (origin.x + dx).clamp(0, (max_w - origin.width as i32).max(0));
            let ny = (origin.y + dy).clamp(0, (max_h - origin.height as i32).max(0));
            studio.crop_rect = Some(Region {
                x: nx,
                y: ny,
                width: origin.width,
                height: origin.height,
            });
        }
        CropDrag::Resizing {
            handle,
            start_mouse,
            origin,
        } => {
            let dummy = Shape::Rect {
                a: (origin.x, origin.y),
                b: (
                    origin.x + origin.width as i32,
                    origin.y + origin.height as i32,
                ),
                color: Rgba::rgb(0, 0, 0),
                width: 1.0,
                filled: false,
                angle: 0.0,
            };
            if let Shape::Rect { a, b, .. } =
                edit::resize_shape_from_origin(&dummy, handle, start_mouse, pt_clamped, text_layout)
            {
                let ca = (a.0.clamp(0, max_w), a.1.clamp(0, max_h));
                let cb = (b.0.clamp(0, max_w), b.1.clamp(0, max_h));
                studio.crop_rect = Some(edit::norm_rect(ca, cb));
            }
        }
    }
}

fn paint_editor_canvas(
    app: &mut App,
    ui: &egui::Ui,
    p: Palette,
    view: CanvasView,
    hovered_shape_handle: Option<edit::ShapeHandle>,
) {
    let canvas_rect = view.canvas;
    let img_rect = view.image;
    let zoom = view.transform.px_to_ui;
    let to_screen = |pt| view.transform.screen(pt);
    let text_layout = edit::TextLayout {
        ctx: ui.ctx(),
        px_to_ui: zoom,
    };
    // Paint workspace, checkerboard, base image, annotations, selection handles, and crop overlay
    let painter = ui.painter().with_clip_rect(canvas_rect);
    painter.rect_filled(canvas_rect, 0.0, p.canvas);

    // Subtle drop shadow + 1px crisp border around the image canvas
    painter.add(egui::Shape::Rect(
        egui::epaint::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(if p.light { 36 } else { 110 }),
        }
        .as_shape(img_rect, CornerRadius::ZERO),
    ));

    let visible_img = img_rect.intersect(canvas_rect);
    if app.studio.transparent && visible_img.is_positive() {
        studio::paint_checkerboard(&painter, visible_img, p.light);
    }
    if let Some(tex) = &app.studio.texture {
        painter.image(
            tex.id(),
            img_rect,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    painter.rect_stroke(
        img_rect,
        0.0,
        Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Outside,
    );

    // Paint shapes clipped to image rect
    let img_painter = painter.with_clip_rect(visible_img);
    let img_bounds = Region {
        x: 0,
        y: 0,
        width: app.studio.width,
        height: app.studio.height,
    };
    super::paint_shapes_view(
        &img_painter,
        &img_bounds,
        img_rect.min,
        zoom,
        &app.studio.editor,
        &app.studio.blurs,
        app.studio.transparent.then_some(p.light),
    );

    // Draft blur outline
    if let Some(Shape::Blur { a, b, .. }) = &app.studio.editor.draft {
        let r = edit::norm_rect(*a, *b);
        let d_rect = Rect::from_min_max(
            to_screen((r.x, r.y)),
            to_screen((r.x + r.width as i32, r.y + r.height as i32)),
        );
        studio::paint_dashed_rect(&painter, d_rect, p.accent_bright);
    }

    // Selected shape(s) dimmed ghost outside image bounds + crisp dashed frame & handles on top
    if !app.studio.crop_mode && app.studio.editor.text_at.is_none() {
        let sel = app.studio.editor.selected_indices();
        for &sel_idx in &sel {
            if let Some(sel_shape) = app.studio.editor.shapes.get(sel_idx) {
                paint_selected_overflow_ghost(
                    &painter,
                    canvas_rect,
                    img_rect,
                    &img_bounds,
                    zoom,
                    sel_shape,
                );
            }
        }
        let rotating_angle = if sel.len() == 1 {
            let sel_idx = sel[0];
            matches!(
                app.studio.shape_drag,
                Some(ShapeDrag::Rotating { index, .. }) if index == sel_idx
            )
            .then(|| app.studio.editor.shapes.get(sel_idx).and_then(Shape::angle))
            .flatten()
        } else {
            None
        };
        studio::paint_editor_selection(
            &painter,
            &app.studio.editor,
            hovered_shape_handle,
            rotating_angle,
            p.accent_bright,
            text_layout,
            to_screen,
        );
    }

    // Crop overlay
    if app.studio.crop_mode
        && let Some(cr) = app.studio.crop_rect.filter(|r| r.width > 0 && r.height > 0)
    {
        let cr_screen = Rect::from_min_max(
            to_screen((cr.x, cr.y)),
            to_screen((cr.x + cr.width as i32, cr.y + cr.height as i32)),
        );
        let scrim = Color32::from_rgba_unmultiplied(8, 10, 14, 155);
        for sub in [
            Rect::from_min_max(img_rect.min, Pos2::new(img_rect.max.x, cr_screen.min.y)),
            Rect::from_min_max(Pos2::new(img_rect.min.x, cr_screen.max.y), img_rect.max),
            Rect::from_min_max(
                Pos2::new(img_rect.min.x, cr_screen.min.y),
                Pos2::new(cr_screen.min.x, cr_screen.max.y),
            ),
            Rect::from_min_max(
                Pos2::new(cr_screen.max.x, cr_screen.min.y),
                Pos2::new(img_rect.max.x, cr_screen.max.y),
            ),
        ] {
            let clipped = sub.intersect(visible_img);
            if clipped.is_positive() {
                painter.rect_filled(clipped, 0.0, scrim);
            }
        }
        // Rule-of-thirds hairlines
        for frac in [1.0 / 3.0, 2.0 / 3.0] {
            let vx = cr_screen.min.x + cr_screen.width() * frac;
            let hy = cr_screen.min.y + cr_screen.height() * frac;
            painter.line_segment(
                [
                    Pos2::new(vx, cr_screen.min.y),
                    Pos2::new(vx, cr_screen.max.y),
                ],
                Stroke::new(1.0_f32, Color32::from_white_alpha(65)),
            );
            painter.line_segment(
                [
                    Pos2::new(cr_screen.min.x, hy),
                    Pos2::new(cr_screen.max.x, hy),
                ],
                Stroke::new(1.0_f32, Color32::from_white_alpha(65)),
            );
        }
        studio::paint_crop_selection(&painter, cr, None, p.accent_bright, to_screen);
    }

    paint_editor_notice(app, &painter, canvas_rect, p);
}

fn paint_editor_notice(app: &App, painter: &egui::Painter, canvas_rect: Rect, p: Palette) {
    if let Some(notice) = app.album.active_notice() {
        let is_save = app.studio.recently_saved().is_some();
        let galley = painter.layout_no_wrap(
            notice.to_owned(),
            egui::FontId::proportional(LABEL_SIZE),
            Color32::WHITE,
        );
        let pill_w = galley.size().x + 34.0;
        let pill_h = 28.0;
        let pill_rect = Rect::from_center_size(
            egui::pos2(canvas_rect.center().x, canvas_rect.top() + 24.0),
            egui::vec2(pill_w, pill_h),
        );
        let bg = if is_save {
            p.success
        } else {
            Color32::from_rgba_unmultiplied(28, 32, 40, 236)
        };
        let border = if is_save {
            Color32::from_white_alpha(80)
        } else {
            p.accent_bright
        };
        painter.add(egui::Shape::Rect(
            egui::epaint::Shadow {
                offset: [0, 3],
                blur: 12,
                spread: 0,
                color: Color32::from_black_alpha(110),
            }
            .as_shape(pill_rect, CornerRadius::same(14)),
        ));
        painter.rect_filled(pill_rect, 14.0, bg);
        painter.rect_stroke(
            pill_rect,
            14.0,
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        let ic_rect = Rect::from_center_size(
            egui::pos2(pill_rect.left() + 15.0, pill_rect.center().y),
            egui::vec2(13.0, 13.0),
        );
        draw_ui_icon(painter, ic_rect, UiIcon::Check, Color32::WHITE);
        painter.galley(
            egui::pos2(
                pill_rect.left() + 26.0,
                pill_rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            Color32::WHITE,
        );
    }
}

fn editor_live_text(app: &mut App, ctx: &egui::Context, p: Palette, s: &Strings, view: CanvasView) {
    let zoom = view.transform.px_to_ui;
    let canvas_rect = view.canvas;
    let to_screen = |pt| view.transform.screen(pt);
    let text_layout = edit::TextLayout {
        ctx,
        px_to_ui: zoom,
    };
    app.studio.editor.sync_text_origin(text_layout);
    if let Some(at) = app.studio.editor.text_at {
        let screen_pt = to_screen(at);
        let center_y = app
            .studio
            .editor
            .text_vertical_center(text_layout)
            .map(|cy| to_screen((at.0, cy)).y)
            .unwrap_or(screen_pt.y);
        if canvas_rect
            .expand(40.0)
            .contains(egui::pos2(screen_pt.x, center_y))
        {
            let font_sz = app.studio.editor.text_size() * zoom;
            let c = app.studio.editor.color;
            let ink = Color32::from_rgb(c.r, c.g, c.b);
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
            }) {
                app.studio.editor.commit_text();
            } else {
                let out = studio::live_text_input(
                    ctx,
                    egui::Id::new(("studio_text_edit", app.studio.editor.text_session_id)),
                    screen_pt,
                    canvas_rect,
                    zoom,
                    &mut app.studio.editor.text,
                    font_sz,
                    ink,
                    p.accent_bright,
                    s.text_placeholder(),
                );
                if out.drag_delta_px != (0, 0) {
                    let next_at = (
                        at.0.saturating_add(out.drag_delta_px.0),
                        at.1.saturating_add(out.drag_delta_px.1),
                    );
                    let next_screen = to_screen(next_at);
                    let next_cy = app
                        .studio
                        .editor
                        .text_vertical_center(text_layout)
                        .map(|cy| to_screen((next_at.0, cy.saturating_add(out.drag_delta_px.1))).y)
                        .unwrap_or(next_screen.y);
                    let keep = canvas_rect.expand(20.0);
                    let clamped_x = next_screen.x.clamp(keep.min.x, keep.max.x);
                    let clamped_y = next_cy.clamp(keep.min.y, keep.max.y);
                    let adj_dx = ((clamped_x - next_screen.x) / zoom).round() as i32;
                    let adj_dy = ((clamped_y - next_cy) / zoom).round() as i32;
                    app.studio.editor.translate_active_text(
                        out.drag_delta_px.0 + adj_dx,
                        out.drag_delta_px.1 + adj_dy,
                    );
                    ctx.request_repaint();
                }
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new("studio_text_edit_rect"), out.hit_areas)
                });
                out.ensure_focus(ctx, app.studio.editor.text_at.is_some());
            }
        }
    } else {
        ctx.data_mut(|d| {
            d.remove::<studio::LiveTextHitAreas>(egui::Id::new("studio_text_edit_rect"))
        });
    }
}

/// Paint any part of the currently selected shape that extends outside `img_rect` as a subtle
/// translucent ghost on the surrounding pasteboard, keeping the exported in-canvas portion crisp.
fn paint_selected_overflow_ghost(
    painter: &egui::Painter,
    canvas_rect: Rect,
    img_rect: Rect,
    img_bounds: &Region,
    zoom: f32,
    sel_shape: &Shape,
) {
    const GHOST_OPACITY: f32 = 0.32;
    let vis = img_rect.intersect(canvas_rect);
    if !vis.is_positive() {
        let ghost_painter = painter.with_clip_rect(canvas_rect);
        super::paint_shape_mapped_with_opacity(
            &ghost_painter,
            img_bounds,
            img_rect.min,
            zoom,
            sel_shape,
            None,
            GHOST_OPACITY,
        );
        return;
    }
    let strips = [
        Rect::from_min_max(canvas_rect.min, Pos2::new(canvas_rect.max.x, vis.min.y)),
        Rect::from_min_max(Pos2::new(canvas_rect.min.x, vis.max.y), canvas_rect.max),
        Rect::from_min_max(
            Pos2::new(canvas_rect.min.x, vis.min.y),
            Pos2::new(vis.min.x, vis.max.y),
        ),
        Rect::from_min_max(
            Pos2::new(vis.max.x, vis.min.y),
            Pos2::new(canvas_rect.max.x, vis.max.y),
        ),
    ];
    for strip in strips {
        if strip.is_positive() {
            let ghost_painter = painter.with_clip_rect(strip);
            super::paint_shape_mapped_with_opacity(
                &ghost_painter,
                img_bounds,
                img_rect.min,
                zoom,
                sel_shape,
                None,
                GHOST_OPACITY,
            );
        }
    }
}

fn hit_crop_handle(cr: Region, p: (i32, i32), radius: i32) -> Option<edit::ShapeHandle> {
    let r2 = i64::from(radius.max(4)).pow(2);
    edit::rect_eight_handles(cr)
        .into_iter()
        .find(|(_, (hx, hy))| {
            let dx = i64::from(p.0 - *hx);
            let dy = i64::from(p.1 - *hy);
            dx * dx + dy * dy <= r2
        })
        .map(|(h, _)| h)
}

fn settings_view(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    ui.spacing_mut().item_spacing = egui::vec2(8.0, 14.0);
    let content_w = ui.available_width().min(660.0);
    ui.set_max_width(content_w);

    // Section 1: General
    settings_group(ui, s.sec_general(), p, |ui| {
        setting_row(ui, s.lbl_language(), s.desc_language(), p, |ui| {
            for (lang_opt, title) in [(Lang::En, "English"), (Lang::Tr, "Türkçe")] {
                let active = app.config.lang == lang_opt;
                if compact_btn(
                    ui,
                    None,
                    Some(title),
                    title,
                    true,
                    if active {
                        BtnKind::ActiveTool
                    } else {
                        BtnKind::Subtle
                    },
                    p,
                )
                .clicked()
                    && !active
                {
                    app.config.lang = lang_opt;
                    app.persist();
                }
            }
        });
        row_sep(ui, p);
        setting_row(ui, s.lbl_theme(), s.desc_theme(), p, |ui| {
            for (is_light, ic, title) in [
                (false, UiIcon::Moon, s.theme_dark()),
                (true, UiIcon::Sun, s.theme_light()),
            ] {
                let active = app.config.light_theme == is_light;
                if compact_btn(
                    ui,
                    Some(ic),
                    Some(title),
                    title,
                    true,
                    if active {
                        BtnKind::ActiveTool
                    } else {
                        BtnKind::Subtle
                    },
                    p,
                )
                .clicked()
                    && !active
                {
                    app.config.light_theme = is_light;
                    app.native.set_theme(app.config.light_theme);
                    app.persist();
                }
            }
        });
        row_sep(ui, p);
        let mut startup = app.config.run_at_startup;
        setting_row(ui, s.lbl_startup(), s.desc_startup(), p, |ui| {
            if toggle_switch(ui, &mut startup, s.lbl_startup(), p).changed() {
                match crate::startup::set(startup) {
                    Ok(()) => {
                        app.config.run_at_startup = startup;
                        app.persist();
                    }
                    Err(error) => {
                        tracing::error!(%error, "startup key write failed");
                        app.error = Some(s.err_startup_failed().into());
                    }
                }
            }
        });
    });

    // Section 2: Capture & Shortcut
    settings_group(ui, s.sec_capture(), p, |ui| {
        let rec_capture =
            app.recording_hotkey && app.recording_target == super::HotkeyTarget::Capture;
        let rec_repeat =
            app.recording_hotkey && app.recording_target == super::HotkeyTarget::Repeat;
        let active_hk = app
            .hotkey
            .map(|h| h.label())
            .unwrap_or_else(|| s.none().to_owned());
        let hk_desc = if rec_capture {
            s.hotkey_recording_hint().to_owned()
        } else {
            format!("{} {}", s.active_prefix(), active_hk)
        };
        let mut recorder_rect = None;
        let mut cancel_rect = None;
        setting_row(ui, s.lbl_hotkey(), &hk_desc, p, |ui| {
            if rec_capture {
                let cancel_resp = compact_btn(
                    ui,
                    None,
                    Some(s.cancel()),
                    s.cancel(),
                    true,
                    BtnKind::Subtle,
                    p,
                );
                cancel_rect = Some(cancel_resp.rect);
                if cancel_resp.clicked() {
                    app.cancel_hotkey_recording();
                }

                let text = if app.recording_modifiers != 0 {
                    format!(
                        "{}…",
                        super::Hotkey::modifiers_label(app.recording_modifiers)
                    )
                } else {
                    s.hotkey_press_keys().to_owned()
                };
                let rec_resp = hotkey_recorder_btn(ui, &text, true, true, s.lbl_hotkey(), p);
                recorder_rect = Some(rec_resp.rect);
                if rec_resp.clicked() {
                    app.cancel_hotkey_recording();
                }
            } else {
                let is_default = app.hotkey == Some(super::Hotkey::default());
                if !is_default
                    && compact_btn(
                        ui,
                        None,
                        Some(s.hotkey_reset()),
                        s.hotkey_reset_tip(),
                        !app.applying,
                        BtnKind::Subtle,
                        p,
                    )
                    .on_hover_text(s.hotkey_reset_tip())
                    .clicked()
                {
                    app.apply_hotkey(super::Hotkey::default());
                }

                let text = if app.applying {
                    s.applying().to_owned()
                } else if let Some(hk) = app.hotkey {
                    hk.label()
                } else {
                    s.hotkey_click_to_set().to_owned()
                };
                let rec_resp = hotkey_recorder_btn(
                    ui,
                    &text,
                    false,
                    !app.applying,
                    s.lbl_hotkey(),
                    p,
                )
                .on_hover_text(s.hotkey_record_tip());
                if rec_resp.clicked() {
                    app.begin_hotkey_recording(ui.ctx());
                }
            }
        });
        row_sep(ui, p);
        let active_repeat = app
            .repeat_hotkey
            .map(|h| h.label())
            .unwrap_or_else(|| s.none().to_owned());
        let repeat_desc = if rec_repeat {
            s.hotkey_recording_hint().to_owned()
        } else {
            format!("{} {}", s.active_prefix(), active_repeat)
        };
        setting_row(ui, s.lbl_repeat_hotkey(), &repeat_desc, p, |ui| {
            if rec_repeat {
                let cancel_resp = compact_btn(
                    ui,
                    None,
                    Some(s.cancel()),
                    s.cancel(),
                    true,
                    BtnKind::Subtle,
                    p,
                );
                cancel_rect = Some(cancel_resp.rect);
                if cancel_resp.clicked() {
                    app.cancel_hotkey_recording();
                }
                let text = if app.recording_modifiers != 0 {
                    format!(
                        "{}…",
                        super::Hotkey::modifiers_label(app.recording_modifiers)
                    )
                } else {
                    s.hotkey_press_keys().to_owned()
                };
                let rec_resp =
                    hotkey_recorder_btn(ui, &text, true, true, s.lbl_repeat_hotkey(), p);
                recorder_rect = Some(rec_resp.rect);
                if rec_resp.clicked() {
                    app.cancel_hotkey_recording();
                }
            } else {
                if app.repeat_hotkey.is_some()
                    && compact_btn(
                        ui,
                        None,
                        Some(s.hotkey_clear()),
                        s.hotkey_clear(),
                        !app.applying_repeat,
                        BtnKind::Subtle,
                        p,
                    )
                    .clicked()
                {
                    app.apply_repeat_hotkey(None);
                }
                if app.repeat_hotkey != Some(super::Hotkey::default_repeat())
                    && compact_btn(
                        ui,
                        None,
                        Some(s.hotkey_reset()),
                        s.hotkey_reset(),
                        !app.applying_repeat,
                        BtnKind::Subtle,
                        p,
                    )
                    .clicked()
                {
                    app.apply_repeat_hotkey(Some(super::Hotkey::default_repeat()));
                }
                let text = if app.applying_repeat {
                    s.applying().to_owned()
                } else if let Some(hk) = app.repeat_hotkey {
                    hk.label()
                } else {
                    s.hotkey_click_to_set().to_owned()
                };
                let rec_resp = hotkey_recorder_btn(
                    ui,
                    &text,
                    false,
                    !app.applying_repeat,
                    s.lbl_repeat_hotkey(),
                    p,
                )
                .on_hover_text(s.repeat_last_region_tip());
                if rec_resp.clicked() {
                    app.begin_repeat_hotkey_recording(ui.ctx());
                }
            }
        });
        if app.recording_hotkey
            && ui.ctx().cumulative_frame_nr() > app.recording_started_frame
            && ui.input(|i| i.pointer.primary_pressed())
            && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
        {
            let inside_rec = recorder_rect.is_some_and(|r| r.contains(pos));
            let inside_cancel = cancel_rect.is_some_and(|r| r.contains(pos));
            if !inside_rec && !inside_cancel {
                app.cancel_hotkey_recording();
            }
        }
        row_sep(ui, p);
        setting_row(ui, s.lbl_cursor(), s.desc_cursor(), p, |ui| {
            if toggle_switch(ui, &mut app.config.include_cursor, s.lbl_cursor(), p).changed() {
                app.persist();
            }
        });
        row_sep(ui, p);
        setting_row(ui, s.lbl_magnifier(), s.desc_magnifier(), p, |ui| {
            if toggle_switch(ui, &mut app.config.show_magnifier, s.lbl_magnifier(), p).changed() {
                app.persist();
            }
        });
    });

    // Section 3: Capture Toolbar Customization
    settings_group(ui, s.sec_capture_toolbar(), p, |ui| {
        capture_toolbar_settings_view(app, ui, p, s);
    });

    // Section 4: Storage & Clipboard
    settings_group(ui, s.sec_storage(), p, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(
                RichText::new(s.lbl_save_folder())
                    .size(BODY_SIZE)
                    .color(p.text),
            );
            ui.label(
                RichText::new(s.desc_save_folder())
                    .size(CAPTION_SIZE)
                    .color(p.muted),
            );
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let save_w = compact_btn_width(ui, false, Some(s.save()));
                let folder_w = compact_btn_width(ui, true, Some(s.open_folder()));
                let gap = ui.spacing().item_spacing.x * 2.0;
                let field_w = (ui.available_width() - save_w - folder_w - gap).max(120.0);
                ui.add_sized(
                    [field_w, CONTROL_H],
                    egui::TextEdit::singleline(&mut app.folder_draft)
                        .hint_text(r"Pictures\XScreen")
                        .vertical_align(egui::Align::Center)
                        .margin(Margin::symmetric(8, 4)),
                );
                if compact_btn(
                    ui,
                    None,
                    Some(s.save()),
                    s.save(),
                    true,
                    BtnKind::SolidAccent,
                    p,
                )
                .clicked()
                {
                    app.config.save_dir = app.folder_draft.trim().to_owned();
                    app.persist();
                    app.album.refresh(app.config.save_folder(), ui.ctx(), true);
                }
                if compact_btn(
                    ui,
                    Some(UiIcon::Folder),
                    Some(s.open_folder()),
                    s.open_folder_tip(),
                    true,
                    BtnKind::Subtle,
                    p,
                )
                .clicked()
                {
                    app.native.open_folder(app.config.save_folder().as_deref());
                }
            });
        });
        row_sep(ui, p);
        setting_row(ui, s.lbl_copy_png(), s.desc_copy_png(), p, |ui| {
            if toggle_switch(ui, &mut app.config.copy_png, s.lbl_copy_png(), p).changed() {
                app.persist();
            }
        });
        row_sep(ui, p);
        setting_row(ui, s.lbl_copy_and_save(), s.desc_copy_and_save(), p, |ui| {
            if toggle_switch(ui, &mut app.config.copy_and_save, s.lbl_copy_and_save(), p).changed()
            {
                app.persist();
            }
        });
        row_sep(ui, p);
        setting_row(ui, s.lbl_privacy_mode(), s.desc_privacy_mode(), p, |ui| {
            if toggle_switch(ui, &mut app.config.privacy_mode, s.lbl_privacy_mode(), p).changed() {
                if app.config.privacy_mode {
                    crate::project::clear_recovery();
                    app.recovery_available = false;
                }
                app.persist();
            }
        });
        row_sep(ui, p);
        setting_row(ui, s.lbl_auto_recovery(), s.desc_auto_recovery(), p, |ui| {
            let mut effective = app.config.effective_auto_recovery();
            ui.add_enabled_ui(!app.config.privacy_mode, |ui| {
                if toggle_switch(ui, &mut effective, s.lbl_auto_recovery(), p).changed() {
                    app.config.auto_recovery = effective;
                    if !effective {
                        crate::project::clear_recovery();
                        app.recovery_available = false;
                    }
                    app.persist();
                }
            });
        });
        row_sep(ui, p);
        setting_row(ui, s.lbl_save_original(), s.desc_save_original(), p, |ui| {
            let mut effective = app.config.effective_save_original();
            ui.add_enabled_ui(!app.config.privacy_mode, |ui| {
                if toggle_switch(ui, &mut effective, s.lbl_save_original(), p).changed() {
                    app.config.save_original = effective;
                    app.persist();
                }
            });
        });
    });

    let updates_resp = settings_group(ui, s.sec_updates(), p, |ui| updates_view(app, ui, p, s));
    let tag = update_ui_tag(app);
    if app.last_update_ui_tag.is_some_and(|last| last != tag) {
        app.scroll_updates_frames = 3;
        app.last_update_ui_tag = Some(tag);
    }
    if app.scroll_updates_frames > 0 {
        ui.scroll_to_rect(updates_resp.rect.expand2(egui::vec2(0.0, 20.0)), None);
        app.scroll_updates_frames -= 1;
        if app.scroll_updates_frames > 0 {
            ui.ctx().request_repaint();
        }
    }
}

fn update_ui_tag(app: &App) -> u8 {
    match &app.updater {
        Updater::Idle => 0,
        Updater::Checking(_) => 1,
        Updater::NoRelease => 2,
        Updater::Current => 3,
        Updater::CheckFailed(_) => 4,
        Updater::Available(_, None) => 5,
        Updater::Available(_, Some(_)) => 6,
        Updater::Downloading(_, _, _) => 7,
        Updater::Ready(_) if app.can_install_update() => 8,
        Updater::Ready(_) => 9,
    }
}

fn updates_view(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    use crate::update::{CURRENT_VERSION, RELEASES};

    let label = s.auto_check_updates();
    setting_row(ui, label, s.auto_check_updates_desc(), p, |ui| {
        if toggle_switch(ui, &mut app.config.auto_check_updates, label, p).changed() {
            app.persist();
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    });
    row_sep(ui, p);

    let busy = matches!(
        app.updater,
        Updater::Checking(_) | Updater::Downloading(_, _, _)
    );
    let ready = matches!(app.updater, Updater::Ready(_));
    let can_install = !ready || app.can_install_update();
    let (status, error, notes, download_progress) = match &app.updater {
        Updater::Idle => (None, None, None, None),
        Updater::Checking(_) => (Some(s.update_checking().into()), None, None, None),
        Updater::NoRelease => (Some(s.update_no_release().into()), None, None, None),
        Updater::Current => (Some(s.update_current().into()), None, None, None),
        Updater::CheckFailed(failure) => (None, Some(*failure), None, None),
        Updater::Available(release, failure) => (
            Some(s.update_available(release.tag())),
            *failure,
            Some(release.notes_url()),
            None,
        ),
        Updater::Downloading(release, progress, _) => (
            Some(s.update_downloading(release.tag())),
            None,
            Some(release.notes_url()),
            Some((progress.downloaded(), progress.total(), progress.fraction())),
        ),
        Updater::Ready(staged) => (
            Some(s.update_ready(staged.release().tag())),
            None,
            Some(staged.release().notes_url()),
            None,
        ),
    };

    let download = matches!(app.updater, Updater::Available(_, _));
    let action = if ready {
        s.update_install()
    } else if download {
        s.update_download()
    } else {
        s.update_check()
    };
    let installed = s.update_installed(CURRENT_VERSION);
    let mut activate = false;
    let mut cancel = false;
    let mut recheck = false;
    let controls = |ui: &mut egui::Ui| {
        activate = compact_btn(
            ui,
            None,
            Some(action),
            action,
            !busy && can_install,
            BtnKind::SolidAccent,
            p,
        )
        .clicked();
        if ready {
            let label = s.cancel();
            cancel = compact_btn(ui, None, Some(label), label, true, BtnKind::Subtle, p).clicked();
        } else if download {
            let label = s.update_check();
            recheck = compact_btn(ui, None, Some(label), label, true, BtnKind::Subtle, p).clicked();
        }
    };
    let installed = RichText::new(installed).size(BODY_SIZE).color(p.text);
    if ui.available_width() < 460.0 {
        ui.label(installed);
        ui.horizontal_wrapped(controls);
    } else {
        ui.horizontal(|ui| {
            ui.label(installed);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), controls);
        });
    }
    if let Some(status) = status {
        if let Some((downloaded, total, frac)) = download_progress {
            let progress_label = format_download_progress(downloaded, total, frac);
            if ui.available_width() < 420.0 {
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Spinner::new().size(11.0).color(p.accent_bright));
                    ui.label(RichText::new(status).size(CAPTION_SIZE).color(p.muted));
                });
                ui.label(
                    RichText::new(progress_label)
                        .monospace()
                        .size(CAPTION_SIZE)
                        .color(p.muted),
                );
            } else {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(11.0).color(p.accent_bright));
                    ui.label(RichText::new(status).size(CAPTION_SIZE).color(p.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(progress_label)
                                .monospace()
                                .size(CAPTION_SIZE)
                                .color(p.muted),
                        );
                    });
                });
            }
            update_progress_bar(ui, frac, p);
        } else {
            ui.horizontal_wrapped(|ui| {
                if busy {
                    ui.add(egui::Spinner::new().size(11.0).color(p.accent_bright));
                }
                ui.label(RichText::new(status).size(CAPTION_SIZE).color(p.muted));
            });
        }
    }
    if let Some(error) = error {
        ui.label(
            RichText::new(s.update_failure(error))
                .size(CAPTION_SIZE)
                .color(p.err),
        );
    }
    if !can_install {
        ui.label(
            RichText::new(s.update_blocked())
                .size(CAPTION_SIZE)
                .color(p.muted),
        );
        if !app.capture_exports.is_empty() {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    if let Some(url) = notes {
        ui.hyperlink_to(RichText::new(s.update_notes()).size(CAPTION_SIZE), url);
    } else if error.is_some() {
        ui.hyperlink_to(
            RichText::new(s.update_releases()).size(CAPTION_SIZE),
            RELEASES,
        );
    }
    if recheck {
        app.check_for_updates(ui.ctx());
    } else if cancel {
        app.updater.cancel_ready();
    } else if activate {
        if ready {
            app.install_requested = true;
        } else if download {
            app.updater.download(ui.ctx());
        } else {
            app.check_for_updates(ui.ctx());
        }
    }
    if recheck || cancel || activate {
        app.scroll_updates_frames = 3;
        app.last_update_ui_tag = Some(update_ui_tag(app));
    }
}

fn format_download_progress(downloaded: u64, total: u64, frac: f32) -> String {
    let pct = (frac.clamp(0.0, 1.0) * 100.0).round() as u32;
    if total >= 1024 * 1024 {
        let mb = 1024.0 * 1024.0;
        format!(
            "{pct}%  ·  {:.1} / {:.1} MB",
            downloaded as f64 / mb,
            total as f64 / mb
        )
    } else if total > 0 {
        format!(
            "{pct}%  ·  {} / {} KB",
            downloaded / 1024,
            total.div_ceil(1024)
        )
    } else {
        format!("{pct}%")
    }
}

fn update_progress_bar(ui: &mut egui::Ui, fraction: f32, p: Palette) {
    let frac = fraction.clamp(0.0, 1.0);
    let width = ui.available_width().max(48.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 7.0), egui::Sense::hover());
    let radius = 3.5;
    let track_fill = if p.light { p.bg } else { p.canvas };
    ui.painter().rect_filled(rect, radius, track_fill);
    let fill_w = rect.width() * frac;
    if fill_w > 0.5 {
        let fill_rect = Rect::from_min_size(
            rect.min,
            egui::vec2(fill_w.max(radius * 2.0).min(rect.width()), rect.height()),
        );
        ui.painter().rect_filled(fill_rect, radius, p.accent_bright);
    }
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );
    resp.widget_info(|| {
        egui::WidgetInfo::slider(false, (frac * 100.0).round() as f64, "Download progress")
    });
}

fn hotkey_recorder_btn(
    ui: &mut egui::Ui,
    text: &str,
    recording: bool,
    enabled: bool,
    a11y: &str,
    p: Palette,
) -> egui::Response {
    let font = egui::FontId::proportional(LABEL_SIZE);
    let fg = if enabled { p.text } else { p.muted };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let dot_space = if recording { 14.0 } else { 0.0 };
    let w = (galley.size().x + 24.0 + dot_space).max(152.0);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, CONTROL_H), sense);
    let hovered = enabled && resp.hovered();

    let (fill, stroke) = if !enabled {
        (
            with_alpha(p.panel, 140),
            Stroke::new(1.0_f32, with_alpha(p.line, 140)),
        )
    } else if recording {
        (p.select, Stroke::new(1.5_f32, p.accent_bright))
    } else if hovered {
        (p.hover, Stroke::new(1.0_f32, p.accent_bright))
    } else {
        (p.panel, Stroke::new(1.0_f32, p.line))
    };

    ui.painter().rect_filled(rect, RADIUS_SM, fill);
    ui.painter()
        .rect_stroke(rect, RADIUS_SM, stroke, egui::StrokeKind::Inside);

    let total_w = galley.size().x + dot_space;
    let start_x = rect.center().x - total_w * 0.5;
    if recording {
        ui.painter().circle_filled(
            egui::pos2(start_x + 4.0, rect.center().y),
            3.0,
            p.accent_bright,
        );
    }
    ui.painter().galley(
        egui::pos2(start_x + dot_space, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );

    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, a11y));
    if enabled && hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    focus_ring(ui, &resp, p);
    resp
}

fn settings_group(
    ui: &mut egui::Ui,
    heading: &str,
    p: Palette,
    body: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(
            RichText::new(heading)
                .size(SECTION_SIZE)
                .strong()
                .color(p.text),
        );
        egui::Frame::NONE
            .fill(p.bar)
            .stroke(Stroke::new(1.0_f32, p.line))
            .corner_radius(CornerRadius::same(RADIUS_MD_U8))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                body(ui);
            });
    })
    .response
}

fn setting_row(
    ui: &mut egui::Ui,
    title: &str,
    desc: &str,
    p: Palette,
    controls_rtl: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() < 460.0 {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(RichText::new(title).size(BODY_SIZE).color(p.text));
            ui.label(RichText::new(desc).size(CAPTION_SIZE).color(p.muted));
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                controls_rtl(ui);
            });
        });
    } else {
        ui.horizontal(|ui| {
            let left_w = (ui.available_width() * 0.50).max(160.0);
            ui.allocate_ui_with_layout(
                egui::vec2(left_w, CONTROL_H + 8.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(title).size(BODY_SIZE).color(p.text));
                    ui.label(RichText::new(desc).size(CAPTION_SIZE).color(p.muted));
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                controls_rtl(ui);
            });
        });
    }
}

fn row_sep(ui: &mut egui::Ui, p: Palette) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 5.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, p.line),
    );
}

fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, a11y: &str, p: Palette) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(36.0, 20.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let anim = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let track = lerp_color(p.panel, p.accent, anim);
    let border = if *on {
        p.accent_bright
    } else if resp.hovered() {
        p.muted
    } else {
        p.line
    };
    ui.painter().rect_filled(rect, 10.0, track);
    ui.painter().rect_stroke(
        rect,
        10.0,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let knob_x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), anim);
    ui.painter()
        .circle_filled(egui::pos2(knob_x, rect.center().y), 6.8, Color32::WHITE);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, a11y));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    focus_ring(ui, &resp, p);
    resp
}

fn theme_switch(ui: &mut egui::Ui, light: &mut bool, a11y: &str, p: Palette) -> egui::Response {
    let (slot, mut resp) = ui.allocate_exact_size(egui::vec2(48.0, CONTROL_H), egui::Sense::click());
    if resp.clicked() {
        *light = !*light;
        resp.mark_changed();
    }
    let rect = Rect::from_center_size(slot.center(), egui::vec2(48.0, 24.0));
    let anim = ui.ctx().animate_bool_with_time(resp.id, *light, 0.14);
    let track_fill = if p.light {
        Color32::from_rgb(228, 232, 240)
    } else {
        Color32::from_rgb(24, 26, 31)
    };
    let track_border = if resp.hovered() { p.muted } else { p.line };
    ui.painter().rect_filled(rect, 12.0, track_fill);
    ui.painter().rect_stroke(
        rect,
        12.0,
        Stroke::new(1.0_f32, track_border),
        egui::StrokeKind::Inside,
    );

    let moon_center = egui::pos2(rect.left() + 12.0, rect.center().y);
    let sun_center = egui::pos2(rect.right() - 12.0, rect.center().y);
    let knob_x = egui::lerp(moon_center.x..=sun_center.x, anim);
    let knob_center = egui::pos2(knob_x, rect.center().y);
    let (knob_fill, knob_stroke) = if p.light {
        (Color32::WHITE, Color32::from_rgb(196, 203, 214))
    } else {
        (
            Color32::from_rgb(56, 62, 74),
            Color32::from_rgb(80, 88, 104),
        )
    };
    ui.painter().circle_filled(knob_center, 9.0, knob_fill);
    ui.painter().circle_stroke(knob_center, 9.0, Stroke::new(1.0_f32, knob_stroke));

    let moon_color = if !*light {
        Color32::from_rgb(198, 220, 255)
    } else {
        Color32::from_rgba_unmultiplied(82, 88, 102, 145)
    };
    let sun_color = if *light {
        Color32::from_rgb(217, 134, 16)
    } else {
        Color32::from_rgba_unmultiplied(150, 157, 168, 130)
    };
    let icon_sz = 13.5;
    crate::icons::paint_glyph(
        ui.painter(),
        Rect::from_center_size(moon_center, Vec2::splat(icon_sz)),
        icon_sz,
        crate::icons::Glyph::Moon,
        moon_color,
    );
    crate::icons::paint_glyph(
        ui.painter(),
        Rect::from_center_size(sun_center, Vec2::splat(icon_sz)),
        icon_sz,
        crate::icons::Glyph::Sun,
        sun_color,
    );

    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *light, a11y));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    focus_ring(ui, &resp, p);
    resp
}

fn format_modified(modified: SystemTime, s: &Strings) -> String {
    let Ok(elapsed) = modified.elapsed() else {
        return s.time_now().into();
    };
    let secs = elapsed.as_secs();
    if secs < 60 {
        s.time_now().into()
    } else if secs < 3600 {
        s.time_mins_ago(secs / 60)
    } else if secs < 86_400 {
        s.time_hours_ago(secs / 3600)
    } else if secs < 30 * 86_400 {
        s.time_days_ago(secs / 86_400)
    } else {
        s.time_months_ago(secs / (30 * 86_400))
    }
}

fn file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

fn draw_capture_item_icon(
    painter: &egui::Painter,
    rect: Rect,
    item: CaptureToolItem,
    ink: Color32,
    muted_swatch: bool,
) {
    use crate::icons::Glyph;
    let size = rect.width().min(rect.height());
    let glyph = match item {
        CaptureToolItem::Select => Glyph::Select,
        CaptureToolItem::Arrow => Glyph::Arrow,
        CaptureToolItem::Line => Glyph::Line,
        CaptureToolItem::Shapes => Glyph::Rect,
        CaptureToolItem::Pen => Glyph::Pen,
        CaptureToolItem::Marker => Glyph::Marker,
        CaptureToolItem::Text => Glyph::Text,
        CaptureToolItem::Number => Glyph::Number,
        CaptureToolItem::Blur => Glyph::Blur,
        CaptureToolItem::Color => {
            let sw = (size * 0.72).clamp(6.0, 12.0);
            let sw_rect = Rect::from_center_size(rect.center(), egui::vec2(sw, sw));
            let fill = if muted_swatch {
                with_alpha(Color32::from_rgb(229, 83, 75), 110)
            } else {
                Color32::from_rgb(229, 83, 75)
            };
            painter.rect_filled(sw_rect, 2.0, fill);
            painter.rect_stroke(
                sw_rect,
                2.0,
                Stroke::new(1.0_f32, with_alpha(ink, 170)),
                egui::StrokeKind::Inside,
            );
            return;
        }
        CaptureToolItem::Undo => Glyph::Undo,
        CaptureToolItem::Redo => Glyph::Redo,
        CaptureToolItem::Studio => Glyph::Studio,
        CaptureToolItem::Pin => Glyph::Pin,
        CaptureToolItem::Copy => Glyph::Copy,
        CaptureToolItem::Save => Glyph::Save,
        CaptureToolItem::Close => Glyph::Close,
    };
    crate::icons::paint_glyph(painter, rect, size, glyph, ink);
}

fn corner_label(corner: ToolbarCorner, s: &Strings) -> &'static str {
    match corner {
        ToolbarCorner::TopLeft => s.toolbar_corner_tl(),
        ToolbarCorner::TopRight => s.toolbar_corner_tr(),
        ToolbarCorner::BottomLeft => s.toolbar_corner_bl(),
        ToolbarCorner::BottomRight => s.toolbar_corner_br(),
    }
}

fn capture_toolbar_settings_view(app: &mut App, ui: &mut egui::Ui, p: Palette, s: &Strings) {
    let mut changed = false;

    // Header description + quick L-Layout preset & Reset actions
    let is_l_preset = app.config.capture_toolbar
        == CaptureToolbarConfig::l_layout(app.config.capture_toolbar.corner);
    let is_default = app.config.capture_toolbar.is_default();
    let mut actions_ui = |ui: &mut egui::Ui, changed: &mut bool| {
        if compact_btn(
            ui,
            Some(UiIcon::Refresh),
            Some(s.toolbar_reset()),
            s.toolbar_reset_tip(),
            !is_default,
            BtnKind::Subtle,
            p,
        )
        .on_hover_text(s.toolbar_reset_tip())
        .clicked()
        {
            app.config.capture_toolbar.reset();
            *changed = true;
        }
        if compact_btn(
            ui,
            None,
            Some(s.toolbar_preset_l()),
            s.toolbar_preset_l_tip(),
            true,
            if is_l_preset {
                BtnKind::ActiveTool
            } else {
                BtnKind::Subtle
            },
            p,
        )
        .on_hover_text(s.toolbar_preset_l_tip())
        .clicked()
        {
            let corner = app.config.capture_toolbar.corner;
            app.config.capture_toolbar = CaptureToolbarConfig::l_layout(corner);
            *changed = true;
        }
    };

    if ui.available_width() < 460.0 {
        ui.label(
            RichText::new(s.desc_capture_toolbar())
                .size(CAPTION_SIZE)
                .color(p.muted),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            actions_ui(ui, &mut changed);
        });
    } else {
        ui.horizontal(|ui| {
            let desc_w = (ui.available_width() - 190.0).max(160.0);
            ui.allocate_ui_with_layout(
                egui::vec2(desc_w, CONTROL_H + 4.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.desc_capture_toolbar())
                                .size(CAPTION_SIZE)
                                .color(p.muted),
                        )
                        .wrap(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                actions_ui(ui, &mut changed);
            });
        });
    }

    // Live interactive corner + horizontal/vertical bar preview
    if capture_toolbar_preview(ui, &mut app.config.capture_toolbar, p, s) {
        changed = true;
    }

    // Explicit corner selector row
    setting_row(
        ui,
        s.toolbar_corner_label(),
        if app.config.capture_toolbar.is_empty() {
            s.toolbar_all_hidden_hint()
        } else {
            s.toolbar_preview_hint()
        },
        p,
        |ui| {
            for &corner in ToolbarCorner::ALL.iter().rev() {
                let title = corner_label(corner, s);
                let active = app.config.capture_toolbar.corner == corner;
                if compact_btn(
                    ui,
                    None,
                    Some(title),
                    title,
                    true,
                    if active {
                        BtnKind::ActiveTool
                    } else {
                        BtnKind::Subtle
                    },
                    p,
                )
                .clicked()
                    && !active
                {
                    app.config.capture_toolbar.corner = corner;
                    changed = true;
                }
            }
        },
    );

    row_sep(ui, p);

    // Per-tool Horizontal / Vertical / Hidden controls
    if render_toolbar_item_group(
        ui,
        s.toolbar_group_annotations(),
        &CaptureToolItem::ANNOTATION_ITEMS,
        &mut app.config.capture_toolbar,
        p,
        s,
    ) {
        changed = true;
    }
    ui.add_space(4.0);
    if render_toolbar_item_group(
        ui,
        s.toolbar_group_actions(),
        &CaptureToolItem::ACTION_ITEMS,
        &mut app.config.capture_toolbar,
        p,
        s,
    ) {
        changed = true;
    }

    if changed {
        app.persist();
    }
}

fn capture_toolbar_preview(
    ui: &mut egui::Ui,
    tb: &mut CaptureToolbarConfig,
    p: Palette,
    s: &Strings,
) -> bool {
    let mut changed = false;
    let avail_w = ui.available_width().max(240.0);
    let preview_h = 196.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, preview_h), egui::Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);

    // Darkened screen backdrop
    let backdrop = if p.light {
        Color32::from_rgb(196, 202, 212)
    } else {
        Color32::from_rgb(16, 17, 20)
    };
    painter.rect_filled(rect, RADIUS_MD, backdrop);
    painter.rect_stroke(
        rect,
        RADIUS_MD,
        Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );

    // Selection box centered inside the preview
    let sel_w = (avail_w * 0.44).clamp(132.0, 240.0);
    let sel_h = 112.0;
    let sel = Rect::from_center_size(rect.center(), egui::vec2(sel_w, sel_h));

    let sel_fill = if p.light {
        Color32::from_rgb(244, 246, 250)
    } else {
        Color32::from_rgb(42, 46, 54)
    };
    painter.rect_filled(sel, 0.0, sel_fill);

    // Subtle decorative silhouette inside the simulated screenshot
    let ridge_col = if p.light {
        Color32::from_rgba_unmultiplied(120, 134, 152, 42)
    } else {
        Color32::from_rgba_unmultiplied(210, 220, 235, 22)
    };
    let ridge = [
        egui::pos2(sel.left() + 8.0, sel.bottom() - 8.0),
        egui::pos2(
            sel.left() + sel.width() * 0.30,
            sel.top() + sel.height() * 0.44,
        ),
        egui::pos2(
            sel.left() + sel.width() * 0.48,
            sel.top() + sel.height() * 0.62,
        ),
        egui::pos2(
            sel.left() + sel.width() * 0.68,
            sel.top() + sel.height() * 0.30,
        ),
        egui::pos2(sel.right() - 8.0, sel.bottom() - 8.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        vec![ridge[0], ridge[1], ridge[2]],
        ridge_col,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![ridge[0], ridge[2], ridge[3], ridge[4]],
        ridge_col,
        Stroke::NONE,
    ));

    // Selection outline
    let border_col = if p.light {
        Color32::from_rgb(44, 52, 64)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 220)
    };
    painter.rect_stroke(
        sel,
        0.0,
        Stroke::new(1.0_f32, border_col),
        egui::StrokeKind::Inside,
    );

    // Tiny dimension badge opposite the chosen corner's vertical edge
    let badge_w = 50.0;
    let badge_h = 15.0;
    let badge_pos = match tb.corner {
        ToolbarCorner::BottomRight => egui::pos2(sel.left(), sel.top() - badge_h - 5.0),
        ToolbarCorner::BottomLeft => egui::pos2(sel.right() - badge_w, sel.top() - badge_h - 5.0),
        ToolbarCorner::TopRight => egui::pos2(sel.left(), sel.bottom() + 5.0),
        ToolbarCorner::TopLeft => egui::pos2(sel.right() - badge_w, sel.bottom() + 5.0),
    };
    let badge_rect = Rect::from_min_size(badge_pos, egui::vec2(badge_w, badge_h));
    painter.rect_filled(badge_rect, 3.0, p.bar);
    painter.rect_stroke(
        badge_rect,
        3.0,
        Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );
    painter.text(
        badge_rect.center(),
        egui::Align2::CENTER_CENTER,
        "497×520",
        egui::FontId::monospace(9.0),
        p.muted,
    );

    // Mini Horizontal Bar preview
    let gap = 6.0;
    if !tb.horizontal.is_empty() {
        let count = tb.horizontal.len();
        let max_w = (rect.width() - 16.0).max(60.0);
        let pad = 3.0;
        let cell = ((max_w - pad * 2.0) / count as f32).clamp(11.0, 15.0);
        let bar_w = (count as f32 * cell + pad * 2.0).min(max_w);
        let bar_h = 20.0;
        let hy = if tb.corner.is_bottom() {
            sel.bottom() + gap
        } else {
            sel.top() - gap - bar_h
        };
        let hx = if tb.corner.is_right() {
            (sel.right() - bar_w).clamp(rect.left() + 6.0, rect.right() - bar_w - 6.0)
        } else {
            sel.left()
                .clamp(rect.left() + 6.0, rect.right() - bar_w - 6.0)
        };
        let h_rect = Rect::from_min_size(egui::pos2(hx, hy), egui::vec2(bar_w, bar_h));
        painter.rect_filled(h_rect, 4.0, p.bar);
        painter.rect_stroke(
            h_rect,
            4.0,
            Stroke::new(1.0_f32, p.accent_bright),
            egui::StrokeKind::Inside,
        );
        let icon_sz = (cell - 3.0).clamp(8.5, 11.5);
        for (i, &item) in tb.horizontal.iter().enumerate() {
            let cx = h_rect.left() + pad + (i as f32 + 0.5) * cell;
            let cell_r = Rect::from_center_size(
                egui::pos2(cx, h_rect.center().y),
                egui::vec2(icon_sz, icon_sz),
            );
            let ink = if item == CaptureToolItem::Copy {
                let pill = Rect::from_center_size(
                    egui::pos2(cx, h_rect.center().y),
                    egui::vec2(cell - 1.0, bar_h - 4.0),
                );
                painter.rect_filled(pill, 2.5, p.accent);
                p.accent_fg
            } else {
                p.text
            };
            draw_capture_item_icon(&painter, cell_r, item, ink, false);
        }
    }

    // Mini Vertical Bar preview
    if !tb.vertical.is_empty() {
        let count = tb.vertical.len();
        let max_h = (sel_h + 32.0).min(rect.height() - 12.0).max(52.0);
        let pad = 3.0;
        let cell = ((max_h - pad * 2.0) / count as f32).clamp(9.0, 14.0);
        let bar_h = (count as f32 * cell + pad * 2.0).min(rect.height() - 12.0);
        let bar_w = 20.0;
        let vx = if tb.corner.is_right() {
            sel.right() + gap
        } else {
            sel.left() - gap - bar_w
        };
        let vy = if tb.corner.is_bottom() {
            (sel.bottom() - bar_h).clamp(rect.top() + 6.0, rect.bottom() - bar_h - 6.0)
        } else {
            sel.top()
                .clamp(rect.top() + 6.0, rect.bottom() - bar_h - 6.0)
        };
        let v_rect = Rect::from_min_size(egui::pos2(vx, vy), egui::vec2(bar_w, bar_h));
        painter.rect_filled(v_rect, 4.0, p.bar);
        painter.rect_stroke(
            v_rect,
            4.0,
            Stroke::new(1.0_f32, p.accent_bright),
            egui::StrokeKind::Inside,
        );
        let icon_sz = (cell - 2.0).clamp(8.0, 11.0);
        for (i, &item) in tb.vertical.iter().enumerate() {
            let cy = v_rect.top() + pad + (i as f32 + 0.5) * cell;
            let cell_r = Rect::from_center_size(
                egui::pos2(v_rect.center().x, cy),
                egui::vec2(icon_sz, icon_sz),
            );
            let ink = if item == CaptureToolItem::Copy {
                let pill = Rect::from_center_size(
                    egui::pos2(v_rect.center().x, cy),
                    egui::vec2(bar_w - 4.0, cell - 1.0),
                );
                painter.rect_filled(pill, 2.5, p.accent);
                p.accent_fg
            } else {
                p.text
            };
            draw_capture_item_icon(&painter, cell_r, item, ink, false);
        }
    }

    // Interactive 4 corner anchor targets directly on the selection rectangle
    let corners = [
        (ToolbarCorner::TopLeft, sel.left_top(), (1.0_f32, 1.0_f32)),
        (
            ToolbarCorner::TopRight,
            sel.right_top(),
            (-1.0_f32, 1.0_f32),
        ),
        (
            ToolbarCorner::BottomLeft,
            sel.left_bottom(),
            (1.0_f32, -1.0_f32),
        ),
        (
            ToolbarCorner::BottomRight,
            sel.right_bottom(),
            (-1.0_f32, -1.0_f32),
        ),
    ];
    for (corner, pt, (dx, dy)) in corners {
        let hit_rect = Rect::from_center_size(pt, egui::vec2(24.0, 24.0));
        let id = ui.id().with(("tb_corner", corner.code()));
        let resp = ui.interact(hit_rect, id, egui::Sense::click());
        let active = tb.corner == corner;
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let tip = corner_label(corner, s);
        let resp = resp.on_hover_text(tip);
        if resp.clicked() && !active {
            tb.corner = corner;
            changed = true;
        }
        let arm = 8.0;
        let col = if active {
            p.accent_bright
        } else if hovered {
            p.text
        } else {
            with_alpha(p.muted, 190)
        };
        let stroke = Stroke::new(if active { 2.2_f32 } else { 1.5_f32 }, col);
        painter.line_segment([pt, pt + egui::vec2(dx * arm, 0.0)], stroke);
        painter.line_segment([pt, pt + egui::vec2(0.0, dy * arm)], stroke);
        let dot_r = if active {
            4.2
        } else if hovered {
            3.6
        } else {
            2.8
        };
        painter.circle_filled(pt, dot_r, if active { p.accent } else { p.bar });
        painter.circle_stroke(pt, dot_r, Stroke::new(1.4_f32, col));
    }

    changed
}

fn render_toolbar_item_group(
    ui: &mut egui::Ui,
    heading: &str,
    items: &[CaptureToolItem],
    tb: &mut CaptureToolbarConfig,
    p: Palette,
    s: &Strings,
) -> bool {
    let mut changed = false;
    ui.label(
        RichText::new(heading)
            .size(LABEL_SIZE)
            .strong()
            .color(p.muted),
    );
    let avail_w = ui.available_width();
    let two_cols = avail_w >= 500.0;
    let col_gap = 8.0;
    let col_w = if two_cols {
        (avail_w - col_gap) * 0.5
    } else {
        avail_w
    };

    if two_cols {
        for pair in items.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = col_gap;
                if toolbar_item_row(ui, pair[0], col_w, tb, p, s) {
                    changed = true;
                }
                if let Some(&second) = pair.get(1)
                    && toolbar_item_row(ui, second, col_w, tb, p, s)
                {
                    changed = true;
                }
            });
        }
    } else {
        for &item in items {
            if toolbar_item_row(ui, item, col_w, tb, p, s) {
                changed = true;
            }
        }
    }
    changed
}

fn toolbar_item_row(
    ui: &mut egui::Ui,
    item: CaptureToolItem,
    width: f32,
    tb: &mut CaptureToolbarConfig,
    p: Palette,
    s: &Strings,
) -> bool {
    let mut changed = false;
    let current = tb.slot(item);
    let hidden = current == ToolbarSlot::Hidden;
    let row_h = 28.0;

    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(width, row_h), egui::Sense::hover());
    let bg = if hidden {
        with_alpha(p.panel, 130)
    } else {
        p.panel
    };
    ui.painter().rect_filled(row_rect, RADIUS_SM, bg);
    ui.painter().rect_stroke(
        row_rect,
        RADIUS_SM,
        Stroke::new(1.0_f32, with_alpha(p.line, if hidden { 150 } else { 255 })),
        egui::StrokeKind::Inside,
    );

    let icon_rect = Rect::from_center_size(
        egui::pos2(row_rect.left() + 14.0, row_rect.center().y),
        egui::vec2(14.0, 14.0),
    );
    let ink = if hidden {
        with_alpha(p.muted, 150)
    } else {
        p.text
    };
    draw_capture_item_icon(ui.painter(), icon_rect, item, ink, hidden);

    // 3-way segmented control on the right: Horiz | Vert | Hide
    let seg_labels = [
        (ToolbarSlot::Horizontal, s.toolbar_slot_horizontal()),
        (ToolbarSlot::Vertical, s.toolbar_slot_vertical()),
        (ToolbarSlot::Hidden, s.toolbar_slot_hidden()),
    ];
    let seg_w = 39.0;
    let seg_h = 20.0;
    let total_seg_w = seg_w * 3.0;
    let seg_left = row_rect.right() - total_seg_w - 5.0;
    let seg_top = row_rect.center().y - seg_h * 0.5;

    // Label clipped safely to the left of the segmented control
    let label_left = row_rect.left() + 27.0;
    let label_right = (seg_left - 6.0).max(label_left + 12.0);
    let label_clip = Rect::from_min_max(
        egui::pos2(label_left, row_rect.top()),
        egui::pos2(label_right, row_rect.bottom()),
    );
    let label = s.capture_item_label(item);
    ui.painter().with_clip_rect(label_clip).text(
        egui::pos2(label_left, row_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(LABEL_SIZE),
        ink,
    );

    let pill_rect = Rect::from_min_size(
        egui::pos2(seg_left, seg_top),
        egui::vec2(total_seg_w, seg_h),
    );
    ui.painter().rect_filled(pill_rect, RADIUS_SM, p.bar);

    for (idx, (slot, text)) in seg_labels.into_iter().enumerate() {
        let cell_rect = Rect::from_min_size(
            egui::pos2(seg_left + idx as f32 * seg_w, seg_top),
            egui::vec2(seg_w, seg_h),
        );
        let id = ui.id().with(("tb_slot", item.code(), idx));
        let resp = ui.interact(cell_rect, id, egui::Sense::click());
        let active = current == slot;
        let hovered = resp.hovered();
        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let corner_r = match idx {
            0 => CornerRadius {
                nw: RADIUS_SM_U8,
                sw: RADIUS_SM_U8,
                ne: 0,
                se: 0,
            },
            2 => CornerRadius {
                nw: 0,
                sw: 0,
                ne: RADIUS_SM_U8,
                se: RADIUS_SM_U8,
            },
            _ => CornerRadius::ZERO,
        };
        let (fill, fg) = if active {
            if slot == ToolbarSlot::Hidden {
                (p.err_soft, p.err)
            } else {
                (p.accent, p.accent_fg)
            }
        } else if hovered {
            (p.hover, p.text)
        } else {
            (Color32::TRANSPARENT, p.muted)
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(cell_rect, corner_r, fill);
        }
        if idx > 0 {
            ui.painter().line_segment(
                [
                    egui::pos2(cell_rect.left(), cell_rect.top() + 2.0),
                    egui::pos2(cell_rect.left(), cell_rect.bottom() - 2.0),
                ],
                Stroke::new(1.0_f32, p.line),
            );
        }
        ui.painter().text(
            cell_rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(CAPTION_SIZE),
            fg,
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                true,
                active,
                format!("{label}: {text}"),
            )
        });
        focus_ring(ui, &resp, p);
        if resp.clicked() && !active {
            tb.set_slot(item, slot);
            changed = true;
        }
    }

    ui.painter().rect_stroke(
        pill_rect,
        RADIUS_SM,
        Stroke::new(1.0_f32, p.line),
        egui::StrokeKind::Inside,
    );

    changed
}
