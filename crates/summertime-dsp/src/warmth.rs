//! Warmth module: 2x polyphase IIR oversampling, asymmetric tape saturation,
//! DC blocker, RMS-calibrated auto-gain, and automatic zero-CPU bypass.

use core::f32::consts::PI;

use crate::denormal::flush_subnormal;

/// 9th-order elliptic half-band allpass coefficients (passband flat to 0.4*Fs_1x, >70 dB stopband).
const A0_COEFFS: [f32; 2] = [0.079_866_43, 0.545_323_65];
const A1_COEFFS: [f32; 2] = [0.283_829_34, 0.834_411_9];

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
        let y = flush_subnormal(x - self.dc_x1 + r * self.dc_y1);
        self.dc_x1 = x;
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

/// Tape-style asymmetric saturation module with 2x oversampling and auto-gain.
#[derive(Debug, Clone)]
pub struct Warmth {
    channels: [WarmthChannel; 2],
    dc_r: f32,
    was_active: bool,
}

impl Warmth {
    const BYPASS_THRESHOLD: f32 = 0.001;

    /// Creates a new `Warmth` processor.
    pub fn new() -> Self {
        Self {
            channels: [WarmthChannel::default(); 2],
            dc_r: 0.999,
            was_active: false,
        }
    }

    /// Configures coefficients for the given host sample rate.
    pub fn prepare(&mut self, sample_rate: f32) {
        let sr_2x = (sample_rate.max(8000.0)) * 2.0;
        self.dc_r = (1.0 - (2.0 * PI * 10.0 / sr_2x)).clamp(0.95, 0.9999);
        self.reset();
    }

    /// Resets all filter and DC-blocker states.
    pub fn reset(&mut self) {
        self.channels[0].reset();
        self.channels[1].reset();
        self.was_active = false;
    }

    /// Processes a stereo frame; bypasses oversampling when `warmth <= 0.001`.
    #[inline]
    pub fn process(&mut self, input: [f32; 2], warmth: f32) -> [f32; 2] {
        let w = warmth.clamp(0.0, 1.0);
        if w <= Self::BYPASS_THRESHOLD {
            if self.was_active {
                self.reset();
            }
            return input;
        }
        self.was_active = true;

        let drive = 1.0 + 1.6 * w.powf(1.15);
        let bias = 0.22 * w;
        let bias_tanh = bias.tanh();
        let sat_gain = 1.0 / (1.0 + 0.56 * (drive - 1.0));
        let blend = 0.80 * (w / 0.05).min(1.0);
        let dc_r = self.dc_r;

        [
            Self::process_ch(
                &mut self.channels[0],
                input[0],
                drive,
                bias,
                bias_tanh,
                sat_gain,
                blend,
                dc_r,
            ),
            Self::process_ch(
                &mut self.channels[1],
                input[1],
                drive,
                bias,
                bias_tanh,
                sat_gain,
                blend,
                dc_r,
            ),
        ]
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn process_ch(
        ch: &mut WarmthChannel,
        x: f32,
        drive: f32,
        bias: f32,
        bias_tanh: f32,
        sat_gain: f32,
        blend: f32,
        dc_r: f32,
    ) -> f32 {
        // 2x polyphase IIR upsample
        let u0 = ch.up_a0.process(x, A0_COEFFS);
        let u1 = ch.up_a1.process(x, A1_COEFFS);

        // Asymmetric waveshaper + DC blocker at 2x rate
        let s0 = Self::shape(u0, drive, bias, bias_tanh, sat_gain, blend);
        let s1 = Self::shape(u1, drive, bias, bias_tanh, sat_gain, blend);
        let d0 = ch.dc_block(s0, dc_r);
        let d1 = ch.dc_block(s1, dc_r);

        // 2x polyphase IIR downsample: 0.5 * (A0(d1) + A1(d0))
        0.5 * (ch.dn_a0.process(d1, A0_COEFFS) + ch.dn_a1.process(d0, A1_COEFFS))
    }

    #[inline(always)]
    fn shape(x: f32, drive: f32, bias: f32, bias_tanh: f32, sat_gain: f32, blend: f32) -> f32 {
        let saturated = ((drive * x + bias).tanh() - bias_tanh) * sat_gain;
        x + blend * (saturated - x)
    }

    /// Exposes internal IIR and DC-blocker states for subnormal verification tests.
    pub fn state_values(&self) -> [f32; 20] {
        let a = self.channels[0].state_values();
        let b = self.channels[1].state_values();
        let mut out = [0.0; 20];
        out[..10].copy_from_slice(&a);
        out[10..].copy_from_slice(&b);
        out
    }
}

impl Default for Warmth {
    fn default() -> Self {
        Self::new()
    }
}
