//! Dust module: vintage sampler crunch (mu-law companding, smooth sample-rate
//! reduction, optical/limiting dynamics, and resonant analog coloring filters).

use crate::denormal::{fast_exp2_nonneg, fast_log2, fast_tanh, flush_subnormal, sanitize_audio};
use crate::dynamics::SoftKneeCompressor;
use crate::svf::{SvfCoeffs, TptSvf};

/// Character mode for the `Dust` vintage sampler and texture processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DustMode {
    /// 12-bit sampler (`MPC60` / `SP-1200`): mu-law companding with gated TPDF dither,
    /// smooth SRR (`44.1 -> ~11-26 kHz`), warm resonant post-LPF, and light transient glue.
    #[default]
    Mpc,
    /// Analog vinyl dust without harsh SRR: optical peak compression, gentle
    /// micro-saturation, and warm coloring bandpass/LPF.
    Vinyl,
    /// Deeper lo-fi crunch: deeper mu-law, SRR down to ~7.5 kHz, resonant analog LPF,
    /// peak saturation, and soft limiting compression.
    Lofi,
}

#[inline(always)]
fn xorshift32_tpdf(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    let a = ((x >> 20) & 0xFFF) as i32;
    let b = ((x >> 8) & 0xFFF) as i32;
    (a - b) as f32 * (0.45 / 4095.0)
}

#[derive(Debug, Clone, Copy)]
struct DustCached {
    pre_coeffs: SvfCoeffs,
    post_coeffs: SvfCoeffs,
    srr_rate_ratio: f32,
    inv_srr_rate_ratio: f32,
    mu: f32,
    inv_mu: f32,
    log2_1p_mu: f32,
    inv_log2_1p_mu: f32,
    levels: f32,
    inv_levels: f32,
    sat_drive: f32,
    sat_bias: f32,
    sat_bias_tanh: f32,
    sat_norm: f32,
    comp_thresh: f32,
    comp_ratio: f32,
    comp_knee: f32,
    comp_attack: f32,
    comp_release: f32,
    comp_makeup: f32,
    fade_base: f32,
}

/// Multi-mode vintage sampler crunch, optical/limiting dynamics, and warm filter module.
#[derive(Debug, Clone)]
pub struct Dust {
    sample_rate: f32,
    srr_phase: f32,
    held: [f32; 2],
    prev_held: [f32; 2],
    color_filter: TptSvf,
    post_lpf: TptSvf,
    comp: SoftKneeCompressor,
    rng: u32,
    was_active: bool,
    cache_valid: bool,
    cached_dust: f32,
    cached_mode: DustMode,
    cached: DustCached,
}

impl Dust {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Dust` processor.
    pub fn new() -> Self {
        let sr = 48_000.0;
        Self {
            sample_rate: sr,
            srr_phase: 0.0,
            held: [0.0, 0.0],
            prev_held: [0.0, 0.0],
            color_filter: TptSvf::default(),
            post_lpf: TptSvf::default(),
            comp: SoftKneeCompressor::new(),
            rng: 0x9E37_79B9,
            was_active: false,
            cache_valid: false,
            cached_dust: -1.0,
            cached_mode: DustMode::Mpc,
            cached: Self::compute_cached(DustMode::Mpc, 0.0, sr),
        }
    }

    /// Configures the processor for a new host sample rate.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        self.sample_rate = sr;
        self.comp.prepare(sr);
        self.reset();
    }

    /// Clears internal sample-and-hold, filter, and compressor state.
    pub fn reset(&mut self) {
        self.srr_phase = 0.0;
        self.held = [0.0, 0.0];
        self.prev_held = [0.0, 0.0];
        self.color_filter.reset();
        self.post_lpf.reset();
        self.comp.reset();
        self.rng = 0x9E37_79B9;
        self.was_active = false;
        self.cache_valid = false;
        self.cached_dust = -1.0;
    }

    /// Processes a stereo frame; bypasses cleanly when `dust <= 0.001 || dust_mix <= 0.001`.
    #[inline]
    pub fn process(
        &mut self,
        input: [f32; 2],
        dust: f32,
        dust_mix: f32,
        mode: DustMode,
    ) -> [f32; 2] {
        let d = sanitize_audio(dust).clamp(0.0, 1.0);
        let mix = sanitize_audio(dust_mix).clamp(0.0, 1.0);
        if !self.prepare_active(d, mix, mode) {
            return input;
        }

        let clean_in = [sanitize_audio(input[0]), sanitize_audio(input[1])];
        let c = self.cached;
        let wet = match mode {
            DustMode::Mpc => self.process_mpc(clean_in, &c),
            DustMode::Vinyl => self.process_vinyl(clean_in, &c),
            DustMode::Lofi => self.process_lofi(clean_in, &c),
        };

        let fade = c.fade_base * mix;
        [
            clean_in[0] + fade * (wet[0] - clean_in[0]),
            clean_in[1] + fade * (wet[1] - clean_in[1]),
        ]
    }

    #[inline(never)]
    pub(crate) fn process_block(
        &mut self,
        frames: &mut [[f32; 2]],
        dust: f32,
        dust_mix: f32,
        mode: DustMode,
    ) {
        let d = sanitize_audio(dust).clamp(0.0, 1.0);
        let mix = sanitize_audio(dust_mix).clamp(0.0, 1.0);
        if !self.prepare_active(d, mix, mode) {
            return;
        }

        let c = self.cached;
        self.comp.set_params(
            c.comp_thresh,
            c.comp_ratio,
            c.comp_knee,
            c.comp_attack,
            c.comp_release,
            c.comp_makeup,
        );
        let fade = c.fade_base * mix;
        match mode {
            DustMode::Mpc => self.process_mpc_block(frames, &c, fade),
            DustMode::Vinyl => {
                for frame in frames.iter_mut() {
                    let clean_in = *frame;
                    let wet = self.process_vinyl_cached::<false>(clean_in, &c);
                    *frame = [
                        clean_in[0] + fade * (wet[0] - clean_in[0]),
                        clean_in[1] + fade * (wet[1] - clean_in[1]),
                    ];
                }
                self.comp.flush_states();
                self.color_filter.flush_states();
                self.post_lpf.flush_states();
            }
            DustMode::Lofi => self.process_lofi_block(frames, &c, fade),
        }
    }

    #[inline(always)]
    fn process_mpc_block(&mut self, frames: &mut [[f32; 2]], c: &DustCached, fade: f32) {
        let mut clean_buf = [[0.0_f32; 2]; 64];
        let mut offset = 0;
        while offset < frames.len() {
            let n = (frames.len() - offset).min(64);
            let chunk = &mut frames[offset..offset + n];

            for (i, frame) in chunk.iter_mut().enumerate() {
                let clean = *frame;
                clean_buf[i] = clean;
                let pre = self.color_filter.process_no_flush(clean, c.pre_coeffs);
                let q = self.sample_rate_reduce_quantize::<false>(pre, c);
                *frame = self.post_lpf.process_no_flush(q, c.post_coeffs);
            }

            for (i, frame) in chunk.iter_mut().enumerate() {
                let wet = self.comp.process_cached::<false>(*frame);
                let clean = clean_buf[i];
                *frame = [
                    clean[0] + fade * (wet[0] - clean[0]),
                    clean[1] + fade * (wet[1] - clean[1]),
                ];
            }

            offset += n;
        }
        self.held = [flush_subnormal(self.held[0]), flush_subnormal(self.held[1])];
        self.prev_held = [
            flush_subnormal(self.prev_held[0]),
            flush_subnormal(self.prev_held[1]),
        ];
        self.color_filter.flush_states();
        self.post_lpf.flush_states();
        self.comp.flush_states();
    }

    #[inline(always)]
    fn process_lofi_block(&mut self, frames: &mut [[f32; 2]], c: &DustCached, fade: f32) {
        let mut clean_buf = [[0.0_f32; 2]; 64];
        let mut offset = 0;
        while offset < frames.len() {
            let n = (frames.len() - offset).min(64);
            let chunk = &mut frames[offset..offset + n];

            for (i, frame) in chunk.iter_mut().enumerate() {
                let clean = *frame;
                clean_buf[i] = clean;
                let pre = self.color_filter.process_no_flush(clean, c.pre_coeffs);
                let q = self.sample_rate_reduce_quantize::<false>(pre, c);
                let sat = [
                    fast_tanh(c.sat_drive * q[0]) * c.sat_norm,
                    fast_tanh(c.sat_drive * q[1]) * c.sat_norm,
                ];
                *frame = self.post_lpf.process_no_flush(sat, c.post_coeffs);
            }

            for (i, frame) in chunk.iter_mut().enumerate() {
                let wet = self.comp.process_cached::<false>(*frame);
                let clean = clean_buf[i];
                *frame = [
                    clean[0] + fade * (wet[0] - clean[0]),
                    clean[1] + fade * (wet[1] - clean[1]),
                ];
            }

            offset += n;
        }
        self.held = [flush_subnormal(self.held[0]), flush_subnormal(self.held[1])];
        self.prev_held = [
            flush_subnormal(self.prev_held[0]),
            flush_subnormal(self.prev_held[1]),
        ];
        self.color_filter.flush_states();
        self.post_lpf.flush_states();
        self.comp.flush_states();
    }

    #[inline(always)]
    fn prepare_active(&mut self, d: f32, mix: f32, mode: DustMode) -> bool {
        if d <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return false;
        }
        if self.was_active && self.cached_mode == DustMode::Vinyl && mode != DustMode::Vinyl {
            self.srr_phase = 1.0;
            self.held = [0.0, 0.0];
            self.prev_held = [0.0, 0.0];
        }
        self.was_active = true;

        if !self.cache_valid || (d - self.cached_dust).abs() > 1e-4 || mode != self.cached_mode {
            self.cached = Self::compute_cached(mode, d, self.sample_rate);
            self.cached_dust = d;
            self.cached_mode = mode;
            self.cache_valid = true;
        }
        true
    }

    #[cold]
    fn compute_cached(mode: DustMode, d: f32, sr: f32) -> DustCached {
        let ref_sr = sr.min(44_100.0);
        let fade_base = (d / 0.08).min(1.0);
        match mode {
            DustMode::Mpc => {
                let srr_curve = d.powf(0.85);
                let virtual_sr = (ref_sr * (11_000.0 / ref_sr).powf(srr_curve)).min(sr);
                let srr_rate_ratio = (virtual_sr / sr).clamp(0.05, 1.0);
                let bits = 18.0 - 6.0 * d.powf(0.75);
                let mu = 120.0 + 135.0 * d;
                let log2_1p_mu = (1.0 + mu).log2();
                let levels = 2.0_f32.powf(bits - 1.0);
                DustCached {
                    pre_coeffs: SvfCoeffs::lowpass(17_000.0 - 9_500.0 * d, 0.707, sr),
                    post_coeffs: SvfCoeffs::lowpass(16_000.0 - 9_500.0 * d, 0.75 + 0.35 * d, sr),
                    srr_rate_ratio,
                    inv_srr_rate_ratio: 1.0 / srr_rate_ratio,
                    mu,
                    inv_mu: 1.0 / mu,
                    log2_1p_mu,
                    inv_log2_1p_mu: 1.0 / log2_1p_mu,
                    levels,
                    inv_levels: 1.0 / levels,
                    sat_drive: 1.0,
                    sat_bias: 0.0,
                    sat_bias_tanh: 0.0,
                    sat_norm: 1.0,
                    comp_thresh: -14.0 - 4.0 * d,
                    comp_ratio: 1.0 + 1.3 * d,
                    comp_knee: 8.0,
                    comp_attack: 12.0,
                    comp_release: 90.0,
                    comp_makeup: 0.8 * d,
                    fade_base,
                }
            }
            DustMode::Vinyl => {
                let drive = 1.0 + 0.9 * d;
                let bias = 0.08 * d;
                DustCached {
                    pre_coeffs: SvfCoeffs::highpass(35.0 + 55.0 * d, 0.65, sr),
                    post_coeffs: SvfCoeffs::lowpass(14_000.0 - 7_500.0 * d, 0.75 + 0.25 * d, sr),
                    srr_rate_ratio: 1.0,
                    inv_srr_rate_ratio: 1.0,
                    mu: 255.0,
                    inv_mu: 1.0 / 255.0,
                    log2_1p_mu: 8.0,
                    inv_log2_1p_mu: 0.125,
                    levels: 2048.0,
                    inv_levels: 1.0 / 2048.0,
                    sat_drive: drive,
                    sat_bias: bias,
                    sat_bias_tanh: fast_tanh(bias),
                    sat_norm: 1.0 / (1.0 + 0.35 * (drive - 1.0)),
                    comp_thresh: -14.0 - 7.0 * d,
                    comp_ratio: 1.0 + 2.2 * d,
                    comp_knee: 10.0,
                    comp_attack: 10.0,
                    comp_release: 160.0,
                    comp_makeup: 1.4 * d,
                    fade_base,
                }
            }
            DustMode::Lofi => {
                let srr_curve = d.powf(0.85);
                let virtual_sr = (ref_sr * (7_500.0 / ref_sr).powf(srr_curve)).min(sr);
                let srr_rate_ratio = (virtual_sr / sr).clamp(0.05, 1.0);
                let bits = 16.0 - 7.0 * d.powf(0.75);
                let mu = 255.0_f32;
                let log2_1p_mu = 8.0_f32; // log2(256) == 8.0 exact
                let levels = 2.0_f32.powf(bits - 1.0);
                let drive = 1.0 + 1.8 * d;
                DustCached {
                    pre_coeffs: SvfCoeffs::lowpass(12_500.0 - 8_000.0 * d, 0.707, sr),
                    post_coeffs: SvfCoeffs::lowpass(12_000.0 - 7_500.0 * d, 0.85 + 0.60 * d, sr),
                    srr_rate_ratio,
                    inv_srr_rate_ratio: 1.0 / srr_rate_ratio,
                    mu,
                    inv_mu: 1.0 / mu,
                    log2_1p_mu,
                    inv_log2_1p_mu: 0.125,
                    levels,
                    inv_levels: 1.0 / levels,
                    sat_drive: drive,
                    sat_bias: 0.0,
                    sat_bias_tanh: 0.0,
                    sat_norm: 1.0 / (1.0 + 0.45 * (drive - 1.0)),
                    comp_thresh: -12.0 - 7.0 * d,
                    comp_ratio: 1.0 + 5.0 * d,
                    comp_knee: 4.0,
                    comp_attack: 2.0,
                    comp_release: 65.0,
                    comp_makeup: 1.2 * d,
                    fade_base,
                }
            }
        }
    }

    #[inline(always)]
    fn process_mpc(&mut self, input: [f32; 2], c: &DustCached) -> [f32; 2] {
        self.comp.set_params(
            c.comp_thresh,
            c.comp_ratio,
            c.comp_knee,
            c.comp_attack,
            c.comp_release,
            c.comp_makeup,
        );
        self.process_mpc_cached(input, c)
    }

    #[inline(always)]
    fn process_mpc_cached(&mut self, input: [f32; 2], c: &DustCached) -> [f32; 2] {
        // Gentle ADC anti-aliasing pre-LPF avoids harsh digital foldback before SRR.
        let pre = self.color_filter.process(input, c.pre_coeffs);

        // Smooth SRR down to ~11 kHz at full amount (~26 kHz around mid-settings) + mu-law companding.
        let q = self.sample_rate_reduce_quantize::<true>(pre, c);

        // Warm resonant post-LPF + light transient glue.
        let filtered = self.post_lpf.process(q, c.post_coeffs);
        self.comp.process_cached::<true>(filtered)
    }

    #[inline(always)]
    fn process_vinyl(&mut self, input: [f32; 2], c: &DustCached) -> [f32; 2] {
        self.comp.set_params(
            c.comp_thresh,
            c.comp_ratio,
            c.comp_knee,
            c.comp_attack,
            c.comp_release,
            c.comp_makeup,
        );
        self.process_vinyl_cached::<true>(input, c)
    }

    #[inline(always)]
    fn process_vinyl_cached<const FLUSH: bool>(
        &mut self,
        input: [f32; 2],
        c: &DustCached,
    ) -> [f32; 2] {
        // No harsh SRR: optical peak compression -> micro-saturation -> warm bandpass/LPF.
        let comp_out = self.comp.process_cached::<FLUSH>(input);

        let sat = [
            (fast_tanh(c.sat_drive * comp_out[0] + c.sat_bias) - c.sat_bias_tanh) * c.sat_norm,
            (fast_tanh(c.sat_drive * comp_out[1] + c.sat_bias) - c.sat_bias_tanh) * c.sat_norm,
        ];

        let band = if FLUSH {
            self.color_filter.process(sat, c.pre_coeffs)
        } else {
            self.color_filter.process_no_flush(sat, c.pre_coeffs)
        };
        if FLUSH {
            self.post_lpf.process(band, c.post_coeffs)
        } else {
            self.post_lpf.process_no_flush(band, c.post_coeffs)
        }
    }

    #[inline(always)]
    fn process_lofi(&mut self, input: [f32; 2], c: &DustCached) -> [f32; 2] {
        self.comp.set_params(
            c.comp_thresh,
            c.comp_ratio,
            c.comp_knee,
            c.comp_attack,
            c.comp_release,
            c.comp_makeup,
        );
        self.process_lofi_cached(input, c)
    }

    #[inline(always)]
    fn process_lofi_cached(&mut self, input: [f32; 2], c: &DustCached) -> [f32; 2] {
        // Pre-LPF tames ultrasonic aliasing before deeper SRR down to ~7.5 kHz + mu-law companding.
        let pre = self.color_filter.process(input, c.pre_coeffs);
        let q = self.sample_rate_reduce_quantize::<true>(pre, c);

        // Peak saturation -> resonant analog LPF -> soft limiting compression.
        let sat = [
            fast_tanh(c.sat_drive * q[0]) * c.sat_norm,
            fast_tanh(c.sat_drive * q[1]) * c.sat_norm,
        ];

        let filtered = self.post_lpf.process(sat, c.post_coeffs);
        self.comp.process_cached::<true>(filtered)
    }

    #[inline(always)]
    fn sample_rate_reduce_quantize<const FLUSH: bool>(
        &mut self,
        input: [f32; 2],
        c: &DustCached,
    ) -> [f32; 2] {
        self.srr_phase += c.srr_rate_ratio;
        if self.srr_phase >= 1.0 {
            let overshoot = ((self.srr_phase - 1.0) * c.inv_srr_rate_ratio).clamp(0.0, 1.0);
            self.srr_phase -= 1.0;
            self.prev_held = self.held;
            self.held = [
                Self::mu_law_quantize::<FLUSH>(input[0], c, &mut self.rng),
                Self::mu_law_quantize::<FLUSH>(input[1], c, &mut self.rng),
            ];
            [
                self.prev_held[0] + (self.held[0] - self.prev_held[0]) * overshoot,
                self.prev_held[1] + (self.held[1] - self.prev_held[1]) * overshoot,
            ]
        } else {
            self.held
        }
    }

    #[inline(always)]
    fn mu_law_quantize<const FLUSH: bool>(x: f32, c: &DustCached, rng: &mut u32) -> f32 {
        const HEADROOM: f32 = 1.5;
        const INV_HEADROOM: f32 = 1.0 / HEADROOM;
        let norm_x = (x * INV_HEADROOM).clamp(-1.0, 1.0);
        let abs_x = norm_x.abs();
        let compressed = if abs_x == 0.0 {
            0.0
        } else {
            norm_x.signum() * fast_log2(1.0 + c.mu * abs_x) * c.inv_log2_1p_mu
        };

        // Gate dither by signal amplitude so exact silence remains 0.0.
        let gate = (x.abs() * 25.0).min(1.0);
        let tpdf = gate * xorshift32_tpdf(rng);
        let scaled = compressed * c.levels + tpdf;
        let round_bias = if scaled >= 0.0 { 0.5 } else { -0.5 };
        let rounded = ((scaled + round_bias) as i32) as f32;
        let q = (rounded * c.inv_levels).clamp(-1.0, 1.0);

        let expanded = if q == 0.0 {
            0.0
        } else {
            q.signum() * (fast_exp2_nonneg(q.abs() * c.log2_1p_mu) - 1.0) * c.inv_mu
        };
        let out = expanded * HEADROOM;
        if FLUSH {
            flush_subnormal(out)
        } else {
            out
        }
    }

    /// Exposes internal filter and compressor states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 10] {
        let c = self.color_filter.state_values();
        let p = self.post_lpf.state_values();
        let d = self.comp.state_values();
        [c[0], c[1], c[2], c[3], p[0], p[1], p[2], p[3], d[0], d[1]]
    }
}

impl Default for Dust {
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
    fn dust_bypass_when_amount_or_mix_below_threshold() {
        let mut d = Dust::new();
        d.prepare(48_000.0);

        for &mode in &[DustMode::Mpc, DustMode::Vinyl, DustMode::Lofi] {
            let frame = [0.37, -0.52];
            assert_eq!(d.process(frame, 0.001, 1.0, mode), frame);
            assert_eq!(d.process(frame, 0.9, 0.0, mode), frame);
            assert_eq!(d.process(frame, 0.9, 0.001, mode), frame);
        }
    }

    #[test]
    fn dust_mix_blends_proportionally() {
        let mut d = Dust::new();
        d.prepare(48_000.0);

        let frame = [0.6, -0.6];
        let full = d.process(frame, 1.0, 1.0, DustMode::Vinyl);
        d.reset();
        let half = d.process(frame, 1.0, 0.5, DustMode::Vinyl);
        let expected = frame[0] + 0.5 * (full[0] - frame[0]);
        assert!((half[0] - expected).abs() < 1e-5);
    }

    #[test]
    fn dust_all_modes_peak_compression_and_spectral_coloring() {
        let sr = 48_000.0;
        let mut d = Dust::new();
        d.prepare(sr);

        let measure_rms = |d: &mut Dust, mode: DustMode, freq: f32| -> f32 {
            d.reset();
            let len = 4800;
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let s = 0.25 * (TAU * freq * i as f32 / sr).sin();
                out.push(d.process([s, s], 1.0, 1.0, mode)[0]);
            }
            rms(&out[2400..])
        };

        // Spectral coloring: HF (12 kHz) is attenuated relative to 1 kHz in all modes,
        // and Lofi rolls off 12 kHz more aggressively than Mpc.
        let mpc_1k = measure_rms(&mut d, DustMode::Mpc, 1000.0);
        let mpc_12k = measure_rms(&mut d, DustMode::Mpc, 12_000.0);
        let lofi_12k = measure_rms(&mut d, DustMode::Lofi, 12_000.0);
        let vinyl_40 = measure_rms(&mut d, DustMode::Vinyl, 40.0);
        let vinyl_1k = measure_rms(&mut d, DustMode::Vinyl, 1000.0);
        let vinyl_12k = measure_rms(&mut d, DustMode::Vinyl, 12_000.0);

        assert!(mpc_12k < mpc_1k * 0.5, "mpc_12k={mpc_12k}, mpc_1k={mpc_1k}");
        assert!(
            lofi_12k < mpc_12k * 0.8,
            "expected Lofi deeper LPF than Mpc: lofi={lofi_12k}, mpc={mpc_12k}"
        );
        assert!(
            vinyl_40 < vinyl_1k * 0.7 && vinyl_12k < vinyl_1k * 0.55,
            "expected Vinyl bandpass/LPF shape: 40Hz={vinyl_40}, 1k={vinyl_1k}, 12k={vinyl_12k}"
        );

        // Peak compression engages on loud 0.85 amplitude signal in every mode.
        for &mode in &[DustMode::Mpc, DustMode::Vinyl, DustMode::Lofi] {
            d.reset();
            for i in 0..2400 {
                let s = 0.85 * (TAU * 1000.0 * i as f32 / sr).sin();
                d.process([s, s], 1.0, 1.0, mode);
            }
            let gr_db = d.comp.state_values()[1];
            assert!(
                gr_db > 1.5,
                "{mode:?}: expected peak compression GR > 1.5 dB, got {gr_db}"
            );
        }

        // Mpc generates harmonics from mu-law/SRR crunch while Vinyl stays clean of harsh SRR.
        let measure_sine_th = |d: &mut Dust, mode: DustMode| -> (f32, f32) {
            d.reset();
            let len = 4096;
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let s = 0.4 * (TAU * 1000.0 * i as f32 / sr).sin();
                out.push(d.process([s, s], 1.0, 1.0, mode)[0]);
            }
            let steady = &out[1000..3880];
            (dft_mag(steady, 1000.0, sr), dft_mag(steady, 3000.0, sr))
        };
        let (v_h1, v_h3) = measure_sine_th(&mut d, DustMode::Vinyl);
        let (l_h1, l_h3) = measure_sine_th(&mut d, DustMode::Lofi);
        assert!(l_h3 / l_h1 > v_h3 / v_h1);
    }

    #[test]
    fn dust_zero_subnormals_after_two_seconds_silence() {
        let sr = 48_000.0;
        let mut d = Dust::new();
        d.prepare(sr);

        for &mode in &[DustMode::Mpc, DustMode::Vinyl, DustMode::Lofi] {
            d.reset();
            for i in 0..4800 {
                let s = 0.6 * (TAU * 1000.0 * i as f32 / sr).sin();
                d.process([s, s], 1.0, 1.0, mode);
            }
            let mut last = [0.0_f32; 2];
            for _ in 0..(2.0 * sr) as usize {
                last = d.process([0.0, 0.0], 1.0, 1.0, mode);
            }
            assert!(last[0].abs() <= 1e-6 && last[1].abs() <= 1e-6);
            for v in d.state_values() {
                assert!(!v.is_subnormal(), "{mode:?}: subnormal state {v:e}");
            }
        }
    }

    #[test]
    fn dust_mode_switch_preserves_state_without_zero_reset_click() {
        let sr = 48_000.0;
        let mut d = Dust::new();
        d.prepare(sr);

        let sample_at = |i: usize| -> [f32; 2] {
            let s = 0.55 * (TAU * 220.0 * i as f32 / sr).sin();
            [s, -s]
        };

        let modes = [
            DustMode::Mpc,
            DustMode::Vinyl,
            DustMode::Lofi,
            DustMode::Mpc,
        ];
        let mut idx = 0_usize;
        let mut prev_out = [0.0_f32; 2];

        for (stage, &mode) in modes.iter().enumerate() {
            if stage > 0 {
                let old_mode = modes[stage - 1];
                while sample_at(idx)[0].abs() < 0.45 {
                    prev_out = d.process(sample_at(idx), 0.75, 1.0, old_mode);
                    idx += 1;
                }
                let out = d.process(sample_at(idx), 0.75, 1.0, mode);
                assert!(out[0].is_finite() && out[1].is_finite());
                assert!(!out[0].is_subnormal() && !out[1].is_subnormal());
                let jump = (out[0] - prev_out[0])
                    .abs()
                    .max((out[1] - prev_out[1]).abs());
                let max_jump = if mode == DustMode::Lofi { 0.25 } else { 0.18 };
                assert!(
                    jump < max_jump,
                    "stage {stage} ({mode:?}): click jump {jump} (prev={prev_out:?}, out={out:?})"
                );
                assert_eq!(
                    out[0].signum(),
                    prev_out[0].signum(),
                    "stage {stage} ({mode:?}): unexpected polarity flip"
                );
                let states = d.state_values();
                assert!(
                    states[8] > 0.05,
                    "stage {stage} ({mode:?}): compressor state reset unexpectedly: {:?}",
                    &states[8..10]
                );
                prev_out = out;
                idx += 1;
            }

            for _ in 0..1200 {
                prev_out = d.process(sample_at(idx), 0.75, 1.0, mode);
                assert!(prev_out[0].is_finite() && prev_out[1].is_finite());
                idx += 1;
            }
        }

        let mut block = [[0.0_f32; 2]; 128];
        for &mode in &[DustMode::Vinyl, DustMode::Lofi, DustMode::Mpc] {
            for frame in &mut block {
                *frame = sample_at(idx);
                idx += 1;
            }
            d.process_block(&mut block, 0.75, 1.0, mode);
            let jump = (block[0][0] - prev_out[0])
                .abs()
                .max((block[0][1] - prev_out[1]).abs());
            let max_jump = if mode == DustMode::Lofi { 0.25 } else { 0.18 };
            assert!(jump < max_jump, "block switch to {mode:?}: jump {jump}");
            for frame in &block {
                assert!(frame[0].is_finite() && frame[1].is_finite());
                assert!(!frame[0].is_subnormal() && !frame[1].is_subnormal());
            }
            prev_out = block[block.len() - 1];
        }

        for _ in 0..(2.0 * sr) as usize {
            d.process([0.0, 0.0], 0.75, 1.0, DustMode::Mpc);
        }
        for v in d.state_values() {
            assert!(!v.is_subnormal(), "subnormal state after switch: {v:e}");
        }
    }
}
