//! The texts of a drawing: where each line of one stands in the plane it is written in, and the
//! shapes of its letters.
//!
//! They are set in the app's own font, whatever font the drawing names (its line fonts are files
//! beside the program it was made with): the height of a capital is that of the drawing, the width
//! of a line may differ a little.

use super::super::polygon;
use acadrust::entities::mtext_format::{parse_mtext, parse_plain_text, MTextColor, MTextDocument, MTextParagraphAlignment, MTextScalar, SpanProperties};
use acadrust::entities::{AttributeDefinition, AttributeEntity, MText, MTextColumnData, MultiLeader, Text};
use acadrust::{CadDocument, Vector3};
use glam::{DMat4, DVec3};
use opencaddocument::acadrust;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::OnceLock;
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// The distance between two lines of a text of several lines, to the height of its capitals, where
/// its spacing factor is 1.
const PITCH: f64 = 5.0 / 3.0;
/// The space before the next stop of a tab, in ems.
const TAB: f64 = 2.0;

/// The font the texts are set in, with the sizes of its letters to their em.
pub(super) struct Font {
    face: Face<'static>,
    units: f64,
    /// The height of a capital.
    pub(super) capital: f64,
    /// How far the letters reach above and below their baseline.
    pub(super) above: f64,
    pub(super) below: f64,
}

pub(super) fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let face = Face::parse(crate::INTER_REGULAR, 0).expect("the app's own font");
        let units = f64::from(face.units_per_em());
        let capital = face.capital_height().map_or(0.727, |h| f64::from(h) / units);
        Font { capital, above: f64::from(face.ascender()) / units, below: -f64::from(face.descender()) / units, units, face }
    })
}

impl Font {
    fn advance(&self, letter: char) -> f64 {
        if letter == '\t' { return TAB; }
        let glyph = self.face.glyph_index(letter).unwrap_or(GlyphId(0));
        self.face.glyph_hor_advance(glyph).map_or(0.0, |a| f64::from(a) / self.units)
    }

    /// How long a text is, in ems.
    pub(super) fn length(&self, text: &str) -> f64 {
        text.chars().map(|letter| self.advance(letter)).sum()
    }
}

/// How the letters of a piece of text look.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Look {
    /// The size of their em, in units of the drawing.
    pub em: f64,
    /// How wide they are to what the font draws.
    pub width: f64,
    /// How far they lean over for each unit up.
    pub lean: f64,
    pub underline: bool,
    pub bold: bool,
    pub italic: bool,
    pub family: String,
    /// Their own colour, where the text gives them one.
    pub color: Option<MTextColor>,
}

/// A piece of a line of text in one look.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Piece {
    pub text: String,
    /// Its point on the baseline: where it starts, its middle or its end, by `align`.
    pub at: [f64; 2],
    /// 0 left, 1 middle, 2 right.
    pub align: u8,
    pub look: Look,
}

impl Piece {
    pub(super) fn length(&self) -> f64 {
        font().length(&self.text) * self.look.em * self.look.width
    }

    /// Where its first letter starts.
    pub(super) fn start(&self) -> [f64; 2] {
        [self.at[0] - self.length() * [0.0, 0.5, 1.0][usize::from(self.align.min(2))], self.at[1]]
    }
}

/// A text of the drawing, laid out.
pub(super) struct Lettering {
    pub pieces: Vec<Piece>,
    /// What it says, without its codes.
    pub plain: String,
    /// From the plane it is written in to the space its entity is in.
    pub place: DMat4,
}

/// The place of a text at `point`, its lines running along `x` in the plane square to `normal`.
fn along(point: Vector3, x: DVec3, normal: Vector3) -> Option<DMat4> {
    let z = DVec3::new(normal.x, normal.y, normal.z).normalize_or(DVec3::Z);
    let x = (x - z * x.dot(z)).try_normalize()?;
    Some(DMat4::from_cols(x.extend(0.0), z.cross(x).extend(0.0), z.extend(0.0), DVec3::new(point.x, point.y, point.z).extend(1.0)))
}

/// The family of the font a text style names, when it is one of the system.
fn family(document: &CadDocument, style: &str) -> String {
    document.text_styles.get(style).map(|style| style.true_type_font.trim().to_string()).unwrap_or_default()
}

/// A text of one line as the entities that have one write it.
struct Single<'a> {
    value: &'a str,
    style: &'a str,
    insertion: Vector3,
    alignment: Option<Vector3>,
    height: f64,
    rotation: f64,
    width: f64,
    oblique: f64,
    /// 0 left, 1 middle, 2 right, 3 between two points, 4 middle both ways, 5 stretched between two.
    across: u8,
    /// 0 baseline, 1 foot, 2 middle, 3 top.
    up: u8,
    normal: Vector3,
    flags: i16,
}

impl Single<'_> {
    fn lettering(self, document: &CadDocument) -> Option<Lettering> {
        let written = parse_plain_text(self.value);
        let plain = written.paragraphs.iter().map(|p| p.to_plain_text()).collect::<Vec<_>>().join(" ");
        if plain.trim().is_empty() || !(self.height.is_finite() && self.height > 0.0) { return None; }
        let font = font();
        let width = if self.width.is_finite() && self.width > 0.0 { self.width } else { 1.0 };
        let mut piece = Piece {
            text: plain.clone(), at: [0.0; 2], align: match self.across { 1 | 4 => 1, 2 => 2, _ => 0 },
            look: Look {
                em: self.height / font.capital, width, lean: lean(self.oblique),
                underline: written.paragraphs.iter().flat_map(|p| &p.spans).any(|s| s.properties.underline()),
                bold: false, italic: false, family: family(document, self.style), color: None,
            },
        };
        let (mut point, mut rotation) = (self.insertion, self.rotation);
        if self.across != 0 || self.up != 0 {
            let end = self.alignment.unwrap_or(self.insertion);
            let (x, y) = (end.x - point.x, end.y - point.y);
            let (between, run) = (x.hypot(y), piece.length());
            if !matches!(self.across, 3 | 5) {
                point = end;
            } else if between > 0.0 && run > 0.0 {
                rotation = y.atan2(x);
                if self.across == 3 { piece.look.em *= between / run } else { piece.look.width *= between / run }
            }
        }
        let capital = piece.look.em * font.capital;
        piece.at[1] = match (self.across, self.up) {
            (4, _) | (_, 2) => -capital / 2.0,
            (3 | 5, _) | (_, 0) => 0.0,
            (_, 1) => piece.look.em * font.below,
            _ => -capital,
        };
        let turned = DMat4::from_translation(DVec3::new(point.x, point.y, point.z)) * DMat4::from_rotation_z(rotation)
            // written backwards or upside down
            * DMat4::from_scale(DVec3::new(if self.flags & 2 != 0 { -1.0 } else { 1.0 }, if self.flags & 4 != 0 { -1.0 } else { 1.0 }, 1.0));
        Some(Lettering { pieces: vec![piece], plain, place: crate::underlay::ocs(&DMat4::IDENTITY, self.normal) * turned })
    }
}

fn lean(angle: f64) -> f64 {
    if angle.is_finite() && angle.abs() < 1.4 { angle.tan() } else { 0.0 }
}

pub(super) fn text(document: &CadDocument, t: &Text) -> Option<Lettering> {
    Single {
        value: &t.value, style: &t.style, insertion: t.insertion_point, alignment: t.alignment_point, height: t.height, rotation: t.rotation,
        width: t.width_factor, oblique: t.oblique_angle, across: t.horizontal_alignment as u8, up: t.vertical_alignment as u8, normal: t.normal, flags: t.generation_flags,
    }.lettering(document)
}

pub(super) fn attribute(document: &CadDocument, a: &AttributeEntity) -> Option<Lettering> {
    if let Some(lines) = &a.embedded_mtext { return mtext(document, lines); }
    Single {
        value: &a.value, style: &a.text_style, insertion: a.insertion_point, alignment: Some(a.alignment_point), height: a.height, rotation: a.rotation,
        width: a.width_factor, oblique: a.oblique_angle, across: a.horizontal_alignment as u8, up: a.vertical_alignment as u8, normal: a.normal, flags: a.text_generation_flags,
    }.lettering(document)
}

/// The text of an attribute that is the same wherever its block stands.
pub(super) fn definition(document: &CadDocument, a: &AttributeDefinition) -> Option<Lettering> {
    if let Some(lines) = &a.embedded_mtext { return mtext(document, lines); }
    Single {
        value: &a.default_value, style: &a.text_style, insertion: a.insertion_point, alignment: Some(a.alignment_point), height: a.height, rotation: a.rotation,
        width: a.width_factor, oblique: a.oblique_angle, across: a.horizontal_alignment as u8, up: a.vertical_alignment as u8, normal: a.normal, flags: a.text_generation_flags,
    }.lettering(document)
}

pub(super) fn mtext(document: &CadDocument, m: &MText) -> Option<Lettering> {
    let x = m.dwg_x_direction.map(|x| DVec3::new(x.x, x.y, x.z)).filter(|x| x.is_finite() && *x != DVec3::ZERO).unwrap_or_else(|| {
        crate::underlay::ocs(&DMat4::IDENTITY, m.normal).transform_vector3(DVec3::new(m.rotation.cos(), m.rotation.sin(), 0.0))
    });
    let attached = m.attachment_point as u8 - 1;
    let columns = Columns::of(&m.column_data, m.rectangle_height.unwrap_or(0.0));
    Block { value: &m.value, style: &m.style, height: m.height, width: m.rectangle_width, spacing: m.line_spacing_factor, across: attached % 3, up: attached / 3, columns }
        .lettering(document, along(m.insertion_point, x, m.normal)?)
}

/// The text at the end of a leader.
pub(super) fn leader(document: &CadDocument, m: &MultiLeader) -> Option<Lettering> {
    let c = &m.context;
    if !c.has_text_contents { return None; }
    let x = Some(DVec3::new(c.text_direction.x, c.text_direction.y, c.text_direction.z)).filter(|x| x.is_finite() && *x != DVec3::ZERO).unwrap_or(DVec3::X);
    let style = m.text_style_handle.or(c.text_style_handle).and_then(|handle| document.text_styles.iter().find(|style| style.handle == handle)).map_or("", |style| style.name.as_str());
    // (how many there are it does not tell: as many as go in its width)
    let count = ((c.text_width + c.column_gutter) / (c.column_width + c.column_gutter)).round();
    let columns = Columns::of(&MTextColumnData {
        column_type: c.column_type, column_count: if count.is_finite() { count.clamp(0.0, 1000.0) as i32 } else { 0 }, flow_reversed: c.column_flow_reversed,
        auto_height: c.column_sizes.is_empty(), width: c.column_width, gutter: c.column_gutter, heights: c.column_sizes.clone(),
    }, c.text_boundary_height);
    Block { value: &c.text_string, style, height: c.text_height, width: c.text_width, spacing: c.line_spacing_factor, across: c.text_attachment_point as u8 - 1, up: 0, columns }
        .lettering(document, along(c.text_location, x, c.text_normal)?)
}

/// The columns a text is set in, side by side.
struct Columns {
    /// How many there are at least.
    count: usize,
    width: f64,
    gutter: f64,
    /// How high each is, from the first; what does not fit goes on in the next. One without a
    /// height takes all that is left.
    heights: Vec<f64>,
    /// How high those are that have no height of their own.
    height: f64,
    /// Whether the first is the one on the right.
    reversed: bool,
}

impl Columns {
    fn of(data: &MTextColumnData, height: f64) -> Option<Self> {
        let sound = |v: f64| v.is_finite() && v > 0.0;
        if data.column_type == 0 || !sound(data.width) { return None; }
        let gutter = if sound(data.gutter) { data.gutter } else { 0.0 };
        let heights = if data.column_type == 2 && !data.auto_height { data.heights.clone() } else { Vec::new() };
        let count = usize::try_from(data.column_count).unwrap_or(0).max(heights.len()).clamp(1, 1000);
        Some(Self { count, width: data.width, gutter, heights, height, reversed: data.flow_reversed })
    }

    /// How high a column is.
    fn high(&self, column: usize) -> f64 {
        let own = if self.heights.is_empty() { self.height } else { self.heights.get(column).copied().unwrap_or(0.0) };
        if own.is_finite() && own > 0.0 { own } else { f64::INFINITY }
    }
}

/// A text of several lines within a width.
struct Block<'a> {
    value: &'a str,
    style: &'a str,
    height: f64,
    /// The width its lines are broken at; 0 for none.
    width: f64,
    spacing: f64,
    /// Which point of its box it hangs from: 0 left or top, 1 middle, 2 right or foot.
    across: u8,
    up: u8,
    columns: Option<Columns>,
}

impl Block<'_> {
    fn lettering(self, document: &CadDocument, place: DMat4) -> Option<Lettering> {
        let written = parse_mtext(self.value, true);
        let plain = written.paragraphs.iter().map(|p| p.to_plain_text()).collect::<Vec<_>>().join("\n");
        if plain.trim().is_empty() || !(self.height.is_finite() && self.height > 0.0) { return None; }
        let style = document.text_styles.get(self.style);
        let look = Look {
            em: self.height / font().capital, width: style.map(|s| s.width_factor).filter(|w| w.is_finite() && *w > 0.0).unwrap_or(1.0),
            lean: style.map_or(0.0, |s| lean(s.oblique_angle)), underline: false, bold: false, italic: false, family: family(document, self.style), color: None,
        };
        Some(Lettering { pieces: self.pieces(&written, &look), plain, place })
    }

    fn pieces(&self, written: &MTextDocument, own: &Look) -> Vec<Piece> {
        let width = self.columns.as_ref().map_or(self.width, |columns| columns.width);
        let limit = if width.is_finite() && width > 0.0 { width } else { f64::INFINITY };
        let mut lines: Vec<Line> = Vec::new();
        for paragraph in &written.paragraphs {
            let align = match paragraph.properties.alignment {
                None | Some(MTextParagraphAlignment::Default) => self.across,
                Some(MTextParagraphAlignment::Right) => 2,
                Some(MTextParagraphAlignment::Center) => 1,
                Some(_) => 0,
            };
            let fresh = || Line { pieces: Vec::new(), run: 0.0, align, em: 0.0, breaks: false };
            let mut line = Line { breaks: paragraph.starts_column, ..fresh() };
            for span in &paragraph.spans {
                let look = dressed(own, &span.properties, self.height);
                let text = span.stacking.as_ref().map_or_else(|| span.text.clone(), |stacked| stacked.to_plain_text());
                for word in text.split_inclusive(' ') {
                    let size = look.em * look.width;
                    if line.run > 0.0 && line.run + font().length(word.trim_end()) * size > limit * (1.0 + 1e-6) {
                        lines.push(std::mem::replace(&mut line, fresh()));
                    }
                    line.run += font().length(word) * size;
                    line.em = line.em.max(look.em);
                    match line.pieces.last_mut() {
                        Some((last, text)) if *last == look => text.push_str(word),
                        _ => line.pieces.push((look.clone(), word.to_string())),
                    }
                }
            }
            if line.em == 0.0 { line.em = dressed(own, &paragraph.end_properties, self.height).em; }
            lines.push(line);
        }
        // the column of each line and how far its baseline lies under the top of that
        let capital = font().capital;
        let spacing = if self.spacing.is_finite() && self.spacing > 0.0 { self.spacing } else { 1.0 };
        let (mut column, mut down) = (0, 0.0);
        let places: Vec<(usize, f64)> = lines.iter().enumerate().map(|(k, line)| {
            let next = down + PITCH * spacing * line.em * capital;
            let full = self.columns.as_ref().is_some_and(|columns| line.breaks || next > columns.high(column) * (1.0 + 1e-6));
            if k > 0 && full { column += 1; }
            down = if k == 0 || full { line.em * capital } else { next };
            (column, down)
        }).collect();
        let foot = places.iter().map(|(_, down)| *down).fold(0.0, f64::max);
        let shift = foot * f64::from(self.up.min(2)) / 2.0;
        // the lines within their box, which hangs from the point of the text
        for line in &mut lines {
            if let Some((look, text)) = line.pieces.last_mut() {
                let kept = text.trim_end().len();
                line.run -= font().length(&text[kept..]) * look.em * look.width;
                text.truncate(kept);
            }
        }
        let wide = if limit.is_finite() { limit } else { lines.iter().map(|line| line.run).fold(0.0, f64::max) };
        let part = |k: u8| f64::from(k.min(2)) / 2.0;
        let (count, step, reversed) = self.columns.as_ref().map_or((1, wide, false), |c| (c.count.max(column + 1), c.width + c.gutter, c.reversed));
        let whole = wide + (count - 1) as f64 * step;
        let mut out = Vec::new();
        for (line, (column, down)) in lines.into_iter().zip(places) {
            let place = if reversed { count - 1 - column } else { column };
            let beside = place as f64 * step;
            let at = beside + wide * part(line.align) - whole * part(self.across);
            let up = shift - down;
            if let [(look, text)] = &line.pieces[..] {
                out.push(Piece { text: text.clone(), at: [at, up], align: line.align, look: look.clone() });
                continue;
            }
            let mut x = at - line.run * f64::from(line.align.min(2)) / 2.0;
            for (look, text) in line.pieces {
                let piece = Piece { text, at: [x, up], align: 0, look };
                x += piece.length();
                out.push(piece);
            }
        }
        out.retain(|piece| !piece.text.trim().is_empty());
        out
    }
}

struct Line {
    pieces: Vec<(Look, String)>,
    /// How long it is.
    run: f64,
    align: u8,
    /// The largest of its letters.
    em: f64,
    /// Whether a new column begins with it.
    breaks: bool,
}

/// The look of a part of a text: that of the text itself with what the part changes.
fn dressed(own: &Look, part: &SpanProperties, height: f64) -> Look {
    let mut look = own.clone();
    look.em = match part.height {
        Some(MTextScalar::Factor(times)) if times > 0.0 && times.is_finite() => own.em * times,
        Some(MTextScalar::Absolute(size)) if size > 0.0 && size.is_finite() => own.em * size / height,
        _ => own.em,
    };
    if let Some(width) = part.width_factor.filter(|w| *w > 0.0 && w.is_finite()) { look.width = width; }
    if let Some(angle) = part.oblique_angle { look.lean = lean(angle.to_radians()); }
    if let Some(font) = &part.font {
        (look.bold, look.italic) = (font.bold, font.italic);
        // (a line font is a file beside the program: the app's own is taken)
        if !font.name.is_empty() { look.family = if font.name.to_ascii_lowercase().ends_with(".shx") { String::new() } else { font.name.clone() }; }
    }
    look.underline = part.underline();
    look.color = part.color_rgb.map(|(r, g, b)| MTextColor::TrueColor(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b)))
        .or(part.color).filter(|color| *color != MTextColor::None);
    look
}

/// The triangles of a letter, in ems from the start of it on the baseline.
pub(super) struct Shape {
    pub points: Vec<[f64; 2]>,
    pub triangles: Vec<[u32; 3]>,
}

/// The shapes of the letters met so far.
#[derive(Default)]
pub(super) struct Letters {
    made: HashMap<(char, bool), Rc<Shape>>,
}

/// The outlines of a letter, a round piece in as many straight ones as `pieces`.
struct Outlines {
    loops: Vec<Vec<[f64; 2]>>,
    pieces: usize,
    size: f64,
}

impl Outlines {
    fn last(&self) -> [f64; 2] { self.loops.last().and_then(|l| l.last()).copied().unwrap_or([0.0; 2]) }
    fn add(&mut self, p: [f64; 2]) {
        if let Some(outline) = self.loops.last_mut() { outline.push(p); }
    }
    fn at(&self, x: f32, y: f32) -> [f64; 2] { [f64::from(x) / self.size, f64::from(y) / self.size] }
}

impl OutlineBuilder for Outlines {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.loops.push(vec![p]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.add(p);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.last(), self.at(x1, y1), self.at(x, y));
        for k in 1..=self.pieces {
            let t = k as f64 / self.pieces as f64;
            let s = 1.0 - t;
            self.add([0, 1].map(|i| s * s * a[i] + 2.0 * s * t * b[i] + t * t * c[i]));
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, c, d) = (self.last(), self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        for k in 1..=2 * self.pieces {
            let t = k as f64 / (2 * self.pieces) as f64;
            let s = 1.0 - t;
            self.add([0, 1].map(|i| s * s * s * a[i] + 3.0 * s * s * t * b[i] + 3.0 * s * t * t * c[i] + t * t * t * d[i]));
        }
    }
    fn close(&mut self) {}
}

impl Letters {
    fn shape(&mut self, letter: char, fine: bool) -> Rc<Shape> {
        self.made.entry((letter, fine)).or_insert_with(|| {
            let font = font();
            let glyph = font.face.glyph_index(letter).unwrap_or(GlyphId(0));
            let mut outlines = Outlines { loops: Vec::new(), pieces: if fine { 3 } else { 1 }, size: font.units };
            font.face.outline_glyph(glyph, &mut outlines);
            let (points, triangles) = polygon::region(&outlines.loops);
            Rc::new(Shape { points, triangles })
        }).clone()
    }

    /// The triangles of a piece of text in the plane it is written in, round letters less so when
    /// not `fine`.
    pub(super) fn piece(&mut self, piece: &Piece, fine: bool) -> Shape {
        let look = &piece.look;
        let [mut x, y] = piece.start();
        let start = x;
        let mut out = Shape { points: Vec::new(), triangles: Vec::new() };
        for letter in piece.text.chars() {
            if !letter.is_whitespace() {
                let shape = self.shape(letter, fine);
                let first = out.points.len() as u32;
                out.points.extend(shape.points.iter().map(|p| [x + (p[0] * look.width + p[1] * look.lean) * look.em, y + p[1] * look.em]));
                out.triangles.extend(shape.triangles.iter().map(|t| t.map(|k| first + k)));
            }
            x += font().advance(letter) * look.em * look.width;
        }
        if look.underline && x > start {
            let first = out.points.len() as u32;
            let (top, foot) = (y - 0.1 * look.em, y - 0.16 * look.em);
            out.points.extend([[start, foot], [x, foot], [x, top], [start, top]]);
            out.triangles.extend([[first, first + 1, first + 2], [first, first + 2, first + 3]]);
        }
        out
    }
}
