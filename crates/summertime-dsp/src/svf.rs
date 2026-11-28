//! Stereo Cytomic TPT State Variable Filter (LPF, Bell, High-Shelf).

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

    /// Processes a stereo frame using the given SVF coefficients.
    #[inline(always)]
    pub fn process(&mut self, input: [f32; 2], coeffs: SvfCoeffs) -> [f32; 2] {
        [
            self.process_channel(0, input[0], coeffs),
            self.process_channel(1, input[1], coeffs),
        ]
    }

    #[inline(always)]
    fn process_channel(&mut self, ch: usize, x: f32, c: SvfCoeffs) -> f32 {
        let v3 = x - self.ic2eq[ch];
        let v1 = c.a1 * self.ic1eq[ch] + c.a2 * v3;
        let v2 = self.ic2eq[ch] + c.a2 * self.ic1eq[ch] + c.a3 * v3;
        self.ic1eq[ch] = flush_subnormal(2.0 * v1 - self.ic1eq[ch]);
        self.ic2eq[ch] = flush_subnormal(2.0 * v2 - self.ic2eq[ch]);
        c.m0 * x + c.m1 * v1 + c.m2 * v2
    }

    /// Returns the maximum absolute integrator state magnitude (used in subnormal tests).
    pub fn state_values(&self) -> [f32; 4] {
        [self.ic1eq[0], self.ic1eq[1], self.ic2eq[0], self.ic2eq[1]]
    }
}
