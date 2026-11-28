mod editor;
pub mod params;

use std::sync::Arc;

use nice_plug::prelude::*;
use nice_plug_egui::{
    create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, RepaintNotifier,
};
use summertime_dsp::SummertimeDsp;

use crate::editor::{SummertimeEditor, WINDOW_SIZE};
use crate::params::SummertimeHostParams;

/// VST3 and CLAP plugin wrapper for `summertime`.
pub struct SummertimePlugin {
    params: Arc<SummertimeHostParams>,
    dsp: SummertimeDsp,
    editor_state: Arc<EguiEditorState>,
    repaint_notifier: RepaintNotifier,
}

impl Default for SummertimePlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(SummertimeHostParams::default()),
            dsp: SummertimeDsp::new(),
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
        create_egui_editor(
            self.editor_state.clone(),
            self.repaint_notifier.clone(),
            EguiNiceSettings::new().with_tile("summertime"),
            SummertimeEditor::new(self.params.clone()),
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
        let _telemetry = self.dsp.process(first[0], rest[0], &dsp_params);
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
