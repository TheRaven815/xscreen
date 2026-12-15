//! A mask reads only its padded source rectangle. Earlier masks are already
//! flattened, so overlapping masks propagate changes in paint order.
use crate::{
    app::intersect,
    capture::Region,
    edit::{self, BlurKind, Shape, Shapes},
};
use eframe::egui;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Default)]
pub struct Cache {
    masks: Vec<Option<Mask>>,
    draft: Option<Mask>,
    last: Option<(u64, Option<Shape>)>,
    scratch: Scratch,
}

struct Mask {
    key: u64,
    area: Region,
    pixels: Vec<u8>,
    texture: egui::TextureHandle,
}

#[derive(Default)]
struct Scratch {
    window: Vec<u8>,
    temp: Vec<u8>,
}

fn copy_rows(src: &[u8], from: Region, dst: &mut [u8], to: Region, area: Region) {
    let bytes = area.width as usize * 4;
    let offset = |r: Region, row: i32| {
        ((area.y + row - r.y) as usize * r.width as usize + (area.x - r.x) as usize) * 4
    };
    for row in 0..area.height as i32 {
        let i = offset(from, row);
        let j = offset(to, row);
        dst[j..j + bytes].copy_from_slice(&src[i..i + bytes]);
    }
}

impl Cache {
    pub fn texture(&self, i: usize) -> Option<&egui::TextureHandle> {
        self.masks.get(i)?.as_ref().map(|m| &m.texture)
    }

    pub fn draft_texture(&self) -> Option<&egui::TextureHandle> {
        self.draft.as_ref().map(|m| &m.texture)
    }

    pub fn sync(
        &mut self,
        ctx: &egui::Context,
        canvas: Region,
        base: &[u8],
        editor: &edit::Editor,
        opaque: bool,
    ) {
        let shapes = &editor.shapes;
        let info = shapes.analysis();
        let draft = editor
            .draft
            .as_ref()
            .filter(|s| s.blur_kind().is_some_and(|kind| kind != BlurKind::Redact));
        if self
            .last
            .as_ref()
            .is_some_and(|(sig, old)| *sig == info.signature && old.as_ref() == draft)
        {
            return;
        }
        if info.blurs.is_empty() && draft.is_none() {
            if self.last.is_some() {
                *self = Self::default();
            }
            return;
        }
        let changed = self
            .last
            .as_ref()
            .is_none_or(|(sig, _)| *sig != info.signature);
        self.last = Some((info.signature, draft.cloned()));
        let source = Source {
            ctx,
            canvas,
            base,
            shapes,
            opaque,
        };
        if changed {
            self.masks.resize_with(info.blurs.len(), || None);
            for (i, &idx) in info.blurs.iter().enumerate() {
                let (earlier, rest) = self.masks.split_at_mut(i);
                source.update(&mut self.scratch, &mut rest[0], earlier, idx, &shapes[idx]);
            }
        }
        if let Some(shape) = draft {
            source.update(
                &mut self.scratch,
                &mut self.draft,
                &self.masks,
                shapes.len(),
                shape,
            );
        } else {
            self.draft = None;
        }
    }
}

struct Source<'a> {
    ctx: &'a egui::Context,
    canvas: Region,
    base: &'a [u8],
    shapes: &'a Shapes,
    opaque: bool,
}

impl Source<'_> {
    fn update(
        &self,
        scratch: &mut Scratch,
        slot: &mut Option<Mask>,
        earlier: &[Option<Mask>],
        end: usize,
        shape: &Shape,
    ) {
        let Shape::Blur { a, b, kind } = *shape else {
            return;
        };
        let rect = edit::norm_rect(a, b);
        let Some(area) =
            intersect(self.canvas, rect).filter(|_| rect.width >= 2 && rect.height >= 2)
        else {
            *slot = None;
            return;
        };
        let radius = kind.radius();
        let mut window = intersect(self.canvas, edit::expand(area, radius as i32)).unwrap();
        if kind == BlurKind::Mosaic {
            // Pixel blocks are aligned to the original monitor, not to the mask.
            let x = (window.x - self.canvas.x) % edit::MOSAIC_BLOCK;
            let y = (window.y - self.canvas.y) % edit::MOSAIC_BLOCK;
            window.x -= x;
            window.y -= y;
            window.width += x as u32;
            window.height += y as u32;
        }
        let info = self.shapes.analysis();
        let inputs = || {
            let mut masks = earlier.iter();
            self.shapes[..end]
                .iter()
                .enumerate()
                .filter_map(move |(i, s)| {
                    if s.redaction().is_some() {
                        return None;
                    }
                    let mask = if matches!(s, Shape::Blur { .. }) {
                        Some(masks.next()?.as_ref()?)
                    } else {
                        None
                    };
                    if let Some(r) = info.bounds[i]
                        && intersect(window, r).is_none()
                    {
                        return None;
                    }
                    Some((i, s, mask))
                })
        };
        let mut h = DefaultHasher::new();
        crate::studio::hash_shape(shape, &mut h);
        for (i, _, mask) in inputs() {
            mask.map_or(info.keys[i], |m| m.key).hash(&mut h);
        }
        // Even a redaction added after the filter must hide its source pixels.
        let redactions = info
            .redactions
            .iter()
            .filter_map(|&(i, r)| intersect(window, r).map(|area| (info.keys[i], area)));
        for (key, _) in redactions.clone() {
            key.hash(&mut h);
        }
        let key = h.finish();
        if slot.as_ref().is_some_and(|m| m.key == key) {
            return;
        }
        let mut w = window.width as usize;
        let mut h = window.height as usize;
        let buf = &mut scratch.window;
        buf.resize(w * h * 4, 0);
        copy_rows(self.base, self.canvas, buf, window, window);
        if self.opaque {
            // Raw desktop frames may contain padding instead of an alpha channel.
            for px in buf.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
        for (_, s, mask) in inputs() {
            if let Some(m) = mask {
                if let Some(r) = intersect(window, m.area) {
                    copy_rows(&m.pixels, m.area, buf, window, r);
                }
            } else {
                edit::bake(buf, window, std::slice::from_ref(s));
            }
        }
        for (_, area) in redactions {
            let local = Region {
                x: area.x - window.x,
                y: area.y - window.y,
                ..area
            };
            edit::redact(buf, w as i32, h as i32, local);
        }
        // A draft is never an input to another mask. Compact its source in
        // place before filtering, then stretch only the preview texture. A
        // committed mask always uses the original pixels and radius.
        let mut output = area;
        let mut stride = 1;
        if end == self.shapes.len() && radius != 0 {
            while w.div_ceil(stride) * h.div_ceil(stride) > 512 * 1024 {
                stride *= 2;
            }
        }
        if stride > 1 {
            let mut dst = 0;
            for y in (0..h).step_by(stride) {
                for x in (0..w).step_by(stride) {
                    let src = (y * w + x) * 4;
                    buf.copy_within(src..src + 4, dst);
                    dst += 4;
                }
            }
            buf.truncate(dst);
            w = w.div_ceil(stride);
            h = h.div_ceil(stride);
            output = Region {
                x: (area.x - window.x) / stride as i32,
                y: (area.y - window.y) / stride as i32,
                width: area.width.div_ceil(stride as u32),
                height: area.height.div_ceil(stride as u32),
            };
            window = Region {
                x: 0,
                y: 0,
                width: w as u32,
                height: h as u32,
            };
        }
        if radius == 0 {
            let local = Region {
                x: rect.x - window.x,
                y: rect.y - window.y,
                ..rect
            };
            edit::pixelate_region(buf, w as i32, h as i32, local, edit::MOSAIC_BLOCK);
        } else {
            edit::box_blur_into(buf, w, h, radius.div_ceil(stride), &mut scratch.temp);
        }
        let mut pixels = slot
            .as_mut()
            .map(|m| std::mem::take(&mut m.pixels))
            .unwrap_or_default();
        pixels.resize(output.width as usize * output.height as usize * 4, 0);
        copy_rows(buf, window, &mut pixels, output, output);
        let image = if self.opaque {
            crate::app::color_image_from_bgra(&pixels, output)
        } else {
            crate::studio::bgra_to_color_image(&pixels, output.width, output.height)
        };
        let opts = egui::TextureOptions::NEAREST;
        crate::perf::upload(self.ctx, pixels.len(), Default::default());
        let texture = if let Some(mut old) = slot.take() {
            old.texture.set(image, opts);
            old.texture
        } else {
            self.ctx.load_texture("blur", image, opts)
        };
        *slot = Some(Mask {
            key,
            area,
            pixels,
            texture,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_masks_match_full_replay_after_edits_and_overlap() {
        let ctx = egui::Context::default();
        let _ = ctx.tex_manager().write().take_delta();
        let canvas = Region {
            x: -80,
            y: 25,
            width: 256,
            height: 160,
        };
        let base = (0..256 * 160 * 4)
            .map(|i| ((i * 73 + i / 256) % 251) as u8)
            .collect::<Vec<_>>();
        let mut editor = edit::Editor::default();
        editor.push(Shape::Arrow {
            a: (110, 125),
            b: (150, 160),
            width: 4.0,
            color: edit::Rgba::rgb(250, 35, 80),
        });
        for (a, b, kind) in [
            ((-88, 28), (-20, 70), BlurKind::Heavy),
            ((-45, 48), (15, 88), BlurKind::Mosaic),
            ((10, 65), (44, 110), BlurKind::Soft),
        ] {
            editor.push(Shape::Blur { a, b, kind });
        }
        let mut cache = Cache::default();
        let mut check = |ed: &edit::Editor| {
            cache.sync(&ctx, canvas, &base, ed, false);
            let reference = edit::blur_patches(&base, 256, 160, (-80, 25), 1, &ed.shapes);
            assert!(cache.scratch.window.len() < base.len() / 4);
            for (m, expected) in cache.masks.iter().zip(reference) {
                let m = m.as_ref().unwrap();
                assert_eq!(
                    (m.area.width, m.area.height),
                    (expected.width, expected.height)
                );
                assert!(m.pixels == expected.bgra, "mask {:?} differs", m.area);
            }
            ctx.tex_manager().write().take_delta().set.len()
        };
        assert_eq!(check(&editor), 3);
        edit::translate_shape(&mut editor.shapes[0], 5, 0);
        assert_eq!(check(&editor), 0);
        edit::translate_shape(&mut editor.shapes[0], -180, -85);
        assert_eq!(check(&editor), 3);
        edit::translate_shape(&mut editor.shapes[0], 180, 85);
        assert_eq!(check(&editor), 3);
        editor.push(Shape::Line {
            a: (-60, 45),
            b: (30, 70),
            color: edit::Rgba::rgb(0, 0, 0),
            width: 8.0,
        });
        assert_eq!(check(&editor), 0);
        editor.push(Shape::Blur {
            a: (175, 55),
            b: (202, 92),
            kind: BlurKind::Mosaic,
        });
        assert_eq!(check(&editor), 1);
    }

    #[test]
    fn redaction_blocks_filter_leaks_in_both_orders_and_invalidates_cached_masks() {
        let ctx = egui::Context::default();
        let canvas = edit::norm_rect((0, 0), (48, 40));
        let mut editor = edit::Editor::default();
        let mut cache = Cache::default();
        let mut source = [105, 50, 44, 80].repeat(48 * 40);
        let mut other = source.clone();
        for y in 10..30 {
            for x in 13..27 {
                let offset = (y * 48 + x) * 4;
                source[offset..offset + 4].copy_from_slice(&[2, 7, 255, 0]);
                other[offset..offset + 4].copy_from_slice(&[44, 255, 13, 255]);
            }
        }
        editor.push(Shape::Blur {
            a: (4, 2),
            b: (38, 36),
            kind: BlurKind::Heavy,
        });
        cache.sync(&ctx, canvas, &source, &editor, false);
        let unmasked = cache.masks[0].as_ref().unwrap().pixels.clone();
        editor.push(Shape::Blur {
            a: (13, 10),
            b: (27, 30),
            kind: BlurKind::Redact,
        });
        editor.push(Shape::Line {
            a: (0, 18),
            b: (42, 18),
            color: edit::Rgba::rgb(255, 0, 0),
            width: 4.0,
        });
        editor.push(Shape::Blur {
            a: (7, 5),
            b: (43, 35),
            kind: BlurKind::Mosaic,
        });
        cache.sync(&ctx, canvas, &source, &editor, false);
        assert_ne!(cache.masks[0].as_ref().unwrap().pixels, unmasked);
        let expected = edit::blur_patches(&source, 48, 40, (0, 0), 1, &editor.shapes);
        assert_eq!(cache.masks.len(), 2);
        for (cached, patch) in cache.masks.iter().zip(expected) {
            assert_eq!(cached.as_ref().unwrap().pixels, patch.bgra);
        }
        edit::bake(&mut source, canvas, &editor.shapes);
        edit::bake(&mut other, canvas, &editor.shapes);
        assert_eq!(source, other, "hidden data affected the output");
        for y in 10..30 {
            for x in 13..27 {
                let offset = (y * 48 + x) * 4;
                assert_eq!(&source[offset..offset + 4], &[0, 0, 0, 255]);
            }
        }
    }

    #[test]
    fn large_draft_uses_latest_extent_then_commits_full_resolution() {
        let ctx = egui::Context::default();
        let canvas = Region {
            x: -40,
            y: -20,
            width: 1250,
            height: 600,
        };
        let base = [5, 33, 55, 255].repeat(1250 * 600);
        let mut editor = edit::Editor::default();
        let mut cache = Cache::default();
        for b in [(1101, 560), (500, 300), (1210, 579)] {
            editor.draft = Some(Shape::Blur {
                a: (-39, -20),
                b,
                kind: BlurKind::Soft,
            });
            cache.sync(&ctx, canvas, &base, &editor, true);
            let m = cache.draft.as_ref().unwrap();
            assert_eq!(m.area, edit::norm_rect((-39, -20), b));
            assert!(m.texture.byte_size() <= 512 * 1024 * 4);
        }
        editor.commit();
        cache.sync(&ctx, canvas, &base, &editor, true);
        let mask = cache.masks[0].as_ref().unwrap();
        assert_eq!(mask.texture.size(), [1249, 599]);
        assert!(
            mask.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [5, 33, 55, 255])
        );
    }

    #[test]
    fn draft_reuses_storage_and_matches_final_quality() {
        let ctx = egui::Context::default();
        let canvas = Region {
            x: 0,
            y: 0,
            width: 512,
            height: 256,
        };
        let base: Vec<_> = (0..512 * 256 * 4).map(|i| (i % 173) as u8).collect();
        let mut editor = edit::Editor::default();
        let mut cache = Cache::default();
        let mut capacity = None;
        for b in [(480, 210), (121, 110), (424, 200)] {
            editor.draft = Some(Shape::Blur {
                a: (10, 20),
                b,
                kind: BlurKind::Heavy,
            });
            cache.sync(&ctx, canvas, &base, &editor, false);
            let cap = cache.scratch.window.capacity();
            assert_eq!(cap, *capacity.get_or_insert(cap));
        }
        let last = cache.draft.as_ref().unwrap().pixels.clone();
        editor.commit();
        cache.sync(&ctx, canvas, &base, &editor, false);
        assert!(cache.draft.is_none());
        assert!(last == cache.masks[0].as_ref().unwrap().pixels);
    }
}
