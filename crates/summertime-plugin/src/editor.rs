use std::sync::Arc;

use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{widgets, NiceEguiApp};

use crate::params::{HostNoiseMode, SummertimeHostParams};

/// Fixed logical window size required by the `summertime` specification.
pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(580.0, 340.0);

/// Minimal Slice 2 editor for DAW parameter, automation, and Hint Bar verification.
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
            ui.horizontal(|ui| {
                ui.heading("summertime (Slice 2 DAW Gate)");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let bypass = self.params.bypass.value();
                    let label = if bypass { "Bypass: On" } else { "Bypass: Off" };
                    if ui.selectable_label(bypass, label).clicked() {
                        setter.begin_set_parameter(&self.params.bypass);
                        setter.set_parameter(&self.params.bypass, !bypass);
                        setter.end_set_parameter(&self.params.bypass);
                    }
                });
            });

            ui.separator();

            egui::Grid::new("slice2_params_grid")
                .num_columns(3)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    float_row(ui, "Warmth", &self.params.warmth, &setter);
                    float_row(ui, "Wobble", &self.params.wobble, &setter);
                    float_row(ui, "Dust", &self.params.dust, &setter);
                    float_row(ui, "Air", &self.params.air, &setter);
                    float_row(ui, "Noise", &self.params.noise, &setter);

                    ui.label("Tape / Vinyl");
                    ui.horizontal(|ui| {
                        let mode = self.params.noise_mode.value();
                        for (variant, title) in [
                            (HostNoiseMode::Tape, "Tape"),
                            (HostNoiseMode::Vinyl, "Vinyl"),
                        ] {
                            if ui.selectable_label(mode == variant, title).clicked()
                                && mode != variant
                            {
                                setter.begin_set_parameter(&self.params.noise_mode);
                                setter.set_parameter(&self.params.noise_mode, variant);
                                setter.end_set_parameter(&self.params.noise_mode);
                            }
                        }
                    });
                    ui.label(self.params.noise_mode.to_string());
                    ui.end_row();

                    float_row(ui, "Mix", &self.params.mix, &setter);
                    float_row(ui, "Out", &self.params.out_gain, &setter);
                });
        });
    }
}

fn float_row(ui: &mut egui::Ui, label: &str, param: &FloatParam, setter: &ParamSetter<'_>) {
    ui.label(label);
    ui.add(
        widgets::ParamSlider::for_param(param, setter)
            .without_value()
            .with_width(300.0),
    );
    ui.label(param.to_string());
    ui.end_row();
}
