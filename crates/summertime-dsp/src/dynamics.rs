//! Pure-Rust zero-allocation analog dynamics helpers (envelope follower and soft-knee compressor).

use crate::denormal::{db_to_gain, flush_subnormal, sanitize_audio};

/// One-pole asymmetric peak envelope follower with subnormal protection.
#[derive(Debug, Clone, Copy)]
pub struct EnvelopeFollower {
    state: f32,
    attack_coeff: f32,
    release_coeff: f32,
}

impl EnvelopeFollower {
    /// Creates an envelope follower with default 10 ms attack and 100 ms release at 48 kHz.
    pub fn new() -> Self {
        let mut env = Self {
            state: 0.0,
            attack_coeff: 1.0,
            release_coeff: 1.0,
        };
        env.set_times_ms(10.0, 100.0, 48_000.0);
        env
    }

    /// Updates attack and release coefficients for `sample_rate`.
    pub fn set_times_ms(&mut self, attack_ms: f32, release_ms: f32, sample_rate: f32) {
        let sr = sample_rate.max(1.0);
        self.attack_coeff = Self::time_coeff(attack_ms, sr);
        self.release_coeff = Self::time_coeff(release_ms, sr);
    }

    /// Resets the envelope state to zero.
    #[inline]
    pub fn reset(&mut self) {
        self.state = 0.0;
    }

    /// Advances the envelope follower by one input sample and returns the tracked amplitude.
    #[inline(always)]
    pub fn process(&mut self, x: f32) -> f32 {
        let level = sanitize_audio(x).abs();
        let coeff = if level > self.state {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.state = flush_subnormal(self.state + coeff * (level - self.state));
        self.state
    }

    /// Returns the current envelope amplitude state.
    #[inline(always)]
    pub fn state(&self) -> f32 {
        self.state
    }

    #[inline]
    fn time_coeff(time_ms: f32, sample_rate: f32) -> f32 {
        if !time_ms.is_finite() || time_ms <= 0.0 {
            return 1.0;
        }
        let tau_samples = time_ms * 0.001 * sample_rate;
        1.0 - (-1.0 / tau_samples.max(1.0)).exp()
    }
}

impl Default for EnvelopeFollower {
    fn default() -> Self {
        Self::new()
    }
}

/// Lightweight stereo-linked feed-forward soft-knee compressor.
#[derive(Debug, Clone, Copy)]
pub struct SoftKneeCompressor {
    sample_rate: f32,
    env: EnvelopeFollower,
    gr_db: f32,
    last_attack_ms: f32,
    last_release_ms: f32,
}

impl SoftKneeCompressor {
    /// Creates a new compressor initialized for 48 kHz.
    pub fn new() -> Self {
        Self {
            sample_rate: 48_000.0,
            env: EnvelopeFollower::new(),
            gr_db: 0.0,
            last_attack_ms: -1.0,
            last_release_ms: -1.0,
        }
    }

    /// Configures the compressor for a new host sample rate and resets state.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(1.0);
        self.reset();
    }

    /// Resets envelope and gain-reduction states to zero.
    pub fn reset(&mut self) {
        self.env.reset();
        self.gr_db = 0.0;
        self.last_attack_ms = -1.0;
        self.last_release_ms = -1.0;
    }

    /// Processes a stereo frame using stereo-linked peak detection and a soft-knee curve.
    #[inline]
    pub fn process(
        &mut self,
        input: [f32; 2],
        threshold_db: f32,
        ratio: f32,
        knee_db: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
    ) -> [f32; 2] {
        let atk = sanitize_audio(attack_ms).max(0.0);
        let rel = sanitize_audio(release_ms).max(0.0);
        if (atk - self.last_attack_ms).abs() > 1e-6 || (rel - self.last_release_ms).abs() > 1e-6 {
            self.env.set_times_ms(atk, rel, self.sample_rate);
            self.last_attack_ms = atk;
            self.last_release_ms = rel;
        }

        let in_l = sanitize_audio(input[0]);
        let in_r = sanitize_audio(input[1]);
        let peak = in_l.abs().max(in_r.abs());
        let level = self.env.process(peak);

        let ratio_clamped = sanitize_audio(ratio).max(1.0);
        let thresh = if threshold_db.is_finite() {
            threshold_db
        } else {
            0.0
        };
        let knee = sanitize_audio(knee_db).max(0.0);
        let makeup = sanitize_audio(makeup_db);

        let reduction_db = if level <= 1e-12 || ratio_clamped <= 1.0001 {
            0.0
        } else {
            let in_db = 20.0 * level.log10();
            Self::soft_knee_reduction_db(in_db, thresh, ratio_clamped, knee)
        };
        self.gr_db = flush_subnormal(reduction_db);

        let total_db = makeup - self.gr_db;
        let gain = if total_db == 0.0 {
            1.0
        } else {
            db_to_gain(total_db)
        };
        [in_l * gain, in_r * gain]
    }

    /// Returns internal states `[envelope, gain_reduction_db]` for subnormal checks.
    #[inline]
    pub fn state_values(&self) -> [f32; 2] {
        [self.env.state(), self.gr_db]
    }

    #[inline]
    fn soft_knee_reduction_db(in_db: f32, threshold_db: f32, ratio: f32, knee_db: f32) -> f32 {
        let slope = 1.0 - 1.0 / ratio;
        let over = in_db - threshold_db;
        if knee_db <= 1e-4 {
            return if over > 0.0 { slope * over } else { 0.0 };
        }
        let half_knee = 0.5 * knee_db;
        if over <= -half_knee {
            0.0
        } else if over >= half_knee {
            slope * over
        } else {
            let x = over + half_knee;
            slope * (x * x) / (2.0 * knee_db)
        }
    }
}

impl Default for SoftKneeCompressor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::TAU;

    use super::*;

    #[test]
    fn compressor_applies_gain_reduction_above_threshold() {
        let sr = 48_000.0;
        let mut comp = SoftKneeCompressor::new();
        comp.prepare(sr);

        let mut out_peak = 0.0_f32;
        let active_len = (0.1 * sr) as usize;
        for i in 0..active_len {
            let s = 0.8 * (TAU * 1000.0 * i as f32 / sr).sin();
            let y = comp.process([s, s], -12.0, 4.0, 6.0, 5.0, 50.0, 0.0);
            if i > active_len / 2 {
                out_peak = out_peak.max(y[0].abs().max(y[1].abs()));
            }
        }

        let [_env, gr_db] = comp.state_values();
        assert!(
            gr_db > 3.0,
            "expected noticeable gain reduction, got {gr_db}"
        );
        assert!(
            out_peak < 0.6,
            "expected compressed peak below 0.6, got {out_peak}"
        );
    }

    #[test]
    fn compressor_and_envelope_zero_subnormals_after_two_seconds_silence() {
        let sr = 48_000.0;
        let mut comp = SoftKneeCompressor::new();
        comp.prepare(sr);

        for i in 0..4800 {
            let s = 0.8 * (TAU * 1000.0 * i as f32 / sr).sin();
            comp.process([s, s], -12.0, 4.0, 6.0, 2.0, 40.0, 0.0);
        }

        let silence_samples = (2.0 * sr) as usize;
        let mut last = [0.0_f32; 2];
        for _ in 0..silence_samples {
            last = comp.process([0.0, 0.0], -12.0, 4.0, 6.0, 2.0, 40.0, 0.0);
        }

        assert_eq!(last, [0.0, 0.0]);
        for v in comp.state_values() {
            assert!(!v.is_subnormal(), "subnormal state detected: {v:e}");
            assert!(v.abs() <= 1e-6, "state failed to decay to silence: {v:e}");
        }
    }
}
