use std::f32::consts::PI;

use egui::{vec2, Color32, Id, Label, Pos2, RichText, Sense, Stroke, TextWrapMode, Tooltip, Ui};
use nice_plug::prelude::{FloatParam, Param, ParamSetter};

use crate::ui_theme::{BG_PAPER, INK_PRIMARY, INK_SECONDARY, TRACK_BG};

const ARC_START_ANGLE: f32 = 2.0 * PI / 3.0; // 7 o'clock in egui screen coords
const ARC_SWEEP_ANGLE: f32 = 5.0 * PI / 3.0; // 300 deg clockwise to 5 o'clock
const ARC_SEGMENTS: usize = 40;
const SPRING_VALUE_SPEED: f32 = 24.0;
const SPRING_HOVER_SPEED: f32 = 20.0;
const ANIM_EPSILON: f32 = 1e-3;
const DRAG_SENSITIVITY: f32 = 1.0 / 160.0;
const FINE_MULTIPLIER: f32 = 0.25;
const WHEEL_SENSITIVITY: f32 = 1.0 / 2400.0;

/// Persistent visual state for a vector knob (60 fps damped spring targets).
#[derive(Debug, Clone, Copy)]
pub struct KnobState {
    pub display_norm: f32,
    pub hover_t: f32,
}

impl KnobState {
    /// Creates a new knob state initialized at `initial_norm`.
    pub fn new(initial_norm: f32) -> Self {
        Self {
            display_norm: initial_norm.clamp(0.0, 1.0),
            hover_t: 0.0,
        }
    }
}

impl Default for KnobState {
    fn default() -> Self {
        Self::new(0.0)
    }
}

/// Frame output used by the parent editor to drive smart repaint.
#[derive(Debug, Clone, Copy, Default)]
pub struct KnobOutput {
    pub animating: bool,
    pub interacting: bool,
}

/// Draws a minimalist vector knob with unipolar gradient arc, spring animation, and DAW gestures.
#[allow(clippy::too_many_arguments)]
pub fn draw_knob(
    ui: &mut Ui,
    id: Id,
    param: &FloatParam,
    setter: &ParamSetter<'_>,
    state: &mut KnobState,
    diameter: f32,
    dt: f32,
    accent_start: Color32,
    accent_end: Color32,
) -> KnobOutput {
    let (rect, _) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());

    let mut wheel_active = false;

    if response.drag_started() {
        setter.begin_set_parameter(param);
    }

    if response.dragged() {
        let dy = response.drag_delta().y;
        if dy.abs() > f32::EPSILON {
            let fine = ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command);
            let scale = if fine {
                DRAG_SENSITIVITY * FINE_MULTIPLIER
            } else {
                DRAG_SENSITIVITY
            };
            let next = (param.unmodulated_normalized_value() - dy * scale).clamp(0.0, 1.0);
            setter.set_parameter_normalized(param, next);
        }
    }

    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    if response.double_clicked() {
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(param, param.default_normalized_value());
        setter.end_set_parameter(param);
    }

    if response.hovered() {
        let (scroll_y, fine) = ui.input(|i| {
            (
                i.smooth_scroll_delta.y,
                i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command,
            )
        });
        if scroll_y.abs() > f32::EPSILON {
            wheel_active = true;
            let scale = if fine {
                WHEEL_SENSITIVITY * FINE_MULTIPLIER
            } else {
                WHEEL_SENSITIVITY
            };
            let next = (param.unmodulated_normalized_value() + scroll_y * scale).clamp(0.0, 1.0);
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, next);
            setter.end_set_parameter(param);
        }
    }

    let target_norm = param.modulated_normalized_value().clamp(0.0, 1.0);
    let target_hover = if response.hovered() || response.dragged() {
        1.0
    } else {
        0.0
    };

    state.display_norm = step_spring(state.display_norm, target_norm, SPRING_VALUE_SPEED, dt);
    state.hover_t = step_spring(state.hover_t, target_hover, SPRING_HOVER_SPEED, dt);

    let animating =
        is_animating(state.display_norm, target_norm) || is_animating(state.hover_t, target_hover);
    let interacting = response.dragged() || wheel_active;

    paint_knob(
        ui,
        rect.center(),
        diameter,
        state.display_norm,
        state.hover_t,
        accent_start,
        accent_end,
    );

    if response.hovered() || response.dragged() {
        Tooltip::for_widget(&response).show(|tooltip_ui| {
            tooltip_ui.add(
                Label::new(
                    RichText::new(param.to_string())
                        .monospace()
                        .size(11.0)
                        .color(INK_PRIMARY),
                )
                .wrap_mode(TextWrapMode::Extend),
            );
        });
    }

    KnobOutput {
        animating,
        interacting,
    }
}

fn paint_knob(
    ui: &Ui,
    center: Pos2,
    diameter: f32,
    norm: f32,
    hover_t: f32,
    accent_start: Color32,
    accent_end: Color32,
) {
    let painter = ui.painter();
    let scale = 1.0 + 0.02 * hover_t.clamp(0.0, 1.0);
    let outer_radius = diameter * 0.5 * scale;
    let stroke_width = (diameter * 0.095).clamp(2.2, 4.5);
    let arc_radius = (outer_radius - stroke_width * 0.6).max(4.0);
    let cap_radius = (arc_radius - stroke_width * 1.15).max(3.0);

    // Soft hover shadow.
    if hover_t > 0.01 {
        let shadow_center = center + vec2(0.0, diameter * 0.03 * hover_t);
        let alpha_outer = (10.0 * hover_t) as u8;
        let alpha_inner = (16.0 * hover_t) as u8;
        painter.circle_filled(
            shadow_center,
            cap_radius + stroke_width * 0.55,
            Color32::from_rgba_unmultiplied(
                INK_PRIMARY.r(),
                INK_PRIMARY.g(),
                INK_PRIMARY.b(),
                alpha_outer,
            ),
        );
        painter.circle_filled(
            shadow_center,
            cap_radius + stroke_width * 0.2,
            Color32::from_rgba_unmultiplied(
                INK_PRIMARY.r(),
                INK_PRIMARY.g(),
                INK_PRIMARY.b(),
                alpha_inner,
            ),
        );
    }

    // Background unipolar track (7 o'clock -> 5 o'clock).
    paint_arc_segment(
        painter,
        center,
        arc_radius,
        ARC_START_ANGLE,
        ARC_START_ANGLE + ARC_SWEEP_ANGLE,
        ARC_SEGMENTS,
        Stroke::new(stroke_width, TRACK_BG),
    );

    // Active gradient arc.
    let clamped_norm = norm.clamp(0.0, 1.0);
    let active_steps = ((clamped_norm * ARC_SEGMENTS as f32).ceil() as usize).max(1);
    if clamped_norm > 0.002 {
        for i in 0..active_steps {
            let t0 = (i as f32 / active_steps as f32) * clamped_norm;
            let t1 = ((i + 1) as f32 / active_steps as f32) * clamped_norm;
            let a0 = ARC_START_ANGLE + ARC_SWEEP_ANGLE * t0;
            let a1 = ARC_START_ANGLE + ARC_SWEEP_ANGLE * t1;
            let color = lerp_color(accent_start, accent_end, (t0 + t1) * 0.5);
            painter.line_segment(
                [
                    center + vec2(a0.cos(), a0.sin()) * arc_radius,
                    center + vec2(a1.cos(), a1.sin()) * arc_radius,
                ],
                Stroke::new(stroke_width, color),
            );
        }
    }

    // Inner tactile cap + subtle outline.
    painter.circle_filled(center, cap_radius, BG_PAPER);
    painter.circle_stroke(center, cap_radius, Stroke::new(1.1, INK_SECONDARY));

    // Pointer indicator line from inner hub toward arc angle.
    let pointer_angle = ARC_START_ANGLE + ARC_SWEEP_ANGLE * clamped_norm;
    let dir = vec2(pointer_angle.cos(), pointer_angle.sin());
    let p_inner = center + dir * (cap_radius * 0.28);
    let p_outer = center + dir * (cap_radius * 0.78);
    painter.line_segment(
        [p_inner, p_outer],
        Stroke::new((diameter * 0.045).clamp(1.4, 2.5), INK_PRIMARY),
    );
}

fn paint_arc_segment(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_angle: f32,
    end_angle: f32,
    segments: usize,
    stroke: Stroke,
) {
    let mut points = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let angle = start_angle + (end_angle - start_angle) * t;
        points.push(center + vec2(angle.cos(), angle.sin()) * radius);
    }
    painter.add(egui::Shape::line(points, stroke));
}

#[inline]
fn step_spring(current: f32, target: f32, speed: f32, dt: f32) -> f32 {
    let clamped_dt = dt.clamp(0.0, 0.05);
    let alpha = 1.0 - (-speed * clamped_dt).exp();
    let next = current + (target - current) * alpha;
    if (target - next).abs() <= ANIM_EPSILON * 0.25 {
        target
    } else {
        next
    }
}

#[inline]
fn is_animating(current: f32, target: f32) -> bool {
    (target - current).abs() > ANIM_EPSILON
}

#[inline]
fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp_u8 = |c0: u8, c1: u8| -> u8 {
        (f32::from(c0) + (f32::from(c1) - f32::from(c0)) * t).round() as u8
    };
    Color32::from_rgb(
        lerp_u8(a.r(), b.r()),
        lerp_u8(a.g(), b.g()),
        lerp_u8(a.b(), b.b()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target_at_60fps() {
        let mut value = 0.0_f32;
        let target = 1.0_f32;
        let dt = 1.0 / 60.0;

        for _ in 0..60 {
            value = step_spring(value, target, SPRING_VALUE_SPEED, dt);
        }

        assert!((value - target).abs() <= ANIM_EPSILON);
        assert!(!is_animating(value, target));
    }

    #[test]
    fn gradient_lerp_interpolates_endpoints_and_midpoint() {
        let start = Color32::from_rgb(0xFF, 0xA8, 0xBC);
        let end = Color32::from_rgb(0x90, 0xBF, 0xF9);
        assert_eq!(lerp_color(start, end, 0.0), start);
        assert_eq!(lerp_color(start, end, 1.0), end);

        let mid = lerp_color(start, end, 0.5);
        assert_eq!(mid, Color32::from_rgb(200, 180, 219));
    }
}
