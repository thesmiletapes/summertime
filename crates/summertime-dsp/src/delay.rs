//! Preallocated stereo ring buffer with integer and Catmull-Rom fractional reads.

use crate::denormal::sanitize_audio;

/// Power-of-two stereo delay line preallocated during `prepare`.
#[derive(Debug, Clone)]
pub struct StereoDelayLine {
    buffer: Vec<[f32; 2]>,
    mask: usize,
    write_idx: usize,
}

impl StereoDelayLine {
    /// Creates an empty delay line; call `resize` during `prepare`.
    pub fn new() -> Self {
        Self {
            buffer: vec![[0.0, 0.0]; 8],
            mask: 7,
            write_idx: 0,
        }
    }

    /// Allocates storage for at least `min_samples` of delay and clears state.
    pub fn resize(&mut self, min_samples: usize) {
        let cap = (min_samples + 4).max(8).next_power_of_two();
        self.buffer.resize(cap, [0.0, 0.0]);
        self.mask = cap - 1;
        self.clear();
    }

    /// Zeros all delay samples without reallocating.
    pub fn clear(&mut self) {
        self.buffer.fill([0.0, 0.0]);
        self.write_idx = 0;
    }

    /// Maximum safe integer delay supported by the buffer.
    #[inline]
    pub fn max_delay(&self) -> usize {
        self.buffer.len().saturating_sub(4)
    }

    /// Writes one stereo frame into the delay line.
    #[inline(always)]
    pub fn push(&mut self, frame: [f32; 2]) {
        let buf = self.buffer.as_mut_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return;
        }
        buf[self.write_idx & mask] = [sanitize_audio(frame[0]), sanitize_audio(frame[1])];
        self.write_idx = (self.write_idx + 1) & mask;
    }

    /// Reads the stereo sample delayed by `delay_samples` (0 = most recently pushed).
    #[inline(always)]
    pub fn read_int(&self, delay_samples: usize) -> [f32; 2] {
        let buf = self.buffer.as_slice();
        let mask = self.mask;
        if mask >= buf.len() {
            return [0.0, 0.0];
        }
        let d = delay_samples.min(self.max_delay());
        // `write_idx` already points to the next free slot, so most recent is `write_idx - 1`.
        let idx = self.write_idx.wrapping_sub(d + 1) & mask;
        buf[idx]
    }

    /// Reads one channel using 4-point Catmull-Rom cubic interpolation.
    #[inline(always)]
    pub fn read_catmull_rom_channel(&self, channel: usize, delay_samples: f32) -> f32 {
        let buf = self.buffer.as_slice();
        let mask = self.mask;
        if mask >= buf.len() || channel >= 2 {
            return 0.0;
        }
        let max_d = buf.len().saturating_sub(4) as f32;
        let clamped = delay_samples.clamp(1.0, max_d.max(1.0));
        let int_delay = clamped as usize;
        let t = clamped - int_delay as f32;

        // Note: `t` moves toward older samples (`int_delay` -> `int_delay + 1`).
        let i0 = self.write_idx.wrapping_sub(int_delay) & mask;
        let i1 = self.write_idx.wrapping_sub(int_delay + 1) & mask;
        let i2 = self.write_idx.wrapping_sub(int_delay + 2) & mask;
        let i3 = self.write_idx.wrapping_sub(int_delay + 3) & mask;

        let y0 = buf[i0][channel];
        let y1 = buf[i1][channel];
        let y2 = buf[i2][channel];
        let y3 = buf[i3][channel];

        let t2 = t * t;
        let t3 = t2 * t;

        // Standard Catmull-Rom spline evaluating to exact `y1` at `t == 0`.
        0.5 * ((2.0 * y1)
            + (-y0 + y2) * t
            + (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3) * t2
            + (-y0 + 3.0 * y1 - 3.0 * y2 + y3) * t3)
    }
}

impl Default for StereoDelayLine {
    fn default() -> Self {
        Self::new()
    }
}
