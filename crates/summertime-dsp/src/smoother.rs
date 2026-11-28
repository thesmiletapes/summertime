//! One-pole parameter smoother for zipper-free real-time modulation.

use crate::denormal::flush_subnormal;

/// Exponential one-pole parameter smoother with exact target snapping.
#[derive(Debug, Clone, Copy)]
pub struct Smoother {
    current: f32,
    target: f32,
    coeff: f32,
}

impl Smoother {
    const SNAP_EPS: f32 = 1e-6;

    /// Creates a smoother initialized to `initial` with the given time constant in ms.
    pub fn new(initial: f32, time_ms: f32, sample_rate: f32) -> Self {
        let mut s = Self {
            current: initial,
            target: initial,
            coeff: 1.0,
        };
        s.set_time_ms(time_ms, sample_rate);
        s
    }

    /// Recomputes the smoothing coefficient for a new sample rate or settling time.
    pub fn set_time_ms(&mut self, time_ms: f32, sample_rate: f32) {
        let sr = sample_rate.max(1.0);
        if time_ms <= 0.0 {
            self.coeff = 1.0;
            return;
        }
        // ~98% settling within `time_ms` (tau = time_ms / 4).
        let tau_samples = (time_ms * 0.001 * sr) * 0.25;
        self.coeff = 1.0 - (-1.0 / tau_samples.max(1.0)).exp();
    }

    /// Updates the target value without resetting current state.
    #[inline(always)]
    pub fn set_target(&mut self, target: f32) {
        self.target = if target.is_finite() { target } else { 0.0 };
    }

    /// Immediately snaps current and target values to `value`.
    #[inline(always)]
    pub fn reset(&mut self, value: f32) {
        let v = if value.is_finite() { value } else { 0.0 };
        self.current = v;
        self.target = v;
    }

    /// Advances the smoother by one sample and returns the smoothed value.
    #[inline(always)]
    pub fn advance(&mut self) -> f32 {
        let diff = self.target - self.current;
        if diff.abs() <= Self::SNAP_EPS {
            self.current = self.target;
        } else {
            self.current = flush_subnormal(self.current + self.coeff * diff);
        }
        self.current
    }

    /// Returns the current smoothed value without advancing.
    #[inline(always)]
    pub fn current(&self) -> f32 {
        self.current
    }

    /// Returns `true` when the smoother has settled at its target.
    #[inline(always)]
    pub fn is_settled(&self) -> bool {
        self.current == self.target
    }
}
