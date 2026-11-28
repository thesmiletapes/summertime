use egui::{Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions};

/// Warm off-white paper background (`#F8F6F4`).
pub const BG_PAPER: Color32 = Color32::from_rgb(0xF8, 0xF6, 0xF4);

/// Primary ink color for labels, outlines, and indicators (`#1A1A1A`).
pub const INK_PRIMARY: Color32 = Color32::from_rgb(0x1A, 0x1A, 0x1A);

/// Secondary ink color for muted labels and subtle borders (`#333333`).
pub const INK_SECONDARY: Color32 = Color32::from_rgb(0x33, 0x33, 0x33);

/// Gradient start accent pink (`#FFA8BC`).
pub const ACCENT_PINK: Color32 = Color32::from_rgb(0xFF, 0xA8, 0xBC);

/// Gradient end accent blue (`#90BFF9`).
pub const ACCENT_BLUE: Color32 = Color32::from_rgb(0x90, 0xBF, 0xF9);

/// Mint status color for normal signal levels and `noise` breathing (`#B8E0D2`).
pub const MINT_OK: Color32 = Color32::from_rgb(0xB8, 0xE0, 0xD2);

/// Peach warning color for output clipping above 0.0 dBFS (`#FFDAB9`).
pub const PEACH_CLIP: Color32 = Color32::from_rgb(0xFF, 0xDA, 0xB9);

/// Subtle warm gray for inactive knob tracks and dividers.
pub const TRACK_BG: Color32 = Color32::from_rgb(0xE6, 0xE2, 0xDD);

const PAPER_TILE_SIZE: usize = 128;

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

        // Subtle +/- 3 luma grain around BG_PAPER (#F8F6F4).
        let grain = ((state & 0xFF) as i16 * 7 / 255) - 3;
        let r = (i16::from(BG_PAPER.r()) + grain).clamp(0, 255) as u8;
        let g = (i16::from(BG_PAPER.g()) + grain).clamp(0, 255) as u8;
        let b = (i16::from(BG_PAPER.b()) + grain).clamp(0, 255) as u8;
        pixels.push(Color32::from_rgb(r, g, b));
    }

    ColorImage::new([PAPER_TILE_SIZE, PAPER_TILE_SIZE], pixels)
}
