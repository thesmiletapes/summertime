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

/// Fallback no-op FTZ/DAZ guard for non-x86_64 targets.
#[cfg(not(target_arch = "x86_64"))]
#[derive(Default)]
pub struct FtzDazGuard;

#[cfg(not(target_arch = "x86_64"))]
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
    x.signum() * (1.0 + KNEE_HEADROOM * excess.tanh())
}
