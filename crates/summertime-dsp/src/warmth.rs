//! Warmth module: pre-emphasis EQ, 2x polyphase IIR oversampled saturation,
//! DC blocker, mode-tuned analog compression, post-LPF, and RMS auto-gain.

use core::f32::consts::PI;

use crate::denormal::{flush_subnormal, sanitize_audio};
use crate::dynamics::SoftKneeCompressor;
use crate::svf::{SvfCoeffs, TptSvf};

/// 9th-order elliptic half-band allpass coefficients (passband flat to 0.4*Fs_1x, >70 dB stopband).
const A0_COEFFS: [f32; 2] = [0.079_866_43, 0.545_323_65];
const A1_COEFFS: [f32; 2] = [0.283_829_34, 0.834_411_9];

/// Analog saturation and compression character for the `Warmth` module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WarmthMode {
    /// J-37 / Tape MELLO-FI character: 80 Hz head-bump, asymmetric tape saturation,
    /// slow tape compression, and gentle 15 kHz HF roll-off.
    #[default]
    Tape,
    /// Triode / Vari-Mu character: 180 Hz low-mid body, even+odd triode harmonics
    /// preserving top-end, and smooth vari-mu compression.
    Tube,
    /// Vintage console/preamp character: 1.5 kHz mid-push pre-emphasis, stronger
    /// asymmetric saturation, faster FET-like compression, and 14 kHz post-LPF.
    Crunch,
}

#[derive(Debug, Clone, Copy)]
struct ModeProfile {
    drive: f32,
    bias: f32,
    asym: f32,
    sat_gain: f32,
    sat_blend: f32,
    thresh_db: f32,
    ratio: f32,
    knee_db: f32,
    attack_ms: f32,
    release_ms: f32,
    makeup_db: f32,
    post_lpf_hz: Option<f32>,
}

#[derive(Debug, Clone, Copy, Default)]
struct AllpassChain {
    z: [f32; 2],
}

impl AllpassChain {
    #[inline(always)]
    fn process(&mut self, mut x: f32, coeffs: [f32; 2]) -> f32 {
        for (state, coeff) in self.z.iter_mut().zip(coeffs) {
            let y = coeff * x + *state;
            *state = flush_subnormal(x - coeff * y);
            x = y;
        }
        x
    }

    fn reset(&mut self) {
        self.z = [0.0, 0.0];
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct WarmthChannel {
    up_a0: AllpassChain,
    up_a1: AllpassChain,
    dn_a0: AllpassChain,
    dn_a1: AllpassChain,
    dc_x1: f32,
    dc_y1: f32,
}

impl WarmthChannel {
    fn reset(&mut self) {
        self.up_a0.reset();
        self.up_a1.reset();
        self.dn_a0.reset();
        self.dn_a1.reset();
        self.dc_x1 = 0.0;
        self.dc_y1 = 0.0;
    }

    #[inline(always)]
    fn dc_block(&mut self, x: f32, r: f32) -> f32 {
        let x_clean = flush_subnormal(x);
        let y = flush_subnormal(x_clean - self.dc_x1 + r * self.dc_y1);
        self.dc_x1 = x_clean;
        self.dc_y1 = y;
        y
    }

    fn state_values(&self) -> [f32; 10] {
        [
            self.up_a0.z[0],
            self.up_a0.z[1],
            self.up_a1.z[0],
            self.up_a1.z[1],
            self.dn_a0.z[0],
            self.dn_a0.z[1],
            self.dn_a1.z[0],
            self.dn_a1.z[1],
            self.dc_x1,
            self.dc_y1,
        ]
    }
}

#[derive(Debug, Clone, Copy)]
struct RmsAutoGain {
    in_sq: f32,
    wet_sq: f32,
    gain: f32,
    coeff: f32,
}

impl RmsAutoGain {
    fn new() -> Self {
        let mut s = Self {
            in_sq: 0.0,
            wet_sq: 0.0,
            gain: 1.0,
            coeff: 0.001,
        };
        s.prepare(48_000.0);
        s
    }

    fn prepare(&mut self, sample_rate: f32) {
        let tau_samples = 0.015 * sample_rate.max(8000.0);
        self.coeff = 1.0 - (-1.0 / tau_samples).exp();
        self.reset();
    }

    fn reset(&mut self) {
        self.in_sq = 0.0;
        self.wet_sq = 0.0;
        self.gain = 1.0;
    }

    #[inline]
    fn process(&mut self, input: [f32; 2], wet: [f32; 2]) -> [f32; 2] {
        let in_p = 0.5 * (input[0] * input[0] + input[1] * input[1]);
        let wet_p = 0.5 * (wet[0] * wet[0] + wet[1] * wet[1]);
        self.in_sq = flush_subnormal(self.in_sq + self.coeff * (in_p - self.in_sq));
        self.wet_sq = flush_subnormal(self.wet_sq + self.coeff * (wet_p - self.wet_sq));

        let target = if self.in_sq > 1e-8 && self.wet_sq > 1e-8 {
            (self.in_sq / self.wet_sq).sqrt().clamp(0.6, 1.8)
        } else {
            1.0
        };
        self.gain += self.coeff * (target - self.gain);
        [wet[0] * self.gain, wet[1] * self.gain]
    }

    fn state_values(&self) -> [f32; 3] {
        [self.in_sq, self.wet_sq, self.gain]
    }
}

/// Multi-mode analog warmth processor with pre-EQ, 2x oversampled saturation,
/// soft-knee compression, post-LPF, RMS auto-gain, and parallel dry/wet mix.
#[derive(Debug, Clone)]
pub struct Warmth {
    sample_rate: f32,
    channels: [WarmthChannel; 2],
    pre_eq: TptSvf,
    post_lpf: TptSvf,
    comp: SoftKneeCompressor,
    auto_gain: RmsAutoGain,
    dc_r: f32,
    was_active: bool,
    active_mode: WarmthMode,
}

impl Warmth {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Warmth` processor.
    pub fn new() -> Self {
        Self {
            sample_rate: 48_000.0,
            channels: [WarmthChannel::default(); 2],
            pre_eq: TptSvf::default(),
            post_lpf: TptSvf::default(),
            comp: SoftKneeCompressor::new(),
            auto_gain: RmsAutoGain::new(),
            dc_r: 0.999,
            was_active: false,
            active_mode: WarmthMode::Tape,
        }
    }

    /// Configures coefficients for the given host sample rate.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        self.sample_rate = sr;
        let sr_2x = sr * 2.0;
        self.dc_r = (1.0 - (2.0 * PI * 10.0 / sr_2x)).clamp(0.95, 0.9999);
        self.comp.prepare(sr);
        self.auto_gain.prepare(sr);
        self.reset();
    }

    /// Resets all filter, compressor, RMS auto-gain, and DC-blocker states.
    pub fn reset(&mut self) {
        self.channels[0].reset();
        self.channels[1].reset();
        self.pre_eq.reset();
        self.post_lpf.reset();
        self.comp.reset();
        self.auto_gain.reset();
        self.was_active = false;
    }

    /// Processes a stereo frame; bypasses cleanly when `warmth <= 0.001 || warmth_mix <= 0.001`.
    #[inline]
    pub fn process(
        &mut self,
        input: [f32; 2],
        warmth: f32,
        warmth_mix: f32,
        mode: WarmthMode,
    ) -> [f32; 2] {
        let w = warmth.clamp(0.0, 1.0);
        let mix = warmth_mix.clamp(0.0, 1.0);
        if w <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return input;
        }
        if self.was_active && self.active_mode != mode {
            self.reset();
        }
        self.was_active = true;
        self.active_mode = mode;

        let clean_in = [sanitize_audio(input[0]), sanitize_audio(input[1])];
        let profile = Self::mode_profile(mode, w);
        let pre_coeffs = Self::pre_eq_coeffs(mode, w, self.sample_rate);
        let pre = self.pre_eq.process(clean_in, pre_coeffs);

        let sat = [
            Self::process_ch(&mut self.channels[0], pre[0], &profile, self.dc_r),
            Self::process_ch(&mut self.channels[1], pre[1], &profile, self.dc_r),
        ];

        let comp_out = self.comp.process(
            sat,
            profile.thresh_db,
            profile.ratio,
            profile.knee_db,
            profile.attack_ms,
            profile.release_ms,
            profile.makeup_db,
        );

        let leveled = self.auto_gain.process(clean_in, comp_out);

        let shaped = match profile.post_lpf_hz {
            Some(cutoff) => {
                let lpf_coeffs = SvfCoeffs::lowpass(cutoff, 0.65, self.sample_rate);
                self.post_lpf.process(leveled, lpf_coeffs)
            }
            None => leveled,
        };

        [
            clean_in[0] + mix * (shaped[0] - clean_in[0]),
            clean_in[1] + mix * (shaped[1] - clean_in[1]),
        ]
    }

    #[inline]
    fn pre_eq_coeffs(mode: WarmthMode, w: f32, sample_rate: f32) -> SvfCoeffs {
        match mode {
            WarmthMode::Tape => SvfCoeffs::bell(80.0, 0.85, 2.2 * w, sample_rate),
            WarmthMode::Tube => SvfCoeffs::bell(180.0, 0.75, 2.4 * w, sample_rate),
            WarmthMode::Crunch => SvfCoeffs::bell(1500.0, 0.80, 3.0 * w, sample_rate),
        }
    }

    #[inline]
    fn mode_profile(mode: WarmthMode, w: f32) -> ModeProfile {
        match mode {
            WarmthMode::Tape => {
                let drive = 1.0 + 1.6 * w.powf(1.15);
                ModeProfile {
                    drive,
                    bias: 0.22 * w,
                    asym: 0.0,
                    sat_gain: 1.0 / (1.0 + 0.56 * (drive - 1.0)),
                    sat_blend: 0.85 * (w / 0.05).min(1.0),
                    thresh_db: -11.0 - 4.0 * w,
                    ratio: 1.0 + 1.2 * w,
                    knee_db: 8.0,
                    attack_ms: 20.0,
                    release_ms: 140.0,
                    makeup_db: 2.2 * w,
                    post_lpf_hz: Some(17_500.0 - 2_500.0 * w),
                }
            }
            WarmthMode::Tube => {
                let drive = 1.0 + 1.8 * w.powf(1.1);
                ModeProfile {
                    drive,
                    bias: 0.14 * w,
                    asym: 0.26 * w,
                    sat_gain: 1.0 / (1.0 + 0.52 * (drive - 1.0)),
                    sat_blend: 0.88 * (w / 0.05).min(1.0),
                    thresh_db: -11.5 - 4.5 * w,
                    ratio: 1.0 + 1.4 * w,
                    knee_db: 12.0,
                    attack_ms: 25.0,
                    release_ms: 180.0,
                    makeup_db: 2.4 * w,
                    post_lpf_hz: None,
                }
            }
            WarmthMode::Crunch => {
                let drive = 1.0 + 2.8 * w.powf(1.1);
                ModeProfile {
                    drive,
                    bias: 0.28 * w,
                    asym: 0.18 * w,
                    sat_gain: 1.0 / (1.0 + 0.65 * (drive - 1.0)),
                    sat_blend: 0.92 * (w / 0.05).min(1.0),
                    thresh_db: -12.0 - 5.5 * w,
                    ratio: 1.0 + 2.4 * w,
                    knee_db: 6.0,
                    attack_ms: 3.5,
                    release_ms: 85.0,
                    makeup_db: 2.8 * w,
                    post_lpf_hz: Some(16_500.0 - 2_500.0 * w),
                }
            }
        }
    }

    #[inline(always)]
    fn process_ch(ch: &mut WarmthChannel, x: f32, p: &ModeProfile, dc_r: f32) -> f32 {
        // 2x polyphase IIR upsample
        let u0 = ch.up_a0.process(x, A0_COEFFS);
        let u1 = ch.up_a1.process(x, A1_COEFFS);

        // Asymmetric waveshaper + DC blocker at 2x rate
        let s0 = Self::shape(u0, p);
        let s1 = Self::shape(u1, p);
        let d0 = ch.dc_block(s0, dc_r);
        let d1 = ch.dc_block(s1, dc_r);

        // 2x polyphase IIR downsample: 0.5 * (A0(d1) + A1(d0))
        0.5 * (ch.dn_a0.process(d1, A0_COEFFS) + ch.dn_a1.process(d0, A1_COEFFS))
    }

    #[inline(always)]
    fn shape(x: f32, p: &ModeProfile) -> f32 {
        let driven = p.drive * x;
        let curved = if p.asym > 0.0 {
            driven - p.asym * (driven * driven) / (1.0 + 0.5 * driven.abs())
        } else {
            driven
        };
        let saturated = ((curved + p.bias).tanh() - p.bias.tanh()) * p.sat_gain;
        x + p.sat_blend * (saturated - x)
    }

    /// Exposes internal IIR, SVF, compressor, RMS auto-gain, and DC-blocker states
    /// for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 33] {
        let a = self.channels[0].state_values();
        let b = self.channels[1].state_values();
        let pre = self.pre_eq.state_values();
        let post = self.post_lpf.state_values();
        let comp = self.comp.state_values();
        let rms = self.auto_gain.state_values();
        let mut out = [0.0; 33];
        out[..10].copy_from_slice(&a);
        out[10..20].copy_from_slice(&b);
        out[20..24].copy_from_slice(&pre);
        out[24..28].copy_from_slice(&post);
        out[28..30].copy_from_slice(&comp);
        out[30..33].copy_from_slice(&rms);
        out
    }
}

impl Default for Warmth {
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

    fn dft_mag(samples: &[f32], freq_hz: f32, sr: f32) -> f32 {
        let n = samples.len() as f64;
        let mut re = 0.0_f64;
        let mut im = 0.0_f64;
        for (i, &x) in samples.iter().enumerate() {
            let angle = (TAU as f64) * (freq_hz as f64) * (i as f64) / (sr as f64);
            re += (x as f64) * angle.cos();
            im -= (x as f64) * angle.sin();
        }
        ((re * re + im * im).sqrt() * 2.0 / n) as f32
    }

    #[test]
    fn warmth_bypass_when_amount_or_mix_below_threshold() {
        let mut w = Warmth::new();
        w.prepare(48_000.0);

        for &mode in &[WarmthMode::Tape, WarmthMode::Tube, WarmthMode::Crunch] {
            let frame = [0.42, -0.31];
            assert_eq!(w.process(frame, 0.001, 1.0, mode), frame);
            assert_eq!(w.process(frame, 0.8, 0.0, mode), frame);
            assert_eq!(w.process(frame, 0.8, 0.001, mode), frame);
        }
    }

    #[test]
    fn warmth_all_modes_harmonics_and_rms_compensation() {
        let sr = 48_000.0;
        let mut w = Warmth::new();
        w.prepare(sr);

        let len = 4096;
        let src: Vec<f32> = (0..len)
            .map(|i| 0.5 * (TAU * 1000.0 * i as f32 / sr).sin())
            .collect();
        let dry_rms = rms(&src[1000..3880]);

        for &mode in &[WarmthMode::Tape, WarmthMode::Tube, WarmthMode::Crunch] {
            for &amount in &[0.5_f32, 1.0_f32] {
                w.reset();
                let mut out = Vec::with_capacity(len);
                for &s in &src {
                    out.push(w.process([s, s], amount, 1.0, mode)[0]);
                }
                let steady = &out[1000..3880];
                let h1 = dft_mag(steady, 1000.0, sr);
                let h2 = dft_mag(steady, 2000.0, sr);
                let h3 = dft_mag(steady, 3000.0, sr);
                assert!(
                    h2 > h1 * 0.01,
                    "{mode:?} w={amount}: missing 2nd harmonic (h2={h2}, h1={h1})"
                );
                assert!(
                    h3 > h1 * 0.01,
                    "{mode:?} w={amount}: missing 3rd harmonic (h3={h3}, h1={h1})"
                );
                let diff_db = 20.0 * (rms(steady) / dry_rms).log10();
                assert!(
                    diff_db.abs() <= 1.5,
                    "{mode:?} w={amount}: RMS shift {diff_db:.2} dB exceeded +-1.5 dB"
                );
            }
        }
    }

    #[test]
    fn warmth_spectral_coloring_and_peak_compression() {
        let sr = 48_000.0;
        let mut w = Warmth::new();
        w.prepare(sr);

        let measure = |w: &mut Warmth, mode: WarmthMode, freq: f32| -> f32 {
            w.reset();
            let len = 4800;
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let s = 0.25 * (TAU * freq * i as f32 / sr).sin();
                out.push(w.process([s, s], 1.0, 1.0, mode)[0]);
            }
            rms(&out[2400..])
        };

        // Tape rolls off 17 kHz more than Tube (which preserves top-end).
        let tape_hf = measure(&mut w, WarmthMode::Tape, 17_000.0);
        let tube_hf = measure(&mut w, WarmthMode::Tube, 17_000.0);
        assert!(
            tube_hf > tape_hf * 1.12,
            "expected Tube to preserve top-end better than Tape (tube={tube_hf}, tape={tape_hf})"
        );

        // Crunch emphasizes 1.5 kHz relative to 200 Hz on a two-tone signal.
        let measure_tilt = |w: &mut Warmth, mode: WarmthMode| -> f32 {
            w.reset();
            let len = 4800;
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let s = 0.2 * (TAU * 200.0 * i as f32 / sr).sin()
                    + 0.2 * (TAU * 1500.0 * i as f32 / sr).sin();
                out.push(w.process([s, s], 1.0, 1.0, mode)[0]);
            }
            let steady = &out[1920..4800];
            dft_mag(steady, 1500.0, sr) / dft_mag(steady, 200.0, sr)
        };
        let crunch_tilt = measure_tilt(&mut w, WarmthMode::Crunch);
        let tape_tilt = measure_tilt(&mut w, WarmthMode::Tape);
        assert!(
            crunch_tilt > tape_tilt * 1.15,
            "expected Crunch 1.5 kHz mid-push (crunch_tilt={crunch_tilt}, tape_tilt={tape_tilt})"
        );

        // Compressor engages strongly on loud bursts in all modes.
        for &mode in &[WarmthMode::Tape, WarmthMode::Tube, WarmthMode::Crunch] {
            w.reset();
            for i in 0..2400 {
                let s = 0.85 * (TAU * 1000.0 * i as f32 / sr).sin();
                w.process([s, s], 1.0, 1.0, mode);
            }
            let gr_db = w.comp.state_values()[1];
            assert!(
                gr_db > 1.5,
                "{mode:?}: expected compressor gain reduction > 1.5 dB, got {gr_db}"
            );
        }
    }

    #[test]
    fn warmth_zero_subnormals_after_two_seconds_silence() {
        let sr = 48_000.0;
        let mut w = Warmth::new();
        w.prepare(sr);

        for &mode in &[WarmthMode::Tape, WarmthMode::Tube, WarmthMode::Crunch] {
            w.reset();
            for i in 0..4800 {
                let s = 0.6 * (TAU * 1000.0 * i as f32 / sr).sin();
                w.process([s, s], 1.0, 1.0, mode);
            }
            let mut last = [0.0_f32; 2];
            for _ in 0..(2.0 * sr) as usize {
                last = w.process([0.0, 0.0], 1.0, 1.0, mode);
            }
            assert!(last[0].abs() <= 1e-6 && last[1].abs() <= 1e-6);
            for v in w.state_values() {
                assert!(!v.is_subnormal(), "{mode:?}: subnormal state {v:e}");
            }
        }
    }
}
