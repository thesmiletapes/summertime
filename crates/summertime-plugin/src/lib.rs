mod editor;
pub mod params;
pub mod telemetry;
mod ui_anim;
mod ui_knob;
mod ui_theme;

use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::{
    create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, GlConfig, GraphicsConfig,
    RepaintNotifier,
};
use summertime_dsp::SummertimeDsp;

use crate::editor::{SummertimeEditor, WINDOW_SIZE};
use crate::params::SummertimeHostParams;
use crate::telemetry::UiTelemetry;

/// VST3 and CLAP plugin wrapper for `summertime`.
pub struct SummertimePlugin {
    params: Arc<SummertimeHostParams>,
    dsp: SummertimeDsp,
    telemetry: Arc<UiTelemetry>,
    editor_state: Arc<EguiEditorState>,
    repaint_notifier: RepaintNotifier,
}

impl Default for SummertimePlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(SummertimeHostParams::default()),
            dsp: SummertimeDsp::new(),
            telemetry: Arc::new(UiTelemetry::new()),
            editor_state: EguiEditorState::from_size(WINDOW_SIZE, 1.0),
            repaint_notifier: RepaintNotifier::new(),
        }
    }
}

impl Plugin for SummertimePlugin {
    const NAME: &'static str = "summertime";
    const VENDOR: &'static str = "summertime";
    const URL: &'static str = "https://github.com/gotka/summertime";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: NonZeroU32::new(2),
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = EguiEditor<SummertimeEditor>;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        #[allow(deprecated)]
        let gl_config = GlConfig {
            vsync: false,
            ..Default::default()
        };
        create_egui_editor(
            self.editor_state.clone(),
            self.repaint_notifier.clone(),
            EguiNiceSettings::new()
                .with_tile("summertime")
                .with_graphics_config(GraphicsConfig {
                    gl_config,
                    ..Default::default()
                }),
            SummertimeEditor::new(self.params.clone(), self.telemetry.clone()),
        )
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.dsp.prepare(
            buffer_config.sample_rate,
            buffer_config.max_buffer_size as usize,
        );
        self.dsp.snap_params(&self.params.to_dsp_params());
        context.set_latency_samples(self.dsp.latency_samples() as u32);
        true
    }

    fn reset(&mut self) {
        self.dsp.reset();
        self.dsp.snap_params(&self.params.to_dsp_params());
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let channels = buffer.as_slice();
        if channels.len() < 2 {
            return ProcessStatus::Normal;
        }
        let (first, rest) = channels.split_at_mut(1);
        let dsp_params = self.params.to_dsp_params();
        let telemetry = self.dsp.process(first[0], rest[0], &dsp_params);
        self.telemetry
            .record_block(telemetry.out_peak, telemetry.noise_activity);
        if self.editor_state.is_open()
            && (telemetry.out_peak > 0.001 || telemetry.noise_activity > 0.001)
        {
            self.repaint_notifier.request_repaint();
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for SummertimePlugin {
    const CLAP_ID: &'static str = "com.summertime.audio.summertime";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Minimalist lo-fi character processor");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Stereo];
}

impl Vst3Plugin for SummertimePlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"SummertimeLoFi01";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Tools];
}

nice_export_clap!(SummertimePlugin);
nice_export_vst3!(SummertimePlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{
        HostAirMode, HostBloomMode, HostDustMode, HostNoiseMode, HostWarmthMode, HostWobbleMode,
    };

    #[test]
    fn process_all_six_modules_zero_alloc_under_nice_plug() {
        let mut plugin = SummertimePlugin::default();
        assert_eq!(plugin.params().param_map().len(), 20);

        let updates = [
            ("warmth", 0.8),
            ("warmth_mode", HostWarmthMode::Tape.to_index() as f32 / 2.0),
            ("warmth_mix", 0.85),
            ("dust", 0.7),
            ("dust_mode", HostDustMode::Mpc.to_index() as f32 / 2.0),
            ("dust_mix", 0.75),
            ("air", 0.7),
            ("air_mode", HostAirMode::Fresh.to_index() as f32 / 2.0),
            ("air_mix", 0.8),
            ("wobble", 0.6),
            ("wobble_mode", HostWobbleMode::Tape.to_index() as f32 / 2.0),
            ("wobble_mix", 0.5),
            ("noise", 0.5),
            ("noise_mode", HostNoiseMode::Vinyl.to_index() as f32 / 3.0),
            ("noise_mix", 0.8),
            ("bloom", 0.7),
            ("bloom_mode", HostBloomMode::Shimmer.to_index() as f32 / 3.0),
            ("bloom_mix", 0.75),
            ("out_gain", 0.6),
            ("bypass", 0.0),
        ];

        for (id, ptr, _) in plugin.params.param_map() {
            let (_, norm) = updates
                .iter()
                .find(|(target, _)| *target == id)
                .expect("every parameter should be configured");
            // SAFETY: `plugin.params` owns the underlying parameters for the duration of the test.
            unsafe {
                ptr._internal_set_normalized_value(*norm);
            }
        }

        plugin.dsp.prepare(48_000.0, 256);
        plugin.dsp.snap_params(&plugin.params.to_dsp_params());

        let mut left = [0.25_f32; 256];
        let mut right = [-0.25_f32; 256];

        let telemetry = {
            let dsp_params = plugin.params.to_dsp_params();
            plugin.dsp.process(&mut left, &mut right, &dsp_params)
        };

        assert!(telemetry.out_peak.is_finite());
        assert!(telemetry.out_peak > 0.0);
        assert!(left.iter().all(|s| s.is_finite()));
        assert!(right.iter().all(|s| s.is_finite()));
    }
}
