//! Wobble module: Catmull-Rom modulated delay line with multi-mode Wow, Flutter, and LPF sag.

use crate::delay::StereoDelayLine;
use crate::denormal::{fast_sin_turns, flush_subnormal, sanitize_audio};
use crate::svf::{SvfCoeffs, TptSvf};

/// Character mode for the tape wow and flutter modulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WobbleMode {
    /// Slow organic wow drift (~0.35-0.9 Hz) without flutter.
    Wow,
    /// Classic balance of wow, irregular flutter (~4-8 Hz), and gentle HF dip.
    #[default]
    Tape,
    /// Deep asymmetric cassette dips, pronounced flutter, and subtle stereo azimuth.
    Warped,
}

/// Computes the fixed PDC latency in samples (`~5 ms`) for a sample rate.
#[inline]
pub fn latency_samples_for_rate(sample_rate: f32) -> usize {
    ((0.005 * sample_rate.max(8000.0)).round() as usize).max(4)
}

#[inline(always)]
fn wrap_unit_phase(p: f32) -> f32 {
    if p >= 1.0 {
        p - 1.0
    } else if p < 0.0 {
        p + 1.0
    } else {
        p
    }
}

#[inline(always)]
fn xorshift32(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    // Map to [-1.0, 1.0].
    ((x >> 8) as f32 * (1.0 / 8_388_608.0)) - 1.0
}

#[derive(Debug, Clone, Copy)]
struct WobbleFrameParams {
    mod_main: f32,
    stereo_offset: f32,
    am_l: f32,
    am_r: f32,
    sag_cutoff: f32,
}

/// Tape wow and flutter pitch, micro-AM, and dynamic LPF sag modulator.
#[derive(Debug, Clone)]
pub struct Wobble {
    delay: StereoDelayLine,
    sag_lpf: TptSvf,
    sag_coeffs: SvfCoeffs,
    sample_rate: f32,
    base_delay_samples: usize,
    wow_phase_a: f32,
    wow_phase_b: f32,
    flutter_phase_a: f32,
    flutter_phase_b: f32,
    wow_drift: f32,
    flutter_noise: f32,
    stereo_drift: f32,
    drift_coeff: f32,
    flutter_noise_coeff: f32,
    sag_update_counter: u8,
    last_sag_cutoff: f32,
    was_active: bool,
    rng: u32,
}

impl Wobble {
    const BYPASS_THRESHOLD: f32 = 0.001;
    const WOW_HZ_A: f32 = 0.43;
    const WOW_HZ_B: f32 = 0.79;
    const FLUTTER_HZ_A: f32 = 4.7;
    const FLUTTER_HZ_B: f32 = 7.3;

    /// Creates a new `Wobble` processor.
    pub fn new() -> Self {
        let sr = 48_000.0;
        Self {
            delay: StereoDelayLine::new(),
            sag_lpf: TptSvf::default(),
            sag_coeffs: SvfCoeffs::lowpass(19_500.0, 0.707, sr),
            sample_rate: sr,
            base_delay_samples: latency_samples_for_rate(sr),
            wow_phase_a: 0.0,
            wow_phase_b: 0.21,
            flutter_phase_a: 0.0,
            flutter_phase_b: 0.37,
            wow_drift: 0.0,
            flutter_noise: 0.0,
            stereo_drift: 0.0,
            drift_coeff: 0.001,
            flutter_noise_coeff: 0.01,
            sag_update_counter: 0,
            last_sag_cutoff: -1.0,
            was_active: false,
            rng: 0x517C_C1B7,
        }
    }

    /// Preallocates delay memory and configures LFO coefficients for `sample_rate`.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        self.sample_rate = sr;
        self.base_delay_samples = latency_samples_for_rate(sr);
        let max_samples = ((0.025 * sr).ceil() as usize).max(self.base_delay_samples + 16);
        self.delay.resize(max_samples);

        self.drift_coeff = 1.0 - (-1.0 / (0.40 * sr)).exp();
        self.flutter_noise_coeff = 1.0 - (-1.0 / (0.018 * sr)).exp();
        self.reset();
    }

    /// Clears delay buffers, filter states, and LFO state without reallocating.
    pub fn reset(&mut self) {
        self.delay.clear();
        self.reset_modulation();
    }

    fn reset_modulation(&mut self) {
        self.sag_lpf.reset();
        self.sag_coeffs = SvfCoeffs::lowpass(19_500.0, 0.707, self.sample_rate);
        self.wow_phase_a = 0.0;
        self.wow_phase_b = 0.21;
        self.flutter_phase_a = 0.0;
        self.flutter_phase_b = 0.37;
        self.wow_drift = 0.0;
        self.flutter_noise = 0.0;
        self.stereo_drift = 0.0;
        self.sag_update_counter = 0;
        self.last_sag_cutoff = -1.0;
        self.was_active = false;
        self.rng = 0x517C_C1B7;
    }

    /// Returns fixed PDC latency in samples.
    #[inline]
    pub fn latency_samples(&self) -> usize {
        self.base_delay_samples
    }

    /// Exposes internal drift and sag-LPF states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 7] {
        let svf = self.sag_lpf.state_values();
        [
            self.wow_drift,
            self.flutter_noise,
            self.stereo_drift,
            svf[0],
            svf[1],
            svf[2],
            svf[3],
        ]
    }

    /// Processes a stereo frame; `wobble_mix` scales modulation depth without comb filtering.
    #[inline]
    pub fn process(
        &mut self,
        input: [f32; 2],
        wobble: f32,
        wobble_mix: f32,
        mode: WobbleMode,
    ) -> [f32; 2] {
        let w = sanitize_audio(wobble).clamp(0.0, 1.0);
        let mix = sanitize_audio(wobble_mix).clamp(0.0, 1.0);
        if w <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            self.delay.push(input);
            if self.was_active {
                self.reset_modulation();
            }
            let d = self.base_delay_samples as f32;
            return [
                self.delay.read_catmull_rom_channel(0, d),
                self.delay.read_catmull_rom_channel(1, d),
            ];
        }
        self.was_active = true;

        let eff = w * mix;
        let amt = eff * eff;
        self.process_active_frame::<true>(input, amt, mode)
    }

    #[inline(never)]
    pub(crate) fn process_block(
        &mut self,
        frames: &mut [[f32; 2]],
        wobble: f32,
        wobble_mix: f32,
        mode: WobbleMode,
    ) {
        let w = sanitize_audio(wobble).clamp(0.0, 1.0);
        let mix = sanitize_audio(wobble_mix).clamp(0.0, 1.0);
        if w <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset_modulation();
            }
            let d = self.base_delay_samples as f32;
            for frame in frames.iter_mut() {
                self.delay.push(*frame);
                *frame = [
                    self.delay.read_catmull_rom_channel(0, d),
                    self.delay.read_catmull_rom_channel(1, d),
                ];
            }
            return;
        }
        self.was_active = true;

        let eff = w * mix;
        let amt = eff * eff;
        match mode {
            WobbleMode::Wow => {
                for frame in frames.iter_mut() {
                    *frame = self.process_active_frame::<false>(*frame, amt, WobbleMode::Wow);
                }
            }
            WobbleMode::Tape => {
                for frame in frames.iter_mut() {
                    *frame = self.process_active_frame::<false>(*frame, amt, WobbleMode::Tape);
                }
            }
            WobbleMode::Warped => {
                for frame in frames.iter_mut() {
                    *frame = self.process_active_frame::<false>(*frame, amt, WobbleMode::Warped);
                }
            }
        }
        self.wow_drift = flush_subnormal(self.wow_drift);
        self.flutter_noise = flush_subnormal(self.flutter_noise);
        self.stereo_drift = flush_subnormal(self.stereo_drift);
        self.sag_lpf.flush_states();
    }

    #[inline(always)]
    fn process_active_frame<const FLUSH: bool>(
        &mut self,
        input: [f32; 2],
        amt: f32,
        mode: WobbleMode,
    ) -> [f32; 2] {
        self.delay.push(input);
        self.advance_oscillators::<FLUSH>();

        let frame = self.compute_frame_params(amt, mode);

        let base = self.base_delay_samples as f32;
        let max_d = self.delay.max_delay() as f32;
        let delay_l = (base + frame.mod_main - 0.5 * frame.stereo_offset).clamp(1.0, max_d);
        let delay_r = (base + frame.mod_main + 0.5 * frame.stereo_offset).clamp(1.0, max_d);

        let wet_l = self.delay.read_catmull_rom_channel(0, delay_l) * frame.am_l;
        let wet_r = self.delay.read_catmull_rom_channel(1, delay_r) * frame.am_r;

        if self.sag_update_counter == 0 && (frame.sag_cutoff - self.last_sag_cutoff).abs() > 0.5 {
            self.sag_coeffs = SvfCoeffs::lowpass(frame.sag_cutoff, 0.707, self.sample_rate);
            self.last_sag_cutoff = frame.sag_cutoff;
        }
        self.sag_update_counter = (self.sag_update_counter + 1) & 15;

        if FLUSH {
            self.sag_lpf.process([wet_l, wet_r], self.sag_coeffs)
        } else {
            self.sag_lpf
                .process_no_flush([wet_l, wet_r], self.sag_coeffs)
        }
    }

    #[inline(always)]
    fn advance_oscillators<const FLUSH: bool>(&mut self) {
        let r_wow = xorshift32(&mut self.rng);
        let r_flt = xorshift32(&mut self.rng);
        let r_str = xorshift32(&mut self.rng);
        let next_wow = self.wow_drift + self.drift_coeff * (r_wow - self.wow_drift);
        let next_flt = self.flutter_noise + self.flutter_noise_coeff * (r_flt - self.flutter_noise);
        let next_str = self.stereo_drift + self.drift_coeff * (r_str - self.stereo_drift);
        if FLUSH {
            self.wow_drift = flush_subnormal(next_wow);
            self.flutter_noise = flush_subnormal(next_flt);
            self.stereo_drift = flush_subnormal(next_str);
        } else {
            self.wow_drift = next_wow;
            self.flutter_noise = next_flt;
            self.stereo_drift = next_str;
        }

        let inv_sr = 1.0 / self.sample_rate;
        let wow_hz_a = Self::WOW_HZ_A * (1.0 + 0.30 * self.wow_drift);
        let wow_hz_b = Self::WOW_HZ_B * (1.0 - 0.22 * self.wow_drift);
        self.wow_phase_a = wrap_unit_phase(self.wow_phase_a + wow_hz_a * inv_sr);
        self.wow_phase_b = wrap_unit_phase(self.wow_phase_b + wow_hz_b * inv_sr);

        let flt_hz_a = Self::FLUTTER_HZ_A * (1.0 + 0.18 * self.flutter_noise);
        let flt_hz_b = Self::FLUTTER_HZ_B * (1.0 - 0.14 * self.flutter_noise);
        self.flutter_phase_a = wrap_unit_phase(self.flutter_phase_a + flt_hz_a * inv_sr);
        self.flutter_phase_b = wrap_unit_phase(self.flutter_phase_b + flt_hz_b * inv_sr);
    }

    #[inline(always)]
    fn compute_frame_params(&self, amt: f32, mode: WobbleMode) -> WobbleFrameParams {
        let wow_wave = 0.55 * fast_sin_turns(self.wow_phase_a)
            + 0.30 * fast_sin_turns(self.wow_phase_b)
            + 0.15 * self.wow_drift;
        let dip_raw = (0.5 + 0.5 * wow_wave).clamp(0.0, 1.0);
        let sr = self.sample_rate;

        if mode == WobbleMode::Wow {
            let mod_main = 0.0026 * sr * amt * wow_wave;
            let stereo_offset = 0.00008 * sr * amt * self.stereo_drift;
            let am = 1.0 - 0.025 * amt * dip_raw;
            let sag_cutoff = 19_500.0 - amt * dip_raw * 4_500.0;
            return WobbleFrameParams {
                mod_main,
                stereo_offset,
                am_l: am,
                am_r: am,
                sag_cutoff,
            };
        }

        let flt_sin_a = fast_sin_turns(self.flutter_phase_a);
        let flt_wave = 0.48 * flt_sin_a
            + 0.27 * fast_sin_turns(self.flutter_phase_b)
            + 0.25 * self.flutter_noise;
        let flt_pos = (0.5 + 0.5 * flt_wave).clamp(0.0, 1.0);
        let flt_neg = (0.5 - 0.5 * flt_wave).clamp(0.0, 1.0);

        match mode {
            WobbleMode::Wow => unreachable!(),
            WobbleMode::Tape => {
                let mod_main = 0.0028 * sr * amt * wow_wave + 0.00040 * sr * amt * flt_wave;
                let stereo_offset = 0.00022 * sr * amt * self.stereo_drift;
                let am_l = 1.0 - 0.065 * amt * (0.45 * dip_raw + 0.55 * flt_pos);
                let am_r = 1.0 - 0.065 * amt * (0.45 * dip_raw + 0.55 * flt_neg);
                let sag_cutoff = 18_500.0 - amt * dip_raw * 9_500.0;
                WobbleFrameParams {
                    mod_main,
                    stereo_offset,
                    am_l,
                    am_r,
                    sag_cutoff,
                }
            }
            WobbleMode::Warped => {
                let asym_dip = dip_raw * dip_raw;
                let mod_main = 0.0030 * sr * amt * (0.65 * wow_wave + 0.90 * asym_dip)
                    + 0.00075 * sr * amt * flt_wave;
                let stereo_offset =
                    0.00045 * sr * amt * self.stereo_drift + 0.00014 * sr * amt * flt_sin_a;
                let am_l = 1.0 - 0.13 * amt * (0.50 * asym_dip + 0.50 * flt_pos);
                let am_r = 1.0 - 0.13 * amt * (0.50 * asym_dip + 0.50 * flt_neg);
                let sag_cutoff = 16_500.0 - amt * asym_dip * 12_000.0;
                WobbleFrameParams {
                    mod_main,
                    stereo_offset,
                    am_l,
                    am_r,
                    sag_cutoff,
                }
            }
        }
    }
}

impl Default for Wobble {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::TAU;

    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum_sq: f32 = samples.iter().map(|&x| x * x).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    #[test]
    fn bypass_preserves_exact_base_delay() {
        let sr = 48_000.0;
        let mut w = Wobble::new();
        w.prepare(sr);
        let lat = w.latency_samples();

        for i in 0..(lat + 16) {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let out = w.process([x, -x], 0.0, 1.0, WobbleMode::Tape);
            if i == lat {
                assert_eq!(out, [1.0, -1.0]);
            } else {
                assert_eq!(out, [0.0, 0.0]);
            }
        }

        // Also bypasses cleanly when wobble_mix <= 0.001 even if wobble is 1.0.
        w.reset();
        for i in 0..(lat + 16) {
            let x = if i == 0 { 0.75 } else { 0.0 };
            let out = w.process([x, x], 1.0, 0.001, WobbleMode::Warped);
            if i == lat {
                assert_eq!(out, [0.75, 0.75]);
            } else {
                assert_eq!(out, [0.0, 0.0]);
            }
        }
    }

    #[test]
    fn no_comb_filter_dips_at_half_mix_on_static_sine() {
        let sr = 48_000.0;
        let mut w = Wobble::new();
        w.prepare(sr);
        let lat = w.latency_samples();

        let len = 4800;
        let mut out_l = Vec::with_capacity(len);
        for i in 0..len {
            let s = 0.5 * (TAU * 1000.0 * i as f32 / sr).sin();
            let [l, _] = w.process([s, s], 0.5, 0.5, WobbleMode::Tape);
            out_l.push(l);
        }

        let in_rms = 0.5 * core::f32::consts::FRAC_1_SQRT_2;
        let out_rms = rms(&out_l[lat + 256..]);
        let diff_db = 20.0 * (out_rms / in_rms).log10();
        assert!(
            diff_db.abs() < 0.5,
            "unexpected comb-filter level dip at wobble_mix=0.5: {diff_db:.3} dB"
        );
    }

    #[test]
    fn modes_differ_in_modulation_and_sag_behavior() {
        let sr = 48_000.0;
        let len = 24_000;
        let run_mode = |mode: WobbleMode| -> (Vec<f32>, Vec<f32>) {
            let mut w = Wobble::new();
            w.prepare(sr);
            let mut l_out = Vec::with_capacity(len);
            let mut r_out = Vec::with_capacity(len);
            for i in 0..len {
                let t = i as f32 / sr;
                let s = 0.35 * (TAU * 440.0 * t).sin() + 0.25 * (TAU * 6000.0 * t).sin();
                let [l, r] = w.process([s, s], 0.9, 1.0, mode);
                l_out.push(l);
                r_out.push(r);
            }
            (l_out, r_out)
        };

        let (wow_l, _) = run_mode(WobbleMode::Wow);
        let (tape_l, _) = run_mode(WobbleMode::Tape);
        let (warped_l, warped_r) = run_mode(WobbleMode::Warped);

        let wow_tape_diff: f32 = wow_l[1000..]
            .iter()
            .zip(tape_l[1000..].iter())
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
            / (len - 1000) as f32;
        assert!(
            wow_tape_diff > 0.01,
            "Wow and Tape should differ measurably"
        );

        let tape_warped_diff: f32 = tape_l[1000..]
            .iter()
            .zip(warped_l[1000..].iter())
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
            / (len - 1000) as f32;
        assert!(
            tape_warped_diff > 0.01,
            "Tape and Warped should differ measurably"
        );

        // Warped produces subtle stereo azimuth difference between L and R.
        let stereo_diff = rms(&warped_l[1000..]
            .iter()
            .zip(warped_r[1000..].iter())
            .map(|(a, b)| a - b)
            .collect::<Vec<_>>());
        assert!(
            stereo_diff > 0.005,
            "Warped mode should exhibit subtle stereo azimuth: {stereo_diff:e}"
        );
    }

    #[test]
    fn no_subnormals_after_silence_or_bypass() {
        let sr = 48_000.0;
        let mut w = Wobble::new();
        w.prepare(sr);

        for i in 0..4800 {
            let s = 0.5 * (TAU * 440.0 * i as f32 / sr).sin();
            w.process([s, s], 0.9, 1.0, WobbleMode::Warped);
        }
        for _ in 0..96_000 {
            w.process([0.0, 0.0], 0.9, 1.0, WobbleMode::Warped);
        }
        for v in w.state_values() {
            assert!(
                !v.is_subnormal(),
                "wobble state subnormal after silence: {v:e}"
            );
        }

        // Transitioning to bypass flushes modulation/filter states cleanly.
        let out = w.process([0.0, 0.0], 0.0, 1.0, WobbleMode::Warped);
        assert_eq!(out, [0.0, 0.0]);
        for v in w.state_values() {
            assert_eq!(v, 0.0);
        }
    }
}
