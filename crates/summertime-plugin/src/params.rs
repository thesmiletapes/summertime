use std::sync::{Arc, Mutex};

use nice_plug::prelude::*;
use summertime_dsp::{
    AirMode, BloomMode, DustMode, NoiseMode, SummertimeParams, WarmthMode, WobbleMode,
};

macro_rules! host_mode_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $host_ty:ident => $dsp_ty:ident {
            $(
                #[name = $label:literal]
                $variant:ident
            ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
        $vis enum $host_ty {
            $(
                #[name = $label]
                $variant,
            )+
        }

        impl From<$host_ty> for $dsp_ty {
            #[inline]
            fn from(mode: $host_ty) -> Self {
                match mode {
                    $(
                        $host_ty::$variant => $dsp_ty::$variant,
                    )+
                }
            }
        }
    };
}

host_mode_enum! {
    /// Host-exposed saturation character for `warmth`.
    pub enum HostWarmthMode => WarmthMode {
        #[name = "tape"]
        Tape,
        #[name = "tube"]
        Tube,
        #[name = "crunch"]
        Crunch,
    }
}

host_mode_enum! {
    /// Host-exposed sampler crunch and filter character for `dust`.
    pub enum HostDustMode => DustMode {
        #[name = "mpc"]
        Mpc,
        #[name = "vinyl"]
        Vinyl,
        #[name = "lofi"]
        Lofi,
    }
}

host_mode_enum! {
    /// Host-exposed dynamic HF exciter or warm filter character for `air`.
    pub enum HostAirMode => AirMode {
        #[name = "fresh"]
        Fresh,
        #[name = "silk"]
        Silk,
        #[name = "muff"]
        Muff,
    }
}

host_mode_enum! {
    /// Host-exposed wow and flutter character for `wobble`.
    pub enum HostWobbleMode => WobbleMode {
        #[name = "wow"]
        Wow,
        #[name = "tape"]
        Tape,
        #[name = "warped"]
        Warped,
    }
}

host_mode_enum! {
    /// Host-exposed procedural noise character for `noise`.
    pub enum HostNoiseMode => NoiseMode {
        #[name = "tape"]
        Tape,
        #[name = "vinyl"]
        Vinyl,
        #[name = "pink"]
        Pink,
        #[name = "muff"]
        Muff,
    }
}

host_mode_enum! {
    /// Host-exposed spatial reverb and delay character for `bloom`.
    pub enum HostBloomMode => BloomMode {
        #[name = "room"]
        Room,
        #[name = "hall"]
        Hall,
        #[name = "smile"]
        Smile,
        #[name = "shimmer"]
        Shimmer,
    }
}

/// Twenty continuous, discrete, and bypass host parameters for `summertime`.
#[derive(Params)]
pub struct SummertimeHostParams {
    #[id = "warmth"]
    pub warmth: FloatParam,
    #[id = "warmth_mode"]
    pub warmth_mode: EnumParam<HostWarmthMode>,
    #[id = "warmth_mix"]
    pub warmth_mix: FloatParam,
    #[id = "dust"]
    pub dust: FloatParam,
    #[id = "dust_mode"]
    pub dust_mode: EnumParam<HostDustMode>,
    #[id = "dust_mix"]
    pub dust_mix: FloatParam,
    #[id = "air"]
    pub air: FloatParam,
    #[id = "air_mode"]
    pub air_mode: EnumParam<HostAirMode>,
    #[id = "air_mix"]
    pub air_mix: FloatParam,
    #[id = "wobble"]
    pub wobble: FloatParam,
    #[id = "wobble_mode"]
    pub wobble_mode: EnumParam<HostWobbleMode>,
    #[id = "wobble_mix"]
    pub wobble_mix: FloatParam,
    #[id = "noise"]
    pub noise: FloatParam,
    #[id = "noise_mode"]
    pub noise_mode: EnumParam<HostNoiseMode>,
    #[id = "noise_mix"]
    pub noise_mix: FloatParam,
    #[id = "bloom"]
    pub bloom: FloatParam,
    #[id = "bloom_mode"]
    pub bloom_mode: EnumParam<HostBloomMode>,
    #[id = "bloom_mix"]
    pub bloom_mix: FloatParam,
    #[id = "out_gain"]
    pub out_gain: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
    #[id = "warmth_bypass"]
    pub warmth_bypass: BoolParam,
    #[id = "dust_bypass"]
    pub dust_bypass: BoolParam,
    #[id = "air_bypass"]
    pub air_bypass: BoolParam,
    #[id = "wobble_bypass"]
    pub wobble_bypass: BoolParam,
    #[id = "noise_bypass"]
    pub noise_bypass: BoolParam,
    #[id = "bloom_bypass"]
    pub bloom_bypass: BoolParam,
    #[persist = "lock_out"]
    pub lock_out: Mutex<bool>,
    #[persist = "ui_scale"]
    pub ui_scale: Mutex<f32>,
}

impl Default for SummertimeHostParams {
    fn default() -> Self {
        Self {
            warmth: percent_param("warmth", 0.0),
            warmth_mode: EnumParam::new("warmth mode", HostWarmthMode::Tape),
            warmth_mix: percent_param("warmth mix", 1.0),
            dust: percent_param("dust", 0.0),
            dust_mode: EnumParam::new("dust mode", HostDustMode::Mpc),
            dust_mix: percent_param("dust mix", 1.0),
            air: percent_param("air", 0.0),
            air_mode: EnumParam::new("air mode", HostAirMode::Fresh),
            air_mix: percent_param("air mix", 1.0),
            wobble: percent_param("wobble", 0.0),
            wobble_mode: EnumParam::new("wobble mode", HostWobbleMode::Tape),
            wobble_mix: percent_param("wobble mix", 1.0),
            noise: percent_param("noise", 0.0),
            noise_mode: EnumParam::new("noise mode", HostNoiseMode::Tape),
            noise_mix: percent_param("noise mix", 1.0),
            bloom: percent_param("bloom", 0.0),
            bloom_mode: EnumParam::new("bloom mode", HostBloomMode::Room),
            bloom_mix: percent_param("bloom mix", 1.0),
            out_gain: db_param("out", 0.0, -18.0, 12.0),
            bypass: BoolParam::new("bypass", false).make_bypass(),
            warmth_bypass: BoolParam::new("warmth bypass", false),
            dust_bypass: BoolParam::new("dust bypass", false),
            air_bypass: BoolParam::new("air bypass", false),
            wobble_bypass: BoolParam::new("wobble bypass", false),
            noise_bypass: BoolParam::new("noise bypass", false),
            bloom_bypass: BoolParam::new("bloom bypass", false),
            lock_out: Mutex::new(false),
            ui_scale: Mutex::new(1.0),
        }
    }
}

impl SummertimeHostParams {
    /// Reads current host parameter values into a DSP block snapshot.
    #[inline]
    pub fn to_dsp_params(&self) -> SummertimeParams {
        SummertimeParams {
            warmth: self.warmth.value(),
            warmth_mode: self.warmth_mode.value().into(),
            warmth_mix: self.warmth_mix.value(),
            dust: self.dust.value(),
            dust_mode: self.dust_mode.value().into(),
            dust_mix: self.dust_mix.value(),
            air: self.air.value(),
            air_mode: self.air_mode.value().into(),
            air_mix: self.air_mix.value(),
            wobble: self.wobble.value(),
            wobble_mode: self.wobble_mode.value().into(),
            wobble_mix: self.wobble_mix.value(),
            noise: self.noise.value(),
            noise_mode: self.noise_mode.value().into(),
            noise_mix: self.noise_mix.value(),
            bloom: self.bloom.value(),
            bloom_mode: self.bloom_mode.value().into(),
            bloom_mix: self.bloom_mix.value(),
            out_gain_db: self.out_gain.value(),
            bypass: self.bypass.value(),
            warmth_bypass: self.warmth_bypass.value(),
            dust_bypass: self.dust_bypass.value(),
            air_bypass: self.air_bypass.value(),
            wobble_bypass: self.wobble_bypass.value(),
            noise_bypass: self.noise_bypass.value(),
            bloom_bypass: self.bloom_bypass.value(),
        }
    }

    /// Reads the persisted `lock_out` flag.
    pub fn is_lock_out(&self) -> bool {
        self.lock_out.lock().map(|g| *g).unwrap_or(false)
    }

    /// Updates the persisted `lock_out` flag.
    pub fn set_lock_out(&self, locked: bool) {
        if let Ok(mut g) = self.lock_out.lock() {
            *g = locked;
        }
    }

    /// Reads the persisted UI scale clamped to supported steps.
    pub fn get_ui_scale(&self) -> f32 {
        let raw = self.ui_scale.lock().map(|g| *g).unwrap_or(1.0);
        if raw.is_finite() && (0.70..=1.60).contains(&raw) {
            raw
        } else {
            1.0
        }
    }

    /// Updates the persisted UI scale.
    pub fn set_ui_scale(&self, scale: f32) {
        if let Ok(mut g) = self.ui_scale.lock() {
            *g = scale;
        }
    }
}

fn percent_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit("%")
        .with_value_to_string(v2s_percent_rounded())
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn db_param(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit(" dB")
        .with_value_to_string(v2s_signed_db())
        .with_string_to_value(s2v_db())
}

type ValueToString = Arc<dyn Fn(f32) -> String + Send + Sync>;
type StringToValue = Arc<dyn Fn(&str) -> Option<f32> + Send + Sync>;

fn v2s_percent_rounded() -> ValueToString {
    Arc::new(|value| {
        let pct = (value * 100.0).round();
        let pct = if pct == 0.0 { 0.0 } else { pct };
        format!("{pct:.0}")
    })
}

fn v2s_signed_db() -> ValueToString {
    Arc::new(|value| {
        let rounded = (value * 10.0).round() / 10.0;
        if rounded == 0.0 {
            String::from("0.0")
        } else if rounded > 0.0 {
            format!("+{rounded:.1}")
        } else {
            format!("{rounded:.1}")
        }
    })
}

fn s2v_db() -> StringToValue {
    Arc::new(|string| {
        string
            .trim()
            .trim_end_matches([' ', 'd', 'D', 'b', 'B'])
            .parse::<f32>()
            .ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_param_count_and_ids() {
        let params = SummertimeHostParams::default();
        let map = params.param_map();
        let ids: Vec<&str> = map.iter().map(|(id, _, _)| id.as_str()).collect();
        assert_eq!(ids.len(), 26);
        assert_eq!(
            ids,
            [
                "warmth",
                "warmth_mode",
                "warmth_mix",
                "dust",
                "dust_mode",
                "dust_mix",
                "air",
                "air_mode",
                "air_mix",
                "wobble",
                "wobble_mode",
                "wobble_mix",
                "noise",
                "noise_mode",
                "noise_mix",
                "bloom",
                "bloom_mode",
                "bloom_mix",
                "out_gain",
                "bypass",
                "warmth_bypass",
                "dust_bypass",
                "air_bypass",
                "wobble_bypass",
                "noise_bypass",
                "bloom_bypass",
            ]
        );
    }

    #[test]
    fn v2_s2_tc_01_v010_state_compat_and_bypass_defaults() {
        let params = SummertimeHostParams::default();
        // Simulate v0.1.0 state containing only the 20 original parameters and no persisted fields.
        let v010_values = [
            ("warmth", 0.65_f32),
            ("dust", 0.40_f32),
            ("air", 0.55_f32),
            ("wobble", 0.30_f32),
            ("noise", 0.25_f32),
            ("bloom", 0.50_f32),
        ];
        for (id, ptr, _) in params.param_map() {
            if let Some((_, val)) = v010_values.iter().find(|(k, _)| *k == id) {
                // SAFETY: `params` owns `ptr` for the duration of this test.
                unsafe {
                    ptr._internal_set_normalized_value(*val);
                }
            }
        }
        params.deserialize_fields(&std::collections::BTreeMap::new());

        let dsp = params.to_dsp_params();
        assert!((dsp.warmth - 0.65).abs() < 1e-6);
        assert!((dsp.dust - 0.40).abs() < 1e-6);
        assert!(!dsp.warmth_bypass);
        assert!(!dsp.dust_bypass);
        assert!(!dsp.air_bypass);
        assert!(!dsp.wobble_bypass);
        assert!(!dsp.noise_bypass);
        assert!(!dsp.bloom_bypass);
        assert!(!params.is_lock_out());
        assert_eq!(params.get_ui_scale(), 1.0);
    }

    #[test]
    fn hint_bar_formatting_and_parsing() {
        let params = SummertimeHostParams::default();

        for (param, def_str) in [
            (&params.warmth, "0%"),
            (&params.warmth_mix, "100%"),
            (&params.dust, "0%"),
            (&params.dust_mix, "100%"),
            (&params.air, "0%"),
            (&params.air_mix, "100%"),
            (&params.wobble, "0%"),
            (&params.wobble_mix, "100%"),
            (&params.noise, "0%"),
            (&params.noise_mix, "100%"),
            (&params.bloom, "0%"),
            (&params.bloom_mix, "100%"),
        ] {
            assert_eq!(param.to_string(), def_str);
            assert_eq!(param.normalized_value_to_string(0.5, true), "50%");
            assert_eq!(param.string_to_normalized_value("75%"), Some(0.75));
        }

        assert_eq!(params.out_gain.to_string(), "0.0 dB");
        assert_eq!(
            params.out_gain.normalized_value_to_string(0.0, true),
            "-18.0 dB"
        );
        assert_eq!(
            params.out_gain.normalized_value_to_string(1.0, true),
            "+12.0 dB"
        );
        assert_eq!(
            params.out_gain.string_to_normalized_value("+6.0 dB"),
            Some(0.8)
        );

        assert_eq!(params.warmth_mode.to_string(), "tape");
        assert_eq!(
            params.warmth_mode.normalized_value_to_string(0.5, true),
            "tube"
        );
        assert_eq!(
            params.warmth_mode.normalized_value_to_string(1.0, true),
            "crunch"
        );
        assert_eq!(
            params.warmth_mode.string_to_normalized_value("tube"),
            Some(0.5)
        );

        assert_eq!(params.dust_mode.to_string(), "mpc");
        assert_eq!(
            params.dust_mode.normalized_value_to_string(0.5, true),
            "vinyl"
        );
        assert_eq!(
            params.dust_mode.normalized_value_to_string(1.0, true),
            "lofi"
        );
        assert_eq!(
            params.dust_mode.string_to_normalized_value("lofi"),
            Some(1.0)
        );

        assert_eq!(params.air_mode.to_string(), "fresh");
        assert_eq!(
            params.air_mode.normalized_value_to_string(0.5, true),
            "silk"
        );
        assert_eq!(
            params.air_mode.normalized_value_to_string(1.0, true),
            "muff"
        );
        assert_eq!(
            params.air_mode.string_to_normalized_value("silk"),
            Some(0.5)
        );

        assert_eq!(params.wobble_mode.to_string(), "tape");
        assert_eq!(
            params.wobble_mode.normalized_value_to_string(0.0, true),
            "wow"
        );
        assert_eq!(
            params.wobble_mode.normalized_value_to_string(1.0, true),
            "warped"
        );
        assert_eq!(
            params.wobble_mode.string_to_normalized_value("wow"),
            Some(0.0)
        );

        assert_eq!(params.noise_mode.to_string(), "tape");
        assert_eq!(
            params
                .noise_mode
                .normalized_value_to_string(1.0 / 3.0, true),
            "vinyl"
        );
        assert_eq!(
            params
                .noise_mode
                .normalized_value_to_string(2.0 / 3.0, true),
            "pink"
        );
        assert_eq!(
            params.noise_mode.normalized_value_to_string(1.0, true),
            "muff"
        );
        assert_eq!(
            params.noise_mode.string_to_normalized_value("pink"),
            Some(2.0 / 3.0)
        );

        assert_eq!(params.bloom_mode.to_string(), "room");
        assert_eq!(
            params
                .bloom_mode
                .normalized_value_to_string(1.0 / 3.0, true),
            "hall"
        );
        assert_eq!(
            params
                .bloom_mode
                .normalized_value_to_string(2.0 / 3.0, true),
            "smile"
        );
        assert_eq!(
            params.bloom_mode.normalized_value_to_string(1.0, true),
            "shimmer"
        );
        assert_eq!(
            params.bloom_mode.string_to_normalized_value("shimmer"),
            Some(1.0)
        );

        assert_eq!(params.bypass.to_string(), "Off");
        assert_eq!(params.bypass.normalized_value_to_string(1.0, true), "On");
        assert_eq!(params.bypass.string_to_normalized_value("On"), Some(1.0));
        let bypass_ptr = params
            .param_map()
            .into_iter()
            .find(|(id, _, _)| id == "bypass")
            .map(|(_, ptr, _)| ptr)
            .expect("bypass parameter should exist");
        // SAFETY: `params` outlives `bypass_ptr` within this test.
        let bypass_flags = unsafe { bypass_ptr.flags() };
        assert!(bypass_flags.contains(ParamFlags::BYPASS));
        assert!(!bypass_flags.contains(ParamFlags::HIDE_IN_GENERIC_UI));
        assert!(!bypass_flags.contains(ParamFlags::HIDDEN));
        assert!(!bypass_flags.contains(ParamFlags::NON_AUTOMATABLE));
        // SAFETY: `params` outlives `bypass_ptr` within this test.
        assert_eq!(unsafe { bypass_ptr.step_count() }, Some(1));
        assert!(!params.bypass.value());
    }

    #[test]
    fn to_dsp_params_maps_all_fields() {
        let params = SummertimeHostParams::default();
        assert_eq!(params.to_dsp_params(), SummertimeParams::default());

        let updates = [
            ("warmth", 0.8),
            ("warmth_mode", 1.0),
            ("warmth_mix", 0.45),
            ("warmth_bypass", 1.0),
            ("dust", 0.7),
            ("dust_mode", 0.5),
            ("dust_mix", 0.55),
            ("dust_bypass", 0.0),
            ("air", 0.65),
            ("air_mode", 1.0),
            ("air_mix", 0.4),
            ("air_bypass", 1.0),
            ("wobble", 0.6),
            ("wobble_mode", 0.0),
            ("wobble_mix", 0.75),
            ("wobble_bypass", 0.0),
            ("noise", 0.5),
            ("noise_mode", 2.0 / 3.0),
            ("noise_mix", 0.35),
            ("noise_bypass", 1.0),
            ("bloom", 0.7),
            ("bloom_mode", 1.0),
            ("bloom_mix", 0.65),
            ("bloom_bypass", 0.0),
            ("out_gain", 0.8),
            ("bypass", 1.0),
        ];

        for (id, ptr, _) in params.param_map() {
            let (_, norm) = updates
                .iter()
                .find(|(target, _)| *target == id)
                .expect("every parameter should be covered");
            // SAFETY: `params` outlives `ptr` within this test.
            unsafe {
                ptr._internal_set_normalized_value(*norm);
            }
        }

        let mapped = params.to_dsp_params();
        assert!((mapped.warmth - 0.8).abs() < 1e-6);
        assert_eq!(mapped.warmth_mode, WarmthMode::Crunch);
        assert!((mapped.warmth_mix - 0.45).abs() < 1e-6);
        assert!((mapped.dust - 0.7).abs() < 1e-6);
        assert_eq!(mapped.dust_mode, DustMode::Vinyl);
        assert!((mapped.dust_mix - 0.55).abs() < 1e-6);
        assert!((mapped.air - 0.65).abs() < 1e-6);
        assert_eq!(mapped.air_mode, AirMode::Muff);
        assert!((mapped.air_mix - 0.4).abs() < 1e-6);
        assert!((mapped.wobble - 0.6).abs() < 1e-6);
        assert_eq!(mapped.wobble_mode, WobbleMode::Wow);
        assert!((mapped.wobble_mix - 0.75).abs() < 1e-6);
        assert!((mapped.noise - 0.5).abs() < 1e-6);
        assert_eq!(mapped.noise_mode, NoiseMode::Pink);
        assert!((mapped.noise_mix - 0.35).abs() < 1e-6);
        assert!((mapped.bloom - 0.7).abs() < 1e-6);
        assert_eq!(mapped.bloom_mode, BloomMode::Shimmer);
        assert!((mapped.bloom_mix - 0.65).abs() < 1e-6);
        assert!((mapped.out_gain_db - 6.0).abs() < 1e-4);
        assert!(mapped.bypass);
        assert!(mapped.warmth_bypass);
        assert!(!mapped.dust_bypass);
        assert!(mapped.air_bypass);
        assert!(!mapped.wobble_bypass);
        assert!(mapped.noise_bypass);
        assert!(!mapped.bloom_bypass);
    }
}
