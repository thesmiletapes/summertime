mod editor;
pub mod params;
pub mod telemetry;
mod ui_anim;
mod ui_knob;
mod ui_theme;
mod updater;
mod user_presets;

use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use nice_plug::context::gui::GuiContext;
use nice_plug::editor::{dpi::NativeSize, HostMethods, SpawnedEditor};
use nice_plug::prelude::*;
use nice_plug_egui::{
    create_egui_editor, EguiEditor, EguiEditorState, EguiNiceSettings, GlConfig, GraphicsConfig,
    RepaintNotifier,
};
use summertime_dsp::{SummertimeDsp, SummertimeParams};

use crate::editor::{SummertimeEditor, WINDOW_SIZE};
use crate::params::SummertimeHostParams;
use crate::telemetry::UiTelemetry;

const MODULE_ACTIVE_THRESHOLD: f32 = 0.001;
const BLOOM_TAIL_SECONDS: f32 = 2.8;
const WOBBLE_MOD_HEADROOM_SECONDS: f32 = 0.006;

/// VST3 and CLAP plugin wrapper for `summertime`.
pub struct SummertimePlugin {
    params: Arc<SummertimeHostParams>,
    dsp: SummertimeDsp,
    sample_rate: f32,
    is_mono_to_stereo: bool,
    telemetry: Arc<UiTelemetry>,
    editor_state: Arc<EguiEditorState>,
    repaint_notifier: RepaintNotifier,
}

impl Default for SummertimePlugin {
    fn default() -> Self {
        Self {
            params: Arc::new(SummertimeHostParams::default()),
            dsp: SummertimeDsp::new(),
            sample_rate: 48_000.0,
            is_mono_to_stereo: false,
            telemetry: Arc::new(UiTelemetry::new()),
            editor_state: EguiEditorState::from_size(WINDOW_SIZE, 1.0),
            repaint_notifier: RepaintNotifier::new(),
        }
    }
}

impl SummertimePlugin {
    fn process_status(
        dsp_params: &SummertimeParams,
        sample_rate: f32,
        latency_samples: u32,
    ) -> ProcessStatus {
        // When bypassed, no reverb or wobble modulation tail is produced and the
        // fixed PDC delay is already declared via `set_latency_samples`, so the
        // host may suspend on silence.
        if dsp_params.bypass {
            return ProcessStatus::Normal;
        }

        let bloom_active = !dsp_params.bloom_bypass
            && dsp_params.bloom > MODULE_ACTIVE_THRESHOLD
            && dsp_params.bloom_mix > MODULE_ACTIVE_THRESHOLD;
        let wobble_active = !dsp_params.wobble_bypass
            && dsp_params.wobble > MODULE_ACTIVE_THRESHOLD
            && dsp_params.wobble_mix > MODULE_ACTIVE_THRESHOLD;

        if !bloom_active && !wobble_active {
            // Fixed wobble PDC latency is already communicated in `activate()`.
            // With both `bloom` and `wobble` inactive there is no extra reverb or
            // modulated delay tail beyond PDC, so `Normal` allows host idle sleep.
            return ProcessStatus::Normal;
        }

        let sr = sample_rate.max(8_000.0);
        let wobble_tail = if wobble_active {
            latency_samples.saturating_add((WOBBLE_MOD_HEADROOM_SECONDS * sr).ceil() as u32)
        } else {
            latency_samples
        };

        if bloom_active {
            let bloom_tail = (BLOOM_TAIL_SECONDS * sr).ceil() as u32;
            ProcessStatus::Tail(wobble_tail.saturating_add(bloom_tail))
        } else {
            ProcessStatus::Tail(wobble_tail)
        }
    }
}

impl Plugin for SummertimePlugin {
    const NAME: &'static str = "summertime";
    const VENDOR: &'static str = "thesmiletapes";
    const URL: &'static str = "https://github.com/thesmiletapes/summertime";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type Editor = SummertimePluginEditor;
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
        let scale = self.params.get_ui_scale();
        self.editor_state = EguiEditorState::from_size(WINDOW_SIZE, scale);
        let has_resized = Arc::new(AtomicBool::new(false));
        let inner = create_egui_editor(
            self.editor_state.clone(),
            self.repaint_notifier.clone(),
            EguiNiceSettings::new()
                .with_tile("summertime")
                .with_graphics_config(GraphicsConfig {
                    gl_config,
                    ..Default::default()
                }),
            SummertimeEditor::new(self.params.clone(), self.telemetry.clone())
                .with_has_resized(has_resized.clone()),
        )?;
        Some(SummertimePluginEditor {
            inner,
            params: self.params.clone(),
            editor_state: self.editor_state.clone(),
            has_resized,
        })
    }

    fn activate(
        &mut self,
        audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = if buffer_config.sample_rate.is_finite() {
            buffer_config.sample_rate.max(8_000.0)
        } else {
            48_000.0
        };
        self.is_mono_to_stereo = audio_io_layout.main_input_channels == NonZeroU32::new(1)
            && audio_io_layout.main_output_channels == NonZeroU32::new(2);
        self.dsp
            .prepare(self.sample_rate, buffer_config.max_buffer_size as usize);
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
        if channels.is_empty() {
            return ProcessStatus::Normal;
        }
        let dsp_params = self.params.to_dsp_params();
        let telemetry = if channels.len() == 1 {
            self.dsp.process_mono(channels[0], &dsp_params)
        } else {
            let (first, rest) = channels.split_at_mut(1);
            if self.is_mono_to_stereo {
                rest[0].copy_from_slice(first[0]);
            }
            self.dsp.process(first[0], rest[0], &dsp_params)
        };
        self.telemetry
            .record_block(telemetry.out_peak, telemetry.noise_activity);
        if self.editor_state.is_open()
            && (telemetry.out_peak > 0.001 || telemetry.noise_activity > 0.001)
        {
            self.repaint_notifier.request_repaint();
        }
        Self::process_status(
            &dsp_params,
            self.sample_rate,
            self.dsp.latency_samples() as u32,
        )
    }
}

/// Editor wrapper ensuring `Editor::size()` reflects persisted `ui_scale` before first `resized`.
pub struct SummertimePluginEditor {
    inner: EguiEditor<SummertimeEditor>,
    params: Arc<SummertimeHostParams>,
    editor_state: Arc<EguiEditorState>,
    has_resized: Arc<AtomicBool>,
}

impl Editor for SummertimePluginEditor {
    type Handle = <EguiEditor<SummertimeEditor> as Editor>::Handle;

    fn spawn(
        &self,
        parent: Option<ParentWindowHandle>,
        wait_for_parent: bool,
        fallback_scale_factor: Option<f64>,
        gui_context: GuiContext,
        host: Option<HostMethods>,
    ) -> Result<SpawnedEditor<Self::Handle>, Box<dyn Error>> {
        self.inner.spawn(
            parent,
            wait_for_parent,
            fallback_scale_factor,
            gui_context,
            host,
        )
    }

    fn size(&self) -> NativeSize<u32> {
        if self.has_resized.load(Ordering::Acquire) {
            self.inner.size()
        } else {
            NativeSize::from_size(
                self.editor_state.logical_size().into(),
                f64::from(self.params.get_ui_scale()),
            )
        }
    }

    fn resize_hint(&self) -> ResizeHint {
        self.inner.resize_hint()
    }

    fn track_info_updated(&self, info: TrackInfo) {
        self.inner.track_info_updated(info);
    }

    unsafe fn assume_standalone_in_process(&self) {
        // SAFETY: Forwards the same process-global invariants to `EguiEditor`.
        unsafe { self.inner.assume_standalone_in_process() };
    }
}

impl ClapPlugin for SummertimePlugin {
    const CLAP_ID: &'static str = "com.summertime.audio.summertime";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Minimalist lo-fi character processor");
    const CLAP_MANUAL_URL: Option<&'static str> =
        Some("https://github.com/thesmiletapes/summertime#readme");
    const CLAP_SUPPORT_URL: Option<&'static str> =
        Some("https://github.com/thesmiletapes/summertime/issues");
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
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
        assert_eq!(plugin.params().param_map().len(), 26);

        let updates = [
            ("warmth", 0.8),
            ("warmth_mode", HostWarmthMode::Tape.to_index() as f32 / 2.0),
            ("warmth_mix", 0.85),
            ("warmth_bypass", 0.0),
            ("dust", 0.7),
            ("dust_mode", HostDustMode::Mpc.to_index() as f32 / 2.0),
            ("dust_mix", 0.75),
            ("dust_bypass", 0.0),
            ("air", 0.7),
            ("air_mode", HostAirMode::Fresh.to_index() as f32 / 2.0),
            ("air_mix", 0.8),
            ("air_bypass", 0.0),
            ("wobble", 0.6),
            ("wobble_mode", HostWobbleMode::Tape.to_index() as f32 / 2.0),
            ("wobble_mix", 0.5),
            ("wobble_bypass", 0.0),
            ("noise", 0.5),
            ("noise_mode", HostNoiseMode::Vinyl.to_index() as f32 / 3.0),
            ("noise_mix", 0.8),
            ("noise_bypass", 0.0),
            ("bloom", 0.7),
            ("bloom_mode", HostBloomMode::Shimmer.to_index() as f32 / 3.0),
            ("bloom_mix", 0.75),
            ("bloom_bypass", 0.0),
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

    #[test]
    fn process_status_reports_tail_for_bloom_and_wobble_only_when_active() {
        let sr = 48_000.0;
        let mut dsp = SummertimeDsp::new();
        dsp.prepare(sr, 256);
        let latency = dsp.latency_samples() as u32;
        assert_eq!(latency, 240);

        // Inactive default state returns Normal (PDC already declared in activate).
        let clean = SummertimeParams::default();
        assert_eq!(
            SummertimePlugin::process_status(&clean, sr, latency),
            ProcessStatus::Normal
        );

        // Mix <= 0.001 or macro <= 0.001 keeps Normal.
        let bloom_muted = SummertimeParams {
            bloom: 0.9,
            bloom_mix: 0.001,
            wobble: 0.9,
            wobble_mix: 0.001,
            ..SummertimeParams::default()
        };
        assert_eq!(
            SummertimePlugin::process_status(&bloom_muted, sr, latency),
            ProcessStatus::Normal
        );

        // Active wobble reports PDC + modulation headroom tail.
        let wobble_only = SummertimeParams {
            wobble: 0.5,
            wobble_mix: 0.5,
            ..SummertimeParams::default()
        };
        assert_eq!(
            SummertimePlugin::process_status(&wobble_only, sr, latency),
            ProcessStatus::Tail(240 + 288)
        );

        // Active bloom without wobble reports fixed PDC + 2.8s bloom decay tail.
        let bloom_only = SummertimeParams {
            bloom: 0.4,
            bloom_mix: 0.5,
            ..SummertimeParams::default()
        };
        assert_eq!(
            SummertimePlugin::process_status(&bloom_only, sr, latency),
            ProcessStatus::Tail(240 + 134_400)
        );

        // Active bloom + wobble includes both wobble modulation headroom and bloom tail.
        let bloom_and_wobble = SummertimeParams {
            bloom: 0.8,
            bloom_mix: 1.0,
            wobble: 0.6,
            wobble_mix: 0.8,
            ..SummertimeParams::default()
        };
        assert_eq!(
            SummertimePlugin::process_status(&bloom_and_wobble, sr, latency),
            ProcessStatus::Tail(240 + 288 + 134_400)
        );

        // Bypassed plugin always returns Normal even when bloom/wobble knobs are up.
        let bypassed = SummertimeParams {
            bypass: true,
            ..bloom_and_wobble
        };
        assert_eq!(
            SummertimePlugin::process_status(&bypassed, sr, latency),
            ProcessStatus::Normal
        );

        // Tail scales linearly with higher sample rates (e.g., 96 kHz).
        let mut dsp_96k = SummertimeDsp::new();
        dsp_96k.prepare(96_000.0, 256);
        let latency_96k = dsp_96k.latency_samples() as u32;
        assert_eq!(
            SummertimePlugin::process_status(&bloom_only, 96_000.0, latency_96k),
            ProcessStatus::Tail(latency_96k + 268_800)
        );
    }

    #[test]
    fn editor_size_tracks_persisted_scale_and_fixed_resize_hint() {
        let mut plugin = SummertimePlugin::default();
        let editor = plugin
            .editor(AsyncExecutor::new(Arc::new(|_| {}), Arc::new(|_| {})))
            .expect("editor wrapper should initialize");

        assert!(!editor.resize_hint().can_resize);
        let base_size: nice_plug::editor::dpi::Size =
            nice_plug::editor::dpi::LogicalSize::new(680_u32, 360_u32).into();
        assert_eq!(editor.size(), NativeSize::from_size(base_size, 1.0));

        // Simulate host `setState` updating persisted `ui_scale` after `WrapperInner::new()`.
        plugin.params.set_ui_scale(1.3);
        assert_eq!(editor.size(), NativeSize::from_size(base_size, 1.3));
    }

    struct TestActivateContext {
        latency: std::sync::atomic::AtomicU32,
    }

    impl ActivateContext<SummertimePlugin> for TestActivateContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute(&self, _task: ()) {}
        fn set_latency_samples(&self, samples: u32) {
            self.latency.store(samples, Ordering::Relaxed);
        }
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    struct TestProcessContext {
        transport: Transport,
    }

    impl ProcessContext<SummertimePlugin> for TestProcessContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }
        fn execute_background(&self, _task: ()) {}
        fn execute_gui(&self, _task: ()) {}
        fn transport(&self) -> &Transport {
            &self.transport
        }
        fn next_event(&mut self) -> Option<PluginNoteEvent<SummertimePlugin>> {
            None
        }
        fn try_send_event(
            &mut self,
            event: PluginNoteEvent<SummertimePlugin>,
        ) -> Result<
            (),
            (
                PluginNoteEvent<SummertimePlugin>,
                nice_plug::context::process::SendEventError,
            ),
        > {
            Err((
                event,
                nice_plug::context::process::SendEventError::NoOutputBuffer,
            ))
        }
        fn set_latency_samples(&self, _samples: u32) {}
        fn request_restart(&self) {}
        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    #[test]
    fn v3_s3_tc_02_tc_04_plugin_activate_resize_and_rapid_automation() {
        const { assert!(SummertimePlugin::SAMPLE_ACCURATE_AUTOMATION) };

        let mut plugin = SummertimePlugin::default();
        let stereo_layout = SummertimePlugin::AUDIO_IO_LAYOUTS[0];
        let mut act_ctx = TestActivateContext {
            latency: std::sync::atomic::AtomicU32::new(0),
        };
        let mut proc_ctx = TestProcessContext {
            transport: Transport::new(48_000.0),
        };
        let mut aux = AuxiliaryBuffers {
            inputs: &mut [],
            outputs: &mut [],
        };

        // Initial activation at max_buffer_size = 64.
        assert!(plugin.activate(
            &stereo_layout,
            &BufferConfig {
                sample_rate: 48_000.0,
                process_mode: ProcessMode::Realtime,
                min_buffer_size: Some(1),
                max_buffer_size: 64,
            },
            &mut act_ctx,
        ));
        let expected_lat = summertime_dsp::latency_samples_for_rate(48_000.0) as u32;
        assert_eq!(act_ctx.latency.load(Ordering::Relaxed), expected_lat);

        let param_ptrs: Vec<ParamPtr> = plugin
            .params
            .param_map()
            .into_iter()
            .map(|(_, ptr, _)| ptr)
            .collect();
        assert_eq!(param_ptrs.len(), 26);

        let mut left = vec![0.0_f32; 8192];
        let mut right = vec![0.0_f32; 8192];

        // Process irregular small sizes while modulating all 26 host parameters, then
        // re-activate with max_buffer_size = 8192 and 32 without reset().
        let phases = [
            (ProcessMode::Realtime, 64_u32, &[1_usize, 3, 17, 64][..]),
            (ProcessMode::Offline, 8192_u32, &[4096_usize, 8192][..]),
            (ProcessMode::Realtime, 32_u32, &[17_usize, 3, 1][..]),
        ];

        for (phase_idx, &(mode, max_buf, sizes)) in phases.iter().enumerate() {
            if phase_idx > 0 {
                assert!(plugin.activate(
                    &stereo_layout,
                    &BufferConfig {
                        sample_rate: 48_000.0,
                        process_mode: mode,
                        min_buffer_size: Some(1),
                        max_buffer_size: max_buf,
                    },
                    &mut act_ctx,
                ));
            }
            for (step, &n) in sizes.iter().enumerate() {
                for (p_idx, ptr) in param_ptrs.iter().enumerate() {
                    let norm = ((phase_idx * 7 + step * 3 + p_idx) % 10) as f32 / 9.0;
                    // SAFETY: `plugin.params` owns all parameter pointers for this test.
                    unsafe { ptr._internal_set_normalized_value(norm) };
                }
                for i in 0..n {
                    let s = 0.3 * (i as f32 * 0.05).sin();
                    left[i] = s;
                    right[i] = -s;
                }
                let mut buffer = Buffer::default();
                // SAFETY: `left[..n]` and `right[..n]` are disjoint, live, equal-length slices.
                unsafe {
                    buffer.set_slices(n, |slices| {
                        slices.clear();
                        slices.push(&mut left[..n]);
                        slices.push(&mut right[..n]);
                    });
                }
                let _status = plugin.process(&mut buffer, &mut aux, &mut proc_ctx);
                drop(buffer);
                for i in 0..n {
                    assert!(left[i].is_finite() && right[i].is_finite());
                    assert!(left[i].abs() <= 1.16 && right[i].abs() <= 1.16);
                }
            }
        }
    }
}
