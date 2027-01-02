//! Wesley observation engine.
//!
//! Cheap frame-space reasoning that keeps the expensive parts from
//! running: FlashCUA's profile showed only 0.49-1.83% of pixels change
//! between agent steps, so full-frame work on every frame is waste.
//! Wesley's Kotlin capture layer hands frames in; this crate decides
//! three things without touching a model:
//!
//! - how much of the screen actually changed (delta ratio, computed on
//!   a sampled grid so it stays cheap on low-end devices);
//! - whether the screen has settled after an action (the settle
//!   screenshot FlashCUA uses to kill repeat-click loops);
//! - whether an idle screen even deserves another read (the idle-read
//!   cap: at most ~2 reads a second when nothing is happening).

/// Sampling stride for the delta grid. 4 means every 4th pixel in each
/// axis is compared: 16x fewer pixel comparisons than a full diff.
pub const DEFAULT_SAMPLE_STEP: usize = 4;

/// A sampled pixel counts as changed only when a channel differs by
/// more than this (strictly greater). Compositor noise and JPEG-ish
/// dithering below this threshold are not motion.
pub const DEFAULT_EPSILON: u8 = 8;

/// A dirty region in frame coordinates, the rectangle a downstream
/// consumer may re-read or re-encode instead of the whole frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// Dirty-region ROI computation: split the frame into `tile`-sized
/// tiles, measure each tile's delta on the same sampled grid, and
/// return the tiles at or above `threshold` as rectangles. This is
/// what turns "2% of the screen changed" into "these four tiles
/// changed": re-encoders, uploaders and the model's screen reader can
/// then work on regions instead of full frames.
pub fn dirty_tiles(
    a: &[u8],
    b: &[u8],
    width: usize,
    height: usize,
    tile: usize,
    params: DiffParams,
    threshold: f32,
) -> Result<Vec<Rect>, ObsError> {
    let sample_step = params.sample_step;
    let epsilon = params.epsilon;
    if tile == 0 || width == 0 || height == 0 {
        return Err(ObsError::EmptyGrid);
    }
    let expected = width.checked_mul(height).and_then(|p| p.checked_mul(4));
    if expected.is_none_or(|e| a.len() != e || b.len() != e) {
        return Err(ObsError::FrameShapeMismatch);
    }
    let step = sample_step.max(1);
    let mut rects = Vec::new();
    for ty in (0..height).step_by(tile) {
        for tx in (0..width).step_by(tile) {
            let tw = tile.min(width - tx);
            let th = tile.min(height - ty);
            let mut changed = 0u64;
            let mut sampled = 0u64;
            for y in (ty..ty + th).step_by(step) {
                for x in (tx..tx + tw).step_by(step) {
                    let idx = (y * width + x) * 4;
                    sampled += 1;
                    if (0..4).any(|c| a[idx + c].abs_diff(b[idx + c]) > epsilon) {
                        changed += 1;
                    }
                }
            }
            if sampled > 0 && (changed as f32 / sampled as f32) >= threshold {
                rects.push(Rect {
                    x: tx as u32,
                    y: ty as u32,
                    w: tw as u32,
                    h: th as u32,
                });
            }
        }
    }
    if rects.is_empty() && width < tile && height < tile {
        // a frame smaller than one tile still ran the math above; the
        // empty result is meaningful, not an error
        return Ok(rects);
    }
    Ok(rects)
}

/// Sampling parameters shared by the delta functions.
#[derive(Debug, Clone, Copy)]
pub struct DiffParams {
    pub sample_step: usize,
    pub epsilon: u8,
}

impl Default for DiffParams {
    fn default() -> Self {
        Self {
            sample_step: DEFAULT_SAMPLE_STEP,
            epsilon: DEFAULT_EPSILON,
        }
    }
}

/// Errors from frame comparison.
#[derive(Debug, PartialEq, Eq)]
pub enum ObsError {
    /// The two buffers differ in length, or do not match width x
    /// height x 4 (RGBA8). Never guess or clip to fit.
    FrameShapeMismatch,
    /// Zero sampled pixels: the frame is too small for the stride.
    EmptyGrid,
}

impl std::fmt::Display for ObsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ObsError::FrameShapeMismatch => f.write_str("frame shape mismatch"),
            ObsError::EmptyGrid => f.write_str("empty sample grid"),
        }
    }
}
impl std::error::Error for ObsError {}

/// Fraction of sampled pixels that differ between two RGBA8 frames.
/// On a full sample grid (step 1) this is the exact changed-pixel
/// ratio; larger strides trade a little precision for a lot of speed.
pub fn delta_ratio(
    a: &[u8],
    b: &[u8],
    width: usize,
    height: usize,
    sample_step: usize,
    epsilon: u8,
) -> Result<f32, ObsError> {
    if width == 0 || height == 0 {
        return Err(ObsError::EmptyGrid);
    }
    let expected = width.checked_mul(height).and_then(|p| p.checked_mul(4));
    if expected.is_none_or(|e| a.len() != e || b.len() != e) {
        return Err(ObsError::FrameShapeMismatch);
    }
    let step = sample_step.max(1);
    let mut changed = 0u64;
    let mut sampled = 0u64;
    for y in (0..height).step_by(step) {
        for x in (0..width).step_by(step) {
            let idx = (y * width + x) * 4;
            let pa = &a[idx..idx + 4];
            let pb = &b[idx..idx + 4];
            sampled += 1;
            if (0..4).any(|c| pa[c].abs_diff(pb[c]) > epsilon) {
                changed += 1;
            }
        }
    }
    if sampled == 0 {
        return Err(ObsError::EmptyGrid);
    }
    Ok(changed as f32 / sampled as f32)
}

/// True when a frame is worth sending anywhere (upload, re-encode,
/// re-read). The threshold is the dirty threshold from the mandate's
/// efficiency ladder: below it the frame is treated as unchanged and
/// only the change counter advances.
pub fn is_dirty(ratio: f32, threshold: f32) -> bool {
    ratio >= threshold
}

/// Settle detection after an action: the screen is settled when it has
/// been below the motion threshold for `settle_ms` continuously.
/// FlashCUA uses roughly 40 ms; animations and pushed-new-content
/// redraws keep the counter alive, so the executor does not fire the
/// next observation at a mid-transition frame.
#[derive(Debug)]
pub struct SettleDetector {
    threshold: f32,
    settle_ms: u64,
    last_motion_ms: Option<u64>,
    last_settled_report: bool,
}

impl SettleDetector {
    pub fn new(threshold: f32, settle_ms: u64) -> Self {
        Self {
            threshold,
            settle_ms,
            last_motion_ms: None,
            last_settled_report: false,
        }
    }

    /// Feed one inter-frame delta observed at `now_ms`. Returns true
    /// exactly once per settled period: at the moment the screen has
    /// been still for the full settle window. Before any frame has
    /// been seen it reports unsettled.
    pub fn observe(&mut self, delta: f32, now_ms: u64) -> bool {
        if delta >= self.threshold {
            self.last_motion_ms = Some(now_ms);
            self.last_settled_report = false;
            return false;
        }
        let Some(last_motion) = self.last_motion_ms else {
            // nothing has moved yet in this session; stillness counts
            self.last_motion_ms = Some(now_ms);
            self.last_settled_report = true;
            return true;
        };
        let settled = now_ms.saturating_sub(last_motion) >= self.settle_ms;
        if settled && !self.last_settled_report {
            self.last_settled_report = true;
            true
        } else {
            false
        }
    }

    pub fn settle_ms(&self) -> u64 {
        self.settle_ms
    }
}

/// Idle-read gate: caps how often a still screen is re-read. The
/// executor asks before every read; `request` says whether this one
/// may run. Forced reads (right after an action, a user barge-in) are
/// always allowed and reset the cap window, since post-action reads
/// are exactly what the settle detector needs.
#[derive(Debug)]
pub struct ReadGate {
    min_interval_ms: u64,
    last_read_ms: Option<u64>,
}

impl ReadGate {
    pub fn new(min_interval_ms: u64) -> Self {
        Self {
            min_interval_ms,
            last_read_ms: None,
        }
    }

    pub fn request(&mut self, now_ms: u64, forced: bool) -> bool {
        match self.last_read_ms {
            None => {
                self.last_read_ms = Some(now_ms);
                true
            }
            Some(last) => {
                if forced || now_ms.saturating_sub(last) >= self.min_interval_ms {
                    self.last_read_ms = Some(now_ms);
                    true
                } else {
                    false
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: usize, h: usize, rgba: [u8; 4]) -> Vec<u8> {
        (0..w * h).flat_map(|_| rgba).collect()
    }

    #[test]
    fn identical_frames_have_zero_delta() {
        let a = solid(16, 16, [10, 20, 30, 255]);
        let b = solid(16, 16, [10, 20, 30, 255]);
        assert_eq!(delta_ratio(&a, &b, 16, 16, 4, 8).unwrap(), 0.0);
    }

    #[test]
    fn one_changed_pixel_is_detected_on_full_and_sampled_grid() {
        let base = solid(16, 16, [10, 20, 30, 255]);
        // pixel (4, 4) sits on the step-4 lattice
        let mut on_lattice = base.clone();
        on_lattice[(4 * 16 + 4) * 4] = 200;
        let sampled = delta_ratio(&on_lattice, &base, 16, 16, 4, 8).unwrap();
        assert!(sampled > 0.0, "on-lattice change must be seen");
        // pixel (5, 5) is off the lattice: invisible to stride 4, but
        // a full scan sees it
        let mut off_lattice = base.clone();
        off_lattice[(5 * 16 + 5) * 4] = 200;
        assert_eq!(delta_ratio(&off_lattice, &base, 16, 16, 4, 8).unwrap(), 0.0);
        assert!(delta_ratio(&off_lattice, &base, 16, 16, 1, 8).unwrap() > 0.0);
    }

    #[test]
    fn epsilon_threshold_is_strict() {
        let a = solid(16, 16, [10, 20, 30, 255]);
        let mut b = a.clone();
        b[0] = 18; // |18-10| == 8 == epsilon, not strictly greater
        assert_eq!(delta_ratio(&a, &b, 16, 16, 1, 8).unwrap(), 0.0);
        b[0] = 19;
        assert!(delta_ratio(&a, &b, 16, 16, 1, 8).unwrap() > 0.0);
    }

    #[test]
    fn shape_mismatch_and_empty_grid_are_errors() {
        let a = solid(4, 4, [0, 0, 0, 255]);
        let b = solid(4, 5, [0, 0, 0, 255]);
        assert_eq!(
            delta_ratio(&a, &b, 4, 4, 1, 8),
            Err(ObsError::FrameShapeMismatch)
        );
        assert_eq!(delta_ratio(&[], &[], 0, 0, 1, 8), Err(ObsError::EmptyGrid));
    }

    #[test]
    fn dirty_threshold_decides_upload() {
        assert!(is_dirty(0.02, 0.01));
        assert!(!is_dirty(0.005, 0.01));
    }

    #[test]
    fn settle_detector_settles_once_per_still_period() {
        // 40 ms settle window
        let mut s = SettleDetector::new(0.01, 40);
        // action fired at t=0: big delta (the tap ripple)
        assert!(!s.observe(0.5, 0));
        // tiny compositor noise below threshold, but window not over
        assert!(!s.observe(0.001, 30));
        // window over: settled, exactly once
        assert!(s.observe(0.001, 45));
        // still settled: no second report
        assert!(!s.observe(0.001, 50));
        // motion again: unsettled until the window passes again
        assert!(!s.observe(0.9, 60));
        assert!(!s.observe(0.001, 80));
        assert!(s.observe(0.001, 105));
    }

    #[test]
    fn settle_detector_treats_initial_stillness_as_settled() {
        let mut s = SettleDetector::new(0.01, 40);
        assert!(s.observe(0.0, 100));
        assert!(!s.observe(0.0, 200));
    }

    #[test]
    fn dirty_tiles_returns_only_the_changed_region() {
        let base = solid(32, 32, [10, 20, 30, 255]);
        let mut frame = base.clone();
        // change one pixel inside tile (1, 0) with tile size 16,
        // on the step-4 lattice: (x=20, y=4)
        let idx = (4 * 32 + 20) * 4;
        frame[idx] = 220;
        let rects = dirty_tiles(&frame, &base, 32, 32, 16, DiffParams::default(), 0.001).unwrap();
        assert_eq!(rects.len(), 1);
        assert_eq!(
            rects[0],
            Rect {
                x: 16,
                y: 0,
                w: 16,
                h: 16
            }
        );
    }

    #[test]
    fn dirty_tiles_edge_tiles_are_clamped_to_the_frame() {
        let base = solid(20, 20, [10, 20, 30, 255]);
        let mut frame = base.clone();
        frame[(19 * 20 + 19) * 4] = 250;
        let rects = dirty_tiles(
            &frame,
            &base,
            20,
            20,
            16,
            DiffParams {
                sample_step: 1,
                epsilon: 8,
            },
            0.001,
        )
        .unwrap();
        assert_eq!(rects.len(), 1);
        assert_eq!(
            rects[0],
            Rect {
                x: 16,
                y: 16,
                w: 4,
                h: 4
            }
        );
    }

    #[test]
    fn dirty_tiles_still_frame_has_no_rois() {
        let a = solid(32, 32, [10, 20, 30, 255]);
        assert!(
            dirty_tiles(&a, &a, 32, 32, 16, DiffParams::default(), 0.001)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn read_gate_caps_idle_reads_and_always_admits_forced() {
        let mut g = ReadGate::new(500);
        assert!(g.request(0, false));
        assert!(!g.request(100, false));
        assert!(!g.request(499, false));
        assert!(g.request(500, false));
        // a forced read inside the window is admitted and resets it
        assert!(g.request(600, true));
        assert!(!g.request(800, false));
        assert!(g.request(1100, false));
    }
}
