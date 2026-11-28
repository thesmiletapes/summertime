use std::sync::Arc;

use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::NiceEguiApp;

use crate::params::{
    HostAirMode, HostBloomMode, HostDustMode, HostNoiseMode, HostWarmthMode, HostWobbleMode,
    SummertimeHostParams,
};
use crate::telemetry::UiTelemetry;
use crate::ui_anim::{
    paint_module_title, update_and_paint_module_anim, ModuleAnimState, ModuleKind,
};
use crate::ui_knob::{draw_knob, KnobOutput, KnobState};
use crate::ui_theme::{
    ensure_paper_texture, install_theme, paint_paper_background, ACCENT_AIR, ACCENT_BLOOM,
    ACCENT_DUST, ACCENT_NOISE, ACCENT_WARMTH, ACCENT_WOBBLE, BG_CARD, BG_PAPER, BG_PAPER_RGBA,
    INK_PRIMARY, INK_SECONDARY, MINT_OK, PEACH_CLIP, TRACK_BG,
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
    modules: [ModuleUiState; 6],
    out_knob: KnobState,
    out_meter: f32,
    noise_meter: f32,
}

struct OpenEditorState {
    _egui_ctx: egui::Context,
    gui_ctx: GuiContext,
    paper_texture: Option<egui::TextureHandle>,
}

struct ModuleUiState {
    macro_knob: KnobState,
    mix_knob: KnobState,
    anim_state: ModuleAnimState,
}

impl ModuleUiState {
    fn from_params(macro_param: &FloatParam, mix_param: &FloatParam) -> Self {
        Self {
            macro_knob: KnobState::new(macro_param.modulated_normalized_value()),
            mix_knob: KnobState::new(mix_param.modulated_normalized_value()),
            anim_state: ModuleAnimState::default(),
        }
    }
}

impl SummertimeEditor {
    /// Creates a persistent editor state wrapper around shared parameters and telemetry.
    pub fn new(params: Arc<SummertimeHostParams>, telemetry: Arc<UiTelemetry>) -> Self {
        let modules = [
            ModuleUiState::from_params(&params.warmth, &params.warmth_mix),
            ModuleUiState::from_params(&params.dust, &params.dust_mix),
            ModuleUiState::from_params(&params.air, &params.air_mix),
            ModuleUiState::from_params(&params.wobble, &params.wobble_mix),
            ModuleUiState::from_params(&params.noise, &params.noise_mix),
            ModuleUiState::from_params(&params.bloom, &params.bloom_mix),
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
        frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        install_theme(&egui_ctx);
        frame.set_clear_color(BG_PAPER_RGBA);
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

        let signal_active =
            self.out_meter > METER_SILENCE_THRESHOLD || self.noise_meter > METER_SILENCE_THRESHOLD;
        let bypassed = self.params.bypass.value();

        let mut interacting = false;
        let mut animating = false;
        let mut any_module_active = false;

        let panel_frame = egui::Frame::NONE.fill(BG_PAPER).inner_margin(egui::Margin {
            left: 16,
            right: 16,
            top: 10,
            bottom: 0,
        });

        egui::CentralPanel::default()
            .frame(panel_frame)
            .show(ui, |ui| {
                let bg_rect = ui.ctx().content_rect();
                let texture = ensure_paper_texture(ui.ctx(), &mut state.paper_texture);
                paint_paper_background(ui.painter(), bg_rect, texture);

                ui.visuals_mut().override_text_color = Some(INK_PRIMARY);

                draw_header(ui, self.out_meter);
                ui.add_space(6.0);
                draw_subtle_rule(ui);
                ui.add_space(16.0);

                let (hero_interacting, hero_animating, hero_module_active) = draw_hero(
                    ui,
                    &self.params,
                    &mut self.modules,
                    self.noise_meter,
                    bypassed,
                    &setter,
                    dt,
                );
                interacting |= hero_interacting;
                animating |= hero_animating;
                any_module_active |= hero_module_active;

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(9.0);
                    let out_knob_state =
                        draw_footer(ui, &self.params.out_gain, &mut self.out_knob, &setter, dt);
                    interacting |= out_knob_state.interacting;
                    animating |= out_knob_state.animating;
                    ui.add_space(9.0);
                    draw_subtle_rule(ui);
                });
            });

        if interacting || animating || signal_active || any_module_active {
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
    let color = TRACK_BG.gamma_multiply(0.85);
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1.0, color),
    );
}

fn draw_header(ui: &mut egui::Ui, out_meter: f32) {
    let (header_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());
    let painter = ui.painter();

    painter.text(
        egui::pos2(header_rect.left(), header_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "summertime",
        egui::FontId::proportional(16.5),
        INK_PRIMARY,
    );

    let preset_rect = egui::Rect::from_center_size(header_rect.center(), egui::vec2(214.0, 24.0));
    painter.rect_filled(preset_rect, egui::CornerRadius::same(12), BG_CARD);
    painter.rect_stroke(
        preset_rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, TRACK_BG),
        egui::StrokeKind::Inside,
    );

    let arrow_stroke = egui::Stroke::new(1.3, INK_SECONDARY);
    let left_arrow_center = egui::pos2(preset_rect.left() + 14.0, preset_rect.center().y);
    draw_vector_arrow(painter, left_arrow_center, -1.0, arrow_stroke);

    painter.text(
        egui::pos2(preset_rect.center().x - 6.0, preset_rect.center().y),
        egui::Align2::CENTER_CENTER,
        "default (clean)",
        egui::FontId::proportional(11.5),
        INK_PRIMARY,
    );

    let chevron_center = egui::pos2(preset_rect.right() - 28.0, preset_rect.center().y + 0.5);
    draw_vector_chevron_down(painter, chevron_center, arrow_stroke);

    let right_arrow_center = egui::pos2(preset_rect.right() - 14.0, preset_rect.center().y);
    draw_vector_arrow(painter, right_arrow_center, 1.0, arrow_stroke);

    let meter_width = 84.0;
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

fn draw_vector_arrow(painter: &egui::Painter, center: egui::Pos2, dir: f32, stroke: egui::Stroke) {
    let shaft = 4.0 * dir;
    let head = 2.8 * dir;
    let tip = egui::pos2(center.x + shaft, center.y);
    painter.line_segment([egui::pos2(center.x - shaft, center.y), tip], stroke);
    painter.line_segment([tip, egui::pos2(tip.x - head, center.y - 2.8)], stroke);
    painter.line_segment([tip, egui::pos2(tip.x - head, center.y + 2.8)], stroke);
}

fn draw_vector_chevron_down(painter: &egui::Painter, center: egui::Pos2, stroke: egui::Stroke) {
    let tip = egui::pos2(center.x, center.y + 1.8);
    painter.line_segment([egui::pos2(center.x - 3.2, center.y - 1.4), tip], stroke);
    painter.line_segment([tip, egui::pos2(center.x + 3.2, center.y - 1.4)], stroke);
}

fn draw_hero(
    ui: &mut egui::Ui,
    params: &SummertimeHostParams,
    modules: &mut [ModuleUiState; 6],
    noise_meter: f32,
    bypassed: bool,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> (bool, bool, bool) {
    let mut interacting = false;
    let mut animating = false;
    let mut any_module_active = false;

    let [warmth_s, dust_s, air_s, wobble_s, noise_s, bloom_s] = modules;

    ui.columns(6, |cols| {
        let r0 = draw_module_column(
            &mut cols[0],
            "warmth",
            ModuleKind::Warmth,
            ACCENT_WARMTH,
            &params.warmth,
            &params.warmth_mode,
            &[
                (HostWarmthMode::Tape, "tape"),
                (HostWarmthMode::Tube, "tube"),
                (HostWarmthMode::Crunch, "crunch"),
            ],
            &params.warmth_mix,
            warmth_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r1 = draw_module_column(
            &mut cols[1],
            "dust",
            ModuleKind::Dust,
            ACCENT_DUST,
            &params.dust,
            &params.dust_mode,
            &[
                (HostDustMode::Mpc, "mpc"),
                (HostDustMode::Vinyl, "vinyl"),
                (HostDustMode::Lofi, "lofi"),
            ],
            &params.dust_mix,
            dust_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r2 = draw_module_column(
            &mut cols[2],
            "air",
            ModuleKind::Air,
            ACCENT_AIR,
            &params.air,
            &params.air_mode,
            &[
                (HostAirMode::Fresh, "fresh"),
                (HostAirMode::Silk, "silk"),
                (HostAirMode::Muff, "muff"),
            ],
            &params.air_mix,
            air_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r3 = draw_module_column(
            &mut cols[3],
            "wobble",
            ModuleKind::Wobble,
            ACCENT_WOBBLE,
            &params.wobble,
            &params.wobble_mode,
            &[
                (HostWobbleMode::Wow, "wow"),
                (HostWobbleMode::Tape, "tape"),
                (HostWobbleMode::Warped, "warped"),
            ],
            &params.wobble_mix,
            wobble_s,
            0.0,
            bypassed,
            setter,
            dt,
        );
        let r4 = draw_module_column(
            &mut cols[4],
            "noise",
            ModuleKind::Noise,
            ACCENT_NOISE,
            &params.noise,
            &params.noise_mode,
            &[
                (HostNoiseMode::Tape, "tape"),
                (HostNoiseMode::Vinyl, "vinyl"),
                (HostNoiseMode::Pink, "pink"),
                (HostNoiseMode::Muff, "muff"),
            ],
            &params.noise_mix,
            noise_s,
            noise_meter,
            bypassed,
            setter,
            dt,
        );
        let r5 = draw_module_column(
            &mut cols[5],
            "bloom",
            ModuleKind::Bloom,
            ACCENT_BLOOM,
            &params.bloom,
            &params.bloom_mode,
            &[
                (HostBloomMode::Room, "room"),
                (HostBloomMode::Hall, "hall"),
                (HostBloomMode::Smile, "smile"),
                (HostBloomMode::Shimmer, "shimmer"),
            ],
            &params.bloom_mix,
            bloom_s,
            0.0,
            bypassed,
            setter,
            dt,
        );

        for (out, active) in [r0, r1, r2, r3, r4, r5] {
            interacting |= out.interacting;
            animating |= out.animating;
            any_module_active |= active;
        }
    });

    (interacting, animating, any_module_active)
}

#[allow(clippy::too_many_arguments)]
fn draw_module_column<M>(
    ui: &mut egui::Ui,
    title: &str,
    kind: ModuleKind,
    accent: (egui::Color32, egui::Color32),
    macro_param: &FloatParam,
    mode_param: &EnumParam<M>,
    modes: &[(M, &str)],
    mix_param: &FloatParam,
    state: &mut ModuleUiState,
    audio_env: f32,
    bypassed: bool,
    setter: &ParamSetter<'_>,
    dt: f32,
) -> (KnobOutput, bool)
where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    let mut interacting = false;
    let mut animating = false;
    let col_id = ui.make_persistent_id(title);
    let active_mode = mode_param.value();
    let mode_idx = modes
        .iter()
        .position(|(variant, _)| *variant == active_mode)
        .unwrap_or(0);
    let module_active = !bypassed
        && macro_param.modulated_normalized_value() > METER_SILENCE_THRESHOLD
        && mix_param.modulated_normalized_value() > METER_SILENCE_THRESHOLD;

    ui.vertical_centered(|ui| {
        let (title_rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
        paint_module_title(
            ui,
            title_rect,
            title,
            kind,
            module_active,
            &state.anim_state,
            INK_PRIMARY,
        );

        if kind == ModuleKind::Noise {
            let dot_center = egui::pos2(title_rect.center().x + 25.0, title_rect.center().y);
            draw_noise_breathing_dot(ui.painter(), dot_center, audio_env);
        }

        ui.add_space(14.0);

        let macro_center = egui::pos2(
            ui.max_rect().center().x,
            ui.cursor().top() + MACRO_KNOB_DIAMETER * 0.5,
        );
        update_and_paint_module_anim(
            ui.painter(),
            macro_center,
            MACRO_KNOB_DIAMETER,
            kind,
            state.macro_knob.display_norm,
            mode_idx,
            audio_env,
            dt,
            module_active,
            &mut state.anim_state,
        );

        let macro_out = draw_knob(
            ui,
            col_id.with("macro"),
            macro_param,
            setter,
            &mut state.macro_knob,
            MACRO_KNOB_DIAMETER,
            dt,
            accent.0,
            accent.1,
        );
        interacting |= macro_out.interacting;
        animating |= macro_out.animating;

        ui.add_space(14.0);
        draw_mode_segmented(ui, col_id.with("mode"), mode_param, modes, accent, setter);

        ui.add_space(12.0);
        let mix_out = draw_knob(
            ui,
            col_id.with("mix"),
            mix_param,
            setter,
            &mut state.mix_knob,
            MIX_KNOB_DIAMETER,
            dt,
            accent.0,
            accent.1,
        );
        interacting |= mix_out.interacting;
        animating |= mix_out.animating;

        ui.add_space(3.0);
        ui.add(
            egui::Label::new(egui::RichText::new("mix").size(10.5).color(INK_SECONDARY))
                .selectable(false),
        );
    });

    (
        KnobOutput {
            animating,
            interacting,
        },
        module_active,
    )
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

fn draw_mode_segmented<M>(
    ui: &mut egui::Ui,
    id: egui::Id,
    mode_param: &EnumParam<M>,
    modes: &[(M, &str)],
    accent: (egui::Color32, egui::Color32),
    setter: &ParamSetter<'_>,
) where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    if modes.is_empty() {
        return;
    }

    let active = mode_param.value();
    let current_idx = modes
        .iter()
        .position(|(variant, _)| *variant == active)
        .unwrap_or(0);

    let count = modes.len() as f32;
    let bar_width = 76.0;
    let bar_height = 16.0;
    let (bar_rect, _) =
        ui.allocate_exact_size(egui::vec2(bar_width, bar_height), egui::Sense::hover());

    ui.painter()
        .rect_filled(bar_rect, egui::CornerRadius::same(8), BG_CARD);
    ui.painter().rect_stroke(
        bar_rect,
        egui::CornerRadius::same(8),
        egui::Stroke::new(1.0, TRACK_BG),
        egui::StrokeKind::Inside,
    );

    let pad_x = 5.0;
    let gap = 4.0;
    let inner_w = bar_rect.width() - pad_x * 2.0 - gap * (count - 1.0);
    let seg_w = (inner_w / count).max(8.0);
    let seg_h = 8.0;
    let seg_y = bar_rect.center().y - seg_h * 0.5;

    let mut hovered_idx: Option<usize> = None;
    let mut clicked_idx: Option<usize> = None;

    for (idx, _) in modes.iter().enumerate() {
        let seg_x = bar_rect.left() + pad_x + idx as f32 * (seg_w + gap);
        let seg_rect =
            egui::Rect::from_min_size(egui::pos2(seg_x, seg_y), egui::vec2(seg_w, seg_h));
        let hit_rect = seg_rect.expand2(egui::vec2(2.0, 4.0));
        let resp = ui.interact(hit_rect, id.with(idx), egui::Sense::click());

        if resp.hovered() {
            hovered_idx = Some(idx);
        }
        if resp.clicked() {
            clicked_idx = Some(idx);
        }

        let is_active = idx == current_idx;
        let seg_color = if is_active {
            accent.1
        } else if resp.hovered() {
            accent.0.gamma_multiply(0.65)
        } else {
            TRACK_BG
        };
        ui.painter()
            .rect_filled(seg_rect, egui::CornerRadius::same(4), seg_color);
        if is_active {
            ui.painter().rect_stroke(
                seg_rect,
                egui::CornerRadius::same(4),
                egui::Stroke::new(0.8, INK_SECONDARY.gamma_multiply(0.5)),
                egui::StrokeKind::Inside,
            );
        }
    }

    if let Some(idx) = clicked_idx {
        let next_variant = modes[idx].0;
        if next_variant != active {
            setter.begin_set_parameter(mode_param);
            setter.set_parameter(mode_param, next_variant);
            setter.end_set_parameter(mode_param);
        }
    }

    ui.add_space(3.0);
    let display_idx = hovered_idx.unwrap_or(current_idx);
    let label_color = if hovered_idx.is_some() && hovered_idx != Some(current_idx) {
        INK_SECONDARY
    } else {
        INK_PRIMARY
    };
    let (label_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 14.0), egui::Sense::hover());
    ui.painter().text(
        label_rect.center(),
        egui::Align2::CENTER_CENTER,
        modes[display_idx].1,
        egui::FontId::proportional(11.0),
        label_color,
    );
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

    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), OUT_KNOB_DIAMETER),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(
                egui::Label::new(egui::RichText::new("out").size(12.0).color(INK_PRIMARY))
                    .selectable(false),
            );
            ui.add_space(6.0);

            out_result = draw_knob(
                ui,
                ui.make_persistent_id("out_gain"),
                out_param,
                setter,
                out_knob,
                OUT_KNOB_DIAMETER,
                dt,
                ACCENT_WARMTH.0,
                ACCENT_AIR.1,
            );

            ui.add_space(6.0);
            let readout = out_param.to_string().to_lowercase();
            ui.add(
                egui::Label::new(
                    egui::RichText::new(readout)
                        .family(egui::FontFamily::Monospace)
                        .size(11.5)
                        .color(INK_SECONDARY),
                )
                .selectable(false),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                draw_help_button(ui);
            });
        },
    );

    out_result
}

fn draw_help_button(ui: &mut egui::Ui) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
    let fill = if resp.hovered() { TRACK_BG } else { BG_CARD };
    let border = if resp.hovered() {
        INK_PRIMARY
    } else {
        INK_SECONDARY.gamma_multiply(0.55)
    };

    let painter = ui.painter();
    painter.circle_filled(rect.center(), 9.5, fill);
    painter.circle_stroke(rect.center(), 9.5, egui::Stroke::new(1.0, border));
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "?",
        egui::FontId::proportional(11.0),
        INK_PRIMARY,
    );

    if resp.hovered() {
        let card_pos = egui::pos2(rect.right() - 188.0, rect.top() - 108.0);
        let card_frame = egui::Frame::NONE
            .fill(BG_PAPER)
            .stroke(egui::Stroke::new(1.0, TRACK_BG))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .shadow(egui::Shadow {
                offset: [0, 2],
                blur: 8,
                spread: 0,
                color: egui::Color32::from_black_alpha(18),
            });

        egui::Area::new(ui.make_persistent_id("help_card_area"))
            .order(egui::Order::Tooltip)
            .fixed_pos(card_pos)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                card_frame.show(ui, |ui| {
                    ui.set_min_width(166.0);
                    egui::Grid::new("help_hints_grid")
                        .num_columns(2)
                        .spacing([12.0, 3.0])
                        .show(ui, |ui| {
                            for (gesture, action) in [
                                ("drag", "adjust"),
                                ("shift / ctrl", "fine"),
                                ("double-click", "reset"),
                                ("scroll", "nudge"),
                                ("click dot", "mode"),
                            ] {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(gesture)
                                            .family(egui::FontFamily::Monospace)
                                            .size(10.5)
                                            .color(INK_PRIMARY),
                                    )
                                    .selectable(false),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(action).size(10.5).color(INK_SECONDARY),
                                    )
                                    .selectable(false),
                                );
                                ui.end_row();
                            }
                        });
                });
            });
    }
}
