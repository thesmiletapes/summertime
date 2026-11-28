//! Dust module: vintage sampler crunch (mu-law companding, smooth sample-rate
//! reduction, optical/limiting dynamics, and resonant analog coloring filters).

use crate::denormal::{flush_subnormal, sanitize_audio};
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
fn xorshift32_bipolar(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    ((x >> 8) as f32 * (1.0 / 8_388_608.0)) - 1.0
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
    active_mode: DustMode,
}

impl Dust {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Dust` processor.
    pub fn new() -> Self {
        Self {
            sample_rate: 48_000.0,
            srr_phase: 0.0,
            held: [0.0, 0.0],
            prev_held: [0.0, 0.0],
            color_filter: TptSvf::default(),
            post_lpf: TptSvf::default(),
            comp: SoftKneeCompressor::new(),
            rng: 0x9E37_79B9,
            was_active: false,
            active_mode: DustMode::Mpc,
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
        let d = dust.clamp(0.0, 1.0);
        let mix = dust_mix.clamp(0.0, 1.0);
        if d <= Self::BYPASS_THRESHOLD || mix <= Self::BYPASS_THRESHOLD {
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
        let wet = match mode {
            DustMode::Mpc => self.process_mpc(clean_in, d),
            DustMode::Vinyl => self.process_vinyl(clean_in, d),
            DustMode::Lofi => self.process_lofi(clean_in, d),
        };

        // Smooth fade at very low dust settings (`0..8%`) combined with parallel `dust_mix`.
        let fade = (d / 0.08).min(1.0) * mix;
        [
            clean_in[0] + fade * (wet[0] - clean_in[0]),
            clean_in[1] + fade * (wet[1] - clean_in[1]),
        ]
    }

    #[inline]
    fn process_mpc(&mut self, input: [f32; 2], d: f32) -> [f32; 2] {
        // Gentle ADC anti-aliasing pre-LPF avoids harsh digital foldback before SRR.
        let pre_coeffs = SvfCoeffs::lowpass(17_000.0 - 9_500.0 * d, 0.707, self.sample_rate);
        let pre = self.color_filter.process(input, pre_coeffs);

        // Smooth SRR down to ~11 kHz at full amount (~26 kHz around mid-settings).
        let srr_out = self.sample_rate_reduce(pre, 11_000.0, d.powf(0.85));

        // Mu-law companding (~18 -> 12-bit) with signal-gated TPDF dither.
        let bits = 18.0 - 6.0 * d.powf(0.75);
        let mu = 120.0 + 135.0 * d;
        let q = [
            Self::mu_law_quantize(srr_out[0], bits, mu, &mut self.rng),
            Self::mu_law_quantize(srr_out[1], bits, mu, &mut self.rng),
        ];

        // Warm resonant post-LPF + light transient glue.
        let lpf_coeffs =
            SvfCoeffs::lowpass(16_000.0 - 9_500.0 * d, 0.75 + 0.35 * d, self.sample_rate);
        let filtered = self.post_lpf.process(q, lpf_coeffs);
        self.comp.process(
            filtered,
            -14.0 - 4.0 * d,
            1.0 + 1.3 * d,
            8.0,
            12.0,
            90.0,
            0.8 * d,
        )
    }

    #[inline]
    fn process_vinyl(&mut self, input: [f32; 2], d: f32) -> [f32; 2] {
        // No harsh SRR: optical peak compression -> micro-saturation -> warm bandpass/LPF.
        let comp_out = self.comp.process(
            input,
            -14.0 - 7.0 * d,
            1.0 + 2.2 * d,
            10.0,
            10.0,
            160.0,
            1.4 * d,
        );

        let drive = 1.0 + 0.9 * d;
        let bias = 0.08 * d;
        let bias_tanh = bias.tanh();
        let norm = 1.0 / (1.0 + 0.35 * (drive - 1.0));
        let sat = [
            ((drive * comp_out[0] + bias).tanh() - bias_tanh) * norm,
            ((drive * comp_out[1] + bias).tanh() - bias_tanh) * norm,
        ];

        let hpf_coeffs = SvfCoeffs::highpass(35.0 + 55.0 * d, 0.65, self.sample_rate);
        let band = self.color_filter.process(sat, hpf_coeffs);
        let lpf_coeffs =
            SvfCoeffs::lowpass(14_000.0 - 7_500.0 * d, 0.75 + 0.25 * d, self.sample_rate);
        self.post_lpf.process(band, lpf_coeffs)
    }

    #[inline]
    fn process_lofi(&mut self, input: [f32; 2], d: f32) -> [f32; 2] {
        // Pre-LPF tames ultrasonic aliasing before deeper SRR down to ~7.5 kHz.
        let pre_coeffs = SvfCoeffs::lowpass(12_500.0 - 8_000.0 * d, 0.707, self.sample_rate);
        let pre = self.color_filter.process(input, pre_coeffs);
        let srr_out = self.sample_rate_reduce(pre, 7_500.0, d.powf(0.85));

        // Deeper mu-law companding (~16 -> 9-bit).
        let bits = 16.0 - 7.0 * d.powf(0.75);
        let q = [
            Self::mu_law_quantize(srr_out[0], bits, 255.0, &mut self.rng),
            Self::mu_law_quantize(srr_out[1], bits, 255.0, &mut self.rng),
        ];

        // Peak saturation -> resonant analog LPF -> soft limiting compression.
        let drive = 1.0 + 1.8 * d;
        let norm = 1.0 / (1.0 + 0.45 * (drive - 1.0));
        let sat = [(drive * q[0]).tanh() * norm, (drive * q[1]).tanh() * norm];

        let lpf_coeffs =
            SvfCoeffs::lowpass(12_000.0 - 7_500.0 * d, 0.85 + 0.60 * d, self.sample_rate);
        let filtered = self.post_lpf.process(sat, lpf_coeffs);
        self.comp.process(
            filtered,
            -12.0 - 7.0 * d,
            1.0 + 5.0 * d,
            4.0,
            2.0,
            65.0,
            1.2 * d,
        )
    }

    #[inline]
    fn sample_rate_reduce(&mut self, input: [f32; 2], min_sr: f32, curve: f32) -> [f32; 2] {
        let ref_sr = self.sample_rate.min(44_100.0);
        let virtual_sr = (ref_sr * (min_sr / ref_sr).powf(curve)).min(self.sample_rate);
        let rate_ratio = (virtual_sr / self.sample_rate).clamp(0.05, 1.0);

        self.srr_phase += rate_ratio;
        if self.srr_phase >= 1.0 {
            let overshoot = ((self.srr_phase - 1.0) / rate_ratio).clamp(0.0, 1.0);
            self.srr_phase -= 1.0;
            self.prev_held = self.held;
            self.held = [flush_subnormal(input[0]), flush_subnormal(input[1])];
            [
                self.prev_held[0] + (self.held[0] - self.prev_held[0]) * overshoot,
                self.prev_held[1] + (self.held[1] - self.prev_held[1]) * overshoot,
            ]
        } else {
            self.held
        }
    }

    #[inline(always)]
    fn mu_law_quantize(x: f32, bits: f32, mu: f32, rng: &mut u32) -> f32 {
        const HEADROOM: f32 = 1.5;
        let norm_x = (x / HEADROOM).clamp(-1.0, 1.0);
        let abs_x = norm_x.abs();
        let inv_ln_mu = 1.0 / (1.0 + mu).ln();
        let compressed = norm_x.signum() * (1.0 + mu * abs_x).ln() * inv_ln_mu;

        let levels = 2.0_f32.powf(bits - 1.0);
        let inv_levels = 1.0 / levels;
        // Gate dither by signal amplitude so exact silence remains 0.0.
        let gate = (x.abs() * 25.0).min(1.0);
        let tpdf = 0.45 * gate * 0.5 * (xorshift32_bipolar(rng) - xorshift32_bipolar(rng));
        let q = ((compressed * levels + tpdf).round() * inv_levels).clamp(-1.0, 1.0);

        let expanded = q.signum() * ((1.0 + mu).powf(q.abs()) - 1.0) / mu;
        flush_subnormal(expanded * HEADROOM)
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
}
