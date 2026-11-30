//! Denormal protection (FTZ/DAZ), subnormal flushing, and output safety helpers.

const SUBNORMAL_THRESHOLD: f32 = 1e-20;

/// RAII guard enabling SSE Flush-To-Zero (FTZ) and Denormals-Are-Zero (DAZ).
///
/// Restores the original MXCSR register value on drop.
#[cfg(target_arch = "x86_64")]
pub struct FtzDazGuard {
    saved_mxcsr: u32,
}

#[cfg(target_arch = "x86_64")]
impl FtzDazGuard {
    const FTZ_DAZ_MASK: u32 = 0x8040;

    /// Enables FTZ and DAZ flags in MXCSR for the lifetime of this guard.
    #[inline]
    pub fn new() -> Self {
        let mut saved_mxcsr: u32 = 0;
        // SAFETY: Reading and setting SSE control flags (FTZ/DAZ) in MXCSR on x86_64
        // affects only floating-point denormal behavior on the current thread
        // and is restored on Drop.
        unsafe {
            core::arch::asm!(
                "stmxcsr [{ptr}]",
                ptr = in(reg) &mut saved_mxcsr,
                options(nostack, preserves_flags),
            );
            let new_mxcsr = saved_mxcsr | Self::FTZ_DAZ_MASK;
            core::arch::asm!(
                "ldmxcsr [{ptr}]",
                ptr = in(reg) &new_mxcsr,
                options(nostack, preserves_flags),
            );
        }
        Self { saved_mxcsr }
    }
}

#[cfg(target_arch = "x86_64")]
impl Default for FtzDazGuard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_arch = "x86_64")]
impl Drop for FtzDazGuard {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: Restores the exact MXCSR flags saved in `FtzDazGuard::new`.
        unsafe {
            core::arch::asm!(
                "ldmxcsr [{ptr}]",
                ptr = in(reg) &self.saved_mxcsr,
                options(nostack, preserves_flags),
            );
        }
    }
}

/// RAII guard enabling AArch64 Flush-to-Zero (FZ) in FPCR.
///
/// Restores the original FPCR register value on drop.
#[cfg(target_arch = "aarch64")]
pub struct FtzDazGuard {
    saved_fpcr: u64,
}

#[cfg(target_arch = "aarch64")]
impl FtzDazGuard {
    const FZ_BIT: u64 = 1 << 24;

    /// Enables the FZ flag in FPCR for the lifetime of this guard.
    #[inline]
    pub fn new() -> Self {
        let saved_fpcr: u64;
        // SAFETY: Reading and setting the FZ flag (bit 24) in FPCR on aarch64
        // affects only floating-point denormal behavior on the current thread
        // and is restored on Drop.
        unsafe {
            core::arch::asm!(
                "mrs {0}, fpcr",
                out(reg) saved_fpcr,
                options(nostack, preserves_flags),
            );
            let new_fpcr = saved_fpcr | Self::FZ_BIT;
            core::arch::asm!(
                "msr fpcr, {0}",
                in(reg) new_fpcr,
                options(nostack, preserves_flags),
            );
        }
        Self { saved_fpcr }
    }
}

#[cfg(target_arch = "aarch64")]
impl Default for FtzDazGuard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_arch = "aarch64")]
impl Drop for FtzDazGuard {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: Restores the exact FPCR value saved in `FtzDazGuard::new`.
        unsafe {
            core::arch::asm!(
                "msr fpcr, {0}",
                in(reg) self.saved_fpcr,
                options(nostack, preserves_flags),
            );
        }
    }
}

/// Fallback no-op FTZ/DAZ guard for targets without hardware FTZ.
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
#[derive(Default)]
pub struct FtzDazGuard;

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
impl FtzDazGuard {
    /// Creates a no-op denormal guard.
    #[inline]
    pub fn new() -> Self {
        Self
    }
}

/// Flushes tiny near-zero values (`|v| < 1e-20`) and non-finite numbers to `0.0`.
#[inline(always)]
pub fn flush_subnormal(v: f32) -> f32 {
    if v.is_finite() && v.abs() >= SUBNORMAL_THRESHOLD {
        v
    } else {
        0.0
    }
}

/// Replaces `NaN` and `Inf` audio samples with `0.0`.
#[inline(always)]
pub fn sanitize_audio(v: f32) -> f32 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// Converts decibels to linear amplitude gain.
#[inline(always)]
pub fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db * 0.05)
}

/// Fast C1-continuous Padé `tanh` approximation (clamped at `|x| >= 3.0`).
#[inline(always)]
pub(crate) fn fast_tanh(x: f32) -> f32 {
    let xc = x.clamp(-3.0, 3.0);
    let x2 = xc * xc;
    xc * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// Fast 4-lane C1-continuous Padé `tanh` approximation (clamped at `|x| >= 3.0`).
#[inline(always)]
pub(crate) fn fast_tanh_4(x: [f32; 4]) -> [f32; 4] {
    let x0 = x[0].clamp(-3.0, 3.0);
    let x1 = x[1].clamp(-3.0, 3.0);
    let x2 = x[2].clamp(-3.0, 3.0);
    let x3 = x[3].clamp(-3.0, 3.0);
    let s0 = x0 * x0;
    let s1 = x1 * x1;
    let s2 = x2 * x2;
    let s3 = x3 * x3;
    [
        x0 * (27.0 + s0) / (27.0 + 9.0 * s0),
        x1 * (27.0 + s1) / (27.0 + 9.0 * s1),
        x2 * (27.0 + s2) / (27.0 + 9.0 * s2),
        x3 * (27.0 + s3) / (27.0 + 9.0 * s3),
    ]
}

/// Fast division-free `log2(x)` for positive finite `x > 0.0` (~0.00015 max error).
#[inline(always)]
pub(crate) fn fast_log2(x: f32) -> f32 {
    let bits = x.to_bits();
    let exp = ((bits >> 23) as i32 - 127) as f32;
    let m = f32::from_bits((bits & 0x007F_FFFF) | 0x3F80_0000);
    let u = m - 1.0;
    exp + u * (1.438_073 + u * (-0.674_767 + u * (0.317_001 - u * 0.080_307)))
}

/// Fast `2^x` for `x` in `[-126.0, 126.0]` (< 0.001 relative error, exact at integer powers).
#[inline(always)]
pub(crate) fn fast_exp2(x: f32) -> f32 {
    let clamped = x.clamp(-126.0, 126.0);
    let k_i = (clamped + 126.0) as i32 - 126;
    let f = clamped - k_i as f32;
    let poly = 1.0 + f * (0.695_146_1 + f * (0.227_564_4 + f * 0.077_289_5));
    let pow2_k = f32::from_bits(((k_i + 127) as u32) << 23);
    pow2_k * poly
}

/// Fast `2^x` for `x` in `[0.0, 16.0]` (< 0.001 relative error, exact at integer powers).
#[inline(always)]
pub(crate) fn fast_exp2_nonneg(x: f32) -> f32 {
    let clamped = x.min(16.0);
    let k_i = clamped as i32;
    let f = clamped - k_i as f32;
    let poly = 1.0 + f * (0.695_146_1 + f * (0.227_564_4 + f * 0.077_289_5));
    let pow2_k = f32::from_bits(((k_i + 127) as u32) << 23);
    pow2_k * poly
}

/// Fast `db_to_gain(db)` using `fast_exp2` (`log2(10) / 20`).
#[inline(always)]
pub(crate) fn fast_db_to_gain(db: f32) -> f32 {
    fast_exp2(db * 0.166_096_4)
}

/// Fast sine approximation for normalized phase `p` in `[0.0, 1.0)` (max error ~0.0011).
#[inline(always)]
pub(crate) fn fast_sin_turns(p: f32) -> f32 {
    let x = 2.0 * p - 1.0;
    let y = -4.0 * x * (1.0 - x.abs());
    y + 0.225 * (y * y.abs() - y)
}

/// Fast cosine approximation for normalized phase `p` in `[0.0, 1.0)`.
#[inline(always)]
pub(crate) fn fast_cos_turns(p: f32) -> f32 {
    let p_shifted = p + 0.25;
    let q = if p_shifted >= 1.0 {
        p_shifted - 1.0
    } else {
        p_shifted
    };
    fast_sin_turns(q)
}

/// Soft protective ceiling above `0.0 dBFS` (`|x| <= 1.0` stays bit-exact).
#[inline(always)]
pub fn soft_limit(x: f32) -> f32 {
    let x = sanitize_audio(x);
    let abs_x = x.abs();
    if abs_x <= 1.0 {
        return x;
    }
    const KNEE_HEADROOM: f32 = 0.15;
    let excess = (abs_x - 1.0) / KNEE_HEADROOM;
    x.signum() * (1.0 + KNEE_HEADROOM * fast_tanh(excess))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "aarch64")]
    #[test]
    fn aarch64_ftz_guard_sets_and_restores_fpcr() {
        let before: u64;
        // SAFETY: Reading FPCR on aarch64 has no side effects.
        unsafe {
            core::arch::asm!(
                "mrs {0}, fpcr",
                out(reg) before,
                options(nostack, preserves_flags),
            );
        }

        let guard = FtzDazGuard::new();
        let during: u64;
        // SAFETY: Reading FPCR on aarch64 has no side effects.
        unsafe {
            core::arch::asm!(
                "mrs {0}, fpcr",
                out(reg) during,
                options(nostack, preserves_flags),
            );
        }
        assert_ne!(during & FtzDazGuard::FZ_BIT, 0);

        drop(guard);
        let after: u64;
        // SAFETY: Reading FPCR on aarch64 has no side effects.
        unsafe {
            core::arch::asm!(
                "mrs {0}, fpcr",
                out(reg) after,
                options(nostack, preserves_flags),
            );
        }
        assert_eq!(after, before);
    }

    #[test]
    fn ftz_daz_guard_creates_and_drops_cleanly() {
        let _guard = FtzDazGuard::new();
        let _default_guard = FtzDazGuard::default();
    }

    #[test]
    fn flush_subnormal_zeros_iir_fdn_tail_and_non_finite() {
        let mut state = 1.0_f32;
        let decay = 0.99_f32;
        let mut reached_zero = false;
        for _ in 0..10_000 {
            state = flush_subnormal(state * decay);
            if state == 0.0 {
                reached_zero = true;
                break;
            }
            assert!(!state.is_subnormal());
            assert!(state.abs() >= SUBNORMAL_THRESHOLD);
        }
        assert!(reached_zero);

        let tiny_subnormal = f32::from_bits(1);
        assert!(tiny_subnormal.is_subnormal());
        assert_eq!(flush_subnormal(tiny_subnormal), 0.0);
        assert_eq!(flush_subnormal(-1e-21_f32), 0.0);
        assert_eq!(flush_subnormal(f32::NAN), 0.0);
        assert_eq!(flush_subnormal(f32::INFINITY), 0.0);
        assert_eq!(flush_subnormal(-f32::INFINITY), 0.0);
    }
}
