use std::borrow::Cow;
use std::sync::Arc;

use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::NiceEguiApp;
use summertime_dsp::{
    AirMode, BloomMode, DustMode, NoiseMode, Preset, PresetCategory, SummertimeParams, WarmthMode,
    WobbleMode, PRESETS,
};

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
const PRESET_MATCH_TOLERANCE: f32 = 1e-3;
const PRESET_PILL_WIDTH: f32 = 224.0;
const PRESET_PILL_HEIGHT: f32 = 24.0;
const PRESET_DROPDOWN_WIDTH: f32 = 224.0;
const PRESET_CATEGORY_ORDER: [PresetCategory; 5] = [
    PresetCategory::Init,
    PresetCategory::DrumBus,
    PresetCategory::Melodic,
    PresetCategory::Bass,
    PresetCategory::Master,
];

/// Custom `680x360` minimalist lo-fi editor rendered with `egui::Painter`.
pub struct SummertimeEditor {
    params: Arc<SummertimeHostParams>,
    telemetry: Arc<UiTelemetry>,
    open_state: Option<OpenEditorState>,
    modules: [ModuleUiState; 6],
    out_knob: KnobState,
    out_meter: f32,
    noise_meter: f32,
    last_preset_idx: Option<usize>,
    preset_dropdown_open: bool,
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
        let last_preset_idx = find_matching_preset(&params.to_dsp_params());

        Self {
            params,
            telemetry,
            open_state: None,
            modules,
            out_knob,
            out_meter: 0.0,
            noise_meter: 0.0,
            last_preset_idx,
            preset_dropdown_open: false,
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
        self.preset_dropdown_open = false;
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

        let was_dropdown_open = self.preset_dropdown_open;
        if self.preset_dropdown_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.preset_dropdown_open = false;
        }

        let mut interacting = false;
        let mut animating = false;
        let mut any_module_active = false;
        let mut preset_applied = false;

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

                let preset_display =
                    resolve_preset_display(&self.params.to_dsp_params(), &mut self.last_preset_idx);
                let (preset_rect, header_action) = draw_header(
                    ui,
                    self.out_meter,
                    preset_display.label.as_ref(),
                    self.preset_dropdown_open,
                );

                let mut toggled_dropdown = false;
                match header_action {
                    HeaderAction::None => {}
                    HeaderAction::PrevPreset => {
                        let target_idx = next_preset_index(self.last_preset_idx, -1);
                        apply_preset(&self.params, &setter, &PRESETS[target_idx]);
                        self.last_preset_idx = Some(target_idx);
                        self.preset_dropdown_open = false;
                        preset_applied = true;
                    }
                    HeaderAction::NextPreset => {
                        let target_idx = next_preset_index(self.last_preset_idx, 1);
                        apply_preset(&self.params, &setter, &PRESETS[target_idx]);
                        self.last_preset_idx = Some(target_idx);
                        self.preset_dropdown_open = false;
                        preset_applied = true;
                    }
                    HeaderAction::ToggleDropdown => {
                        self.preset_dropdown_open = !self.preset_dropdown_open;
                        toggled_dropdown = true;
                    }
                }

                if self.preset_dropdown_open {
                    let (dropdown_rect, selected_idx) = draw_preset_dropdown(
                        ui,
                        preset_rect,
                        preset_display.exact_match,
                        self.last_preset_idx,
                    );
                    if let Some(idx) = selected_idx {
                        apply_preset(&self.params, &setter, &PRESETS[idx]);
                        self.last_preset_idx = Some(idx);
                        self.preset_dropdown_open = false;
                        preset_applied = true;
                    } else if was_dropdown_open && !toggled_dropdown {
                        let clicked_outside = ui.input(|i| {
                            i.pointer.any_pressed()
                                && i.pointer.interact_pos().is_some_and(|pos| {
                                    !preset_rect.contains(pos) && !dropdown_rect.contains(pos)
                                })
                        });
                        if clicked_outside {
                            self.preset_dropdown_open = false;
                        }
                    }
                }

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

        if interacting
            || animating
            || signal_active
            || any_module_active
            || self.preset_dropdown_open
            || preset_applied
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
    let color = TRACK_BG.gamma_multiply(0.85);
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        egui::Stroke::new(1.0, color),
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeaderAction {
    None,
    PrevPreset,
    NextPreset,
    ToggleDropdown,
}

fn draw_header(
    ui: &mut egui::Ui,
    out_meter: f32,
    preset_label: &str,
    dropdown_open: bool,
) -> (egui::Rect, HeaderAction) {
    let (header_rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::hover());

    let preset_rect = egui::Rect::from_center_size(
        header_rect.center(),
        egui::vec2(PRESET_PILL_WIDTH, PRESET_PILL_HEIGHT),
    );
    let arrow_zone_w = 26.0;
    let left_rect = egui::Rect::from_min_max(
        preset_rect.min,
        egui::pos2(preset_rect.left() + arrow_zone_w, preset_rect.bottom()),
    );
    let right_rect = egui::Rect::from_min_max(
        egui::pos2(preset_rect.right() - arrow_zone_w, preset_rect.top()),
        preset_rect.max,
    );
    let center_rect = egui::Rect::from_min_max(
        egui::pos2(left_rect.right(), preset_rect.top()),
        egui::pos2(right_rect.left(), preset_rect.bottom()),
    );

    let left_resp = ui.interact(
        left_rect,
        ui.make_persistent_id("preset_prev_btn"),
        egui::Sense::click(),
    );
    let center_resp = ui.interact(
        center_rect,
        ui.make_persistent_id("preset_dropdown_btn"),
        egui::Sense::click(),
    );
    let right_resp = ui.interact(
        right_rect,
        ui.make_persistent_id("preset_next_btn"),
        egui::Sense::click(),
    );

    let action = if left_resp.clicked() {
        HeaderAction::PrevPreset
    } else if right_resp.clicked() {
        HeaderAction::NextPreset
    } else if center_resp.clicked() {
        HeaderAction::ToggleDropdown
    } else {
        HeaderAction::None
    };

    let painter = ui.painter();

    painter.text(
        egui::pos2(header_rect.left(), header_rect.center().y),
        egui::Align2::LEFT_CENTER,
        "summertime",
        egui::FontId::proportional(16.5),
        INK_PRIMARY,
    );

    let pill_border = if dropdown_open || center_resp.hovered() {
        INK_SECONDARY.gamma_multiply(0.55)
    } else {
        TRACK_BG
    };
    painter.rect_filled(preset_rect, egui::CornerRadius::same(12), BG_CARD);
    painter.rect_stroke(
        preset_rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(1.0, pill_border),
        egui::StrokeKind::Inside,
    );

    if left_resp.hovered() {
        painter.circle_filled(
            left_rect.center() + egui::vec2(1.0, 0.0),
            8.5,
            TRACK_BG.gamma_multiply(0.7),
        );
    }
    if right_resp.hovered() {
        painter.circle_filled(
            right_rect.center() - egui::vec2(1.0, 0.0),
            8.5,
            TRACK_BG.gamma_multiply(0.7),
        );
    }
    if center_resp.hovered() || dropdown_open {
        painter.rect_filled(
            center_rect.shrink2(egui::vec2(1.0, 3.0)),
            egui::CornerRadius::same(6),
            TRACK_BG.gamma_multiply(0.35),
        );
    }

    let divider_color = TRACK_BG.gamma_multiply(0.8);
    painter.line_segment(
        [
            egui::pos2(left_rect.right(), preset_rect.top() + 5.0),
            egui::pos2(left_rect.right(), preset_rect.bottom() - 5.0),
        ],
        egui::Stroke::new(1.0, divider_color),
    );
    painter.line_segment(
        [
            egui::pos2(right_rect.left(), preset_rect.top() + 5.0),
            egui::pos2(right_rect.left(), preset_rect.bottom() - 5.0),
        ],
        egui::Stroke::new(1.0, divider_color),
    );

    let left_stroke = egui::Stroke::new(
        1.3,
        if left_resp.hovered() {
            INK_PRIMARY
        } else {
            INK_SECONDARY
        },
    );
    let right_stroke = egui::Stroke::new(
        1.3,
        if right_resp.hovered() {
            INK_PRIMARY
        } else {
            INK_SECONDARY
        },
    );
    let chevron_stroke = egui::Stroke::new(
        1.3,
        if dropdown_open || center_resp.hovered() {
            INK_PRIMARY
        } else {
            INK_SECONDARY
        },
    );

    let left_arrow_center = egui::pos2(preset_rect.left() + 14.0, preset_rect.center().y);
    draw_vector_arrow(painter, left_arrow_center, -1.0, left_stroke);

    let chevron_center = egui::pos2(right_rect.left() - 10.0, preset_rect.center().y + 0.5);
    draw_vector_chevron_down(painter, chevron_center, chevron_stroke);

    let text_center_x = (left_rect.right() + chevron_center.x - 6.0) * 0.5;
    painter.text(
        egui::pos2(text_center_x, preset_rect.center().y),
        egui::Align2::CENTER_CENTER,
        preset_label,
        egui::FontId::proportional(11.5),
        INK_PRIMARY,
    );

    let right_arrow_center = egui::pos2(preset_rect.right() - 14.0, preset_rect.center().y);
    draw_vector_arrow(painter, right_arrow_center, 1.0, right_stroke);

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

    (preset_rect, action)
}

fn draw_preset_dropdown(
    ui: &mut egui::Ui,
    preset_rect: egui::Rect,
    exact_match: Option<usize>,
    last_preset_idx: Option<usize>,
) -> (egui::Rect, Option<usize>) {
    let dropdown_pos = egui::pos2(
        preset_rect.center().x - PRESET_DROPDOWN_WIDTH * 0.5,
        preset_rect.bottom() + 4.0,
    );
    let dropdown_frame = egui::Frame::NONE
        .fill(BG_PAPER)
        .stroke(egui::Stroke::new(1.0, TRACK_BG))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .shadow(egui::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: egui::Color32::from_rgba_unmultiplied(
                INK_PRIMARY.r(),
                INK_PRIMARY.g(),
                INK_PRIMARY.b(),
                20,
            ),
        });

    let area_resp = egui::Area::new(ui.make_persistent_id("preset_dropdown_area"))
        .order(egui::Order::Foreground)
        .fixed_pos(dropdown_pos)
        .movable(false)
        .constrain_to(ui.ctx().content_rect().shrink(4.0))
        .show(ui.ctx(), |ui| {
            dropdown_frame
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let row_width = PRESET_DROPDOWN_WIDTH - 16.0;
                    let mut clicked_idx: Option<usize> = None;

                    for (cat_idx, &category) in PRESET_CATEGORY_ORDER.iter().enumerate() {
                        if cat_idx > 0 {
                            ui.add_space(2.0);
                        }
                        let (cat_rect, _) = ui
                            .allocate_exact_size(egui::vec2(row_width, 13.0), egui::Sense::hover());
                        ui.painter().text(
                            egui::pos2(cat_rect.left() + 6.0, cat_rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            category.label(),
                            egui::FontId::proportional(9.5),
                            INK_SECONDARY.gamma_multiply(0.8),
                        );

                        for (idx, preset) in PRESETS
                            .iter()
                            .enumerate()
                            .filter(|(_, preset)| preset.category == category)
                        {
                            let (row_rect, resp) = ui.allocate_exact_size(
                                egui::vec2(row_width, 18.0),
                                egui::Sense::click(),
                            );
                            let is_exact = exact_match == Some(idx);
                            let is_last = last_preset_idx == Some(idx);

                            if resp.hovered() {
                                ui.painter().rect_filled(
                                    row_rect,
                                    egui::CornerRadius::same(4),
                                    BG_CARD,
                                );
                            } else if is_last {
                                ui.painter().rect_filled(
                                    row_rect,
                                    egui::CornerRadius::same(4),
                                    BG_CARD.gamma_multiply(0.65),
                                );
                            }

                            ui.painter().text(
                                egui::pos2(row_rect.left() + 8.0, row_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                preset.name,
                                egui::FontId::proportional(11.5),
                                INK_PRIMARY,
                            );

                            let dot_center =
                                egui::pos2(row_rect.right() - 10.0, row_rect.center().y);
                            if is_exact {
                                ui.painter().circle_filled(dot_center, 2.5, MINT_OK);
                            } else if is_last {
                                ui.painter().circle_stroke(
                                    dot_center,
                                    2.5,
                                    egui::Stroke::new(1.1, INK_SECONDARY),
                                );
                            }

                            if resp.clicked() {
                                clicked_idx = Some(idx);
                            }
                        }
                    }

                    clicked_idx
                })
                .inner
        });

    (area_resp.response.rect, area_resp.inner)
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

struct PresetDisplay {
    exact_match: Option<usize>,
    label: Cow<'static, str>,
}

fn params_match_preset(current: &SummertimeParams, target: &SummertimeParams) -> bool {
    let floats_close = |a: f32, b: f32| (a - b).abs() <= PRESET_MATCH_TOLERANCE;
    floats_close(current.warmth, target.warmth)
        && current.warmth_mode == target.warmth_mode
        && floats_close(current.warmth_mix, target.warmth_mix)
        && floats_close(current.dust, target.dust)
        && current.dust_mode == target.dust_mode
        && floats_close(current.dust_mix, target.dust_mix)
        && floats_close(current.air, target.air)
        && current.air_mode == target.air_mode
        && floats_close(current.air_mix, target.air_mix)
        && floats_close(current.wobble, target.wobble)
        && current.wobble_mode == target.wobble_mode
        && floats_close(current.wobble_mix, target.wobble_mix)
        && floats_close(current.noise, target.noise)
        && current.noise_mode == target.noise_mode
        && floats_close(current.noise_mix, target.noise_mix)
        && floats_close(current.bloom, target.bloom)
        && current.bloom_mode == target.bloom_mode
        && floats_close(current.bloom_mix, target.bloom_mix)
        && floats_close(current.out_gain_db, target.out_gain_db)
}

fn find_matching_preset(current: &SummertimeParams) -> Option<usize> {
    PRESETS
        .iter()
        .position(|preset| params_match_preset(current, &preset.params))
}

fn resolve_preset_display(
    current: &SummertimeParams,
    last_preset_idx: &mut Option<usize>,
) -> PresetDisplay {
    if let Some(idx) = find_matching_preset(current) {
        *last_preset_idx = Some(idx);
        PresetDisplay {
            exact_match: Some(idx),
            label: Cow::Borrowed(PRESETS[idx].name),
        }
    } else if let Some(idx) = last_preset_idx.filter(|&i| i < PRESETS.len()) {
        PresetDisplay {
            exact_match: None,
            label: Cow::Owned(format!("{}*", PRESETS[idx].name)),
        }
    } else {
        PresetDisplay {
            exact_match: None,
            label: Cow::Borrowed("custom"),
        }
    }
}

fn next_preset_index(current_idx: Option<usize>, delta: isize) -> usize {
    let len = PRESETS.len();
    match current_idx {
        Some(idx) if idx < len => (idx as isize + delta).rem_euclid(len as isize) as usize,
        _ if delta >= 0 => 0,
        _ => len - 1,
    }
}

fn apply_preset(params: &SummertimeHostParams, setter: &ParamSetter<'_>, preset: &Preset) {
    let target = &preset.params;
    set_float_if_changed(setter, &params.warmth, target.warmth);
    set_enum_if_changed(
        setter,
        &params.warmth_mode,
        host_warmth_mode(target.warmth_mode),
    );
    set_float_if_changed(setter, &params.warmth_mix, target.warmth_mix);

    set_float_if_changed(setter, &params.dust, target.dust);
    set_enum_if_changed(setter, &params.dust_mode, host_dust_mode(target.dust_mode));
    set_float_if_changed(setter, &params.dust_mix, target.dust_mix);

    set_float_if_changed(setter, &params.air, target.air);
    set_enum_if_changed(setter, &params.air_mode, host_air_mode(target.air_mode));
    set_float_if_changed(setter, &params.air_mix, target.air_mix);

    set_float_if_changed(setter, &params.wobble, target.wobble);
    set_enum_if_changed(
        setter,
        &params.wobble_mode,
        host_wobble_mode(target.wobble_mode),
    );
    set_float_if_changed(setter, &params.wobble_mix, target.wobble_mix);

    set_float_if_changed(setter, &params.noise, target.noise);
    set_enum_if_changed(
        setter,
        &params.noise_mode,
        host_noise_mode(target.noise_mode),
    );
    set_float_if_changed(setter, &params.noise_mix, target.noise_mix);

    set_float_if_changed(setter, &params.bloom, target.bloom);
    set_enum_if_changed(
        setter,
        &params.bloom_mode,
        host_bloom_mode(target.bloom_mode),
    );
    set_float_if_changed(setter, &params.bloom_mix, target.bloom_mix);

    set_float_if_changed(setter, &params.out_gain, target.out_gain_db);
}

fn set_float_if_changed(setter: &ParamSetter<'_>, param: &FloatParam, target_plain: f32) {
    let target_norm = param.preview_normalized(target_plain);
    if (param.unmodulated_normalized_value() - target_norm).abs() > 1e-5 {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, target_norm);
        setter.end_set_parameter(param);
    }
}

fn set_enum_if_changed<M>(setter: &ParamSetter<'_>, param: &EnumParam<M>, target: M)
where
    M: Enum + Copy + PartialEq + Send + Sync + 'static,
{
    if param.unmodulated_plain_value() != target {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, target);
        setter.end_set_parameter(param);
    }
}

const fn host_warmth_mode(mode: WarmthMode) -> HostWarmthMode {
    match mode {
        WarmthMode::Tape => HostWarmthMode::Tape,
        WarmthMode::Tube => HostWarmthMode::Tube,
        WarmthMode::Crunch => HostWarmthMode::Crunch,
    }
}

const fn host_dust_mode(mode: DustMode) -> HostDustMode {
    match mode {
        DustMode::Mpc => HostDustMode::Mpc,
        DustMode::Vinyl => HostDustMode::Vinyl,
        DustMode::Lofi => HostDustMode::Lofi,
    }
}

const fn host_air_mode(mode: AirMode) -> HostAirMode {
    match mode {
        AirMode::Fresh => HostAirMode::Fresh,
        AirMode::Silk => HostAirMode::Silk,
        AirMode::Muff => HostAirMode::Muff,
    }
}

const fn host_wobble_mode(mode: WobbleMode) -> HostWobbleMode {
    match mode {
        WobbleMode::Wow => HostWobbleMode::Wow,
        WobbleMode::Tape => HostWobbleMode::Tape,
        WobbleMode::Warped => HostWobbleMode::Warped,
    }
}

const fn host_noise_mode(mode: NoiseMode) -> HostNoiseMode {
    match mode {
        NoiseMode::Tape => HostNoiseMode::Tape,
        NoiseMode::Vinyl => HostNoiseMode::Vinyl,
        NoiseMode::Pink => HostNoiseMode::Pink,
        NoiseMode::Muff => HostNoiseMode::Muff,
    }
}

const fn host_bloom_mode(mode: BloomMode) -> HostBloomMode {
    match mode {
        BloomMode::Room => HostBloomMode::Room,
        BloomMode::Hall => HostBloomMode::Hall,
        BloomMode::Smile => HostBloomMode::Smile,
        BloomMode::Shimmer => HostBloomMode::Shimmer,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::sync::Mutex;

    use nice_plug::{
        context::{gui::GuiContextInner, PluginApi},
        params::internals::ParamPtr,
        plugin::PluginState,
    };

    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    enum ParamEvent {
        Begin(String),
        Set(String, f32),
        End(String),
    }

    struct MockGuiContext {
        ptr_to_id: HashMap<ParamPtr, String>,
        events: Mutex<Vec<ParamEvent>>,
    }

    impl MockGuiContext {
        fn new(params: &SummertimeHostParams) -> Self {
            let ptr_to_id = params
                .param_map()
                .into_iter()
                .map(|(id, ptr, _)| (ptr, id))
                .collect();
            Self {
                ptr_to_id,
                events: Mutex::new(Vec::new()),
            }
        }

        fn events(&self) -> Vec<ParamEvent> {
            self.events.lock().expect("mock lock").clone()
        }
    }

    impl GuiContextInner for MockGuiContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Standalone
        }

        unsafe fn raw_begin_set_parameter(&self, param: ParamPtr) {
            let id = self.ptr_to_id[&param].clone();
            self.events
                .lock()
                .expect("mock lock")
                .push(ParamEvent::Begin(id));
        }

        unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
            let id = self.ptr_to_id[&param].clone();
            unsafe {
                param._internal_set_normalized_value(normalized);
            }
            self.events
                .lock()
                .expect("mock lock")
                .push(ParamEvent::Set(id, normalized));
        }

        unsafe fn raw_end_set_parameter(&self, param: ParamPtr) {
            let id = self.ptr_to_id[&param].clone();
            self.events
                .lock()
                .expect("mock lock")
                .push(ParamEvent::End(id));
        }

        fn get_state(&self) -> PluginState {
            PluginState {
                version: String::new(),
                params: BTreeMap::new(),
                fields: BTreeMap::new(),
            }
        }

        fn set_state(&self, _state: PluginState) {}

        fn request_restart(&self) {}
    }

    #[test]
    fn preset_matching_ignores_bypass_and_respects_tolerance() {
        for (expected_idx, preset) in PRESETS.iter().enumerate() {
            let mut snapshot = preset.apply(true);
            assert_eq!(find_matching_preset(&snapshot), Some(expected_idx));

            snapshot.warmth = (snapshot.warmth + 0.0005).min(1.0);
            assert_eq!(find_matching_preset(&snapshot), Some(expected_idx));

            snapshot.warmth = if preset.params.warmth > 0.5 {
                preset.params.warmth - 0.002
            } else {
                preset.params.warmth + 0.002
            };
            assert_eq!(find_matching_preset(&snapshot), None);
        }
    }

    #[test]
    fn preset_display_tracks_exact_asterisk_and_custom_fallback() {
        let mut last = None;
        let arbitrary = SummertimeParams {
            warmth: 0.77,
            dust: 0.33,
            ..SummertimeParams::default()
        };
        let custom = resolve_preset_display(&arbitrary, &mut last);
        assert_eq!(custom.exact_match, None);
        assert_eq!(custom.label.as_ref(), "custom");
        assert_eq!(last, None);

        let dusty = PRESETS[1].params;
        let matched = resolve_preset_display(&dusty, &mut last);
        assert_eq!(matched.exact_match, Some(1));
        assert_eq!(matched.label.as_ref(), "dusty break");
        assert_eq!(last, Some(1));

        let mut tweaked = dusty;
        tweaked.bloom = 0.9;
        let dirty = resolve_preset_display(&tweaked, &mut last);
        assert_eq!(dirty.exact_match, None);
        assert_eq!(dirty.label.as_ref(), "dusty break*");
        assert_eq!(last, Some(1));

        let restored = resolve_preset_display(&dusty, &mut last);
        assert_eq!(restored.exact_match, Some(1));
        assert_eq!(restored.label.as_ref(), "dusty break");
    }

    #[test]
    fn preset_index_cycling_wraps_across_all_boundaries() {
        let last = PRESETS.len() - 1;
        assert_eq!(next_preset_index(Some(0), -1), last);
        assert_eq!(next_preset_index(Some(last), 1), 0);
        assert_eq!(next_preset_index(Some(3), 1), 4);
        assert_eq!(next_preset_index(Some(3), -1), 2);
        assert_eq!(next_preset_index(None, 1), 0);
        assert_eq!(next_preset_index(None, -1), last);
    }

    #[test]
    fn apply_preset_updates_only_changed_params_atomically_without_bypass() {
        let params = Arc::new(SummertimeHostParams::default());
        let bypass_ptr = params
            .param_map()
            .into_iter()
            .find(|(id, _, _)| id == "bypass")
            .map(|(_, ptr, _)| ptr)
            .expect("bypass param");
        // SAFETY: `params` outlives `bypass_ptr` within this test.
        unsafe {
            bypass_ptr._internal_set_normalized_value(1.0);
        }

        let mock = Arc::new(MockGuiContext::new(&params));
        let gui_ctx = GuiContext::new(mock.clone());
        let setter = gui_ctx.param_setter();

        // Apply `dusty break` over `default (clean)`: bypass must stay true and untouched.
        apply_preset(&params, &setter, &PRESETS[1]);
        assert!(params.bypass.value());
        assert_eq!(find_matching_preset(&params.to_dsp_params()), Some(1));

        let events = mock.events();
        assert!(!events.is_empty());
        assert_eq!(events.len() % 3, 0);

        let mut touched_ids = Vec::new();
        for chunk in events.chunks_exact(3) {
            match (&chunk[0], &chunk[1], &chunk[2]) {
                (ParamEvent::Begin(b), ParamEvent::Set(s, _), ParamEvent::End(e)) => {
                    assert_eq!(b, s);
                    assert_eq!(s, e);
                    assert_ne!(b, "bypass");
                    touched_ids.push(b.clone());
                }
                _ => panic!("expected atomic begin -> set -> end sequence"),
            }
        }
        // `dust_mode` (`Mpc`), `wobble_mode` (`Tape`), `wobble_mix` (`1.0`), `bloom_mode` (`Room`), `out_gain` (`0.0`)
        // already match `default (clean)`, so they must not be emitted.
        assert!(!touched_ids.contains(&String::from("dust_mode")));
        assert!(!touched_ids.contains(&String::from("wobble_mode")));
        assert!(!touched_ids.contains(&String::from("wobble_mix")));
        assert!(!touched_ids.contains(&String::from("bloom_mode")));
        assert!(!touched_ids.contains(&String::from("out_gain")));
        assert!(touched_ids.contains(&String::from("warmth")));
        assert!(touched_ids.contains(&String::from("warmth_mode")));

        // Re-applying the already active preset must emit zero parameter events.
        mock.events.lock().expect("mock lock").clear();
        apply_preset(&params, &setter, &PRESETS[1]);
        assert!(mock.events().is_empty());
    }
}
