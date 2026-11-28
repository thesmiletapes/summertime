use std::f32::consts::TAU;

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

/// Centers a module title in `Space Grotesk`; applies gentle organic letter drift for `Wobble`.
pub fn paint_module_title(
    ui: &mut Ui,
    rect: Rect,
    title: &str,
    kind: ModuleKind,
    state: &ModuleAnimState,
    color: Color32,
) {
    let painter = ui.painter();
    let font = FontId::proportional(13.0);

    if kind != ModuleKind::Wobble || state.tier == 0 {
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
    let amp = 0.35 * f32::from(state.tier);

    let mut buf = [0u8; 4];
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

    if active && (state.tier > 0 || (kind == ModuleKind::Noise && audio_env > 0.01)) {
        let speed = 0.65 + (f32::from(state.speed_step) / 50.0) * 2.1;
        state.phase = (state.phase + dt.clamp(0.0, 0.05) * speed) % (1000.0 * TAU);
    }

    if state.tier == 0 && !(kind == ModuleKind::Noise && audio_env > 0.01) {
        return;
    }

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

fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn paint_warmth(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let tier = f32::from(state.tier);
    let (c_warm, c_hot) = ACCENT_WARMTH;

    // Soft layered thermal glow.
    for layer in 0..state.tier.min(3) {
        let lr = r + 3.0 + f32::from(layer) * 3.5;
        let alpha = (14.0 + tier * 3.5 - f32::from(layer) * 4.0).clamp(4.0, 40.0) as u8;
        painter.circle_filled(center, lr, with_alpha(c_warm, alpha));
    }

    // Rising ember dots.
    let count = usize::from(state.tier) + 2;
    for i in 0..count {
        let seed = i as f32 * 1.618;
        let life = (state.phase * 0.55 + seed * 0.37).fract();
        let x_spread = (seed * 3.1 + state.phase * 0.9).sin() * (r * 0.72);
        let y_rise = r * 0.55 - life * (r * 1.45 + 6.0);
        let pos = Pos2::new(center.x + x_spread, center.y + y_rise);
        let fade = (1.0 - life).clamp(0.0, 1.0);
        let alpha = (fade * (45.0 + tier * 20.0)).clamp(0.0, 200.0) as u8;
        let dot_r = 1.1 + fade * 1.2;
        let col = if i % 2 == 0 { c_hot } else { c_warm };
        painter.circle_filled(pos, dot_r, with_alpha(col, alpha));
    }
}

fn paint_dust(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let (c_gold, c_sepia) = ACCENT_DUST;
    let rings = if state.tier >= 3 { 2 } else { 1 };
    let specks = usize::from(state.tier) * 2 + 1;

    for ring in 0..rings {
        let orbit_r = r + 4.5 + ring as f32 * 4.5;
        painter.circle_stroke(
            center,
            orbit_r,
            Stroke::new(0.8, with_alpha(c_sepia, 28 + state.tier * 6)),
        );
    }

    for i in 0..specks {
        let ring_idx = i % rings;
        let orbit_r = r + 4.5 + ring_idx as f32 * 4.5;
        let dir = if ring_idx == 0 { 1.0 } else { -0.75 };
        let angle = state.phase * dir + (i as f32 / specks as f32) * TAU;
        let pos = center + vec2(angle.cos(), angle.sin()) * orbit_r;
        let col = if i % 2 == 0 { c_gold } else { c_sepia };
        painter.circle_filled(pos, 1.2 + (i % 2) as f32 * 0.5, with_alpha(col, 140));
    }
}

fn paint_air(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let (c_sky, c_cerulean) = ACCENT_AIR;
    let streams = usize::from(state.tier.min(4));
    let is_muff = state.mode_idx == 2;
    let alpha = 55 + state.tier * 18;

    for i in 0..streams {
        let offset = i as f32 * 3.8;
        let arc_r = r + 3.5 + offset;
        let span = 0.85 + 0.1 * i as f32;
        let base_angle = if is_muff {
            // Warm dome curving gently over the top.
            -std::f32::consts::FRAC_PI_2 + (state.phase * 0.6 + i as f32).sin() * 0.22
        } else {
            // Flowing wind arcs sweeping upward-right.
            state.phase * (0.9 + 0.15 * i as f32) + i as f32 * 1.4
        };

        let segs = 12;
        let mut pts = Vec::with_capacity(segs + 1);
        for s in 0..=segs {
            let t = s as f32 / segs as f32 - 0.5;
            let a = base_angle + t * span;
            let wobble = if is_muff {
                0.0
            } else {
                (t * 4.0 + state.phase).sin() * 1.2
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
    let mut pts = Vec::with_capacity(segs + 1);

    for i in 0..=segs {
        let a = (i as f32 / segs as f32) * TAU;
        let wave = (a * freq + state.phase * 1.6).sin() * amp;
        let rad = r + 4.5 + wave;
        pts.push(center + vec2(a.cos(), a.sin()) * rad);
    }

    let col = if state.mode_idx == 2 { c_pink } else { c_lav };
    painter.add(Shape::line(
        pts,
        Stroke::new(1.2, with_alpha(col, 65 + state.tier * 20)),
    ));
}

fn paint_noise(painter: &Painter, center: Pos2, r: f32, audio_env: f32, state: &ModuleAnimState) {
    let (c_mint, c_seafoam) = ACCENT_NOISE;
    let env = audio_env.clamp(0.0, 1.0);
    let segs = 36;
    let pulse = 1.5 + env * 5.0 + f32::from(state.tier) * 0.4;
    let mut pts = Vec::with_capacity(segs + 1);

    for i in 0..=segs {
        let a = (i as f32 / segs as f32) * TAU;
        let jitter =
            (a * 7.0 + state.phase * 2.4).sin() * (a * 3.0 - state.phase * 1.3).cos() * pulse;
        let rad = r + 4.0 + jitter;
        pts.push(center + vec2(a.cos(), a.sin()) * rad);
    }

    let alpha = (55.0 + env * 130.0 + f32::from(state.tier) * 12.0).clamp(40.0, 220.0) as u8;
    let col = if env > 0.35 { c_seafoam } else { c_mint };
    painter.add(Shape::line(pts, Stroke::new(1.25, with_alpha(col, alpha))));
}

fn paint_bloom(painter: &Painter, center: Pos2, r: f32, state: &ModuleAnimState) {
    let (c_rose, c_sky) = ACCENT_BLOOM;
    let arms = usize::from(state.tier.min(3)) + 1;

    // Expanding concentric ripple.
    let ripple_t = (state.phase * 0.35).fract();
    let ripple_r = r + 2.0 + ripple_t * 10.0;
    let ripple_alpha = ((1.0 - ripple_t) * (40.0 + f32::from(state.tier) * 14.0)) as u8;
    painter.circle_stroke(
        center,
        ripple_r,
        Stroke::new(1.0, with_alpha(c_sky, ripple_alpha)),
    );

    // Rotating spiral vortex arms.
    for arm in 0..arms {
        let base = state.phase * 0.9 + (arm as f32 / arms as f32) * TAU;
        let segs = 14;
        let mut pts = Vec::with_capacity(segs + 1);
        for s in 0..=segs {
            let t = s as f32 / segs as f32;
            let a = base + t * 1.35;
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
