//! A report as a PDF of A4 pages in the house style: a cover (the millimetre grid, the logo, the
//! title, a picture of the model and what the report is about), then pages that each carry the
//! logo and the title at the top over an amber line, and the page's number at the foot. The
//! pages hold headings, paragraphs, tiles of counts, pictures and tables, laid out from the top
//! down and onto the next page when one is full. A table's rows wrap their text in their
//! columns; its headings come back at the top of each page it runs onto; a row can be marked
//! with the colour of how it came out.
//!
//! The text is set in the typefaces of the house style where this computer has them and they may
//! be embedded, else in Inter, the suite's font (WinAnsi: a character outside it is `?`).
//! Pictures go in as JPEG as they are; the logo with its transparency.

use super::pdf::{literal, num_to, utf16};
use super::pdf_font::{deflate, font, push_font, win_ansi_char, Font};
use std::rc::Rc;

/// How a row came out, as its mark shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Pass,
    Warning,
    Fail,
    Neutral,
}

impl Mark {
    fn rgb(self) -> &'static str {
        match self {
            Mark::Pass => "0.118 0.478 0.235",
            Mark::Warning => ACCENT,
            Mark::Fail => "0.702 0.149 0.118",
            Mark::Neutral => "0.6 0.62 0.65",
        }
    }
}

/// A row of a table: its cells, and a mark at its start.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub cells: Vec<String>,
    pub mark: Option<Mark>,
}

/// A picture as a JPEG file and its size in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Jpeg {
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// The cover: the title, what the report is about, the lines of what it covers (label and
/// value), and a picture of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Cover {
    pub title: String,
    pub subtitle: String,
    pub facts: Vec<(String, String)>,
    pub picture: Option<Jpeg>,
}

/// The house a report is in the style of: whose name stands on it, its colours, its typefaces and
/// its logo. The suite's own when nothing is set.
///
/// The name, the colour and the logo file are set for the reports alone; what they leave open is
/// taken from the project's house style ([`House::in_style`]).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct House {
    /// The name beside the logo; empty for the suite's.
    pub company: String,
    /// The colour of the bars and lines, as `#RRGGBB`; empty for the suite's amber.
    pub accent: String,
    /// A logo file (SVG, PNG or JPEG); none for the suite's.
    pub logo: Option<std::path::PathBuf>,
    /// What the project's house style says beside those: never kept with them.
    #[serde(skip)]
    pub style: Style,
}

/// What a report takes of the project's house style; what is empty is the suite's own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Style {
    /// The logo as a data URI.
    pub logo: Option<String>,
    /// The colour behind the headings of a table, of the text and of the second text.
    pub primary: Option<[u8; 3]>,
    pub text: Option<[u8; 3]>,
    pub muted: Option<[u8; 3]>,
    /// The typefaces of running text and of headings.
    pub fonts: [String; 2],
    /// The paper its pages after the cover are printed on.
    pub letterhead: Option<bim_library::house::Letterhead>,
}

/// A colour as a PDF writes it.
fn pdf_rgb(rgb: [u8; 3]) -> String {
    rgb.map(|v| num_to(f64::from(v) / 255.0, 3)).join(" ")
}

impl House {
    /// The colour as a PDF writes it, when it reads as one.
    fn colour(&self) -> Option<String> {
        let hex = self.accent.trim().trim_start_matches('#');
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let part = |k: usize| u8::from_str_radix(&hex[2 * k..2 * k + 2], 16).ok();
        Some(pdf_rgb([part(0)?, part(1)?, part(2)?]))
    }

    /// Whether the colour typed reads as one (or is left empty).
    pub fn accent_reads(&self) -> bool {
        self.accent.trim().is_empty() || self.colour().is_some()
    }

    /// This house, what it leaves open taken from the house style of the project. What that style
    /// has as the suite's own style has it says nothing: a report without an office's style looks
    /// as the suite's reports do.
    pub fn in_style(&self, style: &bim_library::house::HouseStyle) -> House {
        let own = bim_library::house::HouseStyle::starter();
        let colour = |key: &str| style.colour(key).filter(|rgb| own.colour(key) != Some(*rgb));
        let mut house = self.clone();
        if house.company.trim().is_empty() && style.company.name != own.company.name {
            house.company = style.company.name.clone();
        }
        if house.accent.trim().is_empty() {
            // (an office that gives a primary colour and no accent has its lines in the primary)
            house.accent = colour("accent").or_else(|| colour("primary")).map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}")).unwrap_or_default();
        }
        let font = |now: &str, own: &str| if now == own { String::new() } else { now.to_string() };
        house.style = Style {
            logo: style.logo.clone(),
            primary: colour("primary"),
            text: colour("text"),
            muted: colour("muted"),
            fonts: [font(&style.fonts.text, &own.fonts.text), font(&style.fonts.heading, &own.fonts.heading)],
            letterhead: style.letterhead.clone(),
        };
        house
    }
}

/// How the pages of a report look: its colours as a PDF writes them, and the typefaces of its
/// text and of its headings.
struct Look {
    /// The name on the cover and at the foot of the pages.
    company: String,
    accent: String,
    ink: String,
    muted: String,
    /// Behind the headings of a table, and the headings on it.
    head: String,
    on_head: &'static str,
    faces: [(Font, String); 2],
}

impl Look {
    fn of(house: &House) -> Look {
        let or = |rgb: Option<[u8; 3]>, own: &str| rgb.map_or_else(|| own.to_string(), pdf_rgb);
        // white on a dark colour, black on a light one
        let light = house.style.primary.is_some_and(|[r, g, b]| 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) > 150_000);
        let face = |bold: bool| {
            let family = house.style.fonts[usize::from(bold)].as_str();
            let named = (!family.is_empty()).then(|| crate::typeface::installed_file(family, bold, false)).flatten();
            match named {
                Some((bytes, name)) => (font(bytes), name.to_string()),
                None if bold => (font(crate::INTER_SEMIBOLD), "Inter-SemiBold".to_string()),
                None => (font(crate::INTER_REGULAR), "Inter-Regular".to_string()),
            }
        };
        Look {
            company: if house.company.trim().is_empty() { "Open BIM Suite".into() } else { house.company.trim().into() },
            accent: house.colour().unwrap_or_else(|| ACCENT.to_string()),
            ink: or(house.style.text, "0.09 0.1 0.11"),
            muted: or(house.style.muted, "0.4 0.43 0.47"),
            head: or(house.style.primary, "0.11 0.12 0.13"),
            on_head: if light { "0 0 0" } else { "1 1 1" },
            faces: [face(false), face(true)],
        }
    }

    /// How wide `text` is at `size` points.
    fn measure(&self, text: &str, size: f64, bold: bool) -> f64 {
        let widths = &self.faces[usize::from(bold)].0.widths;
        text.chars().map(|c| f64::from(widths[usize::from(code(c))])).sum::<f64>() / 1000.0 * size
    }

    /// The lines `text` takes in `room` points at `size`: broken between words, a word too long
    /// for a line broken where it must.
    fn wrap(&self, text: &str, size: f64, bold: bool, room: f64) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let mut line = String::new();
            for word in paragraph.split(' ') {
                let tried = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.measure(&tried, size, bold) <= room || line.is_empty() && self.measure(word, size, bold) <= room {
                    line = tried;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                // a word longer than the line: as much of it as fits on each
                let mut rest = word.to_string();
                while self.measure(&rest, size, bold) > room && rest.chars().count() > 1 {
                    let mut cut = rest.chars().count() - 1;
                    while cut > 1 && self.measure(&rest.chars().take(cut).collect::<String>(), size, bold) > room {
                        cut -= 1;
                    }
                    lines.push(rest.chars().take(cut).collect());
                    rest = rest.chars().skip(cut).collect();
                }
                line = rest;
            }
            lines.push(line);
        }
        lines
    }
}

/// What a report holds, from the top down.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Heading(String),
    /// A smaller heading.
    Subheading(String),
    Text(String),
    /// Text in grey and smaller: who, when, how it stands.
    Note(String),
    /// Tiles of counts: each a number and what it counts, marked.
    Counts(Vec<(String, String, Mark)>),
    /// A picture as wide as the page (at most as high as `max_height` points), its caption under it.
    Picture { picture: Jpeg, caption: String, max_height: f64 },
    /// A table: its columns' shares of the width, its headings and its rows.
    Table { widths: Vec<f64>, headings: Vec<String>, rows: Vec<Row> },
    /// What follows starts a page.
    PageBreak,
}

const PAGE: (f64, f64) = (595.28, 841.89);
const LEFT: f64 = 48.0;
const TOP: f64 = 74.0;
const BOTTOM: f64 = 60.0;
const WIDTH: f64 = PAGE.0 - 2.0 * LEFT;
/// The amber of the house style.
const ACCENT: &str = "0.851 0.467 0.024";
/// Points per millimetre.
const MM: f64 = 72.0 / 25.4;

/// The WinAnsi code of a character, as the text is written; `?` for one it lacks.
fn code(c: char) -> u8 {
    (32..=255u8).find(|&b| win_ansi_char(b) == c).unwrap_or(b'?')
}

/// The room of a page for what the report says: from the left, from the top, up to the foot, and
/// how wide.
#[derive(Clone, Copy)]
struct Area {
    left: f64,
    top: f64,
    bottom: f64,
    width: f64,
}

/// The pages as they are laid out, and the pictures they show (by their place in `pictures`).
struct Pages {
    look: Rc<Look>,
    area: Area,
    done: Vec<String>,
    page: String,
    /// Where the next line goes: points down from the top of the page.
    y: f64,
    pictures: Vec<Jpeg>,
}

impl Pages {
    /// Room for `height` points more, on this page or the next; true when a page was begun.
    fn room(&mut self, height: f64) -> bool {
        if self.y + height > PAGE.1 - self.area.bottom && self.y > self.area.top + 1.0 {
            self.next();
            return true;
        }
        false
    }

    fn next(&mut self) {
        self.done.push(std::mem::take(&mut self.page));
        self.y = self.area.top;
    }

    fn text_at(&mut self, x: f64, baseline: f64, size: f64, bold: bool, gray: &str, text: &str) {
        use std::fmt::Write;
        let _ = writeln!(self.page, "BT {gray} rg /F{} {} Tf {} {} Td {} Tj ET", if bold { 2 } else { 1 }, num_to(size, 2), num_to(x, 2), num_to(baseline, 2), literal(text));
    }

    fn text(&mut self, x: f64, size: f64, bold: bool, gray: &str, text: &str) {
        let baseline = PAGE.1 - self.y - size * 0.82;
        self.text_at(x, baseline, size, bold, gray, text);
    }

    fn fill(&mut self, x: f64, height: f64, w: f64, rgb: &str) {
        use std::fmt::Write;
        let _ = writeln!(self.page, "{rgb} rg {} {} {} {} re f", num_to(x, 2), num_to(PAGE.1 - self.y - height, 2), num_to(w, 2), num_to(height, 2));
    }

    fn picture(&mut self, picture: &Jpeg, x: f64, w: f64, h: f64) {
        use std::fmt::Write;
        self.pictures.push(picture.clone());
        let n = self.pictures.len();
        let _ = writeln!(self.page, "q {} 0 0 {} {} {} cm /Im{n} Do Q", num_to(w, 2), num_to(h, 2), num_to(x, 2), num_to(PAGE.1 - self.y - h, 2));
        // a hairline round it
        let _ = writeln!(self.page, "0.8 0.82 0.85 RG 0.5 w {} {} {} {} re S", num_to(x, 2), num_to(PAGE.1 - self.y - h, 2), num_to(w, 2), num_to(h, 2));
    }

    fn lines(&mut self, lines: &[String], size: f64, bold: bool, gray: &str) {
        for line in lines {
            self.room(size * 1.4);
            self.text(self.area.left, size, bold, gray, line);
            self.y += size * 1.4;
        }
    }
}

/// A table's rows as lines per cell, the headings first and again at the top of each page.
fn table(p: &mut Pages, widths: &[f64], headings: &[String], rows: &[Row]) {
    const SIZE: f64 = 8.0;
    const LINE: f64 = SIZE * 1.35;
    const PAD: f64 = 4.0;
    const MARK: f64 = 5.0;
    let look = p.look.clone();
    let Area { left, width, .. } = p.area;
    let total: f64 = widths.iter().sum::<f64>().max(1e-9);
    let cols: Vec<f64> = widths.iter().map(|w| w / total * (width - MARK)).collect();
    let xs: Vec<f64> = cols
        .iter()
        .scan(left + MARK, |x, w| {
            let at = *x;
            *x += w;
            Some(at)
        })
        .collect();
    let cells = |texts: &[String], bold: bool| -> Vec<Vec<String>> { cols.iter().enumerate().map(|(k, w)| look.wrap(texts.get(k).map(String::as_str).unwrap_or(""), SIZE, bold, w - 2.0 * PAD)).collect() };
    let head = cells(headings, true);
    let head_height = head.iter().map(Vec::len).max().unwrap_or(1) as f64 * LINE + 2.0 * PAD;
    let draw_head = |p: &mut Pages| {
        p.fill(left, head_height, width, &look.head);
        let top = p.y;
        for (k, lines) in head.iter().enumerate() {
            p.y = top + PAD;
            for line in lines {
                p.text(xs[k] + PAD, SIZE, true, look.on_head, line);
                p.y += LINE;
            }
        }
        p.y = top + head_height;
    };
    p.room(head_height + LINE + 2.0 * PAD);
    draw_head(p);
    for (n, row) in rows.iter().enumerate() {
        let wrapped = cells(&row.cells, false);
        let height = wrapped.iter().map(Vec::len).max().unwrap_or(1) as f64 * LINE + 2.0 * PAD;
        if p.room(height) {
            draw_head(p);
        }
        if n % 2 == 1 {
            p.fill(left, height, width, "0.965 0.968 0.972");
        }
        if let Some(mark) = row.mark {
            p.fill(left, height, MARK - 1.5, mark.rgb());
        }
        let top = p.y;
        for (k, lines) in wrapped.iter().enumerate() {
            p.y = top + PAD;
            for line in lines {
                p.text(xs[k] + PAD, SIZE, false, &look.ink, line);
                p.y += LINE;
            }
        }
        p.y = top + height;
    }
    p.y += 10.0;
}

/// The cover: the millimetre grid over the page, the logo and the name of the suite, the title
/// over an amber bar, the picture of the model, and what the report covers.
fn cover(p: &mut Pages, c: &Cover, logo: Option<f64>) -> String {
    use std::fmt::Write;
    let look = p.look.clone();
    let (ink, muted) = (look.ink.as_str(), look.muted.as_str());
    let mut s = String::new();
    // the millimetre grid: every millimetre faint, every centimetre a little stronger
    let (w, h) = PAGE;
    for (step, gray, weight) in [(1.0, "0.93", 0.12), (10.0, "0.82", 0.3)] {
        let _ = writeln!(s, "{gray} G {weight} w");
        let mut x = 0.0;
        while x <= w {
            let _ = writeln!(s, "{} 0 m {} {} l", num_to(x, 2), num_to(x, 2), num_to(h, 2));
            x += step * MM;
        }
        let mut y = 0.0;
        while y <= h {
            let _ = writeln!(s, "0 {} m {} {} l", num_to(y, 2), num_to(w, 2), num_to(y, 2));
            y += step * MM;
        }
        s.push_str("S\n");
    }
    p.page = s;
    // the logo and the suite
    // a logo wider than high keeps its shape, up to four times as wide
    let wide = logo.map_or(0.0, |ratio| 34.0 * ratio.clamp(0.25, 4.0));
    if logo.is_some() {
        let _ = writeln!(p.page, "q {} 0 0 34 {} {} cm /Logo Do Q", num_to(wide, 2), num_to(LEFT, 2), num_to(h - 48.0 - 34.0, 2));
    }
    p.text_at(LEFT + (if logo.is_some() { wide + 10.0 } else { 0.0 }), h - 48.0 - 22.0, 13.0, true, ink, &look.company);
    // the title over an amber bar, white behind it so the grid does not run through
    p.y = 150.0;
    let title = look.wrap(&c.title, 30.0, true, WIDTH - 20.0);
    let sub = look.wrap(&c.subtitle, 12.0, false, WIDTH - 20.0);
    let block = title.len() as f64 * 38.0 + sub.len() as f64 * 17.0 + 26.0;
    p.fill(LEFT - 10.0, block, WIDTH + 20.0, "1 1 1");
    p.fill(LEFT - 10.0, block, 5.0, &look.accent);
    p.y += 8.0;
    for line in &title {
        p.text(LEFT + 6.0, 30.0, true, ink, line);
        p.y += 38.0;
    }
    for line in &sub {
        p.text(LEFT + 6.0, 12.0, false, muted, line);
        p.y += 17.0;
    }
    p.y = 150.0 + block + 24.0;
    // the picture of the model, as large as the page lets it be
    if let Some(picture) = &c.picture {
        let room_h = 330.0;
        let ratio = f64::from(picture.height.max(1)) / f64::from(picture.width.max(1));
        let (pw, ph) = if WIDTH * ratio <= room_h { (WIDTH, WIDTH * ratio) } else { (room_h / ratio, room_h) };
        let x = LEFT + (WIDTH - pw) / 2.0;
        p.fill(x - 6.0, ph + 12.0, pw + 12.0, "1 1 1");
        p.y += 6.0;
        p.picture(picture, x, pw, ph);
        p.y += ph + 30.0;
    }
    // what it covers
    let facts_h = c.facts.len() as f64 * 18.0 + 16.0;
    p.y = p.y.max(PAGE.1 - 70.0 - facts_h);
    p.fill(LEFT - 10.0, facts_h, WIDTH + 20.0, "1 1 1");
    p.y += 8.0;
    for (label, value) in &c.facts {
        p.text(LEFT + 6.0, 9.0, false, muted, label);
        let lines = look.wrap(value, 9.5, true, WIDTH - 140.0);
        p.text(LEFT + 130.0, 9.5, true, ink, lines.first().map(String::as_str).unwrap_or(""));
        p.y += 18.0;
    }
    std::mem::take(&mut p.page)
}

/// The logo of the house when it has one that reads: its file, else the one of the house style;
/// else the suite's.
fn logo(house: &House) -> Option<(u32, u32, Vec<u8>, Vec<u8>)> {
    let file = house.logo.as_deref().and_then(|path| logo_of(&std::fs::read(path).ok()?));
    file.or_else(|| logo_of(&crate::raster::of_data_uri(house.style.logo.as_deref()?)?)).or_else(own_logo)
}

/// A logo (an SVG, a PNG or a JPEG) as RGB and its transparency, at most 512 pixels wide or high.
fn logo_of(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>, Vec<u8>)> {
    let rgba = if image::guess_format(bytes).is_err() {
        crate::raster::svg_pixels(bytes, 512.0)?
    } else {
        let read = image::load_from_memory(bytes).ok()?;
        if read.width().max(read.height()) > 512 { read.thumbnail(512, 512).to_rgba8() } else { read.to_rgba8() }
    };
    let (w, h) = rgba.dimensions();
    let (mut rgb, mut alpha) = (Vec::with_capacity((w * h * 3) as usize), Vec::with_capacity((w * h) as usize));
    for px in rgba.pixels() {
        rgb.extend_from_slice(&px.0[..3]);
        alpha.push(px.0[3]);
    }
    Some((w, h, rgb, alpha))
}

/// The suite's logo: its SVG drawn 256 pixels wide, as RGB and its transparency.
fn own_logo() -> Option<(u32, u32, Vec<u8>, Vec<u8>)> {
    use resvg::{tiny_skia, usvg};
    const SVG: &str = include_str!("../../../../assets/logo.svg");
    const SIZE: u32 = 256;
    let tree = usvg::Tree::from_str(SVG, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(SIZE, SIZE)?;
    let size = tree.size();
    resvg::render(&tree, tiny_skia::Transform::from_scale(SIZE as f32 / size.width(), SIZE as f32 / size.height()), &mut pixmap.as_mut());
    let (mut rgb, mut alpha) = (Vec::with_capacity((SIZE * SIZE * 3) as usize), Vec::with_capacity((SIZE * SIZE) as usize));
    // the pixels come with their colour multiplied by their transparency
    for px in pixmap.pixels() {
        let c = px.demultiply();
        rgb.extend_from_slice(&[c.red(), c.green(), c.blue()]);
        alpha.push(c.alpha());
    }
    Some((SIZE, SIZE, rgb, alpha))
}

/// The report as a PDF file in the style of `house`: `title` heads each page after the cover.
pub fn report_pdf(house: &House, cover_page: &Cover, title: &str, date: &str, blocks: &[Block]) -> Vec<u8> {
    use std::fmt::Write;
    let logo = logo(house);
    let look = Rc::new(Look::of(house));
    let (ink, muted) = (look.ink.as_str(), look.muted.as_str());
    let paper = house.style.letterhead.as_ref().and_then(super::letterhead::Paper::of);
    // (the letterhead says where its text goes)
    let area = match &paper {
        Some(paper) => Area { left: paper.frame[0], top: paper.frame[1], bottom: PAGE.1 - paper.frame[1] - paper.frame[3], width: paper.frame[2] },
        None => Area { left: LEFT, top: TOP, bottom: BOTTOM, width: WIDTH },
    };
    let Area { left, width, .. } = area;
    let mut p = Pages { look: look.clone(), area, done: Vec::new(), page: String::new(), y: TOP, pictures: Vec::new() };
    let ratio = logo.as_ref().map(|l| f64::from(l.0) / f64::from(l.1.max(1)));
    let accent = look.accent.as_str();
    let first = cover(&mut p, cover_page, ratio);
    p.done.push(first);
    p.y = p.area.top;
    for block in blocks {
        match block {
            Block::Heading(text) => {
                p.y += 8.0;
                p.room(16.0 * 1.4 + 50.0);
                let top = p.y;
                p.fill(left, 13.0, 4.0, accent);
                p.y = top - 1.0;
                for line in look.wrap(text, 15.0, true, width - 12.0) {
                    p.text(left + 11.0, 15.0, true, ink, &line);
                    p.y += 15.0 * 1.4;
                }
                p.y += 4.0;
            }
            Block::Subheading(text) => {
                p.y += 6.0;
                p.room(11.0 * 1.4 + 40.0);
                p.lines(&look.wrap(text, 11.0, true, width), 11.0, true, ink);
                p.y += 2.0;
            }
            Block::Text(text) => {
                p.lines(&look.wrap(text, 9.5, false, width), 9.5, false, ink);
                p.y += 4.0;
            }
            Block::Note(text) => {
                p.lines(&look.wrap(text, 8.5, false, width), 8.5, false, muted);
                p.y += 3.0;
            }
            Block::Counts(tiles) => {
                let n = tiles.len().max(1) as f64;
                let w = (width - 8.0 * (n - 1.0)) / n;
                p.room(50.0);
                let top = p.y;
                for (k, (number, what, mark)) in tiles.iter().enumerate() {
                    let x = left + k as f64 * (w + 8.0);
                    p.y = top;
                    p.fill(x, 46.0, w, "0.955 0.958 0.962");
                    p.fill(x, 46.0, 3.0, mark.rgb());
                    p.y = top + 7.0;
                    p.text(x + 11.0, 17.0, true, ink, number);
                    p.y = top + 29.0;
                    p.text(x + 11.0, 8.0, false, muted, what);
                }
                p.y = top + 58.0;
            }
            Block::Picture { picture, caption, max_height } => {
                let ratio = f64::from(picture.height.max(1)) / f64::from(picture.width.max(1));
                let (w, h) = if width * ratio <= *max_height { (width, width * ratio) } else { (max_height / ratio, *max_height) };
                p.room(h + 20.0);
                p.picture(picture, left, w, h);
                p.y += h + 3.0;
                if !caption.is_empty() {
                    p.lines(&look.wrap(caption, 8.0, false, width), 8.0, false, muted);
                }
                p.y += 6.0;
            }
            Block::Table { widths, headings, rows } => table(&mut p, widths, headings, rows),
            Block::PageBreak => {
                if p.y > p.area.top + 1.0 {
                    p.next();
                }
            }
        }
    }
    if !p.page.is_empty() {
        let last = std::mem::take(&mut p.page);
        p.done.push(last);
    }
    let count = p.done.len();
    // each page after the cover: the logo and the title at the top over the amber line, the date
    // at the right; at the foot the page's number
    let streams: Vec<String> = p
        .done
        .iter()
        .enumerate()
        .map(|(k, body)| {
            let mut s = String::new();
            if k > 0 && paper.is_some() {
                let _ = writeln!(s, "q /{} Do Q", super::letterhead::NAME);
            } else if k > 0 {
                let top = PAGE.1 - 40.0;
                let wide = ratio.map_or(0.0, |r| 16.0 * r.clamp(0.25, 4.0));
                if logo.is_some() {
                    let _ = writeln!(s, "q {} 0 0 16 {} {} cm /Logo Do Q", num_to(wide, 2), num_to(left, 2), num_to(top - 3.0, 2));
                }
                let x = left + if logo.is_some() { wide + 6.0 } else { 0.0 };
                let _ = writeln!(s, "BT {ink} rg /F2 9 Tf {} {} Td {} Tj ET", num_to(x, 2), num_to(top + 2.0, 2), literal(title));
                let _ = writeln!(s, "BT {muted} rg /F1 8 Tf {} {} Td {} Tj ET", num_to(PAGE.0 - left - look.measure(date, 8.0, false), 2), num_to(top + 2.0, 2), literal(date));
                let _ = writeln!(s, "{accent} rg {} {} {} 1.5 re f", num_to(left, 2), num_to(top - 9.0, 2), num_to(width, 2));
            }
            s.push_str(body);
            // (the cover has the margins of the suite, whatever the letterhead asks)
            let (left, right) = if k == 0 { (LEFT, PAGE.0 - LEFT) } else { (left, left + width) };
            let foot = format!("{} / {count}", k + 1);
            let _ = writeln!(s, "BT {muted} rg /F1 8 Tf {} 30 Td {} Tj ET", num_to(right - look.measure(&foot, 8.0, false), 2), literal(&foot));
            if k > 0 {
                // the letterhead has the office's name; what the report is stands here then
                let said = if paper.is_some() { format!("{title} · {date}") } else { look.company.clone() };
                let _ = writeln!(s, "BT {muted} rg /F1 8 Tf {} 30 Td {} Tj ET", num_to(left, 2), literal(&said));
            }
            s
        })
        .collect();
    // the objects: 1 catalog, 2 pages, 3–8 the two fonts (font, descriptor, file each),
    // 9 information, 10–11 the logo and its transparency, then the pictures, then each page and
    // its contents
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let pictures_from = 12;
    let pages_from = pictures_from + p.pictures.len();
    let kids: Vec<String> = (0..count).map(|k| format!("{} 0 R", pages_from + 2 * k)).collect();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {count} >>", kids.join(" ")).into_bytes());
    for (k, (f, name)) in look.faces.iter().enumerate() {
        push_font(&mut objects, f, name, if k == 0 { 80 } else { 120 });
    }
    objects.push(format!("<< /Title {} /Producer (Open BIM Suite) >>", utf16(title)).into_bytes());
    let image = |w: u32, h: u32, color: &str, filter: &str, extra: &str, bytes: &[u8]| -> Vec<u8> {
        let mut o = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {color} /BitsPerComponent 8 /Filter {filter}{extra} /Length {} >>\nstream\n", bytes.len()).into_bytes();
        o.extend_from_slice(bytes);
        o.extend_from_slice(b"\nendstream");
        o
    };
    match &logo {
        Some((w, h, rgb, alpha)) => {
            objects.push(image(*w, *h, "/DeviceRGB", "/FlateDecode", " /SMask 11 0 R", &deflate(rgb)));
            objects.push(image(*w, *h, "/DeviceGray", "/FlateDecode", "", &deflate(alpha)));
        }
        None => {
            objects.push(image(1, 1, "/DeviceRGB", "/FlateDecode", "", &deflate(&[255, 255, 255])));
            objects.push(image(1, 1, "/DeviceGray", "/FlateDecode", "", &deflate(&[255])));
        }
    }
    for picture in &p.pictures {
        objects.push(image(picture.width, picture.height, "/DeviceRGB", "/DCTDecode", "", &picture.bytes));
    }
    let xobjects: String = std::iter::once("/Logo 10 0 R".to_string()).chain((0..p.pictures.len()).map(|k| format!("/Im{} {} 0 R", k + 1, pictures_from + k))).collect::<Vec<_>>().join(" ");
    for (k, stream) in streams.iter().enumerate() {
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {} 0 R /Resources << /Font << /F1 3 0 R /F2 6 0 R >> /XObject << {xobjects} >> >> >>",
                num_to(PAGE.0, 2),
                num_to(PAGE.1, 2),
                pages_from + 2 * k + 1
            )
            .into_bytes(),
        );
        let packed = deflate(stream.as_bytes());
        let mut o = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", packed.len()).into_bytes();
        o.extend_from_slice(&packed);
        o.extend_from_slice(b"\nendstream");
        objects.push(o);
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = write!(tail, "{offset:010} 00000 n \n");
    }
    let _ = write!(tail, "trailer\n<< /Size {} /Root 1 0 R /Info 9 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1);
    out.extend_from_slice(tail.as_bytes());
    match paper {
        Some(paper) => paper.under(out, PAGE),
        None => out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inflate(bytes: &[u8]) -> String {
        use std::io::Read;
        let mut s = String::new();
        let mut z = flate2::read::ZlibDecoder::new(bytes);
        let mut raw = Vec::new();
        let _ = z.read_to_end(&mut raw);
        s.extend(raw.iter().map(|&b| b as char));
        s
    }

    /// The page contents of a PDF this module wrote, unpacked.
    fn contents(pdf: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = 0;
        let marker = b"/Filter /FlateDecode >>\nstream\n";
        while let Some(k) = pdf[at..].windows(marker.len()).position(|w| w == marker) {
            let start = at + k + marker.len();
            let end = start + pdf[start..].windows(10).position(|w| w == b"\nendstream").unwrap_or(0);
            out.push(inflate(&pdf[start..end]));
            at = end;
        }
        out
    }

    fn cover() -> Cover {
        Cover { title: "Controle- en clashrapport".into(), subtitle: "1234 School".into(), facts: vec![("Datum".into(), "2026-11-14".into())], picture: Some(Jpeg { bytes: vec![0xFF, 0xD8, 0xFF, 0xD9], width: 400, height: 300 }) }
    }

    #[test]
    fn a_long_table_runs_onto_more_pages_and_each_page_is_numbered() {
        let rows: Vec<Row> = (0..200).map(|k| Row { cells: vec![format!("Wand {k}"), "De deur is 800 mm breed, minder dan 850 mm".into()], mark: Some(if k % 2 == 0 { Mark::Fail } else { Mark::Pass }) }).collect();
        let blocks = [
            Block::Counts(vec![("5".into(), "geslaagd".into(), Mark::Pass), ("2".into(), "waarschuwingen".into(), Mark::Warning)]),
            Block::Heading("Bevindingen".into()),
            Block::Table { widths: vec![1.0, 3.0], headings: vec!["Element".into(), "Waarom".into()], rows },
        ];
        let bytes = report_pdf(&House::default(), &cover(), "Controlerapport", "2026-11-14", &blocks);
        let s: String = bytes.iter().map(|&b| b as char).collect();
        assert!(s.starts_with("%PDF-1.4") && s.trim_end().ends_with("%%EOF"));
        let pages = s.matches("/Type /Page /Parent").count();
        assert!(pages >= 4, "{pages} pages");
        assert!(s.contains(&format!("/Count {pages}")));
        let pages_text = contents(&bytes);
        // the cover has the grid, the title and the picture; the last page its number
        assert!(pages_text.iter().any(|c| c.contains("(Controle- en clashrapport)") && c.contains("/Im1 Do")), "the cover");
        assert!(pages_text.iter().any(|c| c.contains(&format!("({pages} / {pages})"))), "the last page's foot");
        // the headings come back on each page the table runs onto
        assert!(pages_text.iter().filter(|c| c.contains("(Waarom)")).count() >= pages - 2);
        // the house font is in it
        assert!(s.contains("/BaseFont /Inter-Regular") && s.contains("/FontFile2"));
    }

    #[test]
    fn text_wraps_between_words_and_a_long_word_where_it_must() {
        let look = Look::of(&House::default());
        let lines = look.wrap("een twee drie vier vijf zes zeven acht", 10.0, false, 60.0);
        assert!(lines.len() > 2 && lines.iter().all(|l| look.measure(l, 10.0, false) <= 60.0), "{lines:?}");
        let long = look.wrap("Basic Wall:NLRS_21_WA_CLT_100_zonder_spaties_heel_lang", 10.0, false, 80.0);
        assert!(long.len() > 1 && long.iter().all(|l| look.measure(l, 10.0, false) <= 80.0 + 1e-6), "{long:?}");
        assert_eq!(long.concat(), "Basic Wall:NLRS_21_WA_CLT_100_zonder_spaties_heel_lang".replace(' ', ""));
    }

    #[test]
    fn the_house_font_gives_its_own_widths() {
        let look = Look::of(&House::default());
        assert!(look.measure("W", 10.0, false) > look.measure("i", 10.0, false));
        assert!(look.measure("Wand", 10.0, true) >= look.measure("Wand", 10.0, false));
        assert_eq!(code('€'), 0x80);
        assert_eq!(code('é'), 0xE9);
        assert!(logo(&House::default()).is_some(), "the logo reads out of its SVG");
        // a house of its own: its colour when it reads as one
        assert_eq!(House { accent: "#0055AA".into(), ..House::default() }.colour().as_deref(), Some("0 0.333 0.667"));
        assert!(House { accent: "blauw".into(), ..House::default() }.colour().is_none() && !House { accent: "blauw".into(), ..House::default() }.accent_reads());
    }

    #[test]
    fn a_report_follows_the_house_style_where_nothing_is_set_for_the_reports() {
        use bim_library::house::HouseStyle;
        // the suite's own style says nothing: the report looks as it always did
        assert_eq!(House::default().in_style(&HouseStyle::starter()), House::default());
        let mut style = HouseStyle::starter();
        style.company.name = "Office".into();
        for (key, rgb) in [("primary", [0x40, 0x12, 0x4A]), ("accent", [0x00, 0x55, 0xAA]), ("text", [0x10, 0x20, 0x30])] {
            style.colours.iter_mut().find(|c| c.key == key).unwrap().rgb = rgb;
        }
        let house = House::default().in_style(&style);
        assert_eq!((house.company.as_str(), house.accent.as_str(), house.style.primary, house.style.muted), ("Office", "#0055AA", Some([0x40, 0x12, 0x4A]), None));
        let table = [Block::Heading("Rules".into()), Block::Table { widths: vec![1.0], headings: vec!["Rule".into()], rows: vec![Row { cells: vec!["Wall".into()], mark: None }] }];
        let text = contents(&report_pdf(&house, &cover(), "Report", "2026-12-24", &table)).join("\n");
        assert!(text.contains("(Office)") && !text.contains("(Open BIM Suite)"), "the office's name on the cover and at the foot");
        assert!(text.contains("0 0.333 0.667 rg") && text.contains("0.251 0.071 0.29 rg") && text.contains("0.063 0.125 0.188 rg"), "its accent, primary and text colours");
        // what is set for the reports themselves goes before it
        let own = House { company: "Other".into(), accent: "#FF0000".into(), ..House::default() }.in_style(&style);
        assert_eq!((own.company.as_str(), own.accent.as_str()), ("Other", "#FF0000"));
        // an office with a primary colour alone has its lines in that
        style.colours.iter_mut().find(|c| c.key == "accent").unwrap().rgb = HouseStyle::starter().colour("accent").unwrap();
        assert_eq!(House::default().in_style(&style).accent, "#40124A");
    }

    #[test]
    fn a_report_is_printed_on_the_letterhead_of_the_house_style() {
        use bim_library::house::HouseStyle;
        use base64::{engine::general_purpose::STANDARD, Engine};
        use lopdf::{dictionary, Document, Object, Stream};
        // a letterhead of two pages, of which the first is meant, its size named by the pages above it
        let mut file = Document::with_version("1.5");
        let pages = file.new_object_id();
        let page = |file: &mut Document, drawn: &str| {
            let contents = file.add_object(Stream::new(dictionary! {}, drawn.as_bytes().to_vec()));
            Object::Reference(file.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "Contents" => contents }))
        };
        let kids = vec![page(&mut file, "1 0 0 rg 10 20 30 40 re f"), page(&mut file, "0 1 0 rg 1 2 3 4 re f")];
        let size: Vec<Object> = vec![0.into(), 0.into(), 595.into(), 842.into()];
        file.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 2, "MediaBox" => size }));
        let catalog = file.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        file.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        file.save_to(&mut bytes).unwrap();
        let mut style = HouseStyle::starter();
        style.letterhead = Some(bim_library::house::Letterhead { pdf: format!("data:application/pdf;base64,{}", STANDARD.encode(&bytes)), frame: [90.0, 40.0, 400.0, 700.0] });
        let blocks: Vec<Block> = (0..120).map(|k| Block::Text(format!("Line {k}"))).collect();
        let front = Cover { title: "A report".into(), subtitle: String::new(), facts: Vec::new(), picture: None };
        let made = |style: &HouseStyle| Document::load_mem(&report_pdf(&House::default().in_style(style), &front, "A report", "1 May", &blocks)).unwrap();
        let report = made(&style);
        let said: Vec<String> = report.page_iter().map(|page| String::from_utf8_lossy(&report.get_page_content(page)).into_owned()).collect();
        assert!(said.len() > 2);
        // under every page but the cover, and in place of the suite's own head
        assert_eq!(said.iter().map(|s| s.contains("/Letterhead Do")).collect::<Vec<_>>(), (0..said.len()).map(|k| k > 0).collect::<Vec<_>>());
        assert!(!said[1].contains("/Logo Do") && said[1].contains(" 90 "), "{}", said[1]);
        // the first page of the letterhead is in the file once, the second is not
        let drawn: Vec<String> = report.objects.values().filter_map(|o| o.as_stream().ok()).filter_map(|s| s.decompressed_content().ok().or_else(|| Some(s.content.clone()))).map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
        assert_eq!((drawn.iter().filter(|s| s.contains("10 20 30 40 re")).count(), drawn.iter().filter(|s| s.contains("1 2 3 4 re")).count()), (1, 0));
        // one that does not read leaves the report as the suite makes it
        style.letterhead = Some(bim_library::house::Letterhead { pdf: "data:application/pdf;base64,AAAA".into(), frame: [90.0, 40.0, 400.0, 700.0] });
        let plain = made(&style);
        let second = plain.page_iter().nth(1).unwrap();
        assert!(String::from_utf8_lossy(&plain.get_page_content(second)).contains("/Logo Do"));
    }

    #[test]
    fn a_report_carries_the_logo_of_the_house_style() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let own = |uri: String| logo(&House { style: Style { logo: Some(uri), ..Style::default() }, ..House::default() }).map(|l| (l.0, l.1));
        let png = include_bytes!("../../../../assets/icons/128x128.png");
        assert_eq!(own(format!("data:image/png;base64,{}", STANDARD.encode(png))), Some((128, 128)));
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="red"/></svg>"#;
        assert_eq!(own(format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg))), Some((512, 256)));
        // one that does not read leaves the suite's
        assert_eq!(own("data:image/png;base64,AAAA".into()), Some((256, 256)));
    }
}
