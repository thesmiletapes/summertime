//! Built-in factory presets for `summertime` built directly over `SummertimeParams`.

use crate::{AirMode, BloomMode, DustMode, NoiseMode, SummertimeParams, WarmthMode, WobbleMode};

/// Category grouping for built-in factory presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetCategory {
    /// Neutral starting point (`init`).
    Init,
    /// Drum bus punch and sampler texture (`drum bus`).
    DrumBus,
    /// Keys, guitar, and lo-fi melodic color (`melodic`).
    Melodic,
    /// Low-end glue without phase drift (`bass`).
    Bass,
    /// Mix and master bus polish (`master`).
    Master,
}

impl PresetCategory {
    /// Returns the lowercase UI display label for this preset category.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Init => "init",
            Self::DrumBus => "drum bus",
            Self::Melodic => "melodic",
            Self::Bass => "bass",
            Self::Master => "master",
        }
    }
}

/// Built-in factory preset backed directly by [`SummertimeParams`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preset {
    /// Lowercase preset display name.
    pub name: &'static str,
    /// Category used for dropdown grouping.
    pub category: PresetCategory,
    /// Full 20-parameter snapshot (`bypass` is always `false` in the table).
    pub params: SummertimeParams,
}

impl Preset {
    /// Returns the preset parameters while preserving the current host `bypass` state.
    #[inline]
    pub const fn apply(&self, bypass: bool) -> SummertimeParams {
        let mut params = self.params;
        params.bypass = bypass;
        params
    }
}

/// Ten calibrated built-in factory presets covering `init`, `drum bus`, `melodic`, `bass`, and `master`.
pub const PRESETS: [Preset; 10] = [
    Preset {
        name: "default (clean)",
        category: PresetCategory::Init,
        params: SummertimeParams {
            warmth: 0.0,
            warmth_mode: WarmthMode::Tape,
            warmth_mix: 1.0,
            dust: 0.0,
            dust_mode: DustMode::Mpc,
            dust_mix: 1.0,
            air: 0.0,
            air_mode: AirMode::Fresh,
            air_mix: 1.0,
            wobble: 0.0,
            wobble_mode: WobbleMode::Tape,
            wobble_mix: 1.0,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            noise_mix: 1.0,
            bloom: 0.0,
            bloom_mode: BloomMode::Room,
            bloom_mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "dusty break",
        category: PresetCategory::DrumBus,
        params: SummertimeParams {
            warmth: 0.55,
            warmth_mode: WarmthMode::Crunch,
            warmth_mix: 1.0,
            dust: 0.45,
            dust_mode: DustMode::Mpc,
            dust_mix: 0.50,
            air: 0.18,
            air_mode: AirMode::Muff,
            air_mix: 0.60,
            wobble: 0.08,
            wobble_mode: WobbleMode::Tape,
            wobble_mix: 1.0,
            noise: 0.22,
            noise_mode: NoiseMode::Vinyl,
            noise_mix: 0.80,
            bloom: 0.25,
            bloom_mode: BloomMode::Room,
            bloom_mix: 0.30,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "golden punch",
        category: PresetCategory::DrumBus,
        params: SummertimeParams {
            warmth: 0.35,
            warmth_mode: WarmthMode::Tube,
            warmth_mix: 0.85,
            dust: 0.12,
            dust_mode: DustMode::Mpc,
            dust_mix: 0.50,
            air: 0.25,
            air_mode: AirMode::Fresh,
            air_mix: 0.85,
            wobble: 0.0,
            wobble_mode: WobbleMode::Tape,
            wobble_mix: 1.0,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            noise_mix: 1.0,
            bloom: 0.12,
            bloom_mode: BloomMode::Room,
            bloom_mix: 0.20,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "rhodes breeze",
        category: PresetCategory::Melodic,
        params: SummertimeParams {
            warmth: 0.35,
            warmth_mode: WarmthMode::Tape,
            warmth_mix: 1.0,
            dust: 0.10,
            dust_mode: DustMode::Vinyl,
            dust_mix: 0.70,
            air: 0.15,
            air_mode: AirMode::Silk,
            air_mix: 0.80,
            wobble: 0.28,
            wobble_mode: WobbleMode::Wow,
            wobble_mix: 1.0,
            noise: 0.22,
            noise_mode: NoiseMode::Tape,
            noise_mix: 0.85,
            bloom: 0.38,
            bloom_mode: BloomMode::Hall,
            bloom_mix: 0.40,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "sunlit guitar",
        category: PresetCategory::Melodic,
        params: SummertimeParams {
            warmth: 0.42,
            warmth_mode: WarmthMode::Tape,
            warmth_mix: 1.0,
            dust: 0.05,
            dust_mode: DustMode::Vinyl,
            dust_mix: 0.60,
            air: 0.32,
            air_mode: AirMode::Silk,
            air_mix: 0.85,
            wobble: 0.18,
            wobble_mode: WobbleMode::Tape,
            wobble_mix: 0.80,
            noise: 0.14,
            noise_mode: NoiseMode::Tape,
            noise_mix: 0.70,
            bloom: 0.28,
            bloom_mode: BloomMode::Room,
            bloom_mix: 0.35,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "old cassette",
        category: PresetCategory::Melodic,
        params: SummertimeParams {
            warmth: 0.52,
            warmth_mode: WarmthMode::Crunch,
            warmth_mix: 1.0,
            dust: 0.28,
            dust_mode: DustMode::Lofi,
            dust_mix: 0.75,
            air: 0.45,
            air_mode: AirMode::Muff,
            air_mix: 1.0,
            wobble: 0.60,
            wobble_mode: WobbleMode::Warped,
            wobble_mix: 1.0,
            noise: 0.38,
            noise_mode: NoiseMode::Muff,
            noise_mix: 1.0,
            bloom: 0.20,
            bloom_mode: BloomMode::Hall,
            bloom_mix: 0.25,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "vinyl rhodes",
        category: PresetCategory::Melodic,
        params: SummertimeParams {
            warmth: 0.30,
            warmth_mode: WarmthMode::Tape,
            warmth_mix: 0.85,
            dust: 0.34,
            dust_mode: DustMode::Vinyl,
            dust_mix: 1.0,
            air: 0.18,
            air_mode: AirMode::Muff,
            air_mix: 0.55,
            wobble: 0.20,
            wobble_mode: WobbleMode::Wow,
            wobble_mix: 0.85,
            noise: 0.35,
            noise_mode: NoiseMode::Vinyl,
            noise_mix: 1.0,
            bloom: 0.30,
            bloom_mode: BloomMode::Room,
            bloom_mix: 0.35,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "warm sub glue",
        category: PresetCategory::Bass,
        params: SummertimeParams {
            warmth: 0.48,
            warmth_mode: WarmthMode::Tube,
            warmth_mix: 1.0,
            dust: 0.18,
            dust_mode: DustMode::Vinyl,
            dust_mix: 0.65,
            air: 0.15,
            air_mode: AirMode::Muff,
            air_mix: 0.40,
            wobble: 0.0,
            wobble_mode: WobbleMode::Tape,
            wobble_mix: 1.0,
            noise: 0.0,
            noise_mode: NoiseMode::Tape,
            noise_mix: 1.0,
            bloom: 0.0,
            bloom_mode: BloomMode::Room,
            bloom_mix: 1.0,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "summer glue",
        category: PresetCategory::Master,
        params: SummertimeParams {
            warmth: 0.28,
            warmth_mode: WarmthMode::Tape,
            warmth_mix: 0.35,
            dust: 0.0,
            dust_mode: DustMode::Mpc,
            dust_mix: 1.0,
            air: 0.18,
            air_mode: AirMode::Silk,
            air_mix: 0.60,
            wobble: 0.10,
            wobble_mode: WobbleMode::Wow,
            wobble_mix: 0.60,
            noise: 0.0,
            noise_mode: NoiseMode::Pink,
            noise_mix: 1.0,
            bloom: 0.12,
            bloom_mode: BloomMode::Room,
            bloom_mix: 0.15,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
    Preset {
        name: "air & shine",
        category: PresetCategory::Master,
        params: SummertimeParams {
            warmth: 0.20,
            warmth_mode: WarmthMode::Tube,
            warmth_mix: 0.65,
            dust: 0.0,
            dust_mode: DustMode::Mpc,
            dust_mix: 1.0,
            air: 0.42,
            air_mode: AirMode::Fresh,
            air_mix: 0.85,
            wobble: 0.0,
            wobble_mode: WobbleMode::Wow,
            wobble_mix: 1.0,
            noise: 0.0,
            noise_mode: NoiseMode::Pink,
            noise_mix: 1.0,
            bloom: 0.40,
            bloom_mode: BloomMode::Shimmer,
            bloom_mix: 0.20,
            out_gain_db: 0.0,
            bypass: false,
            ..SummertimeParams::DEFAULT
        },
    },
];
