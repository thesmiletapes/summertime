use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use summertime_dsp::{
    AirMode, BloomMode, DustMode, NoiseMode, SummertimeParams, WarmthMode, WobbleMode,
};

const CURRENT_SCHEMA_VERSION: u32 = 1;

/// Loaded user preset backed by a `.json` file in the OS preset directory.
#[derive(Debug, Clone, PartialEq)]
pub struct UserPreset {
    pub name: String,
    pub path: PathBuf,
    pub params: SummertimeParams,
}

#[derive(Debug, Serialize, Deserialize)]
struct UserPresetFile {
    schema_version: u32,
    #[serde(default)]
    name: String,
    warmth: f32,
    warmth_mode: String,
    warmth_mix: f32,
    #[serde(default)]
    warmth_bypass: bool,
    dust: f32,
    dust_mode: String,
    dust_mix: f32,
    #[serde(default)]
    dust_bypass: bool,
    air: f32,
    air_mode: String,
    air_mix: f32,
    #[serde(default)]
    air_bypass: bool,
    wobble: f32,
    wobble_mode: String,
    wobble_mix: f32,
    #[serde(default)]
    wobble_bypass: bool,
    noise: f32,
    noise_mode: String,
    noise_mix: f32,
    #[serde(default)]
    noise_bypass: bool,
    bloom: f32,
    bloom_mode: String,
    bloom_mix: f32,
    #[serde(default)]
    bloom_bypass: bool,
    #[serde(default)]
    out_gain_db: f32,
}

/// Returns the OS-specific user preset directory for `summertime`.
pub fn presets_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("APPDATA")
            .map(|base| PathBuf::from(base).join("thesmiletapes\\summertime\\presets"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|home| {
            PathBuf::from(home).join("Library/Application Support/thesmiletapes/summertime/presets")
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|base| base.join("thesmiletapes/summertime/presets"))
    }
}

/// Loads all valid `.json` user presets and returns `(presets, skipped_broken_count)`.
pub fn load_user_presets() -> (Vec<UserPreset>, usize) {
    let Some(dir) = presets_dir() else {
        return (Vec::new(), 0);
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return (Vec::new(), 0);
    };

    let mut presets = Vec::new();
    let mut skipped = 0usize;

    for entry in entries.flatten() {
        let path = entry.path();
        let is_json = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        if !is_json || !path.is_file() {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("user")
            .to_lowercase();
        let Ok(raw) = fs::read_to_string(&path) else {
            skipped += 1;
            continue;
        };
        match parse_user_preset_json(&raw, &stem) {
            Ok((name, params)) => presets.push(UserPreset { name, path, params }),
            Err(()) => skipped += 1,
        }
    }

    presets.sort_by(|a, b| a.name.cmp(&b.name));
    (presets, skipped)
}

/// Parses and validates a `.json` user preset string without panicking.
pub fn parse_user_preset_json(
    raw: &str,
    fallback_name: &str,
) -> Result<(String, SummertimeParams), ()> {
    let file: UserPresetFile = serde_json::from_str(raw).map_err(|_| ())?;
    if file.schema_version != CURRENT_SCHEMA_VERSION {
        return Err(());
    }

    let unit = |v: f32| -> Result<f32, ()> {
        if v.is_finite() {
            Ok(v.clamp(0.0, 1.0))
        } else {
            Err(())
        }
    };
    let out_db = if file.out_gain_db.is_finite() {
        file.out_gain_db.clamp(-18.0, 12.0)
    } else {
        return Err(());
    };

    let params = SummertimeParams {
        warmth: unit(file.warmth)?,
        warmth_mode: parse_warmth_mode(&file.warmth_mode)?,
        warmth_mix: unit(file.warmth_mix)?,
        dust: unit(file.dust)?,
        dust_mode: parse_dust_mode(&file.dust_mode)?,
        dust_mix: unit(file.dust_mix)?,
        air: unit(file.air)?,
        air_mode: parse_air_mode(&file.air_mode)?,
        air_mix: unit(file.air_mix)?,
        wobble: unit(file.wobble)?,
        wobble_mode: parse_wobble_mode(&file.wobble_mode)?,
        wobble_mix: unit(file.wobble_mix)?,
        noise: unit(file.noise)?,
        noise_mode: parse_noise_mode(&file.noise_mode)?,
        noise_mix: unit(file.noise_mix)?,
        bloom: unit(file.bloom)?,
        bloom_mode: parse_bloom_mode(&file.bloom_mode)?,
        bloom_mix: unit(file.bloom_mix)?,
        out_gain_db: out_db,
        bypass: false,
        warmth_bypass: file.warmth_bypass,
        dust_bypass: file.dust_bypass,
        air_bypass: file.air_bypass,
        wobble_bypass: file.wobble_bypass,
        noise_bypass: file.noise_bypass,
        bloom_bypass: file.bloom_bypass,
    };

    let trimmed = file.name.trim();
    let display_name = if trimmed.is_empty() {
        fallback_name.to_lowercase()
    } else {
        trimmed.to_lowercase()
    };

    Ok((display_name, params))
}

/// Serializes and writes a user preset `.json` file to `path`.
pub fn save_user_preset_to_path(
    path: &Path,
    name: &str,
    params: &SummertimeParams,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = UserPresetFile {
        schema_version: CURRENT_SCHEMA_VERSION,
        name: name.to_lowercase(),
        warmth: params.warmth,
        warmth_mode: warmth_mode_str(params.warmth_mode).to_owned(),
        warmth_mix: params.warmth_mix,
        warmth_bypass: params.warmth_bypass,
        dust: params.dust,
        dust_mode: dust_mode_str(params.dust_mode).to_owned(),
        dust_mix: params.dust_mix,
        dust_bypass: params.dust_bypass,
        air: params.air,
        air_mode: air_mode_str(params.air_mode).to_owned(),
        air_mix: params.air_mix,
        air_bypass: params.air_bypass,
        wobble: params.wobble,
        wobble_mode: wobble_mode_str(params.wobble_mode).to_owned(),
        wobble_mix: params.wobble_mix,
        wobble_bypass: params.wobble_bypass,
        noise: params.noise,
        noise_mode: noise_mode_str(params.noise_mode).to_owned(),
        noise_mix: params.noise_mix,
        noise_bypass: params.noise_bypass,
        bloom: params.bloom,
        bloom_mode: bloom_mode_str(params.bloom_mode).to_owned(),
        bloom_mix: params.bloom_mix,
        bloom_bypass: params.bloom_bypass,
        out_gain_db: params.out_gain_db,
    };
    let json = serde_json::to_string_pretty(&file).map_err(std::io::Error::other)?;
    fs::write(path, json)
}

/// Opens a native save dialog on a background thread so the DAW UI never blocks.
pub fn spawn_save_preset_dialog(params: SummertimeParams, dirty_flag: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("summertime preset", &["json"])
            .set_file_name("my preset.json");
        if let Some(dir) = presets_dir() {
            let _ = fs::create_dir_all(&dir);
            dialog = dialog.set_directory(dir);
        }
        if let Some(mut path) = dialog.save_file() {
            if path.extension().is_none() {
                path.set_extension("json");
            }
            let name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("custom")
                .to_lowercase();
            if save_user_preset_to_path(&path, &name, &params).is_ok() {
                dirty_flag.store(true, Ordering::Release);
            }
        }
    });
}

/// Deletes a user preset file from disk.
pub fn delete_user_preset(path: &Path) -> std::io::Result<()> {
    fs::remove_file(path)
}

/// Opens the OS user preset directory in the system file manager.
pub fn open_presets_folder() {
    let Some(dir) = presets_dir() else {
        return;
    };
    let _ = fs::create_dir_all(&dir);

    #[cfg(target_os = "windows")]
    let _ = Command::new("explorer").arg(&dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(&dir).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(&dir).spawn();
}

fn warmth_mode_str(m: WarmthMode) -> &'static str {
    match m {
        WarmthMode::Tape => "tape",
        WarmthMode::Tube => "tube",
        WarmthMode::Crunch => "crunch",
    }
}

fn parse_warmth_mode(s: &str) -> Result<WarmthMode, ()> {
    match s.to_ascii_lowercase().as_str() {
        "tape" => Ok(WarmthMode::Tape),
        "tube" => Ok(WarmthMode::Tube),
        "crunch" => Ok(WarmthMode::Crunch),
        _ => Err(()),
    }
}

fn dust_mode_str(m: DustMode) -> &'static str {
    match m {
        DustMode::Mpc => "mpc",
        DustMode::Vinyl => "vinyl",
        DustMode::Lofi => "lofi",
    }
}

fn parse_dust_mode(s: &str) -> Result<DustMode, ()> {
    match s.to_ascii_lowercase().as_str() {
        "mpc" => Ok(DustMode::Mpc),
        "vinyl" => Ok(DustMode::Vinyl),
        "lofi" => Ok(DustMode::Lofi),
        _ => Err(()),
    }
}

fn air_mode_str(m: AirMode) -> &'static str {
    match m {
        AirMode::Fresh => "fresh",
        AirMode::Silk => "silk",
        AirMode::Muff => "muff",
    }
}

fn parse_air_mode(s: &str) -> Result<AirMode, ()> {
    match s.to_ascii_lowercase().as_str() {
        "fresh" => Ok(AirMode::Fresh),
        "silk" => Ok(AirMode::Silk),
        "muff" => Ok(AirMode::Muff),
        _ => Err(()),
    }
}

fn wobble_mode_str(m: WobbleMode) -> &'static str {
    match m {
        WobbleMode::Wow => "wow",
        WobbleMode::Tape => "tape",
        WobbleMode::Warped => "warped",
    }
}

fn parse_wobble_mode(s: &str) -> Result<WobbleMode, ()> {
    match s.to_ascii_lowercase().as_str() {
        "wow" => Ok(WobbleMode::Wow),
        "tape" => Ok(WobbleMode::Tape),
        "warped" => Ok(WobbleMode::Warped),
        _ => Err(()),
    }
}

fn noise_mode_str(m: NoiseMode) -> &'static str {
    match m {
        NoiseMode::Tape => "tape",
        NoiseMode::Vinyl => "vinyl",
        NoiseMode::Pink => "pink",
        NoiseMode::Muff => "muff",
    }
}

fn parse_noise_mode(s: &str) -> Result<NoiseMode, ()> {
    match s.to_ascii_lowercase().as_str() {
        "tape" => Ok(NoiseMode::Tape),
        "vinyl" => Ok(NoiseMode::Vinyl),
        "pink" => Ok(NoiseMode::Pink),
        "muff" => Ok(NoiseMode::Muff),
        _ => Err(()),
    }
}

fn bloom_mode_str(m: BloomMode) -> &'static str {
    match m {
        BloomMode::Room => "room",
        BloomMode::Hall => "hall",
        BloomMode::Smile => "smile",
        BloomMode::Shimmer => "shimmer",
    }
}

fn parse_bloom_mode(s: &str) -> Result<BloomMode, ()> {
    match s.to_ascii_lowercase().as_str() {
        "room" => Ok(BloomMode::Room),
        "hall" => Ok(BloomMode::Hall),
        "smile" => Ok(BloomMode::Smile),
        "shimmer" => Ok(BloomMode::Shimmer),
        _ => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_broken_json_safety() {
        let params = SummertimeParams {
            warmth: 0.42,
            warmth_mode: WarmthMode::Tube,
            warmth_bypass: true,
            bloom: 0.77,
            bloom_mode: BloomMode::Shimmer,
            out_gain_db: -2.5,
            ..SummertimeParams::DEFAULT
        };

        let tmp = std::env::temp_dir().join("summertime_test_preset.json");
        save_user_preset_to_path(&tmp, "Test Preset", &params).expect("save should succeed");
        let raw = fs::read_to_string(&tmp).expect("read should succeed");
        let _ = fs::remove_file(&tmp);

        let (name, parsed) = parse_user_preset_json(&raw, "fallback").expect("valid JSON");
        assert_eq!(name, "test preset");
        assert_eq!(parsed, params);

        assert!(parse_user_preset_json("{ broken json", "x").is_err());
        assert!(parse_user_preset_json(r#"{"schema_version": 99}"#, "x").is_err());
    }
}
