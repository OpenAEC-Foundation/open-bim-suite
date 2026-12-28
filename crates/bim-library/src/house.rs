//! A house style: how an office's drawings and documents look, as an object of its own that is
//! saved and taken to another project.
//!
//! A house style says how things look in general: who the office is, its logo, its colours and
//! its typefaces, the sheet formats it draws on, its title block and how it writes dimensions.
//! It names the drawing standard it follows ([`crate::drawing::Standard`]), which holds the
//! pens, the line styles and the text styles, and the hatch standard; what a drawing of a kind
//! shows is that standard's, not the house style's. Kept for other projects or saved by itself it
//! carries both ([`carried`]).
//!
//! - A colour has a role (`primary`, `accent`, `text`, ...) that sheets and reports ask for; an
//!   office adds colours of its own under other keys.
//! - A sheet format is a paper size with its margins; the title block lies in the lower right
//!   corner of the drawing area, inside the margins.
//! - The title block is rows of cells, each a field of the sheet or the project (its title, its
//!   number, the scale, the date, who drew and who checked it, its status and its revision) or
//!   the office's own (its name, its logo, its address), each cell a share of the row's width.
//! - The logo is an image as a data URI, so a house style is one file.
//!
//! In IFCX a house style is a node with its English name and `openaec::housestyle` (all of it).
//! A project file holds the house style it follows the same way; a house style file is an IFCX
//! file of that node alone.

pub mod carried;

use crate::material::Names;
use crate::{uuid, LibraryError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The attribute of a house style's node.
pub const HOUSE_STYLE: &str = "openaec::housestyle";

/// Who the office is, as its title block and its reports write it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Company {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub address: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub postcode: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub city: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub country: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub phone: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub email: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub website: String,
    /// What the office says of itself, under its logo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub slogan: String,
    /// Its number in the trade register (KvK).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub registration: String,
}

/// A colour of the house style, by its role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colour {
    /// Stable, lower case with hyphens: `primary`, `secondary`, `accent`, `text`, `muted`,
    /// `background`, or a key of the office's own.
    pub key: String,
    pub names: Names,
    pub rgb: [u8; 3],
}

/// The typefaces: of running text and of headings, by their family names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fonts {
    pub text: String,
    pub heading: String,
}

/// A sheet format: a paper with its margins, in millimetres. `width` is the long side: a sheet
/// lies in landscape unless a sheet says otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetFormat {
    /// "A1".
    pub key: String,
    pub width: f64,
    pub height: f64,
    /// Left (the binding edge), top, right, bottom.
    pub margins: [f64; 4],
}

impl SheetFormat {
    /// The area inside the margins: its width and height.
    pub fn drawing_area(&self) -> [f64; 2] {
        [self.width - self.margins[0] - self.margins[2], self.height - self.margins[1] - self.margins[3]]
    }
}

/// What a cell of the title block shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    Logo,
    Company,
    Address,
    Project,
    ProjectNumber,
    Client,
    /// The title of the sheet.
    Title,
    /// The number of the sheet.
    Number,
    Scale,
    Format,
    Date,
    Phase,
    Status,
    Revision,
    DrawnBy,
    CheckedBy,
}

impl Field {
    pub const ALL: [Field; 16] = [
        Field::Logo,
        Field::Company,
        Field::Address,
        Field::Project,
        Field::ProjectNumber,
        Field::Client,
        Field::Title,
        Field::Number,
        Field::Scale,
        Field::Format,
        Field::Date,
        Field::Phase,
        Field::Status,
        Field::Revision,
        Field::DrawnBy,
        Field::CheckedBy,
    ];

    /// The label a title block writes over the field, in Dutch and in English; none for the
    /// office's own (its logo, its name, its address).
    pub fn label(self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Field::Logo | Field::Company | Field::Address => return None,
            Field::Project => ("project", "project"),
            Field::ProjectNumber => ("projectnummer", "project number"),
            Field::Client => ("opdrachtgever", "client"),
            Field::Title => ("onderwerp", "title"),
            Field::Number => ("bladnummer", "sheet"),
            Field::Scale => ("schaal", "scale"),
            Field::Format => ("formaat", "format"),
            Field::Date => ("datum", "date"),
            Field::Phase => ("fase", "phase"),
            Field::Status => ("status", "status"),
            Field::Revision => ("wijziging", "revision"),
            Field::DrawnBy => ("getekend", "drawn"),
            Field::CheckedBy => ("gecontroleerd", "checked"),
        })
    }
}

/// A cell of a row of the title block: a field and its share of the row's width.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub field: Field,
    pub share: f64,
}

/// A row of the title block: its height in millimetres and its cells from the left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub height: f64,
    pub cells: Vec<Cell>,
}

/// The title block: its width in millimetres and its rows from the top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleBlock {
    pub width: f64,
    pub rows: Vec<Row>,
}

impl TitleBlock {
    pub fn height(&self) -> f64 {
        self.rows.iter().map(|row| row.height).sum()
    }

    /// Every cell as a rectangle of the block: its field, and its left, top, width and height
    /// in millimetres from the block's upper left corner.
    pub fn cells(&self) -> Vec<(Field, [f64; 4])> {
        let mut out = Vec::new();
        let mut top = 0.0;
        for row in &self.rows {
            let shares: f64 = row.cells.iter().map(|cell| cell.share).sum();
            let mut left = 0.0;
            for cell in &row.cells {
                let width = self.width * cell.share / shares;
                out.push((cell.field, [left, top, width, row.height]));
                left += width;
            }
            top += row.height;
        }
        out
    }
}

/// How the end of a dimension line is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Terminator {
    /// A short oblique stroke, as Dutch building drawings have it.
    #[default]
    Tick,
    Arrow,
    Dot,
}

/// How dimensions are written, in millimetres on paper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DimensionStyle {
    pub terminator: Terminator,
    /// The size of the tick, the arrow or the dot.
    pub terminator_size: f64,
    pub text_height: f64,
    /// How far an extension line starts from what is measured, and how far it runs past the
    /// dimension line.
    pub gap: f64,
    pub overshoot: f64,
}

/// The paper an office prints its reports on: one page that lies under each page of a report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Letterhead {
    /// The page as a PDF, a data URI (`data:application/pdf;base64,...`).
    pub pdf: String,
    /// The room it leaves for the text on an A4: the left, the top, the width and the height, in
    /// points from the top left.
    pub frame: [f64; 4],
}

impl Letterhead {
    /// The room when a brand names none: 20 mm free at each side.
    pub const FRAME: [f64; 4] = [56.7, 56.7, 481.9, 728.5];

    /// Whether the room lies on an A4 and holds some text.
    fn holds(&self) -> bool {
        let [x, y, w, h] = self.frame;
        self.pdf.starts_with("data:application/pdf") && x >= 0.0 && y >= 0.0 && w >= 150.0 && h >= 200.0 && x + w <= 596.0 && y + h <= 842.0
    }
}

/// A house style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HouseStyle {
    /// Stable, lower case with hyphens: what a project names.
    pub key: String,
    pub company: Company,
    /// An image as a data URI (`data:image/png;base64,...` or `data:image/svg+xml;...`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// The paper its reports are printed on; none: the suite's own pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letterhead: Option<Letterhead>,
    pub colours: Vec<Colour>,
    pub fonts: Fonts,
    /// The key of the drawing standard it follows ("nl").
    pub standard: String,
    pub sheets: Vec<SheetFormat>,
    pub title_block: TitleBlock,
    pub dimensions: DimensionStyle,
    /// The key of the hatch standard it hatches by ([`crate::standard`]: "nen47", "openaec");
    /// none: the one the project's library has chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hatch_standard: Option<String>,
    /// The house style whose drawing frame its sheets have, whole; none: its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Box<HouseStyle>>,
    /// The standards it names, whole; none in a project, whose own they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried: Option<Box<carried::Carried>>,
}

/// The key of the office whose sheets have a stamp of its own shape.
const STAMPED: &str = "3bm";

impl HouseStyle {
    /// The house styles the suite offers: its own, and that of 3BM. An office's address and its
    /// logo are its own to fill in, or come with its `brand.yaml`.
    pub fn offered() -> Vec<Self> {
        vec![Self::starter(), Self::stamped()]
    }

    /// 3BM's: its colours and the drawing frame with its stamp.
    fn stamped() -> Self {
        let mut style = Self::starter();
        style.key = STAMPED.into();
        style.company.name = "3BM".into();
        style.fonts = Fonts { text: "Segoe UI".into(), heading: "Segoe UI".into() };
        for (key, rgb) in [("primary", [53, 14, 53]), ("secondary", [69, 182, 168]), ("accent", [69, 182, 168]), ("text", [69, 36, 61])] {
            if let Some(colour) = style.colours.iter_mut().find(|c| c.key == key) {
                colour.rgb = rgb;
            }
        }
        style
    }

    /// The house style its sheets are framed in: the one it names, or itself.
    pub fn framed(&self) -> &HouseStyle {
        self.frame.as_deref().unwrap_or(self)
    }

    /// Whether its sheets have 3BM's stamp in place of a title block of rows.
    pub fn has_stamp(&self) -> bool {
        self.framed().key.eq_ignore_ascii_case(STAMPED)
    }

    /// The house style a project starts with: the suite's own, neutral, to be made an office's.
    /// Its colours are the suite's interface colours in the light theme; its sheets are the A
    /// formats of ISO 216 in landscape with the margins of ISO 5457 (20 mm at the binding edge,
    /// 10 mm elsewhere); its title block is 180 mm wide, as ISO 7200 has it at most.
    pub fn starter() -> Self {
        let colour = |key: &str, nl: &str, en: &str, de: &str, fr: &str, rgb| Colour { key: key.into(), names: Names::new(nl, en, de, fr), rgb };
        let sheet = |key: &str, width: f64, height: f64| SheetFormat { key: key.into(), width, height, margins: [20.0, 10.0, 10.0, 10.0] };
        let row = |height: f64, cells: &[(Field, f64)]| Row { height, cells: cells.iter().map(|&(field, share)| Cell { field, share }).collect() };
        Self {
            key: "openaec".into(),
            company: Company { name: "OpenAEC".into(), ..Company::default() },
            logo: None,
            letterhead: None,
            colours: vec![
                colour("primary", "hoofdkleur", "primary", "Hauptfarbe", "couleur principale", [0, 112, 173]),
                colour("secondary", "tweede kleur", "secondary", "Zweitfarbe", "couleur secondaire", [45, 55, 72]),
                colour("accent", "accent", "accent", "Akzent", "accent", [232, 119, 34]),
                colour("text", "tekst", "text", "Text", "texte", [26, 32, 44]),
                colour("muted", "tweede tekst", "secondary text", "Zweittext", "texte secondaire", [113, 128, 150]),
                colour("background", "achtergrond", "background", "Hintergrund", "fond", [255, 255, 255]),
            ],
            fonts: Fonts { text: "Inter".into(), heading: "Inter".into() },
            standard: "nl".into(),
            sheets: vec![sheet("A0", 1189.0, 841.0), sheet("A1", 841.0, 594.0), sheet("A2", 594.0, 420.0), sheet("A3", 420.0, 297.0), sheet("A4", 297.0, 210.0)],
            title_block: TitleBlock {
                width: 180.0,
                rows: vec![
                    row(18.0, &[(Field::Logo, 1.0), (Field::Company, 2.0), (Field::Address, 3.0)]),
                    row(10.0, &[(Field::Project, 4.0), (Field::ProjectNumber, 2.0)]),
                    row(10.0, &[(Field::Client, 4.0), (Field::Phase, 2.0)]),
                    row(12.0, &[(Field::Title, 4.0), (Field::Number, 2.0)]),
                    row(8.0, &[(Field::Scale, 1.0), (Field::Format, 1.0), (Field::Date, 1.0), (Field::Status, 1.0), (Field::Revision, 1.0)]),
                    row(8.0, &[(Field::DrawnBy, 1.0), (Field::CheckedBy, 1.0)]),
                ],
            },
            dimensions: DimensionStyle { terminator: Terminator::Tick, terminator_size: 2.0, text_height: 2.5, gap: 1.5, overshoot: 1.5 },
            hatch_standard: None,
            frame: None,
            carried: None,
        }
    }

    /// The house style as a `brand.yaml` of the OpenAEC Blueprint (its `openaec-huisstijl`): the
    /// office's name, its colours as hexadecimal and its typefaces, under Blueprint's keys
    /// (`text_dark`, `text_muted`, `background_light`, `body`), so a report of another OpenAEC
    /// tool takes the same style.
    pub fn brand(&self) -> String {
        let mut out = format!("brand:\n  name: \"{}\"\n\ncolors:\n", self.company.name.replace('"', "'"));
        for colour in &self.colours {
            let [r, g, b] = colour.rgb;
            out.push_str(&format!("  {}: \"#{r:02X}{g:02X}{b:02X}\"\n", brand_key(&colour.key).replace('-', "_")));
        }
        out.push_str(&format!("\nfonts:\n  heading: \"{}\"\n  body: \"{}\"\n", self.fonts.heading, self.fonts.text));
        out
    }

    /// Takes what a `brand.yaml` of the OpenAEC Blueprint says: the name, the colours (those
    /// of a role into that role, any other as a colour of the office's own) and the two
    /// typefaces, a weight after a hyphen left off ("SpaceGrotesk-Bold" is "SpaceGrotesk"). How
    /// many things it took; refused, and nothing changed, when the style would not hold together.
    pub fn take_brand(&mut self, yaml: &str) -> Result<usize, LibraryError> {
        let lines = brand_lines(yaml);
        // the file of an office the suite has a style of starts from that style, and any other
        // named one is a style of its own
        let slug = lines.iter().find(|(section, key, _)| section == "brand" && key == "slug").map(|(.., slug)| slug.to_lowercase());
        let mut next = match &slug {
            Some(slug) => {
                let mut own = Self::offered().into_iter().find(|s| slug.starts_with(&s.key)).unwrap_or_else(|| HouseStyle { key: slug.clone(), ..self.clone() });
                own.hatch_standard = own.hatch_standard.or_else(|| self.hatch_standard.clone());
                own
            }
            None => self.clone(),
        };
        let mut taken = 0;
        let mut accent = None;
        for (section, key, value) in lines {
            match (section.as_str(), key.as_str()) {
                ("logos", "main") if value.starts_with("data:image/") => next.logo = Some(value),
                (LETTERHEAD, "source") => {
                    // (a room that does not lie on the page is taken as none)
                    let named = letterhead_named(yaml).map(|(_, frame)| Letterhead { pdf: value.clone(), frame });
                    next.letterhead = Some(named.filter(Letterhead::holds).unwrap_or(Letterhead { pdf: value, frame: Letterhead::FRAME }));
                }
                ("contact", "website") => next.company.website = value,
                ("contact", "email") => next.company.email = value,
                ("contact", "phone") => next.company.phone = value,
                // "Street 1 | 1234 AB Town | T. 012 345"
                ("contact", "address") => take_address(&mut next.company, &value),
                ("brand", "name") => next.company.name = value,
                ("colors", key) => {
                    let Some(rgb) = hex_rgb(&value) else { continue };
                    // the colour a brand accents its text with; its `accent` means "all is well"
                    if key == "text_accent" {
                        accent = Some(rgb);
                    }
                    let own = own_key(key);
                    match next.colours.iter_mut().find(|c| c.key == own) {
                        Some(colour) => colour.rgb = rgb,
                        None => next.colours.push(Colour { key: own.clone(), names: Names::same(&own.replace('-', " ")), rgb }),
                    }
                }
                ("fonts", "heading") => next.fonts.heading = family(&value),
                ("fonts", "body") => next.fonts.text = family(&value),
                _ => continue,
            }
            taken += 1;
        }
        if let (Some(rgb), Some(colour)) = (accent, next.colours.iter_mut().find(|c| c.key == "accent")) {
            colour.rgb = rgb;
        }
        next.check()?;
        *self = next;
        Ok(taken)
    }

    /// The colour of role `key`.
    pub fn colour(&self, key: &str) -> Option<[u8; 3]> {
        self.colours.iter().find(|c| c.key == key).map(|c| c.rgb)
    }

    /// The sheet format called `key` ("A1").
    pub fn sheet(&self, key: &str) -> Option<&SheetFormat> {
        self.sheets.iter().find(|s| s.key == key)
    }

    /// Whether it holds together: a key and a company name, colours and sheet formats each once,
    /// sheets larger than their margins and than the title block, rows with cells that have a
    /// share, positive sizes. The text says what does not.
    pub fn check(&self) -> Result<(), LibraryError> {
        let bad = |what: String| Err(LibraryError::BadHouseStyle(what));
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if self.key.trim().is_empty() {
            return Err(LibraryError::NoKey);
        }
        if self.company.name.trim().is_empty() {
            return bad("a company has a name".into());
        }
        for (k, colour) in self.colours.iter().enumerate() {
            if colour.key.trim().is_empty() || self.colours[..k].iter().any(|c| c.key == colour.key) {
                return Err(LibraryError::Duplicate(colour.key.clone()));
            }
        }
        if self.letterhead.as_ref().is_some_and(|paper| !paper.holds()) {
            return bad("a letterhead is a PDF with room for text on an A4".into());
        }
        if self.fonts.text.trim().is_empty() || self.fonts.heading.trim().is_empty() {
            return bad("a typeface has a name".into());
        }
        let block = &self.title_block;
        if !positive(block.width) || block.rows.is_empty() {
            return bad("a title block has a width and rows".into());
        }
        for row in &block.rows {
            if !positive(row.height) || row.cells.is_empty() || row.cells.iter().any(|cell| !positive(cell.share)) {
                return bad("a row of the title block has a height and cells with a share".into());
            }
        }
        for (k, sheet) in self.sheets.iter().enumerate() {
            if sheet.key.trim().is_empty() || self.sheets[..k].iter().any(|s| s.key == sheet.key) {
                return Err(LibraryError::Duplicate(sheet.key.clone()));
            }
            let [width, height] = sheet.drawing_area();
            if !positive(sheet.width) || !positive(sheet.height) || sheet.margins.iter().any(|m| !m.is_finite() || *m < 0.0) || !positive(width) || !positive(height) {
                return bad(format!("sheet {} is larger than its margins", sheet.key));
            }
            if block.width > width + 1e-9 || block.height() > height + 1e-9 {
                return bad(format!("the title block fits on sheet {}", sheet.key));
            }
        }
        if let Some(frame) = &self.frame {
            if frame.frame.is_some() {
                return bad("a drawing frame has no other frame".into());
            }
            frame.check()?;
        }
        if let Some(carried) = &self.carried {
            carried.check()?;
        }
        let d = &self.dimensions;
        if !positive(d.terminator_size) || !positive(d.text_height) || !d.gap.is_finite() || d.gap < 0.0 || !d.overshoot.is_finite() || d.overshoot < 0.0 {
            return bad("dimensions have a text height and a terminator size".into());
        }
        Ok(())
    }
}

/// The key Blueprint has for a role of a colour here, and back.
const BRAND_KEYS: [(&str, &str); 3] = [("text", "text_dark"), ("muted", "text_muted"), ("background", "background_light")];

fn brand_key(own: &str) -> &str {
    BRAND_KEYS.iter().find(|(key, _)| *key == own).map_or(own, |(_, brand)| brand)
}

fn own_key(brand: &str) -> String {
    BRAND_KEYS.iter().find(|(_, key)| *key == brand).map_or_else(|| brand.replace('_', "-"), |(own, _)| own.to_string())
}

/// A typeface without its weight: "Inter-SemiBold" is "Inter", "GothamBook" is "Gotham".
fn family(font: &str) -> String {
    let name = font.split('-').next().unwrap_or(font).trim();
    ["SemiBold", "Bold", "Book", "Medium", "Regular"].into_iter().find_map(|weight| name.strip_suffix(weight)).filter(|rest| !rest.trim().is_empty()).unwrap_or(name).trim().to_string()
}

/// An address on one line, its parts between bars: the street, the postcode with the town, the
/// telephone.
fn take_address(company: &mut Company, line: &str) {
    let mut parts = line.split('|').map(str::trim).filter(|part| !part.is_empty());
    let Some(street) = parts.next() else { return };
    company.address = street.to_string();
    for part in parts {
        if let Some(phone) = part.strip_prefix("T.").or_else(|| part.strip_prefix("Tel.")) {
            company.phone = phone.trim().to_string();
        } else if let Some((postcode, city)) = part.get(..7).filter(|p| p.as_bytes()[4] == b' ' && p[..4].bytes().all(|b| b.is_ascii_digit())).zip(part.get(7..)) {
            (company.postcode, company.city) = (postcode.trim().to_string(), city.trim().to_string());
        } else {
            company.city = part.to_string();
        }
    }
}

/// The value of `key` under `section` of a `brand.yaml`.
pub fn brand_value(yaml: &str, section: &str, key: &str) -> Option<String> {
    brand_lines(yaml).into_iter().find(|(s, k, _)| s == section && k == key).map(|(.., value)| value)
}

/// The section a `brand.yaml` is given its letterhead in ([`with_letterhead`]).
const LETTERHEAD: &str = "letterhead";

/// The value at `path` in a `brand.yaml`, however deep, without its quotes and its comment.
fn deep(yaml: &str, path: &[&str]) -> Option<String> {
    if let Ok(file) = serde_json::from_str::<Value>(yaml) {
        let value = path.iter().try_fold(&file, |at, key| at.get(key))?;
        return Some(value.as_str().map_or_else(|| value.to_string(), str::to_string));
    }
    // the keys the line lies under, each with how far it stands in
    let mut under: Vec<(usize, String)> = Vec::new();
    for line in yaml.lines() {
        let text = line.trim();
        let Some((key, rest)) = text.split_once(':').filter(|_| !text.starts_with(['#', '-'])) else { continue };
        let indent = line.len() - line.trim_start().len();
        under.retain(|(at, _)| *at < indent);
        under.push((indent, key.trim().to_string()));
        if under.len() == path.len() && under.iter().zip(path).all(|((_, key), asked)| key == asked) {
            let rest = rest.trim();
            return Some(match rest.strip_prefix('"') {
                Some(quoted) => quoted.split('"').next().unwrap_or_default().to_string(),
                None => rest.split(" #").next().unwrap_or_default().trim().to_string(),
            });
        }
    }
    None
}

/// The file a `brand.yaml` names for the pages of its reports, and the room that page leaves.
pub fn letterhead_named(yaml: &str) -> Option<(String, [f64; 4])> {
    let of = |rest: &[&str]| deep(yaml, &[&["stationery", "content"], rest].concat());
    let source = of(&["source"]).filter(|name| !name.is_empty())?;
    let side = |key: &str| of(&["content_frame", key])?.parse::<f64>().ok().filter(|v| v.is_finite());
    let frame = (|| Some([side("x_pt")?, side("y_pt")?, side("width_pt")?, side("height_pt")?]))();
    Some((source, frame.unwrap_or(Letterhead::FRAME)))
}

/// `yaml` with its letterhead in it: `pdf`, a data URI.
pub fn with_letterhead(yaml: &str, pdf: &str) -> String {
    if let Ok(Value::Object(mut file)) = serde_json::from_str(yaml) {
        file.insert(LETTERHEAD.into(), json!({ "source": pdf }));
        return Value::Object(file).to_string();
    }
    format!("{}\n\n{LETTERHEAD}:\n  source: \"{pdf}\"\n", yaml.trim_end())
}

/// A colour as "#RRGGBB".
fn hex_rgb(hex: &str) -> Option<[u8; 3]> {
    let digits = hex.trim().strip_prefix('#')?;
    (digits.len() == 6 && digits.is_ascii()).then(|| [0, 2, 4].map(|at| u8::from_str_radix(&digits[at..at + 2], 16).ok())).and_then(|[r, g, b]| Some([r?, g?, b?]))
}

/// The plain values of a `brand.yaml`: for each `key: value` one level under a section, the
/// section, the key and the value without its quotes and its comment. Lists and deeper levels
/// are left out. One written as JSON, which YAML reads too, is read as that.
fn brand_lines(yaml: &str) -> Vec<(String, String, String)> {
    if let Ok(Value::Object(sections)) = serde_json::from_str(yaml) {
        let values = sections.iter().filter_map(|(section, held)| Some((section, held.as_object()?)));
        return values.flat_map(|(section, held)| held.iter().filter_map(move |(key, value)| Some((section.clone(), key.clone(), value.as_str()?.trim().to_string())))).filter(|(.., value)| !value.is_empty()).collect();
    }
    let mut section = String::new();
    let mut out = Vec::new();
    for line in yaml.lines() {
        let indent = line.len() - line.trim_start().len();
        let Some((key, rest)) = line.trim().split_once(':') else { continue };
        if key.starts_with('#') || key.starts_with('-') {
            continue;
        }
        if indent == 0 {
            section = key.trim().to_string();
            continue;
        }
        if indent != 2 {
            continue;
        }
        let rest = rest.trim();
        // a quoted value ends at its closing quote; an unquoted one at a comment
        let value = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next().unwrap_or_default().to_string(),
            None => rest.split(" #").next().unwrap_or_default().trim().to_string(),
        };
        if !value.is_empty() && !value.starts_with('[') {
            out.push((section.clone(), key.trim().to_string(), value));
        }
    }
    out
}

/// The path of the node of house style `key`.
pub fn path(key: &str) -> String {
    uuid(&format!("openaec-library/housestyle/{key}"))
}

/// The node of a house style.
pub fn node(style: &HouseStyle) -> Value {
    json!({"path": path(&style.key), "attributes": {"bsi::ifc::prop::Name": style.company.name, HOUSE_STYLE: style}})
}

/// A house style file: an IFCX file of the style's node alone, with `id`, `author` and
/// `timestamp` (`YYYY-MM-DDTHH:MM:SSZ`) in its header.
pub fn file(style: &HouseStyle, id: &str, author: &str, timestamp: &str) -> Value {
    json!({
        "header": {"id": id, "ifcxVersion": "ifcx_alpha", "dataVersion": "1.0.0", "openaecSchema": crate::schema::RELEASE, "author": author, "timestamp": timestamp},
        "imports": [crate::schema::import()],
        "schemas": {},
        "data": [node(style)],
    })
}

/// The house styles in an IFCX file, in the order of their nodes. The attributes of nodes with
/// the same path are composed, a later one winning, as IFCX layers them. Refused when the file
/// has no data, or a house style does not hold together.
pub fn read(file: &Value) -> Result<Vec<HouseStyle>, LibraryError> {
    let data = file.get("data").and_then(Value::as_array).ok_or_else(|| LibraryError::Unreadable("no data".into()))?;
    let mut order: Vec<&str> = Vec::new();
    // (the style alone: the rest of a file may be a whole building)
    let mut composed: std::collections::HashMap<&str, Option<&Value>> = std::collections::HashMap::new();
    for node in data {
        let (Some(path), Some(attributes)) = (node.get("path").and_then(Value::as_str), node.get("attributes").and_then(Value::as_object)) else { continue };
        let style = composed.entry(path).or_insert_with(|| {
            order.push(path);
            None
        });
        if let Some(own) = attributes.get(HOUSE_STYLE) {
            *style = Some(own).filter(|own| !own.is_null());
        }
    }
    let mut styles = Vec::new();
    for path in order {
        if let Some(own) = composed[path] {
            let style: HouseStyle = serde_json::from_value(own.clone()).map_err(|e| LibraryError::Unreadable(format!("house style {path}: {e}")))?;
            style.check()?;
            styles.push(style);
        }
    }
    Ok(styles)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_starter_house_style_holds_together() {
        let style = HouseStyle::starter();
        style.check().unwrap();
        assert_eq!(style.colour("primary"), Some([0, 112, 173]));
        assert_eq!(style.sheets.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(), ["A0", "A1", "A2", "A3", "A4"]);
        // ISO 216: each format half the one before; ISO 5457: 20 mm to bind, 10 mm elsewhere
        let a1 = style.sheet("A1").unwrap();
        assert_eq!((a1.width, a1.height, a1.drawing_area()), (841.0, 594.0, [811.0, 574.0]));
        // every field once, the block as wide as its rows and fitting the smallest sheet
        let cells = style.title_block.cells();
        let fields: HashSet<Field> = cells.iter().map(|c| c.0).collect();
        assert_eq!((fields.len(), cells.len()), (Field::ALL.len(), Field::ALL.len()));
        assert_eq!((style.title_block.width, style.title_block.height()), (180.0, 66.0));
        for row_top in [0.0, 18.0, 28.0] {
            let width: f64 = cells.iter().filter(|c| c.1[1] == row_top).map(|c| c.1[2]).sum();
            assert!((width - 180.0).abs() < 1e-9, "{row_top}: {width}");
        }
        let title = cells.iter().find(|c| c.0 == Field::Title).unwrap().1;
        assert_eq!(title, [0.0, 38.0, 120.0, 12.0]);
        assert_eq!((Field::Title.label(), Field::Logo.label()), (Some(("onderwerp", "title")), None));
    }

    #[test]
    fn an_offered_style_holds_together_and_frames_the_sheets_of_another() {
        let offered = HouseStyle::offered();
        assert_eq!(offered.iter().map(|s| (s.key.as_str(), s.has_stamp())).collect::<Vec<_>>(), [("openaec", false), ("3bm", true)]);
        offered.iter().for_each(|s| s.check().unwrap());
        let framed = HouseStyle { frame: Some(Box::new(offered[1].clone())), ..offered[0].clone() };
        framed.check().unwrap();
        assert!(framed.has_stamp() && framed.framed().company.name == "3BM" && framed.company.name == "OpenAEC");
        assert_eq!(read(&file(&framed, "f", "t", "2026-12-23T00:00:00Z")).unwrap(), vec![framed.clone()]);
        assert!(HouseStyle { frame: Some(Box::new(framed)), ..offered[0].clone() }.check().is_err());
    }

    #[test]
    fn a_brand_file_brings_the_office_whole() {
        let mut style = HouseStyle::starter();
        let yaml = "brand:\n  name: \"3BM Example\"\n  slug: \"3bm-example\"\ncolors:\n  primary: \"#40124A\"\n  text_accent: \"#56B49B\"\n  accent: \"#2ECC71\"\nfonts:\n  heading: \"GothamBold\"\n  body: \"GothamBook\"\nlogos:\n  main: \"data:image/png;base64,AAAA\"\ncontact:\n  address: \"Street 1  |  1234 AB Town  |  T. 012 345\"\n";
        style.take_brand(yaml).unwrap();
        assert!(style.has_stamp() && style.logo.is_some());
        assert_eq!((style.key.as_str(), style.fonts.heading.as_str(), style.colour("accent")), ("3bm", "Gotham", Some([0x56, 0xB4, 0x9B])));
        let c = &style.company;
        assert_eq!((c.address.as_str(), c.postcode.as_str(), c.city.as_str(), c.phone.as_str()), ("Street 1", "1234 AB", "Town", "012 345"));
    }

    #[test]
    fn a_brand_file_brings_its_letterhead_and_the_room_on_it() {
        let yaml = "brand:\n  name: \"Example\"\nstationery:\n  cover:\n    source: \"paper/cover.pdf\"\n  content:\n    source: \"paper/content.pdf\"   # every page\n    content_frame:\n      x_pt: 90.0\n      y_pt: 38.9\n      width_pt: 451.6\n      height_pt: 741.1\n  toc:\n    source: \"\"\n";
        let frame = [90.0, 38.9, 451.6, 741.1];
        assert_eq!(letterhead_named(yaml), Some(("paper/content.pdf".into(), frame)));
        assert_eq!(letterhead_named("brand:\n  name: \"Example\"\nstationery:\n  content:\n    source: \"\"\n"), None);
        // the file alone names it; the style has it once the page itself is in the text
        let pdf = "data:application/pdf;base64,JVBERg==";
        let mut style = HouseStyle::starter();
        style.take_brand(yaml).unwrap();
        assert_eq!(style.letterhead, None);
        style.take_brand(&with_letterhead(yaml, pdf)).unwrap();
        assert_eq!(style.letterhead, Some(Letterhead { pdf: pdf.into(), frame }));
        // written as JSON the same, and it goes with the style in its file
        let brand = json!({"brand": {"name": "Example"}, "stationery": {"content": {"source": "a.pdf", "content_frame": {"x_pt": 90, "y_pt": 38.9, "width_pt": 451.6, "height_pt": 741.1}}}}).to_string();
        let mut other = HouseStyle::starter();
        other.take_brand(&with_letterhead(&brand, pdf)).unwrap();
        assert_eq!(other.letterhead, style.letterhead);
        assert_eq!(read(&file(&style, "f", "a", "2026-01-01T00:00:00Z")).unwrap(), [style.clone()]);
        // a room off the page is taken as none named
        style.take_brand(&with_letterhead(yaml, pdf).replace("90.0", "300.0")).unwrap();
        assert_eq!(style.letterhead.as_ref().map(|paper| paper.frame), Some(Letterhead::FRAME));
        assert!(HouseStyle { letterhead: Some(Letterhead { pdf: "paper.pdf".into(), frame }), ..style }.check().is_err());
    }

    #[test]
    fn a_brand_file_written_as_json_reads_the_same() {
        let brand = json!({"brand": {"name": "Example", "slug": "example"}, "colors": {"primary": "#102030"}, "fonts": {"body": "Inter-Regular"}, "contact": {"address": "Street 1  |  1234 AB Town"}, "pages": [1]});
        let mut style = HouseStyle::starter();
        assert_eq!(style.take_brand(&serde_json::to_string_pretty(&brand).unwrap()), Ok(4));
        assert_eq!((style.key.as_str(), style.company.name.as_str(), style.company.city.as_str(), style.colour("primary")), ("example", "Example", "Town", Some([0x10, 0x20, 0x30])));
    }

    #[test]
    fn a_house_style_reads_back_from_its_file() {
        let mut style = HouseStyle::starter();
        style.key = "3bm".into();
        style.company = Company { name: "3BM Bouwkunde".into(), city: "Dordrecht".into(), registration: "12345678".into(), ..Company::default() };
        style.logo = Some("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg'/>".into());
        style.colours.push(Colour { key: "site".into(), names: Names::same("terrein"), rgb: [120, 150, 90] });
        let written = file(&style, "3bm.ifcx", "test", "2026-11-19T00:00:00Z");
        let nodes = written["data"].as_array().unwrap();
        assert_eq!((nodes.len(), nodes[0]["path"].as_str(), nodes[0]["attributes"]["bsi::ifc::prop::Name"].as_str()), (1, Some(path("3bm").as_str()), Some("3BM Bouwkunde")));
        // what is empty is left out of the file
        assert!(nodes[0]["attributes"][HOUSE_STYLE]["company"].get("phone").is_none());
        let text = serde_json::to_string(&written).unwrap();
        assert_eq!(read(&serde_json::from_str(&text).unwrap()).unwrap(), vec![style.clone()]);
        // a later node of the same path changes it, as IFCX layers do
        let mut layered = written.clone();
        let mut renamed = style.clone();
        renamed.company.name = "3BM".into();
        layered["data"].as_array_mut().unwrap().push(node(&renamed));
        assert_eq!(read(&layered).unwrap(), vec![renamed]);
        assert_eq!(read(&json!({"data": []})).unwrap(), Vec::new());
        assert!(read(&json!({})).is_err());
    }

    #[test]
    fn what_does_not_hold_together_is_refused() {
        let ok = HouseStyle::starter();
        let refused = |change: &dyn Fn(&mut HouseStyle)| {
            let mut style = ok.clone();
            change(&mut style);
            style.check().is_err()
        };
        assert!(refused(&|s| s.key = " ".into()));
        assert!(refused(&|s| s.company.name.clear()));
        assert!(refused(&|s| s.colours.push(s.colours[0].clone())), "a colour twice");
        assert!(refused(&|s| s.fonts.heading.clear()));
        assert!(refused(&|s| s.sheets.push(s.sheets[0].clone())), "a sheet format twice");
        assert!(refused(&|s| s.sheets[4].margins = [150.0, 10.0, 150.0, 10.0]), "margins wider than the sheet");
        assert!(refused(&|s| s.title_block.width = 290.0), "a title block wider than A4's drawing area");
        assert!(refused(&|s| s.title_block.rows[0].cells.clear()));
        assert!(refused(&|s| s.title_block.rows[0].cells[0].share = 0.0));
        assert!(refused(&|s| s.dimensions.text_height = 0.0));
        // a file with such a style is refused too
        let mut bad = ok.clone();
        bad.fonts.text.clear();
        assert!(read(&file(&bad, "x", "t", "2026-11-19T00:00:00Z")).is_err());
    }
    #[test]
    fn a_house_style_takes_and_gives_a_brand_of_the_blueprint() {
        let brand = "brand:\n  name: \"OpenAEC Foundation\"\n  tagline: \"Build free.\"\n\ncolors:\n  primary: \"#D97706\"          # Construction Amber\n  text_dark: \"#36363E\"\n  text_muted: \"#6B6B75\"\n  background_light: \"#FAFAF9\" # Blueprint White\n  warm_gold: \"#F59E0B\"\n  broken: \"amber\"\n\nfonts:\n  heading: \"SpaceGrotesk-Bold\"\n  body: \"Inter-Regular\"\n  mono: \"JetBrainsMono-Regular\"\n\nmargins:\n  top_mm: 20\n\ngradient:\n  accent_strip: [\"#D97706\", \"#F59E0B\"]\n";
        let mut style = HouseStyle::starter();
        let secondary = style.colour("secondary");
        // the name, five colours and two typefaces
        assert_eq!(style.take_brand(brand), Ok(8));
        assert_eq!((style.company.name.as_str(), style.fonts.heading.as_str(), style.fonts.text.as_str()), ("OpenAEC Foundation", "SpaceGrotesk", "Inter"));
        assert_eq!((style.colour("primary"), style.colour("text"), style.colour("muted"), style.colour("background")), (Some([0xD9, 0x77, 0x06]), Some([0x36, 0x36, 0x3E]), Some([0x6B, 0x6B, 0x75]), Some([0xFA, 0xFA, 0xF9])));
        // a colour Blueprint has and the style had not is one of the office's own; what it does not name stays
        assert_eq!((style.colour("warm-gold"), style.colour("secondary"), style.colour("broken")), (Some([0xF5, 0x9E, 0x0B]), secondary, None));
        assert!(style.check().is_ok());
        // and back, under Blueprint's keys
        let out = style.brand();
        assert!(out.starts_with("brand:\n  name: \"OpenAEC Foundation\"\n\ncolors:\n  primary: \"#D97706\"\n"), "{out}");
        assert!(out.contains("  text_dark: \"#36363E\"\n") && out.contains("  background_light: \"#FAFAF9\"\n") && out.contains("  warm_gold: \"#F59E0B\"\n") && out.ends_with("fonts:\n  heading: \"SpaceGrotesk\"\n  body: \"Inter\"\n"));
        let mut again = HouseStyle::starter();
        again.take_brand(&out).unwrap();
        assert_eq!((again.colours.iter().map(|c| (c.key.clone(), c.rgb)).collect::<Vec<_>>(), again.fonts.clone(), again.company.name.clone()), (style.colours.iter().map(|c| (c.key.clone(), c.rgb)).collect::<Vec<_>>(), style.fonts.clone(), style.company.name.clone()));
        // a brand without a name leaves the style as it was
        let before = style.clone();
        assert!(style.take_brand("brand:\n  name: \" \"\n").is_err());
        assert_eq!(style, before);
        assert_eq!(style.take_brand("nothing here"), Ok(0));
    }

    #[test]
    fn a_house_style_names_the_hatch_standard_it_hatches_by() {
        let mut style = HouseStyle::starter();
        assert_eq!(style.hatch_standard, None);
        assert!(node(&style)["attributes"][HOUSE_STYLE].get("hatch_standard").is_none());
        style.hatch_standard = Some("nen47".into());
        let back = read(&file(&style, "test", "test", "2026-11-23T00:00:00Z")).unwrap();
        assert_eq!(back, vec![style]);
        // a file written before the style named one reads as none
        let mut old = serde_json::to_value(HouseStyle::starter()).unwrap();
        old.as_object_mut().unwrap().remove("hatch_standard");
        assert_eq!(serde_json::from_value::<HouseStyle>(old).unwrap().hatch_standard, None);
    }

}
