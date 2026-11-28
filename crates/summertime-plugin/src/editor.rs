use std::sync::Arc;

use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{widgets, NiceEguiApp};

use crate::params::{
    HostAirMode, HostBloomMode, HostDustMode, HostNoiseMode, HostWarmthMode, HostWobbleMode,
    SummertimeHostParams,
};

/// Fixed logical window size required by the `summertime` specification.
pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(680.0, 360.0);

/// Minimal Slice 2.1 editor for DAW parameter, automation, and Hint Bar verification.
pub struct SummertimeEditor {
    params: Arc<SummertimeHostParams>,
    open_state: Option<OpenEditorState>,
}

struct OpenEditorState {
    _egui_ctx: egui::Context,
    gui_ctx: GuiContext,
}

impl SummertimeEditor {
    /// Creates a persistent editor state wrapper around shared plugin parameters.
    pub fn new(params: Arc<SummertimeHostParams>) -> Self {
        Self {
            params,
            open_state: None,
        }
    }
}

impl NiceEguiApp for SummertimeEditor {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        nice_gui_ctx: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        self.open_state = Some(OpenEditorState {
            _egui_ctx: egui_ctx,
            gui_ctx: nice_gui_ctx,
        });
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.open_state = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(state) = self.open_state.as_ref() else {
            return;
        };
        let setter = state.gui_ctx.param_setter();

        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("summertime (slice 2.1)");
            ui.separator();

            ui.columns(6, |cols| {
                draw_module_column(
                    &mut cols[0],
                    "warmth",
                    &self.params.warmth,
                    &self.params.warmth_mode,
                    &[
                        (HostWarmthMode::Tape, "tape"),
                        (HostWarmthMode::Tube, "tube"),
                        (HostWarmthMode::Crunch, "crunch"),
                    ],
                    &self.params.warmth_mix,
                    &setter,
                );
                draw_module_column(
                    &mut cols[1],
                    "dust",
                    &self.params.dust,
                    &self.params.dust_mode,
                    &[
                        (HostDustMode::Mpc, "mpc"),
                        (HostDustMode::Vinyl, "vinyl"),
                        (HostDustMode::Lofi, "lofi"),
                    ],
                    &self.params.dust_mix,
                    &setter,
                );
                draw_module_column(
                    &mut cols[2],
                    "air",
                    &self.params.air,
                    &self.params.air_mode,
                    &[
                        (HostAirMode::Fresh, "fresh"),
                        (HostAirMode::Silk, "silk"),
                        (HostAirMode::Muff, "muff"),
                    ],
                    &self.params.air_mix,
                    &setter,
                );
                draw_module_column(
                    &mut cols[3],
                    "wobble",
                    &self.params.wobble,
                    &self.params.wobble_mode,
                    &[
                        (HostWobbleMode::Wow, "wow"),
                        (HostWobbleMode::Tape, "tape"),
                        (HostWobbleMode::Warped, "warped"),
                    ],
                    &self.params.wobble_mix,
                    &setter,
                );
                draw_module_column(
                    &mut cols[4],
                    "noise",
                    &self.params.noise,
                    &self.params.noise_mode,
                    &[
                        (HostNoiseMode::Tape, "tape"),
                        (HostNoiseMode::Vinyl, "vinyl"),
                        (HostNoiseMode::Pink, "pink"),
                        (HostNoiseMode::Muff, "muff"),
                    ],
                    &self.params.noise_mix,
                    &setter,
                );
                draw_module_column(
                    &mut cols[5],
                    "bloom",
                    &self.params.bloom,
                    &self.params.bloom_mode,
                    &[
                        (HostBloomMode::Room, "room"),
                        (HostBloomMode::Hall, "hall"),
                        (HostBloomMode::Smile, "smile"),
                        (HostBloomMode::Shimmer, "shimmer"),
                    ],
                    &self.params.bloom_mix,
                    &setter,
                );
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.strong("out");
                ui.add(
                    widgets::ParamSlider::for_param(&self.params.out_gain, &setter)
                        .without_value()
                        .with_width(240.0),
                );
                ui.label(self.params.out_gain.to_string());
            });
        });
    }
}

fn draw_module_column<M>(
    ui: &mut egui::Ui,
    title: &str,
    macro_param: &FloatParam,
    mode_param: &EnumParam<M>,
    modes: &[(M, &str)],
    mix_param: &FloatParam,
    setter: &ParamSetter<'_>,
) where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    let slider_width = (ui.available_width() - 8.0).max(64.0);
    ui.strong(title);
    ui.add_space(4.0);

    ui.add(
        widgets::ParamSlider::for_param(macro_param, setter)
            .without_value()
            .with_width(slider_width),
    );
    ui.small(macro_param.to_string());
    ui.add_space(6.0);

    ui.small("mode");
    let active_mode = mode_param.value();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
        for &(variant, label) in modes {
            if ui.selectable_label(active_mode == variant, label).clicked()
                && active_mode != variant
            {
                setter.begin_set_parameter(mode_param);
                setter.set_parameter(mode_param, variant);
                setter.end_set_parameter(mode_param);
            }
        }
    });
    ui.add_space(6.0);

    ui.small("mix");
    ui.add(
        widgets::ParamSlider::for_param(mix_param, setter)
            .without_value()
            .with_width(slider_width),
    );
    ui.small(mix_param.to_string());
}
