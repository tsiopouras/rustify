//! Lyric cards: a few lines over the song's cover, as a picture for a story or a post.
//! Drawn off screen at full size, so it doesn't depend on the window.

use crate::theme;
use eframe::egui::{self, Color32, Pos2, Vec2};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Card {
    pub lines: Vec<String>,
    pub title: String,
    pub artist: String,
    pub cover: Option<String>,
    /// 1080×1080 instead of 1080×1920.
    pub square: bool,
}

const W: usize = 1080;

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Color32>,
}

impl Canvas {
    fn blend(&mut self, x: i32, y: i32, c: Color32, a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || a <= 0.0 {
            return;
        }
        let p = &mut self.px[y as usize * self.w + x as usize];
        *p = theme::lerp_color(*p, c, a.min(1.0));
    }

    /// A picture in a rounded square.
    fn picture(&mut self, img: &image::RgbaImage, x: i32, y: i32, radius: f32) {
        let n = img.width() as f32;
        for (ix, iy, p) in img.enumerate_pixels() {
            let (fx, fy) = (ix as f32 + 0.5, iy as f32 + 0.5);
            let dx = (radius - fx).max(fx - (n - radius)).max(0.0);
            let dy = (radius - fy).max(fy - (n - radius)).max(0.0);
            let edge = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let [r, g, b, a] = p.0;
            self.blend(x + ix as i32, y + iy as i32, Color32::from_rgb(r, g, b), edge * a as f32 / 255.0);
        }
    }

    /// Text laid out by egui, copied letter by letter from its font picture.
    fn text(&mut self, galley: &egui::Galley, font: &egui::ColorImage, at: Pos2, strength: f32) {
        for row in &galley.rows {
            for g in &row.row.glyphs {
                let uv = g.uv_rect;
                let min = at + row.pos.to_vec2() + g.pos.to_vec2() + uv.offset;
                let (x0, y0) = (min.x.round() as i32, min.y.round() as i32);
                for v in uv.min[1]..uv.max[1] {
                    for u in uv.min[0]..uv.max[0] {
                        let t = font.pixels()[v as usize * font.resolution()[0] + u as usize];
                        let c = if g.is_color { Color32::from_rgb(t.r(), t.g(), t.b()) } else { Color32::WHITE };
                        self.blend(x0 + (u - uv.min[0]) as i32, y0 + (v - uv.min[1]) as i32, c, t.a() as f32 / 255.0 * strength);
                    }
                }
            }
        }
    }
}

fn backdrop(cover: Option<&[u8]>, w: usize, h: usize) -> Canvas {
    let small = cover.and_then(crate::net::blurred_cover);
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let v = y as f32 / h as f32;
        // Darker toward the bottom, and dark enough for white text everywhere.
        let shade = 0.62 - 0.27 * v;
        for x in 0..w {
            let c = match &small {
                Some((n, rgb)) => {
                    let (n, at) = (*n, |x: usize, y: usize, k: usize| rgb[(y * n + x) * 3 + k] as f32);
                    let (fx, fy) = (x as f32 / w as f32 * (n - 1) as f32, v * (n - 1) as f32);
                    let (x0, y0) = (fx as usize, fy as usize);
                    let (x1, y1, tx, ty) = ((x0 + 1).min(n - 1), (y0 + 1).min(n - 1), fx.fract(), fy.fract());
                    let mix = |k: usize| {
                        let top = at(x0, y0, k) * (1.0 - tx) + at(x1, y0, k) * tx;
                        let low = at(x0, y1, k) * (1.0 - tx) + at(x1, y1, k) * tx;
                        (top * (1.0 - ty) + low * ty) * shade
                    };
                    [mix(0), mix(1), mix(2)]
                }
                None => [40.0 * shade, 62.0 * shade, 110.0 * shade],
            };
            // A little noise, or the smooth colours show steps.
            let n = ((x * 13 + y * 57) % 16) as f32 / 16.0;
            px.push(Color32::from_rgb((c[0] + n) as u8, (c[1] + n) as u8, (c[2] + n) as u8));
        }
    }
    Canvas { w, h, px }
}

fn square_image(bytes: &[u8], size: u32) -> Option<image::RgbaImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let side = img.width().min(img.height());
    let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    Some(img.resize_exact(size, size, image::imageops::FilterType::Lanczos3).to_rgba8())
}

/// Draw the card (takes a moment: call it off the UI thread).
pub fn render(card: &Card, cover: Option<&[u8]>) -> egui::ColorImage {
    let (w, h) = (W, if card.square { W } else { 1920 });
    let mut canvas = backdrop(cover, w, h);
    let margin = 84.0;
    let inner = w as f32 - 2.0 * margin;
    // Story apps cover the top and bottom of the picture with their own buttons.
    let (top, bottom) = if card.square { (76.0, 76.0) } else { (260.0, 260.0) };
    let art = 148.0;
    let picture = cover.and_then(|b| square_image(b, art as u32));
    // Without a cover, the title starts at the edge.
    let gap = if picture.is_some() { art + 30.0 } else { 0.0 };
    if let Some(img) = picture {
        canvas.picture(&img, margin as i32, top as i32, 18.0);
    }
    if let Some(logo) = square_image(include_bytes!("../assets/icon.png"), 52) {
        canvas.picture(&logo, margin as i32, (h as f32 - bottom - 52.0) as i32, 0.0);
    }

    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    #[cfg(not(target_os = "android"))]
    ctx.add_font_provider(std::sync::Arc::new(egui_system_font_provider::SystemFontProvider::new()));
    let mut drawn = None;
    // Fonts for other alphabets are only found after a first try needs them.
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, h as f32))),
            max_texture_side: Some(8192),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let p = ui.painter();
            let one_line = |text: &str, font: egui::FontId, width: f32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, Color32::WHITE);
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                p.layout_job(job)
            };
            let beside = inner - gap;
            let title = one_line(&card.title, theme::bold(44.0), beside);
            let artist = one_line(&card.artist, theme::medium(34.0), beside);
            let brand = one_line("Rustify", theme::bold(34.0), inner);
            // As large as fits between the header and the footer.
            let room = h as f32 - top - art - bottom - 52.0 - 120.0;
            let mut size = if card.square { 74.0 } else { 88.0 };
            let words = loop {
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = inner;
                for (i, l) in card.lines.iter().enumerate() {
                    let nl = if i + 1 < card.lines.len() { "\n" } else { "" };
                    job.append(&format!("{l}{nl}"), 0.0, egui::TextFormat { font_id: theme::black(size), line_height: Some(size * 1.24), color: Color32::WHITE, ..Default::default() });
                }
                let g = p.layout_job(job);
                if g.size().y <= room || size <= 30.0 {
                    break g;
                }
                size -= 4.0;
            };
            drawn = Some((title, artist, brand, words, ui.ctx().fonts(|f| f.image())));
        });
        // Nothing is shown on a screen, so there are no textures to update.
        out.textures_delta.clear();
    }
    if let Some((title, artist, brand, words, font)) = drawn {
        let mut put = |g: &egui::Galley, at: Pos2, strength: f32| canvas.text(g, &font, at, strength);
        let x = margin + gap;
        put(&title, Pos2::new(x, top + 22.0), 1.0);
        put(&artist, Pos2::new(x, top + 82.0), 0.75);
        let space = (top + art, h as f32 - bottom - 52.0);
        put(&words, Pos2::new(margin, (space.0 + space.1 - words.size().y) / 2.0), 1.0);
        put(&brand, Pos2::new(margin + 68.0, h as f32 - bottom - 26.0 - brand.size().y / 2.0), 0.85);
    }
    egui::ColorImage::new([w, h], canvas.px)
}

/// Save as a PNG in the user's Pictures folder.
pub fn save(img: &egui::ColorImage, title: &str) -> Result<std::path::PathBuf, String> {
    let dir = dirs::picture_dir().or_else(dirs::download_dir).unwrap_or_else(std::env::temp_dir);
    let name: String = title.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(60).collect();
    let name = format!("Rustify lyrics - {}", name.trim());
    // Never over an earlier card.
    let path = (1..).map(|n| dir.join(if n == 1 { format!("{name}.png") } else { format!("{name} {n}.png") })).find(|p| !p.exists()).unwrap();
    let raw: Vec<u8> = img.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
    image::RgbImage::from_raw(img.resolution()[0] as u32, img.resolution()[1] as u32, raw).ok_or("The picture is damaged.")?.save(&path).map_err(|e| format!("Couldn't save the picture: {e}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_the_words() {
        let mut card = Card { lines: vec!["Hello from the other side".into(), "Καλημέρα κόσμε".into()], title: "A song".into(), artist: "Someone".into(), cover: None, square: true };
        let img = render(&card, None);
        assert_eq!(img.resolution(), [1080, 1080]);
        let bright = |i: &egui::ColorImage| i.pixels().iter().filter(|c| c.r() > 230 && c.g() > 230).count();
        let words = bright(&img);
        assert!(words > 8000, "only {words} white pixels");
        card.lines = vec!["x".repeat(20); 40];
        card.square = false;
        assert_eq!(render(&card, None).resolution(), [1080, 1920]);
        if let Some(dir) = std::env::var_os("RUSTIFY_CARD_OUT") {
            card.lines = vec!["君の名は希望と今知った".into(), "사랑해요, Καλημέρα".into(), "and it goes on and on and on".into()];
            let cover = include_bytes!("../assets/icon.png");
            let img = render(&card, Some(cover));
            let raw: Vec<u8> = img.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b()]).collect();
            image::RgbImage::from_raw(1080, 1920, raw).unwrap().save(std::path::Path::new(&dir).join("card.png")).unwrap();
        }
    }
}
