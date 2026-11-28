//! Air module: bipolar tone shaper (sunset TPT SVF LPF to the left,
//! silky High-Shelf boost + gentle 300 Hz low-mid dip to the right).

use crate::svf::{SvfCoeffs, TptSvf};

/// Bipolar tone shaper centered at `0.0` (bypass).
#[derive(Debug, Clone)]
pub struct Air {
    sample_rate: f32,
    lpf: TptSvf,
    mid_dip: TptSvf,
    high_shelf: TptSvf,
    active_mode: i8, // -1 = LPF, 0 = bypass, 1 = High-Shelf
}

impl Air {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Air` processor.
    pub fn new() -> Self {
        Self {
            sample_rate: 48_000.0,
            lpf: TptSvf::default(),
            mid_dip: TptSvf::default(),
            high_shelf: TptSvf::default(),
            active_mode: 0,
        }
    }

    /// Configures filters for a new host sample rate.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.reset();
    }

    /// Resets all internal filter states.
    pub fn reset(&mut self) {
        self.lpf.reset();
        self.mid_dip.reset();
        self.high_shelf.reset();
        self.active_mode = 0;
    }

    /// Processes a stereo frame; `air in [-1.0, 1.0]`.
    #[inline]
    pub fn process(&mut self, input: [f32; 2], air: f32) -> [f32; 2] {
        let a = air.clamp(-1.0, 1.0);
        if a.abs() <= Self::BYPASS_THRESHOLD {
            if self.active_mode != 0 {
                self.reset();
            }
            return input;
        }

        if a < 0.0 {
            if self.active_mode > 0 {
                self.mid_dip.reset();
                self.high_shelf.reset();
            }
            self.active_mode = -1;

            let t = -a;
            let cutoff = 20_000.0 * (900.0_f32 / 20_000.0).powf(t);
            let coeffs = SvfCoeffs::lowpass(cutoff, 0.75, self.sample_rate);
            let wet = self.lpf.process(input, coeffs);
            let fade = (t / 0.05).min(1.0);
            return [
                input[0] + fade * (wet[0] - input[0]),
                input[1] + fade * (wet[1] - input[1]),
            ];
        }

        if self.active_mode < 0 {
            self.lpf.reset();
        }
        self.active_mode = 1;

        let t = a;
        let dip_coeffs = SvfCoeffs::bell(300.0, 0.80, -2.0 * t, self.sample_rate);
        let shelf_coeffs = SvfCoeffs::high_shelf(9000.0, 0.707, 4.5 * t, self.sample_rate);
        let dipped = self.mid_dip.process(input, dip_coeffs);
        self.high_shelf.process(dipped, shelf_coeffs)
    }

    /// Exposes internal SVF states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 12] {
        let a = self.lpf.state_values();
        let b = self.mid_dip.state_values();
        let c = self.high_shelf.state_values();
        let mut out = [0.0; 12];
        out[..4].copy_from_slice(&a);
        out[4..8].copy_from_slice(&b);
        out[8..].copy_from_slice(&c);
        out
    }
}

impl Default for Air {
    fn default() -> Self {
        Self::new()
    }
}
