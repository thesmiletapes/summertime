//! Zero-dependency WebAssembly C ABI wrapper around four independent
//! [`SummertimeDsp`] instances for browser `AudioWorkletGlobalScope` playback.

use core::array;
use std::sync::{Mutex, MutexGuard};

use summertime_dsp::{
    AirMode, BloomMode, DustMode, NoiseMode, SummertimeDsp, SummertimeParams, WarmthMode,
    WobbleMode, PRESETS,
};

/// Number of independent stereo tracks managed by the WASM engine.
pub const TRACK_COUNT: usize = 4;

/// Maximum stereo frame count supported by the fixed scratch buffers.
pub const MAX_FRAMES: usize = 512;

struct WasmEngine {
    dsps: [SummertimeDsp; TRACK_COUNT],
    params: [SummertimeParams; TRACK_COUNT],
    last_noise_activity: f32,
}

impl WasmEngine {
    fn new() -> Self {
        Self {
            dsps: array::from_fn(|_| SummertimeDsp::new()),
            params: [SummertimeParams::DEFAULT; TRACK_COUNT],
            last_noise_activity: 0.0,
        }
    }

    fn init(&mut self, sample_rate: f32, max_block_size: usize) {
        for (dsp, params) in self.dsps.iter_mut().zip(self.params.iter_mut()) {
            *params = SummertimeParams::DEFAULT;
            dsp.prepare(sample_rate, max_block_size);
            dsp.reset();
            dsp.snap_params(params);
        }
        self.last_noise_activity = 0.0;
    }

    fn reset_track(&mut self, track: u32) {
        let Some((dsp, params)) = self.track_mut(track) else {
            return;
        };
        dsp.reset();
        dsp.snap_params(params);
    }

    fn set_param(&mut self, track: u32, param_id: u32, value: f32) {
        if !value.is_finite() {
            return;
        }
        let Some(params) = self.params.get_mut(track as usize) else {
            return;
        };
        apply_param(params, param_id, value);
    }

    fn apply_preset(&mut self, track: u32, preset_idx: u32) {
        let Some(preset) = PRESETS.get(preset_idx as usize) else {
            return;
        };
        let Some(params) = self.params.get_mut(track as usize) else {
            return;
        };
        *params = preset.apply(params.bypass);
    }

    fn process_track(
        &mut self,
        track: u32,
        frames: u32,
        left: &mut [f32; MAX_FRAMES],
        right: &mut [f32; MAX_FRAMES],
    ) -> f32 {
        let n = frames as usize;
        if n == 0 || n > MAX_FRAMES {
            self.last_noise_activity = 0.0;
            return 0.0;
        }
        let idx = track as usize;
        if idx >= TRACK_COUNT {
            self.last_noise_activity = 0.0;
            return 0.0;
        }

        let telemetry = self.dsps[idx].process(&mut left[..n], &mut right[..n], &self.params[idx]);
        self.last_noise_activity = telemetry.noise_activity;
        telemetry.out_peak
    }

    fn latency_samples(&self) -> u32 {
        self.dsps[0].latency_samples() as u32
    }

    fn track_mut(&mut self, track: u32) -> Option<(&mut SummertimeDsp, &SummertimeParams)> {
        let idx = track as usize;
        if idx >= TRACK_COUNT {
            return None;
        }
        Some((&mut self.dsps[idx], &self.params[idx]))
    }
}

struct WasmGlobal {
    left: [f32; MAX_FRAMES],
    right: [f32; MAX_FRAMES],
    engine: Option<WasmEngine>,
}

impl WasmGlobal {
    const EMPTY: Self = Self {
        left: [0.0; MAX_FRAMES],
        right: [0.0; MAX_FRAMES],
        engine: None,
    };
}

static STATE: Mutex<WasmGlobal> = Mutex::new(WasmGlobal::EMPTY);

fn lock_state() -> MutexGuard<'static, WasmGlobal> {
    match STATE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[inline]
fn decode_bool(value: f32) -> bool {
    value >= 0.5
}

#[inline]
fn decode_mode_index(value: f32, max_index: i32) -> i32 {
    (value.round() as i32).clamp(0, max_index)
}

fn apply_param(p: &mut SummertimeParams, param_id: u32, value: f32) {
    match param_id {
        0 => p.warmth = value.clamp(0.0, 1.0),
        1 => {
            p.warmth_mode = match decode_mode_index(value, 2) {
                0 => WarmthMode::Tape,
                1 => WarmthMode::Tube,
                _ => WarmthMode::Crunch,
            };
        }
        2 => p.warmth_mix = value.clamp(0.0, 1.0),
        3 => p.warmth_bypass = decode_bool(value),
        4 => p.dust = value.clamp(0.0, 1.0),
        5 => {
            p.dust_mode = match decode_mode_index(value, 2) {
                0 => DustMode::Mpc,
                1 => DustMode::Vinyl,
                _ => DustMode::Lofi,
            };
        }
        6 => p.dust_mix = value.clamp(0.0, 1.0),
        7 => p.dust_bypass = decode_bool(value),
        8 => p.air = value.clamp(0.0, 1.0),
        9 => {
            p.air_mode = match decode_mode_index(value, 2) {
                0 => AirMode::Fresh,
                1 => AirMode::Silk,
                _ => AirMode::Muff,
            };
        }
        10 => p.air_mix = value.clamp(0.0, 1.0),
        11 => p.air_bypass = decode_bool(value),
        12 => p.wobble = value.clamp(0.0, 1.0),
        13 => {
            p.wobble_mode = match decode_mode_index(value, 2) {
                0 => WobbleMode::Wow,
                1 => WobbleMode::Tape,
                _ => WobbleMode::Warped,
            };
        }
        14 => p.wobble_mix = value.clamp(0.0, 1.0),
        15 => p.wobble_bypass = decode_bool(value),
        16 => p.noise = value.clamp(0.0, 1.0),
        17 => {
            p.noise_mode = match decode_mode_index(value, 3) {
                0 => NoiseMode::Tape,
                1 => NoiseMode::Vinyl,
                2 => NoiseMode::Pink,
                _ => NoiseMode::Muff,
            };
        }
        18 => p.noise_mix = value.clamp(0.0, 1.0),
        19 => p.noise_bypass = decode_bool(value),
        20 => p.bloom = value.clamp(0.0, 1.0),
        21 => {
            p.bloom_mode = match decode_mode_index(value, 3) {
                0 => BloomMode::Room,
                1 => BloomMode::Hall,
                2 => BloomMode::Smile,
                _ => BloomMode::Shimmer,
            };
        }
        22 => p.bloom_mix = value.clamp(0.0, 1.0),
        23 => p.bloom_bypass = decode_bool(value),
        24 => p.out_gain_db = value.clamp(-18.0, 12.0),
        25 => p.bypass = decode_bool(value),
        _ => {}
    }
}

/// Initializes all 4 DSP instances and scratch buffers for `sample_rate` and `max_block_size`.
///
/// Returns `1` on success, or `0` if `sample_rate` is invalid or `max_block_size` is `0` or `> 512`.
#[no_mangle]
pub extern "C" fn wasm_init(sample_rate: f32, max_block_size: u32) -> u32 {
    if !sample_rate.is_finite()
        || sample_rate <= 0.0
        || max_block_size == 0
        || max_block_size as usize > MAX_FRAMES
    {
        return 0;
    }

    let mut state = lock_state();
    state.left.fill(0.0);
    state.right.fill(0.0);
    let engine = state.engine.get_or_insert_with(WasmEngine::new);
    engine.init(sample_rate, max_block_size as usize);
    1
}

/// Resets internal delay lines and filter states for `track` (`0..4`).
#[no_mangle]
pub extern "C" fn wasm_reset_track(track: u32) {
    let mut state = lock_state();
    if let Some(engine) = state.engine.as_mut() {
        engine.reset_track(track);
    }
}

/// Returns the pointer to the 512-frame left scratch buffer in linear WASM memory.
#[no_mangle]
pub extern "C" fn wasm_get_left_ptr() -> *mut f32 {
    let mut state = lock_state();
    state.left.as_mut_ptr()
}

/// Returns the pointer to the 512-frame right scratch buffer in linear WASM memory.
#[no_mangle]
pub extern "C" fn wasm_get_right_ptr() -> *mut f32 {
    let mut state = lock_state();
    state.right.as_mut_ptr()
}

/// Sets a single parameter `param_id` (`0..=25`) on `track` (`0..4`).
#[no_mangle]
pub extern "C" fn wasm_set_param(track: u32, param_id: u32, value: f32) {
    let mut state = lock_state();
    if let Some(engine) = state.engine.as_mut() {
        engine.set_param(track, param_id, value);
    }
}

/// Applies built-in factory preset `preset_idx` (`0..10`) to `track` (`0..4`), preserving `bypass`.
#[no_mangle]
pub extern "C" fn wasm_apply_preset(track: u32, preset_idx: u32) {
    let mut state = lock_state();
    if let Some(engine) = state.engine.as_mut() {
        engine.apply_preset(track, preset_idx);
    }
}

/// Processes `frames` (`1..=512`) in-place on the scratch buffers for `track` (`0..4`).
///
/// Returns output linear peak amplitude and stores `noise_activity` for [`wasm_last_noise_activity`].
#[no_mangle]
pub extern "C" fn wasm_process_track(track: u32, frames: u32) -> f32 {
    let mut state = lock_state();
    let WasmGlobal {
        left,
        right,
        engine,
    } = &mut *state;
    match engine.as_mut() {
        Some(engine) => engine.process_track(track, frames, left, right),
        None => 0.0,
    }
}

/// Returns the modulated noise activity (`0.0 ..= 1.0`) from the latest [`wasm_process_track`] call.
#[no_mangle]
pub extern "C" fn wasm_last_noise_activity() -> f32 {
    let state = lock_state();
    state
        .engine
        .as_ref()
        .map_or(0.0, |engine| engine.last_noise_activity)
}

/// Returns the fixed PDC latency in samples for the configured sample rate.
#[no_mangle]
pub extern "C" fn wasm_get_latency_samples() -> u32 {
    let state = lock_state();
    state.engine.as_ref().map_or(0, WasmEngine::latency_samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static C_ABI_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn make_engine(sample_rate: f32, max_block_size: usize) -> WasmEngine {
        let mut engine = WasmEngine::new();
        engine.init(sample_rate, max_block_size);
        engine
    }

    #[test]
    fn param_mapping_covers_all_26_ids_and_clamps() {
        let mut engine = make_engine(48_000.0, 128);

        engine.set_param(0, 0, 1.5);
        engine.set_param(0, 1, 2.0);
        engine.set_param(0, 2, -0.3);
        engine.set_param(0, 3, 1.0);
        engine.set_param(0, 4, 0.45);
        engine.set_param(0, 5, 1.0);
        engine.set_param(0, 6, 0.65);
        engine.set_param(0, 7, 1.0);
        engine.set_param(0, 8, 0.35);
        engine.set_param(0, 9, 2.0);
        engine.set_param(0, 10, 0.55);
        engine.set_param(0, 11, 1.0);
        engine.set_param(0, 12, 0.25);
        engine.set_param(0, 13, 0.0);
        engine.set_param(0, 14, 0.75);
        engine.set_param(0, 15, 1.0);
        engine.set_param(0, 16, 0.40);
        engine.set_param(0, 17, 3.0);
        engine.set_param(0, 18, 0.80);
        engine.set_param(0, 19, 1.0);
        engine.set_param(0, 20, 0.60);
        engine.set_param(0, 21, 3.0);
        engine.set_param(0, 22, 0.50);
        engine.set_param(0, 23, 1.0);
        engine.set_param(0, 24, 24.0);
        engine.set_param(0, 25, 1.0);

        let p = engine.params[0];
        assert_eq!(p.warmth, 1.0);
        assert_eq!(p.warmth_mode, WarmthMode::Crunch);
        assert_eq!(p.warmth_mix, 0.0);
        assert!(p.warmth_bypass);
        assert!((p.dust - 0.45).abs() < 1e-6);
        assert_eq!(p.dust_mode, DustMode::Vinyl);
        assert!((p.dust_mix - 0.65).abs() < 1e-6);
        assert!(p.dust_bypass);
        assert!((p.air - 0.35).abs() < 1e-6);
        assert_eq!(p.air_mode, AirMode::Muff);
        assert!((p.air_mix - 0.55).abs() < 1e-6);
        assert!(p.air_bypass);
        assert!((p.wobble - 0.25).abs() < 1e-6);
        assert_eq!(p.wobble_mode, WobbleMode::Wow);
        assert!((p.wobble_mix - 0.75).abs() < 1e-6);
        assert!(p.wobble_bypass);
        assert!((p.noise - 0.40).abs() < 1e-6);
        assert_eq!(p.noise_mode, NoiseMode::Muff);
        assert!((p.noise_mix - 0.80).abs() < 1e-6);
        assert!(p.noise_bypass);
        assert!((p.bloom - 0.60).abs() < 1e-6);
        assert_eq!(p.bloom_mode, BloomMode::Shimmer);
        assert!((p.bloom_mix - 0.50).abs() < 1e-6);
        assert!(p.bloom_bypass);
        assert_eq!(p.out_gain_db, 12.0);
        assert!(p.bypass);

        // Verify remaining mode variants and lower gain clamp.
        engine.set_param(1, 1, 1.0);
        engine.set_param(1, 5, 2.0);
        engine.set_param(1, 9, 1.0);
        engine.set_param(1, 13, 2.0);
        engine.set_param(1, 17, 2.0);
        engine.set_param(1, 21, 2.0);
        engine.set_param(1, 24, -30.0);
        engine.set_param(1, 25, 0.0);

        let p1 = engine.params[1];
        assert_eq!(p1.warmth_mode, WarmthMode::Tube);
        assert_eq!(p1.dust_mode, DustMode::Lofi);
        assert_eq!(p1.air_mode, AirMode::Silk);
        assert_eq!(p1.wobble_mode, WobbleMode::Warped);
        assert_eq!(p1.noise_mode, NoiseMode::Pink);
        assert_eq!(p1.bloom_mode, BloomMode::Smile);
        assert_eq!(p1.out_gain_db, -18.0);
        assert!(!p1.bypass);

        // Non-finite values and unknown param IDs must be ignored cleanly.
        let before = engine.params[1];
        engine.set_param(1, 0, f32::NAN);
        engine.set_param(1, 24, f32::INFINITY);
        engine.set_param(1, 99, 1.0);
        assert_eq!(engine.params[1], before);
    }

    #[test]
    fn presets_apply_and_preserve_bypass() {
        let mut engine = make_engine(48_000.0, 128);

        for (idx, preset) in PRESETS.iter().enumerate() {
            engine.set_param(2, 25, 1.0);
            engine.apply_preset(2, idx as u32);
            assert_eq!(engine.params[2], preset.apply(true));
            assert!(engine.params[2].bypass);

            engine.set_param(2, 25, 0.0);
            engine.apply_preset(2, idx as u32);
            assert_eq!(engine.params[2], preset.apply(false));
            assert!(!engine.params[2].bypass);
        }

        // Out-of-bounds preset index must not alter track params.
        let before = engine.params[2];
        engine.apply_preset(2, PRESETS.len() as u32);
        engine.apply_preset(2, u32::MAX);
        assert_eq!(engine.params[2], before);
    }

    #[test]
    fn bounds_safety_for_track_frames_and_presets() {
        let mut engine = make_engine(48_000.0, 128);
        let mut left = [0.5_f32; MAX_FRAMES];
        let mut right = [-0.5_f32; MAX_FRAMES];

        engine.set_param(4, 0, 0.8);
        engine.apply_preset(4, 1);
        engine.reset_track(4);

        assert_eq!(engine.process_track(4, 128, &mut left, &mut right), 0.0);
        assert_eq!(
            engine.process_track(u32::MAX, 128, &mut left, &mut right),
            0.0
        );
        assert_eq!(engine.process_track(0, 0, &mut left, &mut right), 0.0);
        assert_eq!(
            engine.process_track(0, (MAX_FRAMES + 1) as u32, &mut left, &mut right),
            0.0
        );
        assert_eq!(
            engine.process_track(0, u32::MAX, &mut left, &mut right),
            0.0
        );

        // Buffers remain untouched when out-of-bounds calls return early.
        assert_eq!(left[0], 0.5);
        assert_eq!(right[0], -0.5);
    }

    #[test]
    fn tracks_process_independently_and_report_telemetry() {
        let mut engine = make_engine(48_000.0, 256);
        let mut left = [0.0_f32; MAX_FRAMES];
        let mut right = [0.0_f32; MAX_FRAMES];

        engine.set_param(0, 24, 0.0);
        engine.set_param(1, 24, -18.0);
        engine.set_param(2, 16, 0.9);
        engine.set_param(2, 17, 2.0);
        engine.set_param(2, 18, 1.0);

        // Prime PDC delay and smoothers across 4 blocks for tracks 0..3.
        for _ in 0..8 {
            for t in 0..TRACK_COUNT as u32 {
                for i in 0..128 {
                    let s = ((i as f32) * 0.15).sin() * 0.4;
                    left[i] = s;
                    right[i] = s;
                }
                let _ = engine.process_track(t, 128, &mut left, &mut right);
            }
        }

        for i in 0..128 {
            let s = ((i as f32) * 0.15).sin() * 0.4;
            left[i] = s;
            right[i] = s;
        }
        let peak_t0 = engine.process_track(0, 128, &mut left, &mut right);

        for i in 0..128 {
            let s = ((i as f32) * 0.15).sin() * 0.4;
            left[i] = s;
            right[i] = s;
        }
        let peak_t1 = engine.process_track(1, 128, &mut left, &mut right);

        assert!(peak_t0 > 0.2);
        assert!(peak_t1 < peak_t0 * 0.3);

        // Track 2 has active pink noise and must report positive noise_activity.
        left[..128].fill(0.0);
        right[..128].fill(0.0);
        let peak_t2 = engine.process_track(2, 128, &mut left, &mut right);
        assert!(peak_t2 > 0.0);
        assert!(engine.last_noise_activity > 0.0);

        // Resetting track 2 clears its state while keeping noise parameters intact.
        engine.reset_track(2);
        assert!((engine.params[2].noise - 0.9).abs() < 1e-6);
    }

    #[test]
    fn c_abi_exports_lifecycle_and_safety() {
        let _guard = C_ABI_TEST_LOCK.lock().unwrap();

        // Invalid init parameters must fail cleanly.
        assert_eq!(wasm_init(0.0, 128), 0);
        assert_eq!(wasm_init(-48_000.0, 128), 0);
        assert_eq!(wasm_init(f32::NAN, 128), 0);
        assert_eq!(wasm_init(f32::INFINITY, 128), 0);
        assert_eq!(wasm_init(48_000.0, 0), 0);
        assert_eq!(wasm_init(48_000.0, 513), 0);

        // Valid init prepares 4 tracks and returns expected PDC latency.
        assert_eq!(wasm_init(48_000.0, 128), 1);
        assert_eq!(wasm_get_latency_samples(), 240);

        let left_ptr = wasm_get_left_ptr();
        let right_ptr = wasm_get_right_ptr();
        assert!(!left_ptr.is_null());
        assert!(!right_ptr.is_null());
        assert_ne!(left_ptr, right_ptr);

        // Apply a preset with noise on track 3 and process through scratch pointers.
        wasm_apply_preset(3, 1);
        wasm_set_param(3, 16, 0.8);
        wasm_set_param(3, 18, 1.0);

        // Bounds checks on C ABI exports must return 0.0 / no-op without panicking.
        wasm_set_param(4, 0, 1.0);
        wasm_apply_preset(3, 10);
        wasm_reset_track(4);
        assert_eq!(wasm_process_track(4, 128), 0.0);
        assert_eq!(wasm_process_track(3, 513), 0.0);

        // Feed audio into scratch buffers and process several blocks to settle smoothers/PDC.
        let mut last_peak = 0.0;
        for _ in 0..8 {
            // SAFETY: Scratch pointers point to static `[f32; 512]` buffers and
            // `C_ABI_TEST_LOCK` serializes C ABI test access.
            unsafe {
                let left = core::slice::from_raw_parts_mut(left_ptr, 128);
                let right = core::slice::from_raw_parts_mut(right_ptr, 128);
                for i in 0..128 {
                    let s = ((i as f32) * 0.2).sin() * 0.35;
                    left[i] = s;
                    right[i] = s;
                }
            }
            last_peak = wasm_process_track(3, 128);
        }

        assert!(last_peak > 0.0);
        assert!(wasm_last_noise_activity() > 0.0);

        wasm_reset_track(3);
    }
}
