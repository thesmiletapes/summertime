//! Noise module: 100% procedural stereo Tape & Vinyl atmosphere generator
//! modulated by a sidechain envelope follower on the dry input signal.

use core::f32::consts::PI;

use crate::denormal::{flush_subnormal, sanitize_audio};

/// Character mode for the procedural noise floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoiseMode {
    /// Warm filtered pink/brownish tape hiss without vinyl crackles.
    #[default]
    Tape,
    /// Warm tape floor plus subtle filtered micro-dust crackles.
    Vinyl,
}

#[derive(Debug, Clone, Copy)]
struct NoiseChannel {
    rng: u32,
    b0: f32,
    b1: f32,
    b2: f32,
    lp: f32,
    hp_x1: f32,
    hp_y1: f32,
    crackle_env: f32,
}

impl NoiseChannel {
    fn new(seed: u32) -> Self {
        Self {
            rng: seed,
            b0: 0.0,
            b1: 0.0,
            b2: 0.0,
            lp: 0.0,
            hp_x1: 0.0,
            hp_y1: 0.0,
            crackle_env: 0.0,
        }
    }

    fn reset_filters(&mut self) {
        self.b0 = 0.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.lp = 0.0;
        self.hp_x1 = 0.0;
        self.hp_y1 = 0.0;
        self.crackle_env = 0.0;
    }

    #[inline(always)]
    fn next_u32(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    #[inline(always)]
    fn next_white(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32 * (1.0 / 8_388_608.0)) - 1.0
    }

    #[inline(always)]
    fn next_unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    #[inline(always)]
    fn next_sample(
        &mut self,
        mode: NoiseMode,
        lp_coeff: f32,
        hp_r: f32,
        crackle_prob: f32,
        crackle_decay: f32,
    ) -> f32 {
        // Paul Kellet economy pink noise approximation.
        let white = self.next_white();
        self.b0 = flush_subnormal(0.997_65 * self.b0 + white * 0.099_046);
        self.b1 = flush_subnormal(0.963_00 * self.b1 + white * 0.296_516_4);
        self.b2 = flush_subnormal(0.570_00 * self.b2 + white * 1.052_691_3);
        let pink = (self.b0 + self.b1 + self.b2 + white * 0.1848) * 0.14;

        let mut raw = pink;
        if mode == NoiseMode::Vinyl {
            if self.next_unit() < crackle_prob {
                let sign = if self.next_unit() < 0.5 { -1.0 } else { 1.0 };
                let amp = 0.07 + 0.16 * self.next_unit();
                self.crackle_env += sign * amp;
            }
            raw += self.crackle_env;
            self.crackle_env = flush_subnormal(self.crackle_env * crackle_decay);
        } else {
            self.crackle_env = 0.0;
        }

        // Gentle tape/vinyl tone shaping (~110 Hz HPF + ~6-7 kHz LPF).
        let hp = flush_subnormal(raw - self.hp_x1 + hp_r * self.hp_y1);
        self.hp_x1 = raw;
        self.hp_y1 = hp;
        self.lp = flush_subnormal(self.lp + lp_coeff * (hp - self.lp));
        self.lp
    }

    fn state_values(&self) -> [f32; 7] {
        [
            self.b0,
            self.b1,
            self.b2,
            self.lp,
            self.hp_x1,
            self.hp_y1,
            self.crackle_env,
        ]
    }
}

/// Procedural stereo noise generator with input envelope follower.
#[derive(Debug, Clone)]
pub struct Noise {
    channels: [NoiseChannel; 2],
    envelope: f32,
    attack_coeff: f32,
    release_coeff: f32,
    tape_lp_coeff: f32,
    vinyl_lp_coeff: f32,
    hp_r: f32,
    crackle_prob: f32,
    crackle_decay: f32,
    was_active: bool,
}

impl Noise {
    const BYPASS_THRESHOLD: f32 = 0.001;
    const ENV_SILENCE_FLOOR: f32 = 1e-7;

    /// Creates a new `Noise` processor with decorrelated stereo PRNG seeds.
    pub fn new() -> Self {
        Self {
            channels: [
                NoiseChannel::new(0x1357_9BDF),
                NoiseChannel::new(0x2468_ACE1),
            ],
            envelope: 0.0,
            attack_coeff: 0.01,
            release_coeff: 0.001,
            tape_lp_coeff: 0.5,
            vinyl_lp_coeff: 0.4,
            hp_r: 0.985,
            crackle_prob: 0.0001,
            crackle_decay: 0.96,
            was_active: false,
        }
    }

    /// Configures time constants and noise-shaping filters for `sample_rate`.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8000.0);
        self.attack_coeff = 1.0 - (-1.0 / (0.015 * sr)).exp();
        self.release_coeff = 1.0 - (-1.0 / (0.065 * sr)).exp();
        self.tape_lp_coeff = (1.0 - (-2.0 * PI * 7000.0 / sr).exp()).clamp(0.05, 0.99);
        self.vinyl_lp_coeff = (1.0 - (-2.0 * PI * 5200.0 / sr).exp()).clamp(0.05, 0.99);
        self.hp_r = (1.0 - (2.0 * PI * 110.0 / sr)).clamp(0.9, 0.999);
        // ~3.5 micro-dust impulses per second per channel.
        self.crackle_prob = (3.5 / sr).clamp(0.0, 0.01);
        self.crackle_decay = (-1.0 / (0.0015 * sr)).exp();
        self.reset();
    }

    /// Resets envelope follower and filter states.
    pub fn reset(&mut self) {
        self.envelope = 0.0;
        self.channels[0].reset_filters();
        self.channels[1].reset_filters();
        self.was_active = false;
    }

    /// Updates envelope from `sidechain_input` and adds noise scaled by `noise_amt` to `wet`.
    /// Returns `(processed_frame, noise_activity_level)`.
    #[inline]
    pub fn process(
        &mut self,
        wet: [f32; 2],
        sidechain_input: [f32; 2],
        noise_amt: f32,
        mode: NoiseMode,
    ) -> ([f32; 2], f32) {
        let amt = noise_amt.clamp(0.0, 1.0);
        if amt <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return (wet, 0.0);
        }
        self.was_active = true;

        // Track sidechain envelope (15 ms attack, 65 ms tau release -> decays in ~300-500 ms).
        let level = sanitize_audio(sidechain_input[0])
            .abs()
            .max(sanitize_audio(sidechain_input[1]).abs());
        let coeff = if level > self.envelope {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.envelope += coeff * (level - self.envelope);
        if self.envelope < Self::ENV_SILENCE_FLOOR {
            self.envelope = 0.0;
        }

        // Smooth breathing curve: ~0.0 at silence, full warmth above ~-12 dBFS.
        let env_gain = (self.envelope * 1.8).min(1.0);
        let gain = 0.06 * amt * env_gain;

        let lp_coeff = match mode {
            NoiseMode::Tape => self.tape_lp_coeff,
            NoiseMode::Vinyl => self.vinyl_lp_coeff,
        };

        let n_l = self.channels[0].next_sample(
            mode,
            lp_coeff,
            self.hp_r,
            self.crackle_prob,
            self.crackle_decay,
        );
        let n_r = self.channels[1].next_sample(
            mode,
            lp_coeff,
            self.hp_r,
            self.crackle_prob,
            self.crackle_decay,
        );

        let out = [wet[0] + n_l * gain, wet[1] + n_r * gain];
        (out, amt * env_gain)
    }

    /// Exposes internal envelope and filter states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 15] {
        let a = self.channels[0].state_values();
        let b = self.channels[1].state_values();
        let mut out = [0.0; 15];
        out[0] = self.envelope;
        out[1..8].copy_from_slice(&a);
        out[8..].copy_from_slice(&b);
        out
    }
}

impl Default for Noise {
    fn default() -> Self {
        Self::new()
    }
}
