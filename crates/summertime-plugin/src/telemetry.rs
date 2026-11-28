use std::sync::atomic::{AtomicU32, Ordering};

/// Lock-free audio-to-GUI peak telemetry bridge using `Relaxed` atomics.
pub struct UiTelemetry {
    out_peak_bits: AtomicU32,
    noise_env_bits: AtomicU32,
}

impl UiTelemetry {
    /// Creates a zero-initialized telemetry bridge.
    pub fn new() -> Self {
        let zero = 0.0_f32.to_bits();
        Self {
            out_peak_bits: AtomicU32::new(zero),
            noise_env_bits: AtomicU32::new(zero),
        }
    }

    /// Records per-block peak values atomically without locks or allocations.
    #[inline]
    pub fn record_block(&self, out_peak: f32, noise_env: f32) {
        self.out_peak_bits
            .fetch_max(sanitize_non_negative_bits(out_peak), Ordering::Relaxed);
        self.noise_env_bits
            .fetch_max(sanitize_non_negative_bits(noise_env), Ordering::Relaxed);
    }

    /// Atomically reads and resets accumulated peak values for the GUI frame.
    #[inline]
    pub fn take_peaks(&self) -> (f32, f32) {
        let zero = 0.0_f32.to_bits();
        let out_peak = f32::from_bits(self.out_peak_bits.swap(zero, Ordering::Relaxed));
        let noise_env = f32::from_bits(self.noise_env_bits.swap(zero, Ordering::Relaxed));
        (out_peak, noise_env)
    }
}

impl Default for UiTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
fn sanitize_non_negative_bits(value: f32) -> u32 {
    if value.is_finite() && value > 0.0 {
        value.to_bits()
    } else {
        0.0_f32.to_bits()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_max_peaks_and_resets_on_take() {
        let telemetry = UiTelemetry::default();
        assert_eq!(telemetry.take_peaks(), (0.0, 0.0));

        telemetry.record_block(0.25, 0.1);
        telemetry.record_block(0.75, 0.05);
        telemetry.record_block(0.4, 0.35);

        let (out_peak, noise_env) = telemetry.take_peaks();
        assert_eq!(out_peak, 0.75);
        assert_eq!(noise_env, 0.35);
        assert_eq!(telemetry.take_peaks(), (0.0, 0.0));
    }

    #[test]
    fn clamps_negative_and_non_finite_values_to_zero() {
        let telemetry = UiTelemetry::new();
        telemetry.record_block(-0.5, f32::NAN);
        telemetry.record_block(f32::INFINITY, -1.0);
        assert_eq!(telemetry.take_peaks(), (0.0, 0.0));
    }
}
