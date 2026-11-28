use std::sync::Arc;

use nice_plug::prelude::*;
use summertime_dsp::{NoiseMode, SummertimeParams};

/// Host-exposed procedural noise character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum HostNoiseMode {
    #[name = "Tape"]
    Tape,
    #[name = "Vinyl"]
    Vinyl,
}

impl From<HostNoiseMode> for NoiseMode {
    #[inline]
    fn from(mode: HostNoiseMode) -> Self {
        match mode {
            HostNoiseMode::Tape => NoiseMode::Tape,
            HostNoiseMode::Vinyl => NoiseMode::Vinyl,
        }
    }
}

/// Nine continuous and discrete host parameters for `summertime`.
#[derive(Params)]
pub struct SummertimeHostParams {
    #[id = "warmth"]
    pub warmth: FloatParam,
    #[id = "wobble"]
    pub wobble: FloatParam,
    #[id = "dust"]
    pub dust: FloatParam,
    #[id = "air"]
    pub air: FloatParam,
    #[id = "noise"]
    pub noise: FloatParam,
    #[id = "noise_mode"]
    pub noise_mode: EnumParam<HostNoiseMode>,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "out_gain"]
    pub out_gain: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
}

impl Default for SummertimeHostParams {
    fn default() -> Self {
        Self {
            warmth: percent_param("Warmth", 0.0),
            wobble: percent_param("Wobble", 0.0),
            dust: percent_param("Dust", 0.0),
            air: bipolar_percent_param("Air", 0.0),
            noise: percent_param("Noise", 0.0),
            noise_mode: EnumParam::new("Tape / Vinyl", HostNoiseMode::Tape),
            mix: percent_param("Mix", 1.0),
            out_gain: db_param("Out", 0.0, -18.0, 12.0),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}

impl SummertimeHostParams {
    /// Reads current host parameter values into a DSP block snapshot.
    #[inline]
    pub fn to_dsp_params(&self) -> SummertimeParams {
        SummertimeParams {
            warmth: self.warmth.value(),
            wobble: self.wobble.value(),
            dust: self.dust.value(),
            air: self.air.value(),
            noise: self.noise.value(),
            noise_mode: self.noise_mode.value().into(),
            out_gain_db: self.out_gain.value(),
            bypass: self.bypass.value(),
            ..SummertimeParams::default()
        }
    }
}

fn percent_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_unit("%")
        .with_value_to_string(v2s_percent_rounded())
        .with_string_to_value(formatters::s2v_f32_percentage())
}

fn bipolar_percent_param(name: &str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Linear {
            min: -1.0,
            max: 1.0,
        },
    )
    .with_unit("%")
    .with_value_to_string(v2s_bipolar_percent())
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

fn v2s_bipolar_percent() -> ValueToString {
    Arc::new(|value| {
        let pct = (value * 100.0).round();
        if pct == 0.0 {
            String::from("0")
        } else if pct > 0.0 {
            format!("+{pct:.0}")
        } else {
            format!("{pct:.0}")
        }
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
        assert_eq!(
            ids,
            [
                "warmth",
                "wobble",
                "dust",
                "air",
                "noise",
                "noise_mode",
                "mix",
                "out_gain",
                "bypass",
            ]
        );
    }

    #[test]
    fn hint_bar_formatting_and_parsing() {
        let params = SummertimeHostParams::default();

        assert_eq!(params.warmth.to_string(), "0%");
        assert_eq!(params.warmth.normalized_value_to_string(0.5, true), "50%");
        assert_eq!(params.warmth.string_to_normalized_value("75%"), Some(0.75));

        assert_eq!(params.air.to_string(), "0%");
        assert_eq!(params.air.normalized_value_to_string(0.0, true), "-100%");
        assert_eq!(params.air.normalized_value_to_string(1.0, true), "+100%");
        assert_eq!(params.air.string_to_normalized_value("+50%"), Some(0.75));
        assert_eq!(params.air.string_to_normalized_value("-50%"), Some(0.25));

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

        assert_eq!(params.noise_mode.to_string(), "Tape");
        assert_eq!(
            params.noise_mode.normalized_value_to_string(1.0, true),
            "Vinyl"
        );

        assert_eq!(params.bypass.to_string(), "Off");
        assert_eq!(params.bypass.normalized_value_to_string(1.0, true), "On");
    }
}
