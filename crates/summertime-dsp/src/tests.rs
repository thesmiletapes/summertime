//! Unit tests covering SLICE-01 criteria: DSP-01, DSP-02, SL1-TC-02..06.

use core::f32::consts::TAU;

use super::*;
use crate::svf::{SvfCoeffs, TptSvf};

fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|&x| x * x).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

fn dft_mag(samples: &[f32], freq_hz: f32, sample_rate: f32) -> f32 {
    let n = samples.len() as f32;
    let mut re = 0.0_f64;
    let mut im = 0.0_f64;
    for (i, &x) in samples.iter().enumerate() {
        let angle = (TAU as f64) * (freq_hz as f64) * (i as f64) / (sample_rate as f64);
        re += (x as f64) * angle.cos();
        im -= (x as f64) * angle.sin();
    }
    ((re * re + im * im).sqrt() * 2.0 / n as f64) as f32
}

fn assert_all_states_non_subnormal(dsp: &SummertimeDsp, label: &str) {
    for v in dsp.warmth.state_values() {
        assert!(!v.is_subnormal(), "{label}: warmth state subnormal: {v:e}");
    }
    for v in dsp.dust.state_values() {
        assert!(!v.is_subnormal(), "{label}: dust state subnormal: {v:e}");
    }
    for v in dsp.air.state_values() {
        assert!(!v.is_subnormal(), "{label}: air state subnormal: {v:e}");
    }
    for v in dsp.wobble.state_values() {
        assert!(!v.is_subnormal(), "{label}: wobble state subnormal: {v:e}");
    }
    for v in dsp.noise.state_values() {
        assert!(!v.is_subnormal(), "{label}: noise state subnormal: {v:e}");
    }
    for v in dsp.bloom.state_values() {
        assert!(!v.is_subnormal(), "{label}: bloom state subnormal: {v:e}");
    }
    assert!(
        !dsp.bloom.has_subnormals(),
        "{label}: bloom delay/allpass buffer contains subnormals"
    );
}

#[test]
fn dsp_01_no_subnormals_and_silence_convergence() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 512);

    let mode_cases = [
        (
            "tape_room",
            SummertimeParams {
                warmth: 0.85,
                warmth_mode: WarmthMode::Tape,
                dust: 0.5,
                dust_mode: DustMode::Mpc,
                air: 0.6,
                air_mode: AirMode::Fresh,
                wobble: 0.35,
                wobble_mode: WobbleMode::Tape,
                noise: 0.8,
                noise_mode: NoiseMode::Vinyl,
                bloom: 0.85,
                bloom_mode: BloomMode::Room,
                ..SummertimeParams::default()
            },
        ),
        (
            "crunch_shimmer",
            SummertimeParams {
                warmth: 0.90,
                warmth_mode: WarmthMode::Crunch,
                dust: 0.70,
                dust_mode: DustMode::Lofi,
                air: 0.75,
                air_mode: AirMode::Silk,
                wobble: 0.55,
                wobble_mode: WobbleMode::Warped,
                noise: 0.85,
                noise_mode: NoiseMode::Muff,
                bloom: 0.95,
                bloom_mode: BloomMode::Shimmer,
                ..SummertimeParams::default()
            },
        ),
    ];

    for (label, params) in mode_cases {
        dsp.reset();
        dsp.snap_params(&params);

        // 1. Feed 0.25s of 1 kHz sine + impulse.
        let active_len = (0.25 * sr) as usize;
        let mut left: Vec<f32> = (0..active_len)
            .map(|i| 0.5 * (TAU * 1000.0 * i as f32 / sr).sin())
            .collect();
        left[0] += 0.4;
        let mut right = left.clone();
        dsp.process(&mut left, &mut right, &params);

        // 2. Feed 2.8 seconds of exact zeros across 256-sample blocks (covers Shimmer tail).
        let zero_blocks = (2.8 * sr) as usize / 256;
        let mut z_l = vec![0.0_f32; 256];
        let mut z_r = vec![0.0_f32; 256];
        for _ in 0..zero_blocks {
            z_l.fill(0.0);
            z_r.fill(0.0);
            dsp.process(&mut z_l, &mut z_r, &params);
        }

        assert_all_states_non_subnormal(&dsp, label);

        let max_tail = z_l
            .iter()
            .chain(z_r.iter())
            .fold(0.0_f32, |acc, &x| acc.max(x.abs()));
        assert!(
            max_tail <= 1e-6,
            "{label}: output failed to converge to silence: max_tail={max_tail:e}"
        );
    }
}

#[test]
fn dsp_02_extreme_inputs_no_nan_inf_bounded_output() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 512);

    let mode_combos = [
        (
            WarmthMode::Tape,
            DustMode::Mpc,
            AirMode::Fresh,
            WobbleMode::Wow,
            NoiseMode::Tape,
            BloomMode::Room,
        ),
        (
            WarmthMode::Tube,
            DustMode::Vinyl,
            AirMode::Silk,
            WobbleMode::Tape,
            NoiseMode::Vinyl,
            BloomMode::Hall,
        ),
        (
            WarmthMode::Crunch,
            DustMode::Lofi,
            AirMode::Muff,
            WobbleMode::Warped,
            NoiseMode::Pink,
            BloomMode::Smile,
        ),
        (
            WarmthMode::Crunch,
            DustMode::Lofi,
            AirMode::Fresh,
            WobbleMode::Warped,
            NoiseMode::Muff,
            BloomMode::Shimmer,
        ),
    ];

    for (warmth_mode, dust_mode, air_mode, wobble_mode, noise_mode, bloom_mode) in mode_combos {
        dsp.reset();
        let params = SummertimeParams {
            warmth: 1.0,
            warmth_mode,
            warmth_mix: 1.0,
            dust: 1.0,
            dust_mode,
            dust_mix: 1.0,
            air: 1.0,
            air_mode,
            air_mix: 1.0,
            wobble: 1.0,
            wobble_mode,
            wobble_mix: 1.0,
            noise: 1.0,
            noise_mode,
            noise_mix: 1.0,
            bloom: 1.0,
            bloom_mode,
            bloom_mix: 1.0,
            out_gain_db: 12.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        };
        dsp.snap_params(&params);

        let mut left = vec![0.0_f32; 512];
        let mut right = vec![0.0_f32; 512];
        for i in 0..512 {
            left[i] = match i % 6 {
                0 => 10.0,
                1 => -10.0,
                2 => 1e-30,
                3 => f32::NAN,
                4 => f32::INFINITY,
                _ => -1.5,
            };
            right[i] = if i % 2 == 0 { -10.0 } else { 10.0 };
        }

        let telemetry = dsp.process(&mut left, &mut right, &params);
        assert!(telemetry.out_peak.is_finite());

        for (&l, &r) in left.iter().zip(right.iter()) {
            assert!(
                l.is_finite() && r.is_finite(),
                "non-finite output detected in {bloom_mode:?}"
            );
            assert!(
                l.abs() <= 1.16 && r.abs() <= 1.16,
                "output exceeded limiter ceiling in {bloom_mode:?}: {l}, {r}"
            );
        }
    }
}

#[test]
fn sl1_tc_02_pdc_alignment_and_wobble_no_comb() {
    for &sr in &[44_100.0_f32, 48_000.0, 96_000.0] {
        let mut dsp = SummertimeDsp::new();
        dsp.prepare(sr, 1024);
        let latency = dsp.latency_samples();
        assert!(latency > 0);

        // 1. Clean bypass impulse alignment at exact PDC latency.
        for &bypass_flag in &[false, true] {
            dsp.reset();
            let params = SummertimeParams {
                warmth: if bypass_flag { 0.9 } else { 0.0 },
                dust: if bypass_flag { 0.8 } else { 0.0 },
                bloom: if bypass_flag { 0.7 } else { 0.0 },
                bypass: bypass_flag,
                ..SummertimeParams::default()
            };
            dsp.snap_params(&params);

            let len = latency + 64;
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            left[0] = 1.0;
            right[0] = -1.0;

            dsp.process(&mut left, &mut right, &params);

            for (i, (&l, &r)) in left.iter().zip(right.iter()).enumerate() {
                if i == latency {
                    assert!(
                        (l - 1.0).abs() < 1e-6,
                        "sr={sr} bypass={bypass_flag}: left impulse={l} at {i}"
                    );
                    assert!(
                        (r + 1.0).abs() < 1e-6,
                        "sr={sr} bypass={bypass_flag}: right impulse={r} at {i}"
                    );
                } else {
                    assert!(
                        l.abs() < 1e-6 && r.abs() < 1e-6,
                        "sr={sr} bypass={bypass_flag}: echo at {i} (lat={latency}): l={l}, r={r}"
                    );
                }
            }
        }
    }

    // 2. No comb-filter level dips on static 1 kHz sine at wobble=0.5, wobble_mix=0.5.
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);
    let latency = dsp.latency_samples();
    let len = 4800;
    let in_rms = 0.5 * core::f32::consts::FRAC_1_SQRT_2;

    for &mode in &[WobbleMode::Wow, WobbleMode::Tape, WobbleMode::Warped] {
        dsp.reset();
        let params = SummertimeParams {
            wobble: 0.5,
            wobble_mode: mode,
            wobble_mix: 0.5,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);

        let mut left: Vec<f32> = (0..len)
            .map(|i| 0.5 * (TAU * 1000.0 * i as f32 / sr).sin())
            .collect();
        let mut right = left.clone();
        dsp.process(&mut left, &mut right, &params);

        let out_rms = rms(&left[latency + 256..]);
        let diff_db = 20.0 * (out_rms / in_rms).log10();
        assert!(
            diff_db.abs() < 0.6,
            "{mode:?}: unexpected comb-filter dip at wobble=0.5, mix=0.5: {diff_db:.3} dB"
        );
    }
}

#[test]
fn sl1_tc_03_warmth_and_dust_modes() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);
    let latency = dsp.latency_samples();

    // 1. Bit-exact bypass when warmth/dust <= 0.001 or *_mix <= 0.001.
    let len = 4096;
    let src: Vec<f32> = (0..len)
        .map(|i| 0.5 * (TAU * 1000.0 * i as f32 / sr).sin())
        .collect();
    for &bypass_case in &[
        SummertimeParams::default(),
        SummertimeParams {
            warmth: 0.9,
            warmth_mix: 0.001,
            dust: 0.9,
            dust_mix: 0.001,
            ..SummertimeParams::default()
        },
        SummertimeParams {
            warmth: 0.001,
            warmth_mix: 1.0,
            dust: 0.001,
            dust_mix: 1.0,
            ..SummertimeParams::default()
        },
    ] {
        dsp.reset();
        dsp.snap_params(&bypass_case);
        let mut l = src.clone();
        let mut r = src.clone();
        dsp.process(&mut l, &mut r, &bypass_case);
        for i in latency..len {
            assert_eq!(l[i], src[i - latency], "expected bit-exact bypass at {i}");
        }
    }

    // 2. Warmth modes (Tape, Tube, Crunch): harmonics + RMS auto-gain within +-1.5 dB.
    let dry_rms = rms(&src[1000..3880]);
    for &mode in &[WarmthMode::Tape, WarmthMode::Tube, WarmthMode::Crunch] {
        for &warmth_val in &[0.5_f32, 1.0_f32] {
            dsp.reset();
            let params = SummertimeParams {
                warmth: warmth_val,
                warmth_mode: mode,
                ..SummertimeParams::default()
            };
            dsp.snap_params(&params);

            let mut wl = src.clone();
            let mut wr = src.clone();
            dsp.process(&mut wl, &mut wr, &params);

            let steady = &wl[1000..3880];
            let h1 = dft_mag(steady, 1000.0, sr);
            let h2 = dft_mag(steady, 2000.0, sr);
            let h3 = dft_mag(steady, 3000.0, sr);
            assert!(
                h2 > h1 * 0.01 && h3 > h1 * 0.01,
                "{mode:?} w={warmth_val}: missing harmonics (h1={h1}, h2={h2}, h3={h3})"
            );

            let diff_db = 20.0 * (rms(steady) / dry_rms).log10();
            assert!(
                diff_db.abs() <= 1.5,
                "{mode:?} w={warmth_val}: RMS shift {diff_db:.2} dB exceeded +-1.5 dB"
            );
        }
    }

    // 3. Dust modes (Mpc, Vinyl, Lofi): spectral coloring and harmonic crunch vs Vinyl.
    let measure_dust_tone = |dsp: &mut SummertimeDsp, mode: DustMode, freq: f32, amp: f32| {
        dsp.reset();
        let params = SummertimeParams {
            dust: 1.0,
            dust_mode: mode,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);
        let mut l: Vec<f32> = (0..4800)
            .map(|i| amp * (TAU * freq * i as f32 / sr).sin())
            .collect();
        let mut r = l.clone();
        dsp.process(&mut l, &mut r, &params);
        l
    };

    let mpc_1k = rms(&measure_dust_tone(&mut dsp, DustMode::Mpc, 1000.0, 0.25)[2400..]);
    let mpc_12k = rms(&measure_dust_tone(&mut dsp, DustMode::Mpc, 12_000.0, 0.25)[2400..]);
    let lofi_12k = rms(&measure_dust_tone(&mut dsp, DustMode::Lofi, 12_000.0, 0.25)[2400..]);
    let vinyl_40 = rms(&measure_dust_tone(&mut dsp, DustMode::Vinyl, 40.0, 0.25)[2400..]);
    let vinyl_1k = rms(&measure_dust_tone(&mut dsp, DustMode::Vinyl, 1000.0, 0.25)[2400..]);

    assert!(mpc_12k < mpc_1k * 0.5 && lofi_12k < mpc_12k * 0.8);
    assert!(vinyl_40 < vinyl_1k * 0.7);

    let v_sine = measure_dust_tone(&mut dsp, DustMode::Vinyl, 1000.0, 0.4);
    let l_sine = measure_dust_tone(&mut dsp, DustMode::Lofi, 1000.0, 0.4);
    let v_ratio =
        dft_mag(&v_sine[1000..3880], 3000.0, sr) / dft_mag(&v_sine[1000..3880], 1000.0, sr);
    let l_ratio =
        dft_mag(&l_sine[1000..3880], 3000.0, sr) / dft_mag(&l_sine[1000..3880], 1000.0, sr);
    assert!(l_ratio > v_ratio);
}

#[test]
fn sl1_tc_04_air_unipolar_modes() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);
    let latency = dsp.latency_samples();
    let len = 4800;

    // 1. End-to-end DSP bypass when air = 0.0 (or air_mix <= 0.001).
    let bypass_params = SummertimeParams {
        air: 1.0,
        air_mix: 0.001,
        ..SummertimeParams::default()
    };
    dsp.snap_params(&bypass_params);
    let src: Vec<f32> = (0..len)
        .map(|i| 0.4 * (TAU * 10_000.0 * i as f32 / sr).sin())
        .collect();
    let mut l = src.clone();
    let mut r = src.clone();
    dsp.process(&mut l, &mut r, &bypass_params);
    for i in latency..len {
        assert!((l[i] - src[i - latency]).abs() < 1e-6);
    }

    // 2. End-to-end Fresh Air: harmonic enrichment + quiet HF lift without sibilance blowup.
    dsp.reset();
    let fresh_params = SummertimeParams {
        air: 1.0,
        air_mode: AirMode::Fresh,
        ..SummertimeParams::default()
    };
    dsp.snap_params(&fresh_params);
    let mut wb_l: Vec<f32> = (0..len)
        .map(|i| {
            0.25 * (TAU * 200.0 * i as f32 / sr).sin()
                + 0.25 * (TAU * 4200.0 * i as f32 / sr).sin()
                + 0.08 * (TAU * 12_000.0 * i as f32 / sr).sin()
        })
        .collect();
    let mut wb_r = wb_l.clone();
    dsp.process(&mut wb_l, &mut wb_r, &fresh_params);
    let steady = &wb_l[2400..4800];
    let h1_mid = dft_mag(steady, 4200.0, sr);
    let h2_mid = dft_mag(steady, 8400.0, sr);
    let hf_out = dft_mag(steady, 12_000.0, sr);
    assert!(h2_mid > h1_mid * 0.01);
    assert!(hf_out > 0.08 * 1.4);

    // 3. End-to-end mode comparison across Fresh, Silk, Muff.
    let measure_air_db =
        |dsp: &mut SummertimeDsp, mode: AirMode, air_mix: f32, freq_hz: f32, amp: f32| -> f32 {
            dsp.reset();
            let params = SummertimeParams {
                air: 1.0,
                air_mode: mode,
                air_mix,
                ..SummertimeParams::default()
            };
            dsp.snap_params(&params);
            let mut l: Vec<f32> = (0..len)
                .map(|i| amp * (TAU * freq_hz * i as f32 / sr).sin())
                .collect();
            let mut r = l.clone();
            dsp.process(&mut l, &mut r, &params);
            let out_rms = rms(&l[2400..]);
            let in_rms = amp * core::f32::consts::FRAC_1_SQRT_2;
            20.0 * (out_rms / in_rms).log10()
        };

    let fresh_quiet_hf = measure_air_db(&mut dsp, AirMode::Fresh, 1.0, 12_000.0, 0.05);
    let fresh_loud_sib = measure_air_db(&mut dsp, AirMode::Fresh, 1.0, 7000.0, 0.85);
    assert!(
        fresh_quiet_hf > 3.0 && fresh_loud_sib < fresh_quiet_hf - 2.5,
        "Fresh sibilance leveling failed: quiet={fresh_quiet_hf:.2} dB, loud={fresh_loud_sib:.2} dB"
    );

    let silk_dip = measure_air_db(&mut dsp, AirMode::Silk, 1.0, 280.0, 0.25);
    let silk_hf = measure_air_db(&mut dsp, AirMode::Silk, 1.0, 13_000.0, 0.06);
    assert!(
        silk_dip < -1.0 && silk_hf > 3.0,
        "Silk profile unexpected: dip_280={silk_dip:.2} dB, hf_13k={silk_hf:.2} dB"
    );

    let muff_low = measure_air_db(&mut dsp, AirMode::Muff, 1.0, 100.0, 0.35);
    let muff_high = measure_air_db(&mut dsp, AirMode::Muff, 1.0, 10_000.0, 0.35);
    let muff_half = measure_air_db(&mut dsp, AirMode::Muff, 0.5, 10_000.0, 0.35);
    assert!(
        muff_low.abs() < 0.6 && muff_high < -15.0 && muff_half > -8.0 && muff_half < -4.0,
        "Muff LPF unexpected: low={muff_low:.2}, high={muff_high:.2}, half={muff_half:.2}"
    );
}

#[test]
fn sl1_tc_05_noise_decay_decorrelation_and_four_modes() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);
    let latency = dsp.latency_samples();

    let modes = [
        NoiseMode::Tape,
        NoiseMode::Vinyl,
        NoiseMode::Pink,
        NoiseMode::Muff,
    ];
    let mut hf_ratios = [0.0_f32; 4];
    let mut lf_ratios = [0.0_f32; 4];

    for (idx, &mode) in modes.iter().enumerate() {
        dsp.reset();
        let params = SummertimeParams {
            noise: 1.0,
            noise_mode: mode,
            noise_mix: 1.0,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);

        // 1. Trigger envelope with 100 ms tone burst, then inspect decorrelation and decay.
        let burst_len = (0.1 * sr) as usize;
        let mut bl = vec![0.4_f32; burst_len];
        let mut br = vec![0.4_f32; burst_len];
        dsp.process(&mut bl, &mut br, &params);

        let early_len = latency + (0.04 * sr) as usize;
        let mut el = vec![0.0_f32; early_len];
        let mut er = vec![0.0_f32; early_len];
        dsp.process(&mut el, &mut er, &params);
        let el_tail = &el[latency..];
        let er_tail = &er[latency..];
        let early_rms = rms(el_tail);
        assert!(
            early_rms > 1e-4,
            "{mode:?}: expected noise tail after burst"
        );

        let diff_rms = rms(&el_tail
            .iter()
            .zip(er_tail.iter())
            .map(|(a, b)| a - b)
            .collect::<Vec<_>>());
        assert!(
            diff_rms > early_rms * 0.5,
            "{mode:?}: L/R noise channels look correlated"
        );

        // 2. Measure steady-state spectral tilt with sustained sidechain.
        dsp.reset();
        dsp.snap_params(&params);
        let steady_len = 48_000;
        let mut sl = vec![0.0_f32; steady_len];
        let mut sr_buf = vec![0.0_f32; steady_len];
        for i in 0..steady_len {
            let s = 0.8 * (TAU * 500.0 * i as f32 / sr).sin();
            sl[i] = s;
            sr_buf[i] = s;
        }
        dsp.process(&mut sl, &mut sr_buf, &params);
        // Sidechain signal is identical L/R, so `(L - R) * 0.5` isolates pure decorrelated noise!
        let pure_noise: Vec<f32> = sl[latency + 4000..]
            .iter()
            .zip(sr_buf[latency + 4000..].iter())
            .map(|(a, b)| 0.5 * (a - b))
            .collect();
        let noise_rms = rms(&pure_noise).max(1e-9);

        let mut hp_svf = TptSvf::default();
        let hp_coeffs = SvfCoeffs::lowpass(3500.0, 0.707, sr);
        let hp_samples: Vec<f32> = pure_noise
            .iter()
            .map(|&s| s - hp_svf.process([s, s], hp_coeffs)[0])
            .collect();
        hf_ratios[idx] = rms(&hp_samples) / noise_rms;

        let mut lf_svf = TptSvf::default();
        let lf_coeffs = SvfCoeffs::lowpass(100.0, 0.707, sr);
        let lf_samples: Vec<f32> = pure_noise
            .iter()
            .map(|&s| lf_svf.process([s, s], lf_coeffs)[0])
            .collect();
        lf_ratios[idx] = rms(&lf_samples) / noise_rms;

        // 3. Wait 450 ms of silence: noise should decay > 30 dB below steady noise.
        let decay_len = (0.45 * sr) as usize;
        let mut dl = vec![0.0_f32; decay_len];
        let mut dr = vec![0.0_f32; decay_len];
        dsp.process(&mut dl, &mut dr, &params);
        let tail_rms = rms(&dl[decay_len - 1024..]);
        assert!(
            tail_rms < early_rms * 0.03,
            "{mode:?}: noise failed to decay (early={early_rms:e}, tail={tail_rms:e})"
        );
    }

    assert!(
        hf_ratios[3] < hf_ratios[2] * 0.6 && hf_ratios[3] < hf_ratios[0] * 0.6,
        "Muff HF ({:.3}) should be darker than Tape ({:.3}) and Pink ({:.3})",
        hf_ratios[3],
        hf_ratios[0],
        hf_ratios[2]
    );
    assert!(
        hf_ratios[2] > hf_ratios[1],
        "Pink HF ({:.3}) should exceed Vinyl HF ({:.3})",
        hf_ratios[2],
        hf_ratios[1]
    );
    assert!(
        lf_ratios[1] > lf_ratios[0],
        "Vinyl sub-100 Hz ({:.3}) should exceed Tape ({:.3})",
        lf_ratios[1],
        lf_ratios[0]
    );
}

#[test]
fn sl1_tc_06_bloom_four_modes_ducking_and_shimmer() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);
    let latency = dsp.latency_samples();

    // 1. All 4 modes form dense decaying stereo tails on a short impulse without overflow.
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
        dsp.reset();
        let params = SummertimeParams {
            bloom: 0.85,
            bloom_mode: mode,
            bloom_mix: 1.0,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);

        let mut l = vec![0.0_f32; total_len];
        let mut r = vec![0.0_f32; total_len];
        l[0] = 0.9;
        r[0] = 0.9;
        dsp.process(&mut l, &mut r, &params);

        let early_rms = rms(&l[latency + 1000..latency + 12_000]);
        let late_rms = rms(&l[latency + 24_000..latency + 48_000]);
        let end_rms = rms(&l[total_len - 4096..]);

        assert!(early_rms > 1e-3, "{mode:?}: missing early bloom tail");
        assert!(
            end_rms < early_rms * 0.25,
            "{mode:?}: tail did not decay (early={early_rms:e}, end={end_rms:e})"
        );

        let diff = rms(&l[latency + 2000..latency + 16_000]
            .iter()
            .zip(r[latency + 2000..latency + 16_000].iter())
            .map(|(a, b)| a - b)
            .collect::<Vec<_>>());
        assert!(diff > early_rms * 0.1, "{mode:?}: expected stereo tail");

        late_rms_by_mode[idx] = late_rms;
    }

    assert!(
        late_rms_by_mode[0] < late_rms_by_mode[1],
        "Room ({:e}) should decay tighter than Hall ({:e})",
        late_rms_by_mode[0],
        late_rms_by_mode[1]
    );

    // 2. Shimmer adds +12 st octave energy (880 Hz from 440 Hz).
    let run_shimmer_check = |dsp: &mut SummertimeDsp, mode: BloomMode| -> (f32, f32) {
        dsp.reset();
        let params = SummertimeParams {
            bloom: 0.9,
            bloom_mode: mode,
            bloom_mix: 1.0,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);
        let active_len = (0.45 * sr) as usize;
        let tail_len = (0.35 * sr) as usize;
        let mut l: Vec<f32> = (0..active_len + latency + tail_len)
            .map(|i| {
                if i < active_len {
                    0.5 * (TAU * 440.0 * i as f32 / sr).sin()
                } else {
                    0.0
                }
            })
            .collect();
        let mut r = l.clone();
        dsp.process(&mut l, &mut r, &params);
        let tail = &l[active_len + latency..];
        (dft_mag(tail, 440.0, sr), dft_mag(tail, 880.0, sr))
    };
    let (_, hall_oct) = run_shimmer_check(&mut dsp, BloomMode::Hall);
    let (shim_fund, shim_oct) = run_shimmer_check(&mut dsp, BloomMode::Shimmer);
    assert!(
        shim_oct > hall_oct * 5.0 && shim_oct > shim_fund * 0.05,
        "Shimmer missing +12 st octave (shim_oct={shim_oct:e}, shim_fund={shim_fund:e}, hall_oct={hall_oct:e})"
    );

    // 3. Smile ducks tail during loud input.
    let run_smile_duck = |sidechain: bool| -> f32 {
        let mut dsp = SummertimeDsp::new();
        dsp.prepare(sr, 4096);
        let params = SummertimeParams {
            bloom: 0.9,
            bloom_mode: BloomMode::Smile,
            bloom_mix: 1.0,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);
        let burst_len = (0.04 * sr) as usize;
        let settle_len = (0.04 * sr) as usize;
        let measure_len = (0.10 * sr) as usize;
        let total = burst_len + latency + settle_len + measure_len;
        let mut l: Vec<f32> = (0..total)
            .map(|i| {
                if i < burst_len {
                    0.6 * (TAU * 2000.0 * i as f32 / sr).sin()
                } else if sidechain {
                    0.8 * (TAU * 70.0 * (i - burst_len) as f32 / sr).sin()
                } else {
                    0.0
                }
            })
            .collect();
        let mut r = l.clone();
        dsp.process(&mut l, &mut r, &params);
        let start = burst_len + latency + settle_len;
        let wet_tail: Vec<f32> = (0..measure_len)
            .map(|k| {
                let sc = if sidechain {
                    0.8 * (TAU * 70.0 * (settle_len + k) as f32 / sr).sin()
                } else {
                    0.0
                };
                l[start + k] - sc
            })
            .collect();
        dft_mag(&wet_tail, 2000.0, sr)
    };
    let unducked = run_smile_duck(false);
    let ducked = run_smile_duck(true);
    assert!(
        ducked < unducked * 0.6,
        "Smile sidechain ducking failed (unducked={unducked:e}, ducked={ducked:e})"
    );
}

#[test]
fn sl4_tc_01_presets_table_consistency() {
    assert_eq!(PRESETS.len(), 10);

    let mut seen_names = Vec::with_capacity(PRESETS.len());
    for preset in &PRESETS {
        assert!(!preset.name.is_empty(), "preset name must not be empty");
        assert_eq!(
            preset.name,
            preset.name.to_ascii_lowercase(),
            "preset name must be lowercase: {}",
            preset.name
        );
        assert!(
            !seen_names.contains(&preset.name),
            "duplicate preset name: {}",
            preset.name
        );
        seen_names.push(preset.name);

        let label = preset.category.label();
        assert!(!label.is_empty());
        assert_eq!(label, label.to_ascii_lowercase());

        let p = &preset.params;
        for (field, val) in [
            ("warmth", p.warmth),
            ("warmth_mix", p.warmth_mix),
            ("dust", p.dust),
            ("dust_mix", p.dust_mix),
            ("air", p.air),
            ("air_mix", p.air_mix),
            ("wobble", p.wobble),
            ("wobble_mix", p.wobble_mix),
            ("noise", p.noise),
            ("noise_mix", p.noise_mix),
            ("bloom", p.bloom),
            ("bloom_mix", p.bloom_mix),
        ] {
            assert!(
                val.is_finite() && (0.0..=1.0).contains(&val),
                "{}: {field} out of 0..=1 range: {val}",
                preset.name
            );
        }

        assert!(
            p.out_gain_db.is_finite() && (-18.0..=12.0).contains(&p.out_gain_db),
            "{}: out_gain_db out of -18..=12 range: {}",
            preset.name,
            p.out_gain_db
        );
        assert!(!p.bypass, "{}: bypass must be false in table", preset.name);

        let bypassed = preset.apply(true);
        assert!(bypassed.bypass);
        let active = preset.apply(false);
        assert_eq!(active, preset.params);
    }

    assert_eq!(PRESETS[0].name, "default (clean)");
    assert_eq!(PRESETS[0].category, PresetCategory::Init);
    assert_eq!(PRESETS[0].params, SummertimeParams::default());

    let warm_sub = PRESETS
        .iter()
        .find(|p| p.name == "warm sub glue")
        .expect("missing warm sub glue preset");
    assert_eq!(warm_sub.category, PresetCategory::Bass);
    assert_eq!(warm_sub.params.wobble, 0.0);
}

#[test]
fn sl4_tc_01_presets_process_and_switch_cleanly_at_48k() {
    let sr = 48_000.0;
    let block_size = 128;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, block_size);

    // 1. Render every preset individually across active signal + silence tail.
    for preset in &PRESETS {
        dsp.reset();
        dsp.snap_params(&preset.params);

        let active_blocks = 24;
        let tail_blocks = 120;
        let mut l = vec![0.0_f32; block_size];
        let mut r = vec![0.0_f32; block_size];

        for blk in 0..(active_blocks + tail_blocks) {
            if blk < active_blocks {
                for i in 0..block_size {
                    let t = (blk * block_size + i) as f32 / sr;
                    let sig = 0.35 * (TAU * 220.0 * t).sin() + 0.15 * (TAU * 1320.0 * t).sin();
                    l[i] = sig;
                    r[i] = sig * 0.9;
                }
            } else {
                l.fill(0.0);
                r.fill(0.0);
            }

            let telemetry = dsp.process(&mut l, &mut r, &preset.params);
            assert!(
                telemetry.out_peak.is_finite() && telemetry.noise_activity.is_finite(),
                "{}: non-finite telemetry",
                preset.name
            );
            for (&sl, &sr_sample) in l.iter().zip(r.iter()) {
                assert!(
                    sl.is_finite() && sr_sample.is_finite(),
                    "{}: non-finite output sample",
                    preset.name
                );
                assert!(
                    !sl.is_subnormal() && !sr_sample.is_subnormal(),
                    "{}: subnormal output sample",
                    preset.name
                );
                assert!(
                    sl.abs() <= 1.16 && sr_sample.abs() <= 1.16,
                    "{}: output exceeded soft limiter ceiling: {sl}, {sr_sample}",
                    preset.name
                );
            }
        }

        assert_all_states_non_subnormal(&dsp, preset.name);
    }

    // 2. Sequential preset switching under continuous audio load without reset().
    dsp.reset();
    dsp.snap_params(&PRESETS[0].params);

    let mut l = vec![0.0_f32; block_size];
    let mut r = vec![0.0_f32; block_size];
    let switch_order = [0, 5, 1, 9, 3, 7, 4, 6, 2, 8, 0];

    for (step, &preset_idx) in switch_order.iter().enumerate() {
        let params = &PRESETS[preset_idx].params;
        for blk in 0..16 {
            let base = (step * 16 + blk) * block_size;
            for i in 0..block_size {
                let t = (base + i) as f32 / sr;
                let sig = 0.32 * (TAU * 330.0 * t).sin() + 0.12 * (TAU * 880.0 * t).sin();
                l[i] = sig;
                r[i] = -sig * 0.85;
            }
            let telemetry = dsp.process(&mut l, &mut r, params);
            assert!(telemetry.out_peak.is_finite());
            for (&sl, &sr_sample) in l.iter().zip(r.iter()) {
                assert!(
                    sl.is_finite() && sr_sample.is_finite(),
                    "switch step {step} ({}) produced non-finite output",
                    PRESETS[preset_idx].name
                );
                assert!(
                    !sl.is_subnormal() && !sr_sample.is_subnormal(),
                    "switch step {step} ({}) produced subnormal output",
                    PRESETS[preset_idx].name
                );
                assert!(
                    sl.abs() <= 1.16 && sr_sample.abs() <= 1.16,
                    "switch step {step} ({}) exceeded limiter ceiling: {sl}, {sr_sample}",
                    PRESETS[preset_idx].name
                );
            }
        }
    }

    assert_all_states_non_subnormal(&dsp, "sequential_preset_switch");
}

#[test]
fn v2_s1_tc_01_mono_all_modules_and_bypass_pdc() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 256);
    let latency = dsp.latency_samples();

    // 1. Bypass PDC alignment in mono.
    let bypass_params = SummertimeParams {
        warmth: 0.8,
        dust: 0.7,
        air: 0.6,
        wobble: 0.7,
        noise: 0.5,
        bloom: 0.6,
        bypass: true,
        ..SummertimeParams::default()
    };
    dsp.snap_params(&bypass_params);
    let mut impulse = vec![0.0_f32; latency + 64];
    impulse[0] = 0.5;
    dsp.process_mono(&mut impulse, &bypass_params);
    for (idx, &sample) in impulse.iter().enumerate() {
        assert!(sample.is_finite() && !sample.is_subnormal());
        let expected = if idx == latency { 0.5 } else { 0.0 };
        assert!(
            (sample - expected).abs() < 1e-6,
            "mono bypass PDC mismatch at {idx}: got {sample}, expected {expected}"
        );
    }

    // 2. Impulse, sine, and silence across all 6 modules and modes in mono.
    let mode_combos = [
        (
            WarmthMode::Tape,
            DustMode::Mpc,
            AirMode::Fresh,
            WobbleMode::Wow,
            NoiseMode::Tape,
            BloomMode::Room,
        ),
        (
            WarmthMode::Tube,
            DustMode::Vinyl,
            AirMode::Silk,
            WobbleMode::Tape,
            NoiseMode::Vinyl,
            BloomMode::Hall,
        ),
        (
            WarmthMode::Crunch,
            DustMode::Lofi,
            AirMode::Muff,
            WobbleMode::Warped,
            NoiseMode::Pink,
            BloomMode::Smile,
        ),
        (
            WarmthMode::Tape,
            DustMode::Mpc,
            AirMode::Fresh,
            WobbleMode::Tape,
            NoiseMode::Muff,
            BloomMode::Shimmer,
        ),
    ];

    for (combo_idx, &(wm, dm, am, wbm, nm, blm)) in mode_combos.iter().enumerate() {
        dsp.reset();
        let params = SummertimeParams {
            warmth: 0.75,
            warmth_mode: wm,
            warmth_mix: 0.85,
            dust: 0.65,
            dust_mode: dm,
            dust_mix: 0.8,
            air: 0.6,
            air_mode: am,
            air_mix: 0.85,
            wobble: 0.55,
            wobble_mode: wbm,
            wobble_mix: 0.75,
            noise: 0.5,
            noise_mode: nm,
            noise_mix: 0.9,
            bloom: 0.7,
            bloom_mode: blm,
            bloom_mix: 0.8,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        };
        dsp.snap_params(&params);

        let mut buf = vec![0.0_f32; 256];
        // Impulse + sine + 2s silence tail.
        for blk in 0..380 {
            buf.fill(0.0);
            if blk == 0 {
                buf[0] = 0.8;
            } else if blk < 16 {
                for (i, slot) in buf.iter_mut().enumerate() {
                    let t = (blk * 256 + i) as f32 / sr;
                    *slot = 0.4 * (TAU * 330.0 * t).sin();
                }
            }
            let tel = dsp.process_mono(&mut buf, &params);
            assert!(tel.out_peak.is_finite() && tel.noise_activity.is_finite());
            for &s in &buf {
                assert!(s.is_finite(), "combo {combo_idx} non-finite sample");
                assert!(!s.is_subnormal(), "combo {combo_idx} subnormal sample");
            }
        }
        assert_all_states_non_subnormal(&dsp, "v2_s1_tc_01_mono");
    }
}

#[test]
fn v2_s1_tc_02_mono_bloom_noise_energy_matches_stereo() {
    let sr = 48_000.0;
    let len = 8192;
    let rms = |xs: &[f32]| -> f32 {
        let sum_sq: f32 = xs.iter().map(|&x| x * x).sum();
        (sum_sq / xs.len() as f32).sqrt()
    };

    for bloom_mode in [
        BloomMode::Room,
        BloomMode::Hall,
        BloomMode::Smile,
        BloomMode::Shimmer,
    ] {
        for noise_mode in [
            NoiseMode::Tape,
            NoiseMode::Vinyl,
            NoiseMode::Pink,
            NoiseMode::Muff,
        ] {
            let params = SummertimeParams {
                noise: 0.75,
                noise_mode,
                noise_mix: 1.0,
                bloom: 0.8,
                bloom_mode,
                bloom_mix: 1.0,
                ..SummertimeParams::default()
            };

            let mut dsp_mono = SummertimeDsp::new();
            dsp_mono.prepare(sr, len);
            dsp_mono.snap_params(&params);

            let mut dsp_stereo = SummertimeDsp::new();
            dsp_stereo.prepare(sr, len);
            dsp_stereo.snap_params(&params);

            let mut mono = vec![0.0_f32; len];
            let mut left = vec![0.0_f32; len];
            let mut right = vec![0.0_f32; len];
            for i in 0..len {
                let t = i as f32 / sr;
                let s = 0.3 * (TAU * 220.0 * t).sin() + 0.15 * (TAU * 880.0 * t).sin();
                mono[i] = s;
                left[i] = s;
                right[i] = s;
            }

            dsp_mono.process_mono(&mut mono, &params);
            dsp_stereo.process(&mut left, &mut right, &params);

            let mono_rms = rms(&mono).max(1e-9);
            let stereo_rms = rms(&left).max(1e-9);
            let diff_db = 20.0 * (mono_rms / stereo_rms).log10();
            assert!(
                diff_db.abs() <= 1.5,
                "energy mismatch for {bloom_mode:?}/{noise_mode:?}: {diff_db:.3} dB"
            );
        }
    }
}

#[test]
fn v2_s1_tc_03_mono_to_stereo_preserves_width() {
    let sr = 48_000.0;
    let len = 2048;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, len);

    let input: Vec<f32> = (0..len)
        .map(|i| 0.35 * (TAU * 440.0 * i as f32 / sr).sin())
        .collect();

    // Active noise + bloom: L and R must diverge (stereo width preserved).
    let wet_params = SummertimeParams {
        noise: 0.7,
        noise_mode: NoiseMode::Vinyl,
        noise_mix: 1.0,
        bloom: 0.75,
        bloom_mode: BloomMode::Hall,
        bloom_mix: 1.0,
        ..SummertimeParams::default()
    };
    dsp.snap_params(&wet_params);
    let mut left = input.clone();
    let mut right = input.clone();
    dsp.process(&mut left, &mut right, &wet_params);
    let max_lr_diff = left
        .iter()
        .zip(right.iter())
        .map(|(l, r)| (l - r).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_lr_diff > 1e-3,
        "expected stereo spread in 1->2 with active noise+bloom, got diff={max_lr_diff}"
    );

    // Disabled noise + bloom (and wobble/dust dither): L == R.
    dsp.reset();
    let mono_fx_params = SummertimeParams {
        warmth: 0.6,
        air: 0.4,
        ..SummertimeParams::default()
    };
    dsp.snap_params(&mono_fx_params);
    let mut left_eq = input.clone();
    let mut right_eq = input;
    dsp.process(&mut left_eq, &mut right_eq, &mono_fx_params);
    for (i, (l, r)) in left_eq.iter().zip(right_eq.iter()).enumerate() {
        assert!(
            (l - r).abs() <= 1e-6,
            "expected L == R without stereo FX at {i}: l={l}, r={r}"
        );
    }
}

#[test]
fn v2_s2_module_bypass_crossfade_is_click_free() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 64);

    let mut params = SummertimeParams {
        warmth: 0.85,
        dust: 0.7,
        air: 0.65,
        wobble: 0.5,
        noise: 0.6,
        bloom: 0.75,
        ..SummertimeParams::default()
    };
    dsp.snap_params(&params);

    let mut l = [0.0_f32; 64];
    let mut r = [0.0_f32; 64];
    let mut prev_l = 0.0_f32;
    let mut max_delta = 0.0_f32;

    for blk in 0..40 {
        for i in 0..64 {
            let t = (blk * 64 + i) as f32 / sr;
            let s = 0.25 * (TAU * 220.0 * t).sin();
            l[i] = s;
            r[i] = s;
        }
        if blk == 10 {
            params.warmth_bypass = true;
            params.dust_bypass = true;
            params.air_bypass = true;
            params.wobble_bypass = true;
            params.noise_bypass = true;
            params.bloom_bypass = true;
        } else if blk == 25 {
            params.warmth_bypass = false;
            params.dust_bypass = false;
            params.air_bypass = false;
            params.wobble_bypass = false;
            params.noise_bypass = false;
            params.bloom_bypass = false;
        }
        dsp.process(&mut l, &mut r, &params);
        for &sample in &l {
            assert!(sample.is_finite() && !sample.is_subnormal());
            max_delta = max_delta.max((sample - prev_l).abs());
            prev_l = sample;
        }
    }
    assert!(
        max_delta < 0.08,
        "module bypass crossfade produced click: max_delta={max_delta}"
    );
}

const STRESS_SAMPLE_RATES: [f32; 8] = [
    8_000.0, 11_025.0, 44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0, 384_000.0,
];

fn all_module_mode_combos() -> [(
    WarmthMode,
    DustMode,
    AirMode,
    WobbleMode,
    NoiseMode,
    BloomMode,
); 4] {
    [
        (
            WarmthMode::Tape,
            DustMode::Mpc,
            AirMode::Fresh,
            WobbleMode::Wow,
            NoiseMode::Tape,
            BloomMode::Room,
        ),
        (
            WarmthMode::Tube,
            DustMode::Vinyl,
            AirMode::Silk,
            WobbleMode::Tape,
            NoiseMode::Vinyl,
            BloomMode::Hall,
        ),
        (
            WarmthMode::Crunch,
            DustMode::Lofi,
            AirMode::Muff,
            WobbleMode::Warped,
            NoiseMode::Pink,
            BloomMode::Smile,
        ),
        (
            WarmthMode::Crunch,
            DustMode::Lofi,
            AirMode::Fresh,
            WobbleMode::Warped,
            NoiseMode::Muff,
            BloomMode::Shimmer,
        ),
    ]
}

fn assert_clean_audio_block(left: &[f32], right: &[f32], tel: ProcessTelemetry, label: &str) {
    assert!(
        tel.out_peak.is_finite() && tel.noise_activity.is_finite(),
        "{label}: non-finite telemetry: {tel:?}"
    );
    for (i, (&l, &r)) in left.iter().zip(right.iter()).enumerate() {
        assert!(
            l.is_finite() && r.is_finite(),
            "{label}: non-finite sample at {i}: l={l}, r={r}"
        );
        assert!(
            !l.is_subnormal() && !r.is_subnormal(),
            "{label}: subnormal sample at {i}: l={l:e}, r={r:e}"
        );
        assert!(
            l.abs() <= 1.16 && r.abs() <= 1.16,
            "{label}: exceeded soft limiter ceiling at {i}: l={l}, r={r}"
        );
    }
}

#[test]
fn v3_s3_tc_01_sample_rate_matrix_all_modules_and_presets() {
    for &sr in &STRESS_SAMPLE_RATES {
        let mut dsp = SummertimeDsp::new();
        dsp.prepare(sr, 512);
        let latency = dsp.latency_samples();
        assert!(latency >= 4, "sr={sr}: invalid latency {latency}");

        let active_len = (latency + 1024).min(4096);
        let silence_len = 512;

        // 1. Every mode of all 6 modules at high drive across 8..384 kHz.
        for (idx, &(wm, dm, am, wbm, nm, blm)) in all_module_mode_combos().iter().enumerate() {
            dsp.reset();
            let params = SummertimeParams {
                warmth: 0.95,
                warmth_mode: wm,
                warmth_mix: 0.9,
                dust: 0.95,
                dust_mode: dm,
                dust_mix: 0.9,
                air: 0.95,
                air_mode: am,
                air_mix: 0.9,
                wobble: 0.95,
                wobble_mode: wbm,
                wobble_mix: 1.0,
                noise: 0.9,
                noise_mode: nm,
                noise_mix: 0.9,
                bloom: 0.95,
                bloom_mode: blm,
                bloom_mix: 0.9,
                out_gain_db: 6.0,
                bypass: false,
                ..SummertimeParams::DEFAULT
            };
            dsp.snap_params(&params);

            let mut l: Vec<f32> = (0..active_len)
                .map(|i| {
                    let t = i as f32 / sr;
                    let imp = if i == 0 { 0.8 } else { 0.0 };
                    imp + 0.35 * (TAU * 220.0 * t).sin() + 0.2 * (TAU * 3500.0 * t).sin()
                })
                .collect();
            let mut r: Vec<f32> = l.iter().map(|&x| -0.9 * x).collect();
            let tel = dsp.process(&mut l, &mut r, &params);
            assert_clean_audio_block(&l, &r, tel, &format!("sr={sr} combo={idx} active"));

            let mut zl = vec![0.0_f32; silence_len];
            let mut zr = vec![0.0_f32; silence_len];
            let tel_s = dsp.process(&mut zl, &mut zr, &params);
            assert_clean_audio_block(&zl, &zr, tel_s, &format!("sr={sr} combo={idx} silence"));
            assert_all_states_non_subnormal(&dsp, &format!("sr={sr} combo={idx}"));
        }

        // 2. All 10 built-in presets across 8..384 kHz.
        for preset in &PRESETS {
            dsp.reset();
            dsp.snap_params(&preset.params);
            let len = latency + 512;
            let mut l: Vec<f32> = (0..len)
                .map(|i| 0.4 * (TAU * 440.0 * i as f32 / sr).sin())
                .collect();
            let mut r = l.clone();
            let tel = dsp.process(&mut l, &mut r, &preset.params);
            assert_clean_audio_block(&l, &r, tel, &format!("sr={sr} preset={}", preset.name));
            assert_all_states_non_subnormal(&dsp, &format!("sr={sr} preset={}", preset.name));
        }
    }
}

#[test]
fn v3_s3_tc_02_irregular_buffers_and_reprepare_preserves_state() {
    let sr = 48_000.0;
    let block_sizes = [1_usize, 3, 17, 64, 4096, 8192, 17, 3, 1];
    let total_len: usize = block_sizes.iter().sum();

    let params = SummertimeParams {
        warmth: 0.75,
        warmth_mode: WarmthMode::Tube,
        dust: 0.65,
        dust_mode: DustMode::Mpc,
        air: 0.6,
        air_mode: AirMode::Fresh,
        wobble: 0.55,
        wobble_mode: WobbleMode::Tape,
        noise: 0.5,
        noise_mode: NoiseMode::Vinyl,
        bloom: 0.7,
        bloom_mode: BloomMode::Shimmer,
        ..SummertimeParams::DEFAULT
    };

    let src_l: Vec<f32> = (0..total_len)
        .map(|i| {
            let t = i as f32 / sr;
            0.35 * (TAU * 220.0 * t).sin() + 0.15 * (TAU * 1760.0 * t).sin()
        })
        .collect();
    let src_r: Vec<f32> = src_l.iter().map(|&x| -0.8 * x).collect();

    // 1. Stereo stream parity: irregular [1, 3, 17, 64, 4096, 8192, ...] vs fixed 128-sample blocks.
    let mut dsp_irreg = SummertimeDsp::new();
    dsp_irreg.prepare(sr, 8192);
    dsp_irreg.snap_params(&params);

    let mut dsp_ref = SummertimeDsp::new();
    dsp_ref.prepare(sr, 128);
    dsp_ref.snap_params(&params);

    let mut irreg_l = src_l.clone();
    let mut irreg_r = src_r.clone();
    let mut offset = 0;
    for &blk in &block_sizes {
        let tel = dsp_irreg.process(
            &mut irreg_l[offset..offset + blk],
            &mut irreg_r[offset..offset + blk],
            &params,
        );
        assert_clean_audio_block(
            &irreg_l[offset..offset + blk],
            &irreg_r[offset..offset + blk],
            tel,
            &format!("irreg_blk={blk}"),
        );
        offset += blk;
    }

    let mut ref_l = src_l.clone();
    let mut ref_r = src_r.clone();
    for start in (0..total_len).step_by(128) {
        let end = (start + 128).min(total_len);
        dsp_ref.process(&mut ref_l[start..end], &mut ref_r[start..end], &params);
    }

    for i in 0..total_len {
        assert!(
            (irreg_l[i] - ref_l[i]).abs() < 1e-5 && (irreg_r[i] - ref_r[i]).abs() < 1e-5,
            "irregular vs 128-block mismatch at {i}: irreg=({}, {}), ref=({}, {})",
            irreg_l[i],
            irreg_r[i],
            ref_l[i],
            ref_r[i]
        );
    }

    // 2. Mono irregular blocks also match fixed 128-sample mono processing.
    let mut dsp_mono_irreg = SummertimeDsp::new();
    dsp_mono_irreg.prepare(sr, 8192);
    dsp_mono_irreg.snap_params(&params);
    let mut dsp_mono_ref = SummertimeDsp::new();
    dsp_mono_ref.prepare(sr, 128);
    dsp_mono_ref.snap_params(&params);

    let mut mono_irreg = src_l.clone();
    let mut mono_ref = src_l.clone();
    offset = 0;
    for &blk in &block_sizes {
        dsp_mono_irreg.process_mono(&mut mono_irreg[offset..offset + blk], &params);
        offset += blk;
    }
    for start in (0..total_len).step_by(128) {
        let end = (start + 128).min(total_len);
        dsp_mono_ref.process_mono(&mut mono_ref[start..end], &params);
    }
    for i in 0..total_len {
        assert!(
            (mono_irreg[i] - mono_ref[i]).abs() < 1e-5,
            "mono irregular mismatch at {i}"
        );
    }

    // 3. Re-calling prepare() with changed max_block_size at the same sample rate preserves
    // DryDelay and Bloom reverb tail without reset().
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 64);
    let latency = dsp.latency_samples();
    let bypass_params = SummertimeParams {
        bypass: true,
        ..SummertimeParams::DEFAULT
    };
    dsp.snap_params(&bypass_params);

    let first_chunk = latency / 2;
    let mut l1 = vec![0.0_f32; first_chunk];
    let mut r1 = vec![0.0_f32; first_chunk];
    l1[0] = 0.75;
    r1[0] = -0.75;
    dsp.process(&mut l1, &mut r1, &bypass_params);

    // Resize max_block_size up (64 -> 8192) and down (8192 -> 16) without reset().
    dsp.prepare(sr, 8192);
    dsp.prepare(sr, 16);

    let rest_len = latency - first_chunk + 16;
    let mut l2 = vec![0.0_f32; rest_len];
    let mut r2 = vec![0.0_f32; rest_len];
    dsp.process(&mut l2, &mut r2, &bypass_params);
    let idx = latency - first_chunk;
    assert!(
        (l2[idx] - 0.75).abs() < 1e-6 && (r2[idx] + 0.75).abs() < 1e-6,
        "DryDelay lost impulse after prepare() resize: got ({}, {})",
        l2[idx],
        r2[idx]
    );

    // Same for Bloom tail preservation across prepare() resize.
    dsp.reset();
    let bloom_params = SummertimeParams {
        bloom: 0.9,
        bloom_mode: BloomMode::Hall,
        bloom_mix: 1.0,
        ..SummertimeParams::DEFAULT
    };
    dsp.snap_params(&bloom_params);
    let mut bl = vec![0.0_f32; 2048];
    let mut br = vec![0.0_f32; 2048];
    bl[0] = 0.9;
    br[0] = 0.9;
    dsp.process(&mut bl, &mut br, &bloom_params);

    dsp.prepare(sr, 4096);
    dsp.prepare(sr, 32);

    let mut tail_l = vec![0.0_f32; 1024];
    let mut tail_r = vec![0.0_f32; 1024];
    dsp.process(&mut tail_l, &mut tail_r, &bloom_params);
    assert!(
        rms(&tail_l) > 1e-3,
        "Bloom reverb tail torn after prepare() resize: rms={:e}",
        rms(&tail_l)
    );
}

#[test]
fn v3_s3_tc_03_fuzz_nan_inf_extreme_impulses_and_silence() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 512);

    let mut cases: Vec<(&str, SummertimeParams)> = all_module_mode_combos()
        .into_iter()
        .enumerate()
        .map(|(i, (wm, dm, am, wbm, nm, blm))| {
            (
                match i {
                    0 => "combo_0",
                    1 => "combo_1",
                    2 => "combo_2",
                    _ => "combo_3",
                },
                SummertimeParams {
                    warmth: 1.0,
                    warmth_mode: wm,
                    warmth_mix: 1.0,
                    dust: 1.0,
                    dust_mode: dm,
                    dust_mix: 1.0,
                    air: 1.0,
                    air_mode: am,
                    air_mix: 1.0,
                    wobble: 1.0,
                    wobble_mode: wbm,
                    wobble_mix: 1.0,
                    noise: 1.0,
                    noise_mode: nm,
                    noise_mix: 1.0,
                    bloom: 1.0,
                    bloom_mode: blm,
                    bloom_mix: 1.0,
                    out_gain_db: 12.0,
                    bypass: false,
                    ..SummertimeParams::DEFAULT
                },
            )
        })
        .collect();

    for preset in &PRESETS {
        cases.push((preset.name, preset.params));
    }

    // Also include a case with NaN/Inf parameter values.
    cases.push((
        "nan_inf_params",
        SummertimeParams {
            warmth: f32::NAN,
            warmth_mix: f32::INFINITY,
            dust: f32::NEG_INFINITY,
            air: f32::NAN,
            wobble: f32::INFINITY,
            noise: f32::NAN,
            bloom: f32::INFINITY,
            out_gain_db: f32::NAN,
            ..SummertimeParams::DEFAULT
        },
    ));

    let fuzz_vals = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        100.0,
        -100.0,
        1e-35,
        -1e-35,
        0.5,
        -0.5,
        0.0,
    ];

    let silence_blocks = (5.0 * sr) as usize / 256;
    let mut zl = vec![0.0_f32; 256];
    let mut zr = vec![0.0_f32; 256];

    for (label, params) in cases {
        dsp.reset();
        dsp.snap_params(&params);

        // Deterministic fuzz burst of 1024 samples mixing NaN/Inf/+/-100.0/subnormals.
        let mut rng: u32 = 0xDEAD_BEEF;
        let mut fl = vec![0.0_f32; 1024];
        let mut fr = vec![0.0_f32; 1024];
        for i in 0..1024 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            fl[i] = fuzz_vals[(rng as usize) % fuzz_vals.len()];
            fr[i] = fuzz_vals[((rng >> 8) as usize) % fuzz_vals.len()];
        }
        let tel_f = dsp.process(&mut fl, &mut fr, &params);
        assert_clean_audio_block(&fl, &fr, tel_f, &format!("{label}_fuzz"));

        // 5 seconds of silence: tails must decay to <= 1e-6 with zero subnormals.
        for blk in 0..silence_blocks {
            zl.fill(0.0);
            zr.fill(0.0);
            let tel_s = dsp.process(&mut zl, &mut zr, &params);
            if blk + 1 == silence_blocks {
                assert_clean_audio_block(&zl, &zr, tel_s, &format!("{label}_silence_end"));
            }
        }

        let max_tail = zl
            .iter()
            .chain(zr.iter())
            .fold(0.0_f32, |acc, &x| acc.max(x.abs()));
        assert!(
            max_tail <= 1e-6,
            "{label}: failed to converge to silence after 5s: max_tail={max_tail:e}"
        );
        assert_all_states_non_subnormal(&dsp, label);
    }
}

#[test]
fn v3_s3_tc_04_rapid_automation_and_offline_vs_realtime_parity() {
    // 1. Latency accuracy across the entire 8..384 kHz grid.
    for &sr in &STRESS_SAMPLE_RATES {
        let mut dsp = SummertimeDsp::new();
        dsp.prepare(sr, 256);
        let lat = dsp.latency_samples();
        assert_eq!(lat, latency_samples_for_rate(sr));

        let bypass_params = SummertimeParams {
            bypass: true,
            ..SummertimeParams::DEFAULT
        };
        dsp.snap_params(&bypass_params);
        let mut l = vec![0.0_f32; lat + 16];
        let mut r = vec![0.0_f32; lat + 16];
        l[0] = 0.9;
        r[0] = -0.9;
        dsp.process(&mut l, &mut r, &bypass_params);
        assert!(
            (l[lat] - 0.9).abs() < 1e-6 && (r[lat] + 0.9).abs() < 1e-6,
            "sr={sr}: latency_samples={lat} misaligned"
        );
    }

    // 2. Rapid simultaneous modulation of all 26 parameters across irregular sub-blocks.
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 512);
    let sub_blocks = [1_usize, 3, 7, 16, 64, 128];
    let mut sample_idx = 0_usize;

    for step in 0..320 {
        let phase = step as f32 * 0.13;
        let u = |k: f32| 0.5 + 0.5 * (phase * k).sin();
        let params = SummertimeParams {
            warmth: u(1.1),
            warmth_mode: [WarmthMode::Tape, WarmthMode::Tube, WarmthMode::Crunch][step % 3],
            warmth_mix: u(1.3),
            dust: u(1.7),
            dust_mode: [DustMode::Mpc, DustMode::Vinyl, DustMode::Lofi][(step + 1) % 3],
            dust_mix: u(1.9),
            air: u(2.3),
            air_mode: [AirMode::Fresh, AirMode::Silk, AirMode::Muff][(step + 2) % 3],
            air_mix: u(2.9),
            wobble: u(3.1),
            wobble_mode: [WobbleMode::Wow, WobbleMode::Tape, WobbleMode::Warped][step % 3],
            wobble_mix: u(3.7),
            noise: u(4.1),
            noise_mode: [
                NoiseMode::Tape,
                NoiseMode::Vinyl,
                NoiseMode::Pink,
                NoiseMode::Muff,
            ][step % 4],
            noise_mix: u(4.3),
            bloom: u(4.7),
            bloom_mode: [
                BloomMode::Room,
                BloomMode::Hall,
                BloomMode::Smile,
                BloomMode::Shimmer,
            ][(step + 1) % 4],
            bloom_mix: u(5.3),
            out_gain_db: -18.0 + 30.0 * u(5.9),
            bypass: step % 29 == 0,
            warmth_bypass: step % 17 == 0,
            dust_bypass: step % 19 == 0,
            air_bypass: step % 23 == 0,
            wobble_bypass: step % 31 == 0,
            noise_bypass: step % 37 == 0,
            bloom_bypass: step % 41 == 0,
        };

        let blk = sub_blocks[step % sub_blocks.len()];
        let mut l: Vec<f32> = (0..blk)
            .map(|i| 0.35 * (TAU * 330.0 * (sample_idx + i) as f32 / sr).sin())
            .collect();
        let mut r: Vec<f32> = l.iter().map(|&x| -0.9 * x).collect();
        let tel = dsp.process(&mut l, &mut r, &params);
        assert_clean_audio_block(&l, &r, tel, &format!("rapid_auto_step={step}"));
        sample_idx += blk;
    }
    assert_all_states_non_subnormal(&dsp, "rapid_auto_end");

    // 3. Offline (4096-sample block) vs Real-Time (64-sample blocks) parity.
    let seg_len = 4096;
    let segments = 4;
    let total = seg_len * segments;
    let src_l: Vec<f32> = (0..total)
        .map(|i| {
            let t = i as f32 / sr;
            0.3 * (TAU * 220.0 * t).sin() + 0.15 * (TAU * 1320.0 * t).sin()
        })
        .collect();
    let src_r = src_l.clone();

    let schedule = [
        SummertimeParams {
            warmth: 0.7,
            dust: 0.5,
            air: 0.4,
            wobble: 0.5,
            noise: 0.4,
            bloom: 0.6,
            ..SummertimeParams::DEFAULT
        },
        SummertimeParams {
            warmth: 0.9,
            warmth_mode: WarmthMode::Crunch,
            dust: 0.8,
            dust_mode: DustMode::Lofi,
            air: 0.7,
            air_mode: AirMode::Muff,
            wobble: 0.65,
            wobble_mode: WobbleMode::Warped,
            noise: 0.6,
            noise_mode: NoiseMode::Vinyl,
            bloom: 0.8,
            bloom_mode: BloomMode::Shimmer,
            out_gain_db: 3.0,
            ..SummertimeParams::DEFAULT
        },
        SummertimeParams {
            bypass: true,
            ..SummertimeParams::DEFAULT
        },
        SummertimeParams {
            warmth: 0.5,
            bloom: 0.7,
            bloom_mode: BloomMode::Smile,
            ..SummertimeParams::DEFAULT
        },
    ];

    let mut offline_dsp = SummertimeDsp::new();
    offline_dsp.prepare(sr, seg_len);
    offline_dsp.snap_params(&schedule[0]);

    let mut rt_dsp = SummertimeDsp::new();
    rt_dsp.prepare(sr, 64);
    rt_dsp.snap_params(&schedule[0]);

    let mut off_l = src_l.clone();
    let mut off_r = src_r.clone();
    let mut rt_l = src_l;
    let mut rt_r = src_r;

    for (seg, params) in schedule.iter().enumerate() {
        let start = seg * seg_len;
        let end = start + seg_len;
        offline_dsp.process(&mut off_l[start..end], &mut off_r[start..end], params);
        for sub in (start..end).step_by(64) {
            rt_dsp.process(&mut rt_l[sub..sub + 64], &mut rt_r[sub..sub + 64], params);
        }
    }

    for i in 0..total {
        assert!(
            (off_l[i] - rt_l[i]).abs() < 1e-5 && (off_r[i] - rt_r[i]).abs() < 1e-5,
            "offline vs real-time parity mismatch at {i}: off=({}, {}), rt=({}, {})",
            off_l[i],
            off_r[i],
            rt_l[i],
            rt_r[i]
        );
    }
}
