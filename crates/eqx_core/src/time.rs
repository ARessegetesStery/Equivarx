use std::time::{Duration, Instant};

/// Configures how [`crate::app::App`] advances [`FrameTime`] on each tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FrameClock {
    /// Measures real monotonic elapsed time between ticks using [`Instant`].
    #[default]
    WallClock,
    /// Advances by a fixed [`Duration`] on every tick regardless of wall time.
    FixedStep(Duration),
}

/// Read-only snapshot of the current frame's timing exposed via
/// [`crate::context::AppContext::time`].
///
/// Before the first tick (`setup` / `init`), `frame_count` is `0` and both
/// `delta` and `elapsed` are [`Duration::ZERO`]. On the first tick,
/// `frame_count` becomes `1`, maintaining `elapsed == sum of deltas`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameTime {
    frame_count: u64,
    delta: Duration,
    elapsed: Duration,
}

impl FrameTime {
    /// Returns `0` before the first tick, `1` on the first tick, and increments
    /// by `1` per tick thereafter.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Elapsed duration of the current tick.
    pub fn delta(&self) -> Duration {
        self.delta
    }

    /// Elapsed duration of the current tick in `f32` seconds.
    pub fn delta_secs(&self) -> f32 {
        self.delta.as_secs_f32()
    }

    /// Elapsed duration of the current tick in `f64` seconds.
    pub fn delta_secs_f64(&self) -> f64 {
        self.delta.as_secs_f64()
    }

    /// Total accumulated elapsed duration across all ticks so far.
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// Total accumulated elapsed duration in `f32` seconds.
    pub fn elapsed_secs(&self) -> f32 {
        self.elapsed.as_secs_f32()
    }

    /// Total accumulated elapsed duration in `f64` seconds.
    pub fn elapsed_secs_f64(&self) -> f64 {
        self.elapsed.as_secs_f64()
    }
}

/// Internal clock state owned by [`crate::app::App`] to drive [`FrameTime`].
pub(crate) struct ClockDriver {
    clock: FrameClock,
    last_tick: Option<Instant>,
}

impl ClockDriver {
    pub(crate) fn new(clock: FrameClock) -> Self {
        Self {
            clock,
            last_tick: None,
        }
    }

    pub(crate) fn set_clock(&mut self, clock: FrameClock) {
        self.clock = clock;
    }

    /// Anchors the monotonic timestamp once module initialization completes so
    /// initialization duration does not inflate frame 1's delta.
    pub(crate) fn anchor(&mut self) {
        self.last_tick = Some(Instant::now());
    }

    pub(crate) fn advance(&mut self, time: &mut FrameTime) {
        let delta = match self.clock {
            FrameClock::WallClock => {
                let now = Instant::now();
                let dt = self
                    .last_tick
                    .map_or(Duration::ZERO, |prev| now.saturating_duration_since(prev));
                self.last_tick = Some(now);
                dt
            }
            FrameClock::FixedStep(step) => step,
        };
        time.frame_count += 1;
        time.delta = delta;
        time.elapsed += delta;
    }
}

#[cfg(test)]
mod tests {
    use super::{ClockDriver, FrameClock, FrameTime};
    use std::time::Duration;

    #[test]
    fn fixed_step_accumulates_exact_duration_with_zero_drift() {
        let step = Duration::from_millis(16);
        let mut driver = ClockDriver::new(FrameClock::FixedStep(step));
        let mut time = FrameTime::default();

        assert_eq!(time.frame_count(), 0);
        assert_eq!(time.delta(), Duration::ZERO);
        assert_eq!(time.elapsed(), Duration::ZERO);

        for expected_frame in 1..=5 {
            driver.advance(&mut time);
            assert_eq!(time.frame_count(), expected_frame);
            assert_eq!(time.delta(), step);
            assert_eq!(
                time.elapsed(),
                step * u32::try_from(expected_frame).unwrap()
            );
        }
        assert_eq!(time.frame_count(), 5);
        assert_eq!(time.elapsed(), Duration::from_millis(80));
        assert!((time.delta_secs() - 0.016).abs() < 1e-6);
        assert!((time.elapsed_secs() - 0.080).abs() < 1e-6);
        assert!((time.delta_secs_f64() - 0.016).abs() < 1e-12);
        assert!((time.elapsed_secs_f64() - 0.080).abs() < 1e-12);
    }

    #[test]
    fn wall_clock_is_monotonic_and_elapsed_equals_sum_of_deltas() {
        let mut driver = ClockDriver::new(FrameClock::WallClock);
        let mut time = FrameTime::default();
        driver.anchor();

        std::thread::sleep(Duration::from_millis(2));

        let mut prev_elapsed = Duration::ZERO;
        let mut delta_sum = Duration::ZERO;
        for expected_frame in 1..=5 {
            driver.advance(&mut time);
            assert_eq!(time.frame_count(), expected_frame);
            assert!(time.elapsed() >= prev_elapsed);
            delta_sum += time.delta();
            assert_eq!(time.elapsed(), delta_sum);
            prev_elapsed = time.elapsed();
        }
        assert!(time.elapsed() > Duration::ZERO);
    }
}
