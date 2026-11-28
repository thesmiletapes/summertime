//! Stereo Cytomic TPT State Variable Filter (LPF, HPF, BPF, Bell, Shelving).

use core::f32::consts::PI;

use crate::denormal::flush_subnormal;

/// Precomputed TPT SVF coefficients and mixing weights.
#[derive(Debug, Clone, Copy)]
pub struct SvfCoeffs {
    a1: f32,
    a2: f32,
    a3: f32,
    m0: f32,
    m1: f32,
    m2: f32,
}

impl SvfCoeffs {
    /// 12 dB/oct Low-Pass coefficients.
    pub fn lowpass(cutoff_hz: f32, q: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.45);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / q.max(0.1);
        let (a1, a2, a3) = Self::solve_a(g, k);
        Self {
            a1,
            a2,
            a3,
            m0: 0.0,
            m1: 0.0,
            m2: 1.0,
        }
    }

    /// 12 dB/oct High-Pass coefficients.
    pub fn highpass(cutoff_hz: f32, q: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.45);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / q.max(0.1);
        let (a1, a2, a3) = Self::solve_a(g, k);
        Self {
            a1,
            a2,
            a3,
            m0: 1.0,
            m1: -k,
            m2: -1.0,
        }
    }

    /// Unity-peak Band-Pass coefficients (0 dB at center frequency).
    pub fn bandpass(cutoff_hz: f32, q: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.45);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / q.max(0.1);
        let (a1, a2, a3) = Self::solve_a(g, k);
        Self {
            a1,
            a2,
            a3,
            m0: 0.0,
            m1: k,
            m2: 0.0,
        }
    }

    /// Peaking EQ (Bell) coefficients.
    pub fn bell(cutoff_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.45);
        let a = 10.0_f32.powf(gain_db * 0.025);
        let g = (PI * fc / sr).tan();
        let k = 1.0 / (q.max(0.1) * a);
        let (a1, a2, a3) = Self::solve_a(g, k);
        Self {
            a1,
            a2,
            a3,
            m0: 1.0,
            m1: k * (a * a - 1.0),
            m2: 0.0,
        }
    }

    /// Second-order High-Shelf coefficients.
    pub fn high_shelf(cutoff_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.45);
        let a = 10.0_f32.powf(gain_db * 0.025);
        let g = (PI * fc / sr).tan() * a.sqrt();
        let k = 1.0 / q.max(0.1);
        let (a1, a2, a3) = Self::solve_a(g, k);
        let a_sq = a * a;
        Self {
            a1,
            a2,
            a3,
            m0: a_sq,
            m1: k * (1.0 - a) * a,
            m2: 1.0 - a_sq,
        }
    }

    /// Second-order Low-Shelf coefficients.
    pub fn low_shelf(cutoff_hz: f32, q: f32, gain_db: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let fc = cutoff_hz.clamp(20.0, sr * 0.45);
        let a = 10.0_f32.powf(gain_db * 0.025);
        let g = (PI * fc / sr).tan() / a.sqrt().max(1e-6);
        let k = 1.0 / q.max(0.1);
        let (a1, a2, a3) = Self::solve_a(g, k);
        Self {
            a1,
            a2,
            a3,
            m0: 1.0,
            m1: k * (a - 1.0),
            m2: a * a - 1.0,
        }
    }

    #[inline(always)]
    fn solve_a(g: f32, k: f32) -> (f32, f32, f32) {
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        let a3 = g * a2;
        (a1, a2, a3)
    }
}

/// Stereo Topology-Preserving Transform State Variable Filter.
#[derive(Debug, Clone, Default)]
pub struct TptSvf {
    ic1eq: [f32; 2],
    ic2eq: [f32; 2],
}

impl TptSvf {
    /// Resets internal integrator states to zero.
    pub fn reset(&mut self) {
        self.ic1eq = [0.0, 0.0];
        self.ic2eq = [0.0, 0.0];
    }

    /// Flushes subnormal integrator states once per block.
    #[inline]
    pub(crate) fn flush_states(&mut self) {
        self.ic1eq[0] = flush_subnormal(self.ic1eq[0]);
        self.ic1eq[1] = flush_subnormal(self.ic1eq[1]);
        self.ic2eq[0] = flush_subnormal(self.ic2eq[0]);
        self.ic2eq[1] = flush_subnormal(self.ic2eq[1]);
    }

    /// Processes a stereo frame using the given SVF coefficients.
    #[inline(always)]
    pub fn process(&mut self, input: [f32; 2], coeffs: SvfCoeffs) -> [f32; 2] {
        [
            self.process_channel::<true>(0, input[0], coeffs),
            self.process_channel::<true>(1, input[1], coeffs),
        ]
    }

    /// Processes a stereo frame without per-sample subnormal flushing (for use under `FtzDazGuard`).
    #[inline(always)]
    pub(crate) fn process_no_flush(&mut self, input: [f32; 2], coeffs: SvfCoeffs) -> [f32; 2] {
        [
            self.process_channel::<false>(0, input[0], coeffs),
            self.process_channel::<false>(1, input[1], coeffs),
        ]
    }

    #[inline(always)]
    fn process_channel<const FLUSH: bool>(&mut self, ch: usize, x: f32, c: SvfCoeffs) -> f32 {
        let v3 = x - self.ic2eq[ch];
        let v1 = c.a1 * self.ic1eq[ch] + c.a2 * v3;
        let v2 = self.ic2eq[ch] + c.a2 * self.ic1eq[ch] + c.a3 * v3;
        let n1 = 2.0 * v1 - self.ic1eq[ch];
        let n2 = 2.0 * v2 - self.ic2eq[ch];
        if FLUSH {
            self.ic1eq[ch] = flush_subnormal(n1);
            self.ic2eq[ch] = flush_subnormal(n2);
        } else {
            self.ic1eq[ch] = n1;
            self.ic2eq[ch] = n2;
        }
        c.m0 * x + c.m1 * v1 + c.m2 * v2
    }

    /// Returns the maximum absolute integrator state magnitude (used in subnormal tests).
    pub fn state_values(&self) -> [f32; 4] {
        [self.ic1eq[0], self.ic1eq[1], self.ic2eq[0], self.ic2eq[1]]
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::TAU;

    use super::*;

    fn sine_gain(svf: &mut TptSvf, coeffs: SvfCoeffs, freq_hz: f32, sr: f32) -> f32 {
        svf.reset();
        let len = (0.1 * sr) as usize;
        let mut in_sq = 0.0_f64;
        let mut out_sq = 0.0_f64;
        for i in 0..len {
            let x = (TAU * freq_hz * i as f32 / sr).sin();
            let y = svf.process([x, x], coeffs);
            if i > len / 2 {
                in_sq += (x as f64) * (x as f64);
                out_sq += (y[0] as f64) * (y[0] as f64);
            }
        }
        (out_sq / in_sq).sqrt() as f32
    }

    #[test]
    fn svf_highpass_bandpass_low_shelf_responses() {
        let sr = 48_000.0;
        let mut svf = TptSvf::default();

        let hp = SvfCoeffs::highpass(1000.0, 0.707, sr);
        assert!(sine_gain(&mut svf, hp, 100.0, sr) < 0.05);
        assert!(sine_gain(&mut svf, hp, 5000.0, sr) > 0.95);

        let bp = SvfCoeffs::bandpass(1000.0, 2.0, sr);
        let bp_center = sine_gain(&mut svf, bp, 1000.0, sr);
        assert!((bp_center - 1.0).abs() < 0.05, "bp_center={bp_center}");
        assert!(sine_gain(&mut svf, bp, 100.0, sr) < 0.15);
        assert!(sine_gain(&mut svf, bp, 8000.0, sr) < 0.15);

        let ls = SvfCoeffs::low_shelf(300.0, 0.707, 6.0, sr);
        let ls_low = sine_gain(&mut svf, ls, 40.0, sr);
        let ls_high = sine_gain(&mut svf, ls, 8000.0, sr);
        assert!((ls_low - 2.0).abs() < 0.1, "ls_low={ls_low}");
        assert!((ls_high - 1.0).abs() < 0.05, "ls_high={ls_high}");
    }
}
