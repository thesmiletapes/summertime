//! Air module: unipolar dynamic HF exciter (`Fresh`, `Silk`) and warm coloring LPF (`Muff`).

use crate::denormal::{fast_tanh, sanitize_audio};
use crate::dynamics::SoftKneeCompressor;
use crate::svf::{SvfCoeffs, TptSvf};

/// Character mode for the Air dynamic HF exciter and tone shaper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AirMode {
    /// Slate Digital Fresh Air style: Mid-Air + High-Air exciter with dynamic HF leveling.
    #[default]
    Fresh,
    /// Ultra-high air (10-18 kHz) with harmonic shimmer, HF leveling, and ~280 Hz clarity dip.
    Silk,
    /// RC-20 Muff style: warm coloring 12 dB/oct analog LPF with soft path saturation.
    Muff,
}

#[derive(Debug, Clone, Copy)]
struct ExciterProfile {
    mid_weight: f32,
    high_weight: f32,
    drive_mid_span: f32,
    drive_high_span: f32,
    wet_scale: f32,
    thresh_db: f32,
    ratio: f32,
    knee_db: f32,
    attack_ms: f32,
    release_ms: f32,
    makeup_span_db: f32,
    deess_scale: f32,
    apply_clarity_dip: bool,
}

const FRESH_PROFILE: ExciterProfile = ExciterProfile {
    mid_weight: 0.65,
    high_weight: 0.95,
    drive_mid_span: 2.2,
    drive_high_span: 1.4,
    wet_scale: 0.85,
    thresh_db: -20.0,
    ratio: 4.0,
    knee_db: 6.0,
    attack_ms: 1.5,
    release_ms: 45.0,
    makeup_span_db: 5.5,
    deess_scale: 0.35,
    apply_clarity_dip: false,
};

const SILK_PROFILE: ExciterProfile = ExciterProfile {
    mid_weight: 0.12,
    high_weight: 0.95,
    drive_mid_span: 1.0,
    drive_high_span: 1.3,
    wet_scale: 0.72,
    thresh_db: -21.0,
    ratio: 3.5,
    knee_db: 8.0,
    attack_ms: 2.0,
    release_ms: 55.0,
    makeup_span_db: 4.2,
    deess_scale: 0.30,
    apply_clarity_dip: true,
};

/// Unipolar dynamic HF exciter (`Fresh`, `Silk`) and warm analog LPF (`Muff`).
#[derive(Debug, Clone)]
pub struct Air {
    sample_rate: f32,
    mid_air: TptSvf,
    high_air: TptSvf,
    post_hpf: TptSvf,
    tone_eq: TptSvf,
    muff_lpf: TptSvf,
    hf_comp: SoftKneeCompressor,
    mid_coeffs: SvfCoeffs,
    high_coeffs: SvfCoeffs,
    post_hpf_coeffs: SvfCoeffs,
    silk_dip_coeffs: SvfCoeffs,
    muff_coeffs: SvfCoeffs,
    last_air: f32,
    active_mode: Option<AirMode>,
    cached_inv_drive_mid: f32,
    cached_inv_drive_high: f32,
    cached_drive_mid: f32,
    cached_drive_high: f32,
    cached_makeup_db: f32,
    cached_wet_gain: f32,
    cached_muff_drive: f32,
    cached_muff_inv_drive: f32,
    cached_muff_blend: f32,
    cached_muff_fade: f32,
}

impl Air {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Air` processor initialized for 48 kHz.
    pub fn new() -> Self {
        let sr = 48_000.0;
        Self {
            sample_rate: sr,
            mid_air: TptSvf::default(),
            high_air: TptSvf::default(),
            post_hpf: TptSvf::default(),
            tone_eq: TptSvf::default(),
            muff_lpf: TptSvf::default(),
            hf_comp: SoftKneeCompressor::new(),
            mid_coeffs: SvfCoeffs::bandpass(4200.0, 0.75, sr),
            high_coeffs: SvfCoeffs::highpass(9000.0, 0.707, sr),
            post_hpf_coeffs: SvfCoeffs::highpass(2200.0, 0.707, sr),
            silk_dip_coeffs: SvfCoeffs::bell(280.0, 0.85, 0.0, sr),
            muff_coeffs: SvfCoeffs::lowpass(18_000.0, 0.75, sr),
            last_air: -1.0,
            active_mode: None,
            cached_inv_drive_mid: 1.0,
            cached_inv_drive_high: 1.0,
            cached_drive_mid: 1.0,
            cached_drive_high: 1.0,
            cached_makeup_db: 0.0,
            cached_wet_gain: 0.0,
            cached_muff_drive: 1.0,
            cached_muff_inv_drive: 1.0,
            cached_muff_blend: 0.0,
            cached_muff_fade: 0.0,
        }
    }

    /// Configures internal filters and dynamics for a new host sample rate.
    pub fn prepare(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate.max(8000.0);
        self.mid_coeffs = SvfCoeffs::bandpass(4200.0, 0.75, self.sample_rate);
        self.high_coeffs = SvfCoeffs::highpass(9000.0, 0.707, self.sample_rate);
        self.post_hpf_coeffs = SvfCoeffs::highpass(2200.0, 0.707, self.sample_rate);
        self.hf_comp.prepare(self.sample_rate);
        self.reset();
    }

    /// Resets all internal filter and compressor states.
    pub fn reset(&mut self) {
        self.mid_air.reset();
        self.high_air.reset();
        self.post_hpf.reset();
        self.tone_eq.reset();
        self.muff_lpf.reset();
        self.hf_comp.reset();
        self.last_air = -1.0;
        self.active_mode = None;
    }

    /// Processes a stereo frame; `air` and `air_mix` are unipolar `0.0 ..= 1.0`.
    #[inline]
    pub fn process(&mut self, input: [f32; 2], air: f32, air_mix: f32, mode: AirMode) -> [f32; 2] {
        let a = sanitize_audio(air).clamp(0.0, 1.0);
        let mix = sanitize_audio(air_mix).clamp(0.0, 1.0);
        if !self.prepare_active(a, mix, mode) {
            return input;
        }

        let clean = [sanitize_audio(input[0]), sanitize_audio(input[1])];
        let wet = match mode {
            AirMode::Fresh => self.process_exciter(clean, a, &FRESH_PROFILE),
            AirMode::Silk => self.process_exciter(clean, a, &SILK_PROFILE),
            AirMode::Muff => self.process_muff(clean, a),
        };

        if mix >= 1.0 {
            wet
        } else {
            [
                clean[0] + mix * (wet[0] - clean[0]),
                clean[1] + mix * (wet[1] - clean[1]),
            ]
        }
    }

    #[inline(never)]
    pub(crate) fn process_block(
        &mut self,
        frames: &mut [[f32; 2]],
        air: f32,
        air_mix: f32,
        mode: AirMode,
    ) {
        let a = sanitize_audio(air).clamp(0.0, 1.0);
        let mix = sanitize_audio(air_mix).clamp(0.0, 1.0);
        if !self.prepare_active(a, mix, mode) {
            return;
        }

        match mode {
            AirMode::Fresh => {
                self.prepare_exciter_params(a, &FRESH_PROFILE);
                for frame in frames.iter_mut() {
                    let clean = *frame;
                    let wet = self.process_exciter_cached::<false>(clean, a, &FRESH_PROFILE);
                    *frame = if mix >= 1.0 {
                        wet
                    } else {
                        [
                            clean[0] + mix * (wet[0] - clean[0]),
                            clean[1] + mix * (wet[1] - clean[1]),
                        ]
                    };
                }
                self.mid_air.flush_states();
                self.high_air.flush_states();
                self.post_hpf.flush_states();
                self.hf_comp.flush_states();
            }
            AirMode::Silk => {
                self.prepare_exciter_params(a, &SILK_PROFILE);
                for frame in frames.iter_mut() {
                    let clean = *frame;
                    let wet = self.process_exciter_cached::<false>(clean, a, &SILK_PROFILE);
                    *frame = if mix >= 1.0 {
                        wet
                    } else {
                        [
                            clean[0] + mix * (wet[0] - clean[0]),
                            clean[1] + mix * (wet[1] - clean[1]),
                        ]
                    };
                }
                self.tone_eq.flush_states();
                self.mid_air.flush_states();
                self.high_air.flush_states();
                self.post_hpf.flush_states();
                self.hf_comp.flush_states();
            }
            AirMode::Muff => {
                self.prepare_muff_params(a);
                for frame in frames.iter_mut() {
                    let clean = *frame;
                    let wet = self.process_muff_cached::<false>(clean);
                    *frame = if mix >= 1.0 {
                        wet
                    } else {
                        [
                            clean[0] + mix * (wet[0] - clean[0]),
                            clean[1] + mix * (wet[1] - clean[1]),
                        ]
                    };
                }
                self.muff_lpf.flush_states();
            }
        }
    }

    #[inline(always)]
    fn prepare_active(&mut self, a: f32, mix: f32, mode: AirMode) -> bool {
        if a <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            if self.active_mode.is_some() {
                self.reset();
            }
            return false;
        }

        if let Some(prev) = self.active_mode {
            if prev != mode {
                self.last_air = -1.0;
                match (prev, mode) {
                    (AirMode::Fresh | AirMode::Silk, AirMode::Muff) => {
                        self.muff_lpf.reset();
                    }
                    (AirMode::Muff, AirMode::Fresh | AirMode::Silk) => {
                        self.mid_air.reset();
                        self.high_air.reset();
                        self.post_hpf.reset();
                        self.tone_eq.reset();
                        self.hf_comp.reset();
                    }
                    (AirMode::Fresh, AirMode::Silk) => {
                        self.tone_eq.reset();
                    }
                    _ => {}
                }
            }
        }
        self.active_mode = Some(mode);
        true
    }

    #[inline(always)]
    fn prepare_exciter_params(&mut self, a: f32, profile: &ExciterProfile) {
        if (a - self.last_air).abs() > 1e-4 {
            if profile.apply_clarity_dip {
                self.silk_dip_coeffs = SvfCoeffs::bell(280.0, 0.85, -1.8 * a, self.sample_rate);
            }
            self.cached_drive_mid = 1.0 + profile.drive_mid_span * a;
            self.cached_drive_high = 1.0 + profile.drive_high_span * a;
            self.cached_inv_drive_mid = 1.0 / self.cached_drive_mid;
            self.cached_inv_drive_high = 1.0 / self.cached_drive_high;
            self.cached_makeup_db = profile.makeup_span_db * a;
            self.cached_wet_gain = profile.wet_scale * a;
            self.last_air = a;
        }
        self.hf_comp.set_params(
            profile.thresh_db,
            profile.ratio,
            profile.knee_db,
            profile.attack_ms,
            profile.release_ms,
            self.cached_makeup_db,
        );
    }

    #[inline(always)]
    fn process_exciter(&mut self, input: [f32; 2], a: f32, profile: &ExciterProfile) -> [f32; 2] {
        self.prepare_exciter_params(a, profile);
        self.process_exciter_cached::<true>(input, a, profile)
    }

    #[inline(always)]
    fn process_exciter_cached<const FLUSH: bool>(
        &mut self,
        input: [f32; 2],
        a: f32,
        profile: &ExciterProfile,
    ) -> [f32; 2] {
        let base = if profile.apply_clarity_dip {
            if FLUSH {
                self.tone_eq.process(input, self.silk_dip_coeffs)
            } else {
                self.tone_eq.process_no_flush(input, self.silk_dip_coeffs)
            }
        } else {
            input
        };

        let mid = if FLUSH {
            self.mid_air.process(base, self.mid_coeffs)
        } else {
            self.mid_air.process_no_flush(base, self.mid_coeffs)
        };
        let high = if FLUSH {
            self.high_air.process(base, self.high_coeffs)
        } else {
            self.high_air.process_no_flush(base, self.high_coeffs)
        };

        let drive_mid = self.cached_drive_mid;
        let drive_high = self.cached_drive_high;
        let inv_drive_mid = self.cached_inv_drive_mid;
        let inv_drive_high = self.cached_inv_drive_high;

        let hf_raw = [
            profile.mid_weight * mid[0] + profile.high_weight * high[0],
            profile.mid_weight * mid[1] + profile.high_weight * high[1],
        ];
        let excited_raw = [
            profile.mid_weight * Self::excite_sample(mid[0], drive_mid, inv_drive_mid)
                + profile.high_weight * Self::excite_sample(high[0], drive_high, inv_drive_high),
            profile.mid_weight * Self::excite_sample(mid[1], drive_mid, inv_drive_mid)
                + profile.high_weight * Self::excite_sample(high[1], drive_high, inv_drive_high),
        ];

        let hf_clean = if FLUSH {
            self.post_hpf.process(excited_raw, self.post_hpf_coeffs)
        } else {
            self.post_hpf
                .process_no_flush(excited_raw, self.post_hpf_coeffs)
        };
        let hf_leveled = self.hf_comp.process_cached::<FLUSH>(hf_clean);

        let gr_db = self.hf_comp.state_values()[1];
        let deess = ((gr_db - 2.0) * 0.0625).clamp(0.0, profile.deess_scale) * a;
        let wet_gain = self.cached_wet_gain;

        [
            base[0] - deess * hf_raw[0] + wet_gain * hf_leveled[0],
            base[1] - deess * hf_raw[1] + wet_gain * hf_leveled[1],
        ]
    }

    #[inline(always)]
    fn prepare_muff_params(&mut self, a: f32) {
        if (a - self.last_air).abs() > 1e-4 {
            let cutoff = 18_000.0 * (900.0_f32 / 18_000.0).powf(a);
            let q = 0.75 + 0.35 * a;
            self.muff_coeffs = SvfCoeffs::lowpass(cutoff, q, self.sample_rate);
            self.cached_muff_drive = 1.0 + 0.8 * a;
            self.cached_muff_inv_drive = 1.0 / self.cached_muff_drive;
            self.cached_muff_blend = 0.35 * a;
            self.cached_muff_fade = (a / 0.05).min(1.0);
            self.last_air = a;
        }
    }

    #[inline(always)]
    fn process_muff(&mut self, input: [f32; 2], a: f32) -> [f32; 2] {
        self.prepare_muff_params(a);
        self.process_muff_cached::<true>(input)
    }

    #[inline(always)]
    fn process_muff_cached<const FLUSH: bool>(&mut self, input: [f32; 2]) -> [f32; 2] {
        let sat_in = [
            Self::soft_muff_sat(
                input[0],
                self.cached_muff_drive,
                self.cached_muff_inv_drive,
                self.cached_muff_blend,
            ),
            Self::soft_muff_sat(
                input[1],
                self.cached_muff_drive,
                self.cached_muff_inv_drive,
                self.cached_muff_blend,
            ),
        ];
        let filtered = if FLUSH {
            self.muff_lpf.process(sat_in, self.muff_coeffs)
        } else {
            self.muff_lpf.process_no_flush(sat_in, self.muff_coeffs)
        };
        let fade = self.cached_muff_fade;
        if fade >= 1.0 {
            filtered
        } else {
            [
                input[0] + fade * (filtered[0] - input[0]),
                input[1] + fade * (filtered[1] - input[1]),
            ]
        }
    }

    #[inline(always)]
    fn excite_sample(x: f32, drive: f32, inv_drive: f32) -> f32 {
        let u = x * drive;
        fast_tanh(u + 0.25 * u * u) * inv_drive
    }

    #[inline(always)]
    fn soft_muff_sat(x: f32, drive: f32, inv_drive: f32, blend: f32) -> f32 {
        let sat = fast_tanh(x * drive) * inv_drive;
        x + blend * (sat - x)
    }

    /// Exposes all internal SVF and compressor states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 22] {
        let a = self.mid_air.state_values();
        let b = self.high_air.state_values();
        let c = self.post_hpf.state_values();
        let d = self.tone_eq.state_values();
        let e = self.muff_lpf.state_values();
        let f = self.hf_comp.state_values();
        let mut out = [0.0; 22];
        out[..4].copy_from_slice(&a);
        out[4..8].copy_from_slice(&b);
        out[8..12].copy_from_slice(&c);
        out[12..16].copy_from_slice(&d);
        out[16..20].copy_from_slice(&e);
        out[20..].copy_from_slice(&f);
        out
    }
}

impl Default for Air {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::TAU;

    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum_sq: f64 = samples.iter().map(|&x| (x as f64) * (x as f64)).sum();
        (sum_sq / samples.len().max(1) as f64).sqrt() as f32
    }

    fn dft_mag(samples: &[f32], freq_hz: f32, sample_rate: f32) -> f32 {
        let mut re = 0.0_f64;
        let mut im = 0.0_f64;
        for (i, &x) in samples.iter().enumerate() {
            let angle = (TAU as f64) * (freq_hz as f64) * (i as f64) / (sample_rate as f64);
            re += (x as f64) * angle.cos();
            im -= (x as f64) * angle.sin();
        }
        ((re * re + im * im).sqrt() * 2.0 / samples.len().max(1) as f64) as f32
    }

    fn sine_gain_db(
        air: &mut Air,
        amt: f32,
        mix: f32,
        mode: AirMode,
        freq_hz: f32,
        amp: f32,
    ) -> f32 {
        let sr = 48_000.0;
        air.prepare(sr);
        let len = 4800;
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let x = amp * (TAU * freq_hz * i as f32 / sr).sin();
            out.push(air.process([x, x], amt, mix, mode)[0]);
        }
        let steady_rms = rms(&out[2400..]);
        let in_rms = amp * core::f32::consts::FRAC_1_SQRT_2;
        20.0 * (steady_rms / in_rms).log10()
    }

    #[test]
    fn air_bypass_when_amount_or_mix_below_threshold() {
        let mut air = Air::new();
        air.prepare(48_000.0);

        // Warm up internal states first.
        for i in 0..256 {
            let s = 0.5 * (i as f32 * 0.2).sin();
            air.process([s, -s], 1.0, 1.0, AirMode::Fresh);
        }

        for &mode in &[AirMode::Fresh, AirMode::Silk, AirMode::Muff] {
            let frame = [0.123_456, -0.654_321];
            assert_eq!(air.process(frame, 0.001, 1.0, mode), frame);
            assert_eq!(air.process(frame, 1.0, 0.001, mode), frame);
            for v in air.state_values() {
                assert_eq!(v, 0.0, "expected reset state on bypass");
            }
        }
    }

    #[test]
    fn air_fresh_excites_harmonics_and_levels_sibilance() {
        let sr = 48_000.0;
        let mut air = Air::new();
        air.prepare(sr);

        // 1. Harmonic enrichment from 4 kHz Mid-Air excitation.
        let len = 4800;
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let x = 0.3 * (TAU * 4000.0 * i as f32 / sr).sin();
            out.push(air.process([x, x], 1.0, 1.0, AirMode::Fresh)[0]);
        }
        let steady = &out[1200..];
        let h1 = dft_mag(steady, 4000.0, sr);
        let h2 = dft_mag(steady, 8000.0, sr);
        let h3 = dft_mag(steady, 12_000.0, sr);
        assert!(h2 > h1 * 0.01, "expected 2nd harmonic (h2={h2}, h1={h1})");
        assert!(h3 > h1 * 0.01, "expected 3rd harmonic (h3={h3}, h1={h1})");

        // 2. Dynamic HF leveling: loud sibilant 7 kHz burst gets much less gain than quiet 12 kHz air.
        let low_mid_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Fresh, 250.0, 0.3);
        let quiet_air_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Fresh, 12_000.0, 0.05);
        let loud_sib_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Fresh, 7000.0, 0.85);
        assert!(
            low_mid_db.abs() < 0.4,
            "250 Hz should be transparent: {low_mid_db:.2} dB"
        );
        assert!(
            quiet_air_db > 3.0,
            "quiet 12 kHz air boost too small: {quiet_air_db:.2} dB"
        );
        assert!(
            loud_sib_db < quiet_air_db - 2.5 && loud_sib_db < 2.0,
            "sibilant 7 kHz not dynamically leveled: quiet={quiet_air_db:.2} dB, loud={loud_sib_db:.2} dB"
        );
    }

    #[test]
    fn air_silk_focuses_ultra_high_with_low_mid_clarity_dip() {
        let mut air = Air::new();
        let dip_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Silk, 280.0, 0.25);
        let mid_fresh_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Fresh, 4200.0, 0.15);
        let mid_silk_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Silk, 4200.0, 0.15);
        let high_silk_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Silk, 13_000.0, 0.06);

        assert!(
            dip_db < -1.0 && dip_db > -2.5,
            "expected ~280 Hz dip, got {dip_db:.2} dB"
        );
        assert!(
            mid_silk_db < mid_fresh_db - 1.5,
            "Silk should have less Mid-Air aggression than Fresh: silk={mid_silk_db:.2}, fresh={mid_fresh_db:.2}"
        );
        assert!(
            high_silk_db > 3.0,
            "Silk ultra-high air boost too small: {high_silk_db:.2} dB"
        );
    }

    #[test]
    fn air_muff_rolls_off_highs_warmly_and_respects_mix() {
        let mut air = Air::new();
        let low_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Muff, 100.0, 0.35);
        let high_full_db = sine_gain_db(&mut air, 1.0, 1.0, AirMode::Muff, 10_000.0, 0.35);
        let high_half_mix_db = sine_gain_db(&mut air, 1.0, 0.5, AirMode::Muff, 10_000.0, 0.35);

        assert!(
            low_db.abs() < 0.6,
            "Muff 100 Hz gain unexpected: {low_db:.2} dB"
        );
        assert!(
            high_full_db < -15.0,
            "Muff 10 kHz attenuation insufficient: {high_full_db:.2} dB"
        );
        assert!(
            high_half_mix_db > -8.0 && high_half_mix_db < -4.0,
            "Muff 50% mix unexpected: {high_half_mix_db:.2} dB"
        );
    }

    #[test]
    fn air_zero_subnormals_and_extreme_input_safety() {
        let sr = 48_000.0;
        let mut air = Air::new();
        air.prepare(sr);

        for &mode in &[AirMode::Fresh, AirMode::Silk, AirMode::Muff] {
            air.reset();
            for i in 0..4800 {
                let s = 0.7 * (TAU * 3500.0 * i as f32 / sr).sin();
                air.process([s, -s], 1.0, 1.0, mode);
            }
            for _ in 0..(2.0 * sr) as usize {
                air.process([0.0, 0.0], 1.0, 1.0, mode);
            }
            for v in air.state_values() {
                assert!(!v.is_subnormal(), "{mode:?}: subnormal state {v:e}");
                assert!(v.abs() <= 1e-6, "{mode:?}: state did not decay: {v:e}");
            }

            let extreme = air.process([f32::NAN, f32::INFINITY], 1.0, 1.0, mode);
            assert!(extreme[0].is_finite() && extreme[1].is_finite());
            let hot = air.process([10.0, -10.0], 1.0, 1.0, mode);
            assert!(hot[0].is_finite() && hot[1].is_finite());
        }
    }

    #[test]
    fn air_mode_switch_selective_reset_and_continuity() {
        let sr = 48_000.0;
        let mut air = Air::new();
        air.prepare(sr);

        let sample_at = |i: usize| -> [f32; 2] {
            let t = i as f32 / sr;
            let s = 0.4 * (TAU * 220.0 * t).sin() + 0.15 * (TAU * 4500.0 * t).sin();
            [s, -s]
        };

        // 1. Fresh <-> Silk preserves exciter/compressor states and avoids clicks.
        let mut idx = 0_usize;
        let mut prev_out = [0.0_f32; 2];
        for _ in 0..2400 {
            prev_out = air.process(sample_at(idx), 0.8, 1.0, AirMode::Fresh);
            idx += 1;
        }
        while sample_at(idx)[0].abs() < 0.35 {
            prev_out = air.process(sample_at(idx), 0.8, 1.0, AirMode::Fresh);
            idx += 1;
        }

        let exciter_before = air.state_values();
        assert!(exciter_before[20] > 0.01, "expected active hf_comp state");

        let silk_out = air.process(sample_at(idx), 0.8, 1.0, AirMode::Silk);
        assert!(silk_out[0].is_finite() && silk_out[1].is_finite());
        assert!(!silk_out[0].is_subnormal() && !silk_out[1].is_subnormal());
        let jump = (silk_out[0] - prev_out[0])
            .abs()
            .max((silk_out[1] - prev_out[1]).abs());
        assert!(jump < 0.25, "Fresh -> Silk click jump {jump}");
        let exciter_after = air.state_values();
        assert!(
            exciter_after[20] > 0.01,
            "Fresh -> Silk reset hf_comp unexpectedly: {:?}",
            &exciter_after[20..22]
        );
        // Verify Silk parameters took effect even though `air` stayed 0.8.
        assert!(
            (air.cached_wet_gain - SILK_PROFILE.wet_scale * 0.8).abs() < 1e-5,
            "Silk params not updated on mode switch"
        );

        idx += 1;
        for _ in 0..1200 {
            prev_out = air.process(sample_at(idx), 0.8, 1.0, AirMode::Silk);
            idx += 1;
        }
        while sample_at(idx)[0].abs() < 0.35 {
            prev_out = air.process(sample_at(idx), 0.8, 1.0, AirMode::Silk);
            idx += 1;
        }

        let fresh_out = air.process(sample_at(idx), 0.8, 1.0, AirMode::Fresh);
        let jump_back = (fresh_out[0] - prev_out[0])
            .abs()
            .max((fresh_out[1] - prev_out[1]).abs());
        assert!(jump_back < 0.25, "Silk -> Fresh click jump {jump_back}");
        assert!(
            (air.cached_wet_gain - FRESH_PROFILE.wet_scale * 0.8).abs() < 1e-5,
            "Fresh params not updated on mode switch"
        );

        // 2. Exciter <-> Muff resets ONLY the incoming previously-inactive branch.
        for _ in 0..600 {
            air.process(sample_at(idx), 0.8, 1.0, AirMode::Muff);
            idx += 1;
        }
        assert!(air.state_values()[16..20].iter().any(|&v| v.abs() > 1e-3));

        // Switch Muff -> Fresh on zero input: exciter starts clean while muff_lpf stays untouched.
        let muff_snapshot = air.state_values()[16..20].to_vec();
        let out_mf = air.process([0.0, 0.0], 0.8, 1.0, AirMode::Fresh);
        assert_eq!(out_mf, [0.0, 0.0]);
        assert_eq!(&air.state_values()[16..20], muff_snapshot.as_slice());

        for _ in 0..600 {
            air.process(sample_at(idx), 0.8, 1.0, AirMode::Fresh);
            idx += 1;
        }
        let exciter_snapshot = air.state_values()[0..12].to_vec();

        // Switch Fresh -> Muff on zero input: incoming muff_lpf is reset to zero, exciter untouched.
        let out_fm = air.process([0.0, 0.0], 0.8, 1.0, AirMode::Muff);
        assert_eq!(out_fm, [0.0, 0.0]);
        assert_eq!(&air.state_values()[0..12], exciter_snapshot.as_slice());

        // 3. Block processing across modes stays finite and subnormal-free after decay.
        let mut block = [[0.0_f32; 2]; 128];
        for &mode in &[AirMode::Fresh, AirMode::Silk, AirMode::Muff, AirMode::Fresh] {
            for frame in &mut block {
                *frame = sample_at(idx);
                idx += 1;
            }
            air.process_block(&mut block, 0.8, 1.0, mode);
            for frame in &block {
                assert!(frame[0].is_finite() && frame[1].is_finite());
                assert!(!frame[0].is_subnormal() && !frame[1].is_subnormal());
            }
        }

        for _ in 0..(2.0 * sr) as usize {
            air.process([0.0, 0.0], 0.8, 1.0, AirMode::Fresh);
        }
        for v in air.state_values() {
            assert!(!v.is_subnormal(), "subnormal state after switch: {v:e}");
        }
    }
}
