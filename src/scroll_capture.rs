//! Scrolling / long-page vertical capture stitching, sticky header/footer removal,
//! interactive seam adjustment, memory/output caps, and split-PNG export.

use crate::capture::{Frame, Region};
use std::path::{Path, PathBuf};

/// Album/editor single-image pixel limit (single source of truth from `png_image`).
pub const ALBUM_MAX_PIXELS: u64 = crate::png_image::MAX_PIXELS;
/// Album/editor single-image byte limit.
pub const ALBUM_MAX_BYTES: usize = crate::png_image::MAX_BYTES;
/// Safe single-texture height limit for GPU viewing in Album/Studio.
pub const ALBUM_MAX_HEIGHT: u32 = 16_384;
/// Hard RAM budget for raw captured frames during a scrolling session (192 MiB).
pub const MAX_CAPTURE_MEMORY_BYTES: usize = 192 * 1024 * 1024;
/// Hard cap on total stitched pixels (up to 4× album limit for split exports).
pub const MAX_OUTPUT_PIXELS: u64 = ALBUM_MAX_PIXELS * 4;
/// Maximum frames retained in one scrolling capture session.
pub const MAX_FRAMES: usize = 80;

const SAMPLE_COLS: usize = 128;

#[derive(Clone, Debug)]
pub struct ScrollFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl ScrollFrame {
    pub fn from_frame(frame: Frame) -> Self {
        Self {
            width: frame.bounds.width,
            height: frame.bounds.height,
            bgra: frame.bgra,
        }
    }

    pub fn memory_bytes(&self) -> usize {
        self.bgra.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollLimitReason {
    MemoryBudget,
    OutputSizeLimit,
    MaxFrames,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PushOutcome {
    Added,
    Duplicate,
    DimensionMismatch,
    LimitReached(ScrollLimitReason),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamJoin {
    pub overlap_px: u32,
    pub auto_overlap_px: u32,
    pub confidence: f32,
}

#[derive(Clone, Debug)]
pub struct ScrollSession {
    pub region: Region,
    pub frames: Vec<ScrollFrame>,
    pub joins: Vec<SeamJoin>,
    pub sticky_top_px: u32,
    pub sticky_bottom_px: u32,
    pub sticky_manual: bool,
    pub memory_limit_bytes: usize,
    pub output_pixel_limit: u64,
    pub album_pixel_limit: u64,
    pub album_max_height: u32,
    pub max_frames: usize,
    pub limit_hit: Option<ScrollLimitReason>,
    pub revision: u64,
}

impl ScrollSession {
    pub fn new(region: Region) -> Self {
        Self {
            region,
            frames: Vec::new(),
            joins: Vec::new(),
            sticky_top_px: 0,
            sticky_bottom_px: 0,
            sticky_manual: false,
            memory_limit_bytes: MAX_CAPTURE_MEMORY_BYTES,
            output_pixel_limit: MAX_OUTPUT_PIXELS,
            album_pixel_limit: ALBUM_MAX_PIXELS,
            album_max_height: ALBUM_MAX_HEIGHT,
            max_frames: MAX_FRAMES,
            limit_hit: None,
            revision: 1,
        }
    }

    pub fn width(&self) -> u32 {
        self.frames
            .first()
            .map_or(self.region.width, |f| f.width)
    }

    pub fn frame_height(&self) -> u32 {
        self.frames
            .first()
            .map_or(self.region.height, |f| f.height)
    }

    pub fn memory_used_bytes(&self) -> usize {
        self.frames.iter().map(ScrollFrame::memory_bytes).sum()
    }

    pub fn push_frame(&mut self, frame: ScrollFrame) -> PushOutcome {
        if frame.width == 0
            || frame.height == 0
            || frame.bgra.len() != frame.width as usize * frame.height as usize * 4
        {
            return PushOutcome::DimensionMismatch;
        }
        if let Some(first) = self.frames.first()
            && (first.width != frame.width || first.height != frame.height)
        {
            return PushOutcome::DimensionMismatch;
        }
        if let Some(last) = self.frames.last()
            && frames_nearly_identical(last, &frame)
        {
            return PushOutcome::Duplicate;
        }
        if self.frames.len() >= self.max_frames {
            self.limit_hit = Some(ScrollLimitReason::MaxFrames);
            return PushOutcome::LimitReached(ScrollLimitReason::MaxFrames);
        }
        if self.memory_used_bytes().saturating_add(frame.memory_bytes()) > self.memory_limit_bytes
        {
            self.limit_hit = Some(ScrollLimitReason::MemoryBudget);
            return PushOutcome::LimitReached(ScrollLimitReason::MemoryBudget);
        }

        if self.frames.is_empty() {
            let pixels = u64::from(frame.width) * u64::from(frame.height);
            if pixels > self.output_pixel_limit {
                self.limit_hit = Some(ScrollLimitReason::OutputSizeLimit);
                return PushOutcome::LimitReached(ScrollLimitReason::OutputSizeLimit);
            }
            self.frames.push(frame);
            self.revision = self.revision.wrapping_add(1);
            return PushOutcome::Added;
        }

        // Auto-detect or refine sticky top/bottom bars when adding frames.
        let prev = self.frames.last().unwrap();
        let (next_top, next_bottom) = if !self.sticky_manual {
            let (det_top, det_bot) = detect_sticky_bands(prev, &frame);
            if self.frames.len() == 1 {
                (det_top, det_bot)
            } else if self.frames.len() == 2 {
                // If a sticky header only pinned after leaving scroll Y=0 (frame 0 -> 1 had 0),
                // adopt it on frame 1 -> 2; otherwise keep the tighter common band.
                (
                    if self.sticky_top_px == 0 {
                        det_top
                    } else {
                        self.sticky_top_px.min(det_top)
                    },
                    if self.sticky_bottom_px == 0 {
                        det_bot
                    } else {
                        self.sticky_bottom_px.min(det_bot)
                    },
                )
            } else {
                (
                    self.sticky_top_px.min(det_top),
                    self.sticky_bottom_px.min(det_bot),
                )
            }
        } else {
            (self.sticky_top_px, self.sticky_bottom_px)
        };

        let join = find_best_overlap(prev, &frame, next_top, next_bottom);

        // Compute projected total height before committing to enforce output pixel cap.
        let projected_h = self.projected_stitched_height(&frame, next_top, next_bottom, join);
        if u64::from(frame.width) * u64::from(projected_h) > self.output_pixel_limit {
            self.limit_hit = Some(ScrollLimitReason::OutputSizeLimit);
            return PushOutcome::LimitReached(ScrollLimitReason::OutputSizeLimit);
        }

        let sticky_changed = !self.sticky_manual
            && (next_top != self.sticky_top_px || next_bottom != self.sticky_bottom_px);
        self.sticky_top_px = next_top;
        self.sticky_bottom_px = next_bottom;
        self.frames.push(frame);
        self.joins.push(join);
        if sticky_changed && self.frames.len() > 2 {
            self.recompute_all_overlaps();
        }
        self.revision = self.revision.wrapping_add(1);
        PushOutcome::Added
    }

    fn projected_stitched_height(
        &self,
        new_frame: &ScrollFrame,
        sticky_top: u32,
        sticky_bottom: u32,
        new_join: SeamJoin,
    ) -> u32 {
        let h = new_frame.height;
        let count = self.frames.len() + 1;
        let mut total = 0u64;
        for idx in 0..count {
            let overlap = if idx == 0 {
                0
            } else if idx - 1 < self.joins.len() {
                self.joins[idx - 1].overlap_px
            } else {
                new_join.overlap_px
            };
            let (start, end) = frame_row_span(idx, count, h, sticky_top, sticky_bottom, overlap);
            total += u64::from(end.saturating_sub(start));
        }
        total.min(u64::from(u32::MAX)) as u32
    }

    pub fn max_sticky_top(&self) -> u32 {
        let h = self.frame_height();
        (h * 45 / 100).min(h.saturating_sub(self.sticky_bottom_px + 16))
    }

    pub fn max_sticky_bottom(&self) -> u32 {
        let h = self.frame_height();
        (h * 35 / 100).min(h.saturating_sub(self.sticky_top_px + 16))
    }

    pub fn set_sticky_top(&mut self, px: u32) {
        let clamped = px.min(self.max_sticky_top());
        if clamped != self.sticky_top_px {
            self.sticky_top_px = clamped;
            self.sticky_manual = true;
            self.clamp_joins();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn set_sticky_bottom(&mut self, px: u32) {
        let clamped = px.min(self.max_sticky_bottom());
        if clamped != self.sticky_bottom_px {
            self.sticky_bottom_px = clamped;
            self.sticky_manual = true;
            self.clamp_joins();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub fn max_overlap_px(&self) -> u32 {
        self.frame_height()
            .saturating_sub(self.sticky_top_px.saturating_add(self.sticky_bottom_px))
            .saturating_sub(1)
    }

    fn clamp_joins(&mut self) {
        let max_ov = self.max_overlap_px();
        for join in &mut self.joins {
            join.overlap_px = join.overlap_px.min(max_ov);
        }
    }

    pub fn set_seam_overlap(&mut self, seam_idx: usize, overlap_px: u32) {
        let max_ov = self.max_overlap_px();
        if let Some(join) = self.joins.get_mut(seam_idx) {
            let clamped = overlap_px.min(max_ov);
            if join.overlap_px != clamped {
                join.overlap_px = clamped;
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    pub fn reset_seam_overlap(&mut self, seam_idx: usize) {
        let max_ov = self.max_overlap_px();
        if let Some(join) = self.joins.get_mut(seam_idx) {
            let next = join.auto_overlap_px.min(max_ov);
            if join.overlap_px != next {
                join.overlap_px = next;
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    pub fn recompute_all_overlaps(&mut self) {
        self.joins.clear();
        for pair in self.frames.windows(2) {
            self.joins.push(find_best_overlap(
                &pair[0],
                &pair[1],
                self.sticky_top_px,
                self.sticky_bottom_px,
            ));
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn remove_frame(&mut self, frame_idx: usize) -> bool {
        if self.frames.len() <= 1 || frame_idx >= self.frames.len() {
            return false;
        }
        self.frames.remove(frame_idx);
        self.limit_hit = None;
        self.recompute_all_overlaps();
        true
    }

    /// Returns `(frame_index, src_y_start, src_y_end, dst_y_start)` for each contributing band.
    pub fn frame_bands(&self) -> Vec<(usize, u32, u32, u32)> {
        let count = self.frames.len();
        let mut bands = Vec::with_capacity(count);
        let mut dst_y = 0u32;
        for idx in 0..count {
            let h = self.frames[idx].height;
            let overlap = if idx == 0 {
                0
            } else {
                self.joins.get(idx - 1).map_or(0, |j| j.overlap_px)
            };
            let (s0, s1) = frame_row_span(
                idx,
                count,
                h,
                self.sticky_top_px,
                self.sticky_bottom_px,
                overlap,
            );
            let span = s1.saturating_sub(s0);
            bands.push((idx, s0, s1, dst_y));
            dst_y = dst_y.saturating_add(span);
        }
        bands
    }

    pub fn stitched_height(&self) -> u32 {
        self.frame_bands()
            .last()
            .map_or(0, |&(_, s0, s1, dst_y)| dst_y.saturating_add(s1.saturating_sub(s0)))
    }

    pub fn stitched_pixels(&self) -> u64 {
        u64::from(self.width()) * u64::from(self.stitched_height())
    }

    /// Y coordinates of each seam between frame `i` and frame `i + 1` in the stitched canvas.
    pub fn seam_y_positions(&self) -> Vec<u32> {
        let bands = self.frame_bands();
        bands.iter().skip(1).map(|&(_, _, _, dst_y)| dst_y).collect()
    }

    /// True if a single stitched PNG would exceed the album/editor openable limits.
    pub fn exceeds_album_limit(&self) -> bool {
        let w = self.width();
        let h = self.stitched_height();
        let pixels = u64::from(w) * u64::from(h);
        let raw_bytes = pixels.saturating_mul(4);
        pixels > self.album_pixel_limit
            || h > self.album_max_height
            || raw_bytes > ALBUM_MAX_BYTES as u64
    }

    /// Splits `0..stitched_height` into contiguous `(y_start, y_end)` slices that each
    /// strictly satisfy the album's openable pixel, byte, and height limits.
    pub fn recommended_split_ranges(&self) -> Vec<(u32, u32)> {
        let w = self.width().max(1);
        let total_h = self.stitched_height();
        if total_h == 0 {
            return Vec::new();
        }
        let max_by_pixels = (self.album_pixel_limit / u64::from(w)).min(u64::from(u32::MAX)) as u32;
        let max_by_bytes = ((ALBUM_MAX_BYTES as u64 / 4) / u64::from(w)).min(u64::from(u32::MAX)) as u32;
        let max_slice_h = max_by_pixels
            .min(max_by_bytes)
            .min(self.album_max_height)
            .max(1);

        let mut parts = Vec::new();
        let mut y = 0u32;
        while y < total_h {
            let end = y.saturating_add(max_slice_h).min(total_h);
            parts.push((y, end));
            y = end;
        }
        parts
    }

    /// Renders only the vertical slice `[y_start, y_end)` directly into opaque BGRA bytes.
    pub fn render_slice_bgra(&self, y_start: u32, y_end: u32) -> Vec<u8> {
        let width = self.width() as usize;
        let total_h = self.stitched_height();
        let y0 = y_start.min(total_h);
        let y1 = y_end.min(total_h);
        if width == 0 || y1 <= y0 {
            return Vec::new();
        }
        let slice_h = (y1 - y0) as usize;
        let row_bytes = width * 4;
        let mut out = vec![0u8; slice_h * row_bytes];
        for (frame_idx, s0, s1, dst_y) in self.frame_bands() {
            let band_h = s1.saturating_sub(s0);
            if band_h == 0 {
                continue;
            }
            let band_end = dst_y.saturating_add(band_h);
            let copy_start = dst_y.max(y0);
            let copy_end = band_end.min(y1);
            if copy_end <= copy_start {
                continue;
            }
            let frame = &self.frames[frame_idx];
            let src_first_row = s0 + (copy_start - dst_y);
            let dst_first_row = copy_start - y0;
            let rows = (copy_end - copy_start) as usize;
            let src_off = src_first_row as usize * row_bytes;
            let dst_off = dst_first_row as usize * row_bytes;
            out[dst_off..dst_off + rows * row_bytes]
                .copy_from_slice(&frame.bgra[src_off..src_off + rows * row_bytes]);
        }
        for px in out.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        out
    }

    /// Renders a vertical slice `[y_start, y_end)` directly into RGBA pixels for egui preview.
    pub fn render_slice_color_image(
        &self,
        y_start: u32,
        y_end: u32,
        max_width: usize,
    ) -> eframe::egui::ColorImage {
        let w = self.width() as usize;
        let total_h = self.stitched_height();
        let y0 = y_start.min(total_h);
        let y1 = y_end.min(total_h);
        let h = y1.saturating_sub(y0) as usize;
        if w == 0 || h == 0 {
            return eframe::egui::ColorImage::new([1, 1], vec![eframe::egui::Color32::BLACK]);
        }
        let bgra = self.render_slice_bgra(y0, y1);
        let step = (w / max_width.max(1)).max(1);
        if step == 1 {
            let pixels = bgra
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| eframe::egui::Color32::from_rgb(p[2], p[1], p[0]))
                .collect();
            eframe::egui::ColorImage::new([w, h], pixels)
        } else {
            let dw = w.div_ceil(step);
            let dh = h.div_ceil(step);
            let mut pixels = Vec::with_capacity(dw * dh);
            for dy in 0..dh {
                let sy = (dy * step).min(h - 1);
                let row = sy * w * 4;
                for dx in 0..dw {
                    let sx = (dx * step).min(w - 1);
                    let i = row + sx * 4;
                    pixels.push(eframe::egui::Color32::from_rgb(
                        bgra[i + 2],
                        bgra[i + 1],
                        bgra[i],
                    ));
                }
            }
            eframe::egui::ColorImage::new([dw, dh], pixels)
        }
    }

    pub fn has_low_confidence_seams(&self) -> bool {
        self.joins.iter().any(|j| j.confidence < 0.75)
    }

    /// Renders a centered, aspect-ratio-safe closeup around `seam_y` for the review sidebar.
    /// Returns `(image, seam_vertical_fraction)`.
    pub fn render_seam_closeup(
        &self,
        seam_y: u32,
        target_w: usize,
        target_h: usize,
    ) -> Option<(eframe::egui::ColorImage, f32)> {
        let w = self.width() as usize;
        let total_h = self.stitched_height();
        if w == 0 || total_h == 0 || target_w == 0 || target_h == 0 {
            return None;
        }
        let half = (target_h as u32 / 2).clamp(32, 96);
        let y0 = seam_y.saturating_sub(half);
        let y1 = seam_y.saturating_add(half).min(total_h);
        if y1 <= y0 {
            return None;
        }
        let slice_h = (y1 - y0) as usize;
        let seam_frac = (seam_y.saturating_sub(y0) as f32 / slice_h.max(1) as f32).clamp(0.0, 1.0);
        let bgra = self.render_slice_bgra(y0, y1);
        // Keep aspect ratio true: show up to `target_w` source pixels (or mild 2x downsample for very wide pages)
        // centered horizontally so wide 1920px+ screenshots are never stretched vertically.
        let scale = if w > target_w * 3 {
            2usize
        } else {
            1usize
        };
        let crop_w = w.min(target_w * scale);
        let x0 = (w - crop_w) / 2;
        let dw = crop_w.div_ceil(scale).max(1);
        let dh = slice_h.div_ceil(scale).max(1);
        let mut pixels = Vec::with_capacity(dw * dh);
        for dy in 0..dh {
            let sy = (dy * scale).min(slice_h - 1);
            let row = sy * w * 4;
            for dx in 0..dw {
                let sx = (x0 + dx * scale).min(w - 1);
                let i = row + sx * 4;
                pixels.push(eframe::egui::Color32::from_rgb(
                    bgra[i + 2],
                    bgra[i + 1],
                    bgra[i],
                ));
            }
        }
        Some((eframe::egui::ColorImage::new([dw, dh], pixels), seam_frac))
    }

    pub fn compose_full_frame(&self) -> Result<Frame, String> {
        let w = self.width();
        let h = self.stitched_height();
        if w == 0 || h == 0 {
            return Err("No captured frames to stitch.".into());
        }
        if self.exceeds_album_limit() {
            return Err("Stitched image exceeds single-image album limits; export as split parts.".into());
        }
        let bgra = self.render_slice_bgra(0, h);
        Ok(Frame {
            bounds: Region {
                x: 0,
                y: 0,
                width: w,
                height: h,
            },
            bgra,
        })
    }

    pub fn export_single_png(&self, dir: &Path, stamp: &str) -> Result<PathBuf, String> {
        let frame = self.compose_full_frame()?;
        let png = crate::native::encode_png_for_disk(
            frame.bounds.width,
            frame.bounds.height,
            &frame.bgra,
        )
        .map_err(|e| format!("PNG encode failed: {e}"))?;
        crate::storage::new_png(dir, stamp, &png).map_err(|e| format!("Save failed: {e}"))
    }

    pub fn export_split_pngs(&self, dir: &Path, stamp: &str) -> Result<Vec<PathBuf>, String> {
        let w = self.width();
        let ranges = self.recommended_split_ranges();
        if w == 0 || ranges.is_empty() {
            return Err("No captured frames to export.".into());
        }
        let mut saved = Vec::with_capacity(ranges.len());
        for (idx, (y0, y1)) in ranges.into_iter().enumerate() {
            let h = y1 - y0;
            let bgra = self.render_slice_bgra(y0, y1);
            let png = crate::native::encode_png_for_disk(w, h, &bgra)
                .map_err(|e| format!("PNG encode failed for part {}: {e}", idx + 1))?;
            let part_stamp = format!("{stamp}_part{:02}", idx + 1);
            let path = crate::storage::new_png(dir, &part_stamp, &png)
                .map_err(|e| format!("Save failed for part {}: {e}", idx + 1))?;
            saved.push(path);
        }
        Ok(saved)
    }
}

fn frame_row_span(
    idx: usize,
    total_frames: usize,
    height: u32,
    sticky_top: u32,
    sticky_bottom: u32,
    overlap: u32,
) -> (u32, u32) {
    if total_frames <= 1 {
        return (0, height);
    }
    let start = if idx == 0 {
        0
    } else {
        sticky_top.saturating_add(overlap).min(height)
    };
    let end = if idx + 1 == total_frames {
        height
    } else {
        height.saturating_sub(sticky_bottom).max(start)
    };
    (start, end.max(start))
}

fn sample_columns(width: u32) -> Vec<usize> {
    let w = width as usize;
    if w == 0 {
        return Vec::new();
    }
    // Exclude rightmost scrollbar zone (~24 px or 8% of width) so scrollbar motion doesn't skew matching.
    let scrollbar_margin = (w / 12).min(24);
    let usable_w = w.saturating_sub(scrollbar_margin).max(1);
    let cols = usable_w.min(SAMPLE_COLS);
    if cols <= 1 {
        return vec![0];
    }
    (0..cols)
        .map(|i| (i * (usable_w - 1)) / (cols - 1))
        .collect()
}

fn row_mad(a: &ScrollFrame, ay: u32, b: &ScrollFrame, by: u32, cols: &[usize]) -> f32 {
    if cols.is_empty() {
        return 0.0;
    }
    let stride = a.width as usize * 4;
    let ar = ay as usize * stride;
    let br = by as usize * stride;
    let mut sum = 0u64;
    for &x in cols {
        let ao = ar + x * 4;
        let bo = br + x * 4;
        sum += u64::from(a.bgra[ao].abs_diff(b.bgra[bo]));
        sum += u64::from(a.bgra[ao + 1].abs_diff(b.bgra[bo + 1]));
        sum += u64::from(a.bgra[ao + 2].abs_diff(b.bgra[bo + 2]));
    }
    sum as f32 / (cols.len() as f32 * 3.0)
}

fn row_max_horizontal_contrast(frame: &ScrollFrame, y: u32, cols: &[usize]) -> u8 {
    if cols.len() < 2 {
        return 0;
    }
    let row = y as usize * frame.width as usize * 4;
    let first = row + cols[0] * 4;
    let (mut min_b, mut max_b) = (frame.bgra[first], frame.bgra[first]);
    let (mut min_g, mut max_g) = (frame.bgra[first + 1], frame.bgra[first + 1]);
    let (mut min_r, mut max_r) = (frame.bgra[first + 2], frame.bgra[first + 2]);
    for &x in &cols[1..] {
        let o = row + x * 4;
        min_b = min_b.min(frame.bgra[o]);
        max_b = max_b.max(frame.bgra[o]);
        min_g = min_g.min(frame.bgra[o + 1]);
        max_g = max_g.max(frame.bgra[o + 1]);
        min_r = min_r.min(frame.bgra[o + 2]);
        max_r = max_r.max(frame.bgra[o + 2]);
    }
    (max_b - min_b).max(max_g - min_g).max(max_r - min_r)
}

/// Returns true when two frames are visually unchanged (ignoring scrollbar and tiny caret blinks).
pub fn frames_nearly_identical(a: &ScrollFrame, b: &ScrollFrame) -> bool {
    if a.width != b.width || a.height != b.height || a.width == 0 || a.height == 0 {
        return false;
    }
    let cols = sample_columns(a.width);
    let rows = (a.height as usize).min(96);
    let mut diff_rows = 0usize;
    let mut total_mad = 0.0_f32;
    for i in 0..rows {
        let y = if rows <= 1 {
            0
        } else {
            ((i * (a.height as usize - 1)) / (rows - 1)) as u32
        };
        let mad = row_mad(a, y, b, y, &cols);
        total_mad += mad;
        if mad > 2.5 {
            diff_rows += 1;
        }
    }
    total_mad / rows as f32 <= 1.2 && diff_rows * 20 <= rows
}

/// Filters `cols` down to columns that visibly changed between `prev` and `next` in
/// `[y_start, y_end)`. Fixed sidebars, static scrollbars, and blank outer margins do not
/// move on scroll, so excluding them lets sticky-band detection and overlap matching focus
/// exclusively on the actual scrolling viewport content.
fn detect_active_columns(
    prev: &ScrollFrame,
    next: &ScrollFrame,
    y_start: u32,
    y_end: u32,
    all_cols: &[usize],
) -> Vec<usize> {
    if all_cols.len() <= 8 || y_end <= y_start {
        return all_cols.to_vec();
    }
    let span = (y_end - y_start) as usize;
    let rows = span.min(96);
    let stride = prev.width as usize * 4;
    let mut active = Vec::with_capacity(all_cols.len());
    for &x in all_cols {
        let mut diff_sum = 0u64;
        for i in 0..rows {
            let y = if rows <= 1 {
                y_start
            } else {
                y_start + ((i * (span - 1)) / (rows - 1)) as u32
            };
            let o = y as usize * stride + x * 4;
            diff_sum += u64::from(prev.bgra[o].abs_diff(next.bgra[o]));
            diff_sum += u64::from(prev.bgra[o + 1].abs_diff(next.bgra[o + 1]));
            diff_sum += u64::from(prev.bgra[o + 2].abs_diff(next.bgra[o + 2]));
        }
        let col_mad = diff_sum as f32 / (rows as f32 * 3.0);
        if col_mad > 2.5 {
            active.push(x);
        }
    }
    let min_active = (all_cols.len() / 10).clamp(4, 12);
    if active.len() >= min_active {
        active
    } else {
        all_cols.to_vec()
    }
}

/// Detects unchanged fixed top header and bottom footer bands between two consecutive frames.
pub fn detect_sticky_bands(prev: &ScrollFrame, next: &ScrollFrame) -> (u32, u32) {
    if prev.width != next.width || prev.height != next.height || prev.height < 32 {
        return (0, 0);
    }
    let all_cols = sample_columns(prev.width);
    let h = prev.height;
    // Discover scrolling columns from the central vertical band so fixed sidebars don't mask sticky headers.
    let active_cols = detect_active_columns(prev, next, h / 4, (h * 3) / 4, &all_cols);

    let max_top = (h * 40 / 100).min(h.saturating_sub(24));
    let mut top = 0u32;
    let mut top_has_detail = false;
    while top < max_top {
        if row_mad(prev, top, next, top, &active_cols) > 3.0 {
            break;
        }
        if row_max_horizontal_contrast(prev, top, &all_cols) >= 12
            || (top > 0 && row_mad(prev, top, prev, top - 1, &all_cols) >= 8.0)
        {
            top_has_detail = true;
        }
        top += 1;
    }
    // Avoid mistaking a flat blank top margin or an entire static page for a sticky header.
    if top < 8 || !top_has_detail || top >= max_top {
        top = 0;
    }

    let max_bot = (h * 30 / 100).min(h.saturating_sub(top + 24));
    let mut bot = 0u32;
    let mut bot_has_detail = false;
    while bot < max_bot {
        let y = h - 1 - bot;
        if row_mad(prev, y, next, y, &active_cols) > 3.0 {
            break;
        }
        if row_max_horizontal_contrast(prev, y, &all_cols) >= 12
            || (bot > 0 && row_mad(prev, y, prev, y + 1, &all_cols) >= 8.0)
        {
            bot_has_detail = true;
        }
        bot += 1;
    }
    if bot < 8 || !bot_has_detail || bot >= max_bot {
        bot = 0;
    }

    (top, bot)
}

/// Finds the vertical overlap (in pixels) between the bottom of `prev`'s scrollable body
/// and the top of `next`'s scrollable body.
pub fn find_best_overlap(
    prev: &ScrollFrame,
    next: &ScrollFrame,
    sticky_top: u32,
    sticky_bottom: u32,
) -> SeamJoin {
    if prev.width != next.width || prev.height != next.height || prev.width == 0 {
        return SeamJoin {
            overlap_px: 0,
            auto_overlap_px: 0,
            confidence: 0.0,
        };
    }
    let h = prev.height;
    let body_start = sticky_top.min(h);
    let body_end = h.saturating_sub(sticky_bottom).max(body_start);
    let body_h = body_end.saturating_sub(body_start);
    if body_h < 12 {
        return SeamJoin {
            overlap_px: 0,
            auto_overlap_px: 0,
            confidence: 0.0,
        };
    }

    let all_cols = sample_columns(prev.width);
    let cols = detect_active_columns(prev, next, body_start, body_end, &all_cols);
    let stride_fp = cols.len() * 3;
    let extract_fp = |frame: &ScrollFrame| -> (Vec<u8>, Vec<f32>) {
        let mut fp = Vec::with_capacity(body_h as usize * stride_fp);
        let mut energy = Vec::with_capacity(body_h as usize);
        let row_bytes = frame.width as usize * 4;
        for y in body_start..body_end {
            let row = y as usize * row_bytes;
            let mut e_sum = 0u64;
            let mut prev_rgb: Option<[u8; 3]> = None;
            for &x in &cols {
                let o = row + x * 4;
                let b = frame.bgra[o];
                let g = frame.bgra[o + 1];
                let r = frame.bgra[o + 2];
                fp.push(b);
                fp.push(g);
                fp.push(r);
                if let Some(p) = prev_rgb {
                    e_sum += u64::from(b.abs_diff(p[0]))
                        + u64::from(g.abs_diff(p[1]))
                        + u64::from(r.abs_diff(p[2]));
                }
                prev_rgb = Some([b, g, r]);
            }
            let denom = cols.len().saturating_sub(1).max(1) as f32 * 3.0;
            energy.push(e_sum as f32 / denom);
        }
        // Include vertical row-to-row contrast in energy so horizontal dividers/borders count as detail too.
        for r in 1..body_h as usize {
            let a = &fp[(r - 1) * stride_fp..r * stride_fp];
            let b = &fp[r * stride_fp..(r + 1) * stride_fp];
            let mut v_sum = 0u64;
            for (&x, &y) in a.iter().zip(b.iter()) {
                v_sum += u64::from(x.abs_diff(y));
            }
            let v_energy = v_sum as f32 / stride_fp.max(1) as f32;
            energy[r] = energy[r].max(v_energy);
        }
        (fp, energy)
    };

    let (fp_prev, energy_prev) = extract_fp(prev);
    let (fp_next, _energy_next) = extract_fp(next);

    // Clipped per-channel difference (capped at 48) makes matching resilient to small
    // localized overlays like floating chat buttons, tooltips, or hover highlights.
    let fp_row_mad = |p_row: usize, n_row: usize| -> f32 {
        let a = &fp_prev[p_row * stride_fp..(p_row + 1) * stride_fp];
        let b = &fp_next[n_row * stride_fp..(n_row + 1) * stride_fp];
        let mut sum = 0u64;
        for (&x, &y) in a.iter().zip(b.iter()) {
            sum += u64::from(x.abs_diff(y).min(48));
        }
        sum as f32 / stride_fp.max(1) as f32
    };

    let min_ov = (body_h / 10).clamp(8, 24).min(body_h.saturating_sub(2));
    let max_ov = body_h.saturating_sub(4).max(min_ov);

    let eval_overlap = |ov: u32, max_samples: usize| -> (f32, f32, f32) {
        let ov_u = ov as usize;
        let samples = ov_u.min(max_samples).max(1);
        let p_base = body_h as usize - ov_u;
        let mut mad_sum = 0.0_f32;
        let mut tex_mad_sum = 0.0_f32;
        let mut tex_count = 0usize;
        let mut inliers = 0usize;
        for s in 0..samples {
            let r = if samples == ov_u {
                s
            } else {
                (s * (ov_u - 1)) / (samples - 1).max(1)
            };
            let mad = fp_row_mad(p_base + r, r);
            mad_sum += mad;
            if mad <= 8.0 {
                inliers += 1;
            }
            if energy_prev[p_base + r] >= 1.5 {
                tex_mad_sum += mad;
                tex_count += 1;
            }
        }
        let mean_mad = mad_sum / samples as f32;
        let inlier_ratio = inliers as f32 / samples as f32;
        // Blend overall MAD with textured-row MAD so blank whitespace bands cannot beat real content.
        let short_penalty = if ov < 16 {
            4.5
        } else if ov < 32 {
            2.0
        } else {
            0.0
        };
        let score = if tex_count * 10 >= samples || tex_count >= 3 {
            let tex_mad = tex_mad_sum / tex_count as f32;
            0.60 * mean_mad + 0.40 * tex_mad + short_penalty
        } else {
            mean_mad + 8.0 + short_penalty
        };
        (mean_mad, score, inlier_ratio)
    };

    // Coarse search across candidate overlaps.
    let coarse_step = if body_h > 700 { 2u32 } else { 1u32 };
    let mut candidates: Vec<(u32, f32)> = Vec::new();
    let mut ov = min_ov;
    while ov <= max_ov {
        let (_mad, score, _inlier) = eval_overlap(ov, 48);
        if candidates.len() < 12 {
            candidates.push((ov, score));
            candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
        } else if score < candidates.last().unwrap().1 {
            candidates[11] = (ov, score);
            candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
        }
        ov = ov.saturating_add(coarse_step);
    }

    // Fine pixel-exact verification on the top candidates and their ±3 neighbors.
    let mut best_ov = 0u32;
    let mut best_mad = f32::INFINITY;
    let mut best_score = f32::INFINITY;
    let mut best_inlier = 0.0_f32;
    let mut tested = std::collections::HashSet::new();
    for (cand, _) in candidates {
        let lo = cand.saturating_sub(3).max(min_ov);
        let hi = cand.saturating_add(3).min(max_ov);
        for ov in lo..=hi {
            if !tested.insert(ov) {
                continue;
            }
            let (mad, score, inlier) = eval_overlap(ov, 256);
            if score < best_score - 0.15
                || ((score - best_score).abs() <= 0.15 && ov > best_ov)
            {
                best_score = score;
                best_mad = mad;
                best_ov = ov;
                best_inlier = inlier;
            }
        }
    }

    let accepted = best_mad.is_finite()
        && (best_mad <= 16.0 || (best_mad <= 22.0 && best_inlier >= 0.72));
    if !accepted {
        return SeamJoin {
            overlap_px: 0,
            auto_overlap_px: 0,
            confidence: 0.0,
        };
    }
    let mad_conf = (1.0 - best_mad / 24.0).clamp(0.0, 1.0);
    let confidence = (mad_conf * 0.65 + best_inlier * 0.35).clamp(0.0, 1.0);
    SeamJoin {
        overlap_px: best_ov,
        auto_overlap_px: best_ov,
        confidence,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthesizes a tall multi-line "page" with optional sticky header/footer and unique colored rows.
    fn make_synthetic_page(width: u32, body_height: u32) -> Vec<u8> {
        let mut bgra = vec![0u8; width as usize * body_height as usize * 4];
        for y in 0..body_height {
            for x in 0..width {
                let off = (y as usize * width as usize + x as usize) * 4;
                // Distinct deterministic pattern per row & column so overlap is unambiguous.
                let stripe = ((y / 16) * 53 + (y % 16) * 7) as u8;
                let text_bar = if (y % 16) >= 4 && (y % 16) <= 10 && ((x + y * 3) % 29) < 15 {
                    200u8
                } else {
                    40u8
                };
                bgra[off] = stripe.wrapping_add((x % 64) as u8);
                bgra[off + 1] = text_bar.wrapping_add((y.wrapping_mul(11) & 0x3f) as u8);
                bgra[off + 2] = ((y.wrapping_mul(37) ^ x.wrapping_mul(13)) & 0xff) as u8;
                bgra[off + 3] = 255;
            }
        }
        bgra
    }

    fn slice_viewport(
        page: &[u8],
        width: u32,
        scroll_y: u32,
        view_h: u32,
        sticky_top: u32,
        sticky_bottom: u32,
    ) -> ScrollFrame {
        let row_bytes = width as usize * 4;
        let mut bgra = vec![0u8; view_h as usize * row_bytes];
        // Draw sticky header with distinct horizontal pattern
        for y in 0..sticky_top {
            for x in 0..width {
                let o = (y as usize * width as usize + x as usize) * 4;
                bgra[o] = 30;
                bgra[o + 1] = if x < width / 3 { 180 } else { 60 };
                bgra[o + 2] = if y + 1 == sticky_top { 220 } else { 40 };
                bgra[o + 3] = 255;
            }
        }
        // Draw scrolled body
        let body_h = view_h - sticky_top - sticky_bottom;
        for row in 0..body_h {
            let src_y = scroll_y + row;
            let src_off = src_y as usize * row_bytes;
            let dst_off = (sticky_top + row) as usize * row_bytes;
            bgra[dst_off..dst_off + row_bytes]
                .copy_from_slice(&page[src_off..src_off + row_bytes]);
        }
        // Draw sticky footer
        for f in 0..sticky_bottom {
            let y = view_h - sticky_bottom + f;
            for x in 0..width {
                let o = (y as usize * width as usize + x as usize) * 4;
                bgra[o] = if x > width / 2 { 190 } else { 50 };
                bgra[o + 1] = 45;
                bgra[o + 2] = 70;
                bgra[o + 3] = 255;
            }
        }
        ScrollFrame {
            width,
            height: view_h,
            bgra,
        }
    }

    #[test]
    fn stitches_scrolled_frames_with_sticky_header_and_footer_and_allows_preview_adjustments() {
        let w = 240;
        let view_h = 200;
        let sticky_top = 28;
        let sticky_bot = 20;
        let body_h = view_h - sticky_top - sticky_bot; // 152
        let page = make_synthetic_page(w, 600);

        let f0 = slice_viewport(&page, w, 0, view_h, sticky_top, sticky_bot);
        let f1 = slice_viewport(&page, w, 100, view_h, sticky_top, sticky_bot); // 52 px overlap
        let f2 = slice_viewport(&page, w, 210, view_h, sticky_top, sticky_bot); // 42 px overlap

        let mut session = ScrollSession::new(Region {
            x: 100,
            y: 100,
            width: w,
            height: view_h,
        });
        assert_eq!(session.push_frame(f0.clone()), PushOutcome::Added);
        // Duplicate frame ignored cleanly
        assert_eq!(session.push_frame(f0), PushOutcome::Duplicate);
        assert_eq!(session.push_frame(f1), PushOutcome::Added);
        assert_eq!(session.push_frame(f2), PushOutcome::Added);

        assert_eq!(session.sticky_top_px, sticky_top);
        assert_eq!(session.sticky_bottom_px, sticky_bot);
        assert_eq!(session.joins.len(), 2);
        assert_eq!(session.joins[0].overlap_px, body_h - 100);
        assert_eq!(session.joins[1].overlap_px, body_h - 110);
        assert!(session.joins[0].confidence > 0.95);
        assert!(session.joins[1].confidence > 0.95);

        // Total height = sticky_top (28) + 210 + body_h (152) + sticky_bot (20) = 410
        assert_eq!(session.stitched_height(), sticky_top + 210 + body_h + sticky_bot);

        // Preview adjustment: user nudges seam 0 overlap and sticky header trim
        let h_before = session.stitched_height();
        session.set_seam_overlap(0, session.joins[0].overlap_px + 6);
        assert_eq!(session.stitched_height(), h_before - 6);
        session.reset_seam_overlap(0);
        assert_eq!(session.stitched_height(), h_before);

        session.set_sticky_top(sticky_top + 4);
        assert_eq!(session.sticky_top_px, sticky_top + 4);
        // Two frames after frame 0 each trim 4 extra header rows
        assert_eq!(session.stitched_height(), h_before - 8);
    }

    #[test]
    fn enforces_memory_limit_and_recommends_split_save_when_exceeding_album_limit() {
        let w = 200;
        let view_h = 120;
        let page = make_synthetic_page(w, 800);

        // 1) Memory budget limit stops capture cleanly
        let mut mem_session = ScrollSession::new(Region {
            x: 0,
            y: 0,
            width: w,
            height: view_h,
        });
        let frame_bytes = (w * view_h * 4) as usize;
        mem_session.memory_limit_bytes = frame_bytes * 2 + 10;
        assert_eq!(
            mem_session.push_frame(slice_viewport(&page, w, 0, view_h, 0, 0)),
            PushOutcome::Added
        );
        assert_eq!(
            mem_session.push_frame(slice_viewport(&page, w, 80, view_h, 0, 0)),
            PushOutcome::Added
        );
        assert_eq!(
            mem_session.push_frame(slice_viewport(&page, w, 160, view_h, 0, 0)),
            PushOutcome::LimitReached(ScrollLimitReason::MemoryBudget)
        );
        assert_eq!(mem_session.limit_hit, Some(ScrollLimitReason::MemoryBudget));

        // 2) Album pixel/height limit triggers split-save recommendation & exports valid album-openable PNG parts
        let mut split_session = ScrollSession::new(Region {
            x: 0,
            y: 0,
            width: w,
            height: view_h,
        });
        split_session.album_pixel_limit = 40_000; // 200 * 200 max per album image
        split_session.album_max_height = 200;
        split_session.output_pixel_limit = 200_000;
        for step in 0..5 {
            assert_eq!(
                split_session.push_frame(slice_viewport(&page, w, step * 80, view_h, 0, 0)),
                PushOutcome::Added
            );
        }
        // Stitched height = 120 + 4*80 = 440 px -> 88,000 px > 40,000 album limit -> 3 parts (200, 200, 40)
        assert_eq!(split_session.stitched_height(), 440);
        assert!(split_session.exceeds_album_limit());
        assert!(split_session.compose_full_frame().is_err());

        let ranges = split_session.recommended_split_ranges();
        assert_eq!(ranges, vec![(0, 200), (200, 400), (400, 440)]);

        let dir = tempfile::tempdir().unwrap();
        let saved = split_session.export_split_pngs(dir.path(), "scroll_test").unwrap();
        assert_eq!(saved.len(), 3);
        let mut total_h = 0u32;
        for (idx, path) in saved.iter().enumerate() {
            let (_bgra, [dw, dh]) = crate::png_image::decode_bgra(path).unwrap();
            assert_eq!(dw, w);
            assert_eq!(dh, ranges[idx].1 - ranges[idx].0);
            assert!(u64::from(dw) * u64::from(dh) <= split_session.album_pixel_limit);
            total_h += dh;
        }
        assert_eq!(total_h, 440);
    }

    #[test]
    fn scrollbar_motion_and_frame_removal_keep_stitch_accurate() {
        let w = 260;
        let view_h = 180;
        let sticky_top = 24;
        let page = make_synthetic_page(w, 600);

        let mut f0 = slice_viewport(&page, w, 0, view_h, sticky_top, 0);
        let mut f1 = slice_viewport(&page, w, 90, view_h, sticky_top, 0);
        let mut f2 = slice_viewport(&page, w, 170, view_h, sticky_top, 0);

        // Paint a moving scrollbar thumb on the rightmost 14 px of each frame
        for (idx, f) in [&mut f0, &mut f1, &mut f2].into_iter().enumerate() {
            let thumb_y = 30 + idx as u32 * 40;
            for y in thumb_y..(thumb_y + 30).min(view_h) {
                for x in (w - 14)..w {
                    let o = (y as usize * w as usize + x as usize) * 4;
                    f.bgra[o] = 250;
                    f.bgra[o + 1] = 250;
                    f.bgra[o + 2] = 250;
                }
            }
        }

        let mut session = ScrollSession::new(Region {
            x: 0,
            y: 0,
            width: w,
            height: view_h,
        });
        assert_eq!(session.push_frame(f0), PushOutcome::Added);
        assert_eq!(session.push_frame(f1), PushOutcome::Added);
        assert_eq!(session.push_frame(f2), PushOutcome::Added);
        assert_eq!(session.sticky_top_px, sticky_top);
        assert_eq!(session.stitched_height(), view_h + 170);

        // Removing the middle frame recomputes the join between f0 and f2 cleanly
        assert!(session.remove_frame(1));
        assert_eq!(session.frames.len(), 2);
        assert_eq!(session.joins.len(), 1);

        // Rendering a preview slice past stitched_height clamps cleanly without panicking.
        let total = session.stitched_height();
        let img = session.render_slice_color_image(total.saturating_sub(20), total + 200, 1400);
        assert_eq!(img.size, [w as usize, 20]);
    }

    #[test]
    fn stitches_accurately_with_fixed_left_sidebar_and_sticky_header() {
        let w = 400u32;
        let sidebar_w = 120u32;
        let view_h = 220u32;
        let sticky_top = 32u32;
        let body_h = view_h - sticky_top;
        let page = make_synthetic_page(w, 700);

        let paint_sidebar = |frame: &mut ScrollFrame| {
            // Paint a rich, high-contrast fixed left navigation sidebar that never scrolls.
            for y in sticky_top..frame.height {
                for x in 0..sidebar_w {
                    let o = (y as usize * frame.width as usize + x as usize) * 4;
                    let item = ((y / 24) * 41) as u8;
                    frame.bgra[o] = 24 + (item & 0x3f);
                    frame.bgra[o + 1] = if (y % 24) < 12 && x > 14 && x < sidebar_w - 18 {
                        210
                    } else {
                        35
                    };
                    frame.bgra[o + 2] = 48 + ((x * 2) as u8 & 0x3f);
                    frame.bgra[o + 3] = 255;
                }
            }
        };

        let mut f0 = slice_viewport(&page, w, 0, view_h, sticky_top, 0);
        let mut f1 = slice_viewport(&page, w, 96, view_h, sticky_top, 0);
        let mut f2 = slice_viewport(&page, w, 192, view_h, sticky_top, 0);
        for f in [&mut f0, &mut f1, &mut f2] {
            paint_sidebar(f);
        }

        let mut session = ScrollSession::new(Region {
            x: 0,
            y: 0,
            width: w,
            height: view_h,
        });
        assert_eq!(session.push_frame(f0), PushOutcome::Added);
        assert_eq!(session.push_frame(f1), PushOutcome::Added);
        assert_eq!(session.push_frame(f2), PushOutcome::Added);

        assert_eq!(session.sticky_top_px, sticky_top);
        assert_eq!(session.joins.len(), 2);
        assert_eq!(session.joins[0].overlap_px, body_h - 96);
        assert_eq!(session.joins[1].overlap_px, body_h - 96);
        assert!(!session.has_low_confidence_seams());
        assert_eq!(session.stitched_height(), view_h + 192);
    }
}
