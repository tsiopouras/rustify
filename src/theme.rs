//! Rustify's visual system: palettes, typography, egui style and painting helpers.

use crate::config::{AccentId, CustomTheme, Settings, ThemeId};
use eframe::egui::{
    self, epaint::Vertex, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Mesh, Painter, Pos2, Rect, Shadow, Stroke, TextStyle, Vec2,
};
use std::sync::Arc;

/// Brand colours. The logo always uses these, whatever accent the user picks.
pub const BRAND_LIGHT: Color32 = Color32::from_rgb(0x4f, 0xc3, 0xf7);
pub const BRAND_DEEP: Color32 = Color32::from_rgb(0x1e, 0x6b, 0xe5);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub elevated: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub success: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Palette {
    pub fn new(theme: ThemeId, accent: AccentId) -> Self {
        let (bg, sidebar, surface, surface_hover, elevated, border) = match theme {
            ThemeId::Ember => (0x0f0c0b, 0x0b0908, 0x181312, 0x241c1a, 0x221a18, 0x2c2320),
            ThemeId::Midnight => (0x0b0d14, 0x080a10, 0x131725, 0x1c2234, 0x1a1f2f, 0x262c40),
            ThemeId::Obsidian => (0x0d0d0e, 0x09090a, 0x161617, 0x212123, 0x1e1e20, 0x2a2a2d),
            ThemeId::Graphite => (0x17181b, 0x121315, 0x202125, 0x2b2c31, 0x292a2f, 0x34363c),
            ThemeId::Dusk => (0x100c15, 0x0c0910, 0x191321, 0x241b30, 0x211a2b, 0x2e2439),
            ThemeId::Oled => (0x000000, 0x000000, 0x0e0e0e, 0x1a1a1a, 0x161616, 0x222222),
        };
        let (accent, accent2) = match accent {
            AccentId::Ember => (rgb(0xff8a1f), rgb(0xe5243b)),
            AccentId::Sunset => (rgb(0xffb347), rgb(0xff5e62)),
            AccentId::Crimson => (rgb(0xff5252), rgb(0xb3122e)),
            AccentId::Amber => (rgb(0xffc93c), rgb(0xff8c00)),
            AccentId::Rose => (rgb(0xff7aa2), rgb(0xe1306c)),
            AccentId::Violet => (rgb(0xb388ff), rgb(0x7c4dff)),
            AccentId::Ocean => (rgb(0x4fc3f7), rgb(0x1e88e5)),
            AccentId::Mint => (rgb(0x5eead4), rgb(0x10b981)),
        };
        Self {
            bg: rgb(bg),
            sidebar: rgb(sidebar),
            surface: rgb(surface),
            surface_hover: rgb(surface_hover),
            elevated: rgb(elevated),
            border: rgb(border),
            text: rgb(0xf5f1ef),
            text_dim: rgb(0xb3aaa6),
            text_faint: rgb(0x7a716d),
            accent,
            accent2,
            on_accent: rgb(0x140c0c),
            danger: rgb(0xff5a5f),
            success: rgb(0x4ade80),
        }
    }

    /// The palette these settings ask for (before any cover colours).
    pub fn of(s: &Settings) -> Self {
        match s.custom_theme.and_then(|i| s.custom_themes.get(i)) {
            Some(t) => Self::custom(t),
            None => Self::new(s.theme, s.accent),
        }
    }

    /// Five chosen colours → a whole palette. Rustify's screens are made for light text on dark,
    /// so a bright background is darkened and text that would be hard to read is lightened.
    pub fn custom(t: &CustomTheme) -> Self {
        let c = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        let bg = darken_to(c(t.background), 0.05);
        let surface = darken_to(c(t.cards), 0.09);
        let mut text = c(t.text);
        for _ in 0..20 {
            if contrast(text, surface) >= 7.0 {
                break;
            }
            text = lerp_color(text, Color32::WHITE, 0.2);
        }
        let up = |k: f32| lerp_color(surface, Color32::WHITE, k);
        let readable = |mut a: Color32| {
            while contrast(a, surface) < 3.0 {
                a = lerp_color(a, Color32::WHITE, 0.12);
            }
            a
        };
        let (accent, accent2) = (readable(c(t.accent)), c(t.accent2));
        let on = lerp_color(accent, accent2, 0.5);
        Self {
            bg,
            sidebar: lerp_color(bg, Color32::BLACK, 0.28),
            surface,
            surface_hover: up(0.06),
            elevated: up(0.045),
            border: up(0.1),
            text,
            text_dim: lerp_color(text, surface, 0.32),
            text_faint: lerp_color(text, surface, 0.52),
            accent,
            accent2,
            on_accent: if contrast(on, rgb(0x0c0c10)) >= contrast(on, Color32::WHITE) { rgb(0x0c0c10) } else { Color32::WHITE },
            ..Self::new(ThemeId::Graphite, AccentId::Ocean)
        }
    }

    /// This palette leaning toward a cover's colour: same brightness, its hue, its accent.
    pub fn with_cover(&self, cover: Color32) -> Self {
        let [r, g, b, _] = cover.to_array().map(|v| v as f32);
        let top = r.max(g).max(b).max(1.0);
        let lit = Color32::from_rgb((r / top * 235.0) as u8, (g / top * 235.0) as u8, (b / top * 235.0) as u8);
        let lean = |c: Color32, k: f32| {
            let level = luminance(c);
            let mut tone = lit;
            // The cover's colour, as dark as the one it colours.
            for _ in 0..40 {
                if luminance(tone) <= level.max(0.003) {
                    break;
                }
                tone = lerp_color(tone, Color32::BLACK, 0.12);
            }
            lerp_color(c, tone, k)
        };
        let mut accent = lit;
        while contrast(accent, self.surface) < 4.0 {
            accent = lerp_color(accent, Color32::WHITE, 0.12);
        }
        let accent2 = lerp_color(accent, Color32::BLACK, 0.3);
        Self {
            bg: lean(self.bg, 0.6),
            sidebar: lean(self.sidebar, 0.5),
            surface: lean(self.surface, 0.6),
            surface_hover: lean(self.surface_hover, 0.6),
            elevated: lean(self.elevated, 0.6),
            border: lean(self.border, 0.6),
            accent,
            accent2,
            on_accent: rgb(0x0c0c10),
            ..*self
        }
    }

    /// A single "mid" accent for text and thin strokes.
    pub fn accent_mid(&self) -> Color32 {
        lerp_color(self.accent, self.accent2, 0.35)
    }
}

/// Relative luminance, 0 (black) to 1 (white).
fn luminance(c: Color32) -> f32 {
    let l = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b())
}

/// WCAG contrast ratio between two colours.
fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The colour, darkened until its luminance is at most `max`.
fn darken_to(mut c: Color32, max: f32) -> Color32 {
    while luminance(c) > max {
        c = lerp_color(c, Color32::BLACK, 0.08);
    }
    c
}

impl Palette {
    /// Part of the way (0..1) from this palette to another.
    pub fn toward(&self, o: &Self, k: f32) -> Self {
        let l = |a, b| lerp_color(a, b, k);
        Self {
            bg: l(self.bg, o.bg),
            sidebar: l(self.sidebar, o.sidebar),
            surface: l(self.surface, o.surface),
            surface_hover: l(self.surface_hover, o.surface_hover),
            elevated: l(self.elevated, o.elevated),
            border: l(self.border, o.border),
            text: l(self.text, o.text),
            text_dim: l(self.text_dim, o.text_dim),
            text_faint: l(self.text_faint, o.text_faint),
            accent: l(self.accent, o.accent),
            accent2: l(self.accent2, o.accent2),
            on_accent: if k < 0.5 { self.on_accent } else { o.on_accent },
            ..*self
        }
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

/// Ease `a` toward `b`, snapping once within rounding distance so animations always finish.
pub fn ease_color(a: Color32, b: Color32, k: f32) -> Color32 {
    let next = lerp_color(a, b, k);
    let close = next.to_array().iter().zip(b.to_array()).all(|(x, y)| x.abs_diff(y) <= 3);
    if close || next == a { b } else { next }
}

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * alpha.clamp(0.0, 1.0)) as u8)
}

// ---------------------------------------------------------------------------------------------
// Fonts

pub const BOLD: &str = "inter-bold";
pub const BLACK: &str = "inter-black";
pub const SEMI: &str = "inter-semibold";
pub const MEDIUM: &str = "inter-medium";
pub const ICON_FILL: &str = "phosphor-fill";

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut fonts, "inter", include_bytes!("../assets/Inter-Regular.ttf"));
    add(&mut fonts, MEDIUM, include_bytes!("../assets/Inter-Medium.ttf"));
    add(&mut fonts, SEMI, include_bytes!("../assets/Inter-SemiBold.ttf"));
    add(&mut fonts, BOLD, include_bytes!("../assets/Inter-Bold.ttf"));
    add(&mut fonts, BLACK, include_bytes!("../assets/Inter-Black.ttf"));

    // Inter first, then egui's defaults (emoji / CJK-ish fallbacks).
    let prop = fonts.families.entry(FontFamily::Proportional).or_default();
    prop.insert(0, "inter".to_owned());
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    let fallbacks: Vec<String> = fonts.families[&FontFamily::Proportional].clone();
    for weight in [MEDIUM, SEMI, BOLD, BLACK] {
        let mut fam = vec![weight.to_owned()];
        fam.extend(fallbacks.iter().filter(|f| *f != "inter").cloned());
        fonts.families.insert(FontFamily::Name(weight.into()), fam);
    }
    egui_phosphor::add_font_bytes_as_family(
        &mut fonts,
        ICON_FILL,
        egui_phosphor::variants::bytes::fill::FONT,
    );
    ctx.set_fonts(fonts);
}

pub fn font(size: f32, family: &str) -> FontId {
    FontId::new(size, FontFamily::Name(family.into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn medium(size: f32) -> FontId {
    font(size, MEDIUM)
}
pub fn semibold(size: f32) -> FontId {
    font(size, SEMI)
}
pub fn bold(size: f32) -> FontId {
    font(size, BOLD)
}
pub fn black(size: f32) -> FontId {
    font(size, BLACK)
}
pub fn icon_fill(size: f32) -> FontId {
    font(size, ICON_FILL)
}

// ---------------------------------------------------------------------------------------------
// egui style

pub fn apply(ctx: &egui::Context, p: &Palette, settings: &Settings) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, regular(11.5)),
            (TextStyle::Body, regular(14.0)),
            (TextStyle::Button, medium(13.5)),
            (TextStyle::Heading, bold(22.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.animation_time = if settings.animations { 0.16 } else { 0.0 };
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
        style.spacing.interact_size.y = 30.0;
        style.spacing.slider_rail_height = 4.0;
        style.spacing.menu_margin = egui::Margin::same(6);
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.floating_allocated_width = 0.0;
        style.spacing.scroll.dormant_handle_opacity = 0.0;
        style.spacing.scroll.active_handle_opacity = 0.5;
        style.spacing.scroll.interact_handle_opacity = 0.8;
        style.url_in_tooltip = false;
        style.interaction.selectable_labels = false;
        style.interaction.tooltip_delay = 0.45;

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = p.bg;
        v.window_fill = p.elevated;
        v.window_stroke = Stroke::new(1.0, p.border);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(10);
        v.window_shadow = Shadow {
            offset: [0, 10],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(140),
        };
        v.popup_shadow = Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(130),
        };
        v.extreme_bg_color = p.surface;
        v.faint_bg_color = p.surface;
        v.text_edit_bg_color = Some(p.surface);
        v.hyperlink_color = p.accent_mid();
        v.selection.bg_fill = with_alpha(p.accent, 0.35);
        v.selection.stroke = Stroke::new(1.0, p.accent);
        v.slider_trailing_fill = true;
        v.image_loading_spinners = false;
        v.interact_cursor = Some(egui::CursorIcon::PointingHand);
        v.weak_text_color = Some(p.text_faint);

        let w = &mut v.widgets;
        let radius = CornerRadius::same(8);
        w.noninteractive.bg_fill = p.bg;
        w.noninteractive.weak_bg_fill = p.bg;
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        w.noninteractive.corner_radius = radius;

        w.inactive.bg_fill = p.surface_hover;
        w.inactive.weak_bg_fill = p.surface;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0, p.text_dim);
        w.inactive.corner_radius = radius;
        w.inactive.expansion = 0.0;

        w.hovered.bg_fill = p.surface_hover;
        w.hovered.weak_bg_fill = p.surface_hover;
        w.hovered.bg_stroke = Stroke::new(1.0, p.border);
        w.hovered.fg_stroke = Stroke::new(1.5, p.text);
        w.hovered.corner_radius = radius;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = p.accent;
        w.active.weak_bg_fill = p.surface_hover;
        w.active.bg_stroke = Stroke::new(1.0, p.accent);
        w.active.fg_stroke = Stroke::new(1.5, p.text);
        w.active.corner_radius = radius;
        w.active.expansion = 0.0;

        w.open = w.hovered;
    });
    ctx.set_zoom_factor(settings.ui_scale);
}

// ---------------------------------------------------------------------------------------------
// Painting helpers

/// Linear gradient across a rect. `dir` (0,1) = top→bottom, (1,0) = left→right, (1,1) diagonal.
pub fn gradient_rect(painter: &Painter, rect: Rect, a: Color32, b: Color32, dir: Vec2) {
    let dir = dir.normalized();
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let proj: Vec<f32> = corners.iter().map(|c| c.to_vec2().dot(dir)).collect();
    let (mn, mx) = proj
        .iter()
        .fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
    let mut mesh = Mesh::default();
    for (c, pr) in corners.iter().zip(&proj) {
        let t = if mx > mn { (pr - mn) / (mx - mn) } else { 0.0 };
        mesh.vertices.push(Vertex {
            pos: *c,
            uv: egui::epaint::WHITE_UV,
            color: lerp_color(a, b, t),
        });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    painter.add(mesh);
}

/// Rounded rect filled with a smooth two-colour gradient.
/// Uses a cached 2×2 texture sampled bilinearly, so corners are properly rounded and anti-aliased.
/// For colours that animate every frame use [`gradient_rect`] instead (this caches per colour pair).
pub fn gradient_rounded(ctx: &egui::Context, painter: &Painter, rect: Rect, radius: impl Into<CornerRadius>, a: Color32, b: Color32, dir: Vec2) {
    use parking_lot::Mutex;
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static CACHE: OnceLock<Mutex<HashMap<[u8; 16], egui::TextureHandle>>> = OnceLock::new();
    let dir = dir.normalized();
    // Texel order: top-left, top-right, bottom-left, bottom-right.
    let pts = [Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(1.0, 1.0)];
    let proj: Vec<f32> = pts.iter().map(|p| p.dot(dir)).collect();
    let (mn, mx) = proj.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &x| (lo.min(x), hi.max(x)));
    let colors: Vec<Color32> = proj.iter().map(|p| lerp_color(a, b, if mx > mn { (p - mn) / (mx - mn) } else { 0.0 })).collect();
    let mut key = [0u8; 16];
    for (i, c) in colors.iter().enumerate() {
        key[i * 4..i * 4 + 4].copy_from_slice(&c.to_array());
    }
    let mut cache = CACHE.get_or_init(Default::default).lock();
    if cache.len() > 256 {
        cache.clear();
    }
    let tex = cache
        .entry(key)
        .or_insert_with(|| ctx.load_texture("rustify-gradient", egui::ColorImage::new([2, 2], colors), egui::TextureOptions::LINEAR))
        .id();
    let uv = Rect::from_min_max(Pos2::new(0.25, 0.25), Pos2::new(0.75, 0.75));
    painter.add(egui::epaint::RectShape::filled(rect, radius, Color32::WHITE).with_texture(tex, uv));
}

/// A soft radial glow: `color` at the centre fading smoothly to transparent at `radius`.
/// A rounded rectangle whose colour varies across it (`color_at` per point), with real rounded
/// corners: nothing to mask, so it sits cleanly on any background.
pub fn gradient_round_rect(painter: &Painter, rect: Rect, radius: f32, color_at: impl Fn(Pos2) -> Color32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut pts = Vec::new();
    for (c, start) in [
        (rect.right_bottom() - Vec2::splat(r), 0.0f32),
        (rect.left_bottom() + Vec2::new(r, -r), 0.25),
        (rect.left_top() + Vec2::splat(r), 0.5),
        (rect.right_top() + Vec2::new(-r, r), 0.75),
    ] {
        for i in 0..=8 {
            let a = (start + i as f32 / 32.0) * std::f32::consts::TAU;
            pts.push(c + Vec2::angled(a) * r);
        }
    }
    let mut mesh = Mesh::default();
    let center = rect.center();
    mesh.vertices.push(Vertex { pos: center, uv: egui::epaint::WHITE_UV, color: color_at(center) });
    for p in &pts {
        mesh.vertices.push(Vertex { pos: *p, uv: egui::epaint::WHITE_UV, color: color_at(*p) });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.indices.extend_from_slice(&[0, 1 + i, 1 + (i + 1) % n]);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A soft round light as a shape (to place behind other shapes).
pub fn radial_blob_shape(center: Pos2, radius: f32, color: Color32) -> egui::Shape {
    let segments = 72;
    let rings = [0.0f32, 0.25, 0.5, 0.75, 1.0];
    let mut mesh = Mesh::default();
    for (ri, &f) in rings.iter().enumerate() {
        // Smoothstep falloff so there is no visible edge.
        let x = 1.0 - f;
        let a = x * x * (3.0 - 2.0 * x);
        let c = with_alpha(color, a);
        if ri == 0 {
            mesh.vertices.push(Vertex { pos: center, uv: egui::epaint::WHITE_UV, color: c });
            continue;
        }
        for s in 0..segments {
            let ang = s as f32 / segments as f32 * std::f32::consts::TAU;
            mesh.vertices.push(Vertex { pos: center + Vec2::angled(ang) * radius * f, uv: egui::epaint::WHITE_UV, color: c });
        }
    }
    let seg = segments as u32;
    for s in 0..seg {
        mesh.indices.extend_from_slice(&[0, 1 + s, 1 + (s + 1) % seg]);
    }
    for ring in 1..(rings.len() as u32 - 1) {
        let a0 = 1 + (ring - 1) * seg;
        let b0 = 1 + ring * seg;
        for s in 0..seg {
            let (a, a2, b, b2) = (a0 + s, a0 + (s + 1) % seg, b0 + s, b0 + (s + 1) % seg);
            mesh.indices.extend_from_slice(&[a, b, b2, a, b2, a2]);
        }
    }
    egui::Shape::mesh(mesh)
}

pub fn radial_blob(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    painter.add(radial_blob_shape(center, radius, color));
}

/// Filled circle with a diagonal two-colour gradient.
pub fn gradient_circle(painter: &Painter, center: Pos2, radius: f32, a: Color32, b: Color32) {
    let segments = 64;
    let mut mesh = Mesh::default();
    let color_at = |p: Pos2| {
        let t = ((p.x - center.x) + (p.y - center.y)) / (4.0 * radius) + 0.5;
        let t = t * t * (3.0 - 2.0 * t);
        lerp_color(a, b, t)
    };
    mesh.vertices.push(Vertex {
        pos: center,
        uv: egui::epaint::WHITE_UV,
        color: color_at(center),
    });
    for i in 0..=segments {
        let ang = i as f32 / segments as f32 * std::f32::consts::TAU;
        let p = center + Vec2::angled(ang) * radius;
        mesh.vertices.push(Vertex {
            pos: p,
            uv: egui::epaint::WHITE_UV,
            color: color_at(p),
        });
    }
    for i in 1..=segments as u32 {
        mesh.indices.extend_from_slice(&[0, i, i + 1]);
    }
    painter.add(mesh);
    // Soft anti-aliased rim.
    painter.circle_stroke(center, radius - 0.25, Stroke::new(0.75, lerp_color(a, b, 0.5)));
}

/// The Rustify mark: gradient disc with five rounded signal bars.
/// `pulse` (0..1) gently animates bar heights (used on loading / welcome screens).
pub fn draw_logo(painter: &Painter, center: Pos2, radius: f32, pulse: Option<f32>) {
    gradient_circle(painter, center, radius, BRAND_LIGHT, BRAND_DEEP);
    let s = radius * 2.0;
    let heights = [0.30, 0.56, 0.80, 0.56, 0.30];
    let bw = s * 0.085;
    let gap = s * 0.045;
    let total = 5.0 * bw + 4.0 * gap;
    let x0 = center.x - total / 2.0;
    for (i, h) in heights.iter().enumerate() {
        let mut h = *h;
        if let Some(t) = pulse {
            let phase = t * std::f32::consts::TAU + i as f32 * 0.9;
            h *= 0.82 + 0.18 * phase.sin();
        }
        let hh = s * h * 0.62;
        let x = x0 + i as f32 * (bw + gap);
        let r = Rect::from_min_max(
            Pos2::new(x, center.y - hh / 2.0),
            Pos2::new(x + bw, center.y + hh / 2.0),
        );
        painter.rect_filled(r, CornerRadius::same((bw / 2.0) as u8), Color32::WHITE);
    }
}

/// Animated "now playing" equaliser bars.
pub fn draw_equalizer(painter: &Painter, rect: Rect, color: Color32, time: f64, playing: bool) {
    let n = 3;
    let bw = rect.width() / (n as f32 * 1.8);
    for i in 0..n {
        let h = if playing {
            let t = time as f32 * (5.0 + i as f32 * 1.7) + i as f32 * 1.3;
            0.35 + 0.65 * (0.5 + 0.5 * t.sin()).powf(1.2)
        } else {
            [0.45, 0.8, 0.6][i]
        };
        let x = rect.left() + i as f32 * bw * 1.8 + bw * 0.4;
        let r = Rect::from_min_max(
            Pos2::new(x, rect.bottom() - rect.height() * h),
            Pos2::new(x + bw, rect.bottom()),
        );
        painter.rect_filled(r, CornerRadius::same(1), color);
    }
}

/// A placeholder tile for missing artwork.
pub fn draw_art_placeholder(painter: &Painter, rect: Rect, radius: u8, p: &Palette, icon: &str) {
    gradient_rect(painter, rect, p.surface_hover, p.surface, Vec2::new(1.0, 1.0));
    painter.rect_stroke(rect, radius, Stroke::new(1.0, p.border), egui::StrokeKind::Inside);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        regular(rect.height() * 0.38),
        p.text_faint,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_themes_stay_readable() {
        let bad = |c: [u8; 3]| CustomTheme { name: "x".into(), background: c, cards: c, text: c, accent: c, accent2: c };
        for c in [[255, 255, 255], [0, 0, 0], [255, 230, 0], [0, 0, 255], [128, 128, 128], [90, 0, 10]] {
            let p = Palette::custom(&bad(c));
            assert!(contrast(p.text, p.surface) >= 4.5 && contrast(p.text, p.bg) >= 4.5, "{c:?} {p:?}");
            assert!(contrast(p.accent, p.surface) >= 2.9, "{c:?}");
            let q = p.with_cover(Color32::from_rgb(c[0], c[1], c[2]));
            assert!(contrast(q.text, q.surface) >= 4.5 && contrast(q.accent, q.surface) >= 2.9, "{c:?} {q:?}");
        }
    }

    #[test]
    fn theme_codes() {
        let t = CustomTheme { name: "Θάλασσα - 2".into(), background: [1, 2, 3], cards: [4, 5, 6], text: [250, 251, 252], accent: [7, 8, 9], accent2: [10, 11, 12] };
        assert_eq!(CustomTheme::from_code(&format!(" {}\n", t.code())), Some(t));
        for junk in ["", "RUSTIFY-", "RUSTIFY-zz-x", "RUSTIFY-é00000000000000000000000000000-x", "hello"] {
            assert_eq!(CustomTheme::from_code(junk), None, "{junk}");
        }
    }
}
