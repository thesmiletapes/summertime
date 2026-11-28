//! Bloom module: zero-alloc stereo space processor with 8-channel FDN reverb,
//! allpass diffusion, stereo delay wash, sidechain ducking, and octave shimmer.

use core::f32::consts::TAU;

use crate::denormal::{fast_cos_turns, flush_subnormal, sanitize_audio};

const NUM_FDN_CHANNELS: usize = 8;
const BYPASS_THRESHOLD: f32 = 0.001;
const INV_SQRT_8: f32 = 0.353_553_38;

/// Base mutually prime FDN delay lengths at 48 kHz (~22.8 ms to ~56.9 ms).
const FDN_BASE_DELAYS_48K: [f32; NUM_FDN_CHANNELS] = [
    1097.0, 1289.0, 1499.0, 1721.0, 1949.0, 2179.0, 2437.0, 2731.0,
];

/// Base mutually prime allpass diffuser lengths at 48 kHz (~3.1 ms to ~6.4 ms).
const ALLPASS_BASE_DELAYS_48K: [[f32; 2]; 2] = [[149.0, 277.0], [179.0, 307.0]];

/// Character mode for the `bloom` spatial module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BloomMode {
    /// Tight warm plate/room with fast decay that preserves drum transients.
    #[default]
    Room,
    /// Lush vintage hall with BBD damping and gentle delay modulation.
    Hall,
    /// Rising sustain wash with HPF low-cut, stereo delay diffusion, and ducking.
    Smile,
    /// Vintage tail with +12 semitone octave pitch-shift in the feedback loop.
    Shimmer,
}

#[derive(Debug, Clone)]
struct RingDelay {
    buffer: Vec<f32>,
    mask: usize,
    write_idx: usize,
}

impl RingDelay {
    fn new() -> Self {
        Self {
            buffer: vec![0.0; 16],
            mask: 15,
            write_idx: 0,
        }
    }

    fn resize(&mut self, min_samples: usize) {
        let cap = (min_samples + 8).max(16).next_power_of_two();
        self.buffer.resize(cap, 0.0);
        self.mask = cap - 1;
        self.clear();
    }

    fn clear(&mut self) {
        self.buffer.fill(0.0);
        self.write_idx = 0;
    }

    #[inline(always)]
    fn max_delay(&self) -> usize {
        self.buffer.len().saturating_sub(4)
    }

    #[inline(always)]
    fn push<const FLUSH: bool>(&mut self, sample: f32) {
        let buf = self.buffer.as_mut_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return;
        }
        buf[self.write_idx & mask] = if FLUSH {
            flush_subnormal(sample)
        } else {
            sample
        };
        self.write_idx = (self.write_idx + 1) & mask;
    }

    #[inline(always)]
    fn read_int(&self, delay_samples: usize) -> f32 {
        let buf = self.buffer.as_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return 0.0;
        }
        let d = delay_samples.min(self.max_delay());
        let idx = self.write_idx.wrapping_sub(d + 1) & mask;
        buf[idx]
    }

    fn has_subnormals(&self) -> bool {
        self.buffer.iter().any(|v| v.is_subnormal())
    }

    fn max_abs(&self) -> f32 {
        self.buffer.iter().fold(0.0_f32, |m, &v| m.max(v.abs()))
    }
}

#[derive(Debug, Clone)]
struct FdnDelayBank {
    buffer: Vec<[f32; NUM_FDN_CHANNELS]>,
    mask: usize,
    write_idx: usize,
}

impl FdnDelayBank {
    fn new() -> Self {
        Self {
            buffer: vec![[0.0; NUM_FDN_CHANNELS]; 16],
            mask: 15,
            write_idx: 0,
        }
    }

    fn resize(&mut self, min_samples: usize) {
        let cap = (min_samples + 8).max(16).next_power_of_two();
        self.buffer.resize(cap, [0.0; NUM_FDN_CHANNELS]);
        self.mask = cap - 1;
        self.clear();
    }

    fn clear(&mut self) {
        self.buffer.fill([0.0; NUM_FDN_CHANNELS]);
        self.write_idx = 0;
    }

    #[inline(always)]
    fn push<const FLUSH: bool>(&mut self, frame: [f32; NUM_FDN_CHANNELS]) {
        let buf = self.buffer.as_mut_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return;
        }
        buf[self.write_idx & mask] = if FLUSH {
            core::array::from_fn(|i| flush_subnormal(frame[i]))
        } else {
            frame
        };
        self.write_idx = (self.write_idx + 1) & mask;
    }

    #[inline(always)]
    fn read_linear_all(&self, delays: [f32; NUM_FDN_CHANNELS]) -> [f32; NUM_FDN_CHANNELS] {
        let buf = self.buffer.as_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return [0.0; NUM_FDN_CHANNELS];
        }
        let max_d = buf.len().saturating_sub(4) as f32;
        let write_idx = self.write_idx;
        let mut out = [0.0_f32; NUM_FDN_CHANNELS];
        for i in 0..NUM_FDN_CHANNELS {
            let clamped = delays[i].clamp(1.0, max_d.max(1.0));
            let int_d = clamped as usize;
            let frac = clamped - int_d as f32;
            let idx_a = write_idx.wrapping_sub(int_d + 1) & mask;
            let idx_b = write_idx.wrapping_sub(int_d + 2) & mask;
            let a = buf[idx_a][i];
            let b = buf[idx_b][i];
            out[i] = a + frac * (b - a);
        }
        out
    }

    fn has_subnormals(&self) -> bool {
        self.buffer
            .iter()
            .any(|frame| frame.iter().any(|v| v.is_subnormal()))
    }

    fn max_abs(&self) -> f32 {
        self.buffer.iter().fold(0.0_f32, |m, frame| {
            frame.iter().fold(m, |acc, &v| acc.max(v.abs()))
        })
    }
}

#[derive(Debug, Clone)]
struct AllpassStage {
    delay: RingDelay,
    tap_samples: usize,
}

impl AllpassStage {
    fn new() -> Self {
        Self {
            delay: RingDelay::new(),
            tap_samples: 64,
        }
    }

    fn prepare(&mut self, delay_samples: usize) {
        let tap = delay_samples.max(8);
        self.delay.resize(tap + 4);
        self.tap_samples = tap;
    }

    fn reset(&mut self) {
        self.delay.clear();
    }

    #[inline(always)]
    fn process<const FLUSH: bool>(&mut self, x: f32, coeff: f32) -> f32 {
        let delayed = self.delay.read_int(self.tap_samples);
        let v = x + coeff * delayed;
        self.delay.push::<FLUSH>(v);
        delayed - coeff * v
    }

    fn flush_states(&mut self) {
        let len = self.delay.buffer.len();
        if len > 0 {
            for s in &mut self.delay.buffer {
                *s = flush_subnormal(*s);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct QuadLfo {
    re: f32,
    im: f32,
    cos_step: f32,
    sin_step: f32,
}

impl QuadLfo {
    fn new(freq_hz: f32, sample_rate: f32, init_phase_rad: f32) -> Self {
        let omega = TAU * freq_hz / sample_rate.max(8000.0);
        Self {
            re: init_phase_rad.cos(),
            im: init_phase_rad.sin(),
            cos_step: omega.cos(),
            sin_step: omega.sin(),
        }
    }

    #[inline(always)]
    fn advance(&mut self) -> (f32, f32) {
        let next_re = self.re * self.cos_step - self.im * self.sin_step;
        let next_im = self.re * self.sin_step + self.im * self.cos_step;
        let norm = 0.5 * (3.0 - (next_re * next_re + next_im * next_im));
        self.re = next_re * norm;
        self.im = next_im * norm;
        (self.re, self.im)
    }
}

#[derive(Debug, Clone)]
struct OctaveShimmer {
    buffer: Vec<[f32; 2]>,
    mask: usize,
    write_idx: usize,
    grain_len: f32,
    phase: f32,
    phase_inc: f32,
    lp: [f32; 2],
}

impl OctaveShimmer {
    fn new() -> Self {
        Self {
            buffer: vec![[0.0, 0.0]; 64],
            mask: 63,
            write_idx: 0,
            grain_len: 32.0,
            phase: 0.0,
            phase_inc: 1.0 / 32.0,
            lp: [0.0, 0.0],
        }
    }

    fn prepare(&mut self, sample_rate: f32) {
        let grain = (0.045 * sample_rate.max(8000.0)).round().max(64.0) as usize;
        let cap = (grain + 16).next_power_of_two();
        self.buffer.resize(cap, [0.0, 0.0]);
        self.mask = cap - 1;
        self.grain_len = grain as f32;
        self.phase_inc = 1.0 / self.grain_len;
        self.reset();
    }

    fn reset(&mut self) {
        self.buffer.fill([0.0, 0.0]);
        self.write_idx = 0;
        self.phase = 0.0;
        self.lp = [0.0, 0.0];
    }

    #[inline(always)]
    fn read_linear(&self, delay_samples: f32) -> [f32; 2] {
        let buf = self.buffer.as_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return [0.0, 0.0];
        }
        let max_d = buf.len().saturating_sub(4) as f32;
        let clamped = delay_samples.clamp(1.0, max_d.max(1.0));
        let int_d = clamped as usize;
        let frac = clamped - int_d as f32;
        let idx_a = self.write_idx.wrapping_sub(int_d + 1) & mask;
        let idx_b = self.write_idx.wrapping_sub(int_d + 2) & mask;
        let a = buf[idx_a];
        let b = buf[idx_b];
        [a[0] + frac * (b[0] - a[0]), a[1] + frac * (b[1] - a[1])]
    }

    /// Dual-tap Hann-windowed +12 semitone (2x speed) granular pitch shifter.
    #[inline(always)]
    fn process<const FLUSH: bool>(&mut self, input: [f32; 2], lp_coeff: f32) -> [f32; 2] {
        let buf = self.buffer.as_mut_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return [0.0, 0.0];
        }
        buf[self.write_idx & mask] = if FLUSH {
            [flush_subnormal(input[0]), flush_subnormal(input[1])]
        } else {
            input
        };
        self.write_idx = (self.write_idx + 1) & mask;

        let p0 = self.phase;
        let p1 = if p0 >= 0.5 { p0 - 0.5 } else { p0 + 0.5 };
        let d0 = 2.0 + (1.0 - p0) * self.grain_len;
        let d1 = 2.0 + (1.0 - p1) * self.grain_len;

        let s0 = self.read_linear(d0);
        let s1 = self.read_linear(d1);

        let w0 = 0.5 * (1.0 - fast_cos_turns(p0));
        let w1 = 1.0 - w0;

        let raw_l = w0 * s0[0] + w1 * s1[0];
        let raw_r = w0 * s0[1] + w1 * s1[1];

        let lp0 = self.lp[0] + lp_coeff * (raw_l - self.lp[0]);
        let lp1 = self.lp[1] + lp_coeff * (raw_r - self.lp[1]);
        if FLUSH {
            self.lp[0] = flush_subnormal(lp0);
            self.lp[1] = flush_subnormal(lp1);
        } else {
            self.lp[0] = lp0;
            self.lp[1] = lp1;
        }

        self.phase += self.phase_inc;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }

        self.lp
    }

    fn has_subnormals(&self) -> bool {
        self.lp[0].is_subnormal()
            || self.lp[1].is_subnormal()
            || self
                .buffer
                .iter()
                .any(|f| f[0].is_subnormal() || f[1].is_subnormal())
    }

    fn max_abs(&self) -> f32 {
        let buf_max = self
            .buffer
            .iter()
            .fold(0.0_f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        buf_max.max(self.lp[0].abs()).max(self.lp[1].abs())
    }
}

#[derive(Debug, Clone, Copy)]
struct ModeProfile {
    delay_scale: f32,
    pre_delay_samples: [usize; 2],
    stereo_diff_fb: f32,
    allpass_g: f32,
    mod_depth: f32,
    fb_gain: f32,
    lp_coeff: f32,
    hp_coeff: f32,
    shimmer_blend: f32,
    shimmer_lp_coeff: f32,
    duck_strength: f32,
    wet_level: f32,
}

/// Zero-alloc stereo `bloom` spatial processor (`Room`, `Hall`, `Smile`, `Shimmer`).
#[derive(Debug, Clone)]
pub struct Bloom {
    sample_rate: f32,
    pre_delay: [RingDelay; 2],
    pre_tap_samples: [usize; 2],
    allpass: [[AllpassStage; 2]; 2],
    fdn_delays: FdnDelayBank,
    fdn_base_samples: [f32; NUM_FDN_CHANNELS],
    fdn_lp: [f32; NUM_FDN_CHANNELS],
    fdn_hp_lp: [f32; NUM_FDN_CHANNELS],
    lfo_a: QuadLfo,
    lfo_b: QuadLfo,
    shimmer: OctaveShimmer,
    duck_env: f32,
    duck_att_coeff: f32,
    duck_rel_coeff: f32,
    was_active: bool,
    cache_valid: bool,
    cached_amt: f32,
    cached_mode: BloomMode,
    cached_profile: ModeProfile,
}

impl Bloom {
    /// Creates a new `Bloom` processor and pre-allocates buffers for 48 kHz.
    pub fn new() -> Self {
        let mut instance = Self {
            sample_rate: 48_000.0,
            pre_delay: [RingDelay::new(), RingDelay::new()],
            pre_tap_samples: [144, 192],
            allpass: [
                [AllpassStage::new(), AllpassStage::new()],
                [AllpassStage::new(), AllpassStage::new()],
            ],
            fdn_delays: FdnDelayBank::new(),
            fdn_base_samples: FDN_BASE_DELAYS_48K,
            fdn_lp: [0.0; NUM_FDN_CHANNELS],
            fdn_hp_lp: [0.0; NUM_FDN_CHANNELS],
            lfo_a: QuadLfo::new(0.47, 48_000.0, 0.0),
            lfo_b: QuadLfo::new(0.67, 48_000.0, 0.7),
            shimmer: OctaveShimmer::new(),
            duck_env: 0.0,
            duck_att_coeff: 0.002,
            duck_rel_coeff: 0.0001,
            was_active: false,
            cache_valid: false,
            cached_amt: -1.0,
            cached_mode: BloomMode::Room,
            cached_profile: ModeProfile {
                delay_scale: 0.42,
                pre_delay_samples: [192, 199],
                stereo_diff_fb: 0.0,
                allpass_g: 0.52,
                mod_depth: 1.2,
                fb_gain: 0.28,
                lp_coeff: 0.5,
                hp_coeff: 0.01,
                shimmer_blend: 0.0,
                shimmer_lp_coeff: 1.0,
                duck_strength: 0.0,
                wet_level: 0.25,
            },
        };
        instance.prepare(48_000.0);
        instance
    }

    /// Pre-allocates all delay, allpass, FDN, and pitch-shifter buffers for `sample_rate`.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        self.sample_rate = sr;
        let rate_scale = sr / 48_000.0;

        // Stereo pre-delay / Smile delay diffusion up to ~90 ms.
        let max_pre = (0.095 * sr).ceil() as usize;
        self.pre_delay[0].resize(max_pre);
        self.pre_delay[1].resize(max_pre);
        self.pre_tap_samples = [
            (0.043 * sr).round().max(8.0) as usize,
            (0.067 * sr).round().max(12.0) as usize,
        ];

        for ch in 0..2 {
            for stage in 0..2 {
                let len = (ALLPASS_BASE_DELAYS_48K[ch][stage] * rate_scale)
                    .round()
                    .max(8.0) as usize;
                self.allpass[ch][stage].prepare(len);
            }
        }

        let mut max_fdn_len = 16_usize;
        for (i, base) in FDN_BASE_DELAYS_48K.iter().enumerate() {
            let scaled = (*base * rate_scale).round().max(16.0);
            self.fdn_base_samples[i] = scaled;
            max_fdn_len = max_fdn_len.max(scaled as usize);
        }
        // Extra headroom for fractional interpolation and modulation depth.
        self.fdn_delays.resize(max_fdn_len + 32);

        self.lfo_a = QuadLfo::new(0.47, sr, 0.0);
        self.lfo_b = QuadLfo::new(0.67, sr, 0.7);
        self.shimmer.prepare(sr);

        self.duck_att_coeff = one_pole_time_coeff(8.0, sr);
        self.duck_rel_coeff = one_pole_time_coeff(165.0, sr);
        self.reset();
    }

    /// Clears all internal delay lines, filters, and envelopes without reallocating.
    pub fn reset(&mut self) {
        self.pre_delay[0].clear();
        self.pre_delay[1].clear();
        for ch in &mut self.allpass {
            for stage in ch {
                stage.reset();
            }
        }
        self.fdn_delays.clear();
        self.fdn_lp = [0.0; NUM_FDN_CHANNELS];
        self.fdn_hp_lp = [0.0; NUM_FDN_CHANNELS];
        self.shimmer.reset();
        self.duck_env = 0.0;
        self.was_active = false;
        self.cache_valid = false;
        self.cached_amt = -1.0;
    }

    /// Processes a stereo frame through the active `BloomMode` with zero allocations.
    #[inline]
    pub fn process(
        &mut self,
        input: [f32; 2],
        bloom: f32,
        bloom_mix: f32,
        mode: BloomMode,
    ) -> [f32; 2] {
        let amt = sanitize_audio(bloom).clamp(0.0, 1.0);
        let mix = sanitize_audio(bloom_mix).clamp(0.0, 1.0);
        if !self.prepare_active(amt, mix, mode) {
            return input;
        }
        let fade = (amt * 20.0).min(1.0);
        self.process_active_frame::<true, true, true, true>(input, mix, fade)
    }

    #[inline(never)]
    pub(crate) fn process_block(
        &mut self,
        frames: &mut [[f32; 2]],
        bloom: f32,
        bloom_mix: f32,
        mode: BloomMode,
    ) {
        let amt = sanitize_audio(bloom).clamp(0.0, 1.0);
        let mix = sanitize_audio(bloom_mix).clamp(0.0, 1.0);
        if !self.prepare_active(amt, mix, mode) {
            return;
        }
        let fade = (amt * 20.0).min(1.0);
        match mode {
            BloomMode::Room | BloomMode::Hall => {
                self.process_mode_block::<false, false, false>(frames, mix, fade);
            }
            BloomMode::Smile => {
                self.process_mode_block::<true, false, true>(frames, mix, fade);
            }
            BloomMode::Shimmer => {
                self.process_mode_block::<false, true, false>(frames, mix, fade);
            }
        }
        self.flush_block_states();
    }

    #[inline(always)]
    fn process_mode_block<const HAS_DIFF: bool, const HAS_SHIMMER: bool, const HAS_DUCK: bool>(
        &mut self,
        frames: &mut [[f32; 2]],
        mix: f32,
        fade: f32,
    ) {
        let profile = self.cached_profile;
        let mut diff_buf = [[0.0_f32; 2]; 64];
        let mut offset = 0;
        while offset < frames.len() {
            let n = (frames.len() - offset).min(64);
            let chunk = &mut frames[offset..offset + n];

            for (i, frame) in chunk.iter().enumerate() {
                diff_buf[i] = self.process_pre_diffusion::<HAS_DIFF, false>(*frame, &profile);
            }

            for (i, frame) in chunk.iter_mut().enumerate() {
                let dry = *frame;
                let tail = self.process_fdn_step::<HAS_SHIMMER, false>(diff_buf[i], &profile);
                let duck = self.update_duck_gain::<HAS_DUCK, false>(dry, profile.duck_strength);
                let wet_scale = profile.wet_level * fade * duck;
                let wet = [dry[0] + tail[0] * wet_scale, dry[1] + tail[1] * wet_scale];
                *frame = [
                    dry[0] + mix * (wet[0] - dry[0]),
                    dry[1] + mix * (wet[1] - dry[1]),
                ];
            }

            offset += n;
        }
    }

    fn flush_block_states(&mut self) {
        for i in 0..NUM_FDN_CHANNELS {
            self.fdn_lp[i] = flush_subnormal(self.fdn_lp[i]);
            self.fdn_hp_lp[i] = flush_subnormal(self.fdn_hp_lp[i]);
        }
        self.shimmer.lp[0] = flush_subnormal(self.shimmer.lp[0]);
        self.shimmer.lp[1] = flush_subnormal(self.shimmer.lp[1]);
        self.duck_env = flush_subnormal(self.duck_env);
        for ch in &mut self.allpass {
            for stage in ch {
                stage.flush_states();
            }
        }
    }

    #[inline(always)]
    fn prepare_active(&mut self, amt: f32, mix: f32, mode: BloomMode) -> bool {
        if amt <= BYPASS_THRESHOLD || mix <= BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return false;
        }
        self.was_active = true;

        if !self.cache_valid || (amt - self.cached_amt).abs() > 1e-4 || mode != self.cached_mode {
            self.cached_profile = self.mode_profile(mode, amt);
            self.cached_amt = amt;
            self.cached_mode = mode;
            self.cache_valid = true;
        }
        true
    }

    #[inline(always)]
    fn process_active_frame<
        const HAS_DIFF: bool,
        const HAS_SHIMMER: bool,
        const HAS_DUCK: bool,
        const FLUSH: bool,
    >(
        &mut self,
        input: [f32; 2],
        mix: f32,
        fade: f32,
    ) -> [f32; 2] {
        let in_l = if FLUSH {
            sanitize_audio(input[0])
        } else {
            input[0]
        };
        let in_r = if FLUSH {
            sanitize_audio(input[1])
        } else {
            input[1]
        };
        let profile = self.cached_profile;

        let diffused = self.process_pre_diffusion::<HAS_DIFF, FLUSH>([in_l, in_r], &profile);
        let tail = self.process_fdn_step::<HAS_SHIMMER, FLUSH>(diffused, &profile);
        let duck = self.update_duck_gain::<HAS_DUCK, FLUSH>([in_l, in_r], profile.duck_strength);

        let wet_scale = profile.wet_level * fade * duck;
        let wet = [in_l + tail[0] * wet_scale, in_r + tail[1] * wet_scale];

        [in_l + mix * (wet[0] - in_l), in_r + mix * (wet[1] - in_r)]
    }

    /// Returns `true` if any internal filter, envelope, or delay element is subnormal.
    pub fn has_subnormals(&self) -> bool {
        let scalar_sub = self.fdn_lp.iter().any(|v| v.is_subnormal())
            || self.fdn_hp_lp.iter().any(|v| v.is_subnormal())
            || self.duck_env.is_subnormal();
        if scalar_sub || self.shimmer.has_subnormals() {
            return true;
        }
        if self.pre_delay.iter().any(RingDelay::has_subnormals) || self.fdn_delays.has_subnormals()
        {
            return true;
        }
        self.allpass
            .iter()
            .flatten()
            .any(|stage| stage.delay.has_subnormals())
    }

    /// Returns the maximum absolute magnitude across all internal buffers and scalar states.
    pub fn max_state(&self) -> f32 {
        let mut m = self
            .duck_env
            .abs()
            .max(self.shimmer.max_abs())
            .max(self.fdn_delays.max_abs());
        for &v in self.fdn_lp.iter().chain(self.fdn_hp_lp.iter()) {
            m = m.max(v.abs());
        }
        for d in &self.pre_delay {
            m = m.max(d.max_abs());
        }
        for stage in self.allpass.iter().flatten() {
            m = m.max(stage.delay.max_abs());
        }
        m
    }

    /// Exposes scalar filter and envelope states for `DSP-01` subnormal verification.
    pub fn state_values(&self) -> [f32; 19] {
        let mut out = [0.0_f32; 19];
        out[..8].copy_from_slice(&self.fdn_lp);
        out[8..16].copy_from_slice(&self.fdn_hp_lp);
        out[16] = self.shimmer.lp[0];
        out[17] = self.shimmer.lp[1];
        out[18] = self.duck_env;
        out
    }

    fn mode_profile(&self, mode: BloomMode, amt: f32) -> ModeProfile {
        let sr = self.sample_rate;
        let mod_scale = sr / 48_000.0;
        let pre_short = (0.004 * sr).round().max(1.0) as usize;
        let pre_hall = (0.018 * sr).round().max(2.0) as usize;
        let pre_shim = (0.022 * sr).round().max(2.0) as usize;

        match mode {
            BloomMode::Room => ModeProfile {
                delay_scale: 0.42,
                pre_delay_samples: [pre_short, pre_short + 7],
                stereo_diff_fb: 0.0,
                allpass_g: 0.52,
                mod_depth: 1.2 * mod_scale,
                fb_gain: 0.28 + 0.50 * amt,
                lp_coeff: one_pole_freq_coeff(8800.0 - 4200.0 * amt, sr),
                hp_coeff: one_pole_freq_coeff(140.0, sr),
                shimmer_blend: 0.0,
                shimmer_lp_coeff: 1.0,
                duck_strength: 0.0,
                wet_level: 0.25 + 0.45 * amt,
            },
            BloomMode::Hall => ModeProfile {
                delay_scale: 1.0,
                pre_delay_samples: [pre_hall, pre_hall + 19],
                stereo_diff_fb: 0.0,
                allpass_g: 0.58,
                mod_depth: 8.5 * mod_scale,
                fb_gain: 0.36 + 0.41 * amt,
                lp_coeff: one_pole_freq_coeff(5800.0 - 2700.0 * amt, sr),
                hp_coeff: one_pole_freq_coeff(115.0, sr),
                shimmer_blend: 0.0,
                shimmer_lp_coeff: 1.0,
                duck_strength: 0.0,
                wet_level: 0.28 + 0.52 * amt,
            },
            BloomMode::Smile => ModeProfile {
                delay_scale: 0.94,
                pre_delay_samples: self.pre_tap_samples,
                stereo_diff_fb: 0.22,
                allpass_g: 0.60,
                mod_depth: 9.5 * mod_scale,
                fb_gain: 0.40 + 0.37 * amt,
                lp_coeff: one_pole_freq_coeff(9200.0 - 1800.0 * amt, sr),
                hp_coeff: one_pole_freq_coeff(280.0 + 240.0 * amt, sr),
                shimmer_blend: 0.0,
                shimmer_lp_coeff: 1.0,
                duck_strength: 0.40 + 0.60 * amt,
                wet_level: 0.32 + 0.62 * amt,
            },
            BloomMode::Shimmer => ModeProfile {
                delay_scale: 1.0,
                pre_delay_samples: [pre_shim, pre_shim + 23],
                stereo_diff_fb: 0.0,
                allpass_g: 0.60,
                mod_depth: 10.0 * mod_scale,
                fb_gain: 0.36 + 0.38 * amt, // Strictly <= 0.74 < 0.86
                lp_coeff: one_pole_freq_coeff(5600.0 - 1800.0 * amt, sr),
                hp_coeff: one_pole_freq_coeff(180.0, sr),
                shimmer_blend: 0.35 + 0.35 * amt,
                shimmer_lp_coeff: one_pole_freq_coeff(6200.0, sr),
                duck_strength: 0.0,
                wet_level: 0.28 + 0.56 * amt,
            },
        }
    }

    #[inline(always)]
    fn process_pre_diffusion<const HAS_DIFF: bool, const FLUSH: bool>(
        &mut self,
        input: [f32; 2],
        profile: &ModeProfile,
    ) -> [f32; 2] {
        let tap_l = self.pre_delay[0].read_int(profile.pre_delay_samples[0]);
        let tap_r = self.pre_delay[1].read_int(profile.pre_delay_samples[1]);

        if HAS_DIFF && profile.stereo_diff_fb > 0.0 {
            self.pre_delay[0].push::<FLUSH>(input[0] + profile.stereo_diff_fb * tap_r);
            self.pre_delay[1].push::<FLUSH>(input[1] + profile.stereo_diff_fb * tap_l);
            let d_l = 0.5 * input[0] + 0.7 * tap_l;
            let d_r = 0.5 * input[1] + 0.7 * tap_r;
            let ap_l0 = self.allpass[0][0].process::<FLUSH>(d_l, profile.allpass_g);
            let ap_l = self.allpass[0][1].process::<FLUSH>(ap_l0, profile.allpass_g);
            let ap_r0 = self.allpass[1][0].process::<FLUSH>(d_r, profile.allpass_g);
            let ap_r = self.allpass[1][1].process::<FLUSH>(ap_r0, profile.allpass_g);
            [ap_l, ap_r]
        } else {
            self.pre_delay[0].push::<FLUSH>(input[0]);
            self.pre_delay[1].push::<FLUSH>(input[1]);
            let ap_l0 = self.allpass[0][0].process::<FLUSH>(tap_l, profile.allpass_g);
            let ap_l = self.allpass[0][1].process::<FLUSH>(ap_l0, profile.allpass_g);
            let ap_r0 = self.allpass[1][0].process::<FLUSH>(tap_r, profile.allpass_g);
            let ap_r = self.allpass[1][1].process::<FLUSH>(ap_r0, profile.allpass_g);
            [ap_l, ap_r]
        }
    }

    #[inline(always)]
    fn process_fdn_step<const HAS_SHIMMER: bool, const FLUSH: bool>(
        &mut self,
        diffused: [f32; 2],
        profile: &ModeProfile,
    ) -> [f32; 2] {
        let (sin_a, cos_a) = self.lfo_a.advance();
        let (sin_b, cos_b) = self.lfo_b.advance();
        let mods = [sin_a, cos_a, -sin_a, -cos_a, sin_b, cos_b, -sin_b, -cos_b];

        let mut delay_lens = [0.0_f32; NUM_FDN_CHANNELS];
        for i in 0..NUM_FDN_CHANNELS {
            delay_lens[i] =
                self.fdn_base_samples[i] * profile.delay_scale + profile.mod_depth * mods[i];
        }
        let tap_out = self.fdn_delays.read_linear_all(delay_lens);

        let mixed = hadamard8(tap_out);

        let mut damped = [0.0_f32; NUM_FDN_CHANNELS];
        for i in 0..NUM_FDN_CHANNELS {
            let next_lp = self.fdn_lp[i] + profile.lp_coeff * (mixed[i] - self.fdn_lp[i]);
            let lp = if FLUSH {
                flush_subnormal(next_lp)
            } else {
                next_lp
            };
            self.fdn_lp[i] = lp;
            let next_hp = self.fdn_hp_lp[i] + profile.hp_coeff * (lp - self.fdn_hp_lp[i]);
            let hp_lp = if FLUSH {
                flush_subnormal(next_hp)
            } else {
                next_hp
            };
            self.fdn_hp_lp[i] = hp_lp;
            damped[i] = lp - hp_lp;
        }

        let fb_vec = if HAS_SHIMMER {
            self.apply_shimmer_feedback::<FLUSH>(damped, profile)
        } else {
            damped
        };

        // Inject stereo input evenly across even (L) and odd (R) FDN channels.
        let in_l = diffused[0] * 0.5;
        let in_r = diffused[1] * 0.5;
        let g = profile.fb_gain;
        self.fdn_delays.push::<FLUSH>([
            in_l + g * fb_vec[0],
            in_r + g * fb_vec[1],
            in_l + g * fb_vec[2],
            in_r + g * fb_vec[3],
            in_l + g * fb_vec[4],
            in_r + g * fb_vec[5],
            in_l + g * fb_vec[6],
            in_r + g * fb_vec[7],
        ]);

        let wet_l = 0.5 * (tap_out[0] - tap_out[2] + tap_out[4] - tap_out[6]);
        let wet_r = 0.5 * (tap_out[1] - tap_out[3] + tap_out[5] - tap_out[7]);
        [wet_l, wet_r]
    }

    #[inline(always)]
    fn apply_shimmer_feedback<const FLUSH: bool>(
        &mut self,
        damped: [f32; NUM_FDN_CHANNELS],
        profile: &ModeProfile,
    ) -> [f32; NUM_FDN_CHANNELS] {
        if profile.shimmer_blend <= 0.0 {
            return damped;
        }

        let sh_in = [
            0.5 * (damped[0] + damped[2] + damped[4] + damped[6]),
            0.5 * (damped[1] + damped[3] + damped[5] + damped[7]),
        ];
        let sh_out = self
            .shimmer
            .process::<FLUSH>(sh_in, profile.shimmer_lp_coeff);

        let s = profile.shimmer_blend;
        let inv_s = 1.0 - s;
        let sh_l = 0.5 * sh_out[0];
        let sh_r = 0.5 * sh_out[1];
        let sh_pat = [sh_l, sh_r, sh_l, -sh_r, -sh_l, -sh_r, -sh_l, sh_r];

        let mut out = [0.0_f32; NUM_FDN_CHANNELS];
        for i in 0..NUM_FDN_CHANNELS {
            out[i] = inv_s * damped[i] + s * sh_pat[i];
        }
        out
    }

    #[inline(always)]
    fn update_duck_gain<const HAS_DUCK: bool, const FLUSH: bool>(
        &mut self,
        input: [f32; 2],
        strength: f32,
    ) -> f32 {
        let level = input[0].abs().max(input[1].abs());
        let coeff = if level > self.duck_env {
            self.duck_att_coeff
        } else {
            self.duck_rel_coeff
        };
        let next = self.duck_env + coeff * (level - self.duck_env);
        self.duck_env = if FLUSH { flush_subnormal(next) } else { next };
        if !HAS_DUCK || strength <= 0.0 {
            return 1.0;
        }
        1.0 / (1.0 + 4.5 * self.duck_env * strength)
    }
}

impl Default for Bloom {
    fn default() -> Self {
        Self::new()
    }
}

/// Orthogonal 8x8 Walsh-Hadamard transform (`||y||_2 == ||x||_2`).
#[inline(always)]
fn hadamard8(x: [f32; 8]) -> [f32; 8] {
    let a0 = x[0] + x[1];
    let a1 = x[0] - x[1];
    let a2 = x[2] + x[3];
    let a3 = x[2] - x[3];
    let a4 = x[4] + x[5];
    let a5 = x[4] - x[5];
    let a6 = x[6] + x[7];
    let a7 = x[6] - x[7];

    let b0 = a0 + a2;
    let b1 = a1 + a3;
    let b2 = a0 - a2;
    let b3 = a1 - a3;
    let b4 = a4 + a6;
    let b5 = a5 + a7;
    let b6 = a4 - a6;
    let b7 = a5 - a7;

    [
        (b0 + b4) * INV_SQRT_8,
        (b1 + b5) * INV_SQRT_8,
        (b2 + b6) * INV_SQRT_8,
        (b3 + b7) * INV_SQRT_8,
        (b0 - b4) * INV_SQRT_8,
        (b1 - b5) * INV_SQRT_8,
        (b2 - b6) * INV_SQRT_8,
        (b3 - b7) * INV_SQRT_8,
    ]
}

#[inline]
fn one_pole_freq_coeff(cutoff_hz: f32, sample_rate: f32) -> f32 {
    let fc = cutoff_hz.clamp(20.0, sample_rate * 0.45);
    (1.0 - (-TAU * fc / sample_rate).exp()).clamp(0.001, 0.99)
}

#[inline]
fn one_pole_time_coeff(time_ms: f32, sample_rate: f32) -> f32 {
    let samples = (time_ms.max(0.1) * 0.001) * sample_rate;
    (1.0 - (-1.0 / samples).exp()).clamp(1e-6, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        if samples.is_empty() {
            return 0.0;
        }
        let sum_sq: f32 = samples.iter().map(|&x| x * x).sum();
        (sum_sq / samples.len() as f32).sqrt()
    }

    fn dft_mag(samples: &[f32], freq_hz: f32, sample_rate: f32) -> f32 {
        let n = samples.len() as f64;
        let mut re = 0.0_f64;
        let mut im = 0.0_f64;
        for (i, &x) in samples.iter().enumerate() {
            let angle = (TAU as f64) * (freq_hz as f64) * (i as f64) / (sample_rate as f64);
            re += (x as f64) * angle.cos();
            im -= (x as f64) * angle.sin();
        }
        ((re * re + im * im).sqrt() * 2.0 / n) as f32
    }

    #[test]
    fn bypass_is_bit_exact_and_resets_when_deactivated() {
        let mut bloom = Bloom::new();
        bloom.prepare(48_000.0);

        // Excite reverb first so internal states are non-zero.
        let _ = bloom.process([0.8, -0.8], 0.8, 1.0, BloomMode::Hall);
        assert!(bloom.max_state() > 0.0);

        // Dropping bloom <= 0.001 resets state and returns exact input.
        let out = bloom.process([0.25, -0.5], 0.001, 1.0, BloomMode::Hall);
        assert_eq!(out, [0.25, -0.5]);
        assert_eq!(bloom.max_state(), 0.0);

        // Re-excite, then drop mix <= 0.001.
        let _ = bloom.process([0.8, -0.8], 0.8, 1.0, BloomMode::Room);
        assert!(bloom.max_state() > 0.0);
        let out_mix = bloom.process([-0.125, 0.375], 0.8, 0.001, BloomMode::Room);
        assert_eq!(out_mix, [-0.125, 0.375]);
        assert_eq!(bloom.max_state(), 0.0);
    }

    #[test]
    fn all_modes_produce_decaying_impulse_tails() {
        let sr = 48_000.0;
        let total_len = (1.5 * sr) as usize;
        let mut late_rms_by_mode = [0.0_f32; 4];

        for (idx, &mode) in [
            BloomMode::Room,
            BloomMode::Hall,
            BloomMode::Smile,
            BloomMode::Shimmer,
        ]
        .iter()
        .enumerate()
        {
            let mut bloom = Bloom::new();
            bloom.prepare(sr);

            let mut tail_l = Vec::with_capacity(total_len);
            let mut tail_r = Vec::with_capacity(total_len);
            for i in 0..total_len {
                let x = if i == 0 { [0.9, 0.9] } else { [0.0, 0.0] };
                let y = bloom.process(x, 0.85, 1.0, mode);
                tail_l.push(y[0]);
                tail_r.push(y[1]);
            }

            let early_rms = rms(&tail_l[1000..12_000]);
            let late_rms = rms(&tail_l[24_000..48_000]);
            let end_rms = rms(&tail_l[total_len - 4096..]);

            assert!(
                early_rms > 1e-3,
                "{mode:?}: expected audible early tail (rms={early_rms:e})"
            );
            assert!(
                end_rms < early_rms * 0.25,
                "{mode:?}: tail did not decay properly (early={early_rms:e}, end={end_rms:e})"
            );

            // Stereo decorrelation: L and R tails should differ due to asymmetric taps/LFO.
            let diff_rms = rms(&tail_l[2000..16_000]
                .iter()
                .zip(tail_r[2000..16_000].iter())
                .map(|(a, b)| a - b)
                .collect::<Vec<_>>());
            assert!(
                diff_rms > early_rms * 0.1,
                "{mode:?}: expected stereo decorrelated tail"
            );

            late_rms_by_mode[idx] = late_rms;
        }

        // Room should decay tighter (less late tail energy) than Hall.
        assert!(
            late_rms_by_mode[0] < late_rms_by_mode[1],
            "expected Room late tail ({:e}) < Hall ({:e})",
            late_rms_by_mode[0],
            late_rms_by_mode[1]
        );
    }

    #[test]
    fn shimmer_generates_octave_content() {
        let sr = 48_000.0;
        let active_len = (0.45 * sr) as usize;
        let tail_len = (0.35 * sr) as usize;

        let run_sine = |mode: BloomMode| -> (f32, f32) {
            let mut bloom = Bloom::new();
            bloom.prepare(sr);
            for i in 0..active_len {
                let s = 0.5 * (TAU * 440.0 * i as f32 / sr).sin();
                let _ = bloom.process([s, s], 0.9, 1.0, mode);
            }
            let mut tail = Vec::with_capacity(tail_len);
            for _ in 0..tail_len {
                let y = bloom.process([0.0, 0.0], 0.9, 1.0, mode);
                tail.push(y[0]);
            }
            (dft_mag(&tail, 440.0, sr), dft_mag(&tail, 880.0, sr))
        };

        let (_, hall_oct) = run_sine(BloomMode::Hall);
        let (shim_fund, shim_oct) = run_sine(BloomMode::Shimmer);

        assert!(
            shim_oct > hall_oct * 5.0 && shim_oct > shim_fund * 0.08,
            "shimmer missing +12 st octave energy (shim_oct={shim_oct:e}, shim_fund={shim_fund:e}, hall_oct={hall_oct:e})"
        );
    }

    #[test]
    fn smile_ducks_tail_during_loud_input() {
        let sr = 48_000.0;
        let burst_len = (0.04 * sr) as usize;
        let settle_len = (0.04 * sr) as usize;
        let measure_len = (0.10 * sr) as usize;

        let run_case = |sidechain_tone: bool| -> f32 {
            let mut bloom = Bloom::new();
            bloom.prepare(sr);

            // Excite Smile tail with a 2 kHz tone burst.
            for i in 0..burst_len {
                let s = 0.6 * (TAU * 2000.0 * i as f32 / sr).sin();
                let _ = bloom.process([s, s], 0.9, 1.0, BloomMode::Smile);
            }

            // Follow with either silence or a loud 70 Hz tone (attenuated by Smile's HPF),
            // let the burst envelope settle, then measure the remaining 2 kHz reverb tail.
            let mut wet_tail = Vec::with_capacity(measure_len);
            for i in 0..(settle_len + measure_len) {
                let sc = if sidechain_tone {
                    0.8 * (TAU * 70.0 * i as f32 / sr).sin()
                } else {
                    0.0
                };
                let y = bloom.process([sc, sc], 0.9, 1.0, BloomMode::Smile);
                if i >= settle_len {
                    wet_tail.push(y[0] - sc);
                }
            }
            dft_mag(&wet_tail, 2000.0, sr)
        };

        let tail_unducked = run_case(false);
        let tail_ducked = run_case(true);
        assert!(
            tail_ducked < tail_unducked * 0.6,
            "expected Smile sidechain ducking (unducked={tail_unducked:e}, ducked={tail_ducked:e})"
        );
    }

    #[test]
    fn extreme_inputs_produce_finite_bounded_output() {
        let sr = 48_000.0;
        for &mode in &[
            BloomMode::Room,
            BloomMode::Hall,
            BloomMode::Smile,
            BloomMode::Shimmer,
        ] {
            let mut bloom = Bloom::new();
            bloom.prepare(sr);

            for i in 0..2048 {
                let l = match i % 5 {
                    0 => 10.0,
                    1 => -10.0,
                    2 => 1e-30,
                    3 => f32::NAN,
                    _ => f32::INFINITY,
                };
                let r = if i % 2 == 0 { -10.0 } else { 10.0 };
                let out = bloom.process([l, r], 1.0, 1.0, mode);
                assert!(
                    out[0].is_finite() && out[1].is_finite(),
                    "{mode:?}: non-finite output at {i}"
                );
                assert!(
                    out[0].abs() <= 25.0 && out[1].abs() <= 25.0,
                    "{mode:?}: output exploded at {i}: {out:?}"
                );
            }
        }
    }

    #[test]
    fn zero_subnormals_and_silence_convergence_all_modes() {
        let sr = 48_000.0;
        let active_len = (0.25 * sr) as usize;
        let zero_len = (2.8 * sr) as usize;

        for &mode in &[
            BloomMode::Room,
            BloomMode::Hall,
            BloomMode::Smile,
            BloomMode::Shimmer,
        ] {
            let mut bloom = Bloom::new();
            bloom.prepare(sr);

            for i in 0..active_len {
                let s = 0.5 * (TAU * 1000.0 * i as f32 / sr).sin() + if i == 0 { 0.4 } else { 0.0 };
                let _ = bloom.process([s, s], 1.0, 1.0, mode);
            }

            let mut max_tail = 0.0_f32;
            let tail_window_start = zero_len - 512;
            for i in 0..zero_len {
                let y = bloom.process([0.0, 0.0], 1.0, 1.0, mode);
                if i >= tail_window_start {
                    max_tail = max_tail.max(y[0].abs()).max(y[1].abs());
                }
            }

            assert!(
                !bloom.has_subnormals(),
                "{mode:?}: subnormal detected in internal buffers/states"
            );
            for v in bloom.state_values() {
                assert!(!v.is_subnormal(), "{mode:?}: scalar state subnormal: {v:e}");
            }
            assert!(
                max_tail <= 1e-6,
                "{mode:?}: tail did not converge to <= 1e-6 after 2.8s (max_tail={max_tail:e})"
            );
        }
    }
}
