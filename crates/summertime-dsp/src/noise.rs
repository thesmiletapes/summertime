//! Noise module: 100% procedural stereo atmosphere generator (`Tape`, `Vinyl`, `Pink`, `Muff`)
//! modulated by a sidechain envelope follower with gentle summing saturation.

use core::f32::consts::PI;

use crate::denormal::{fast_tanh, flush_subnormal, sanitize_audio};
use crate::svf::{SvfCoeffs, TptSvf};

/// Character mode for the procedural noise floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoiseMode {
    /// Dense tape hiss with warm bias shaping.
    #[default]
    Tape,
    /// Warm vinyl body with ~55-75 Hz sub-rumble and filtered micro-crackles.
    Vinyl,
    /// Spectrally balanced RC-20 style pink noise.
    Pink,
    /// Dark muffled lo-fi noise with ~2.5 kHz low-pass filtering.
    Muff,
}

#[derive(Debug, Clone, Copy)]
struct NoiseProfileCoeffs {
    tape_lp: f32,
    vinyl_lp: f32,
    pink_lp: f32,
    muff_lp: f32,
    tape_hp_r: f32,
    vinyl_hp_r: f32,
    pink_hp_r: f32,
    muff_hp_r: f32,
    rumble_hp_r: f32,
    rumble_lp: f32,
    crackle_prob: f32,
    crackle_decay: f32,
    crackle_lp: f32,
}

impl Default for NoiseProfileCoeffs {
    fn default() -> Self {
        Self {
            tape_lp: 0.5,
            vinyl_lp: 0.4,
            pink_lp: 0.85,
            muff_lp: 0.25,
            tape_hp_r: 0.987,
            vinyl_hp_r: 0.994,
            pink_hp_r: 0.996,
            muff_hp_r: 0.991,
            rumble_hp_r: 0.993,
            rumble_lp: 0.009,
            crackle_prob: 0.0001,
            crackle_decay: 0.96,
            crackle_lp: 0.4,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct NoiseChannel {
    rng: u32,
    b0: f32,
    b1: f32,
    b2: f32,
    lp: f32,
    hp_x1: f32,
    hp_y1: f32,
    rumble_hp_x1: f32,
    rumble_hp_y1: f32,
    rumble_lp1: f32,
    rumble_lp2: f32,
    crackle_env: f32,
    crackle_lp: f32,
}

impl NoiseChannel {
    fn new(seed: u32) -> Self {
        Self {
            rng: seed,
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            lp: 0.0,
            hp_x1: 0.0,
            hp_y1: 0.0,
            rumble_hp_x1: 0.0,
            rumble_hp_y1: 0.0,
            rumble_lp1: 0.0,
            rumble_lp2: 0.0,
            crackle_env: 0.0,
            crackle_lp: 0.0,
        }
    }

    fn reset_filters(&mut self) {
        self.b0 = 0.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.lp = 0.0;
        self.hp_x1 = 0.0;
        self.hp_y1 = 0.0;
        self.reset_vinyl_states();
    }

    #[inline(always)]
    fn reset_vinyl_states(&mut self) {
        self.rumble_hp_x1 = 0.0;
        self.rumble_hp_y1 = 0.0;
        self.rumble_lp1 = 0.0;
        self.rumble_lp2 = 0.0;
        self.crackle_env = 0.0;
        self.crackle_lp = 0.0;
    }

    #[inline(always)]
    fn next_u32(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    #[inline(always)]
    fn next_white(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32 * (1.0 / 8_388_608.0)) - 1.0
    }

    #[inline(always)]
    fn next_unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    #[inline(always)]
    fn next_sample<const MODE: u8, const FLUSH: bool>(
        &mut self,
        coeffs: &NoiseProfileCoeffs,
    ) -> f32 {
        // Paul Kellet economy pink noise approximation.
        let white = self.next_white();
        let next_b0 = 0.997_65 * self.b0 + white * 0.099_046;
        let next_b1 = 0.963_00 * self.b1 + white * 0.296_516_4;
        let next_b2 = 0.570_00 * self.b2 + white * 1.052_691_3;
        if FLUSH {
            self.b0 = flush_subnormal(next_b0);
            self.b1 = flush_subnormal(next_b1);
            self.b2 = flush_subnormal(next_b2);
        } else {
            self.b0 = next_b0;
            self.b1 = next_b1;
            self.b2 = next_b2;
        }
        let pink = (self.b0 + self.b1 + self.b2 + white * 0.1848) * 0.14;

        let (raw, hp_r, lp_coeff) = match MODE {
            0 => {
                // Tape
                let hiss = pink * 0.90 + white * 0.04;
                let biased = fast_tanh(hiss * 1.4) * 0.85;
                (biased, coeffs.tape_hp_r, coeffs.tape_lp)
            }
            1 => {
                // Vinyl
                let rumble = self.next_rumble::<FLUSH>(white, coeffs.rumble_hp_r, coeffs.rumble_lp);
                let crackle = self.next_crackle::<FLUSH>(
                    coeffs.crackle_prob,
                    coeffs.crackle_decay,
                    coeffs.crackle_lp,
                );
                (
                    pink * 0.85 + rumble + crackle,
                    coeffs.vinyl_hp_r,
                    coeffs.vinyl_lp,
                )
            }
            2 => (pink * 1.10, coeffs.pink_hp_r, coeffs.pink_lp), // Pink
            _ => (pink * 1.05, coeffs.muff_hp_r, coeffs.muff_lp), // Muff
        };

        let next_hp = raw - self.hp_x1 + hp_r * self.hp_y1;
        let hp = if FLUSH {
            flush_subnormal(next_hp)
        } else {
            next_hp
        };
        self.hp_x1 = raw;
        self.hp_y1 = hp;
        let next_lp = self.lp + lp_coeff * (hp - self.lp);
        self.lp = if FLUSH {
            flush_subnormal(next_lp)
        } else {
            next_lp
        };
        self.lp
    }

    #[inline(always)]
    fn next_rumble<const FLUSH: bool>(&mut self, white: f32, hp_r: f32, lp_coeff: f32) -> f32 {
        let next_hp = white - self.rumble_hp_x1 + hp_r * self.rumble_hp_y1;
        let r_hp = if FLUSH {
            flush_subnormal(next_hp)
        } else {
            next_hp
        };
        self.rumble_hp_x1 = white;
        self.rumble_hp_y1 = r_hp;
        let next_lp1 = self.rumble_lp1 + lp_coeff * (r_hp - self.rumble_lp1);
        self.rumble_lp1 = if FLUSH {
            flush_subnormal(next_lp1)
        } else {
            next_lp1
        };
        let next_lp2 = self.rumble_lp2 + lp_coeff * (self.rumble_lp1 - self.rumble_lp2);
        self.rumble_lp2 = if FLUSH {
            flush_subnormal(next_lp2)
        } else {
            next_lp2
        };
        self.rumble_lp2 * 2.2
    }

    #[inline(always)]
    fn next_crackle<const FLUSH: bool>(&mut self, prob: f32, decay: f32, lp_coeff: f32) -> f32 {
        if self.next_unit() < prob {
            let sign = if self.next_unit() < 0.5 { -1.0 } else { 1.0 };
            let amp = 0.06 + 0.15 * self.next_unit();
            self.crackle_env += sign * amp;
        }
        let next_lp = self.crackle_lp + lp_coeff * (self.crackle_env - self.crackle_lp);
        let next_env = self.crackle_env * decay;
        if FLUSH {
            self.crackle_lp = flush_subnormal(next_lp);
            self.crackle_env = flush_subnormal(next_env);
        } else {
            self.crackle_lp = next_lp;
            self.crackle_env = next_env;
        }
        self.crackle_lp
    }

    fn flush_states(&mut self) {
        self.b0 = flush_subnormal(self.b0);
        self.b1 = flush_subnormal(self.b1);
        self.b2 = flush_subnormal(self.b2);
        self.lp = flush_subnormal(self.lp);
        self.hp_x1 = flush_subnormal(self.hp_x1);
        self.hp_y1 = flush_subnormal(self.hp_y1);
        self.rumble_hp_x1 = flush_subnormal(self.rumble_hp_x1);
        self.rumble_hp_y1 = flush_subnormal(self.rumble_hp_y1);
        self.rumble_lp1 = flush_subnormal(self.rumble_lp1);
        self.rumble_lp2 = flush_subnormal(self.rumble_lp2);
        self.crackle_env = flush_subnormal(self.crackle_env);
        self.crackle_lp = flush_subnormal(self.crackle_lp);
    }

    fn state_values(&self) -> [f32; 12] {
        [
            self.b0,
            self.b1,
            self.b2,
            self.lp,
            self.hp_x1,
            self.hp_y1,
            self.rumble_hp_x1,
            self.rumble_hp_y1,
            self.rumble_lp1,
            self.rumble_lp2,
            self.crackle_env,
            self.crackle_lp,
        ]
    }
}

/// Procedural stereo noise generator with input envelope follower and summing glue.
#[derive(Debug, Clone)]
pub struct Noise {
    channels: [NoiseChannel; 2],
    muff_lpf: TptSvf,
    muff_coeffs: SvfCoeffs,
    envelope: f32,
    attack_coeff: f32,
    release_coeff: f32,
    coeffs: NoiseProfileCoeffs,
    was_active: bool,
}

impl Noise {
    const BYPASS_THRESHOLD: f32 = 0.001;
    const ENV_SILENCE_FLOOR: f32 = 1e-7;

    /// Creates a new `Noise` processor with decorrelated stereo PRNG seeds.
    pub fn new() -> Self {
        Self {
            channels: [
                NoiseChannel::new(0x1357_9BDF),
                NoiseChannel::new(0x2468_ACE1),
            ],
            muff_lpf: TptSvf::default(),
            muff_coeffs: SvfCoeffs::lowpass(2500.0, 0.707, 48_000.0),
            envelope: 0.0,
            attack_coeff: 0.01,
            release_coeff: 0.001,
            coeffs: NoiseProfileCoeffs::default(),
            was_active: false,
        }
    }

    /// Configures time constants and noise-shaping filters for `sample_rate`.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        self.attack_coeff = 1.0 - (-1.0 / (0.015 * sr)).exp();
        self.release_coeff = 1.0 - (-1.0 / (0.065 * sr)).exp();
        self.muff_coeffs = SvfCoeffs::lowpass(2500.0, 0.707, sr);
        self.coeffs = NoiseProfileCoeffs {
            tape_lp: (1.0 - (-2.0 * PI * 6800.0 / sr).exp()).clamp(0.05, 0.99),
            vinyl_lp: (1.0 - (-2.0 * PI * 4800.0 / sr).exp()).clamp(0.05, 0.99),
            pink_lp: (1.0 - (-2.0 * PI * 15_000.0 / sr).exp()).clamp(0.05, 0.99),
            muff_lp: (1.0 - (-2.0 * PI * 2500.0 / sr).exp()).clamp(0.05, 0.99),
            tape_hp_r: (1.0 - (2.0 * PI * 95.0 / sr)).clamp(0.85, 0.999),
            vinyl_hp_r: (1.0 - (2.0 * PI * 45.0 / sr)).clamp(0.85, 0.999),
            pink_hp_r: (1.0 - (2.0 * PI * 30.0 / sr)).clamp(0.85, 0.999),
            muff_hp_r: (1.0 - (2.0 * PI * 70.0 / sr)).clamp(0.85, 0.999),
            rumble_hp_r: (1.0 - (2.0 * PI * 50.0 / sr)).clamp(0.85, 0.999),
            rumble_lp: (1.0 - (-2.0 * PI * 72.0 / sr).exp()).clamp(0.002, 0.5),
            crackle_prob: (3.8 / sr).clamp(0.0, 0.01),
            crackle_decay: (-1.0 / (0.0016 * sr)).exp(),
            crackle_lp: (1.0 - (-2.0 * PI * 3800.0 / sr).exp()).clamp(0.05, 0.99),
        };
        self.reset();
    }

    /// Resets envelope follower and filter states.
    pub fn reset(&mut self) {
        self.envelope = 0.0;
        self.channels[0].reset_filters();
        self.channels[1].reset_filters();
        self.muff_lpf.reset();
        self.was_active = false;
    }

    /// Updates envelope from `sidechain_input` and adds noise scaled by `noise_amt * noise_mix`.
    /// Returns `(processed_frame, noise_activity_level)`.
    #[inline]
    pub fn process(
        &mut self,
        wet: [f32; 2],
        sidechain_input: [f32; 2],
        noise_amt: f32,
        noise_mix: f32,
        mode: NoiseMode,
    ) -> ([f32; 2], f32) {
        let amt = sanitize_audio(noise_amt).clamp(0.0, 1.0);
        let mix = sanitize_audio(noise_mix).clamp(0.0, 1.0);
        if amt <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return (wet, 0.0);
        }
        self.was_active = true;
        if mode != NoiseMode::Vinyl {
            self.channels[0].reset_vinyl_states();
            self.channels[1].reset_vinyl_states();
        }
        if mode != NoiseMode::Muff {
            self.muff_lpf.reset();
        }
        let effective_amt = amt * mix;
        match mode {
            NoiseMode::Tape => {
                self.process_active_frame::<0, true>(wet, sidechain_input, effective_amt)
            }
            NoiseMode::Vinyl => {
                self.process_active_frame::<1, true>(wet, sidechain_input, effective_amt)
            }
            NoiseMode::Pink => {
                self.process_active_frame::<2, true>(wet, sidechain_input, effective_amt)
            }
            NoiseMode::Muff => {
                self.process_active_frame::<3, true>(wet, sidechain_input, effective_amt)
            }
        }
    }

    #[inline(never)]
    pub(crate) fn process_block(
        &mut self,
        wet_frames: &mut [[f32; 2]],
        sidechain_frames: &[[f32; 2]],
        noise_amt: f32,
        noise_mix: f32,
        mode: NoiseMode,
    ) -> f32 {
        let amt = sanitize_audio(noise_amt).clamp(0.0, 1.0);
        let mix = sanitize_audio(noise_mix).clamp(0.0, 1.0);
        if amt <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return 0.0;
        }
        self.was_active = true;
        if mode != NoiseMode::Vinyl {
            self.channels[0].reset_vinyl_states();
            self.channels[1].reset_vinyl_states();
        }
        if mode != NoiseMode::Muff {
            self.muff_lpf.reset();
        }
        let effective_amt = amt * mix;
        let max_act = match mode {
            NoiseMode::Tape => {
                self.run_mode_block::<0>(wet_frames, sidechain_frames, effective_amt)
            }
            NoiseMode::Vinyl => {
                self.run_mode_block::<1>(wet_frames, sidechain_frames, effective_amt)
            }
            NoiseMode::Pink => {
                self.run_mode_block::<2>(wet_frames, sidechain_frames, effective_amt)
            }
            NoiseMode::Muff => {
                self.run_mode_block::<3>(wet_frames, sidechain_frames, effective_amt)
            }
        };
        self.channels[0].flush_states();
        self.channels[1].flush_states();
        self.muff_lpf.flush_states();
        max_act
    }

    #[inline(always)]
    fn run_mode_block<const MODE: u8>(
        &mut self,
        wet_frames: &mut [[f32; 2]],
        sidechain_frames: &[[f32; 2]],
        effective_amt: f32,
    ) -> f32 {
        let mut max_act = 0.0_f32;
        for (wet, &sc) in wet_frames.iter_mut().zip(sidechain_frames.iter()) {
            let (out, act) = self.process_active_frame::<MODE, false>(*wet, sc, effective_amt);
            *wet = out;
            max_act = max_act.max(act);
        }
        max_act
    }

    #[inline(always)]
    fn process_active_frame<const MODE: u8, const FLUSH: bool>(
        &mut self,
        wet: [f32; 2],
        sidechain_input: [f32; 2],
        effective_amt: f32,
    ) -> ([f32; 2], f32) {
        // Track sidechain envelope (15 ms attack, 65 ms tau release -> decays in ~300-500 ms).
        let level = if FLUSH {
            sanitize_audio(sidechain_input[0])
                .abs()
                .max(sanitize_audio(sidechain_input[1]).abs())
        } else {
            sidechain_input[0].abs().max(sidechain_input[1].abs())
        };
        let coeff = if level > self.envelope {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.envelope += coeff * (level - self.envelope);
        if self.envelope < Self::ENV_SILENCE_FLOOR {
            self.envelope = 0.0;
        }

        let env_gain = (self.envelope * 1.8).min(1.0);
        let gain = 0.06 * effective_amt * env_gain;

        let n_l = self.channels[0].next_sample::<MODE, FLUSH>(&self.coeffs);
        let n_r = self.channels[1].next_sample::<MODE, FLUSH>(&self.coeffs);
        let [n_l, n_r] = if MODE == 3 {
            if FLUSH {
                self.muff_lpf.process([n_l, n_r], self.muff_coeffs)
            } else {
                self.muff_lpf.process_no_flush([n_l, n_r], self.muff_coeffs)
            }
        } else {
            [n_l, n_r]
        };

        let raw_l = if FLUSH {
            sanitize_audio(wet[0])
        } else {
            wet[0]
        } + n_l * gain;
        let raw_r = if FLUSH {
            sanitize_audio(wet[1])
        } else {
            wet[1]
        } + n_r * gain;

        // Gentle micro-saturation on summing for organic mix glue.
        let sat = 0.06 * effective_amt;
        let out = [
            raw_l * (1.0 - sat) + sat * fast_tanh(raw_l),
            raw_r * (1.0 - sat) + sat * fast_tanh(raw_r),
        ];
        (out, effective_amt * env_gain)
    }

    /// Exposes internal envelope and filter states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 29] {
        let a = self.channels[0].state_values();
        let b = self.channels[1].state_values();
        let m = self.muff_lpf.state_values();
        let mut out = [0.0; 29];
        out[0] = self.envelope;
        out[1..13].copy_from_slice(&a);
        out[13..25].copy_from_slice(&b);
        out[25..29].copy_from_slice(&m);
        out
    }
}

impl Default for Noise {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum_sq: f32 = samples.iter().map(|&x| x * x).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    fn band_energy_ratio(samples: &[f32], coeffs: SvfCoeffs) -> f32 {
        let mut svf = TptSvf::default();
        let mut filtered = Vec::with_capacity(samples.len());
        for &s in samples {
            let [y, _] = svf.process([s, s], coeffs);
            filtered.push(y);
        }
        rms(&filtered) / rms(samples).max(1e-9)
    }

    fn highpass_rms_ratio(samples: &[f32], cutoff_hz: f32, sr: f32) -> f32 {
        // 1 - lowpass gives high-frequency content for spectral tilt checks.
        let coeffs = SvfCoeffs::lowpass(cutoff_hz, 0.707, sr);
        let mut svf = TptSvf::default();
        let mut hp = Vec::with_capacity(samples.len());
        for &s in samples {
            let [lp, _] = svf.process([s, s], coeffs);
            hp.push(s - lp);
        }
        rms(&hp) / rms(samples).max(1e-9)
    }

    #[test]
    fn bypass_when_amt_or_mix_below_threshold() {
        let mut n = Noise::new();
        n.prepare(48_000.0);

        let (out1, act1) = n.process([0.25, -0.5], [0.8, 0.8], 0.001, 1.0, NoiseMode::Tape);
        assert_eq!(out1, [0.25, -0.5]);
        assert_eq!(act1, 0.0);

        let (out2, act2) = n.process([0.25, -0.5], [0.8, 0.8], 1.0, 0.001, NoiseMode::Pink);
        assert_eq!(out2, [0.25, -0.5]);
        assert_eq!(act2, 0.0);
    }

    #[test]
    fn all_four_profiles_decorrelated_distinct_and_decay_in_silence() {
        let sr = 48_000.0;
        let len = 48_000;
        let mut hf_ratios = [0.0_f32; 4];
        let mut lf_ratios = [0.0_f32; 4];
        let modes = [
            NoiseMode::Tape,
            NoiseMode::Vinyl,
            NoiseMode::Pink,
            NoiseMode::Muff,
        ];

        for (idx, &mode) in modes.iter().enumerate() {
            let mut n = Noise::new();
            n.prepare(sr);

            let mut l_buf = Vec::with_capacity(len);
            let mut r_buf = Vec::with_capacity(len);
            for _ in 0..len {
                let ([l, r], act) = n.process([0.0, 0.0], [0.8, 0.8], 1.0, 1.0, mode);
                assert!(act <= 1.0);
                l_buf.push(l);
                r_buf.push(r);
            }

            let steady_l = &l_buf[4000..];
            let steady_r = &r_buf[4000..];
            let r_l = rms(steady_l);
            assert!(r_l > 1e-4, "{mode:?}: noise output too quiet");

            let diff = rms(&steady_l
                .iter()
                .zip(steady_r.iter())
                .map(|(a, b)| a - b)
                .collect::<Vec<_>>());
            assert!(
                diff > r_l * 0.8,
                "{mode:?}: L/R channels not decorrelated (diff={diff:e}, rms={r_l:e})"
            );

            hf_ratios[idx] = highpass_rms_ratio(steady_l, 3500.0, sr);
            lf_ratios[idx] = band_energy_ratio(steady_l, SvfCoeffs::lowpass(100.0, 0.707, sr));

            // Silence decay + zero subnormals after 2s.
            let mut last = [0.0; 2];
            for _ in 0..96_000 {
                (last, _) = n.process([0.0, 0.0], [0.0, 0.0], 1.0, 1.0, mode);
            }
            assert!(
                last[0].abs() < 1e-6 && last[1].abs() < 1e-6,
                "{mode:?}: failed to decay to silence"
            );
            for v in n.state_values() {
                assert!(!v.is_subnormal(), "{mode:?}: subnormal state {v:e}");
            }
        }

        // Muff must have noticeably less >3.5 kHz energy than Pink and Tape.
        assert!(
            hf_ratios[3] < hf_ratios[2] * 0.5 && hf_ratios[3] < hf_ratios[0] * 0.6,
            "Muff HF ratio ({:.3}) should be darker than Tape ({:.3}) and Pink ({:.3})",
            hf_ratios[3],
            hf_ratios[0],
            hf_ratios[2]
        );
        // Pink should be brighter above 3.5 kHz than Vinyl.
        assert!(
            hf_ratios[2] > hf_ratios[1],
            "Pink HF ({:.3}) should exceed Vinyl HF ({:.3})",
            hf_ratios[2],
            hf_ratios[1]
        );
        // Vinyl should have stronger sub-100 Hz body/rumble than Tape.
        assert!(
            lf_ratios[1] > lf_ratios[0],
            "Vinyl sub-100 Hz ratio ({:.3}) should exceed Tape ({:.3})",
            lf_ratios[1],
            lf_ratios[0]
        );
    }
}
