//! Unit tests covering SLICE-01 criteria: DSP-01, DSP-02, SL1-TC-02..05.

use core::f32::consts::TAU;

use super::*;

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

#[test]
fn dsp_01_no_subnormals_and_silence_convergence() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 512);

    let params = SummertimeParams {
        warmth: 0.85,
        wobble: 0.35,
        dust: 0.5,
        air: 0.6,
        noise: 0.8,
        noise_mode: NoiseMode::Vinyl,
        mix: 1.0,
        out_gain_db: 0.0,
        bypass: false,
    };
    dsp.snap_params(&params);

    // 1. Feed 0.25s of 1 kHz sine + impulse.
    let active_len = (0.25 * sr) as usize;
    let mut left: Vec<f32> = (0..active_len)
        .map(|i| 0.5 * (TAU * 1000.0 * i as f32 / sr).sin())
        .collect();
    left[0] += 0.4;
    let mut right = left.clone();
    dsp.process(&mut left, &mut right, &params);

    // 2. Feed 2.0 seconds of exact zeros across 256-sample blocks.
    let zero_blocks = (2.0 * sr) as usize / 256;
    let mut z_l = vec![0.0_f32; 256];
    let mut z_r = vec![0.0_f32; 256];
    for _ in 0..zero_blocks {
        z_l.fill(0.0);
        z_r.fill(0.0);
        dsp.process(&mut z_l, &mut z_r, &params);
    }

    // Check zero subnormals in all internal states.
    for v in dsp.warmth.state_values() {
        assert!(!v.is_subnormal(), "warmth state subnormal: {v:e}");
    }
    for v in dsp.dust.state_values() {
        assert!(!v.is_subnormal(), "dust state subnormal: {v:e}");
    }
    for v in dsp.air.state_values() {
        assert!(!v.is_subnormal(), "air state subnormal: {v:e}");
    }
    for v in dsp.noise.state_values() {
        assert!(!v.is_subnormal(), "noise state subnormal: {v:e}");
    }

    // Check output converged to exact 0.0.
    let max_tail = z_l
        .iter()
        .chain(z_r.iter())
        .fold(0.0_f32, |acc, &x| acc.max(x.abs()));
    assert!(
        max_tail <= 1e-6,
        "output failed to converge to silence: max_tail={max_tail:e}"
    );
}

#[test]
fn dsp_02_extreme_inputs_no_nan_inf_bounded_output() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 512);

    let params = SummertimeParams {
        warmth: 1.0,
        wobble: 1.0,
        dust: 1.0,
        air: 1.0,
        noise: 1.0,
        noise_mode: NoiseMode::Vinyl,
        mix: 1.0,
        out_gain_db: 12.0,
        bypass: false,
    };
    dsp.snap_params(&params);

    let mut left = vec![0.0_f32; 512];
    let mut right = vec![0.0_f32; 512];
    for i in 0..512 {
        left[i] = match i % 5 {
            0 => 10.0,
            1 => -10.0,
            2 => 1e-30,
            3 => f32::NAN,
            _ => f32::INFINITY,
        };
        right[i] = if i % 2 == 0 { -10.0 } else { 10.0 };
    }

    let telemetry = dsp.process(&mut left, &mut right, &params);
    assert!(telemetry.out_peak.is_finite());

    for (&l, &r) in left.iter().zip(right.iter()) {
        assert!(l.is_finite() && r.is_finite(), "non-finite output detected");
        assert!(
            l.abs() <= 1.16 && r.abs() <= 1.16,
            "output exceeded limiter ceiling: {l}, {r}"
        );
    }
}

#[test]
fn sl1_tc_02_pdc_alignment_across_sample_rates() {
    for &sr in &[44_100.0_f32, 48_000.0, 96_000.0] {
        let mut dsp = SummertimeDsp::new();
        dsp.prepare(sr, 1024);
        let latency = dsp.latency_samples();
        assert!(latency > 0);

        let params = SummertimeParams {
            wobble: 0.0,
            mix: 0.5,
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
                assert!((l - 1.0).abs() < 1e-6, "sr={sr}: left impulse={l} at {i}");
                assert!((r + 1.0).abs() < 1e-6, "sr={sr}: right impulse={r} at {i}");
            } else {
                assert!(
                    l.abs() < 1e-6 && r.abs() < 1e-6,
                    "sr={sr}: unexpected echo at sample {i} (latency={latency}): l={l}, r={r}"
                );
            }
        }
    }
}

#[test]
fn sl1_tc_03_warmth_bypass_harmonics_and_autogain() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);
    let latency = dsp.latency_samples();

    // 1. Bit-exact bypass when Warmth = 0.0 (accounting for PDC).
    let bypass_params = SummertimeParams::default();
    dsp.snap_params(&bypass_params);
    let len = 4096;
    let src: Vec<f32> = (0..len)
        .map(|i| 0.5 * (TAU * 1000.0 * i as f32 / sr).sin())
        .collect();
    let mut l = src.clone();
    let mut r = src.clone();
    dsp.process(&mut l, &mut r, &bypass_params);
    for i in latency..len {
        assert_eq!(l[i], src[i - latency], "warmth=0.0 not bit-exact at {i}");
        assert_eq!(r[i], src[i - latency], "warmth=0.0 not bit-exact at {i}");
    }

    // 2. Warmth = 0.5 and 1.0: both even (2 kHz) and odd (3 kHz) harmonics + RMS within +-1.5 dB.
    let dry_rms = rms(&src[1000..]);
    for &warmth_val in &[0.5_f32, 1.0_f32] {
        dsp.reset();
        let params = SummertimeParams {
            warmth: warmth_val,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);

        let mut wl = src.clone();
        let mut wr = src.clone();
        dsp.process(&mut wl, &mut wr, &params);

        let steady = &wl[1000..3880]; // 2880 samples = exact 60 cycles of 1 kHz at 48 kHz
        let h1 = dft_mag(steady, 1000.0, sr);
        let h2 = dft_mag(steady, 2000.0, sr);
        let h3 = dft_mag(steady, 3000.0, sr);
        assert!(
            h2 > h1 * 0.01,
            "warmth={warmth_val}: missing 2nd harmonic (h2={h2}, h1={h1})"
        );
        assert!(
            h3 > h1 * 0.01,
            "warmth={warmth_val}: missing 3rd harmonic (h3={h3}, h1={h1})"
        );

        let wet_rms = rms(steady);
        let diff_db = 20.0 * (wet_rms / dry_rms).log10();
        assert!(
            diff_db.abs() <= 1.5,
            "warmth={warmth_val}: RMS shift {diff_db:.2} dB exceeded +-1.5 dB"
        );
    }
}

#[test]
fn sl1_tc_04_air_unipolar_modes() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);
    let latency = dsp.latency_samples();

    // 1. End-to-end DSP bypass when air = 0.0 (after PDC latency).
    let bypass_params = SummertimeParams::default();
    dsp.snap_params(&bypass_params);
    let len = 4800;
    let src: Vec<f32> = (0..len)
        .map(|i| 0.4 * (TAU * 10_000.0 * i as f32 / sr).sin())
        .collect();
    let mut l = src.clone();
    let mut r = src.clone();
    dsp.process(&mut l, &mut r, &bypass_params);
    for i in latency..len {
        assert!((l[i] - src[i - latency]).abs() < 1e-6);
    }

    // 2. End-to-end Fresh Air: enriches 4 kHz harmonics and boosts quiet HF without sibilant blowup.
    dsp.reset();
    let fresh_params = SummertimeParams {
        air: 1.0,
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
    assert!(
        h2_mid > h1_mid * 0.01,
        "Fresh Air missing harmonic enrichment (h2={h2_mid}, h1={h1_mid})"
    );
    assert!(
        hf_out > 0.08 * 1.4,
        "Fresh Air failed to lift 12 kHz content: hf_out={hf_out}"
    );

    // 3. Direct AirMode checks on wideband/HF/sibilant signals: Fresh, Silk, Muff.
    let measure_air_db = |air: &mut air::Air, mode: AirMode, freq_hz: f32, amp: f32| -> f32 {
        air.prepare(sr);
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let x = amp * (TAU * freq_hz * i as f32 / sr).sin();
            out.push(air.process([x, x], 1.0, 1.0, mode)[0]);
        }
        let out_rms = rms(&out[2400..]);
        let in_rms = amp * core::f32::consts::FRAC_1_SQRT_2;
        20.0 * (out_rms / in_rms).log10()
    };

    let mut air_mod = air::Air::new();
    let fresh_quiet_hf = measure_air_db(&mut air_mod, AirMode::Fresh, 12_000.0, 0.05);
    let fresh_loud_sib = measure_air_db(&mut air_mod, AirMode::Fresh, 7000.0, 0.85);
    assert!(
        fresh_quiet_hf > 3.0 && fresh_loud_sib < fresh_quiet_hf - 2.5,
        "Fresh sibilance leveling failed: quiet={fresh_quiet_hf:.2} dB, loud={fresh_loud_sib:.2} dB"
    );

    let silk_dip = measure_air_db(&mut air_mod, AirMode::Silk, 280.0, 0.25);
    let silk_hf = measure_air_db(&mut air_mod, AirMode::Silk, 13_000.0, 0.06);
    assert!(
        silk_dip < -1.0 && silk_hf > 3.0,
        "Silk profile unexpected: dip_280={silk_dip:.2} dB, hf_13k={silk_hf:.2} dB"
    );

    let muff_low = measure_air_db(&mut air_mod, AirMode::Muff, 100.0, 0.35);
    let muff_high = measure_air_db(&mut air_mod, AirMode::Muff, 10_000.0, 0.35);
    assert!(
        muff_low.abs() < 0.6 && muff_high < -15.0,
        "Muff LPF unexpected: low={muff_low:.2} dB, high={muff_high:.2} dB"
    );
}

#[test]
fn sl1_tc_05_noise_decay_decorrelation_and_modes() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);

    let latency = dsp.latency_samples();

    for &mode in &[NoiseMode::Tape, NoiseMode::Vinyl] {
        dsp.reset();
        let params = SummertimeParams {
            noise: 1.0,
            noise_mode: mode,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);

        // 1. Trigger envelope with 100 ms tone burst, then check decorrelation and decay in silence.
        let burst_len = (0.1 * sr) as usize;
        let mut bl = vec![0.4_f32; burst_len];
        let mut br = vec![0.4_f32; burst_len];
        dsp.process(&mut bl, &mut br, &params);

        // Skip PDC latency tail of the burst, then inspect 40 ms of pure noise.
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

        if mode == NoiseMode::Tape {
            let max_sample = el_tail
                .iter()
                .chain(er_tail.iter())
                .fold(0.0_f32, |m, &x| m.max(x.abs()));
            assert!(
                max_sample < 0.05,
                "Tape mode should not emit loud vinyl spikes: {max_sample}"
            );
        }

        // Wait another 450 ms of silence: noise should decay significantly (> 30 dB below early tail).
        let decay_len = (0.45 * sr) as usize;
        let mut dl = vec![0.0_f32; decay_len];
        let mut dr = vec![0.0_f32; decay_len];
        dsp.process(&mut dl, &mut dr, &params);
        let tail_rms = rms(&dl[decay_len - 1024..]);
        assert!(
            tail_rms < early_rms * 0.03,
            "{mode:?}: noise failed to decay within ~470 ms (early={early_rms:e}, tail={tail_rms:e})"
        );
    }
}
