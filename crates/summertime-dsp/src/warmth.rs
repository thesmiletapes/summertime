//! Warmth module: pre-emphasis EQ, 2x polyphase IIR oversampled saturation,
//! DC blocker, mode-tuned analog compression, post-LPF, and RMS auto-gain.

use core::f32::consts::PI;

use crate::denormal::{fast_tanh, fast_tanh_4, flush_subnormal, sanitize_audio};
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
    bias_tanh: f32,
    asym: f32,
    sat_gain: f32,
    sat_blend: f32,
    thresh_db: f32,
    ratio: f32,
    knee_db: f32,
    attack_ms: f32,
    release_ms: f32,
    makeup_db: f32,
    has_post_lpf: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct AllpassChain {
    z: [f32; 2],
}

impl AllpassChain {
    #[inline(always)]
    fn process<const FLUSH: bool>(&mut self, mut x: f32, coeffs: [f32; 2]) -> f32 {
        for (state, coeff) in self.z.iter_mut().zip(coeffs) {
            let y = coeff * x + *state;
            let next = x - coeff * y;
            *state = if FLUSH { flush_subnormal(next) } else { next };
            x = y;
        }
        x
    }

    fn flush_states(&mut self) {
        self.z[0] = flush_subnormal(self.z[0]);
        self.z[1] = flush_subnormal(self.z[1]);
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
    fn dc_block<const FLUSH: bool>(&mut self, x: f32, r: f32) -> f32 {
        let next = x - self.dc_x1 + r * self.dc_y1;
        let y = if FLUSH { flush_subnormal(next) } else { next };
        self.dc_x1 = x;
        self.dc_y1 = y;
        y
    }

    fn flush_states(&mut self) {
        self.up_a0.flush_states();
        self.up_a1.flush_states();
        self.dn_a0.flush_states();
        self.dn_a1.flush_states();
        self.dc_x1 = flush_subnormal(self.dc_x1);
        self.dc_y1 = flush_subnormal(self.dc_y1);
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
    target: f32,
    coeff: f32,
    decim_counter: u8,
}

impl RmsAutoGain {
    fn new() -> Self {
        let mut s = Self {
            in_sq: 0.0,
            wet_sq: 0.0,
            gain: 1.0,
            target: 1.0,
            coeff: 0.001,
            decim_counter: 0,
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
        self.target = 1.0;
        self.decim_counter = 0;
    }

    #[inline(always)]
    fn process<const FLUSH: bool>(&mut self, input: [f32; 2], wet: [f32; 2]) -> [f32; 2] {
        let in_p = 0.5 * (input[0] * input[0] + input[1] * input[1]);
        let wet_p = 0.5 * (wet[0] * wet[0] + wet[1] * wet[1]);
        let next_in = self.in_sq + self.coeff * (in_p - self.in_sq);
        let next_wet = self.wet_sq + self.coeff * (wet_p - self.wet_sq);
        if FLUSH {
            self.in_sq = flush_subnormal(next_in);
            self.wet_sq = flush_subnormal(next_wet);
        } else {
            self.in_sq = next_in;
            self.wet_sq = next_wet;
        }

        if self.decim_counter == 0 {
            self.target = if self.in_sq > 1e-8 && self.wet_sq > 1e-8 {
                (self.in_sq / self.wet_sq).sqrt().clamp(0.6, 1.8)
            } else {
                1.0
            };
        }
        self.decim_counter = (self.decim_counter + 1) & 7;
        self.gain += self.coeff * (self.target - self.gain);
        [wet[0] * self.gain, wet[1] * self.gain]
    }

    fn flush_states(&mut self) {
        self.in_sq = flush_subnormal(self.in_sq);
        self.wet_sq = flush_subnormal(self.wet_sq);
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
    cached_warmth: f32,
    cached_mode: WarmthMode,
    cache_valid: bool,
    cached_profile: ModeProfile,
    cached_pre_coeffs: SvfCoeffs,
    cached_post_coeffs: SvfCoeffs,
}

impl Warmth {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Warmth` processor.
    pub fn new() -> Self {
        let sr = 48_000.0;
        Self {
            sample_rate: sr,
            channels: [WarmthChannel::default(); 2],
            pre_eq: TptSvf::default(),
            post_lpf: TptSvf::default(),
            comp: SoftKneeCompressor::new(),
            auto_gain: RmsAutoGain::new(),
            dc_r: 0.999,
            was_active: false,
            cached_warmth: -1.0,
            cached_mode: WarmthMode::Tape,
            cache_valid: false,
            cached_profile: Self::mode_profile(WarmthMode::Tape, 0.0),
            cached_pre_coeffs: SvfCoeffs::bell(80.0, 0.85, 0.0, sr),
            cached_post_coeffs: SvfCoeffs::lowpass(17_500.0, 0.65, sr),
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
        self.cache_valid = false;
        self.cached_warmth = -1.0;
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
        let w = sanitize_audio(warmth).clamp(0.0, 1.0);
        let mix = sanitize_audio(warmth_mix).clamp(0.0, 1.0);
        if !self.prepare_active(w, mix, mode) {
            return input;
        }
        self.process_frame(input, mix)
    }

    #[inline(never)]
    pub(crate) fn process_block(
        &mut self,
        frames: &mut [[f32; 2]],
        warmth: f32,
        warmth_mix: f32,
        mode: WarmthMode,
    ) {
        let w = sanitize_audio(warmth).clamp(0.0, 1.0);
        let mix = sanitize_audio(warmth_mix).clamp(0.0, 1.0);
        if !self.prepare_active(w, mix, mode) {
            return;
        }
        let p = self.cached_profile;
        self.comp.set_params(
            p.thresh_db,
            p.ratio,
            p.knee_db,
            p.attack_ms,
            p.release_ms,
            p.makeup_db,
        );

        let mut clean_buf = [[0.0_f32; 2]; 64];
        let mut offset = 0;
        while offset < frames.len() {
            let n = (frames.len() - offset).min(64);
            let chunk = &mut frames[offset..offset + n];

            // Stage 1: pre-EQ (input already sanitized in process_settled)
            let pre_coeffs = self.cached_pre_coeffs;
            for (i, frame) in chunk.iter_mut().enumerate() {
                let clean = *frame;
                clean_buf[i] = clean;
                *frame = self.pre_eq.process_no_flush(clean, pre_coeffs);
            }

            // Stage 2: 2x polyphase IIR + vectorized 4-lane waveshaper + DC blocker
            let dc_r = self.dc_r;
            for frame in chunk.iter_mut() {
                *frame = Self::process_stereo_2x::<false>(&mut self.channels, *frame, &p, dc_r);
            }

            // Stage 3: soft-knee compressor + RMS auto-gain
            for (i, frame) in chunk.iter_mut().enumerate() {
                let comp_out = self.comp.process_cached::<false>(*frame);
                *frame = self.auto_gain.process::<false>(clean_buf[i], comp_out);
            }

            // Stage 4: optional post-LPF + dry/wet mix
            if p.has_post_lpf {
                let post_coeffs = self.cached_post_coeffs;
                for (i, frame) in chunk.iter_mut().enumerate() {
                    let shaped = self.post_lpf.process_no_flush(*frame, post_coeffs);
                    let clean = clean_buf[i];
                    *frame = [
                        clean[0] + mix * (shaped[0] - clean[0]),
                        clean[1] + mix * (shaped[1] - clean[1]),
                    ];
                }
            } else {
                for (i, frame) in chunk.iter_mut().enumerate() {
                    let clean = clean_buf[i];
                    *frame = [
                        clean[0] + mix * (frame[0] - clean[0]),
                        clean[1] + mix * (frame[1] - clean[1]),
                    ];
                }
            }

            offset += n;
        }

        self.pre_eq.flush_states();
        self.channels[0].flush_states();
        self.channels[1].flush_states();
        self.comp.flush_states();
        self.auto_gain.flush_states();
        self.post_lpf.flush_states();
    }

    #[inline(always)]
    fn prepare_active(&mut self, w: f32, mix: f32, mode: WarmthMode) -> bool {
        if w <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return false;
        }
        if self.was_active && self.cached_mode == WarmthMode::Tube && mode != WarmthMode::Tube {
            self.post_lpf.reset();
        }
        self.was_active = true;

        if !self.cache_valid || (w - self.cached_warmth).abs() > 1e-4 || mode != self.cached_mode {
            self.update_cached_params(mode, w);
        }
        true
    }

    #[inline(always)]
    fn process_frame(&mut self, input: [f32; 2], mix: f32) -> [f32; 2] {
        let profile = self.cached_profile;
        self.comp.set_params(
            profile.thresh_db,
            profile.ratio,
            profile.knee_db,
            profile.attack_ms,
            profile.release_ms,
            profile.makeup_db,
        );
        self.process_frame_cached_comp(input, mix)
    }

    #[inline(always)]
    fn process_frame_cached_comp(&mut self, input: [f32; 2], mix: f32) -> [f32; 2] {
        let clean_in = [sanitize_audio(input[0]), sanitize_audio(input[1])];
        let profile = self.cached_profile;
        let pre = self.pre_eq.process(clean_in, self.cached_pre_coeffs);
        let sat = Self::process_stereo_2x::<true>(&mut self.channels, pre, &profile, self.dc_r);
        let comp_out = self.comp.process_cached::<true>(sat);
        let leveled = self.auto_gain.process::<true>(clean_in, comp_out);
        let shaped = if profile.has_post_lpf {
            self.post_lpf.process(leveled, self.cached_post_coeffs)
        } else {
            leveled
        };

        [
            clean_in[0] + mix * (shaped[0] - clean_in[0]),
            clean_in[1] + mix * (shaped[1] - clean_in[1]),
        ]
    }

    #[cold]
    fn update_cached_params(&mut self, mode: WarmthMode, w: f32) {
        self.cached_profile = Self::mode_profile(mode, w);
        self.cached_pre_coeffs = Self::pre_eq_coeffs(mode, w, self.sample_rate);
        if let Some(cutoff) = Self::post_lpf_hz(mode, w) {
            self.cached_post_coeffs = SvfCoeffs::lowpass(cutoff, 0.65, self.sample_rate);
        }
        self.cached_warmth = w;
        self.cached_mode = mode;
        self.cache_valid = true;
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
    fn post_lpf_hz(mode: WarmthMode, w: f32) -> Option<f32> {
        match mode {
            WarmthMode::Tape => Some(17_500.0 - 2_500.0 * w),
            WarmthMode::Tube => None,
            WarmthMode::Crunch => Some(16_500.0 - 2_500.0 * w),
        }
    }

    #[inline]
    fn mode_profile(mode: WarmthMode, w: f32) -> ModeProfile {
        match mode {
            WarmthMode::Tape => {
                let drive = 1.0 + 1.6 * w.powf(1.15);
                let bias = 0.22 * w;
                ModeProfile {
                    drive,
                    bias,
                    bias_tanh: fast_tanh(bias),
                    asym: 0.0,
                    sat_gain: 1.0 / (1.0 + 0.56 * (drive - 1.0)),
                    sat_blend: 0.85 * (w / 0.05).min(1.0),
                    thresh_db: -11.0 - 4.0 * w,
                    ratio: 1.0 + 1.2 * w,
                    knee_db: 8.0,
                    attack_ms: 20.0,
                    release_ms: 140.0,
                    makeup_db: 2.2 * w,
                    has_post_lpf: true,
                }
            }
            WarmthMode::Tube => {
                let drive = 1.0 + 1.8 * w.powf(1.1);
                let bias = 0.14 * w;
                ModeProfile {
                    drive,
                    bias,
                    bias_tanh: fast_tanh(bias),
                    asym: 0.26 * w,
                    sat_gain: 1.0 / (1.0 + 0.52 * (drive - 1.0)),
                    sat_blend: 0.88 * (w / 0.05).min(1.0),
                    thresh_db: -11.5 - 4.5 * w,
                    ratio: 1.0 + 1.4 * w,
                    knee_db: 12.0,
                    attack_ms: 25.0,
                    release_ms: 180.0,
                    makeup_db: 2.4 * w,
                    has_post_lpf: false,
                }
            }
            WarmthMode::Crunch => {
                let drive = 1.0 + 2.8 * w.powf(1.1);
                let bias = 0.28 * w;
                ModeProfile {
                    drive,
                    bias,
                    bias_tanh: fast_tanh(bias),
                    asym: 0.18 * w,
                    sat_gain: 1.0 / (1.0 + 0.65 * (drive - 1.0)),
                    sat_blend: 0.92 * (w / 0.05).min(1.0),
                    thresh_db: -12.0 - 5.5 * w,
                    ratio: 1.0 + 2.4 * w,
                    knee_db: 6.0,
                    attack_ms: 3.5,
                    release_ms: 85.0,
                    makeup_db: 2.8 * w,
                    has_post_lpf: true,
                }
            }
        }
    }

    #[inline(always)]
    fn process_stereo_2x<const FLUSH: bool>(
        channels: &mut [WarmthChannel; 2],
        pre: [f32; 2],
        p: &ModeProfile,
        dc_r: f32,
    ) -> [f32; 2] {
        let u0_l = channels[0].up_a0.process::<FLUSH>(pre[0], A0_COEFFS);
        let u1_l = channels[0].up_a1.process::<FLUSH>(pre[0], A1_COEFFS);
        let u0_r = channels[1].up_a0.process::<FLUSH>(pre[1], A0_COEFFS);
        let u1_r = channels[1].up_a1.process::<FLUSH>(pre[1], A1_COEFFS);

        let shaped = Self::shape_4([u0_l, u1_l, u0_r, u1_r], p);

        let d0_l = channels[0].dc_block::<FLUSH>(shaped[0], dc_r);
        let d1_l = channels[0].dc_block::<FLUSH>(shaped[1], dc_r);
        let d0_r = channels[1].dc_block::<FLUSH>(shaped[2], dc_r);
        let d1_r = channels[1].dc_block::<FLUSH>(shaped[3], dc_r);

        [
            0.5 * (channels[0].dn_a0.process::<FLUSH>(d1_l, A0_COEFFS)
                + channels[0].dn_a1.process::<FLUSH>(d0_l, A1_COEFFS)),
            0.5 * (channels[1].dn_a0.process::<FLUSH>(d1_r, A0_COEFFS)
                + channels[1].dn_a1.process::<FLUSH>(d0_r, A1_COEFFS)),
        ]
    }

    #[inline(always)]
    fn shape_4(x: [f32; 4], p: &ModeProfile) -> [f32; 4] {
        let d = [
            p.drive * x[0],
            p.drive * x[1],
            p.drive * x[2],
            p.drive * x[3],
        ];
        let curved = if p.asym > 0.0 {
            [
                d[0] - p.asym * (d[0] * d[0]) / (1.0 + 0.5 * d[0].abs()),
                d[1] - p.asym * (d[1] * d[1]) / (1.0 + 0.5 * d[1].abs()),
                d[2] - p.asym * (d[2] * d[2]) / (1.0 + 0.5 * d[2].abs()),
                d[3] - p.asym * (d[3] * d[3]) / (1.0 + 0.5 * d[3].abs()),
            ]
        } else {
            d
        };
        let t = fast_tanh_4([
            curved[0] + p.bias,
            curved[1] + p.bias,
            curved[2] + p.bias,
            curved[3] + p.bias,
        ]);
        let sat0 = (t[0] - p.bias_tanh) * p.sat_gain;
        let sat1 = (t[1] - p.bias_tanh) * p.sat_gain;
        let sat2 = (t[2] - p.bias_tanh) * p.sat_gain;
        let sat3 = (t[3] - p.bias_tanh) * p.sat_gain;
        [
            x[0] + p.sat_blend * (sat0 - x[0]),
            x[1] + p.sat_blend * (sat1 - x[1]),
            x[2] + p.sat_blend * (sat2 - x[2]),
            x[3] + p.sat_blend * (sat3 - x[3]),
        ]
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

    #[test]
    fn warmth_mode_switch_preserves_state_without_zero_reset_click() {
        let sr = 48_000.0;
        let mut w = Warmth::new();
        w.prepare(sr);

        let sample_at = |i: usize| -> [f32; 2] {
            let s = 0.55 * (TAU * 220.0 * i as f32 / sr).sin();
            [s, -s]
        };

        let mut idx = 0_usize;
        let mut prev_out = [0.0_f32; 2];
        for (stage, &mode) in [
            WarmthMode::Tape,
            WarmthMode::Tube,
            WarmthMode::Crunch,
            WarmthMode::Tape,
        ]
        .iter()
        .enumerate()
        {
            if stage > 0 {
                // Advance until signal is near peak so any zero-reset causes a large drop.
                while sample_at(idx)[0].abs() < 0.45 {
                    prev_out = w.process(sample_at(idx), 0.85, 1.0, prev_mode(stage));
                    idx += 1;
                }
                let out = w.process(sample_at(idx), 0.85, 1.0, mode);
                assert!(out[0].is_finite() && out[1].is_finite());
                assert!(!out[0].is_subnormal() && !out[1].is_subnormal());
                let jump = (out[0] - prev_out[0])
                    .abs()
                    .max((out[1] - prev_out[1]).abs());
                let max_jump = if mode == WarmthMode::Crunch {
                    0.30
                } else {
                    0.12
                };
                assert!(
                    jump < max_jump,
                    "stage {stage} ({mode:?}): click jump {jump} (prev={prev_out:?}, out={out:?})"
                );
                assert_eq!(
                    out[0].signum(),
                    prev_out[0].signum(),
                    "stage {stage} ({mode:?}): unexpected polarity flip"
                );
                let states = w.state_values();
                assert!(
                    states[28] > 0.05 && states[30] > 0.05,
                    "stage {stage} ({mode:?}): comp/rms state reset unexpectedly: {:?}",
                    &states[28..33]
                );
                prev_out = out;
                idx += 1;
            }

            for _ in 0..1200 {
                prev_out = w.process(sample_at(idx), 0.85, 1.0, mode);
                assert!(prev_out[0].is_finite() && prev_out[1].is_finite());
                idx += 1;
            }
        }

        // Verify process_block across mode transitions and subsequent silence decay.
        let mut block = [[0.0_f32; 2]; 128];
        for &mode in &[WarmthMode::Tube, WarmthMode::Crunch, WarmthMode::Tape] {
            for frame in &mut block {
                *frame = sample_at(idx);
                idx += 1;
            }
            w.process_block(&mut block, 0.85, 1.0, mode);
            let jump = (block[0][0] - prev_out[0])
                .abs()
                .max((block[0][1] - prev_out[1]).abs());
            let max_jump = if mode == WarmthMode::Crunch {
                0.42
            } else {
                0.12
            };
            assert!(jump < max_jump, "block switch to {mode:?}: jump {jump}");
            for frame in &block {
                assert!(frame[0].is_finite() && frame[1].is_finite());
                assert!(!frame[0].is_subnormal() && !frame[1].is_subnormal());
            }
            prev_out = block[block.len() - 1];
        }

        for _ in 0..(2.0 * sr) as usize {
            w.process([0.0, 0.0], 0.85, 1.0, WarmthMode::Tape);
        }
        for v in w.state_values() {
            assert!(!v.is_subnormal(), "subnormal state after switch: {v:e}");
        }
    }

    fn prev_mode(stage: usize) -> WarmthMode {
        match stage {
            1 => WarmthMode::Tape,
            2 => WarmthMode::Tube,
            _ => WarmthMode::Crunch,
        }
    }
}
