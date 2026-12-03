//! Frames per second in the GPU front-end.
//!
//! The budget is 60 fps at 200x60 cells, so the window needs a meter that
//! reports the real rate instead of a frame counter in the status line. The
//! clock is injectable so the arithmetic is testable without sleeping.

use std::time::{Duration, Instant};

/// How much time one sample covers.
const WINDOW: Duration = Duration::from_secs(1);

/// Counts frames and turns them into a rate once per second.
#[derive(Debug)]
pub struct Meter {
    frames: u32,
    window_start: Instant,
    last: Option<f32>,
}

impl Meter {
    pub fn new() -> Self {
        Self::starting_at(Instant::now())
    }

    fn starting_at(window_start: Instant) -> Self {
        Self {
            frames: 0,
            window_start,
            last: None,
        }
    }

    /// Records one painted frame.
    pub fn tick(&mut self) {
        self.frames += 1;
    }

    /// The rate for the last full window, or `None` while the window is open.
    pub fn sample(&mut self) -> Option<f32> {
        let elapsed = self.window_start.elapsed();
        if elapsed < WINDOW {
            return None;
        }
        let fps = self.frames as f32 / elapsed.as_secs_f32();
        self.frames = 0;
        self.window_start = Instant::now();
        self.last = Some(fps);
        Some(fps)
    }

    /// Last measured rate, so the title keeps showing it between samples.
    pub fn last(&self) -> Option<f32> {
        self.last
    }
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_frames_into_a_rate() {
        let mut meter = Meter::starting_at(Instant::now() - Duration::from_secs(2));
        meter.tick();
        meter.tick();
        let fps = meter.sample().expect("window is over");
        assert!((fps - 1.0).abs() < 0.5, "two frames in two seconds: {fps}");
        assert_eq!(meter.last(), Some(fps));
    }

    #[test]
    fn waits_for_a_full_window() {
        let mut meter = Meter::new();
        meter.tick();
        assert_eq!(meter.sample(), None);
        assert_eq!(meter.last(), None);
    }
}
