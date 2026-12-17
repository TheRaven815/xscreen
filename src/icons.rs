use eframe::egui::{self, Color32, ColorImage, Rect, TextureHandle, TextureOptions};
use std::f32::consts::PI;

/// Unified icon catalog designed on a 24×24 optical grid (Lucide/Tabler proportions)
/// and rasterized per-DPI via exact signed-distance anti-aliasing into a cached
/// premultiplied-alpha texture atlas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum Glyph {
    Select = 0,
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
    BlurSoft,
    BlurMosaic,
    BlurHeavy,
    Undo,
    Redo,
    Delete,
    Studio,
    Copy,
    Save,
    Pin,
    Close,
    Check,
    Sun,
    Moon,
    Refresh,
}

impl Glyph {
    pub const ALL: [Self; 26] = [
        Self::Select,
        Self::Arrow,
        Self::Line,
        Self::Rect,
        Self::Ellipse,
        Self::Triangle,
        Self::Pen,
        Self::Marker,
        Self::Text,
        Self::Number,
        Self::Blur,
        Self::BlurSoft,
        Self::BlurMosaic,
        Self::BlurHeavy,
        Self::Undo,
        Self::Redo,
        Self::Delete,
        Self::Studio,
        Self::Copy,
        Self::Save,
        Self::Pin,
        Self::Close,
        Self::Check,
        Self::Sun,
        Self::Moon,
        Self::Refresh,
    ];
}

#[derive(Clone, Copy)]
struct Pt(f32, f32);

impl Pt {
    #[inline]
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1)
    }
    #[inline]
    fn dot(self, o: Self) -> f32 {
        self.0 * o.0 + self.1 * o.1
    }
    #[inline]
    fn len(self) -> f32 {
        self.0.hypot(self.1)
    }
}

enum Shape {
    Line(Pt, Pt),
    Polyline { pts: Vec<Pt>, closed: bool },
    Circle { c: Pt, r: f32 },
    RoundRect { x0: f32, y0: f32, x1: f32, y1: f32, r: f32 },
    Poly(Vec<Pt>),
    HalfPlaneRight { x: f32 },
}

enum Op {
    Stroke { shape: Shape, width: f32, alpha: f32 },
    Fill { shape: Shape, alpha: f32 },
    Cutout { shape: Shape },
    ClipFill { clip: Shape, fill: Shape, alpha: f32 },
    ClipStroke { clip: Shape, shape: Shape, width: f32, alpha: f32 },
}

fn sd_segment(p: Pt, a: Pt, b: Pt) -> f32 {
    let pa = p.sub(a);
    let ba = b.sub(a);
    let denom = ba.dot(ba);
    let h = if denom > 1e-8 {
        (pa.dot(ba) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Pt(pa.0 - ba.0 * h, pa.1 - ba.1 * h).len()
}

fn sd_round_rect(p: Pt, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let bx = ((x1 - x0) * 0.5).max(0.0);
    let by = ((y1 - y0) * 0.5).max(0.0);
    let rr = r.min(bx).min(by);
    let qx = (p.0 - cx).abs() - (bx - rr);
    let qy = (p.1 - cy).abs() - (by - rr);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rr
}

fn sd_polygon(p: Pt, pts: &[Pt]) -> f32 {
    let n = pts.len();
    if n < 3 {
        return 1e6;
    }
    let mut d = 1e12_f32;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let a = pts[i];
        let b = pts[j];
        let seg = sd_segment(p, a, b);
        if seg < d {
            d = seg;
        }
        let cond_y = (a.1 > p.1) != (b.1 > p.1);
        if cond_y {
            let x_int = a.0 + (p.1 - a.1) * (b.0 - a.0) / (b.1 - a.1);
            if p.0 < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    if inside { -d } else { d }
}

impl Shape {
    fn sd_fill(&self, p: Pt) -> f32 {
        match self {
            Self::Circle { c, r } => p.sub(*c).len() - *r,
            Self::RoundRect { x0, y0, x1, y1, r } => sd_round_rect(p, *x0, *y0, *x1, *y1, *r),
            Self::Poly(pts) => sd_polygon(p, pts),
            Self::HalfPlaneRight { x } => *x - p.0,
            Self::Line(a, b) => sd_segment(p, *a, *b),
            Self::Polyline { pts, closed } => {
                if *closed && pts.len() >= 3 {
                    sd_polygon(p, pts)
                } else {
                    self.sd_curve(p)
                }
            }
        }
    }

    fn sd_curve(&self, p: Pt) -> f32 {
        match self {
            Self::Line(a, b) => sd_segment(p, *a, *b),
            Self::Polyline { pts, closed } => {
                if pts.len() < 2 {
                    return 1e6;
                }
                let mut d = 1e12_f32;
                for pair in pts.windows(2) {
                    d = d.min(sd_segment(p, pair[0], pair[1]));
                }
                if *closed {
                    d = d.min(sd_segment(p, *pts.last().unwrap(), pts[0]));
                }
                d
            }
            Self::Circle { c, r } => (p.sub(*c).len() - *r).abs(),
            Self::RoundRect { x0, y0, x1, y1, r } => sd_round_rect(p, *x0, *y0, *x1, *y1, *r).abs(),
            Self::Poly(pts) => {
                if pts.len() < 2 {
                    return 1e6;
                }
                let mut d = 1e12_f32;
                for pair in pts.windows(2) {
                    d = d.min(sd_segment(p, pair[0], pair[1]));
                }
                d.min(sd_segment(p, *pts.last().unwrap(), pts[0]))
            }
            Self::HalfPlaneRight { x } => (p.0 - *x).abs(),
        }
    }
}

#[inline]
fn cov_from_sd(sd: f32, aa: f32) -> f32 {
    ((0.5 * aa - sd) / aa).clamp(0.0, 1.0)
}

fn eval_ops(ops: &[Op], p: Pt, aa: f32) -> f32 {
    let mut cov = 0.0_f32;
    for op in ops {
        match op {
            Op::Stroke { shape, width, alpha } => {
                let sd = shape.sd_curve(p) - width * 0.5;
                let c = cov_from_sd(sd, aa) * *alpha;
                if c > cov {
                    cov = c;
                }
            }
            Op::Fill { shape, alpha } => {
                let sd = shape.sd_fill(p);
                let c = cov_from_sd(sd, aa) * *alpha;
                if c > cov {
                    cov = c;
                }
            }
            Op::Cutout { shape } => {
                let sd = shape.sd_fill(p);
                let cut = cov_from_sd(sd, aa);
                cov *= 1.0 - cut;
            }
            Op::ClipFill { clip, fill, alpha } => {
                let c_clip = cov_from_sd(clip.sd_fill(p), aa);
                if c_clip > 0.0 {
                    let c_fill = cov_from_sd(fill.sd_fill(p), aa);
                    let c = c_clip.min(c_fill) * *alpha;
                    if c > cov {
                        cov = c;
                    }
                }
            }
            Op::ClipStroke {
                clip,
                shape,
                width,
                alpha,
            } => {
                let c_clip = cov_from_sd(clip.sd_fill(p), aa);
                if c_clip > 0.0 {
                    let sd = shape.sd_curve(p) - width * 0.5;
                    let c_stroke = cov_from_sd(sd, aa);
                    let c = c_clip.min(c_stroke) * *alpha;
                    if c > cov {
                        cov = c;
                    }
                }
            }
        }
    }
    cov
}

fn cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            let x = u * u * u * p0.0
                + 3.0 * u * u * t * p1.0
                + 3.0 * u * t * t * p2.0
                + t * t * t * p3.0;
            let y = u * u * u * p0.1
                + 3.0 * u * u * t * p1.1
                + 3.0 * u * t * t * p2.1
                + t * t * t * p3.1;
            Pt(x, y)
        })
        .collect()
}

fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32, steps: usize) -> Vec<Pt> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = a0 + (a1 - a0) * t;
            Pt(cx + a.cos() * r, cy + a.sin() * r)
        })
        .collect()
}

fn droplet_polygon() -> Vec<Pt> {
    let mut pts = Vec::with_capacity(48);
    let top = Pt(12.0, 2.8);
    let right = Pt(18.8, 13.9);
    let left = Pt(5.2, 13.9);
    // Right curve: top -> right equator
    let right_curve = cubic(top, Pt(15.2, 7.0), Pt(18.8, 10.6), right, 14);
    pts.extend_from_slice(&right_curve);
    // Bottom semicircle: right equator (0) -> left equator (PI)
    let bottom_arc = arc(12.0, 13.9, 6.8, 0.0, PI, 20);
    pts.extend_from_slice(&bottom_arc[1..]);
    // Left curve: left equator -> top
    let left_curve = cubic(left, Pt(5.2, 10.6), Pt(8.8, 7.0), top, 14);
    pts.extend_from_slice(&left_curve[1..left_curve.len() - 1]);
    pts
}

fn glyph_ops(glyph: Glyph) -> Vec<Op> {
    const W: f32 = 2.05; // Unified optical stroke width in 24×24 viewBox

    match glyph {
        // Sleek Figma / CleanShot pointer cursor (no cramped stem blob)
        Glyph::Select => {
            let pts = vec![
                Pt(5.4, 3.8),
                Pt(10.8, 20.2),
                Pt(13.4, 13.8),
                Pt(19.8, 11.2),
            ];
            vec![
                Op::Fill {
                    shape: Shape::Poly(pts.clone()),
                    alpha: 0.20,
                },
                Op::Stroke {
                    shape: Shape::Polyline { pts, closed: true },
                    width: W,
                    alpha: 1.0,
                },
            ]
        }

        // Crisp Lucide arrow-up-right
        Glyph::Arrow => vec![
            Op::Stroke {
                shape: Shape::Line(Pt(5.6, 18.4), Pt(18.4, 5.6)),
                width: W,
                alpha: 1.0,
            },
            Op::Stroke {
                shape: Shape::Polyline {
                    pts: vec![Pt(9.6, 5.6), Pt(18.4, 5.6), Pt(18.4, 14.4)],
                    closed: false,
                },
                width: W,
                alpha: 1.0,
            },
        ],

        // Straight vector line segment with crisp hollow circular anchor endpoints
        Glyph::Line => {
            let a = Pt(5.8, 18.2);
            let b = Pt(18.2, 5.8);
            let node_r = 2.45;
            vec![
                Op::Stroke {
                    shape: Shape::Line(a, b),
                    width: W,
                    alpha: 1.0,
                },
                Op::Cutout {
                    shape: Shape::Circle { c: a, r: node_r },
                },
                Op::Cutout {
                    shape: Shape::Circle { c: b, r: node_r },
                },
                Op::Stroke {
                    shape: Shape::Circle { c: a, r: node_r },
                    width: 1.95,
                    alpha: 1.0,
                },
                Op::Stroke {
                    shape: Shape::Circle { c: b, r: node_r },
                    width: 1.95,
                    alpha: 1.0,
                },
            ]
        }

        // Clean rounded rectangle
        Glyph::Rect => vec![Op::Stroke {
            shape: Shape::RoundRect {
                x0: 3.2,
                y0: 4.8,
                x1: 20.8,
                y1: 19.2,
                r: 2.5,
            },
            width: W,
            alpha: 1.0,
        }],

        // Clean circle / ellipse
        Glyph::Ellipse => vec![Op::Stroke {
            shape: Shape::Circle {
                c: Pt(12.0, 12.0),
                r: 8.2,
            },
            width: W,
            alpha: 1.0,
        }],

        // Clean rounded-join triangle
        Glyph::Triangle => vec![Op::Stroke {
            shape: Shape::Polyline {
                pts: vec![Pt(12.0, 4.0), Pt(20.4, 19.2), Pt(3.6, 19.2)],
                closed: true,
            },
            width: W,
            alpha: 1.0,
        }],

        // Classic unmistakable diagonal pencil (sharp nib + slim body + rounded eraser cap)
        Glyph::Pen => {
            // Oriented along 45 deg from bottom-left (3.5, 20.5) to top-right (20.5, 3.5)
            let c = Pt(12.0, 12.0);
            let u = std::f32::consts::FRAC_1_SQRT_2;
            let at = |t: f32, w: f32| Pt(c.0 + (t + w) * u, c.1 + (-t + w) * u);

            let half = 2.45;
            let shoulder = -5.4;
            let butt = 8.0;
            let mut outline = vec![
                at(-11.4, 0.0),       // sharp tip
                at(shoulder, -half),  // top-left shoulder
                at(butt, -half),      // top-right before cap
            ];
            // Semicircular eraser cap
            for i in 1..=10 {
                let a = -PI * 0.5 + PI * (i as f32 / 10.0);
                outline.push(at(butt + a.cos() * half, a.sin() * half));
            }
            outline.push(at(shoulder, half));

            let tip_fill = vec![at(-11.4, 0.0), at(-8.0, -1.35), at(-8.0, 1.35)];

            vec![
                Op::Fill {
                    shape: Shape::Poly(tip_fill),
                    alpha: 0.9,
                },
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: outline,
                        closed: true,
                    },
                    width: 1.95,
                    alpha: 1.0,
                },
                // Eraser collar line
                Op::Stroke {
                    shape: Shape::Line(at(4.8, -half), at(4.8, half)),
                    width: 1.8,
                    alpha: 1.0,
                },
            ]
        }

        // Unmistakable broad chisel-tip highlighter with horizontal highlight swatch underneath
        Glyph::Marker => {
            // Translucent horizontal highlight bar along the bottom
            let bar_start = Pt(3.4, 19.6);
            let bar_end = Pt(19.4, 19.6);

            // Broad chisel nib touching the left end of the highlight bar
            let nib = vec![
                Pt(3.8, 17.6),
                Pt(7.6, 17.6),
                Pt(9.8, 15.4),
                Pt(6.4, 12.0),
            ];
            // Wider rectangular highlighter barrel
            let barrel = vec![
                Pt(7.6, 11.2),
                Pt(15.2, 3.6),
                Pt(20.6, 9.0),
                Pt(13.0, 16.6),
            ];

            vec![
                // Soft translucent highlight bar (immediately reads as highlighter!)
                Op::Stroke {
                    shape: Shape::Line(bar_start, bar_end),
                    width: 3.4,
                    alpha: 0.44,
                },
                // Crisp subtle ink bottom edge on the highlight stroke
                Op::Stroke {
                    shape: Shape::Line(Pt(3.4, 20.3), Pt(19.4, 20.3)),
                    width: 1.1,
                    alpha: 0.85,
                },
                // Subtle fill inside barrel to give heavier marker feel vs slim pencil
                Op::Fill {
                    shape: Shape::Poly(barrel.clone()),
                    alpha: 0.18,
                },
                // Filled broad chisel nib
                Op::Fill {
                    shape: Shape::Poly(nib),
                    alpha: 0.96,
                },
                // Barrel outline
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: barrel,
                        closed: true,
                    },
                    width: 1.95,
                    alpha: 1.0,
                },
            ]
        }

        // Razor-sharp typographic serif T (Lucide `type`)
        Glyph::Text => vec![
            Op::Stroke {
                shape: Shape::Polyline {
                    pts: vec![Pt(4.6, 7.6), Pt(4.6, 4.4), Pt(19.4, 4.4), Pt(19.4, 7.6)],
                    closed: false,
                },
                width: W,
                alpha: 1.0,
            },
            Op::Stroke {
                shape: Shape::Line(Pt(12.0, 4.4), Pt(12.0, 19.6)),
                width: W,
                alpha: 1.0,
            },
            Op::Stroke {
                shape: Shape::Line(Pt(8.6, 19.6), Pt(15.4, 19.6)),
                width: W,
                alpha: 1.0,
            },
        ],

        // Crisp step number badge (1)
        Glyph::Number => vec![
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 9.0,
                },
                alpha: 0.10,
            },
            Op::Stroke {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 9.0,
                },
                width: 1.95,
                alpha: 1.0,
            },
            // Optically centered "1" with clean inner breathing room
            Op::Stroke {
                shape: Shape::Polyline {
                    pts: vec![Pt(10.0, 9.8), Pt(12.2, 7.8), Pt(12.2, 16.0)],
                    closed: false,
                },
                width: 1.85,
                alpha: 1.0,
            },
            Op::Stroke {
                shape: Shape::Line(Pt(10.0, 16.0), Pt(14.4, 16.0)),
                width: 1.85,
                alpha: 1.0,
            },
        ],

        // Universal Blur Droplet (clean teardrop with right-half horizontal blur stripes)
        Glyph::Blur => {
            let drop = droplet_polygon();
            let mut ops = vec![
                // Subtle right-half tint clipped to droplet
                Op::ClipFill {
                    clip: Shape::Poly(drop.clone()),
                    fill: Shape::HalfPlaneRight { x: 12.0 },
                    alpha: 0.18,
                },
            ];
            // Clean horizontal blur stripes on the right half
            for y in [9.4, 13.6, 17.8] {
                ops.push(Op::ClipStroke {
                    clip: Shape::Poly(drop.clone()),
                    shape: Shape::Line(Pt(12.0, y), Pt(20.0, y)),
                    width: 1.55,
                    alpha: 0.92,
                });
            }
            // Crisp vertical center divider inside droplet
            ops.push(Op::ClipStroke {
                clip: Shape::Poly(drop.clone()),
                shape: Shape::Line(Pt(12.0, 3.0), Pt(12.0, 21.0)),
                width: 1.45,
                alpha: 0.78,
            });
            // Crisp teardrop outline
            ops.push(Op::Stroke {
                shape: Shape::Polyline {
                    pts: drop,
                    closed: true,
                },
                width: W,
                alpha: 1.0,
            });
            ops
        }

        // Blur submenu: Soft blur (gentle concentric bokeh halo)
        Glyph::BlurSoft => vec![
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 8.8,
                },
                alpha: 0.18,
            },
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 5.6,
                },
                alpha: 0.42,
            },
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 2.6,
                },
                alpha: 0.92,
            },
        ],

        // Blur submenu: Mosaic (crisp tight 3×3 pixel checkerboard inside rounded square)
        Glyph::BlurMosaic => {
            let mut ops = Vec::with_capacity(11);
            let tile = 5.4;
            let start = 3.9;
            for gy in 0..3 {
                for gx in 0..3 {
                    let x0 = start + gx as f32 * tile;
                    let y0 = start + gy as f32 * tile;
                    let alpha = if (gx + gy) % 2 == 0 { 0.95 } else { 0.26 };
                    ops.push(Op::Fill {
                        shape: Shape::RoundRect {
                            x0,
                            y0,
                            x1: x0 + tile,
                            y1: y0 + tile,
                            r: 0.4,
                        },
                        alpha,
                    });
                }
            }
            ops.push(Op::Stroke {
                shape: Shape::RoundRect {
                    x0: 3.4,
                    y0: 3.4,
                    x1: 20.6,
                    y1: 20.6,
                    r: 2.2,
                },
                width: 1.5,
                alpha: 0.85,
            });
            ops
        }

        // Blur submenu: Heavy blur (dense high-opacity concentric blur orb, stronger sibling of Soft)
        Glyph::BlurHeavy => vec![
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 9.2,
                },
                alpha: 0.42,
            },
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 6.9,
                },
                alpha: 0.74,
            },
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 4.6,
                },
                alpha: 1.0,
            },
        ],

        // Sleek Lucide undo-2
        Glyph::Undo => undo_redo_ops(true, W),

        // Sleek Lucide redo-2
        Glyph::Redo => undo_redo_ops(false, W),

        Glyph::Refresh => {
            // Continue the clockwise arc along its tangent into the arrowhead.
            let mut curve = arc(12.0, 12.0, 8.5, PI * 0.08, PI * 1.75, 32);
            let tip = Pt(21.0, 9.0);
            curve.push(tip);
            vec![
                Op::Stroke {
                    shape: Shape::Polyline { pts: curve, closed: false },
                    width: W,
                    alpha: 1.0,
                },
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: vec![Pt(15.3, 9.0), tip, Pt(21.0, 3.3)],
                        closed: false,
                    },
                    width: W,
                    alpha: 1.0,
                },
            ]
        }

        // Crisp Lucide trash-2
        Glyph::Delete => vec![
            // Lid bar
            Op::Stroke {
                shape: Shape::Line(Pt(3.8, 6.6), Pt(20.2, 6.6)),
                width: W,
                alpha: 1.0,
            },
            // Lid handle
            Op::Stroke {
                shape: Shape::Polyline {
                    pts: vec![Pt(9.0, 6.6), Pt(9.0, 4.0), Pt(15.0, 4.0), Pt(15.0, 6.6)],
                    closed: false,
                },
                width: 1.9,
                alpha: 1.0,
            },
            // Tapered body
            Op::Stroke {
                shape: Shape::Polyline {
                    pts: vec![
                        Pt(5.8, 6.6),
                        Pt(6.8, 19.6),
                        Pt(17.2, 19.6),
                        Pt(18.2, 6.6),
                    ],
                    closed: false,
                },
                width: W,
                alpha: 1.0,
            },
            // Inner vertical slats
            Op::Stroke {
                shape: Shape::Line(Pt(10.0, 10.6), Pt(10.0, 15.8)),
                width: 1.8,
                alpha: 1.0,
            },
            Op::Stroke {
                shape: Shape::Line(Pt(14.0, 10.6), Pt(14.0, 15.8)),
                width: 1.8,
                alpha: 1.0,
            },
        ],

        // Lucide square-pen (Open in Editor): clean open top-right frame + diagonal pen
        Glyph::Studio => {
            // Open frame: top stops at x=12.4, right starts at y=11.6
            let mut frame = Vec::with_capacity(24);
            frame.push(Pt(12.2, 4.8));
            frame.push(Pt(6.2, 4.8));
            frame.extend_from_slice(&arc(6.2, 7.0, 2.2, -PI * 0.5, -PI, 6)[1..]);
            frame.push(Pt(4.0, 17.8));
            frame.extend_from_slice(&arc(6.2, 17.8, 2.2, PI, PI * 0.5, 6)[1..]);
            frame.push(Pt(17.0, 20.0));
            frame.extend_from_slice(&arc(17.0, 17.8, 2.2, PI * 0.5, 0.0, 6)[1..]);
            frame.push(Pt(19.2, 11.8));

            // Sleek diagonal pen entering from top-right
            let pen_tip = Pt(10.2, 13.8);
            let pen_outline = vec![
                pen_tip,
                Pt(11.3, 10.1),
                Pt(17.8, 3.6),
                Pt(20.4, 6.2),
                Pt(13.9, 12.7),
            ];
            vec![
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: frame,
                        closed: false,
                    },
                    width: W,
                    alpha: 1.0,
                },
                Op::Fill {
                    shape: Shape::Poly(pen_outline.clone()),
                    alpha: 0.16,
                },
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: pen_outline,
                        closed: true,
                    },
                    width: 1.9,
                    alpha: 1.0,
                },
            ]
        }

        // Crisp Lucide copy: two overlapping rounded cards with clean cutout separation
        Glyph::Copy => vec![
            // Back card (top-left)
            Op::Stroke {
                shape: Shape::RoundRect {
                    x0: 3.8,
                    y0: 3.8,
                    x1: 15.2,
                    y1: 15.2,
                    r: 2.3,
                },
                width: W,
                alpha: 1.0,
            },
            // Clean cutout around front card so borders never collide
            Op::Cutout {
                shape: Shape::RoundRect {
                    x0: 7.2,
                    y0: 7.2,
                    x1: 21.0,
                    y1: 21.0,
                    r: 3.0,
                },
            },
            // Front card (bottom-right)
            Op::Stroke {
                shape: Shape::RoundRect {
                    x0: 8.8,
                    y0: 8.8,
                    x1: 20.2,
                    y1: 20.2,
                    r: 2.3,
                },
                width: W,
                alpha: 1.0,
            },
        ],

        // Crisp Lucide save (chamfered floppy disk — universal Save, matches Studio Editor)
        Glyph::Save => {
            let mut body = Vec::with_capacity(28);
            // Start top-left after corner radius
            body.push(Pt(6.0, 3.6));
            // Top edge to chamfer
            body.push(Pt(15.8, 3.6));
            // 45° chamfer top-right
            body.push(Pt(20.4, 8.2));
            // Right edge down
            body.push(Pt(20.4, 18.2));
            body.extend_from_slice(&arc(18.2, 18.2, 2.2, 0.0, PI * 0.5, 6)[1..]);
            body.push(Pt(5.8, 20.4));
            body.extend_from_slice(&arc(5.8, 18.2, 2.2, PI * 0.5, PI, 6)[1..]);
            body.push(Pt(3.6, 5.8));
            body.extend_from_slice(&arc(5.8, 5.8, 2.2, PI, PI * 1.5, 6)[1..]);

            vec![
                // Outer chamfered floppy contour
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: body,
                        closed: true,
                    },
                    width: W,
                    alpha: 1.0,
                },
                // Top metal shutter
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: vec![Pt(7.6, 3.8), Pt(7.6, 8.0), Pt(14.8, 8.0), Pt(14.8, 3.8)],
                        closed: false,
                    },
                    width: 1.75,
                    alpha: 1.0,
                },
                // Bottom paper label
                Op::Stroke {
                    shape: Shape::Polyline {
                        pts: vec![
                            Pt(7.2, 20.2),
                            Pt(7.2, 13.6),
                            Pt(16.8, 13.6),
                            Pt(16.8, 20.2),
                        ],
                        closed: false,
                    },
                    width: 1.75,
                    alpha: 1.0,
                },
            ]
        }

        // Crisp Lucide-style diagonal pushpin / thumbtack (pointing bottom-left)
        Glyph::Pin => {
            let head = vec![
                Pt(14.5, 4.4),
                Pt(19.6, 9.5),
                Pt(15.2, 13.9),
                Pt(10.1, 8.8),
            ];
            vec![
                // Subtle translucent fill inside pin body for instant silhouette recognition
                Op::Fill {
                    shape: Shape::Poly(head.clone()),
                    alpha: 0.20,
                },
                // Top cap bar
                Op::Stroke {
                    shape: Shape::Line(Pt(13.6, 3.5), Pt(20.5, 10.4)),
                    width: 2.0,
                    alpha: 1.0,
                },
                // Tapered pin body sides
                Op::Stroke {
                    shape: Shape::Line(Pt(14.6, 4.5), Pt(10.2, 8.9)),
                    width: 1.85,
                    alpha: 1.0,
                },
                Op::Stroke {
                    shape: Shape::Line(Pt(19.5, 9.4), Pt(15.1, 13.8)),
                    width: 1.85,
                    alpha: 1.0,
                },
                // Wide collar flange
                Op::Stroke {
                    shape: Shape::Line(Pt(7.6, 8.0), Pt(16.0, 16.4)),
                    width: 2.05,
                    alpha: 1.0,
                },
                // Needle pointing bottom-left
                Op::Stroke {
                    shape: Shape::Line(Pt(11.4, 12.6), Pt(4.1, 19.9)),
                    width: 1.95,
                    alpha: 1.0,
                },
            ]
        }

        // Crisp symmetric close X
        Glyph::Close => vec![
            Op::Stroke {
                shape: Shape::Line(Pt(6.0, 6.0), Pt(18.0, 18.0)),
                width: 2.2,
                alpha: 1.0,
            },
            Op::Stroke {
                shape: Shape::Line(Pt(18.0, 6.0), Pt(6.0, 18.0)),
                width: 2.2,
                alpha: 1.0,
            },
        ],

        // Crisp checkmark
        Glyph::Check => vec![Op::Stroke {
            shape: Shape::Polyline {
                pts: vec![Pt(4.8, 12.6), Pt(9.6, 17.4), Pt(19.2, 7.2)],
                closed: false,
            },
            width: 2.25,
            alpha: 1.0,
        }],

        // Radiant solid sun with 8 crisp round-capped rays
        Glyph::Sun => {
            let mut ops = Vec::with_capacity(9);
            ops.push(Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.0, 12.0),
                    r: 4.2,
                },
                alpha: 1.0,
            });
            for i in 0..8 {
                let a = (i as f32) * (PI * 0.25);
                let (ca, sa) = (a.cos(), a.sin());
                ops.push(Op::Stroke {
                    shape: Shape::Line(
                        Pt(12.0 + ca * 7.3, 12.0 + sa * 7.3),
                        Pt(12.0 + ca * 10.6, 12.0 + sa * 10.6),
                    ),
                    width: 2.05,
                    alpha: 1.0,
                });
            }
            ops
        }

        // Clean crescent moon formed via exact SDF circle cutout
        Glyph::Moon => vec![
            Op::Fill {
                shape: Shape::Circle {
                    c: Pt(12.6, 12.2),
                    r: 7.7,
                },
                alpha: 1.0,
            },
            Op::Cutout {
                shape: Shape::Circle {
                    c: Pt(15.7, 8.9),
                    r: 7.2,
                },
            },
        ],
    }
}

fn undo_redo_ops(undo: bool, width: f32) -> Vec<Op> {
    let mx = |x: f32| if undo { x } else { 24.0 - x };
    let arrow = vec![
        Pt(mx(8.6), 4.6),
        Pt(mx(4.2), 9.0),
        Pt(mx(8.6), 13.4),
    ];
    let mut curve = vec![Pt(mx(4.4), 9.0), Pt(mx(14.2), 9.0)];
    let r = 4.9;
    for i in 1..=18 {
        let a = -PI * 0.5 + PI * (i as f32 / 18.0);
        let x_raw = 14.2 + a.cos() * r;
        let y = 13.9 + a.sin() * r;
        curve.push(Pt(mx(x_raw), y));
    }
    curve.push(Pt(mx(9.8), 18.8));

    vec![
        Op::Stroke {
            shape: Shape::Polyline {
                pts: arrow,
                closed: false,
            },
            width,
            alpha: 1.0,
        },
        Op::Stroke {
            shape: Shape::Polyline {
                pts: curve,
                closed: false,
            },
            width,
            alpha: 1.0,
        },
    ]
}

/// Rasterize a single glyph to an `size_px × size_px` white-with-alpha coverage buffer.
pub fn rasterize_glyph(glyph: Glyph, size_px: usize) -> Vec<u8> {
    let ops = glyph_ops(glyph);
    let mut alpha_buf = vec![0u8; size_px * size_px];
    let inv = 24.0 / size_px as f32;
    // Analytic AA edge width calibrated with 2×2 subpixel supersampling
    let aa = inv * 0.85;
    const SUB: [(f32, f32); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];

    for y in 0..size_px {
        for x in 0..size_px {
            let mut sum = 0.0_f32;
            for &(ox, oy) in &SUB {
                let p = Pt((x as f32 + ox) * inv, (y as f32 + oy) * inv);
                sum += eval_ops(&ops, p, aa);
            }
            let cov = (sum * 0.25).clamp(0.0, 1.0);
            alpha_buf[y * size_px + x] = (cov * 255.0).round() as u8;
        }
    }
    alpha_buf
}

const PAD_PX: usize = 1;

fn build_atlas_image(size_px: usize) -> ColorImage {
    let cell = size_px + PAD_PX * 2;
    let count = Glyph::ALL.len();
    let width = cell * count;
    let height = cell;
    let mut pixels = vec![Color32::TRANSPARENT; width * height];

    for (idx, &glyph) in Glyph::ALL.iter().enumerate() {
        let buf = rasterize_glyph(glyph, size_px);
        let x_off = idx * cell + PAD_PX;
        for y in 0..size_px {
            let dst_row = (y + PAD_PX) * width + x_off;
            let src_row = y * size_px;
            for x in 0..size_px {
                let a = buf[src_row + x];
                if a > 0 {
                    pixels[dst_row + x] = Color32::from_rgba_unmultiplied(255, 255, 255, a);
                }
            }
        }
    }

    ColorImage {
        size: [width, height],
        source_size: egui::vec2(width as f32, height as f32),
        pixels,
    }
}

fn atlas_key(size: usize) -> egui::Id {
    egui::Id::new(("xscreen_icon_atlas", size))
}

// Prepare only the two common button sizes and keep no second CPU copy.
// The first real use wins if a window opens during rasterization.
pub fn warm_toolbar(ctx: &egui::Context) {
    let scale = ctx.pixels_per_point().clamp(0.75, 4.0);
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("xscreen-icons".into())
        .spawn(move || {
            for logical in [16.0, 15.0] {
                let size = ((logical * scale).round() as usize).clamp(12, 96);
                let key = atlas_key(size);
                if ctx.data(|d| d.get_temp::<TextureHandle>(key).is_some()) {
                    continue;
                }
                let image = build_atlas_image(size);
                let tex = ctx.load_texture(
                    format!("xscreen_icons_{size}"),
                    image,
                    TextureOptions::LINEAR,
                );
                ctx.data_mut(|d| {
                    d.get_temp_mut_or_insert_with(key, || tex);
                });
            }
        });
}

/// Paint a crisp, DPI-native glyph centered inside `rect` at logical size `logical_px`.
pub fn paint_glyph(
    painter: &egui::Painter,
    rect: Rect,
    logical_px: f32,
    glyph: Glyph,
    ink: Color32,
) {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point().clamp(0.75, 4.0);
    let size_px = ((logical_px * ppp).round() as usize).clamp(12, 96);

    let key = atlas_key(size_px);
    let tex_id = if let Some(handle) = ctx.data(|d| d.get_temp::<TextureHandle>(key)) {
        handle.id()
    } else {
        let start = std::time::Instant::now();
        let image = build_atlas_image(size_px);
        crate::perf::upload(ctx, image.pixels.len() * 4, start.elapsed());
        let handle = ctx.load_texture(
            format!("xscreen_icons_{size_px}"),
            image,
            TextureOptions::LINEAR,
        );
        let id = handle.id();
        ctx.data_mut(|d| d.insert_temp(key, handle));
        id
    };

    let cell = (size_px + PAD_PX * 2) as f32;
    let total_w = cell * Glyph::ALL.len() as f32;
    let total_h = cell;
    let idx = glyph as usize as f32;
    let u0 = (idx * cell + PAD_PX as f32) / total_w;
    let u1 = (idx * cell + (PAD_PX + size_px) as f32) / total_w;
    let v0 = PAD_PX as f32 / total_h;
    let v1 = (PAD_PX + size_px) as f32 / total_h;
    let uv = Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1));

    // Snap destination rect to exact physical pixels for 1:1 sharpness
    let draw_logical = size_px as f32 / ppp;
    let min_x = ((rect.center().x - draw_logical * 0.5) * ppp).round() / ppp;
    let min_y = ((rect.center().y - draw_logical * 0.5) * ppp).round() / ppp;
    let dst = Rect::from_min_size(egui::pos2(min_x, min_y), egui::vec2(draw_logical, draw_logical));

    painter.image(tex_id, dst, uv, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_rasterizes_with_visible_ink() {
        for &glyph in &Glyph::ALL {
            let buf = rasterize_glyph(glyph, 16);
            let max_a = buf.iter().copied().max().unwrap_or(0);
            let lit = buf.iter().filter(|&&a| a >= 64).count();
            assert!(
                max_a >= 200,
                "glyph {glyph:?} should have crisp peak coverage, got {max_a}"
            );
            assert!(
                lit >= 18,
                "glyph {glyph:?} should have enough visible ink at 16px, got {lit}"
            );
        }
    }
}
