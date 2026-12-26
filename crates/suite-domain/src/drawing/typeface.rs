//! The typeface a text of a drawing is set in, as its file names it: the family by name, bold,
//! italic, underlined, and how much wider its letters are than the font draws them.
//!
//! A family is looked up among the fonts of the system (the desktop loads them with the app's
//! own); one that is not there is set in the app's own font, with the same weight and slant.

use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{alignment, Point, Size, Vector};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A typeface: an empty family is the app's own font.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub family: Arc<str>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// How wide its letters are to what the font draws (1 as drawn).
    pub width: f32,
    /// How far apart the stops are a tab runs to, in ems (0: [`TAB`]).
    pub tab: f32,
    /// The colour of its letters (red, green, blue), when it has one of its own: else the ink of
    /// the drawing.
    pub color: Option<[u8; 3]>,
}

impl Default for Face {
    fn default() -> Self {
        Self { family: Arc::from(""), bold: false, italic: false, underline: false, width: 1.0, tab: 0.0, color: None }
    }
}

/// How far apart tab stops are where a text does not say (ems).
const TAB: f32 = 4.0;

/// A line's height to its em where a text does not say.
const LINE: f32 = 1.3;

impl Face {
    /// A face of a family, as drawn.
    pub fn of(family: &str) -> Self {
        Self { family: Arc::from(family.trim()), ..Self::default() }
    }

    /// Whether it says nothing: the app's own font, as drawn.
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// As an attribute of a document's text; none for a plain one.
    pub fn to_json(&self) -> Option<Value> {
        if self.is_plain() {
            return None;
        }
        let mut v = json!({});
        if !self.family.is_empty() {
            v["family"] = (&*self.family).into();
        }
        for (key, on) in [("bold", self.bold), ("italic", self.italic), ("underline", self.underline)] {
            if on {
                v[key] = true.into();
            }
        }
        if (self.width - 1.0).abs() > 1e-4 {
            v["width"] = self.width.into();
        }
        if self.tab > 0.0 {
            v["tab"] = self.tab.into();
        }
        if let Some(color) = self.color {
            v["color"] = json!(color);
        }
        Some(v)
    }

    /// From an attribute of a document's text; plain for none.
    pub fn from_json(v: Option<&Value>) -> Self {
        let Some(v) = v.filter(|v| v.is_object()) else { return Self::default() };
        let on = |key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(false);
        Self {
            family: Arc::from(v.get("family").and_then(Value::as_str).unwrap_or_default().trim()),
            bold: on("bold"),
            italic: on("italic"),
            underline: on("underline"),
            width: v.get("width").and_then(Value::as_f64).filter(|w| w.is_finite() && (0.1..=10.0).contains(w)).map_or(1.0, |w| w as f32),
            tab: v.get("tab").and_then(Value::as_f64).filter(|t| t.is_finite() && (0.0..=1000.0).contains(t)).map_or(0.0, |t| t as f32),
            color: v.get("color").and_then(Value::as_array).filter(|c| c.len() == 3).and_then(|c| Some([u8::try_from(c[0].as_u64()?).ok()?, u8::try_from(c[1].as_u64()?).ok()?, u8::try_from(c[2].as_u64()?).ok()?])),
        }
    }

    /// Whether its family is among the fonts the app can draw with (an empty one is).
    pub fn installed(&self) -> bool {
        self.family.is_empty() || family(&self.family).is_some()
    }

    /// The font to draw it with: its family when the system has it, else the app's own.
    pub fn font(&self) -> iced::Font {
        let own = openaec_ui::fonts::MEDIUM;
        let named = family(&self.family);
        iced::Font {
            family: named.map_or(own.family, iced::font::Family::Name),
            weight: match (self.bold, named) {
                (true, _) => iced::font::Weight::Bold,
                (false, Some(_)) => iced::font::Weight::Normal,
                (false, None) => own.weight,
            },
            style: if self.italic { iced::font::Style::Italic } else { iced::font::Style::Normal },
            ..own
        }
    }

    /// Distance from the baseline of the first line to the bottom of its canvas paragraph. It
    /// grows with the size, so each wording is set once in a font and not at every frame a
    /// drawing shows it.
    pub fn baseline_to_bottom(&self, content: &str, size: f32) -> f32 {
        use iced::advanced::text::Paragraph as _;
        /// The size it is measured at (pixels).
        const AT: f32 = 100.0;
        /// More wordings than this are not kept.
        const MOST: usize = 10_000;
        thread_local! {
            static KNOWN: std::cell::RefCell<HashMap<iced::Font, HashMap<String, f32>>> = std::cell::RefCell::default();
        }
        let font = self.font();
        let measure = || {
            let defaults = canvas::Text::default();
            let paragraph = iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::Text {
                content, bounds: Size::INFINITE, size: iced::Pixels(AT),
                line_height: defaults.line_height, font, align_x: defaults.align_x,
                align_y: alignment::Vertical::Bottom, shaping: defaults.shaping,
                wrapping: iced::widget::text::Wrapping::None,
            });
            paragraph.buffer().layout_runs().next().map_or(0., |line| paragraph.min_bounds().height - line.line_y) / AT
        };
        KNOWN.with_borrow_mut(|known| {
            let known = known.entry(font).or_default();
            if let Some(em) = known.get(content) {
                return *em;
            }
            if known.len() >= MOST {
                known.clear();
            }
            let em = measure();
            known.insert(content.to_string(), em);
            em
        }) * size
    }

    /// How wide `text` is at a letter size of `size`: its widest line.
    pub fn measure(&self, text: &str, size: f32) -> f32 {
        use iced::advanced::text::Paragraph as _;
        let font = self.font();
        let line = |content: &str| {
            iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::Text {
                content,
                bounds: Size::INFINITE,
                size: iced::Pixels(size),
                line_height: iced::widget::text::LineHeight::Relative(LINE),
                font,
                align_x: iced::widget::text::Alignment::Left,
                align_y: alignment::Vertical::Top,
                shaping: iced::widget::text::Shaping::Advanced,
                wrapping: iced::widget::text::Wrapping::None,
            })
            .min_bounds()
            .width
        };
        let stop = self.stop(size);
        let tabbed = |content: &str| content.split('\t').fold(None, |x: Option<f32>, piece| Some(x.map_or(0.0, |x| ((x / stop).floor() + 1.0) * stop) + if piece.is_empty() { 0.0 } else { line(piece) })).unwrap_or(0.0);
        text.lines().map(tabbed).fold(0.0, f32::max) * self.width
    }

    /// How far apart its tab stops are at a letter size of `size`, as the font draws.
    fn stop(&self, size: f32) -> f32 {
        (if self.tab > 0.0 { self.tab } else { TAB }) * size / self.width.max(0.1)
    }

    /// `text` with lines of at most `width` at a letter size of `size`: longer ones break between
    /// words, as a text box breaks them.
    pub fn wrap(&self, text: &str, size: f32, width: f32) -> String {
        let space = self.measure("a a", size) - self.measure("aa", size);
        let mut lines: Vec<String> = Vec::new();
        for paragraph in text.lines() {
            // a line with tabs is measured whole: how far a tab runs depends on what stands
            // before it, so the widths of its words do not add up
            let tabbed = paragraph.contains('\t');
            let (mut line, mut run) = (String::new(), 0.0);
            for word in paragraph.split(' ') {
                // a word may break after a hyphen in it
                for (k, piece) in word.split_inclusive('-').enumerate() {
                    let gap = if k == 0 && !line.is_empty() { space } else { 0.0 };
                    let w = if tabbed { self.measure(&format!("{line}{}{piece}", if gap > 0.0 { " " } else { "" }), size) - run - gap } else { self.measure(piece, size) };
                    if !line.is_empty() && run + gap + w > width {
                        lines.push(std::mem::take(&mut line));
                        run = 0.0;
                    } else if gap > 0.0 {
                        line.push(' ');
                        run += gap;
                    }
                    line.push_str(piece);
                    run = if tabbed { self.measure(&line, size) } else { run + w };
                }
            }
            lines.push(line);
        }
        lines.join("\n")
    }

    /// Whether `text` in this face is its letters and nothing else: no rule under it, no tabs, and
    /// its letters as wide as the font has them.
    pub fn plain(&self, text: &str) -> bool {
        !self.underline && (self.width - 1.0).abs() <= 1e-3 && !text.contains('\t')
    }

    /// Draws a text of a canvas in this face: `text` as it would be drawn, its font replaced.
    pub fn fill(&self, frame: &mut Frame, text: canvas::Text) {
        // in its own colour, as dark or light as the drawing's ink is meant to be seen
        let color = self.color.map_or(text.color, |c| iced::Color { a: text.color.a, ..iced::Color::from_rgb8(c[0], c[1], c[2]) });
        let text = canvas::Text { font: self.font(), color, ..text };
        let wide = (self.width - 1.0).abs() > 1e-3;
        if text.content.contains('\t') && text.max_width.is_infinite() {
            return self.fill_tabbed(frame, text);
        }
        if !self.underline && !wide {
            fill_text(frame, text);
            return;
        }
        let at = text.position;
        let (size, color) = (text.size.0, text.color);
        // its lines: where each starts, how long it is and where its foot lies, about `at`
        let rules: Vec<(f32, f32, f32)> = if self.underline && text.max_width.is_infinite() {
            let lead = text.line_height.to_absolute(text.size).0;
            let count = text.content.lines().count().max(1) as f32;
            let top = match text.align_y {
                alignment::Vertical::Top => 0.0,
                alignment::Vertical::Center => -lead * count / 2.0,
                alignment::Vertical::Bottom => -lead * count,
            };
            let plain = Face { width: 1.0, ..self.clone() };
            text.content
                .lines()
                .enumerate()
                .filter(|(_, l)| !l.trim().is_empty())
                .map(|(i, l)| {
                    let w = plain.measure(l, size);
                    let x = match text.align_x {
                        iced::widget::text::Alignment::Center => -w / 2.0,
                        iced::widget::text::Alignment::Right => -w,
                        _ => 0.0,
                    };
                    // the letters stand in the middle of their line; the rule lies under their feet
                    (x, w, top + lead * (i as f32 + 0.5) + size * 0.52)
                })
                .collect()
        } else {
            Vec::new()
        };
        frame.with_save(|frame| {
            frame.translate(Vector::new(at.x, at.y));
            if wide {
                frame.scale_nonuniform(Vector::new(self.width, 1.0));
            }
            fill_text(frame, canvas::Text { position: Point::ORIGIN, ..text });
            for (x, w, y) in rules {
                frame.stroke(&Path::line(Point::new(x, y), Point::new(x + w, y)), Stroke::default().with_color(color).with_width((size * 0.06).max(1.0)));
            }
        });
    }
}

impl Face {
    /// Draws a text with tabs: each line in the pieces between its tabs, each piece from the stop
    /// its tab runs to.
    fn fill_tabbed(&self, frame: &mut Frame, text: canvas::Text) {
        let size = text.size.0;
        let lead = text.line_height.to_absolute(text.size).0;
        let stop = self.stop(size);
        let plain = Face { width: 1.0, ..self.clone() };
        let count = text.content.lines().count().max(1) as f32;
        let top = match text.align_y {
            alignment::Vertical::Top => 0.0,
            alignment::Vertical::Center => -lead * count / 2.0,
            alignment::Vertical::Bottom => -lead * count,
        };
        let at = text.position;
        frame.with_save(|frame| {
            frame.translate(Vector::new(at.x, at.y));
            for (i, line) in text.content.lines().enumerate() {
                // where each piece starts, as the font draws
                let mut pieces: Vec<(f32, &str)> = Vec::new();
                let mut x = 0.0;
                for (k, piece) in line.split('\t').enumerate() {
                    if k > 0 {
                        x = ((x / stop).floor() + 1.0) * stop;
                    }
                    if !piece.is_empty() {
                        pieces.push((x, piece));
                        x += plain.measure(piece, size);
                    }
                }
                let shift = match text.align_x {
                    iced::widget::text::Alignment::Center => -x / 2.0,
                    iced::widget::text::Alignment::Right => -x,
                    _ => 0.0,
                } * self.width;
                for (x, piece) in pieces {
                    let piece = canvas::Text { content: piece.to_string(), position: Point::new(shift + x * self.width, top + lead * i as f32), align_x: iced::widget::text::Alignment::Left, align_y: alignment::Vertical::Top, ..text.clone() };
                    self.fill(frame, piece);
                }
            }
        });
    }
}

/// The size in pixels above which the letters of a drawing are filled as shapes. Up to it a letter
/// is a small picture on the graphics card, made once for each size it is written in; a drawing
/// that is zoomed in far would have pictures as large as the window made at every step, until
/// there is no room for those of the panels.
pub const LETTERS: f32 = 48.0;

/// Writes a text of a drawing: in the letters of the screen, or as shapes when it is larger than
/// [`LETTERS`].
pub fn fill_text(frame: &mut Frame, text: canvas::Text) {
    if text.size.0 > LETTERS {
        text.draw_with(|letter, color| frame.fill(&letter, color));
    } else {
        frame.fill_text(text);
    }
}

/// [`fill_text`] for a `frame` that is not turned or scaled: nothing for a text far beside it
/// ([`may_show`]).
pub fn fill_text_near(frame: &mut Frame, text: canvas::Text) {
    if may_show(frame, text.position, &text.content, text.size.0) {
        fill_text(frame, text);
    }
}

/// Whether a text at `at` may show in a `frame` that is not turned or scaled: not when it lies far
/// beside the frame. Zoomed in most texts do, and each would be set, or filled as shapes, for
/// nothing.
pub fn may_show(frame: &Frame, at: Point, wording: &str, size: f32) -> bool {
    comes_near(frame.size(), at, reach(wording, size))
}

/// Whether what lies between `points`, and as far as `reach` round them, comes within a frame's
/// size of a `frame` that is not turned or scaled.
pub fn near_frame(frame: &Frame, points: &[Point], reach: f32) -> bool {
    between_near(frame.size(), points, reach)
}

fn between_near(size: iced::Size, points: &[Point], reach: f32) -> bool {
    let near = |of: fn(&Point) -> f32, long: f32| {
        let (lo, hi) = points.iter().map(of).fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        hi + reach >= -long && lo - reach <= 2.0 * long
    };
    near(|p| p.x, size.width) && near(|p| p.y, size.height)
}

/// Whether a text at `at` comes within a layer's `size` of the layer, whichever way it is turned.
pub fn in_reach(layer: iced::Size, at: Point, wording: &str, size: f32) -> bool {
    comes_near(layer, at, reach(wording, size))
}

/// How far a text reaches from the point it is written at, at most, whichever way it is turned.
fn reach(wording: &str, size: f32) -> f32 {
    let (lines, longest) = wording.lines().fold((0, 0), |(n, most), line| (n + 1, most.max(line.chars().count() + 8 * line.matches('\t').count())));
    size * (longest as f32 * 1.2 + lines as f32 * 1.5)
}

/// Whether what reaches `reach` around `at` comes within a frame's `size` of the frame. (A frame
/// may be kept wider than it shows, its origin up to a third within it.)
fn comes_near(size: iced::Size, at: Point, reach: f32) -> bool {
    let near = |at: f32, long: f32| at + reach >= -long && at - reach <= 2.0 * long;
    near(at.x, size.width) && near(at.y, size.height)
}

/// The family and PostScript names supplied by the installed Swiss condensed face.
pub const SWISS_CONDENSED: &str = "Swis721 Cn BT";
pub const SWISS_POSTSCRIPT: &str = "Swiss721BT-RomanCondensed";

/// File supplied by the desktop installation. Verify its identity before using it.
pub fn swiss_condensed() -> Option<&'static [u8]> {
    static FILE: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    FILE.get_or_init(|| installed_ttf("swissc.ttf", SWISS_POSTSCRIPT)).as_deref()
}

pub const ARIAL_NARROW: &str = "Arial Narrow";

pub fn arial_narrow(bold: bool) -> Option<&'static [u8]> {
    static REGULAR: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    static BOLD: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    if bold {
        BOLD.get_or_init(|| installed_ttf("arialnb.ttf", "ArialNarrow-Bold")).as_deref()
    } else {
        REGULAR.get_or_init(|| installed_ttf("arialn.ttf", "ArialNarrow")).as_deref()
    }
}

pub fn calibri(bold: bool) -> Option<&'static [u8]> {
    static REGULAR: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    static BOLD: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    if bold {
        BOLD.get_or_init(|| installed_ttf("calibrib.ttf", "Calibri-Bold")).as_deref()
    } else {
        REGULAR.get_or_init(|| installed_ttf("calibri.ttf", "Calibri")).as_deref()
    }
}

/// Segoe UI upright or in italics, where the system has it.
pub fn segoe_ui_of(bold: bool, italic: bool) -> Option<&'static [u8]> {
    static ITALIC: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    if italic && !bold {
        ITALIC.get_or_init(|| installed_ttf("segoeuii.ttf", "SegoeUI-Italic")).as_deref()
    } else {
        segoe_ui(bold)
    }
}

pub fn segoe_ui(bold: bool) -> Option<&'static [u8]> {
    static REGULAR: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    static BOLD: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    if bold {
        BOLD.get_or_init(|| installed_ttf("segoeuib.ttf", "SegoeUI-Bold")).as_deref()
    } else {
        REGULAR.get_or_init(|| installed_ttf("segoeui.ttf", "SegoeUI")).as_deref()
    }
}

/// The file of the installed face of `family` nearest to the weight and slant asked for, with its
/// PostScript name, for a file that embeds the letters it is set in. None when the system lacks
/// the family, or when its file may not go into another file as it is: one without TrueType
/// outlines, one of several faces, one of all weights at once, or one its maker does not let be
/// embedded.
pub fn installed_file(family: &str, bold: bool, italic: bool) -> Option<(&'static [u8], &'static str)> {
    type Found = Option<(&'static [u8], &'static str)>;
    static KNOWN: OnceLock<Mutex<HashMap<(String, bool, bool), Found>>> = OnceLock::new();
    let named = self::family(family)?;
    let mut known = KNOWN.get_or_init(Default::default).lock().ok()?;
    let key = (named.to_string(), bold, italic);
    if let Some(found) = known.get(&key) {
        return *found;
    }
    let find = || {
        use iced::advanced::graphics::text::cosmic_text::{Stretch, Style};
        let mut fonts = iced::advanced::graphics::text::font_system().write().ok()?;
        let db = fonts.raw().db();
        let weight: u16 = if bold { 700 } else { 400 };
        let face = db
            .faces()
            .filter(|f| f.index == 0 && f.families.iter().any(|(n, _)| n == named) && (f.style != Style::Normal) == italic)
            .min_by_key(|f| (f.stretch != Stretch::Normal, f.weight.0.abs_diff(weight)))?;
        let name: String = face.post_script_name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
        let bytes = db.with_face_data(face.id, |bytes, _| may_embed(bytes).then(|| bytes.to_vec())).flatten()?;
        // (the faces a file is set in are few, and each is read once)
        (!name.is_empty()).then(|| (&*Box::leak(bytes.into_boxed_slice()), &*Box::leak(name.into_boxed_str())))
    };
    let found = find();
    known.insert(key, found);
    found
}

/// Whether a font file may be embedded whole as a TrueType font.
fn may_embed(bytes: &[u8]) -> bool {
    use ttf_parser::Permissions::{Editable, Installable, PreviewAndPrint};
    if ttf_parser::fonts_in_collection(bytes).is_some() {
        return false;
    }
    let Ok(face) = ttf_parser::Face::parse(bytes, 0) else { return false };
    face.tables().glyf.is_some() && !face.is_variable() && face.is_outline_embedding_allowed() && matches!(face.permissions(), Some(Editable | Installable | PreviewAndPrint))
}

fn installed_ttf(file: &str, postscript: &str) -> Option<Vec<u8>> {
    let path = std::path::PathBuf::from(std::env::var_os("WINDIR")?).join("Fonts").join(file);
    let bytes = std::fs::read(path).ok()?;
    let face = ttf_parser::Face::parse(&bytes, 0).ok()?;
    let matched = face.names().into_iter().any(|n| n.name_id == ttf_parser::name_id::POST_SCRIPT_NAME && n.to_string().as_deref() == Some(postscript));
    matched.then_some(bytes)
}

/// The name the fonts know a family by, when one of them is of it.
fn family(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return None;
    }
    static KNOWN: OnceLock<Mutex<HashMap<String, Option<&'static str>>>> = OnceLock::new();
    let mut known = KNOWN.get_or_init(Default::default).lock().ok()?;
    if let Some(found) = known.get(name) {
        return *found;
    }
    let found = {
        let mut fonts = iced::advanced::graphics::text::font_system().write().ok()?;
        if name.eq_ignore_ascii_case(SWISS_CONDENSED) {
            if let Some(bytes) = swiss_condensed() { fonts.load_font(std::borrow::Cow::Borrowed(bytes)); }
        }
        if name.eq_ignore_ascii_case(ARIAL_NARROW) {
            for bold in [false, true] {
                if let Some(bytes) = arial_narrow(bold) { fonts.load_font(std::borrow::Cow::Borrowed(bytes)); }
            }
        }
        if name.eq_ignore_ascii_case("Calibri") {
            for bold in [false, true] {
                if let Some(bytes) = calibri(bold) { fonts.load_font(std::borrow::Cow::Borrowed(bytes)); }
            }
        }
        if name.eq_ignore_ascii_case("Segoe UI") {
            for bold in [false, true] {
                if let Some(bytes) = segoe_ui(bold) { fonts.load_font(std::borrow::Cow::Borrowed(bytes)); }
            }
            if let Some(bytes) = segoe_ui_of(false, true) { fonts.load_font(std::borrow::Cow::Borrowed(bytes)); }
        }
        let spelled = fonts.raw().db().faces().flat_map(|f| f.families.iter()).find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(n, _)| n.clone());
        // a name lives as long as the app: the fonts of a file are few
        spelled.map(|n| &*Box::leak(n.into_boxed_str()))
    };
    known.insert(name.to_string(), found);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_text_far_beside_the_view_is_not_drawn() {
        let size = iced::Size::new(800.0, 600.0);
        let far = reach("wall 12", 100.0);
        assert!(comes_near(size, Point::new(400.0, 300.0), far));
        // one that starts beside the view and runs into it
        assert!(comes_near(size, Point::new(-300.0, 300.0), far));
        assert!(!comes_near(size, Point::new(-5000.0, 300.0), far));
        assert!(!comes_near(size, Point::new(400.0, 9000.0), far));
        // the same point, for a text long enough to reach it
        assert!(comes_near(size, Point::new(-5000.0, 300.0), reach(&"long ".repeat(12), 100.0)));
    }

    #[test]
    fn what_lies_far_beside_the_view_is_not_drawn() {
        let size = iced::Size::new(800.0, 600.0);
        let line = |a: [f32; 2], b: [f32; 2], reach: f32| between_near(size, &[Point::new(a[0], a[1]), Point::new(b[0], b[1])], reach);
        assert!(line([100.0, 100.0], [200.0, 100.0], 0.0));
        // one that runs through the view from far on either side
        assert!(line([-9000.0, 300.0], [9000.0, 300.0], 0.0));
        assert!(!line([-9000.0, 300.0], [-2000.0, 300.0], 10.0));
        assert!(line([-9000.0, 300.0], [-2000.0, 300.0], 1500.0), "its text reaches");
        assert!(!line([100.0, 4000.0], [200.0, 5000.0], 10.0));
        assert!(!line([f32::NAN, 0.0], [f32::NAN, 0.0], 10.0));
    }

    #[test]
    fn the_foot_of_a_text_grows_with_its_size() {
        let face = Face::default();
        for (text, size) in [("Kitchen", 12.0f32), ("two\nlines", 12.0), ("Kitchen", 31.0), ("Kitchen", 12.0)] {
            use iced::advanced::text::Paragraph as _;
            let defaults = canvas::Text::default();
            let set = iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::Text {
                content: text, bounds: Size::INFINITE, size: iced::Pixels(size), line_height: defaults.line_height, font: face.font(), align_x: defaults.align_x,
                align_y: alignment::Vertical::Bottom, shaping: defaults.shaping, wrapping: iced::widget::text::Wrapping::None,
            });
            let foot = set.min_bounds().height - set.buffer().layout_runs().next().unwrap().line_y;
            assert!((face.baseline_to_bottom(text, size) - foot).abs() < 0.02 * size, "{text:?} at {size}: {foot}");
        }
    }

    #[test]
    fn a_face_keeps_what_it_says_as_an_attribute() {
        assert_eq!(Face::default().to_json(), None);
        let face = Face { family: Arc::from("Arial"), bold: true, italic: false, underline: true, width: 0.8, tab: 3.5, color: Some([255, 255, 255]) };
        assert_eq!(Face::from_json(face.to_json().as_ref()), face);
        assert_eq!(Face::from_json(None), Face::default());
    }

    #[test]
    fn the_file_of_an_installed_family_is_found_by_its_name() {
        assert!(installed_file("No Such Family 12345", false, false).is_none());
        assert!(!may_embed(b"no font"));
        // the app's own face is one that may
        assert!(may_embed(crate::INTER_REGULAR));
        // (a computer without this family has nothing to find)
        let Some((upright, name)) = installed_file("arial", false, false) else { return };
        assert_eq!(name, "ArialMT");
        let (bold, name) = installed_file("Arial", true, false).expect("its bold face");
        assert!(name == "Arial-BoldMT" && bold != upright, "{name}");
    }

    #[test]
    fn a_family_the_system_lacks_is_set_in_the_apps_own() {
        let face = Face::of("No Such Family 12345");
        assert!(!face.installed());
        assert_eq!(face.font().family, openaec_ui::fonts::MEDIUM.family);
    }
}
