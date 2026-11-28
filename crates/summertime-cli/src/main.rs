//! Offline WAV test runner and fixture renderer for `summertime-dsp`.

use core::f32::consts::TAU;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use summertime_dsp::{NoiseMode, SummertimeDsp, SummertimeParams};

struct PresetEntry {
    name: &'static str,
    params: SummertimeParams,
}

const PRESETS: &[PresetEntry] = &[
    PresetEntry {
        name: "Default (Clean)",
        params: SummertimeParams {
            warmth: 0.0,
            wobble: 0.0,
            dust: 0.0,
            air: 0.0,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Dusty Break",
        params: SummertimeParams {
            warmth: 0.55,
            wobble: 0.08,
            dust: 0.45,
            air: -0.15,
            noise: 0.25,
            noise_mode: NoiseMode::Vinyl,
            mix: 0.40,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Golden Punch",
        params: SummertimeParams {
            warmth: 0.30,
            wobble: 0.0,
            dust: 0.12,
            air: 0.20,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            mix: 0.75,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Rhodes Breeze",
        params: SummertimeParams {
            warmth: 0.35,
            wobble: 0.28,
            dust: 0.10,
            air: -0.10,
            noise: 0.22,
            noise_mode: NoiseMode::Tape,
            mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Sunlit Guitar",
        params: SummertimeParams {
            warmth: 0.45,
            wobble: 0.18,
            dust: 0.05,
            air: -0.15,
            noise: 0.15,
            noise_mode: NoiseMode::Tape,
            mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Old Cassette",
        params: SummertimeParams {
            warmth: 0.50,
            wobble: 0.65,
            dust: 0.25,
            air: -0.45,
            noise: 0.40,
            noise_mode: NoiseMode::Tape,
            mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Vinyl Rhodes",
        params: SummertimeParams {
            warmth: 0.32,
            wobble: 0.20,
            dust: 0.30,
            air: -0.12,
            noise: 0.35,
            noise_mode: NoiseMode::Vinyl,
            mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Warm Sub Glue",
        params: SummertimeParams {
            warmth: 0.45,
            wobble: 0.0,
            dust: 0.08,
            air: -0.10,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Summer Glue",
        params: SummertimeParams {
            warmth: 0.15,
            wobble: 0.08,
            dust: 0.0,
            air: 0.08,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            mix: 0.50,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
    PresetEntry {
        name: "Air & Shine",
        params: SummertimeParams {
            warmth: 0.18,
            wobble: 0.0,
            dust: 0.0,
            air: 0.35,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            mix: 0.85,
            out_gain_db: 0.0,
            bypass: false,
        },
    },
];

fn find_preset(name: &str) -> Option<SummertimeParams> {
    let needle = name.to_ascii_lowercase();
    PRESETS
        .iter()
        .find(|p| p.name.to_ascii_lowercase() == needle)
        .map(|p| p.params)
}

fn print_usage() {
    eprintln!("Usage:");
    eprintln!("  summertime-cli --in <input.wav> --out <output.wav> [options]");
    eprintln!("  summertime-cli --demo <output_dir>");
    eprintln!("Options:");
    eprintln!("  --preset <name>       Preset name (e.g. \"Dusty Break\")");
    eprintln!("  --warmth <0..1>");
    eprintln!("  --wobble <0..1>");
    eprintln!("  --dust <0..1>");
    eprintln!("  --air <-1..1>");
    eprintln!("  --noise <0..1>");
    eprintln!("  --noise-mode <tape|vinyl>");
    eprintln!("  --mix <0..1>");
    eprintln!("  --out-db <-18..12>");
    eprintln!("  --bypass");
}

fn next_arg(args: &[String], idx: usize, flag: &str) -> Result<String, String> {
    args.get(idx + 1)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_f32(args: &[String], idx: usize, flag: &str) -> Result<f32, String> {
    let val = next_arg(args, idx, flag)?;
    val.parse::<f32>()
        .map_err(|_| format!("invalid float for {flag}: {val}"))
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.len() <= 1 {
        print_usage();
        return Err("no arguments provided".into());
    }

    let mut input_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;
    let mut demo_dir: Option<PathBuf> = None;
    let mut params = SummertimeParams::default();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--help" | "-h" => {
                print_usage();
                return Ok(());
            }
            "--demo" => {
                demo_dir = Some(PathBuf::from(next_arg(&args, i, "--demo")?));
                i += 2;
            }
            "--in" => {
                input_path = Some(PathBuf::from(next_arg(&args, i, "--in")?));
                i += 2;
            }
            "--out" => {
                output_path = Some(PathBuf::from(next_arg(&args, i, "--out")?));
                i += 2;
            }
            "--preset" => {
                let name = next_arg(&args, i, "--preset")?;
                params = find_preset(&name).ok_or_else(|| format!("unknown preset: {name}"))?;
                i += 2;
            }
            "--warmth" => {
                params.warmth = parse_f32(&args, i, "--warmth")?;
                i += 2;
            }
            "--wobble" => {
                params.wobble = parse_f32(&args, i, "--wobble")?;
                i += 2;
            }
            "--dust" => {
                params.dust = parse_f32(&args, i, "--dust")?;
                i += 2;
            }
            "--air" => {
                params.air = parse_f32(&args, i, "--air")?;
                i += 2;
            }
            "--noise" => {
                params.noise = parse_f32(&args, i, "--noise")?;
                i += 2;
            }
            "--noise-mode" => {
                let mode = next_arg(&args, i, "--noise-mode")?.to_ascii_lowercase();
                params.noise_mode = match mode.as_str() {
                    "tape" => NoiseMode::Tape,
                    "vinyl" => NoiseMode::Vinyl,
                    _ => return Err(format!("invalid noise mode: {mode}")),
                };
                i += 2;
            }
            "--mix" => {
                params.mix = parse_f32(&args, i, "--mix")?;
                i += 2;
            }
            "--out-db" => {
                params.out_gain_db = parse_f32(&args, i, "--out-db")?;
                i += 2;
            }
            "--bypass" => {
                params.bypass = true;
                i += 1;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    if let Some(dir) = demo_dir {
        return run_demo_suite(&dir);
    }

    let in_p = input_path.ok_or_else(|| String::from("missing --in <path>"))?;
    let out_p = output_path.ok_or_else(|| String::from("missing --out <path>"))?;
    process_wav_file(&in_p, &out_p, &params)
}

fn process_wav_file(
    in_path: &Path,
    out_path: &Path,
    params: &SummertimeParams,
) -> Result<(), String> {
    let (sr, mut left, mut right) = read_stereo_wav(in_path)?;
    let in_rms = stereo_rms(&left, &right);
    render_stereo(sr, &mut left, &mut right, params);
    let out_peak = stereo_peak(&left, &right);
    let out_rms = stereo_rms(&left, &right);
    write_stereo_wav(out_path, sr, &left, &right)?;
    print_stats(out_path, in_rms, out_rms, out_peak);
    Ok(())
}

fn render_stereo(sr: u32, left: &mut [f32], right: &mut [f32], params: &SummertimeParams) {
    let mut dsp = SummertimeDsp::new();
    let block_size = 512;
    dsp.prepare(sr as f32, block_size);
    dsp.snap_params(params);

    let len = left.len().min(right.len());
    for start in (0..len).step_by(block_size) {
        let end = (start + block_size).min(len);
        dsp.process(&mut left[start..end], &mut right[start..end], params);
    }
}

fn read_stereo_wav(path: &Path) -> Result<(u32, Vec<f32>, Vec<f32>), String> {
    let mut reader = WavReader::open(path).map_err(|e| format!("open {}: {e}", path.display()))?;
    let spec = reader.spec();
    let channels = spec.channels as usize;
    if channels == 0 || channels > 2 {
        return Err(format!("unsupported channel count: {channels}"));
    }

    let interleaved: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => reader
            .samples::<f32>()
            .map(|s| s.map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?,
        SampleFormat::Int => {
            let max_val = (1_i64 << (spec.bits_per_sample.saturating_sub(1))) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / max_val).map_err(|e| e.to_string()))
                .collect::<Result<Vec<_>, _>>()?
        }
    };

    let frames = interleaved.len() / channels;
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);
    for frame in interleaved.chunks_exact(channels) {
        left.push(frame[0]);
        right.push(if channels == 2 { frame[1] } else { frame[0] });
    }
    Ok((spec.sample_rate, left, right))
}

fn write_stereo_wav(path: &Path, sr: u32, left: &[f32], right: &[f32]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let spec = WavSpec {
        channels: 2,
        sample_rate: sr,
        bits_per_sample: 24,
        sample_format: SampleFormat::Int,
    };
    let mut writer =
        WavWriter::create(path, spec).map_err(|e| format!("create {}: {e}", path.display()))?;
    const SCALE_24: f32 = 8_388_607.0;
    for (&l, &r) in left.iter().zip(right.iter()) {
        let il = (l.clamp(-1.0, 1.0) * SCALE_24).round() as i32;
        let ir = (r.clamp(-1.0, 1.0) * SCALE_24).round() as i32;
        writer.write_sample(il).map_err(|e| e.to_string())?;
        writer.write_sample(ir).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())
}

fn stereo_rms(left: &[f32], right: &[f32]) -> f32 {
    let n = (left.len() + right.len()).max(1) as f32;
    let sum_sq: f32 = left.iter().chain(right.iter()).map(|&x| x * x).sum();
    (sum_sq / n).sqrt()
}

fn stereo_peak(left: &[f32], right: &[f32]) -> f32 {
    left.iter()
        .chain(right.iter())
        .fold(0.0_f32, |m, &x| m.max(x.abs()))
}

fn to_dbfs(amp: f32) -> f32 {
    20.0 * amp.max(1e-7).log10()
}

fn print_stats(path: &Path, in_rms: f32, out_rms: f32, out_peak: f32) {
    let delta_db = to_dbfs(out_rms) - to_dbfs(in_rms);
    println!(
        "{:<42} | peak={:>6.2} dBFS | rms={:>6.2} dBFS | delta={:>+5.2} dB",
        path.file_name().unwrap_or_default().to_string_lossy(),
        to_dbfs(out_peak),
        to_dbfs(out_rms),
        delta_db
    );
}

struct DemoFixture {
    stem: &'static str,
    synth: fn(u32) -> (Vec<f32>, Vec<f32>),
    presets: &'static [&'static str],
}

fn run_demo_suite(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))?;
    let sr = 48_000_u32;

    let fixtures = [
        DemoFixture {
            stem: "drums",
            synth: synth_drums,
            presets: &["Dusty Break", "Golden Punch", "Summer Glue"],
        },
        DemoFixture {
            stem: "rhodes",
            synth: synth_rhodes,
            presets: &["Rhodes Breeze", "Old Cassette", "Vinyl Rhodes"],
        },
        DemoFixture {
            stem: "guitar",
            synth: synth_guitar,
            presets: &["Sunlit Guitar", "Air & Shine"],
        },
        DemoFixture {
            stem: "bass",
            synth: synth_bass,
            presets: &["Warm Sub Glue"],
        },
    ];

    for fixture in fixtures {
        let (stem, gen_fn, preset_names) = (fixture.stem, fixture.synth, fixture.presets);
        let (dry_l, dry_r) = gen_fn(sr);
        let dry_path = dir.join(format!("{stem}_dry.wav"));
        write_stereo_wav(&dry_path, sr, &dry_l, &dry_r)?;
        let in_rms = stereo_rms(&dry_l, &dry_r);
        let in_peak = stereo_peak(&dry_l, &dry_r);
        print_stats(&dry_path, in_rms, in_rms, in_peak);

        for preset_name in preset_names {
            let params =
                find_preset(preset_name).ok_or_else(|| format!("missing preset {preset_name}"))?;
            let mut wet_l = dry_l.clone();
            let mut wet_r = dry_r.clone();
            render_stereo(sr, &mut wet_l, &mut wet_r, &params);

            for (&l, &r) in wet_l.iter().zip(wet_r.iter()) {
                if !l.is_finite() || !r.is_finite() {
                    return Err(format!("non-finite sample in {stem} ({preset_name})"));
                }
            }

            let slug = preset_name
                .to_ascii_lowercase()
                .replace([' ', '&', '(', ')'], "_");
            let wet_path = dir.join(format!("{stem}_{slug}.wav"));
            write_stereo_wav(&wet_path, sr, &wet_l, &wet_r)?;
            print_stats(
                &wet_path,
                in_rms,
                stereo_rms(&wet_l, &wet_r),
                stereo_peak(&wet_l, &wet_r),
            );
        }
    }
    Ok(())
}

fn release_fade(t: f32, duration: f32, fade_sec: f32) -> f32 {
    let rem = duration - t;
    if rem <= 0.0 {
        0.0
    } else if rem < fade_sec {
        rem / fade_sec
    } else {
        1.0
    }
}

fn synth_drums(sr: u32) -> (Vec<f32>, Vec<f32>) {
    let len = (sr as usize) * 3;
    let mut l = vec![0.0_f32; len];
    let mut r = vec![0.0_f32; len];
    let mut rng = 0x1234_5678_u32;
    let beat = (sr as usize) / 2;

    for (i, (sl, sr_out)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
        let pos = i % beat;
        let step = i / beat;
        let t = pos as f32 / sr as f32;
        let mut sig_l = 0.0_f32;
        let mut sig_r = 0.0_f32;

        // Kick on even beats
        if step % 2 == 0 && t < 0.25 {
            let env = (-t * 14.0).exp() * release_fade(t, 0.25, 0.015);
            let freq = 48.0 + 110.0 * (-t * 35.0).exp();
            let kick = 0.72 * env * (TAU * freq * t).sin();
            sig_l += kick;
            sig_r += kick;
        }
        // Snare on odd beats
        if step % 2 == 1 && t < 0.18 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let white = ((rng >> 8) as f32 / 8_388_608.0) - 1.0;
            let fade = release_fade(t, 0.18, 0.015);
            let snap = fade
                * (0.45 * (-t * 22.0).exp() * white
                    + 0.30 * (-t * 18.0).exp() * (TAU * 185.0 * t).sin());
            sig_l += snap * 0.95;
            sig_r += snap * 1.05;
        }
        // Closed hat every eighth note
        let eighth = (i % (beat / 2)) as f32 / sr as f32;
        if eighth < 0.06 {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            let white = ((rng >> 8) as f32 / 8_388_608.0) - 1.0;
            let hat = 0.18 * (-eighth * 75.0).exp() * release_fade(eighth, 0.06, 0.008) * white;
            sig_l += hat * 0.85;
            sig_r += hat * 1.15;
        }

        *sl = sig_l;
        *sr_out = sig_r;
    }
    (l, r)
}

fn synth_rhodes(sr: u32) -> (Vec<f32>, Vec<f32>) {
    let len = (sr as usize) * 3;
    let mut l = vec![0.0_f32; len];
    let mut r = vec![0.0_f32; len];
    // Warm Fmaj9 chord (F3, A3, C4, E4, G4)
    let freqs = [174.61_f32, 220.0, 261.63, 329.63, 392.0];
    let chord_len = (sr as usize) * 3 / 2;
    let chord_dur = chord_len as f32 / sr as f32;
    for (i, (sl, sr_out)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
        let t = (i % chord_len) as f32 / sr as f32;
        let env = (1.0 - (-t * 80.0).exp()) * (-t * 1.6).exp() * release_fade(t, chord_dur, 0.025);
        let mut sum_l = 0.0_f32;
        let mut sum_r = 0.0_f32;
        for (idx, &f) in freqs.iter().enumerate() {
            let tine = 0.25 * (-t * 14.0).exp() * (TAU * f * 4.0 * t).sin();
            let body = (TAU * f * t).sin() + 0.18 * (TAU * f * 2.0 * t).sin() + tine;
            let pan = 0.35 + 0.15 * (idx as f32 / 4.0);
            sum_l += body * (1.0 - pan);
            sum_r += body * pan;
        }
        *sl = 0.22 * env * sum_l;
        *sr_out = 0.22 * env * sum_r;
    }
    (l, r)
}

fn synth_guitar(sr: u32) -> (Vec<f32>, Vec<f32>) {
    let len = (sr as usize) * 3;
    let mut l = vec![0.0_f32; len];
    let mut r = vec![0.0_f32; len];
    let notes = [246.94_f32, 293.66, 369.99, 440.0, 493.88, 587.33];
    let step = (sr as usize) / 2;
    let step_dur = step as f32 / sr as f32;
    for (i, (sl, sr_out)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
        let note_idx = (i / step) % notes.len();
        let t = (i % step) as f32 / sr as f32;
        let f = notes[note_idx];
        let env = (1.0 - (-t * 120.0).exp()) * (-t * 4.0).exp() * release_fade(t, step_dur, 0.020);
        let pluck = 0.55 * (TAU * f * t).sin()
            + 0.25 * (TAU * f * 2.0 * t).sin() * (-t * 6.0).exp()
            + 0.14 * (TAU * f * 3.0 * t).sin() * (-t * 10.0).exp();
        let sample = 0.50 * env * pluck;
        *sl = sample * 0.96;
        *sr_out = sample * 1.04;
    }
    (l, r)
}

fn synth_bass(sr: u32) -> (Vec<f32>, Vec<f32>) {
    let len = (sr as usize) * 3;
    let mut l = vec![0.0_f32; len];
    let mut r = vec![0.0_f32; len];
    let notes = [55.0_f32, 65.41, 73.42, 61.74];
    let step = (sr as usize) * 3 / 4;
    let step_dur = step as f32 / sr as f32;
    for (i, (sl, sr_out)) in l.iter_mut().zip(r.iter_mut()).enumerate() {
        let f = notes[(i / step) % notes.len()];
        let t = (i % step) as f32 / sr as f32;
        let env = (1.0 - (-t * 90.0).exp()) * (-t * 2.2).exp() * release_fade(t, step_dur, 0.020);
        let tone = 0.65 * (TAU * f * t).sin()
            + 0.28 * (TAU * f * 2.0 * t).sin() * (-t * 4.5).exp()
            + 0.12 * (TAU * f * 3.0 * t).sin() * (-t * 8.0).exp();
        let sample = 0.60 * env * tone;
        *sl = sample;
        *sr_out = sample;
    }
    (l, r)
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        process::exit(1);
    }
}
