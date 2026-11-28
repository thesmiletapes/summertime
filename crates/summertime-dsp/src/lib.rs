//! Pure Rust lo-fi DSP core for `summertime`.
//!
//! Signal path:
//! `Input -> [Dry Delay] ------------------------------------------> [Mix] -> [Out] -> Out`
//! `      -> [Warmth] -> [Wobble] -> [Dust] -> [Air] -> [Noise] --^`

pub mod air;
pub mod bloom;
pub mod delay;
pub mod denormal;
pub mod dust;
pub mod dynamics;
pub mod noise;
pub mod smoother;
pub mod svf;
pub mod warmth;
pub mod wobble;

#[cfg(test)]
mod tests;

use air::Air;
use delay::StereoDelayLine;
use denormal::{db_to_gain, sanitize_audio, soft_limit, FtzDazGuard};
use dust::Dust;
use noise::Noise;
use smoother::Smoother;
use warmth::Warmth;
use wobble::Wobble;

pub use air::AirMode;
pub use bloom::BloomMode;
pub use dust::DustMode;
pub use noise::NoiseMode;
pub use warmth::WarmthMode;
pub use wobble::{latency_samples_for_rate, WobbleMode};

/// Host-facing DSP parameter set for a single `process()` block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SummertimeParams {
    /// Analog tape saturation (`0.0 ..= 1.0`).
    pub warmth: f32,
    /// Wow and flutter depth (`0.0 ..= 1.0`).
    pub wobble: f32,
    /// Vintage sampler bit-depth / SRR (`0.0 ..= 1.0`).
    pub dust: f32,
    /// Dynamic HF exciter / warm tone filter (`0.0 ..= 1.0`).
    pub air: f32,
    /// Procedural noise amount (`0.0 ..= 1.0`).
    pub noise: f32,
    /// Procedural noise character (`Tape` or `Vinyl`).
    pub noise_mode: NoiseMode,
    /// Dry/Wet parallel blend (`0.0 ..= 1.0`).
    pub mix: f32,
    /// Output gain trim in decibels (`-18.0 ..= 12.0`).
    pub out_gain_db: f32,
    /// Soft click-free internal bypass.
    pub bypass: bool,
}

impl Default for SummertimeParams {
    fn default() -> Self {
        Self {
            warmth: 0.0,
            wobble: 0.0,
            dust: 0.0,
            air: 0.0,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
        }
    }
}

/// Per-block lock-free telemetry returned from `SummertimeDsp::process`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ProcessTelemetry {
    /// Linear peak amplitude of the output block across L/R channels.
    pub out_peak: f32,
    /// Peak modulated noise activity level (`0.0 ..= 1.0`).
    pub noise_activity: f32,
}

#[derive(Debug, Clone)]
struct ParamSmoothers {
    warmth: Smoother,
    wobble: Smoother,
    dust: Smoother,
    air: Smoother,
    noise: Smoother,
    mix: Smoother,
    out_gain_db: Smoother,
    bypass_wet: Smoother,
}

impl ParamSmoothers {
    fn new(sample_rate: f32) -> Self {
        Self {
            warmth: Smoother::new(0.0, 30.0, sample_rate),
            wobble: Smoother::new(0.0, 35.0, sample_rate),
            dust: Smoother::new(0.0, 30.0, sample_rate),
            air: Smoother::new(0.0, 30.0, sample_rate),
            noise: Smoother::new(0.0, 35.0, sample_rate),
            mix: Smoother::new(1.0, 30.0, sample_rate),
            out_gain_db: Smoother::new(0.0, 30.0, sample_rate),
            bypass_wet: Smoother::new(1.0, 25.0, sample_rate),
        }
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.warmth.set_time_ms(30.0, sample_rate);
        self.wobble.set_time_ms(35.0, sample_rate);
        self.dust.set_time_ms(30.0, sample_rate);
        self.air.set_time_ms(30.0, sample_rate);
        self.noise.set_time_ms(35.0, sample_rate);
        self.mix.set_time_ms(30.0, sample_rate);
        self.out_gain_db.set_time_ms(30.0, sample_rate);
        self.bypass_wet.set_time_ms(25.0, sample_rate);
    }

    fn set_targets(&mut self, p: &SummertimeParams) {
        self.warmth.set_target(p.warmth.clamp(0.0, 1.0));
        self.wobble.set_target(p.wobble.clamp(0.0, 1.0));
        self.dust.set_target(p.dust.clamp(0.0, 1.0));
        self.air.set_target(p.air.clamp(0.0, 1.0));
        self.noise.set_target(p.noise.clamp(0.0, 1.0));
        self.mix.set_target(p.mix.clamp(0.0, 1.0));
        self.out_gain_db
            .set_target(p.out_gain_db.clamp(-18.0, 12.0));
        self.bypass_wet.set_target(if p.bypass { 0.0 } else { 1.0 });
    }

    fn snap(&mut self, p: &SummertimeParams) {
        self.warmth.reset(p.warmth.clamp(0.0, 1.0));
        self.wobble.reset(p.wobble.clamp(0.0, 1.0));
        self.dust.reset(p.dust.clamp(0.0, 1.0));
        self.air.reset(p.air.clamp(0.0, 1.0));
        self.noise.reset(p.noise.clamp(0.0, 1.0));
        self.mix.reset(p.mix.clamp(0.0, 1.0));
        self.out_gain_db.reset(p.out_gain_db.clamp(-18.0, 12.0));
        self.bypass_wet.reset(if p.bypass { 0.0 } else { 1.0 });
    }
}

/// Complete real-time safe stereo DSP processor for `summertime`.
#[derive(Debug, Clone)]
pub struct SummertimeDsp {
    dry_delay: StereoDelayLine,
    warmth: Warmth,
    wobble: Wobble,
    dust: Dust,
    air: Air,
    noise: Noise,
    smoothers: ParamSmoothers,
}

impl SummertimeDsp {
    /// Creates an uninitialized DSP instance; call `prepare` before audio processing.
    pub fn new() -> Self {
        Self {
            dry_delay: StereoDelayLine::new(),
            warmth: Warmth::new(),
            wobble: Wobble::new(),
            dust: Dust::new(),
            air: Air::new(),
            noise: Noise::new(),
            smoothers: ParamSmoothers::new(48_000.0),
        }
    }

    /// Allocates all internal buffers and configures coefficients for `sample_rate`.
    ///
    /// Must be called outside the real-time audio thread (e.g., in `Plugin::initialize`).
    pub fn prepare(&mut self, sample_rate: f32, _max_block_size: usize) {
        let sr = sample_rate.max(8000.0);
        let latency = latency_samples_for_rate(sr);
        self.dry_delay.resize(latency + 16);
        self.warmth.prepare(sr);
        self.wobble.prepare(sr);
        self.dust.prepare(sr);
        self.air.prepare(sr);
        self.noise.prepare(sr);
        self.smoothers.set_sample_rate(sr);
    }

    /// Clears delay lines and filter states without reallocating.
    pub fn reset(&mut self) {
        self.dry_delay.clear();
        self.warmth.reset();
        self.wobble.reset();
        self.dust.reset();
        self.air.reset();
        self.noise.reset();
    }

    /// Immediately sets all smoothers to `params` (useful before offline renders or on reset).
    pub fn snap_params(&mut self, params: &SummertimeParams) {
        self.smoothers.snap(params);
    }

    /// Fixed PDC latency in samples reported to the host.
    #[inline]
    pub fn latency_samples(&self) -> usize {
        self.wobble.latency_samples()
    }

    /// Processes a stereo audio block in-place with zero heap allocations.
    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        params: &SummertimeParams,
    ) -> ProcessTelemetry {
        let _ftz_daz = FtzDazGuard::new();
        self.smoothers.set_targets(params);

        let latency = self.wobble.latency_samples();
        let mut out_peak = 0.0_f32;
        let mut noise_activity = 0.0_f32;

        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let in_frame = [sanitize_audio(*l), sanitize_audio(*r)];
            self.dry_delay.push(in_frame);
            let dry = self.dry_delay.read_int(latency);

            let w = self.smoothers.warmth.advance();
            let wb = self.smoothers.wobble.advance();
            let d = self.smoothers.dust.advance();
            let a = self.smoothers.air.advance();
            let n = self.smoothers.noise.advance();
            let mix = self.smoothers.mix.advance();
            let out_db = self.smoothers.out_gain_db.advance();
            let bypass_wet = self.smoothers.bypass_wet.advance();

            let wet = self.warmth.process(in_frame, w, 1.0, WarmthMode::Tape);
            let wet = self.wobble.process(wet, wb, 1.0, WobbleMode::Tape);
            let wet = self.dust.process(wet, d, 1.0, DustMode::Mpc);
            let wet = self.air.process(wet, a, 1.0, AirMode::Fresh);
            let (wet, noise_lvl) = self.noise.process(wet, in_frame, n, 1.0, params.noise_mode);

            let mixed = if mix >= 1.0 {
                wet
            } else if mix <= 0.0 {
                dry
            } else {
                [
                    dry[0] + mix * (wet[0] - dry[0]),
                    dry[1] + mix * (wet[1] - dry[1]),
                ]
            };

            let out_gain = if out_db == 0.0 {
                1.0
            } else {
                db_to_gain(out_db)
            };
            let gained = [mixed[0] * out_gain, mixed[1] * out_gain];

            let bypassed = if bypass_wet >= 1.0 {
                gained
            } else if bypass_wet <= 0.0 {
                dry
            } else {
                [
                    dry[0] + bypass_wet * (gained[0] - dry[0]),
                    dry[1] + bypass_wet * (gained[1] - dry[1]),
                ]
            };

            let out = [soft_limit(bypassed[0]), soft_limit(bypassed[1])];
            *l = out[0];
            *r = out[1];

            out_peak = out_peak.max(out[0].abs().max(out[1].abs()));
            noise_activity = noise_activity.max(noise_lvl * bypass_wet);
        }

        ProcessTelemetry {
            out_peak,
            noise_activity,
        }
    }
}

impl Default for SummertimeDsp {
    fn default() -> Self {
        Self::new()
    }
}
