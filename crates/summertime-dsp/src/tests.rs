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
        air: -0.6,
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
fn sl1_tc_04_air_bipolar_profiles() {
    let sr = 48_000.0;
    let mut dsp = SummertimeDsp::new();
    dsp.prepare(sr, 4096);

    let measure_gain_db = |dsp: &mut SummertimeDsp, air_val: f32, freq_hz: f32| -> f32 {
        dsp.reset();
        let params = SummertimeParams {
            air: air_val,
            ..SummertimeParams::default()
        };
        dsp.snap_params(&params);
        let len = 4800;
        let mut l: Vec<f32> = (0..len)
            .map(|i| 0.4 * (TAU * freq_hz * i as f32 / sr).sin())
            .collect();
        let mut r = l.clone();
        dsp.process(&mut l, &mut r, &params);
        let steady = &l[2400..];
        let out_rms = rms(steady);
        let in_rms = 0.4 * core::f32::consts::FRAC_1_SQRT_2;
        20.0 * (out_rms / in_rms).log10()
    };

    // Center bypass = 0 dB across bands.
    assert!(measure_gain_db(&mut dsp, 0.0, 10_000.0).abs() < 1e-4);

    // Left (-1.0): strong LPF attenuation at 10 kHz, flat near 100 Hz.
    let lpf_low = measure_gain_db(&mut dsp, -1.0, 100.0);
    let lpf_high = measure_gain_db(&mut dsp, -1.0, 10_000.0);
    assert!(
        lpf_low.abs() < 0.3,
        "air=-1.0 low gain unexpected: {lpf_low:.2} dB"
    );
    assert!(
        lpf_high < -15.0,
        "air=-1.0 high cut insufficient: {lpf_high:.2} dB"
    );

    // Right (+1.0): dip around 300 Hz, silky boost at 12 kHz without resonant blowup.
    let air_mid = measure_gain_db(&mut dsp, 1.0, 300.0);
    let air_high = measure_gain_db(&mut dsp, 1.0, 12_000.0);
    assert!(
        air_mid < -1.2 && air_mid > -2.6,
        "air=+1.0 300 Hz dip unexpected: {air_mid:.2} dB"
    );
    assert!(
        air_high > 2.5 && air_high < 5.5,
        "air=+1.0 12 kHz boost unexpected: {air_high:.2} dB"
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
