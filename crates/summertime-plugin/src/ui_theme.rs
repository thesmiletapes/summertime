use egui::{
    Color32, ColorImage, Context, FontData, FontDefinitions, FontFamily, Painter, Rect, Rgba,
    Shadow, Stroke, TextureHandle, TextureOptions, Theme, Visuals,
};

/// Warm summer paper background (`#F6F2EC`).
pub const BG_PAPER: Color32 = Color32::from_rgb(0xF6, 0xF2, 0xEC);

/// Linear-space RGBA clear color matching `BG_PAPER` (`#F6F2EC`) for `frame.set_clear_color(...)`.
pub const BG_PAPER_RGBA: Rgba = Rgba::from_rgb(0.922, 0.892, 0.847);

/// Soft elevated card surface (`#EFE9E0`).
pub const BG_CARD: Color32 = Color32::from_rgb(0xEF, 0xE9, 0xE0);

/// High-contrast primary ink color (`#18181B`).
pub const INK_PRIMARY: Color32 = Color32::from_rgb(0x18, 0x18, 0x1B);

/// Secondary ink color for muted labels and subtle borders (`#4A4642`).
pub const INK_SECONDARY: Color32 = Color32::from_rgb(0x4A, 0x46, 0x42);

/// Subtle warm gray for inactive knob tracks and dividers (`#DFD9D0`).
pub const TRACK_BG: Color32 = Color32::from_rgb(0xDF, 0xD9, 0xD0);

/// Vivid mint status color for normal signal levels (`#3BB296`).
pub const MINT_OK: Color32 = Color32::from_rgb(0x3B, 0xB2, 0x96);

/// Vivid peach warning color for output clipping above 0.0 dBFS (`#EE895D`).
pub const PEACH_CLIP: Color32 = Color32::from_rgb(0xEE, 0x89, 0x5D);

/// Module accent gradients `(start, end)`.
pub const ACCENT_WARMTH: (Color32, Color32) = (
    Color32::from_rgb(0xF2, 0x8C, 0x6A),
    Color32::from_rgb(0xE8, 0x64, 0x52),
);
pub const ACCENT_DUST: (Color32, Color32) = (
    Color32::from_rgb(0xD9, 0xA8, 0x5B),
    Color32::from_rgb(0xB8, 0x84, 0x48),
);
pub const ACCENT_AIR: (Color32, Color32) = (
    Color32::from_rgb(0x7C, 0xBA, 0xF2),
    Color32::from_rgb(0x4D, 0x96, 0xE0),
);
pub const ACCENT_WOBBLE: (Color32, Color32) = (
    Color32::from_rgb(0xB7, 0x99, 0xE8),
    Color32::from_rgb(0xEC, 0x8C, 0xB6),
);
pub const ACCENT_NOISE: (Color32, Color32) = (
    Color32::from_rgb(0x6C, 0xC9, 0xB2),
    Color32::from_rgb(0x3B, 0xB2, 0x96),
);
pub const ACCENT_BLOOM: (Color32, Color32) = (
    Color32::from_rgb(0xEF, 0x8C, 0xA8),
    Color32::from_rgb(0x7C, 0xB2, 0xEC),
);

const PAPER_TILE_SIZE: usize = 128;

/// Installs embedded fonts, warm light visuals, and disables global label selection.
pub fn install_theme(ctx: &Context) {
    install_fonts(ctx);
    ctx.set_theme(Theme::Light);
    ctx.style_mut_of(Theme::Light, |style| {
        style.interaction.selectable_labels = false;
        let mut visuals = Visuals::light();
        visuals.window_fill = BG_PAPER;
        visuals.panel_fill = BG_PAPER;
        visuals.extreme_bg_color = BG_CARD;
        visuals.faint_bg_color = BG_CARD;
        visuals.window_stroke = Stroke::new(1.0, TRACK_BG);
        visuals.override_text_color = Some(INK_PRIMARY);
        visuals.window_shadow = Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0x18, 0x18, 0x1B, 18),
        };
        visuals.popup_shadow = visuals.window_shadow;
        style.visuals = visuals;
    });
}

/// Installs embedded `Space Grotesk` (Proportional) and `JetBrains Mono` (Monospace) fonts.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "space_grotesk".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf")).into(),
    );
    fonts.font_data.insert(
        "jetbrains_mono".to_owned(),
        FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf")).into(),
    );

    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "space_grotesk".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "jetbrains_mono".to_owned());

    ctx.set_fonts(fonts);
}

/// Generates a deterministic tileable paper grain texture once and caches it.
pub fn ensure_paper_texture<'a>(
    ctx: &Context,
    cache: &'a mut Option<TextureHandle>,
) -> &'a TextureHandle {
    cache.get_or_insert_with(|| {
        let image = build_paper_tile();
        ctx.load_texture("summertime_paper_bg", image, TextureOptions::LINEAR_REPEAT)
    })
}

/// Paints the cached paper texture tiled across `rect`.
pub fn paint_paper_background(painter: &Painter, rect: Rect, texture: &TextureHandle) {
    painter.rect_filled(rect, 0.0, BG_PAPER);
    let tile_size = texture.size_vec2();
    if tile_size.x <= 0.0 || tile_size.y <= 0.0 {
        return;
    }
    let uv = Rect::from_min_max(
        egui::pos2(0.0, 0.0),
        egui::pos2(rect.width() / tile_size.x, rect.height() / tile_size.y),
    );
    painter.image(texture.id(), rect, uv, Color32::WHITE);
}

fn build_paper_tile() -> ColorImage {
    let mut pixels = Vec::with_capacity(PAPER_TILE_SIZE * PAPER_TILE_SIZE);
    let mut state: u32 = 0x5355_4D4D;

    for _ in 0..(PAPER_TILE_SIZE * PAPER_TILE_SIZE) {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;

        // Subtle +/- 3 luma grain around BG_PAPER (#F6F2EC).
        let grain = ((state & 0xFF) as i16 * 7 / 255) - 3;
        let r = (i16::from(BG_PAPER.r()) + grain).clamp(0, 255) as u8;
        let g = (i16::from(BG_PAPER.g()) + grain).clamp(0, 255) as u8;
        let b = (i16::from(BG_PAPER.b()) + grain).clamp(0, 255) as u8;
        pixels.push(Color32::from_rgb(r, g, b));
    }

    ColorImage::new([PAPER_TILE_SIZE, PAPER_TILE_SIZE], pixels)
}
