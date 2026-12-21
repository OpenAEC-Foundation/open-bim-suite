//! The small pictures of the type selector: one tile per type, drawn from what the type holds,
//! and one sign per category.
//!
//! - A wall's, floor's, roof's or ceiling's build-up: its layers side by side, each as thick as
//!   it is and in its material's colour.
//! - A linear type or a profile of the steel table: its section's outline.
//! - A door, a window, a stair, an object, a system, a run of a service, a dimension, a text, a
//!   line, a section mark, a grid line: a sign of what it is.
//!
//! A tile is an SVG of 48 by 48, drawn in the text colour of the pane so it reads on light and
//! dark alike; a build-up keeps the colours of its materials.

use crate::app::App;
use crate::theme::Palette;
use bim_core::ProfileDef;
use iced::widget::{container, svg};
use iced::{Color, Element as Widget};

/// `#rrggbb` of `c`.
fn hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn svg_of(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#)
}

/// The layers of build-up `id`, side by side across the tile (outside on the left).
fn buildup(app: &App, id: &str, ink: &str) -> Option<String> {
    let b = app.library.buildup(id)?;
    let total: f64 = b.layers.iter().map(|l| l.thickness).sum();
    if b.layers.is_empty() || total <= 0.0 {
        return None;
    }
    // as thick as it is: 500 mm fills the tile, a thin one keeps a band that can be seen
    let span = (total / 0.5 * 40.0).clamp(6.0, 40.0);
    let standing = b.role == bim_library::Role::Wall;
    let mut at = 24.0 - span / 2.0;
    let mut body = String::new();
    for layer in &b.layers {
        let w = (layer.thickness / total * span).max(1.0);
        let [r, g, bl] = app.library.material(&layer.material).map_or([190, 190, 190], |m| m.colour);
        // a wall seen from above, outside on the left; a floor, roof or ceiling seen in section, top up
        let (x, y, width, height) = if standing { (at, 4.0, w, 40.0) } else { (4.0, at, 40.0, w) };
        body.push_str(&format!(r#"<rect x="{x:.2}" y="{y:.2}" width="{width:.2}" height="{height:.2}" fill="rgb({r},{g},{bl})" stroke="{ink}" stroke-width="0.5"/>"#));
        at += w;
    }
    let (x, y, width, height) = if standing { (24.0 - span / 2.0, 4.0, span, 40.0) } else { (4.0, 24.0 - span / 2.0, 40.0, span) };
    body.push_str(&format!(r#"<rect x="{x:.2}" y="{y:.2}" width="{width:.2}" height="{height:.2}" stroke="{ink}" stroke-width="1.2"/>"#));
    Some(svg_of(&body))
}

/// The outline of `profile`, fitted in the tile.
fn section(profile: &ProfileDef, ink: &str) -> Option<String> {
    let profile = profile.profile().ok()?;
    let outer = profile.outer();
    let (lo, hi) = outer.iter().fold((glam::DVec2::splat(f64::MAX), glam::DVec2::splat(f64::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let size = hi - lo;
    let scale = 36.0 / size.x.max(size.y).max(1e-9);
    let centre = (lo + hi) / 2.0;
    let ring = |points: &[glam::DVec2]| {
        let mut d = String::new();
        for (k, p) in points.iter().enumerate() {
            let q = (*p - centre) * scale;
            d.push_str(&format!("{}{:.2} {:.2} ", if k == 0 { "M" } else { "L" }, 24.0 + q.x, 24.0 - q.y));
        }
        d + "Z "
    };
    let mut d = ring(outer);
    for hole in profile.holes() {
        d.push_str(&ring(hole));
    }
    Some(svg_of(&format!(r#"<path d="{d}" fill="{ink}" fill-opacity="0.35" fill-rule="evenodd" stroke="{ink}" stroke-width="1.2"/>"#)))
}

/// The sign of `category` (a category key of the selector), drawn in `ink`.
fn sign(category: &str, ink: &str) -> String {
    let s = |body: &str| svg_of(&body.replace("INK", ink));
    match category {
        "Door" => s(r#"<path d="M10 42V8h20v34" stroke="INK" stroke-width="1.6"/><path d="M10 42h28" stroke="INK" stroke-width="1.6"/><path d="M30 42A20 20 0 0 0 10 22" stroke="INK" stroke-width="1" stroke-dasharray="2 2"/><circle cx="26" cy="26" r="1.4" fill="INK"/>"#),
        "Window" => s(r#"<rect x="8" y="8" width="32" height="32" stroke="INK" stroke-width="1.6"/><path d="M24 8v32M8 24h32" stroke="INK" stroke-width="1.2"/><path d="M12 12l8 8" stroke="INK" stroke-width="0.8" stroke-opacity="0.6"/>"#),
        "Stair" => s(r#"<path d="M6 42h8v-8h8v-8h8v-8h8v-8h4" stroke="INK" stroke-width="1.6"/><path d="M6 42h36V10" stroke="INK" stroke-width="0.8" stroke-opacity="0.5"/>"#),
        "dimension" => s(r#"<path d="M8 16v20M40 16v20" stroke="INK" stroke-width="1"/><path d="M8 30h32" stroke="INK" stroke-width="1.4"/><path d="M5 33l6-6M37 33l6-6" stroke="INK" stroke-width="1.6"/><path d="M18 22h12" stroke="INK" stroke-width="2.4" stroke-opacity="0.7"/>"#),
        "text" => s(r#"<path d="M10 38L19 12h2l9 26M13 30h14" stroke="INK" stroke-width="2"/><path d="M34 38V24M34 28c0-4 6-4 6 0v10" stroke="INK" stroke-width="1.8"/>"#),
        "line" => s(r#"<path d="M6 34L42 14" stroke="INK" stroke-width="2"/><circle cx="6" cy="34" r="2" fill="INK"/><circle cx="42" cy="14" r="2" fill="INK"/>"#),
        "section" => s(r#"<path d="M24 6v36" stroke="INK" stroke-width="1.4" stroke-dasharray="6 3 1.5 3"/><circle cx="24" cy="9" r="5" stroke="INK" stroke-width="1.4"/><path d="M29 9h9l-4-4" stroke="INK" stroke-width="1.4"/><circle cx="24" cy="39" r="5" stroke="INK" stroke-width="1.4"/><path d="M29 39h9l-4 4" stroke="INK" stroke-width="1.4"/>"#),
        "grid" => s(r#"<circle cx="24" cy="10" r="7" stroke="INK" stroke-width="1.6"/><text x="24" y="13.5" font-size="10" font-family="sans-serif" text-anchor="middle" fill="INK">A</text><path d="M24 17v27" stroke="INK" stroke-width="1.2" stroke-dasharray="8 3 1.5 3"/>"#),
        "lying" => s(r#"<path d="M6 30l18-10 18 10-18 10z" stroke="INK" stroke-width="1.4" fill="INK" fill-opacity="0.15"/><path d="M15 25l18 10M24 20l18 10M6 30l18 10" stroke="INK" stroke-width="0.9"/>"#),
        "standing" => s(r#"<rect x="8" y="6" width="32" height="36" stroke="INK" stroke-width="1.6"/><path d="M8 18h32M8 30h32M24 6v36" stroke="INK" stroke-width="1"/><rect x="10" y="8" width="12" height="8" fill="INK" fill-opacity="0.15"/>"#),
        "Object" => s(r#"<path d="M24 6l16 9v18l-16 9-16-9V15z" stroke="INK" stroke-width="1.6"/><path d="M8 15l16 9 16-9M24 24v18" stroke="INK" stroke-width="1"/>"#),
        "Wall" | "Floor" | "Roof" | "Ceiling" | "Slab" => s(r#"<rect x="6" y="6" width="36" height="36" stroke="INK" stroke-width="1.4" fill="INK" fill-opacity="0.12"/><path d="M6 18l12-12M6 30L30 6M6 42L42 6M18 42l24-24M30 42l12-12" stroke="INK" stroke-width="0.7" stroke-opacity="0.6"/>"#),
        // a run of a service (its key is "<carrier>/<section>"), else a member
        c if c.contains('/') => s(r#"<circle cx="24" cy="24" r="15" stroke="INK" stroke-width="1.6"/><circle cx="24" cy="24" r="12" stroke="INK" stroke-width="0.8"/><path d="M14 24h20M28 19l6 5-6 5" stroke="INK" stroke-width="1.2"/>"#),
        _ => s(r#"<path d="M10 8h28v6H27v20h11v6H10v-6h11V14H10z" stroke="INK" stroke-width="1.4" fill="INK" fill-opacity="0.2"/>"#),
    }
}

/// The tile of type `id` of `category`: what the type holds when the library knows it, else the
/// sign of the category. `None` for no type: the tile is left empty.
pub fn glyph(app: &App, p: Palette, category: &str, id: Option<&str>) -> String {
    let ink = hex(p.text_secondary);
    let Some(id) = id else { return sign(category, &ink) };
    if let Some(drawn) = buildup(app, id, &ink) {
        return drawn;
    }
    let profile = ProfileDef::steel(id).or_else(|| suite_app::app::type_follow::linear_profile(&app.library, id));
    if let Some(drawn) = profile.as_ref().and_then(|profile| section(profile, &ink)) {
        return drawn;
    }
    sign(category, &ink)
}

/// The sign of `category` alone (for the head of the selector), in the accent colour.
pub fn category_sign(p: Palette, category: &str) -> String {
    sign(category, &hex(p.accent))
}

/// `source` as a tile of `size` pixels, in a frame.
pub fn tile<'a, M: 'a>(p: Palette, source: String, size: f32) -> Widget<'a, M> {
    let picture = svg(svg::Handle::from_memory(source.into_bytes())).width(size).height(size);
    container(picture)
        .padding(2)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(p.bg)),
            border: iced::border::rounded(3).color(p.border).width(1),
            ..container::Style::default()
        })
        .into()
}

/// A small line sign of the selector's controls, in `ink`: "chevron", "check", "edit", "copy",
/// "delete", "make", "search".
pub fn control(name: &str, ink: Color) -> String {
    let body = match name {
        "chevron" => r#"<path d="M14 19l10 10 10-10" stroke="INK" stroke-width="3"/>"#,
        "check" => r#"<path d="M11 25l9 9 17-19" stroke="INK" stroke-width="3.5"/>"#,
        "edit" => r#"<path d="M30 9l9 9-21 21H9v-9z" stroke="INK" stroke-width="2.8"/><path d="M26 13l9 9" stroke="INK" stroke-width="2.8"/>"#,
        "copy" => r#"<rect x="16" y="16" width="23" height="23" rx="3" stroke="INK" stroke-width="2.8"/><path d="M32 16v-4a3 3 0 0 0-3-3H12a3 3 0 0 0-3 3v17a3 3 0 0 0 3 3h4" stroke="INK" stroke-width="2.8"/>"#,
        "delete" => r#"<path d="M9 13h30M19 13V9h10v4M13 13l2 26h18l2-26" stroke="INK" stroke-width="2.8"/>"#,
        "make" => r#"<path d="M24 10v28M10 24h28" stroke="INK" stroke-width="3"/>"#,
        _ => r#"<circle cx="21" cy="21" r="11" stroke="INK" stroke-width="3"/><path d="M29 29l10 10" stroke="INK" stroke-width="3"/>"#,
    };
    svg_of(&body.replace("INK", &hex(ink)))
}

/// `source` as a bare sign of `size` pixels.
pub fn mark<'a, M: 'a>(source: String, size: f32) -> Widget<'a, M> {
    svg(svg::Handle::from_memory(source.into_bytes())).width(size).height(size).into()
}
