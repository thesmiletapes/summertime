use std::sync::Arc;

use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::NiceEguiApp;

use crate::params::{
    HostAirMode, HostBloomMode, HostDustMode, HostNoiseMode, HostWarmthMode, HostWobbleMode,
    SummertimeHostParams,
};
use crate::telemetry::UiTelemetry;
use crate::ui_knob::{draw_knob, KnobOutput, KnobState};
use crate::ui_theme::{
    ensure_paper_texture, paint_paper_background, BG_PAPER, INK_PRIMARY, INK_SECONDARY, MINT_OK,
    PEACH_CLIP, TRACK_BG,
};

/// Fixed logical window size required by the `summertime` specification.
pub const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(680.0, 360.0);

const METER_SILENCE_THRESHOLD: f32 = 0.001;
const METER_DECAY_RATE: f32 = 14.0;
const MACRO_KNOB_DIAMETER: f32 = 64.0;
const MIX_KNOB_DIAMETER: f32 = 34.0;
const OUT_KNOB_DIAMETER: f32 = 30.0;

/// Custom `680x360` minimalist lo-fi editor rendered with `egui::Painter`.
pub struct SummertimeEditor {
    params: Arc<SummertimeHostParams>,
    telemetry: Arc<UiTelemetry>,
    open_state: Option<OpenEditorState>,
    modules: [ModuleKnobPair; 6],
    out_knob: KnobState,
    out_meter: f32,
    noise_meter: f32,
}

struct OpenEditorState {
    _egui_ctx: egui::Context,
    gui_ctx: GuiContext,
    paper_texture: Option<egui::TextureHandle>,
}

struct ModuleKnobPair {
    macro_knob: KnobState,
    mix_knob: KnobState,
}

impl ModuleKnobPair {
    fn from_params(macro_param: &FloatParam, mix_param: &FloatParam) -> Self {
        Self {
            macro_knob: KnobState::new(macro_param.modulated_normalized_value()),
            mix_knob: KnobState::new(mix_param.modulated_normalized_value()),
        }
    }
}

impl SummertimeEditor {
    /// Creates a persistent editor state wrapper around shared parameters and telemetry.
    pub fn new(params: Arc<SummertimeHostParams>, telemetry: Arc<UiTelemetry>) -> Self {
        let modules = [
            ModuleKnobPair::from_params(&params.warmth, &params.warmth_mix),
            ModuleKnobPair::from_params(&params.dust, &params.dust_mix),
            ModuleKnobPair::from_params(&params.air, &params.air_mix),
            ModuleKnobPair::from_params(&params.wobble, &params.wobble_mix),
            ModuleKnobPair::from_params(&params.noise, &params.noise_mix),
            ModuleKnobPair::from_params(&params.bloom, &params.bloom_mix),
        ];
        let out_knob = KnobState::new(params.out_gain.modulated_normalized_value());

        Self {
            params,
            telemetry,
            open_state: None,
            modules,
            out_knob,
            out_meter: 0.0,
            noise_meter: 0.0,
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
            paper_texture: None,
        });
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.open_state = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(state) = self.open_state.as_mut() else {
            return;
        };
        let setter = state.gui_ctx.param_setter();
        let dt = ui.input(|i| i.unstable_dt).clamp(1.0 / 120.0, 0.05);

        let (raw_out, raw_noise) = self.telemetry.take_peaks();
        let decay = (-dt * METER_DECAY_RATE).exp();
        self.out_meter = decay_meter(self.out_meter, raw_out, decay);
        self.noise_meter = decay_meter(self.noise_meter, raw_noise, decay);

        let mut interacting = false;
        let mut animating = false;

        let panel_frame = egui::Frame::NONE.fill(BG_PAPER).inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 12,
            bottom: 12,
        });

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                let bg_rect = ui.max_rect().expand2(egui::vec2(16.0, 12.0));
                let texture = ensure_paper_texture(ui.ctx(), &mut state.paper_texture);
                paint_paper_background(ui.painter(), bg_rect, texture);

                ui.visuals_mut().override_text_color = Some(INK_PRIMARY);

                draw_header(ui, self.out_meter);
                ui.add_space(10.0);
                draw_subtle_rule(ui);
                ui.add_space(14.0);

                let (hero_interacting, hero_animating) = draw_hero(
                    ui,
                    &self.params,
                    &mut self.modules,
                    self.noise_meter,
                    &setter,
                    dt,
                );
                interacting |= hero_interacting;
                animating |= hero_animating;

                ui.add_space(14.0);
                draw_subtle_rule(ui);
                ui.add_space(10.0);

                let out_knob_state =
                    draw_footer(ui, &self.params.out_gain, &mut self.out_knob, &setter, dt);
                interacting |= out_knob_state.interacting;
                animating |= out_knob_state.animating;
            });

        if interacting
            || animating
            || self.out_meter > METER_SILENCE_THRESHOLD
            || self.noise_meter > METER_SILENCE_THRESHOLD
        {
            ui.ctx().request_repaint();
        }
    }
}

fn decay_meter(prev: f32, raw: f32, decay: f32) -> f32 {
    let next = raw.max(prev * decay);
    if next <= METER_SILENCE_THRESHOLD {
        0.0
    } else {
        next
    }
}

fn draw_subtle_rule(ui: &mut egui::Ui) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    let color = TRACK_BG.gamma_multiply(0.8);
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1.0, color),
    );
}

fn draw_header(ui: &mut egui::Ui, out_meter: f32) {
    let (header_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::hover());
    let painter = ui.painter();

    painter.text(
        egui::pos2(header_rect.left(), header_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "summertime",
        egui::FontId::proportional(16.0),
        INK_PRIMARY,
    );

    let preset_rect = egui::Rect::from_center_size(header_rect.center(), egui::vec2(210.0, 24.0));
    painter.rect_filled(preset_rect, egui::CornerRadius::same(12), BG_PAPER);
    painter.rect_stroke(
        preset_rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, TRACK_BG),
        egui::StrokeKind::Inside,
    );
    painter.text(
        egui::pos2(preset_rect.left() + 12.0, preset_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "←",
        egui::FontId::proportional(12.0),
        INK_SECONDARY,
    );
    painter.text(
        preset_rect.center(),
        egui::Align2::CENTER_CENTER,
        "default (clean) ▾",
        egui::FontId::proportional(11.5),
        INK_PRIMARY,
    );
    painter.text(
        egui::pos2(preset_rect.right() - 12.0, preset_rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "→",
        egui::FontId::proportional(12.0),
        INK_SECONDARY,
    );

    let meter_width = 82.0;
    let meter_height = 6.0;
    let meter_rect = egui::Rect::from_min_size(
        egui::pos2(
            header_rect.right() - meter_width,
            header_rect.center().y - meter_height * 0.5,
        ),
        egui::vec2(meter_width, meter_height),
    );
    painter.text(
        egui::pos2(meter_rect.left() - 8.0, header_rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "out",
        egui::FontId::proportional(10.5),
        INK_SECONDARY,
    );
    painter.rect_filled(meter_rect, egui::CornerRadius::same(3), TRACK_BG);

    let fill_frac = if out_meter <= METER_SILENCE_THRESHOLD {
        0.0
    } else {
        ((20.0 * out_meter.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
    };
    if fill_frac > 0.0 {
        let fill_color = if out_meter > 1.0 { PEACH_CLIP } else { MINT_OK };
        let fill_rect = egui::Rect::from_min_size(
            meter_rect.min,
            egui::vec2(meter_rect.width() * fill_frac, meter_rect.height()),
        );
        painter.rect_filled(fill_rect, egui::CornerRadius::same(3), fill_color);
    }
}

fn draw_hero(
    ui: &mut egui::Ui,
    params: &SummertimeHostParams,
    knobs: &mut [ModuleKnobPair; 6],
    noise_meter: f32,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> (bool, bool) {
    let mut interacting = false;
    let mut animating = false;

    let [warmth_k, dust_k, air_k, wobble_k, noise_k, bloom_k] = knobs;

    ui.columns(6, |cols| {
        let r0 = draw_module_column(
            &mut cols[0],
            "warmth",
            &params.warmth,
            &params.warmth_mode,
            &[
                (HostWarmthMode::Tape, "tape"),
                (HostWarmthMode::Tube, "tube"),
                (HostWarmthMode::Crunch, "crunch"),
            ],
            &params.warmth_mix,
            warmth_k,
            None,
            setter,
            dt,
        );
        let r1 = draw_module_column(
            &mut cols[1],
            "dust",
            &params.dust,
            &params.dust_mode,
            &[
                (HostDustMode::Mpc, "mpc"),
                (HostDustMode::Vinyl, "vinyl"),
                (HostDustMode::Lofi, "lofi"),
            ],
            &params.dust_mix,
            dust_k,
            None,
            setter,
            dt,
        );
        let r2 = draw_module_column(
            &mut cols[2],
            "air",
            &params.air,
            &params.air_mode,
            &[
                (HostAirMode::Fresh, "fresh"),
                (HostAirMode::Silk, "silk"),
                (HostAirMode::Muff, "muff"),
            ],
            &params.air_mix,
            air_k,
            None,
            setter,
            dt,
        );
        let r3 = draw_module_column(
            &mut cols[3],
            "wobble",
            &params.wobble,
            &params.wobble_mode,
            &[
                (HostWobbleMode::Wow, "wow"),
                (HostWobbleMode::Tape, "tape"),
                (HostWobbleMode::Warped, "warped"),
            ],
            &params.wobble_mix,
            wobble_k,
            None,
            setter,
            dt,
        );
        let r4 = draw_module_column(
            &mut cols[4],
            "noise",
            &params.noise,
            &params.noise_mode,
            &[
                (HostNoiseMode::Tape, "tape"),
                (HostNoiseMode::Vinyl, "vinyl"),
                (HostNoiseMode::Pink, "pink"),
                (HostNoiseMode::Muff, "muff"),
            ],
            &params.noise_mix,
            noise_k,
            Some(noise_meter),
            setter,
            dt,
        );
        let r5 = draw_module_column(
            &mut cols[5],
            "bloom",
            &params.bloom,
            &params.bloom_mode,
            &[
                (HostBloomMode::Room, "room"),
                (HostBloomMode::Hall, "hall"),
                (HostBloomMode::Smile, "smile"),
                (HostBloomMode::Shimmer, "shimmer"),
            ],
            &params.bloom_mix,
            bloom_k,
            None,
            setter,
            dt,
        );

        for out in [r0, r1, r2, r3, r4, r5] {
            interacting |= out.interacting;
            animating |= out.animating;
        }
    });

    (interacting, animating)
}

#[allow(clippy::too_many_arguments)]
fn draw_module_column<M>(
    ui: &mut egui::Ui,
    title: &str,
    macro_param: &FloatParam,
    mode_param: &EnumParam<M>,
    modes: &[(M, &str)],
    mix_param: &FloatParam,
    knobs: &mut ModuleKnobPair,
    noise_env: Option<f32>,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> KnobOutput
where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    let mut interacting = false;
    let mut animating = false;
    let col_id = ui.make_persistent_id(title);

    ui.vertical_centered(|ui| {
        let (title_rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 18.0), egui::Sense::hover());
        ui.painter().text(
            title_rect.center(),
            egui::Align2::CENTER_CENTER,
            title,
            egui::FontId::proportional(13.0),
            INK_PRIMARY,
        );

        if let Some(env) = noise_env {
            let dot_center = egui::pos2(title_rect.center().x + 25.0, title_rect.center().y);
            draw_noise_breathing_dot(ui.painter(), dot_center, env);
        }

        ui.add_space(10.0);
        let macro_out = draw_knob(
            ui,
            col_id.with("macro"),
            macro_param,
            setter,
            &mut knobs.macro_knob,
            MACRO_KNOB_DIAMETER,
            dt,
        );
        interacting |= macro_out.interacting;
        animating |= macro_out.animating;

        ui.add_space(10.0);
        draw_mode_pill(ui, mode_param, modes, setter);

        ui.add_space(10.0);
        let mix_out = draw_knob(
            ui,
            col_id.with("mix"),
            mix_param,
            setter,
            &mut knobs.mix_knob,
            MIX_KNOB_DIAMETER,
            dt,
        );
        interacting |= mix_out.interacting;
        animating |= mix_out.animating;

        ui.add_space(3.0);
        ui.label(egui::RichText::new("mix").size(10.5).color(INK_SECONDARY));
    });

    KnobOutput {
        animating,
        interacting,
    }
}

fn draw_noise_breathing_dot(painter: &egui::Painter, center: egui::Pos2, noise_env: f32) {
    if noise_env > METER_SILENCE_THRESHOLD {
        let level = ((20.0 * noise_env.log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        let halo_radius = 3.2 + level * 2.2;
        painter.circle_filled(center, halo_radius, MINT_OK.gamma_multiply(0.35 * level));
        painter.circle_filled(center, 3.0, MINT_OK.gamma_multiply(0.45 + 0.55 * level));
    } else {
        painter.circle_filled(center, 2.5, TRACK_BG);
    }
}

fn draw_mode_pill<M>(
    ui: &mut egui::Ui,
    mode_param: &EnumParam<M>,
    modes: &[(M, &str)],
    setter: &ParamSetter<'_>,
) where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    let active = mode_param.value();
    let current_idx = modes
        .iter()
        .position(|(variant, _)| *variant == active)
        .unwrap_or(0);
    let active_label = modes[current_idx].1;

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(72.0, 20.0), egui::Sense::click());
    let fill = if resp.hovered() { TRACK_BG } else { BG_PAPER };
    let border_color = if resp.hovered() {
        INK_PRIMARY
    } else {
        INK_SECONDARY.gamma_multiply(0.6)
    };

    let painter = ui.painter();
    painter.rect_filled(rect, egui::CornerRadius::same(10), fill);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(10),
        egui::Stroke::new(1.0, border_color),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        active_label,
        egui::FontId::proportional(11.0),
        INK_PRIMARY,
    );

    if !modes.is_empty() {
        let next_idx = if resp.clicked() {
            Some((current_idx + 1) % modes.len())
        } else if resp.secondary_clicked() {
            Some((current_idx + modes.len() - 1) % modes.len())
        } else {
            None
        };

        if let Some(idx) = next_idx {
            let next_variant = modes[idx].0;
            if next_variant != active {
                setter.begin_set_parameter(mode_param);
                setter.set_parameter(mode_param, next_variant);
                setter.end_set_parameter(mode_param);
            }
        }
    }
}

fn draw_footer(
    ui: &mut egui::Ui,
    out_param: &FloatParam,
    out_knob: &mut KnobState,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> KnobOutput {
    let mut out_result = KnobOutput {
        animating: false,
        interacting: false,
    };

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("out").size(12.0).color(INK_PRIMARY));
        ui.add_space(6.0);

        out_result = draw_knob(
            ui,
            ui.make_persistent_id("out_gain"),
            out_param,
            setter,
            out_knob,
            OUT_KNOB_DIAMETER,
            dt,
        );

        ui.add_space(6.0);
        let readout = out_param.to_string().to_lowercase();
        ui.label(egui::RichText::new(readout).size(11.5).color(INK_SECONDARY));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("drag · shift fine · dbl-click reset")
                    .size(10.5)
                    .color(INK_SECONDARY),
            );
        });
    });

    out_result
}
