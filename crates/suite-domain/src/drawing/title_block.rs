use crate::document::Document;
use crate::drawing2d::{Align, Line2d, Pen, Text2d};

/// The suite's own typeface: a style that names it has its sheets lettered as every drawing is.
pub const SUITE_FONT: &str = "Inter";
/// How high the capitals of a typeface are to its em, about.
const CAPITALS: f64 = 0.718;

/// Title-block geometry in paper metres, shared by the canvas and drawing exports.
pub struct TitleBlock {
    pub owns_frame: bool,
    pub bounds: [[f64; 2]; 2],
    pub lines: Vec<Line2d>,
    pub texts: Vec<Text2d>,
    pub logo: Option<crate::raster::PlacedImage>,
    pub polygons: Vec<crate::drawing2d::Polygon2d>,
    /// The fields a person fills in, where each lies on the paper (lower left, upper right) and
    /// what it says now: a click there types into it.
    pub fields: Vec<(bim_library::house::Field, [[f64; 2]; 2], String)>,
}

/// Whether a person fills field `field` in on the sheet; the others come from the house style, the
/// paper or the views on it.
fn typed(field: bim_library::house::Field) -> bool {
    use bim_library::house::Field;
    !matches!(field, Field::Logo | Field::Company | Field::Address | Field::Scale | Field::Format)
}

pub fn title_block(doc: &Document, sheet: &crate::document::Sheet, style: &bim_library::house::HouseStyle) -> TitleBlock {
    use bim_library::house::Field;
    // the sheet may be framed in another office's style
    let style = style.framed();
    let block = &style.title_block;
    let right = sheet.paper[0] - 0.010;
    let top = 0.010 + block.height() / 1000.0;
    let left = right - block.width / 1000.0;
    let mut out = TitleBlock {
        owns_frame: false,
        bounds: [[left, 0.010], [right, top]],
        lines: Vec::new(),
        texts: Vec::new(),
        logo: None,
        polygons: Vec::new(),
        fields: Vec::new(),
    };
    if let Some(background) = &sheet.background {
        out.owns_frame = true;
        let [w,h] = background.bounds[1];
        out.logo = background.placed(None, |[x,y]| [x*sheet.paper[0]/w, y*sheet.paper[1]/h]);
        if style.has_stamp() {
            edited_office_fields(&mut out, doc, sheet, style);
        }
        return out;
    }
    if style.has_stamp() {
        office_stamp(&mut out, doc, sheet, style);
        return out;
    }
    // `h` is the height of the capitals; the typeface of the house style where this computer has it,
    // else (and for the suite's own) the drawing's lettering
    let [body, heading] = [&style.fonts.text, &style.fonts.heading].map(|name| Some(crate::typeface::Face::of(name)).filter(|face| *name != SUITE_FONT && !name.trim().is_empty() && face.installed()));
    let mut text = |s: &str, x: f64, y: f64, h: f64, width: f64, face: &Option<crate::typeface::Face>| {
        if s.is_empty() {
            return;
        }
        let height = match face {
            Some(face) => (h / CAPITALS).min(width / (f64::from(face.measure(s, 100.0)) / 100.0).max(0.01)),
            None => h.min(width / (s.chars().count() as f64 * 0.95)),
        };
        out.texts.push(Text2d {
            family: face.as_ref().map(|face| face.family.clone()),
            bold: false,
            italic: false,
            color: None,
            pen: Pen::Text,
            at: [x, y],
            height,
            text: s.to_owned(),
            align: Align::Left,
            angle: 0.0,
        });
    };
    for (field, [x, y, w, h]) in block.cells() {
        let (x, y, w, h) = (left + x / 1000.0, top - (y + h) / 1000.0, w / 1000.0, h / 1000.0);
        let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
        for i in 0..4 {
            out.lines.push(Line2d::new(Pen::Frame, corners[i], corners[(i + 1) % 4]));
        }
        if typed(field) {
            out.fields.push((field, [[x, y], [x + w, y + h]], doc.title_value(sheet, field).to_owned()));
        }
        let pad = 0.0015_f64.min(w / 6.0).min(h / 6.0);
        let width = w - 2.0 * pad;
        let address = &style.company;
        if let Some((caption, _)) = field.label() {
            // close under the line above, so that it stays clear of the value in a low row
            let height = 0.0016_f64.min(h * 0.2);
            text(caption, x + pad, y + h - height - 0.0008_f64.min(h * 0.1), height, width, &body);
        }
        let value = match field {
            Field::Logo => {
                out.logo = fitted_logo(style.logo.as_deref(), [[x + pad, y + pad], [x + w - pad, y + h - pad]]);
                continue;
            }
            Field::Company => address.name.clone(),
            Field::Address => {
                let lines = [
                    address.address.clone(),
                    format!("{} {}", address.postcode, address.city).trim().to_owned(),
                    address.website.clone(),
                ];
                for (i, line) in lines.iter().enumerate() {
                    text(line, x + pad, y + h * (0.68 - 0.23 * i as f64), 0.0025_f64.min(h * 0.17), width, &body);
                }
                continue;
            }
            Field::Format => paper_format(sheet, style),
            Field::Scale => scale_label(sheet),
            _ => doc.title_value(sheet, field).to_owned(),
        };
        text(&value, x + pad, y + pad, 0.003_f64.min(h * 0.3), width, if matches!(field, Field::Company | Field::Title) { &heading } else { &body });
    }
    out
}

/// Decode an office logo once and preserve its aspect ratio inside the allotted paper rectangle.
fn fitted_logo(uri: Option<&str>, [lo, hi]: [[f64; 2]; 2]) -> Option<crate::raster::PlacedImage> {
    use crate::raster::PlacedImage;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::cell::RefCell;
    thread_local! { static LAST: RefCell<Option<(String, PlacedImage)>> = const { RefCell::new(None) }; }
    let uri = uri?;
    LAST.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.as_ref().is_none_or(|(known, _)| known != uri) {
            let (mime, data) = uri.split_once(',')?;
            if !matches!(mime, "data:image/png;base64" | "data:image/jpeg;base64") || data.len() > 44 * 1024 * 1024 {
                return None;
            }
            let image = PlacedImage::new(STANDARD.decode(data).ok()?, [[0., 0.], [1., 1.]]).ok()?;
            *cache = Some((uri.to_owned(), image));
        }
        let image = &cache.as_ref()?.1;
        let [px, py] = image.pixels.map(f64::from);
        let scale = ((hi[0] - lo[0]) / px).min((hi[1] - lo[1]) / py);
        let (w, h) = (px * scale, py * scale);
        let (x, y) = ((lo[0] + hi[0] - w) / 2.0, (lo[1] + hi[1] - h) / 2.0);
        image.placed(None, |q| [x + q[0] * w, y + q[1] * h])
    })
}

/// Replace only edited value cells on the supplied 3BM stationery.
fn edited_office_fields(out: &mut TitleBlock, doc: &Document, sheet: &crate::document::Sheet, style: &bim_library::house::HouseStyle) {
    use bim_library::house::Field;
    let unit = office_unit(sheet.paper, style);
    let at = |x: f64, y: f64| [sheet.paper[0] + x*unit, y*unit];
    let purple = style.colour("primary").unwrap_or([53,19,54]);
    let place = |field: Field| match field {
        Field::Title => Some((-190.78,87.63,126.,7.23)),
        Field::Project => Some((-190.78,72.68,127.,4.94)),
        Field::Client => Some((-164.32,54.35,100.,3.53)),
        Field::ProjectNumber => Some((-170.78,41.77,50.,3.53)),
        Field::Phase => Some((-170.78,37.74,50.,3.53)),
        Field::DrawnBy => Some((-170.78,33.45,50.,3.53)),
        Field::Date => Some((-91.52,33.53,35.,3.53)),
        Field::Status => Some((-91.52,29.27,35.,3.53)),
        Field::Number => Some((-91.52,25.06,35.,3.53)),
        _ => None,
    };
    for field in Field::ALL {
        if let Some((x, y, width, height)) = place(field) {
            out.fields.push((field, [at(x - 0.4, y - height * 0.25), at(x + width, y + height * 0.87)], doc.title_value(sheet, field).to_owned()));
        }
    }
    for field in sheet.edited_stamp_fields() {
        let (x,y,width,height) = match field {
            Field::Title => (-190.78,87.63,126.,7.23),
            Field::Project => (-190.78,72.68,127.,4.94),
            Field::Address => (-190.78,66.07,127.,4.94),
            Field::Client => (-164.32,54.35,100.,3.53),
            Field::ProjectNumber => (-170.78,41.77,50.,3.53),
            Field::Phase => (-170.78,37.74,50.,3.53),
            Field::DrawnBy => (-170.78,33.45,50.,3.53),
            Field::Date => (-91.52,33.53,35.,3.53),
            Field::Status => (-91.52,29.27,35.,3.53),
            Field::Number => (-91.52,25.06,35.,3.53),
            _ => continue,
        };
        let banner = field == Field::Title;
        let white = [255,255,255];
        let (left,right,bottom,top) = (x-0.4,x+width,y-height*0.25,y+height*0.87);
        out.polygons.push(crate::drawing2d::Polygon2d {
            points: vec![at(left,bottom),at(right,bottom),at(right,top),at(left,top)],
            color: if banner { purple } else { white },
        });
        let value = if field == Field::Address { &doc.project_address } else { doc.title_value(sheet,field) };
        if !value.is_empty() {
            let face = crate::typeface::Face { bold: banner, ..crate::typeface::Face::of(if banner { &style.fonts.heading } else { &style.fonts.text }) };
            let measured = f64::from(face.measure(value,100.))/100.;
            out.texts.push(Text2d { pen: Pen::Text, text: value.into(), at: at(x,y),
                height: height.min(width/measured.max(0.01))*unit, family: Some(face.family), bold: banner, italic: false,
                color: Some(if banner { white } else { purple }), align: Align::Left, angle: 0. });
        }
    }
}

fn office_unit(paper: [f64; 2], style: &bim_library::house::HouseStyle) -> f64 {
    (style.title_block.width / 180_000.0)
        .min((paper[0] - 0.02) / 280.0)
        .min((paper[1] - 0.03) / 110.0)
}

/// Bottom band reserved by automatic placement, including clearance above the stamp.
pub fn reserved_bottom(paper: [f64; 2], style: &bim_library::house::HouseStyle) -> f64 {
    let style = style.framed();
    if style.has_stamp() {
        98.0 * office_unit(paper, style) + 0.005
    } else {
        0.015 + style.title_block.height() / 1000.0
    }
}

/// Office stamp in its house colours and dimensions. All lettering remains drawing text.
fn office_stamp(out: &mut TitleBlock, doc: &Document, sheet: &crate::document::Sheet, style: &bim_library::house::HouseStyle) {
    use bim_library::house::Field;
    // Physical dimensions, in mm from the lower right paper corner. The house width is
    // the straight 180 mm edge above the stamp, between its two 5 mm corner radii.
    let unit = office_unit(sheet.paper, style);
    let at = |x: f64, y: f64| [sheet.paper[0] + x * unit, y * unit];
    let purple = style.colour("primary").unwrap_or([69, 36, 61]);
    let accent = style.colour("accent").unwrap_or([86, 180, 155]);
    out.bounds = [at(-275., 0.), at(0., 98.)];
    out.owns_frame = true;
    office_frame(out, sheet.paper, unit, purple);
    let mut shape = |points: &[[f64; 2]], color| {
        out.polygons.push(crate::drawing2d::Polygon2d {
            points: points.iter().map(|p| at(p[0], p[1])).collect(),
            color,
        });
    };
    let mut banner = vec![[-62.8, 80.84], [-45.64, 98.]];
    banner.extend(quarter_arc([-195., 93.], 5., 90., 180.));
    banner.push([-200., 80.84]);
    shape(&banner, purple);
    for y in [61.57, 49.62] {
        shape(&[[-190.65, y + 0.065], [-62.8, y + 0.065], [-62.8, y - 0.065], [-190.65, y - 0.065]], accent);
    }
    // the office's mark in the corner, cut off by the paper; `way` is where a round corner points
    let round = |mut points: Vec<[f64; 2]>, at: usize, way: f64| {
        let (p, q) = (points[at], points[at + 1]);
        let radius = (p[0] - q[0]).hypot(p[1] - q[1]) / 2.0 / (2f64.sqrt() - 1.0);
        let (sin, cos) = way.to_radians().sin_cos();
        let centre = [(p[0] + q[0]) / 2.0 - radius * cos, (p[1] + q[1]) / 2.0 - radius * sin];
        points.splice(at..=at + 1, quarter_arc(centre, radius, way - 45., way + 45.));
        points
    };
    shape(&round(vec![[-34.98, 51.64], [-51.35, 35.26], [-51.35, 31.93], [-44.40, 24.98], [-34.98, 34.40]], 1, 180.), purple);
    shape(&round(vec![[-17.85, 33.30], [0., 15.45], [0., 32.50], [-7.95, 40.45], [-10.95, 40.45]], 3, 90.), purple);
    shape(
        &round(vec![[-17.85, 33.30], [-17.85, 50.47], [-25.48, 58.10], [-28.51, 58.10], [-34.97, 51.64], [-34.97, 50.42]], 2, 90.),
        accent,
    );
    shape(&round(vec![[-17.71, 16.38], [-17.71, 33.44], [-33.99, 17.16], [-33.99, 14.54], [-27.02, 7.57]], 2, 180.), accent);
    shape(&[[0., 0.], [0., 15.45], [-0.57, 16.02], [-16.59, 0.]], accent);
    // how wide a text is, in its own height
    let wide = |s: &str, family: &str, bold: bool| {
        crate::typeface::installed_file(family, bold, false).map(|(bytes, _)| bytes)
            .and_then(|bytes| ttf_parser::Face::parse(bytes, 0).ok())
            .map(|font| s.chars().filter_map(|c| font.glyph_hor_advance(font.glyph_index(c)?)).map(f64::from).sum::<f64>() / f64::from(font.units_per_em()))
            .unwrap_or_else(|| s.chars().count() as f64 * 0.55)
            .max(0.01)
    };
    let mut text = |s: &str, x, y, em: f64, width: f64, color, align, bold: bool| {
        if s.trim().is_empty() {
            return;
        }
        let family = if em >= 5.0 { &style.fonts.heading } else { &style.fonts.text };
        let size = em.min(width / wide(s, family, bold));
        out.texts.push(Text2d {
            family: Some(family.as_str().into()),
            bold,
            italic: false,
            pen: Pen::Text,
            color: Some(color),
            at: at(x, y),
            height: size * unit,
            text: s.into(),
            align,
            angle: 0.,
        });
    };
    for (field, x, y, width, height) in [
        (Field::Title, -190.65, 87.52, 125., 5.95),
        (Field::Project, -190.65, 72.97, 127., 4.59),
        (Field::Client, -166.46, 54.57, 102., 3.17),
        (Field::ProjectNumber, -170.65, 42.41, 52., 3.17),
        (Field::Phase, -170.65, 38.18, 52., 3.17),
        (Field::DrawnBy, -170.65, 33.95, 52., 3.17),
        (Field::CheckedBy, -170.65, 29.71, 52., 3.17),
        (Field::Revision, -170.65, 25.48, 52., 3.17),
        (Field::Date, -91.6, 33.95, 38., 3.17),
        (Field::Status, -91.6, 29.71, 38., 3.17),
        (Field::Number, -91.6, 25.48, 38., 3.17),
    ] {
        out.fields.push((field, [at(x - 0.4, y - height * 0.25), at(x + width, y + height * 0.87)], doc.title_value(sheet, field).to_owned()));
    }
    out.fields.insert(2, (Field::Address, [at(-191.05, 66.26 - 4.59 * 0.25), at(-190.65 + 127., 66.26 + 4.59 * 0.87)], doc.project_address.clone()));
    let l = Align::Left;
    // what has yet to be filled in says so, where it goes
    let or = |value: &str, empty: &str| if value.trim().is_empty() { empty.to_owned() } else { value.to_owned() };
    text(&sheet.name, -190.65, 87.52, 5.95, 125., [255; 3], l, true);
    text(&or(doc.title_value(sheet, Field::Project), "PROJECT"), -190.65, 72.97, 4.59, 127., purple, l, true);
    text(&doc.project_address, -190.65, 66.26, 4.59, 127., purple, l, false);
    text("Opdrachtgever:", -190.65, 54.57, 3.17, 24., purple, l, true);
    text(&or(doc.title_value(sheet, Field::Client), "OPDRACHTGEVER"), -166.46, 54.57, 3.17, 102., purple, l, false);
    let office = &style.company;
    let address = format!("{} {}", office.postcode, office.city);
    let phone = if office.phone.is_empty() { String::new() } else { format!("T. {}", office.phone) };
    // (the name alone is in the logo already)
    let alone = [&office.address, &office.city, &office.phone, &office.email, &office.website].iter().all(|v| v.is_empty());
    // one size for the whole address, the longest line staying clear of the paper's edge
    let lines = [(&office.name, true), (&office.address, false), (&address, false), (&phone, false), (&office.email, false), (&office.website, false)];
    let em = lines.iter().map(|(line, bold)| 33. / wide(line, &style.fonts.text, *bold)).fold(2.65, f64::min);
    for (value, y) in [
        (if alone && style.logo.is_some() { &office.phone } else { &office.name }, 90.51),
        (&office.address, 86.84),
        (&address, 83.17),
        (&phone, 75.83),
        (&office.email, 72.16),
        (&office.website, 68.49),
    ] {
        text(value, -40.16, y, em, 39., purple, l, y > 90.);
    }
    text(&office.slogan, -175.2, 11.1, 3.0, 38.3, purple, l, false);
    if !for_construction(doc.title_value(sheet, Field::Status)) {
        text("Tekening ongeschikt voor uitvoeringsfase", -116.6, 14.94, 3.17, 66., accent, l, true);
    }
    text(&printed(), -116.6, 11., 2.47, 60., accent, l, false);
    // what the sheet says itself goes before what its paper and its views come to
    let own = |field, made: String| Some(doc.title_value(sheet, field)).filter(|v| !v.is_empty()).map_or(made, str::to_owned);
    let format = own(Field::Format, paper_format(sheet, style));
    let scale = own(Field::Scale, scale_label(sheet));
    for (column, value_x, fields) in [
        (
            -190.65,
            -170.65,
            [
                ("Projectnr:", doc.title_value(sheet, Field::ProjectNumber), 42.41),
                ("Fase:", doc.title_value(sheet, Field::Phase), 38.18),
                ("Auteur:", doc.title_value(sheet, Field::DrawnBy), 33.95),
                ("Controle:", doc.title_value(sheet, Field::CheckedBy), 29.71),
                ("Revisie:", doc.title_value(sheet, Field::Revision), 25.48),
            ],
        ),
        (
            -116.60,
            -91.60,
            [
                ("Formaat:", format.as_str(), 42.41),
                ("Schaal:", scale.as_str(), 38.18),
                ("1e datum:", doc.title_value(sheet, Field::Date), 33.95),
                ("Status:", doc.title_value(sheet, Field::Status), 29.71),
                ("Tekeningnr:", sheet.number.as_str(), 25.48),
            ],
        ),
    ] {
        for (label, value, y) in fields {
            if matches!(label, "Controle:" | "Revisie:") && value.is_empty() {
                continue;
            }
            text(label, column, y, 3.17, value_x - column - 1., purple, l, true);
            text(value, value_x, y, 3.17, if column < -150. { 52. } else { 38. }, purple, l, false);
        }
    }
    // the revisions there are, each on the row of its letter
    for (i, revision) in sheet.revisions.iter().enumerate().filter(|(_, r)| !(r.date.is_empty() && r.description.is_empty())) {
        let y = 92.24 - i as f64 * 15.;
        text(&format!("{}.", (b'A' + i as u8) as char), -206.22, y, 3.17, 5., purple, l, true);
        text(&revision.date, -208.5, y, 3.17, 64., purple, Align::Right, false);
        for (row, line) in revision.description.lines().take(2).enumerate() {
            text(line, -208.5, y - 4.70 * (row + 1) as f64, 3.17, 64., purple, Align::Right, false);
        }
    }
    out.logo = fitted_logo(style.logo.as_deref(), [at(-192.08, 8.82), at(-152.58, 25.10)]);
}

/// Whether a sheet of status `status` may be built from; only one that says so.
fn for_construction(status: &str) -> bool {
    let status = status.to_lowercase();
    let said = ["definitief", "voor uitvoering", "uitvoeringsgereed", "for construction"].iter().any(|s| status.contains(s));
    said && !["niet", "not ", "concept"].iter().any(|s| status.contains(s))
}

/// When this sheet was put on paper, in the time of this computer; nothing in the browser.
fn printed() -> String {
    #[cfg(not(target_arch = "wasm32"))]
    return chrono::Local::now().format("Printed: %d-%m-%Y | %H:%M").to_string();
    #[cfg(target_arch = "wasm32")]
    String::new()
}

/// Six chords per quadrant match the plotted 5 mm corners and remain vector lines at every zoom.
fn quarter_arc([cx, cy]: [f64; 2], radius: f64, start: f64, end: f64) -> Vec<[f64; 2]> {
    (0..=6)
        .map(|i| {
            let a = (start + (end - start) * f64::from(i) / 6.).to_radians();
            [cx + radius * a.cos(), cy + radius * a.sin()]
        })
        .collect()
}

fn office_frame(out: &mut TitleBlock, [w, h]: [f64; 2], unit: f64, color: [u8; 3]) {
    let [w, h] = [w / unit, h / unit];
    let corners = [
        ([15., 15.], 180., 270.),
        ([w - 205., 15.], 270., 360.),
        ([w - 195., 93.], 180., 90.),
        ([w - 15., 103.], 270., 360.),
        ([w - 15., h - 15.], 0., 90.),
        ([15., h - 15.], 90., 180.),
    ];
    let arcs = corners.map(|(c, a, b)| quarter_arc(c, 5., a, b));
    let mut segment = |a: [f64; 2], b: [f64; 2], width| {
        out.lines.push(Line2d {
            pen: Pen::Frame,
            a: a.map(|v| v * unit),
            b: b.map(|v| v * unit),
            width,
            color: Some(color),
        });
    };
    for (i, arc) in arcs.iter().enumerate() {
        let previous = &arcs[(i + arcs.len() - 1) % arcs.len()];
        segment(previous[6], arc[0], if i == 2 || i == 3 { 0.25 } else { 0.13 });
        for side in arc.windows(2) {
            segment(side[0], side[1], 0.25);
        }
    }
}

fn paper_format(sheet: &crate::document::Sheet, style: &bim_library::house::HouseStyle) -> String {
    style
        .sheets
        .iter()
        .find(|s| (s.width - sheet.paper[0] * 1000.0).abs() < 0.1 && (s.height - sheet.paper[1] * 1000.0).abs() < 0.1)
        .map_or_else(|| format!("{:.0} × {:.0}", sheet.paper[0] * 1000.0, sheet.paper[1] * 1000.0), |s| s.key.clone())
}

fn scale_label(sheet: &crate::document::Sheet) -> String {
    match sheet.views.first() {
        Some(first) if sheet.views.iter().all(|v| v.scale == first.scale) => format!("1:{}", first.scale),
        Some(_) => "div.".to_owned(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_block_is_lettered_in_the_typefaces_of_the_house_style() {
        let mut doc = Document::default();
        let key = doc.add_sheet("Ground floor");
        let mut style = bim_library::house::HouseStyle::starter();
        style.company.name = "Office".into();
        let texts = |style: &bim_library::house::HouseStyle| title_block(&doc, doc.sheet(&key).unwrap(), style).texts;
        // the suite's own style, and a typeface this computer lacks: the drawing's own lettering
        assert!(texts(&style).iter().all(|t| t.family.is_none()));
        style.fonts.text = "No Such Family 12345".into();
        let plain = texts(&style);
        assert!(plain.iter().all(|t| t.family.is_none()));
        // (a computer without this family has nothing to show)
        if !crate::typeface::Face::of("Arial").installed() {
            return;
        }
        style.fonts.heading = "Arial".into();
        let lettered = texts(&style);
        let family = |value: &str| lettered.iter().find(|t| t.text == value).unwrap().family.as_deref();
        assert_eq!((family("Office"), family("Ground floor")), (Some("Arial"), Some("Arial")), "the company and the title in the headings' typeface");
        assert_eq!(lettered.iter().filter(|t| t.family.is_some()).count(), 2, "the rest in the typeface of running text");
        // each stands where it stood
        assert!(plain.iter().zip(&lettered).all(|(a, b)| a.text == b.text && a.at == b.at));
    }

    #[test]
    fn only_a_sheet_that_says_so_may_be_built_from() {
        for status in ["Definitief", "Voor uitvoering", "UITVOERINGSGEREED"] {
            assert!(for_construction(status), "{status}");
        }
        for status in ["", "Concept", "Ter controle", "Niet voor uitvoering", "Concept definitief ontwerp"] {
            assert!(!for_construction(status), "{status}");
        }
    }
}
