use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Ui};

use crate::ui_theme::{
    ACCENT_AIR, ACCENT_BLOOM, ACCENT_DUST, ACCENT_NOISE, ACCENT_WARMTH, ACCENT_WOBBLE,
};

/// Identifies one of the six `summertime` DSP modules for procedural animations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleKind {
    Warmth,
    Dust,
    Air,
    Wobble,
    Noise,
    Bloom,
}

/// Cached quantized state for a module's procedural animation.
#[derive(Debug, Clone, Copy)]
pub struct ModuleAnimState {
    pub tier: u8,
    pub speed_step: u8,
    pub mode_idx: usize,
    pub phase: f32,
    cached_step: u8,
    cached_mode: usize,
}

impl Default for ModuleAnimState {
    fn default() -> Self {
        Self {
            tier: 0,
            speed_step: 0,
            mode_idx: 0,
            phase: 0.0,
            cached_step: u8::MAX,
            cached_mode: usize::MAX,
        }
    }
}

impl ModuleAnimState {
    /// Recomputes `tier` (20% buckets) and `speed_step` (2% steps) only when quantized inputs change.
    pub fn sync(&mut self, norm: f32, mode_idx: usize) -> bool {
        let clamped = norm.clamp(0.0, 1.0);
        let step = (clamped * 50.0).round() as u8;
        if step == self.cached_step && mode_idx == self.cached_mode {
            return false;
        }
        self.cached_step = step;
        self.cached_mode = mode_idx;
        self.speed_step = step;
        self.mode_idx = mode_idx;
        self.tier = quantize_tier(clamped);
        true
    }
}

/// Quantizes normalized `0.0..=1.0` into discrete 20% tiers (`0` at zero, `1..=5` above zero).
#[inline]
pub fn quantize_tier(norm: f32) -> u8 {
    let c = norm.clamp(0.0, 1.0);
    if c <= 0.001 {
        0
    } else {
        ((c * 5.0).ceil() as u8).clamp(1, 5)
    }
}

/// Centers a module title in `Space Grotesk` with bespoke per-module animation when `active`.
pub fn paint_module_title(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    kind: ModuleKind,
    active: bool,
    state: &ModuleAnimState,
    color: Color32,
) {
    let painter = ui.painter();
    let font = FontId::proportional(13.0);

    if !active || state.tier == 0 {
        painter.text(rect.center(), Align2::CENTER_CENTER, title, font, color);
        return;
    }

    let chars: Vec<char> = title.chars().collect();
    if chars.is_empty() {
        return;
    }

    let char_advance = 7.4;
    let total_width = chars.len() as f32 * char_advance;
    let start_x = rect.center().x - total_width * 0.5 + char_advance * 0.5;
    let mut buf = [0u8; 4];

    match kind {
        ModuleKind::Warmth => {
            let ember = Color32::from_rgb(0xFF, 0xBD, 0x59);
            let (c_coral, c_red) = ACCENT_WARMTH;
            for (idx, ch) in chars.iter().enumerate() {
                let sweep =
                    ((state.phase * 1.4 - idx as f32 * 0.55).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let col = if sweep < 0.5 {
                    lerp_color(c_coral, ember, sweep * 2.0)
                } else {
                    lerp_color(ember, c_red, (sweep - 0.5) * 2.0)
                };
                let shimmer = (state.phase * 3.1 + idx as f32 * 1.3).sin() * 0.55;
                let pos = Pos2::new(
                    start_x + idx as f32 * char_advance,
                    rect.center().y + shimmer,
                );
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    ch.encode_utf8(&mut buf),
                    font.clone(),
                    col,
                );
            }
        }
        ModuleKind::Dust => {
            let (c_gold, c_sepia) = ACCENT_DUST;
            for (idx, ch) in chars.iter().enumerate() {
                let t = (state.phase * 1.2 + idx as f32 * 0.8).sin() * 0.5 + 0.5;
                let col = lerp_color(color, c_sepia, t * 0.65);
                let pos = Pos2::new(start_x + idx as f32 * char_advance, rect.center().y);
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    ch.encode_utf8(&mut buf),
                    font.clone(),
                    col,
                );
            }
            for s in 0..3 {
                let frac = (state.phase * 0.4 + s as f32 * 0.33).fract();
                let x = rect.center().x
                    + ((s as f32 - 1.0) * 11.0)
                    + (state.phase + s as f32).sin() * 3.0;
                let y = rect.center().y + 3.0 - frac * 11.0;
                let alpha = ((1.0 - frac) * 160.0) as u8;
                painter.circle_filled(Pos2::new(x, y), 1.1, with_alpha(c_gold, alpha));
            }
        }
        ModuleKind::Air => {
            let lift_scale = 1.2 + 0.3 * f32::from(state.tier);
            for (idx, ch) in chars.iter().enumerate() {
                let wave = (state.phase * 2.2 - idx as f32 * 0.85).sin();
                let dy = -wave.max(0.0) * lift_scale;
                let pos = Pos2::new(start_x + idx as f32 * char_advance, rect.center().y + dy);
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    ch.encode_utf8(&mut buf),
                    font.clone(),
                    color,
                );
            }
        }
        ModuleKind::Wobble => {
            let amp = 0.35 * f32::from(state.tier);
            for (idx, ch) in chars.iter().enumerate() {
                let phase = state.phase * 1.8 + idx as f32 * 0.95;
                let dx = (phase * 0.7).cos() * (amp * 0.45);
                let dy = phase.sin() * amp;
                let pos = Pos2::new(
                    start_x + idx as f32 * char_advance + dx,
                    rect.center().y + dy,
                );
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    ch.encode_utf8(&mut buf),
                    font.clone(),
                    color,
                );
            }
        }
        ModuleKind::Noise => {
            const GLITCH_CHARS: [char; 6] = ['0', '*', '!', '#', '%', '~'];
            let tick = (state.phase * (4.0 + f32::from(state.speed_step) * 0.12)) as usize;
            let glitch_slot = (tick * 7 + 3) % (chars.len() + 4);
            let glitch_char = GLITCH_CHARS[tick % GLITCH_CHARS.len()];
            for (idx, ch) in chars.iter().enumerate() {
                let display_ch = if idx == glitch_slot && (tick % 3 == 0) {
                    glitch_char
                } else {
                    *ch
                };
                let pos = Pos2::new(start_x + idx as f32 * char_advance, rect.center().y);
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    display_ch.encode_utf8(&mut buf),
                    font.clone(),
                    color,
                );
            }
        }
        ModuleKind::Bloom => {
            let (c_rose, c_sky) = ACCENT_BLOOM;
            let mid = (chars.len() as f32 - 1.0) * 0.5;
            let breath = (state.phase * 1.3).sin() * 0.45 + 0.45;
            for (idx, ch) in chars.iter().enumerate() {
                let dist = (idx as f32 - mid).abs();
                let wave = ((state.phase * 1.8 - dist * 0.7).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let col = lerp_color(c_rose, c_sky, wave);
                let spread = (idx as f32 - mid) * breath * 0.35;
                let pos = Pos2::new(
                    start_x + idx as f32 * char_advance + spread,
                    rect.center().y,
                );
                painter.text(
                    pos,
                    Align2::CENTER_CENTER,
                    ch.encode_utf8(&mut buf),
                    font.clone(),
                    col,
                );
            }
        }
    }
}

/// Updates cached tier/speed and paints bespoke procedural `egui::Painter` animation around a knob.
#[allow(clippy::too_many_arguments)]
pub fn update_and_paint_module_anim(
    painter: &Painter,
    center: Pos2,
    knob_diameter: f32,
    kind: ModuleKind,
    norm: f32,
    mode_idx: usize,
    audio_env: f32,
    dt: f32,
    active: bool,
    state: &mut ModuleAnimState,
) {
    state.sync(norm, mode_idx);

    if !active || state.tier == 0 {
        return;
    }

    let speed = 0.65 + (f32::from(state.speed_step) / 50.0) * 2.1;
    state.phase = (state.phase + dt.clamp(0.0, 0.05) * speed) % (1000.0 * TAU);

    let r = knob_diameter * 0.5;
    match kind {
        ModuleKind::Warmth => paint_warmth(painter, center, r, state),
        ModuleKind::Dust => paint_dust(painter, center, r, state),
        ModuleKind::Air => paint_air(painter, center, r, state),
        ModuleKind::Wobble => paint_wobble(painter, center, r, state),
        ModuleKind::Noise => paint_noise(painter, center, r, audio_env, state),
        ModuleKind::Bloom => paint_bloom(painter, center, r, state),
    }
}

#[inline]
fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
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

fn paint_warmth(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let tier = f32::from(state.tier);
    let (c_warm, c_hot) = ACCENT_WARMTH;
    let c_amber = Color32::from_rgb(0xFF, 0xBD, 0x59);

    // Multi-layered organic vector flame petals rising from lower/side rim.
    let flame_count = usize::from(state.tier) + 3;
    for i in 0..flame_count {
        let base_a = -FRAC_PI_2 + (i as f32 - (flame_count as f32 - 1.0) * 0.5) * 0.42;
        let sway = (state.phase * 2.1 + i as f32 * 1.37).sin() * 0.14;
        let angle = base_a + sway;
        let dir = vec2(angle.cos(), angle.sin());
        let perp = vec2(-dir.y, dir.x);
        let flame_h = 4.0 + tier * 1.4 + (state.phase * 3.0 + i as f32).sin().abs() * 3.2;

        let base = center + dir * (r + 1.5);
        let tip = center + dir * (r + flame_h);
        let mid = center + dir * (r + flame_h * 0.45);

        let outer_pts = vec![
            base - perp * 2.4,
            mid - perp * 1.5,
            tip,
            mid + perp * 1.5,
            base + perp * 2.4,
        ];
        painter.add(Shape::convex_polygon(
            outer_pts,
            with_alpha(c_warm, 50 + state.tier * 16),
            Stroke::NONE,
        ));

        let core_tip = center + dir * (r + flame_h * 0.72);
        let core_pts = vec![base - perp * 1.1, core_tip, base + perp * 1.1];
        painter.add(Shape::convex_polygon(
            core_pts,
            with_alpha(c_amber, 65 + state.tier * 18),
            Stroke::NONE,
        ));
    }

    // Rising ember dots.
    let embers = usize::from(state.tier) + 2;
    for i in 0..embers {
        let seed = i as f32 * 1.618;
        let life = (state.phase * 0.55 + seed * 0.37).fract();
        let x_spread = (seed * 3.1 + state.phase * 0.9).sin() * (r * 0.75);
        let y_rise = r * 0.45 - life * (r * 1.45 + 6.0);
        let pos = Pos2::new(center.x + x_spread, center.y + y_rise);
        let fade = (1.0 - life).clamp(0.0, 1.0);
        let alpha = (fade * (45.0 + tier * 20.0)).clamp(0.0, 200.0) as u8;
        let col = if i % 2 == 0 { c_hot } else { c_amber };
        painter.circle_filled(pos, 1.0 + fade * 1.1, with_alpha(col, alpha));
    }
}

fn paint_dust(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let (c_gold, c_sepia) = ACCENT_DUST;
    let rings = if state.tier >= 3 { 2 } else { 1 };
    let specks = usize::from(state.tier) * 2 + 2;

    for ring in 0..rings {
        let orbit_r = r + 4.0 + ring as f32 * 4.5;
        painter.circle_stroke(
            center,
            orbit_r,
            Stroke::new(0.7, with_alpha(c_sepia, 20 + state.tier * 5)),
        );
    }

    for i in 0..specks {
        let ring_idx = i % rings;
        let orbit_r = r + 4.0 + ring_idx as f32 * 4.5;
        let dir = if ring_idx == 0 { 1.0 } else { -0.75 };
        let angle = state.phase * dir + (i as f32 / specks as f32) * TAU;
        let pos = center + vec2(angle.cos(), angle.sin()) * orbit_r;
        let twinkle = ((state.phase * 2.4 + i as f32 * 1.7).sin() * 0.5 + 0.5) * 90.0 + 90.0;
        let col = if i % 2 == 0 { c_gold } else { c_sepia };
        let radius = 0.9 + (i % 3) as f32 * 0.45;
        painter.circle_filled(pos, radius, with_alpha(col, twinkle as u8));
    }
}

fn paint_air(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let (c_sky, c_cerulean) = ACCENT_AIR;
    let streams = usize::from(state.tier.min(4));
    let is_muff = state.mode_idx == 2;
    let alpha = 60 + state.tier * 18;
    const SPEED_MULTS: [f32; 4] = [0.65, 1.1, 1.45, 0.85];

    for i in 0..streams {
        let arc_r = r + 3.5 + i as f32 * 3.6;
        let span = 0.72 + 0.16 * (i % 3) as f32;
        let mult = SPEED_MULTS[i % SPEED_MULTS.len()];
        let base_angle = if is_muff {
            -FRAC_PI_2 + (state.phase * 0.55 * mult + i as f32).sin() * 0.22
        } else {
            state.phase * mult + i as f32 * 1.45
        };

        let segs = 12;
        let mut pts = Vec::with_capacity(segs + 1);
        for s in 0..=segs {
            let t = s as f32 / segs as f32 - 0.5;
            let a = base_angle + t * span;
            let wobble = if is_muff {
                0.0
            } else {
                (t * 4.0 + state.phase * mult).sin() * 1.2
            };
            pts.push(center + vec2(a.cos(), a.sin()) * (arc_r + wobble));
        }
        let col = if i % 2 == 0 { c_sky } else { c_cerulean };
        painter.add(Shape::line(pts, Stroke::new(1.2, with_alpha(col, alpha))));
    }
}

fn paint_wobble(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let (c_lav, c_pink) = ACCENT_WOBBLE;
    let segs = 40;
    let amp = 0.9 + f32::from(state.tier) * 0.55;
    let freq = 3.0 + f32::from(state.tier.min(3));

    for loop_idx in 0..2 {
        let mut pts = Vec::with_capacity(segs + 1);
        let phase_shift = if loop_idx == 0 { 0.0 } else { 1.9 };
        let speed_mul = if loop_idx == 0 { 1.6 } else { -1.15 };
        for i in 0..=segs {
            let a = (i as f32 / segs as f32) * TAU;
            let wave = (a * freq + state.phase * speed_mul + phase_shift).sin() * amp;
            let rad = r + 4.0 + loop_idx as f32 * 2.2 + wave;
            pts.push(center + vec2(a.cos(), a.sin()) * rad);
        }
        let col = if loop_idx == 0 { c_lav } else { c_pink };
        painter.add(Shape::line(
            pts,
            Stroke::new(1.1, with_alpha(col, 55 + state.tier * 18)),
        ));
    }
}

fn paint_noise(painter: &Painter, center: Pos2, r: f32, audio_env: f32, state: &ModuleAnimState) {
    let (c_mint, c_seafoam) = ACCENT_NOISE;
    let env = audio_env.clamp(0.0, 1.0);
    let segs = 36;
    let pulse = 1.4 + env * 4.5 + f32::from(state.tier) * 0.4;

    // Dual jagged static ripples.
    for ring in 0..2 {
        let mut pts = Vec::with_capacity(segs + 1);
        let dir = if ring == 0 { 2.4 } else { -1.7 };
        for i in 0..=segs {
            let a = (i as f32 / segs as f32) * TAU;
            let jitter =
                (a * 7.0 + state.phase * dir).sin() * (a * 3.0 - state.phase * 1.3).cos() * pulse;
            let rad = r + 3.5 + ring as f32 * 2.5 + jitter;
            pts.push(center + vec2(a.cos(), a.sin()) * rad);
        }
        let alpha = (50.0 + env * 120.0 + f32::from(state.tier) * 12.0).clamp(40.0, 220.0) as u8;
        let col = if ring == 0 { c_mint } else { c_seafoam };
        painter.add(Shape::line(pts, Stroke::new(1.15, with_alpha(col, alpha))));
    }

    // Radial micro-impulse ticks.
    let ticks = usize::from(state.tier) * 2 + 4;
    for t in 0..ticks {
        let a = (t as f32 / ticks as f32) * TAU + state.phase * 0.3;
        let spike = ((state.phase * 6.0 + t as f32 * 2.3).sin().abs()) * (2.5 + env * 4.0);
        let dir = vec2(a.cos(), a.sin());
        painter.line_segment(
            [center + dir * (r + 2.5), center + dir * (r + 3.5 + spike)],
            Stroke::new(1.0, with_alpha(c_seafoam, 90 + state.tier * 18)),
        );
    }

    // Short vinyl crackle arcs when mode_idx == 1 (`vinyl`).
    if state.mode_idx == 1 {
        for c in 0..2 {
            let a0 = state.phase * 1.9 + c as f32 * 2.7;
            let a1 = a0 + 0.35;
            let cr = r + 7.5 + c as f32 * 2.0;
            painter.line_segment(
                [
                    center + vec2(a0.cos(), a0.sin()) * cr,
                    center + vec2(a1.cos(), a1.sin()) * cr,
                ],
                Stroke::new(1.3, with_alpha(c_seafoam, 160)),
            );
        }
    }
}

fn paint_bloom(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let (c_rose, c_sky) = ACCENT_BLOOM;
    let arms = usize::from(state.tier.min(3)) + 2;

    // Dual phase-shifted expanding ripples.
    for rip in 0..2 {
        let ripple_t = (state.phase * 0.35 + rip as f32 * 0.5).fract();
        let ripple_r = r + 2.0 + ripple_t * 10.0;
        let ripple_alpha = ((1.0 - ripple_t) * (38.0 + f32::from(state.tier) * 14.0)) as u8;
        let col = if rip == 0 { c_sky } else { c_rose };
        painter.circle_stroke(
            center,
            ripple_r,
            Stroke::new(1.0, with_alpha(col, ripple_alpha)),
        );
    }

    // Asymmetric rotating spiral petals.
    for arm in 0..arms {
        let asymmetry = (arm as f32 * 1.7).sin() * 0.25;
        let base = state.phase * 0.9 + (arm as f32 / arms as f32) * TAU + asymmetry;
        let segs = 14;
        let mut pts = Vec::with_capacity(segs + 1);
        for s in 0..=segs {
            let t = s as f32 / segs as f32;
            let a = base + t * (1.25 + asymmetry * 0.4);
            let rad = r + 2.5 + t * (4.0 + f32::from(state.tier) * 1.3);
            pts.push(center + vec2(a.cos(), a.sin()) * rad);
        }
        let col = if arm % 2 == 0 { c_rose } else { c_sky };
        painter.add(Shape::line(
            pts,
            Stroke::new(1.15, with_alpha(col, 60 + state.tier * 18)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_quantizes_into_twenty_percent_buckets() {
        assert_eq!(quantize_tier(0.0), 0);
        assert_eq!(quantize_tier(0.001), 0);
        assert_eq!(quantize_tier(0.05), 1);
        assert_eq!(quantize_tier(0.20), 1);
        assert_eq!(quantize_tier(0.21), 2);
        assert_eq!(quantize_tier(0.55), 3);
        assert_eq!(quantize_tier(0.80), 4);
        assert_eq!(quantize_tier(0.95), 5);
        assert_eq!(quantize_tier(1.0), 5);
    }

    #[test]
    fn state_sync_caches_two_percent_steps_and_mode() {
        let mut state = ModuleAnimState::default();
        assert!(state.sync(0.40, 0));
        assert_eq!(state.tier, 2);
        assert_eq!(state.speed_step, 20);

        // Sub-2% jitter does not recompute cached tier/speed.
        assert!(!state.sync(0.404, 0));

        // Crossing a 2% step or changing mode triggers recompute.
        assert!(state.sync(0.42, 0));
        assert_eq!(state.speed_step, 21);
        assert!(state.sync(0.42, 1));
        assert_eq!(state.mode_idx, 1);
    }
}
