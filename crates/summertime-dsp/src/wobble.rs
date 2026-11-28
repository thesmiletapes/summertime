//! Wobble module: Catmull-Rom modulated delay line with Wow, Flutter, and micro-AM.

use core::f32::consts::TAU;

use crate::delay::StereoDelayLine;
use crate::denormal::flush_subnormal;

/// Computes the fixed PDC latency in samples (`~5 ms`) for a sample rate.
#[inline]
pub fn latency_samples_for_rate(sample_rate: f32) -> usize {
    ((0.005 * sample_rate.max(8000.0)).round() as usize).max(4)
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

/// Tape wow and flutter pitch/micro-amplitude modulator.
#[derive(Debug, Clone)]
pub struct Wobble {
    delay: StereoDelayLine,
    sample_rate: f32,
    base_delay_samples: usize,
    wow_phase: f32,
    flutter_phase: f32,
    wow_drift: f32,
    flutter_noise: f32,
    stereo_drift: f32,
    drift_coeff: f32,
    flutter_noise_coeff: f32,
    rng: u32,
}

impl Wobble {
    const WOW_HZ: f32 = 0.72;
    const FLUTTER_HZ: f32 = 6.2;

    /// Creates a new `Wobble` processor.
    pub fn new() -> Self {
        Self {
            delay: StereoDelayLine::new(),
            sample_rate: 48_000.0,
            base_delay_samples: latency_samples_for_rate(48_000.0),
            wow_phase: 0.0,
            flutter_phase: 0.0,
            wow_drift: 0.0,
            flutter_noise: 0.0,
            stereo_drift: 0.0,
            drift_coeff: 0.001,
            flutter_noise_coeff: 0.01,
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

        self.drift_coeff = 1.0 - (-1.0 / (0.35 * sr)).exp();
        self.flutter_noise_coeff = 1.0 - (-1.0 / (0.018 * sr)).exp();
        self.reset();
    }

    /// Clears delay buffers and LFO state without reallocating.
    pub fn reset(&mut self) {
        self.delay.clear();
        self.wow_phase = 0.0;
        self.flutter_phase = 0.0;
        self.wow_drift = 0.0;
        self.flutter_noise = 0.0;
        self.stereo_drift = 0.0;
        self.rng = 0x517C_C1B7;
    }

    /// Returns fixed PDC latency in samples.
    #[inline]
    pub fn latency_samples(&self) -> usize {
        self.base_delay_samples
    }

    /// Processes a stereo frame; preserves exact PDC latency at `wobble == 0.0`.
    #[inline]
    pub fn process(&mut self, input: [f32; 2], wobble: f32) -> [f32; 2] {
        self.delay.push(input);

        let w = wobble.clamp(0.0, 1.0);
        if w <= 1e-5 {
            let d = self.base_delay_samples as f32;
            return [
                self.delay.read_catmull_rom_channel(0, d),
                self.delay.read_catmull_rom_channel(1, d),
            ];
        }

        // Smooth random drift on Wow rate and Flutter irregularity.
        let r_wow = xorshift32(&mut self.rng);
        let r_flt = xorshift32(&mut self.rng);
        let r_str = xorshift32(&mut self.rng);
        self.wow_drift =
            flush_subnormal(self.wow_drift + self.drift_coeff * (r_wow - self.wow_drift));
        self.flutter_noise = flush_subnormal(
            self.flutter_noise + self.flutter_noise_coeff * (r_flt - self.flutter_noise),
        );
        self.stereo_drift =
            flush_subnormal(self.stereo_drift + self.drift_coeff * (r_str - self.stereo_drift));

        let wow_hz = Self::WOW_HZ * (1.0 + 0.35 * self.wow_drift);
        self.wow_phase = (self.wow_phase + wow_hz / self.sample_rate).fract();
        let flt_hz = Self::FLUTTER_HZ * (1.0 + 0.18 * self.flutter_noise);
        self.flutter_phase = (self.flutter_phase + flt_hz / self.sample_rate).fract();

        let wow_lfo = (TAU * self.wow_phase).sin();
        let flutter_lfo = 0.7 * (TAU * self.flutter_phase).sin() + 0.3 * self.flutter_noise;

        // Exponential depth curve: gentle 0-50%, warped cassette at 50-100%.
        let amt = w * w;
        let wow_depth = 0.0028 * self.sample_rate * amt;
        let flt_depth = 0.00035 * self.sample_rate * amt;
        let stereo_offset = 0.00025 * self.sample_rate * amt * self.stereo_drift;

        let base = self.base_delay_samples as f32;
        let mod_main = wow_depth * wow_lfo + flt_depth * flutter_lfo;
        let max_d = self.delay.max_delay() as f32;
        let delay_l = (base + mod_main - 0.5 * stereo_offset).clamp(1.0, max_d);
        let delay_r = (base + mod_main + 0.5 * stereo_offset).clamp(1.0, max_d);

        let wet_l = self.delay.read_catmull_rom_channel(0, delay_l);
        let wet_r = self.delay.read_catmull_rom_channel(1, delay_r);

        // Subtle micro-AM tied to flutter so tape dropouts feel organic without killing transients.
        let am_l = 1.0 - 0.09 * amt * (0.5 + 0.5 * flutter_lfo);
        let am_r = 1.0 - 0.09 * amt * (0.5 - 0.5 * flutter_lfo);

        [wet_l * am_l, wet_r * am_r]
    }
}

impl Default for Wobble {
    fn default() -> Self {
        Self::new()
    }
}
