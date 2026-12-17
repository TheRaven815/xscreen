//! Editable local project format (`.xscreen`) and opt-in crash recovery.
//!
//! Container layout (little-endian):
//! - Magic: `b"XSCRPROJ"` (8 bytes)
//! - Format version: `u32` (4 bytes)
//! - Metadata JSON length: `u32` (4 bytes, capped at 16 MiB)
//! - UTF-8 JSON metadata (`ProjectMetadata`)
//! - Raw PNG bytes of the uncropped root image (decoded via `png_image::decode_bgra` limits)

use crate::{
    capture::Region,
    edit::{BlurKind, Rgba, Shape, ShapeMeta, Shapes},
};
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

pub const PROJECT_EXT: &str = "xscreen";
const MAGIC: &[u8; 8] = b"XSCRPROJ";
const FORMAT_VERSION: u32 = 1;
const MAX_META_BYTES: usize = 16 * 1024 * 1024;
const MAX_SHAPES: usize = 10_000;
const MAX_POINTS_PER_STROKE: usize = 500_000;

fn default_one_u32() -> u32 {
    1
}

fn default_one_u64() -> u64 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SerializedShape {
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
        #[serde(default)]
        angle: f32,
    },
    Ellipse {
        a: (i32, i32),
        b: (i32, i32),
        color: Rgba,
        width: f32,
        filled: bool,
        #[serde(default)]
        angle: f32,
    },
    Triangle {
        a: (i32, i32),
        b: (i32, i32),
        color: Rgba,
        width: f32,
        filled: bool,
        #[serde(default)]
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
        blur_kind: BlurKind,
    },
}

impl From<&Shape> for SerializedShape {
    fn from(shape: &Shape) -> Self {
        match shape {
            Shape::Arrow { a, b, color, width } => Self::Arrow {
                a: *a,
                b: *b,
                color: *color,
                width: *width,
            },
            Shape::Line { a, b, color, width } => Self::Line {
                a: *a,
                b: *b,
                color: *color,
                width: *width,
            },
            Shape::Rect {
                a,
                b,
                color,
                width,
                filled,
                angle,
            } => Self::Rect {
                a: *a,
                b: *b,
                color: *color,
                width: *width,
                filled: *filled,
                angle: *angle,
            },
            Shape::Ellipse {
                a,
                b,
                color,
                width,
                filled,
                angle,
            } => Self::Ellipse {
                a: *a,
                b: *b,
                color: *color,
                width: *width,
                filled: *filled,
                angle: *angle,
            },
            Shape::Triangle {
                a,
                b,
                color,
                width,
                filled,
                angle,
            } => Self::Triangle {
                a: *a,
                b: *b,
                color: *color,
                width: *width,
                filled: *filled,
                angle: *angle,
            },
            Shape::Pen {
                points,
                color,
                width,
            } => Self::Pen {
                points: points.as_ref().clone(),
                color: *color,
                width: *width,
            },
            Shape::Marker {
                points,
                color,
                width,
            } => Self::Marker {
                points: points.as_ref().clone(),
                color: *color,
                width: *width,
            },
            Shape::Text {
                at,
                text,
                color,
                size,
            } => Self::Text {
                at: *at,
                text: text.to_string(),
                color: *color,
                size: *size,
            },
            Shape::Number { at, n, color, size } => Self::Number {
                at: *at,
                n: *n,
                color: *color,
                size: *size,
            },
            Shape::Blur { a, b, kind } => Self::Blur {
                a: *a,
                b: *b,
                blur_kind: *kind,
            },
        }
    }
}

impl SerializedShape {
    fn into_shape(self) -> Result<Shape, String> {
        let finite = |v: f32, min: f32, max: f32, fallback: f32| -> f32 {
            if v.is_finite() {
                v.clamp(min, max)
            } else {
                fallback
            }
        };
        let norm_angle = |a: f32| -> f32 {
            if a.is_finite() { a } else { 0.0 }
        };
        Ok(match self {
            Self::Arrow { a, b, color, width } => Shape::Arrow {
                a,
                b,
                color,
                width: finite(width, 1.0, 32.0, 4.0),
            },
            Self::Line { a, b, color, width } => Shape::Line {
                a,
                b,
                color,
                width: finite(width, 1.0, 32.0, 4.0),
            },
            Self::Rect {
                a,
                b,
                color,
                width,
                filled,
                angle,
            } => Shape::Rect {
                a,
                b,
                color,
                width: finite(width, 1.0, 32.0, 4.0),
                filled,
                angle: norm_angle(angle),
            },
            Self::Ellipse {
                a,
                b,
                color,
                width,
                filled,
                angle,
            } => Shape::Ellipse {
                a,
                b,
                color,
                width: finite(width, 1.0, 32.0, 4.0),
                filled,
                angle: norm_angle(angle),
            },
            Self::Triangle {
                a,
                b,
                color,
                width,
                filled,
                angle,
            } => Shape::Triangle {
                a,
                b,
                color,
                width: finite(width, 1.0, 32.0, 4.0),
                filled,
                angle: norm_angle(angle),
            },
            Self::Pen {
                points,
                color,
                width,
            } => {
                if points.len() > MAX_POINTS_PER_STROKE {
                    return Err("Project stroke exceeds maximum point limit.".into());
                }
                Shape::Pen {
                    points: Arc::new(points),
                    color,
                    width: finite(width, 1.0, 32.0, 4.0),
                }
            }
            Self::Marker {
                points,
                color,
                width,
            } => {
                if points.len() > MAX_POINTS_PER_STROKE {
                    return Err("Project stroke exceeds maximum point limit.".into());
                }
                Shape::Marker {
                    points: Arc::new(points),
                    color,
                    width: finite(width, 6.0, 48.0, crate::edit::MARKER_WIDTH),
                }
            }
            Self::Text {
                at,
                text,
                color,
                size,
            } => Shape::Text {
                at,
                text: text.into(),
                color,
                size: finite(size, 8.0, 400.0, 20.0),
            },
            Self::Number { at, n, color, size } => Shape::Number {
                at,
                n: n.clamp(1, 999),
                color,
                size: finite(
                    size,
                    crate::edit::NUMBER_MIN_SIZE,
                    crate::edit::NUMBER_MAX_SIZE,
                    crate::edit::NUMBER_DEFAULT_SIZE,
                ),
            },
            Self::Blur { a, b, blur_kind } => Shape::Blur {
                a,
                b,
                kind: blur_kind,
            },
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProjectShapeEntry {
    shape: SerializedShape,
    #[serde(default)]
    meta: ShapeMeta,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ProjectMetadata {
    version: u32,
    root_width: u32,
    root_height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    crop: Option<Region>,
    #[serde(default)]
    shapes: Vec<ProjectShapeEntry>,
    #[serde(default = "default_one_u32")]
    next_number: u32,
    #[serde(default = "default_one_u64")]
    next_group_id: u64,
    /// Projects store the unflattened raw image and editable layers separately from shareable PNGs.
    #[serde(default)]
    contains_raw_image: bool,
}

#[derive(Clone, Debug)]
pub struct ProjectDocument {
    pub root_bgra: Arc<Vec<u8>>,
    pub root_size: [u32; 2],
    pub crop: Option<Region>,
    pub shapes: Shapes,
    pub next_number: u32,
    pub next_group_id: u64,
}

impl ProjectDocument {
    /// True if the project embeds hidden raw pixels behind blur/redaction masks or outside a crop.
    pub fn has_hidden_raw_pixels(&self) -> bool {
        let cropped = self.crop.is_some_and(|c| {
            c.x != 0 || c.y != 0 || c.width != self.root_size[0] || c.height != self.root_size[1]
        });
        let has_mask = self
            .shapes
            .iter()
            .any(|s| matches!(s, Shape::Blur { .. }));
        cropped || has_mask
    }
}

pub fn encode_project(doc: &ProjectDocument) -> io::Result<Vec<u8>> {
    let [root_w, root_h] = doc.root_size;
    if root_w == 0 || root_h == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Project has empty image dimensions",
        ));
    }
    let png_bytes = crate::native::encode_png_for_disk(root_w, root_h, &doc.root_bgra)?;
    let entries: Vec<ProjectShapeEntry> = doc
        .shapes
        .iter()
        .enumerate()
        .map(|(i, shape)| ProjectShapeEntry {
            shape: SerializedShape::from(shape),
            meta: doc.shapes.meta(i),
        })
        .collect();
    let meta = ProjectMetadata {
        version: FORMAT_VERSION,
        root_width: root_w,
        root_height: root_h,
        crop: doc.crop,
        shapes: entries,
        next_number: doc.next_number.clamp(1, 999),
        next_group_id: doc.next_group_id.max(1),
        contains_raw_image: true,
    };
    let meta_json = serde_json::to_vec(&meta)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if meta_json.len() > MAX_META_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Project metadata exceeds maximum size",
        ));
    }
    let mut out = Vec::with_capacity(16 + meta_json.len() + png_bytes.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&(meta_json.len() as u32).to_le_bytes());
    out.extend_from_slice(&meta_json);
    out.extend_from_slice(&png_bytes);
    Ok(out)
}

pub fn decode_project(bytes: &[u8]) -> Result<ProjectDocument, String> {
    if bytes.len() < 16 || &bytes[..8] != MAGIC {
        return Err("Not a valid XScreen project file.".into());
    }
    let version = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if version != FORMAT_VERSION {
        return Err(format!("Unsupported project version {version}."));
    }
    let meta_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    if meta_len == 0 || meta_len > MAX_META_BYTES || 16usize.saturating_add(meta_len) >= bytes.len() {
        return Err("Corrupt project metadata header.".into());
    }
    let meta_slice = &bytes[16..16 + meta_len];
    let png_slice = &bytes[16 + meta_len..];
    let meta: ProjectMetadata =
        serde_json::from_slice(meta_slice).map_err(|e| format!("Invalid project metadata: {e}"))?;
    if meta.version != FORMAT_VERSION {
        return Err(format!("Unsupported project metadata version {}.", meta.version));
    }
    if meta.shapes.len() > MAX_SHAPES {
        return Err("Project contains too many shapes.".into());
    }
    let (bgra, [w, h]) = crate::png_image::decode_bytes(png_slice)?;
    if w != meta.root_width || h != meta.root_height {
        return Err("Project image dimensions do not match metadata.".into());
    }
    let crop = match meta.crop {
        Some(cr) => {
            if cr.x < 0
                || cr.y < 0
                || cr.width < 4
                || cr.height < 4
                || (cr.x as u64 + cr.width as u64) > w as u64
                || (cr.y as u64 + cr.height as u64) > h as u64
            {
                return Err("Project crop region is out of bounds.".into());
            }
            Some(cr)
        }
        None => None,
    };
    let mut items = Vec::with_capacity(meta.shapes.len());
    let mut metas = Vec::with_capacity(meta.shapes.len());
    for entry in meta.shapes {
        items.push(entry.shape.into_shape()?);
        metas.push(entry.meta);
    }
    let shapes = Shapes::from_parts(items, metas);
    let next_group_id = meta
        .next_group_id
        .max(shapes.max_group_id().saturating_add(1))
        .max(1);
    Ok(ProjectDocument {
        root_bgra: Arc::new(bgra),
        root_size: [w, h],
        crop,
        shapes,
        next_number: meta.next_number.clamp(1, 999),
        next_group_id,
    })
}

pub fn ensure_project_extension(path: PathBuf) -> PathBuf {
    let has_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(PROJECT_EXT));
    if has_ext {
        path
    } else {
        let mut os = path.into_os_string();
        os.push(".");
        os.push(PROJECT_EXT);
        PathBuf::from(os)
    }
}

pub fn save_project_file(path: &Path, doc: &ProjectDocument) -> io::Result<()> {
    let bytes = encode_project(doc)?;
    crate::storage::replace(path, &bytes)
}

pub fn load_project_file(path: &Path) -> Result<ProjectDocument, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read project file: {e}"))?;
    decode_project(&bytes)
}

pub fn recovery_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|dir| PathBuf::from(dir).join("xscreen").join("recovery.xscreen"))
}

pub fn has_recovery_at(path: &Path) -> bool {
    path.is_file()
}

pub fn has_recovery() -> bool {
    recovery_path().is_some_and(|p| has_recovery_at(&p))
}

pub fn clear_recovery_at(path: &Path) {
    let _ = std::fs::remove_file(path);
}

pub fn clear_recovery() {
    if let Some(path) = recovery_path() {
        clear_recovery_at(&path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_rejects_corrupt_and_out_of_bounds_inputs() {
        assert!(decode_project(b"not a project").is_err());
        assert!(decode_project(b"XSCRPROJ\x02\x00\x00\x00\x02\x00\x00\x00{}").is_err());
        assert!(decode_project(b"XSCRPROJ\x01\x00\x00\x00\x00\x00\x00\x00png").is_err());

        // Valid PNG + out-of-bounds crop must be rejected
        let bgra = vec![255u8; 16 * 16 * 4];
        let mut doc = ProjectDocument {
            root_bgra: Arc::new(bgra),
            root_size: [16, 16],
            crop: Some(Region {
                x: 10,
                y: 10,
                width: 12,
                height: 12,
            }),
            shapes: Shapes::default(),
            next_number: 1,
            next_group_id: 1,
        };
        let bad_bytes = encode_project(&doc).unwrap();
        assert!(decode_project(&bad_bytes).is_err());

        doc.crop = Some(Region {
            x: 2,
            y: 2,
            width: 10,
            height: 10,
        });
        let good_bytes = encode_project(&doc).unwrap();
        let decoded = decode_project(&good_bytes).unwrap();
        assert_eq!(decoded.root_size, [16, 16]);
        assert_eq!(decoded.crop, doc.crop);
        assert!(decoded.has_hidden_raw_pixels());

        assert_eq!(
            ensure_project_extension(PathBuf::from("demo")),
            PathBuf::from("demo.xscreen")
        );
        assert_eq!(
            ensure_project_extension(PathBuf::from("demo.XSCREEN")),
            PathBuf::from("demo.XSCREEN")
        );
    }
}
