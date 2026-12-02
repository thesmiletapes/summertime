//! Pure Rust lo-fi DSP core for `summertime`.
//!
//! Signal path:
//! `Input -> [Dry Delay] ---------------------------------------------------------> [Bypass] -> [Soft Limit] -> Out`
//! `      -> [Warmth] -> [Dust] -> [Air] -> [Wobble] -> [+ Noise] -> [Bloom] -> [Out Gain] --^`

pub mod air;
pub mod bloom;
pub mod delay;
pub mod denormal;
pub mod dust;
pub mod dynamics;
pub mod noise;
pub mod presets;
pub mod smoother;
pub mod svf;
pub mod warmth;
pub mod wobble;

#[cfg(test)]
mod tests;

use air::Air;
use bloom::Bloom;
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
pub use presets::{Preset, PresetCategory, PRESETS};
pub use warmth::WarmthMode;
pub use wobble::{latency_samples_for_rate, WobbleMode};

/// Host-facing 20-parameter DSP snapshot for a single `process()` block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SummertimeParams {
    /// Analog saturation, coloring EQ, and compression (`0.0 ..= 1.0`).
    pub warmth: f32,
    /// Warmth character (`Tape`, `Tube`, `Crunch`).
    pub warmth_mode: WarmthMode,
    /// Parallel dry/wet mix for `warmth` (`0.0 ..= 1.0`).
    pub warmth_mix: f32,
    /// Vintage sampler crunch, dynamics, and warm filter (`0.0 ..= 1.0`).
    pub dust: f32,
    /// Dust character (`Mpc`, `Vinyl`, `Lofi`).
    pub dust_mode: DustMode,
    /// Parallel dry/wet mix for `dust` (`0.0 ..= 1.0`).
    pub dust_mix: f32,
    /// Unipolar dynamic HF exciter or warm LPF (`0.0 ..= 1.0`).
    pub air: f32,
    /// Air character (`Fresh`, `Silk`, `Muff`).
    pub air_mode: AirMode,
    /// Parallel dry/wet mix for `air` (`0.0 ..= 1.0`).
    pub air_mix: f32,
    /// Organic wow & flutter depth (`0.0 ..= 1.0`).
    pub wobble: f32,
    /// Wobble character (`Wow`, `Tape`, `Warped`).
    pub wobble_mode: WobbleMode,
    /// Phase-safe modulation depth scaler (`0.0 ..= 1.0`, no comb filtering).
    pub wobble_mix: f32,
    /// Procedural noise amount (`0.0 ..= 1.0`).
    pub noise: f32,
    /// Procedural noise character (`Tape`, `Vinyl`, `Pink`, `Muff`).
    pub noise_mode: NoiseMode,
    /// Parallel noise balance (`0.0 ..= 1.0`).
    pub noise_mix: f32,
    /// Spatial reverb, delay diffusion, and shimmer intensity (`0.0 ..= 1.0`).
    pub bloom: f32,
    /// Bloom character (`Room`, `Hall`, `Smile`, `Shimmer`).
    pub bloom_mode: BloomMode,
    /// Parallel dry/wet mix for `bloom` (`0.0 ..= 1.0`).
    pub bloom_mix: f32,
    /// Output gain trim in decibels (`-18.0 ..= 12.0`).
    pub out_gain_db: f32,
    /// Soft click-free internal bypass.
    pub bypass: bool,
    /// Per-module soft bypass for `warmth`.
    pub warmth_bypass: bool,
    /// Per-module soft bypass for `dust`.
    pub dust_bypass: bool,
    /// Per-module soft bypass for `air`.
    pub air_bypass: bool,
    /// Per-module soft bypass for `wobble`.
    pub wobble_bypass: bool,
    /// Per-module soft bypass for `noise`.
    pub noise_bypass: bool,
    /// Per-module soft bypass for `bloom`.
    pub bloom_bypass: bool,
}

impl SummertimeParams {
    /// Default clean `SummertimeParams` constant for `const` contexts.
    pub const DEFAULT: Self = Self {
        warmth: 0.0,
        warmth_mode: WarmthMode::Tape,
        warmth_mix: 1.0,
        dust: 0.0,
        dust_mode: DustMode::Mpc,
        dust_mix: 1.0,
        air: 0.0,
        air_mode: AirMode::Fresh,
        air_mix: 1.0,
        wobble: 0.0,
        wobble_mode: WobbleMode::Tape,
        wobble_mix: 1.0,
        noise: 0.0,
        noise_mode: NoiseMode::Tape,
        noise_mix: 1.0,
        bloom: 0.0,
        bloom_mode: BloomMode::Room,
        bloom_mix: 1.0,
        out_gain_db: 0.0,
        bypass: false,
        warmth_bypass: false,
        dust_bypass: false,
        air_bypass: false,
        wobble_bypass: false,
        noise_bypass: false,
        bloom_bypass: false,
    };
}

impl Default for SummertimeParams {
    fn default() -> Self {
        Self::DEFAULT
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
    warmth_mix: Smoother,
    dust: Smoother,
    dust_mix: Smoother,
    air: Smoother,
    air_mix: Smoother,
    wobble: Smoother,
    wobble_mix: Smoother,
    noise: Smoother,
    noise_mix: Smoother,
    bloom: Smoother,
    bloom_mix: Smoother,
    out_gain_db: Smoother,
    bypass_wet: Smoother,
}

impl ParamSmoothers {
    fn new(sample_rate: f32) -> Self {
        Self {
            warmth: Smoother::new(0.0, 30.0, sample_rate),
            warmth_mix: Smoother::new(1.0, 30.0, sample_rate),
            dust: Smoother::new(0.0, 30.0, sample_rate),
            dust_mix: Smoother::new(1.0, 30.0, sample_rate),
            air: Smoother::new(0.0, 30.0, sample_rate),
            air_mix: Smoother::new(1.0, 30.0, sample_rate),
            wobble: Smoother::new(0.0, 35.0, sample_rate),
            wobble_mix: Smoother::new(1.0, 35.0, sample_rate),
            noise: Smoother::new(0.0, 35.0, sample_rate),
            noise_mix: Smoother::new(1.0, 30.0, sample_rate),
            bloom: Smoother::new(0.0, 35.0, sample_rate),
            bloom_mix: Smoother::new(1.0, 30.0, sample_rate),
            out_gain_db: Smoother::new(0.0, 30.0, sample_rate),
            bypass_wet: Smoother::new(1.0, 25.0, sample_rate),
        }
    }

    fn set_sample_rate(&mut self, sample_rate: f32) {
        self.warmth.set_time_ms(30.0, sample_rate);
        self.warmth_mix.set_time_ms(30.0, sample_rate);
        self.dust.set_time_ms(30.0, sample_rate);
        self.dust_mix.set_time_ms(30.0, sample_rate);
        self.air.set_time_ms(30.0, sample_rate);
        self.air_mix.set_time_ms(30.0, sample_rate);
        self.wobble.set_time_ms(35.0, sample_rate);
        self.wobble_mix.set_time_ms(35.0, sample_rate);
        self.noise.set_time_ms(35.0, sample_rate);
        self.noise_mix.set_time_ms(30.0, sample_rate);
        self.bloom.set_time_ms(35.0, sample_rate);
        self.bloom_mix.set_time_ms(30.0, sample_rate);
        self.out_gain_db.set_time_ms(30.0, sample_rate);
        self.bypass_wet.set_time_ms(25.0, sample_rate);
    }

    fn set_targets(&mut self, p: &SummertimeParams) {
        self.warmth.set_target(p.warmth.clamp(0.0, 1.0));
        self.warmth_mix.set_target(if p.warmth_bypass {
            0.0
        } else {
            p.warmth_mix.clamp(0.0, 1.0)
        });
        self.dust.set_target(p.dust.clamp(0.0, 1.0));
        self.dust_mix.set_target(if p.dust_bypass {
            0.0
        } else {
            p.dust_mix.clamp(0.0, 1.0)
        });
        self.air.set_target(p.air.clamp(0.0, 1.0));
        self.air_mix.set_target(if p.air_bypass {
            0.0
        } else {
            p.air_mix.clamp(0.0, 1.0)
        });
        self.wobble.set_target(p.wobble.clamp(0.0, 1.0));
        self.wobble_mix.set_target(if p.wobble_bypass {
            0.0
        } else {
            p.wobble_mix.clamp(0.0, 1.0)
        });
        self.noise.set_target(p.noise.clamp(0.0, 1.0));
        self.noise_mix.set_target(if p.noise_bypass {
            0.0
        } else {
            p.noise_mix.clamp(0.0, 1.0)
        });
        self.bloom.set_target(p.bloom.clamp(0.0, 1.0));
        self.bloom_mix.set_target(if p.bloom_bypass {
            0.0
        } else {
            p.bloom_mix.clamp(0.0, 1.0)
        });
        self.out_gain_db
            .set_target(p.out_gain_db.clamp(-18.0, 12.0));
        self.bypass_wet.set_target(if p.bypass { 0.0 } else { 1.0 });
    }

    fn all_settled(&self) -> bool {
        self.warmth.is_settled()
            && self.warmth_mix.is_settled()
            && self.dust.is_settled()
            && self.dust_mix.is_settled()
            && self.air.is_settled()
            && self.air_mix.is_settled()
            && self.wobble.is_settled()
            && self.wobble_mix.is_settled()
            && self.noise.is_settled()
            && self.noise_mix.is_settled()
            && self.bloom.is_settled()
            && self.bloom_mix.is_settled()
            && self.out_gain_db.is_settled()
            && self.bypass_wet.is_settled()
    }

    fn snap(&mut self, p: &SummertimeParams) {
        self.warmth.reset(p.warmth.clamp(0.0, 1.0));
        self.warmth_mix.reset(if p.warmth_bypass {
            0.0
        } else {
            p.warmth_mix.clamp(0.0, 1.0)
        });
        self.dust.reset(p.dust.clamp(0.0, 1.0));
        self.dust_mix.reset(if p.dust_bypass {
            0.0
        } else {
            p.dust_mix.clamp(0.0, 1.0)
        });
        self.air.reset(p.air.clamp(0.0, 1.0));
        self.air_mix.reset(if p.air_bypass {
            0.0
        } else {
            p.air_mix.clamp(0.0, 1.0)
        });
        self.wobble.reset(p.wobble.clamp(0.0, 1.0));
        self.wobble_mix.reset(if p.wobble_bypass {
            0.0
        } else {
            p.wobble_mix.clamp(0.0, 1.0)
        });
        self.noise.reset(p.noise.clamp(0.0, 1.0));
        self.noise_mix.reset(if p.noise_bypass {
            0.0
        } else {
            p.noise_mix.clamp(0.0, 1.0)
        });
        self.bloom.reset(p.bloom.clamp(0.0, 1.0));
        self.bloom_mix.reset(if p.bloom_bypass {
            0.0
        } else {
            p.bloom_mix.clamp(0.0, 1.0)
        });
        self.out_gain_db.reset(p.out_gain_db.clamp(-18.0, 12.0));
        self.bypass_wet.reset(if p.bypass { 0.0 } else { 1.0 });
    }
}

/// Complete real-time safe stereo DSP processor for `summertime`.
#[derive(Debug, Clone)]
pub struct SummertimeDsp {
    prepared_sample_rate: f32,
    dry_delay: StereoDelayLine,
    warmth: Warmth,
    dust: Dust,
    air: Air,
    wobble: Wobble,
    noise: Noise,
    bloom: Bloom,
    smoothers: ParamSmoothers,
}

impl SummertimeDsp {
    /// Creates an uninitialized DSP instance; call `prepare` before audio processing.
    pub fn new() -> Self {
        Self {
            prepared_sample_rate: 0.0,
            dry_delay: StereoDelayLine::new(),
            warmth: Warmth::new(),
            dust: Dust::new(),
            air: Air::new(),
            wobble: Wobble::new(),
            noise: Noise::new(),
            bloom: Bloom::new(),
            smoothers: ParamSmoothers::new(48_000.0),
        }
    }

    /// Allocates all internal buffers and configures coefficients for `sample_rate`.
    ///
    /// Must be called outside the real-time audio thread (e.g., in `Plugin::initialize`).
    pub fn prepare(&mut self, sample_rate: f32, _max_block_size: usize) {
        let sr = if sample_rate.is_finite() {
            sample_rate.max(8000.0)
        } else {
            48_000.0
        };
        // Skip reallocation/reset when only `max_block_size` changes at the same rate.
        if (self.prepared_sample_rate - sr).abs() < f32::EPSILON {
            return;
        }
        self.prepared_sample_rate = sr;
        let latency = latency_samples_for_rate(sr);
        self.dry_delay.resize(latency + 16);
        self.warmth.prepare(sr);
        self.dust.prepare(sr);
        self.air.prepare(sr);
        self.wobble.prepare(sr);
        self.noise.prepare(sr);
        self.bloom.prepare(sr);
        self.smoothers.set_sample_rate(sr);
    }

    /// Clears delay lines and filter states without reallocating.
    pub fn reset(&mut self) {
        self.dry_delay.clear();
        self.warmth.reset();
        self.dust.reset();
        self.air.reset();
        self.wobble.reset();
        self.noise.reset();
        self.bloom.reset();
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
        self.process_inner(left, Some(right), params)
    }

    /// Processes a mono audio block in-place with zero heap allocations.
    pub fn process_mono(
        &mut self,
        mono: &mut [f32],
        params: &SummertimeParams,
    ) -> ProcessTelemetry {
        self.process_inner(mono, None, params)
    }

    fn process_inner(
        &mut self,
        left: &mut [f32],
        right: Option<&mut [f32]>,
        params: &SummertimeParams,
    ) -> ProcessTelemetry {
        let _ftz_daz = FtzDazGuard::new();
        self.smoothers.set_targets(params);

        if self.smoothers.all_settled() {
            return self.process_settled(left, right, params);
        }
        self.process_unsettled(left, right, params)
    }

    fn process_settled(
        &mut self,
        left: &mut [f32],
        mut right: Option<&mut [f32]>,
        params: &SummertimeParams,
    ) -> ProcessTelemetry {
        const CHUNK: usize = 64;
        let latency = self.wobble.latency_samples();
        let w = self.smoothers.warmth.current();
        let w_mix = self.smoothers.warmth_mix.current();
        let d = self.smoothers.dust.current();
        let d_mix = self.smoothers.dust_mix.current();
        let a = self.smoothers.air.current();
        let a_mix = self.smoothers.air_mix.current();
        let wb = self.smoothers.wobble.current();
        let wb_mix = self.smoothers.wobble_mix.current();
        let n = self.smoothers.noise.current();
        let n_mix = self.smoothers.noise_mix.current();
        let bl = self.smoothers.bloom.current();
        let bl_mix = self.smoothers.bloom_mix.current();
        let out_db = self.smoothers.out_gain_db.current();
        let bypass_wet = self.smoothers.bypass_wet.current();
        let out_gain = if out_db == 0.0 {
            1.0
        } else {
            db_to_gain(out_db)
        };

        let len = match right.as_deref() {
            Some(r) => left.len().min(r.len()),
            None => left.len(),
        };
        let mut out_peak = 0.0_f32;
        let mut noise_activity = 0.0_f32;
        let mut in_buf = [[0.0_f32; 2]; CHUNK];
        let mut wet_buf = [[0.0_f32; 2]; CHUNK];
        let mut dry_buf = [[0.0_f32; 2]; CHUNK];

        for start in (0..len).step_by(CHUNK) {
            let count = (len - start).min(CHUNK);
            if let Some(r) = right.as_deref() {
                for i in 0..count {
                    let frame = [
                        sanitize_audio(left[start + i]),
                        sanitize_audio(r[start + i]),
                    ];
                    self.dry_delay.push(frame);
                    if bypass_wet < 1.0 {
                        dry_buf[i] = self.dry_delay.read_int(latency);
                    }
                    in_buf[i] = frame;
                    wet_buf[i] = frame;
                }
            } else {
                for i in 0..count {
                    let s = sanitize_audio(left[start + i]);
                    let frame = [s, s];
                    self.dry_delay.push(frame);
                    if bypass_wet < 1.0 {
                        dry_buf[i] = self.dry_delay.read_int(latency);
                    }
                    in_buf[i] = frame;
                    wet_buf[i] = frame;
                }
            }

            let wet_slice = &mut wet_buf[..count];
            self.warmth
                .process_block(wet_slice, w, w_mix, params.warmth_mode);
            self.dust
                .process_block(wet_slice, d, d_mix, params.dust_mode);
            self.air.process_block(wet_slice, a, a_mix, params.air_mode);
            self.wobble
                .process_block(wet_slice, wb, wb_mix, params.wobble_mode);
            let chunk_noise =
                self.noise
                    .process_block(wet_slice, &in_buf[..count], n, n_mix, params.noise_mode);
            noise_activity = noise_activity.max(chunk_noise * bypass_wet);
            self.bloom
                .process_block(wet_slice, bl, bl_mix, params.bloom_mode);

            if bypass_wet >= 1.0 {
                for slot in wet_buf.iter_mut().take(count) {
                    *slot = [
                        soft_limit(slot[0] * out_gain),
                        soft_limit(slot[1] * out_gain),
                    ];
                }
            } else if bypass_wet <= 0.0 {
                for i in 0..count {
                    wet_buf[i] = [soft_limit(dry_buf[i][0]), soft_limit(dry_buf[i][1])];
                }
            } else {
                for i in 0..count {
                    let g0 = wet_buf[i][0] * out_gain;
                    let g1 = wet_buf[i][1] * out_gain;
                    let b0 = dry_buf[i][0] + bypass_wet * (g0 - dry_buf[i][0]);
                    let b1 = dry_buf[i][1] + bypass_wet * (g1 - dry_buf[i][1]);
                    wet_buf[i] = [soft_limit(b0), soft_limit(b1)];
                }
            }

            if let Some(r) = right.as_deref_mut() {
                for i in 0..count {
                    let out = wet_buf[i];
                    left[start + i] = out[0];
                    r[start + i] = out[1];
                    out_peak = out_peak.max(out[0].abs().max(out[1].abs()));
                }
            } else {
                for i in 0..count {
                    let out = wet_buf[i][0];
                    left[start + i] = out;
                    out_peak = out_peak.max(out.abs());
                }
            }
        }

        ProcessTelemetry {
            out_peak,
            noise_activity,
        }
    }

    #[cold]
    fn process_unsettled(
        &mut self,
        left: &mut [f32],
        mut right: Option<&mut [f32]>,
        params: &SummertimeParams,
    ) -> ProcessTelemetry {
        let latency = self.wobble.latency_samples();
        let len = match right.as_deref() {
            Some(r) => left.len().min(r.len()),
            None => left.len(),
        };
        let mut out_peak = 0.0_f32;
        let mut noise_activity = 0.0_f32;

        for i in 0..len {
            let l = sanitize_audio(left[i]);
            let r = match right.as_deref() {
                Some(rch) => sanitize_audio(rch[i]),
                None => l,
            };
            let in_frame = [l, r];
            self.dry_delay.push(in_frame);
            let dry = self.dry_delay.read_int(latency);

            let w = self.smoothers.warmth.advance();
            let w_mix = self.smoothers.warmth_mix.advance();
            let d = self.smoothers.dust.advance();
            let d_mix = self.smoothers.dust_mix.advance();
            let a = self.smoothers.air.advance();
            let a_mix = self.smoothers.air_mix.advance();
            let wb = self.smoothers.wobble.advance();
            let wb_mix = self.smoothers.wobble_mix.advance();
            let n = self.smoothers.noise.advance();
            let n_mix = self.smoothers.noise_mix.advance();
            let bl = self.smoothers.bloom.advance();
            let bl_mix = self.smoothers.bloom_mix.advance();
            let out_db = self.smoothers.out_gain_db.advance();
            let bypass_wet = self.smoothers.bypass_wet.advance();

            let wet = self.warmth.process(in_frame, w, w_mix, params.warmth_mode);
            let wet = self.dust.process(wet, d, d_mix, params.dust_mode);
            let wet = self.air.process(wet, a, a_mix, params.air_mode);
            let wet = self.wobble.process(wet, wb, wb_mix, params.wobble_mode);
            let (wet, noise_lvl) = self
                .noise
                .process(wet, in_frame, n, n_mix, params.noise_mode);
            let wet = self.bloom.process(wet, bl, bl_mix, params.bloom_mode);

            let out_gain = if out_db == 0.0 {
                1.0
            } else {
                db_to_gain(out_db)
            };
            let gained = [wet[0] * out_gain, wet[1] * out_gain];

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
            left[i] = out[0];
            if let Some(rch) = right.as_deref_mut() {
                rch[i] = out[1];
                out_peak = out_peak.max(out[0].abs().max(out[1].abs()));
            } else {
                out_peak = out_peak.max(out[0].abs());
            }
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
