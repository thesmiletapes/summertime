//! Dust module: vintage 12-bit sampler crunch (soft bit-quantization,
//! fractional sample-rate reduction with transition interpolation, and warm post-LPF).

use crate::svf::{SvfCoeffs, TptSvf};

#[inline(always)]
fn xorshift32_bipolar(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    ((x >> 8) as f32 * (1.0 / 8_388_608.0)) - 1.0
}

/// Vintage sampler bit-reduction and sample-rate-reduction module.
#[derive(Debug, Clone)]
pub struct Dust {
    sample_rate: f32,
    srr_phase: f32,
    held: [f32; 2],
    prev_held: [f32; 2],
    post_lpf: TptSvf,
    rng: u32,
    was_active: bool,
}

impl Dust {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Dust` processor.
    pub fn new() -> Self {
        Self {
            sample_rate: 48_000.0,
            srr_phase: 0.0,
            held: [0.0, 0.0],
            prev_held: [0.0, 0.0],
            post_lpf: TptSvf::default(),
            rng: 0x9E37_79B9,
            was_active: false,
        }
    }

    /// Configures the processor for a new host sample rate.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.reset();
    }

    /// Clears internal sample-and-hold and post-LPF state.
    pub fn reset(&mut self) {
        self.srr_phase = 0.0;
        self.held = [0.0, 0.0];
        self.prev_held = [0.0, 0.0];
        self.post_lpf.reset();
        self.rng = 0x9E37_79B9;
        self.was_active = false;
    }

    /// Processes a stereo frame; bypasses cleanly when `dust <= 0.001`.
    #[inline]
    pub fn process(&mut self, input: [f32; 2], dust: f32) -> [f32; 2] {
        let d = dust.clamp(0.0, 1.0);
        if d <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return input;
        }
        self.was_active = true;

        // Fractional Sample-Rate Reduction (down to 7.5 kHz, sample-rate-independent).
        let ref_sr = self.sample_rate.min(44_100.0);
        let virtual_sr = (ref_sr * (7500.0_f32 / ref_sr).powf(d.powf(0.85))).min(self.sample_rate);
        let rate_ratio = (virtual_sr / self.sample_rate).clamp(0.05, 1.0);

        self.srr_phase += rate_ratio;
        let srr_out = if self.srr_phase >= 1.0 {
            let overshoot = ((self.srr_phase - 1.0) / rate_ratio).clamp(0.0, 1.0);
            self.srr_phase -= 1.0;
            self.prev_held = self.held;
            self.held = input;
            [
                self.prev_held[0] + (self.held[0] - self.prev_held[0]) * overshoot,
                self.prev_held[1] + (self.held[1] - self.prev_held[1]) * overshoot,
            ]
        } else {
            self.held
        };

        // Soft bit-quantization (~20 bit down to ~10 bit) with signal-gated TPDF dither.
        let bits = 20.0 - 10.0 * d.powf(0.75);
        let levels = 2.0_f32.powf(bits - 1.0);
        let inv_levels = 1.0 / levels;
        let q_l = Self::quantize(srr_out[0], levels, inv_levels, &mut self.rng);
        let q_r = Self::quantize(srr_out[1], levels, inv_levels, &mut self.rng);

        // Adaptive warm post-LPF (12 kHz -> 6 kHz) to tame digital aliasing.
        let lpf_cutoff = 12_000.0 - 6_000.0 * d;
        let coeffs = SvfCoeffs::lowpass(lpf_cutoff, 0.707, self.sample_rate);
        let filtered = self.post_lpf.process([q_l, q_r], coeffs);

        // Smooth dry-to-wet fade at very low settings (`0..8%`) to prevent step jumps.
        let fade = (d / 0.08).min(1.0);
        [
            input[0] + fade * (filtered[0] - input[0]),
            input[1] + fade * (filtered[1] - input[1]),
        ]
    }

    #[inline(always)]
    fn quantize(x: f32, levels: f32, inv_levels: f32, rng: &mut u32) -> f32 {
        // Gate dither by signal amplitude so silence remains exact 0.0.
        let gate = (x.abs() * 25.0).min(1.0);
        let tpdf = 0.45 * gate * 0.5 * (xorshift32_bipolar(rng) - xorshift32_bipolar(rng));
        ((x * levels + tpdf).round()) * inv_levels
    }

    /// Exposes internal post-LPF states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 4] {
        self.post_lpf.state_values()
    }
}

impl Default for Dust {
    fn default() -> Self {
        Self::new()
    }
}
