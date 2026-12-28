//! Picking and changing what a view draws that is no model: the signs of its drawing (texts with
//! their leaders, lines, bars cut across, marks of nets, of sections and of heights, frames of
//! details, filled areas), the regions filled on it, its own lines and dimensions, and its crop.
//!
//! A click picks what is drawn under it, as it is drawn there; Tab goes on to what lies under
//! that, and in the end to the model. What is picked is lit, its points stand as grips, and it can
//! be dragged, typed at in the right pane and removed: each one step to take back.

use super::marks::{draw_art, near, MarkPick, MarksState, ViewMarks, PICK};
use crate::app::{App, Message};
use crate::document::ShapeKind;
use crate::measure::hover::Screen;
use crate::signs::edit::{self, Field, Switch};
use crate::theme::Palette;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::{column, text, text_input, Row};
use iced::{Color, Element, Point, Size};
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;
use std::sync::Arc;

/// How near the pointer must come to a point of what is picked to take hold of it, and how far a
/// press must go to be a drag (logical pixels).
const HOLD: f32 = 7.0;
const STIR: f32 = 3.0;

/// What is picked on the drawing being dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkDrag {
    pub pick: MarkPick,
    /// The point of it taken hold of; none: all of it.
    pub grip: Option<usize>,
    from: [f64; 2],
    press: Point,
    /// How far it went, once it is a drag.
    pub by: Option<[f64; 2]>,
}

fn add(q: [f64; 2], d: [f64; 2]) -> [f64; 2] {
    [q[0] + d[0], q[1] + d[1]]
}

/// The points of a region, as its grips are counted.
fn fill_points(fill: &crate::document::Fill) -> Vec<[f64; 2]> {
    fill.loops.iter().flatten().copied().collect()
}

fn fill_moved(fill: &crate::document::Fill, grip: Option<usize>, by: [f64; 2]) -> crate::document::Fill {
    let mut out = fill.clone();
    for (k, q) in out.loops.iter_mut().flatten().enumerate() {
        if grip.is_none_or(|g| g == k) {
            *q = add(*q, by);
        }
    }
    out
}

/// The points of lines drawn that can be taken hold of. Of a line, a polyline or a region its
/// corners, each once, and of one straight line its middle after them; of a rectangle its four
/// corners; of a circle and an ellipse the middle and the four ends of the axes; of an arc its
/// start, its middle and its end. A spline has grips of its own (`ViewMarks::spline_picked`).
fn line_points(lines: &[[[f64; 2]; 2]], kind: Option<ShapeKind>) -> Vec<[f64; 2]> {
    match kind {
        None | Some(ShapeKind::Polyline | ShapeKind::Region | ShapeKind::Hatched(_) | ShapeKind::Mask) => {
            let mut out: Vec<[f64; 2]> = Vec::new();
            for q in lines.iter().flatten() {
                if !out.contains(q) {
                    out.push(*q);
                }
            }
            if let [[a, b]] = lines {
                out.push([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
            }
            out
        }
        Some(ShapeKind::Rectangle) if lines.len() == 4 => lines.iter().map(|l| l[0]).collect(),
        Some(ShapeKind::Circle | ShapeKind::Ellipse) => match axes(lines) {
            Some((c, a, b)) => vec![c, add(c, a), add(c, b), add(c, a.map(|v| -v)), add(c, b.map(|v| -v))],
            None => Vec::new(),
        },
        Some(ShapeKind::Arc) if lines.len() >= 2 => vec![lines[0][0], lines[lines.len() / 2][0], lines[lines.len() - 1][1]],
        _ => Vec::new(),
    }
}

/// The middle of the circle or the ellipse these chords are of, and its two half axes from there.
fn axes(lines: &[[[f64; 2]; 2]]) -> Option<([f64; 2], [f64; 2], [f64; 2])> {
    let n = lines.len();
    if n < 8 || n % 4 != 0 {
        return None;
    }
    let c = lines.iter().fold([0.0, 0.0], |c, l| [c[0] + l[0][0] / n as f64, c[1] + l[0][1] / n as f64]);
    let half = |k: usize| [lines[k][0][0] - c[0], lines[k][0][1] - c[1]];
    let (a, b) = (half(0), half(n / 4));
    ((a[0] * b[1] - a[1] * b[0]).abs() > 1e-12).then_some((c, a, b))
}

/// The lines of a shape with point `grip` of [`line_points`] taken along by `by`: a corner of
/// a line or a polyline alone, the middle of a line all of it; a corner of a rectangle with the
/// two beside it, so it stays a rectangle about its opposite corner; the middle of a circle or
/// an ellipse all of it, a point on a circle its radius, the end of an axis of an ellipse the
/// length of that axis; a point of an arc the arc through its three points. None when it would
/// be nothing.
fn lines_reshaped(lines: &[[[f64; 2]; 2]], kind: Option<ShapeKind>, grip: usize, by: [f64; 2]) -> Option<Vec<[[f64; 2]; 2]>> {
    let points = line_points(lines, kind);
    let held = *points.get(grip)?;
    let to = add(held, by);
    match kind {
        None | Some(ShapeKind::Polyline | ShapeKind::Region | ShapeKind::Hatched(_) | ShapeKind::Mask) if lines.len() == 1 && grip == 2 => Some(lines.iter().map(|l| l.map(|q| add(q, by))).collect()),
        None | Some(ShapeKind::Polyline | ShapeKind::Region | ShapeKind::Hatched(_) | ShapeKind::Mask) => Some(lines.iter().map(|l| l.map(|q| if q == held { to } else { q })).collect()),
        Some(ShapeKind::Rectangle) => {
            // its own two ways, which a rectangle drawn on a side has askew
            let across = points[(grip + 2) % 4];
            let way = |a: [f64; 2], b: [f64; 2]| { let (x, y) = (b[0] - a[0], b[1] - a[1]); let long = x.hypot(y); (long > 1e-9).then(|| [x / long, y / long]) };
            let (u, v) = (way(across, points[(grip + 3) % 4])?, way(across, points[(grip + 1) % 4])?);
            let (dx, dy) = (to[0] - across[0], to[1] - across[1]);
            let (along, up) = (dx * u[0] + dy * u[1], dx * v[0] + dy * v[1]);
            if along.abs() < 1e-6 || up.abs() < 1e-6 {
                return None;
            }
            let mut corners = points.clone();
            corners[grip] = [across[0] + u[0] * along + v[0] * up, across[1] + u[1] * along + v[1] * up];
            corners[(grip + 3) % 4] = [across[0] + u[0] * along, across[1] + u[1] * along];
            corners[(grip + 1) % 4] = [across[0] + v[0] * up, across[1] + v[1] * up];
            Some((0..4).map(|k| [corners[k], corners[(k + 1) % 4]]).collect())
        }
        Some(ShapeKind::Circle | ShapeKind::Ellipse) if grip == 0 => Some(lines.iter().map(|l| l.map(|q| add(q, by))).collect()),
        Some(ShapeKind::Circle | ShapeKind::Ellipse) => {
            let (c, a, b) = axes(lines)?;
            let (dx, dy) = (to[0] - c[0], to[1] - c[1]);
            // how much longer the axis held gets: of a circle both by as much
            let held = if grip % 2 == 1 { a } else { b };
            let sign = if grip > 2 { -1.0 } else { 1.0 };
            let long = held[0] * held[0] + held[1] * held[1];
            let (along, beside) = if kind == Some(ShapeKind::Circle) {
                let by = dx.hypot(dy) / long.sqrt();
                (by, by)
            } else {
                (sign * (dx * held[0] + dy * held[1]) / long, 1.0)
            };
            if along < 1e-6 {
                return None;
            }
            let (p, q) = if grip % 2 == 1 { (along, beside) } else { (beside, along) };
            let det = a[0] * b[1] - a[1] * b[0];
            Some(lines.iter().map(|l| l.map(|at| {
                // along its two half axes, each as much longer
                let (x, y) = (at[0] - c[0], at[1] - c[1]);
                let (u, v) = ((x * b[1] - y * b[0]) / det * p, (a[0] * y - a[1] * x) / det * q);
                [c[0] + a[0] * u + b[0] * v, c[1] + a[1] * u + b[1] * v]
            })).collect())
        }
        Some(ShapeKind::Arc) => {
            let mut three = [points[0], points[1], points[2]];
            three[grip] = to;
            let arc = super::marks::DrawKind::Arc.shape_lines(&three);
            (arc.len() >= 2).then_some(arc)
        }
        _ => None,
    }
}

/// What a sign is called.
fn sign_name(kind: Option<&str>, leads: bool, l: Language) -> &'static str {
    match kind {
        Some("net") => l.text("Netteken", "Net mark"),
        Some("slab") => l.text("Dikte en peil van de plaat", "Slab thickness and level"),
        Some("section") => l.text("Doorsnedeteken", "Section mark"),
        Some("callout") => l.text("Detailkader", "Detail frame"),
        Some("level") => l.text("Peilmaat", "Level mark"),
        Some("leader") if leads => l.text("Tekst met leider", "Text with leader"),
        Some("leader") => l.text("Tekst", "Text"),
        Some("dots") => l.text("Staven in doorsnede", "Bars cut across"),
        Some("area") => l.text("Gevuld vlak", "Filled area"),
        Some("cloud") => l.text("Wijzigingswolk", "Revision cloud"),
        Some("repeat") => l.text("Herhaaldetail", "Repeating detail"),
        Some("angle") => l.text("Hoekmaat", "Angular dimension"),
        Some("radius") => l.text("Straal of diameter", "Radius or diameter"),
        Some("arc-length") => l.text("Booglengte", "Arc length"),
        Some("coordinate") => l.text("Coördinaat", "Coordinate"),
        Some("slope") => l.text("Helling", "Slope"),
        _ => l.text("Lijn", "Line"),
    }
}

impl App {
    /// Whether what is picked is still there (a step taken back can have removed it).
    pub(crate) fn mark_stands(&self, pick: MarkPick) -> bool {
        let Some(view) = self.shown_view() else { return false };
        match pick {
            MarkPick::Sign(k) => k < self.document.view_signs(view).len(),
            MarkPick::Fill(k) => k < self.document.own_fills(view).len(),
            MarkPick::Crop => self.shown_crop().is_some(),
            _ => true,
        }
    }

    /// What is picked on `view`, or one point of it, was dragged this far. One step to take back.
    pub fn drag_mark(&mut self, view: &str, pick: MarkPick, grip: Option<usize>, by: [f64; 2]) {
        if !self.annotates || !by.iter().all(|v| v.is_finite()) {
            return;
        }
        match (pick, grip) {
            (MarkPick::Sign(k), _) => {
                let Some(sign) = self.document.view_signs(view).get(k) else { return };
                let sign = match grip {
                    Some(g) => edit::reshaped(sign, g, by),
                    None => edit::carried(sign, by),
                };
                self.document.set_sign(view, k, sign);
            }
            (MarkPick::Fill(k), _) => {
                let Some(fill) = self.document.own_fills(view).get(k).map(|f| fill_moved(f, grip, by)) else { return };
                self.document.set_fill(view, k, Some(fill));
            }
            (MarkPick::Line(k), Some(g)) => {
                let (run, kind) = self.document.shape_of(view, k);
                let Some(next) = self.document.view_lines(view).get(run.clone()).and_then(|lines| lines_reshaped(lines, kind, g, by)) else { return };
                // (an arc may have more or fewer chords now: its first line stays picked)
                if self.document.set_shape_lines(view, k, next) {
                    self.mark_pick = Some(MarkPick::Line(run.start));
                }
            }
            _ => self.shift_mark(view, pick, by),
        }
    }

    /// What is typed for the sign or the region picked; it changes as soon as that says something.
    /// While a sign's tool is on it is typed for the sign that places next.
    pub fn type_mark(&mut self, field: Field, typed: String) {
        if let Some(super::marks::DrawKind::Sign(sign)) = self.draw_tool.filter(|_| self.annotates) {
            return self.type_draft(sign, field, typed);
        }
        let (Some(view), Some(pick), true) = (self.shown_view().map(str::to_string), self.mark_pick, self.annotates) else { return };
        match pick {
            MarkPick::Sign(k) => {
                if let Some(sign) = self.document.view_signs(&view).get(k).and_then(|s| edit::retyped(s, field, &typed)) {
                    self.document.set_sign(&view, k, sign);
                }
            }
            MarkPick::Fill(k) => {
                if let (Some(fill), Some(color)) = (self.document.own_fills(&view).get(k).cloned(), edit::colour_typed(&typed)) {
                    self.document.set_fill(&view, k, Some(crate::document::Fill { color, ..fill }));
                }
            }
            MarkPick::Note(k) if field == Field::Turn => {
                let typed = if typed.trim().is_empty() { Some(0.0) } else { crate::document::typed_number(&typed) };
                if let (Some(typed), Some(now)) = (typed, self.document.view_notes(&view).and_then(|n| n.get(k)).map(|n| n.angle)) {
                    self.document.turn_note(&view, k, typed.to_radians() - now, &|q| q);
                }
            }
            _ => return,
        }
        self.modeller.mark_typed = Some((field, typed));
    }

    /// What can be set of `sign`, one of `view` or the one a tool places on it next.
    pub(crate) fn sign_rows(&self, mut rows: iced::widget::Column<'static, Message>, view: &str, sign: &serde_json::Value, p: Palette, l: Language) -> iced::widget::Column<'static, Message> {
        use crate::app::common::view_props::Choice;
        let kind = sign["kind"].as_str();
        let mut switches: Vec<Element<'static, Message>> = Vec::new();
        for f in edit::fields(sign) {
            let name = match (f, kind) {
                (Field::Text(0), Some("net")) => l.text("Horizontaal", "Horizontal"),
                (Field::Text(_), Some("net")) => l.text("Verticaal", "Vertical"),
                (Field::Text(0), Some("slab")) => l.text("Dikte", "Thickness"),
                (Field::Text(_), Some("slab")) => l.text("Bovenkant", "Top"),
                (Field::Text(0), Some("cloud")) => l.text("Wijziging", "Revision"),
                (Field::Text(0), _) => l.text("Tekst", "Text"),
                (Field::Text(_), _) => "",
                (Field::Name, _) => l.text("Naam", "Name"),
                (Field::Width, _) => l.text("Lijndikte (mm)", "Line width (mm)"),
                (Field::Size, Some("dots")) => l.text("Grootte (mm)", "Size (mm)"),
                (Field::Size, _) => l.text("Letterhoogte (mm)", "Text height (mm)"),
                (Field::Dashes, _) => l.text("Streepjes (mm)", "Dashes (mm)"),
                (Field::Length, Some("cloud")) => l.text("Boogje (mm)", "Bump (mm)"),
                (Field::Length, _) => l.text("Lengte (mm)", "Length (mm)"),
                (Field::Colour, _) => l.text("Kleur", "Colour"),
                (Field::Hatch, _) => l.text("Arcering", "Hatch"),
                (Field::View, _) => l.text("Van weergave", "Of view"),
                (Field::Layers(0), _) => l.text("Lagen horizontaal", "Layers horizontal"),
                (Field::Layers(_), _) => l.text("Lagen verticaal", "Layers vertical"),
                (Field::Step, _) => l.text("Afstand (mm)", "Spacing (mm)"),
                (Field::Motif, _) => l.text("Detail", "Detail"),
                (Field::Depth, _) => l.text("Diepte (mm)", "Depth (mm)"),
                (Field::Head, _) => l.text("Pijlpunt (mm)", "Arrow point (mm)"),
                (Field::HeadWidth, _) => l.text("Breedte punt (mm)", "Point width (mm)"),
                (Field::NameRight, _) => l.text("Naam opzij (mm)", "Name aside (mm)"),
                (Field::NameUp, _) => l.text("Naam omhoog (mm)", "Name up (mm)"),
                (Field::Turn, _) => l.text("Hoek (°)", "Angle (°)"),
                (Field::Switch(Switch::Bold), _) => l.text("Vet", "Bold"),
                (Field::Switch(Switch::Italic), _) => l.text("Cursief", "Italic"),
                (Field::Switch(Switch::Frame), _) => l.text("Kader", "Box"),
                (Field::Switch(Switch::Hollow), _) => l.text("Open", "Hollow"),
                (Field::Switch(Switch::Diagonal), _) => l.text("Diagonaal van het veld", "Diagonal of the field"),
                (Field::Switch(Switch::Diameter), _) => l.text("Diameter", "Diameter"),
                (Field::Switch(Switch::OtherSide), _) => l.text("Andere kant", "Other side"),
                (Field::Switch(Switch::Flipped), _) => l.text("Andere kijkrichting", "Flip direction"),
            };
            let now = edit::typed(sign, f);
            match f {
                Field::Switch(_) => {
                    let on = now == "on";
                    let next = if on { String::new() } else { "on".to_string() };
                    switches.push(button(text(name).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(Message::TypeMark(f, next)).into());
                }
                Field::View => {
                    let sections = self.document.sections().iter().filter(|s| !s.is_isometric()).map(|s| (&s.path, &s.name));
                    let plans = self.document.plans().iter().filter(|_| kind == Some("callout")).map(|v| (&v.path, &v.name));
                    let mut all = vec![Choice { key: String::new(), label: l.text("Geen", "None").to_string() }];
                    all.extend(sections.chain(plans).filter(|(path, _)| path.as_str() != view).map(|(path, name)| Choice { key: path.clone(), label: name.clone() }));
                    let chosen = all.iter().find(|c| c.key == now).or(all.first()).cloned();
                    let pick = openaec_ui::design::a11y::menu::pick_list(all, chosen, move |c: Choice| Message::TypeMark(f, c.key)).label(name).text_size(12).padding([3, 6]).width(iced::Fill);
                    rows = rows.push(iced::widget::row![iced::widget::container(text(name).size(12).color(p.text_secondary)).width(92), pick].spacing(4).align_y(iced::Alignment::Center));
                }
                Field::Motif => {
                    let all: Vec<Choice> = crate::signs::repeat::MOTIFS.iter().map(|(key, ..)| Choice { key: key.to_string(), label: match *key {
                        "insulation" => l.text("Isolatie", "Insulation"),
                        "batten" => l.text("Regels", "Battens"),
                        "ground" => l.text("Maaiveld", "Ground"),
                        _ => l.text("Metselwerk", "Brickwork"),
                    }.to_string() }).collect();
                    let chosen = all.iter().find(|c| c.key == now).cloned();
                    let pick = openaec_ui::design::a11y::menu::pick_list(all, chosen, move |c: Choice| Message::TypeMark(f, c.key)).label(name).text_size(12).padding([3, 6]).width(iced::Fill);
                    rows = rows.push(iced::widget::row![iced::widget::container(text(name).size(12).color(p.text_secondary)).width(92), pick].spacing(4).align_y(iced::Alignment::Center));
                }
                Field::Hatch => {
                    let lang = crate::app::kinds::library::explorer_tab::lang(l);
                    let mut all = vec![Choice { key: String::new(), label: l.text("Geen: alleen de kleur", "None: the colour alone").to_string() }];
                    all.extend(bim_library::hatch::catalogue().iter().map(|h| Choice { key: h.key.clone(), label: format!("{} ({})", h.name(lang), h.set.name()) }));
                    let chosen = all.iter().find(|c| c.key == now).cloned();
                    let pick = openaec_ui::design::a11y::menu::pick_list(all, chosen, move |c: Choice| Message::TypeMark(f, c.key)).label(name).text_size(12).padding([3, 6]).width(iced::Fill);
                    rows = rows.push(iced::widget::row![iced::widget::container(text(name).size(12).color(p.text_secondary)).width(92), pick].spacing(4).align_y(iced::Alignment::Center));
                }
                _ => rows = self.sign_field(rows, name, f, now, p),
            }
        }
        if switches.is_empty() { rows } else { rows.push(Row::with_children(switches).spacing(4).wrap()) }
    }

    /// How the text `k` of `view` is turned, to type.
    pub(crate) fn note_turn_row(&self, view: &str, k: usize, p: Palette, l: Language) -> Element<'static, Message> {
        let now = self.document.view_notes(view).and_then(|n| n.get(k)).map_or(0.0, |n| n.angle.to_degrees());
        self.sign_field(column![], l.text("Hoek (°)", "Angle (°)"), Field::Turn, ((now * 100.0).round() / 100.0).to_string(), p).into()
    }

    /// A field of the pane to type in, with what is being typed in it.
    fn sign_field(&self, rows: iced::widget::Column<'static, Message>, name: &'static str, field: Field, now: String, p: Palette) -> iced::widget::Column<'static, Message> {
        let shown = self.modeller.mark_typed.as_ref().filter(|(f, _)| *f == field).map_or(now, |(_, typed)| typed.clone());
        let input = crate::app::view_props::said_field(text_input("", &shown).on_input(move |t| Message::TypeMark(field, t)).size(12).padding([3, 6]), name, &shown);
        rows.push(iced::widget::row![iced::widget::container(text(name).size(12).color(p.text_secondary)).width(92), input].spacing(4).align_y(iced::Alignment::Center))
    }

    /// What the right pane says of the sign, the region or the crop picked: what can be typed for
    /// it, and what can be done with it.
    pub(crate) fn mark_fields(&self, view: &str, pick: MarkPick, p: Palette, l: Language) -> Element<'static, Message> {
        let hint = |line: &'static str| text(line).size(12).color(p.text_secondary);
        let tool = |label: &'static str, message: Message| -> Element<'static, Message> {
            button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(message).into()
        };
        let mut rows = column![].spacing(6);
        let mut tools: Vec<Element<'static, Message>> = Vec::new();
        match pick {
            MarkPick::Sign(k) => {
                let Some(sign) = self.document.view_signs(view).get(k) else { return rows.into() };
                let kind = sign["kind"].as_str();
                rows = rows.push(hint(sign_name(kind, sign["lines"].as_array().is_some_and(|a| !a.is_empty()), l)));
                rows = self.sign_rows(rows, view, sign, p, l);
                if kind == Some("leader") {
                    tools.push(tool(l.text("Leider erbij", "Add leader"), Message::AddLeader));
                }
                if kind == Some("callout") && sign["view"].as_str().is_none_or(|of| self.document.view_name(of).is_none()) {
                    tools.push(tool(l.text("Detail maken", "Make detail"), Message::MakeDetail));
                }
                if let Some(of) = sign["view"].as_str().filter(|of| self.document.view_name(of).is_some()) {
                    tools.push(tool(l.text("Weergave openen", "Open view"), Message::OpenPlan(Arc::from(of))));
                }
                tools.push(tool(l.text("Verwijderen", "Remove"), Message::RemoveMark));
            }
            MarkPick::Fill(k) => {
                let Some(fill) = self.document.own_fills(view).get(k) else { return rows.into() };
                let [r, g, b] = fill.color;
                rows = rows.push(hint(l.text("Gevuld vlak", "Filled area")));
                rows = self.sign_field(rows, l.text("Kleur", "Colour"), Field::Colour, format!("#{r:02x}{g:02x}{b:02x}"), p);
                tools.push(tool(l.text("Verwijderen", "Remove"), Message::RemoveMark));
            }
            MarkPick::Crop => {
                rows = rows.push(hint(l.text("Bijsnijding van de weergave", "Crop of the view")));
                if let Some((lo, hi)) = self.shown_crop() {
                    rows = rows.push(text(format!("{:.0} × {:.0} mm", (hi[0] - lo[0]) * 1000.0, (hi[1] - lo[1]) * 1000.0)).size(12));
                }
                rows = rows.push(hint(l.text("Sleep een zijde om meer of minder te tonen.", "Drag a side to show more or less.")));
                tools.push(tool(l.text("Bijsnijden opheffen", "Show all"), Message::RemoveMark));
            }
            _ => {}
        }
        rows.push(Row::with_children(tools).spacing(4).wrap()).into()
    }
}

impl ViewMarks {
    /// How far `pointer` is from the signs of the view within reach, nearest first; of those as
    /// near the one drawn last, which lies on top.
    fn signs_at(&self, screen: &Screen, pointer: Point) -> Vec<(f32, MarkPick)> {
        let Some(q) = self.at(screen, pointer) else { return Vec::new() };
        // pixels of a metre here
        let metre = self.paper(screen, q) / self.scale.max(1e-9) as f32;
        if metre <= 0.0 {
            return Vec::new();
        }
        let reach = f64::from(PICK / metre);
        let mut out: Vec<(f32, MarkPick)> = self.sign_parts.iter().enumerate().rev()
            .filter_map(|(k, part)| Some((edit::distance(self.art.get(part.clone())?, q, reach)? as f32 * metre, MarkPick::Sign(k))))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    /// The regions filled on the view under the pointer, the one on top first. Where the model is
    /// cut, its cut face lies over them.
    fn fills_at(&self, screen: &Screen, pointer: Point) -> Vec<MarkPick> {
        let Some(q) = self.at(screen, pointer).filter(|_| self.own_fills > 0) else { return Vec::new() };
        let cut = self.cut.iter().flat_map(|c| &c.fills).any(|f| f.element.is_some() && bim_core::predicates::in_loops(&f.loops, q));
        (0..self.own_fills.min(self.fills.len())).rev().filter(|k| !cut && bim_core::predicates::in_loops(&self.fills[*k].loops, q)).map(MarkPick::Fill).collect()
    }

    /// The side of the view's crop under the pointer.
    fn crop_side_at(&self, screen: &Screen, pointer: Point) -> Option<crate::app::paper::Side> {
        use crate::app::paper::Side;
        // (the frame of a view that shows all there is, only while it stands to be seen)
        let (lo, hi) = self.crop.or(self.crop_region.filter(|_| self.crop_frame))?;
        [(Side::Left, lo, [lo[0], hi[1]]), (Side::Right, [hi[0], lo[1]], hi), (Side::Bottom, lo, [hi[0], lo[1]]), (Side::Top, [lo[0], hi[1]], hi)]
            .into_iter()
            .find(|(_, a, b)| self.px(screen, *a).zip(self.px(screen, *b)).is_some_and(|(a, b)| near(a, b, pointer) <= PICK))
            .map(|(side, ..)| side)
    }

    /// Everything of the drawing under the pointer that can be picked, in the order Tab takes it:
    /// first what a click picks. Texts go first, then the nearest line; a filled region and an
    /// image lie under those, and the edge of the crop comes last.
    pub fn marks_at(&self, screen: &Screen, pointer: Point) -> Vec<MarkPick> {
        let mut out = self.notes_at(screen, pointer);
        let signs = self.signs_at(screen, pointer);
        let over_symbol = !self.symbol_hits.is_empty() && self.at(screen, pointer).is_some_and(|q| {
            let tolerance = f64::from(PICK) * self.scale / f64::from(self.paper(screen, q).max(1.0));
            self.symbol_hits.iter().any(|h| h.contains(q, tolerance))
        });
        let lines = if over_symbol { Vec::new() } else { self.lines_at(screen, pointer) };
        let first = signs.first().zip(lines.first()).is_none_or(|(s, o)| s.0 <= o.0);
        let signs = signs.into_iter().map(|(_, m)| m);
        let lines = lines.into_iter().map(|(_, m)| m);
        if first {
            out.extend(signs.chain(lines));
        } else {
            out.extend(lines.chain(signs));
        }
        if !over_symbol {
            out.extend(self.section_at(screen, pointer).map(|(k, _)| MarkPick::Section(k)));
            out.extend(self.fills_at(screen, pointer));
            if let Some(q) = self.at(screen, pointer) {
                out.extend((0..self.images.len()).rev().filter(|&k| self.images[k].contains(q)).map(MarkPick::Image));
            }
            out.extend(self.crop_side_at(screen, pointer).map(|_| MarkPick::Crop));
        }
        out
    }

    /// The points of what is picked that can be taken hold of, as they are counted in a drag.
    pub fn picked_points(&self) -> Vec<[f64; 2]> {
        self.hold_points()
    }

    /// The points of what is picked that can be taken hold of.
    fn hold_points(&self) -> Vec<[f64; 2]> {
        if !self.edits || self.busy() || self.transforming {
            return Vec::new();
        }
        match self.pick {
            Some(MarkPick::Sign(_)) => self.picked_sign.as_ref().map(edit::grips).unwrap_or_default(),
            Some(MarkPick::Fill(k)) => self.fills.get(k).map(fill_points).unwrap_or_default(),
            Some(MarkPick::Line(k)) if k < self.own_lines && self.more.len() < 2 => self.lines.get(self.run_of(k)).map(|lines| line_points(lines, self.kind_of(k))).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// What kind of shape own line `k` is of.
    fn kind_of(&self, k: usize) -> Option<ShapeKind> {
        if self.groups.iter().any(|g| g.contains(&k)) {
            return Some(ShapeKind::Group);
        }
        self.shapes.iter().find(|s| s.run().contains(&k)).map(|s| s.kind)
    }

    /// A press on a point of what is picked, or (`on`) on what is picked itself: the drag of it.
    pub(crate) fn hold(&self, screen: &Screen, p: Point, on: Option<MarkPick>) -> Option<MarkDrag> {
        let pick = self.pick.filter(|_| self.edits)?;
        let grip = match on {
            Some(on) if on == pick && matches!(pick, MarkPick::Sign(_) | MarkPick::Fill(_) | MarkPick::Line(_)) => None,
            Some(_) => return None,
            None => Some(
                self.hold_points().iter().enumerate()
                    .filter_map(|(k, q)| Some((k, self.px(screen, *q)?.distance(p))))
                    .filter(|(_, d)| *d <= HOLD)
                    .min_by(|a, b| a.1.total_cmp(&b.1))?
                    .0,
            ),
        };
        Some(MarkDrag { pick, grip, from: self.at(screen, p)?, press: p, by: None })
    }

    /// The side of the crop picked that is taken hold of.
    pub(crate) fn crop_hold(&self, screen: &Screen, p: Point) -> Option<crate::app::paper::Side> {
        (self.pick == Some(MarkPick::Crop) && self.edits).then(|| self.crop_side_at(screen, p))?
    }

    /// The pointer went to `p` in a drag of what is picked.
    pub(crate) fn haul(&self, screen: &Screen, drag: &mut MarkDrag, p: Point) -> Option<()> {
        if drag.by.is_some() || drag.press.distance(p) > STIR {
            // a point of a line drawn snaps as it is drawn; all else goes as far as the pointer
            let (from, to) = match (drag.pick, drag.grip) {
                (MarkPick::Line(k), Some(g)) => (*self.hold_points().get(g)?, self.grip_to(screen, p, k)?),
                _ => (drag.from, self.at(screen, p)?),
            };
            drag.by = Some([to[0] - from[0], to[1] - from[1]]);
        }
        Some(())
    }

    /// Tab: what comes after the mark picked where it was clicked, and past the last the model
    /// under it. None when nothing was clicked there, so Tab is what it was.
    pub(crate) fn next_mark(&self, state: &mut MarksState, screen: &Screen, size: Size) -> Option<Message> {
        let (q, marks, k) = state.cycle.as_mut()?;
        let at = self.px(screen, *q)?;
        // something else was picked since
        if self.busy() || self.transforming || (*k < marks.len() && self.pick != Some(marks[*k])) || (*k >= marks.len() && self.pick.is_some()) {
            return None;
        }
        *k = if *k >= marks.len() { 0 } else { *k + 1 };
        Some(match marks.get(*k) {
            Some(mark) => Message::PickMark(Some(*mark)),
            None => Message::PickUnder { x: at.x, y: at.y, width: size.width, height: size.height },
        })
    }

    /// What is picked, lit as the view draws it, where a drag has it now, and its grips.
    pub(crate) fn draw_picked_mark(&self, frame: &mut Frame, screen: &Screen, drag: Option<&MarkDrag>) {
        let accent = self.palette.accent;
        let paper = if !self.on_paper { self.palette.viewport } else if self.palette.dark { Color::from_rgb(0.16, 0.16, 0.18) } else { Color::WHITE };
        let moved = drag.filter(|d| Some(d.pick) == self.pick).and_then(|d| Some((d.grip, d.by?)));
        let mut points = self.hold_points();
        match self.pick {
            Some(MarkPick::Sign(k)) => {
                let ink = [accent.r, accent.g, accent.b].map(|v| (v * 255.0).round() as u8);
                let Some(sign) = &self.picked_sign else { return };
                let changed = moved.map(|(grip, by)| grip.map_or_else(|| edit::carried(sign, by), |g| edit::reshaped(sign, g, by)));
                let redrawn = changed.as_ref().map(|s| edit::one(&crate::document::Document::default(), s, self.scale));
                let ops = match (&redrawn, self.sign_parts.get(k).and_then(|part| self.art.get(part.clone()))) {
                    (Some(ops), _) => &ops[..],
                    (None, Some(ops)) => ops,
                    (None, None) => return,
                };
                if let Some(s) = changed.as_ref().filter(|_| !points.is_empty()) {
                    points = edit::grips(s);
                }
                draw_art(frame, &edit::lit(ops, ink), accent, paper, &|q| self.px(screen, q), self.paper(screen, [0.0, 0.0]) / 1000.0);
            }
            Some(MarkPick::Fill(k)) => {
                let Some(fill) = self.fills.get(k) else { return };
                let fill = moved.map_or_else(|| fill.clone(), |(grip, by)| fill_moved(fill, grip, by));
                if !points.is_empty() {
                    points = fill_points(&fill);
                }
                let outline = Path::new(|path| {
                    for on in fill.loops.iter().filter_map(|l| l.iter().map(|q| self.px(screen, *q)).collect::<Option<Vec<_>>>()).filter(|on| on.len() > 2) {
                        path.move_to(on[0]);
                        for q in &on[1..] {
                            path.line_to(*q);
                        }
                        path.close();
                    }
                });
                frame.fill(&outline, canvas::Fill { style: canvas::Style::Solid(Color { a: 0.2, ..accent }), rule: canvas::fill::Rule::EvenOdd });
                frame.stroke(&outline, Stroke::default().with_color(accent).with_width(2.0));
            }
            Some(MarkPick::Line(k)) => {
                if let (Some((grip, by)), Some(lines)) = (moved, self.lines.get(self.run_of(k))) {
                    // all of it carried along, or as the point held reshapes it
                    let kind = self.kind_of(k);
                    let next: Vec<[[f64; 2]; 2]> = match grip {
                        Some(g) => lines_reshaped(lines, kind, g, by).unwrap_or_else(|| lines.to_vec()),
                        None => lines.iter().map(|l| l.map(|q| add(q, by))).collect(),
                    };
                    let path = Path::new(|path| {
                        for line in &next {
                            if let (Some(a), Some(b)) = (self.px(screen, line[0]), self.px(screen, line[1])) {
                                path.move_to(a);
                                path.line_to(b);
                            }
                        }
                    });
                    frame.stroke(&path, Stroke::default().with_color(accent).with_width(1.5));
                    if !points.is_empty() {
                        points = line_points(&next, kind);
                    }
                }
            }
            _ => {}
        }
        for at in points.iter().filter_map(|q| self.px(screen, *q)) {
            let grip = Path::rectangle(Point::new(at.x - 3.5, at.y - 3.5), Size::new(7.0, 7.0));
            frame.fill(&grip, paper);
            frame.stroke(&grip, Stroke::default().with_color(accent).with_width(1.5));
        }
    }
}

impl ViewMarks {
    /// How far `pointer` is from dimension `k`: its line, its witness lines and its figures.
    pub(crate) fn dimension_near(&self, screen: &Screen, k: usize, pointer: Point) -> Option<f32> {
        let d = self.dimensions.get(k)?;
        let mut out = self.dimension_line(screen, k).map(|(a, b)| near(a, b, pointer))?;
        for [a, b] in self.witness_lines(screen, k).into_iter().flatten() {
            out = out.min(near(a, b, pointer));
        }
        for (i, (_, [from, to])) in d.intervals().enumerate() {
            let (Some(a), Some(b)) = (self.px(screen, from), self.px(screen, to)) else { continue };
            let run = a.distance(b);
            if run <= 0.0 {
                continue;
            }
            let look = self.look(screen, from, d.style);
            let content = look.style.figure(d.interval_value(from, to, look.style));
            let (u, n) = (iced::Vector::new((b.x - a.x) / run, (b.y - a.y) / run), iced::Vector::new((b.y - a.y) / run, -(b.x - a.x) / run));
            let middle = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0) + n * (look.paper * d.paper_offset() as f32);
            // where the figure stands, as it is drawn
            let half = look.style.label_family().map_or(content.chars().count() as f32 * 0.6, |family| crate::signs::em_width(&content, &family, false, false) as f32) * look.size / 2.0;
            let (centre, angle, high) = if look.style.aligned_text {
                let angle = look.style.label_angle(f64::from(u.x), f64::from(-u.y)) as f32;
                let up = iced::Vector::new(-angle.sin(), -angle.cos());
                (middle + u * (look.paper * d.figure_shift(i) as f32) + up * (look.style.label_gap as f32 * look.paper + 0.4 * look.size), angle, 0.65 * look.size)
            } else {
                (middle + n * (n.x.abs() * half + n.y.abs() * look.size / 2.0 + look.paper * 0.0015), 0.0, look.size / 2.0)
            };
            let v = pointer - centre;
            let (sin, cos) = angle.sin_cos();
            if (v.x * cos - v.y * sin).abs() <= half && (v.x * sin + v.y * cos).abs() <= high {
                return Some(0.0);
            }
        }
        Some(out)
    }
}
