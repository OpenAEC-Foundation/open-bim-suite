//! Why a model lies off: what each file says of its place (its unit, its origin in the world, its
//! site, its map conversion, its north) and what the project did to it, side by side, with what
//! is not as in the other models said in words. It only reads; placing is in [`super::origin`].

use super::origin::{map_point, map_rotation, shown, site_point, true_north, Base, Message};
use crate::app::{App, Message as AppMessage};
use glam::{DQuat, DVec3};
use iced::widget::{column, row};
use iced::Element;
use openaec_ui::design::{widgets as w, Look};
use openaec_ui::Language;

/// What is apart by less is the same (metres, degrees).
const SAME: f64 = 0.001;
/// A model that lies this far (metres) from all the others lies apart.
const APART: f64 = 1.0;
/// A model this many times as large or as small as the others was read in another unit.
const OUT_OF_SCALE: f64 = 100.0;

/// The place of one model, as its file and the project have it. Lengths in metres, angles in
/// degrees; none where the file does not say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lies {
    pub file: String,
    /// The length unit of the file.
    pub unit: Option<f64>,
    /// Where its internal origin lies in the world.
    pub world: Option<DVec3>,
    pub site: Option<DVec3>,
    pub map: Option<DVec3>,
    pub map_turn: Option<f64>,
    pub north: Option<f64>,
    /// The coordinate system of its map conversion.
    pub system: Option<String>,
    pub moved: DVec3,
    pub turned: f64,
    /// The base it was placed by (a key; empty: as loaded).
    pub base: String,
    /// The box it takes in the scene.
    pub low: DVec3,
    pub high: DVec3,
    /// How far its middle would lie from that of the others by each base its file has.
    pub by_base: Vec<(Base, f64)>,
}

impl Lies {
    fn middle(&self) -> DVec3 {
        (self.low + self.high) / 2.0
    }
}

/// What a property reads as for one model, and whether it is not as in the other models.
type Told = (String, bool);

/// The value most of `values` have, to a millimetre; the first of those that come as often.
fn common<T: Copy>(values: impl Iterator<Item = T> + Clone, apart: impl Fn(T, T) -> f64) -> Option<T> {
    let often = |v: T| values.clone().filter(|o| apart(v, *o) < SAME).count();
    values.clone().fold(None, |best: Option<(T, usize)>, v| match (best, often(v)) {
        (Some((_, most)), n) if n <= most => best,
        (_, n) => Some((v, n)),
    }).map(|(v, _)| v)
}

/// What most of the models say of something.
fn usual<'a, T: Copy>(all: &'a [Lies], of: impl Fn(&'a Lies) -> Option<T> + Clone, apart: impl Fn(T, T) -> f64) -> Option<T> {
    common(all.iter().filter_map(of), apart)
}

fn far(a: DVec3, b: DVec3) -> f64 {
    (a - b).abs().max_element()
}

/// How far two directions are apart (degrees, 0 to 180).
fn turned_apart(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

fn point(p: DVec3) -> String {
    format!("{}; {}; {}", shown(p.x), shown(p.y), shown(p.z))
}

fn unit_word(metres: f64, l: Language) -> String {
    let known = [(0.001, "mm"), (0.01, "cm"), (1.0, "m"), (0.3048, l.text("voet", "feet")), (0.0254, "inch")];
    known.iter().find(|(m, _)| (m - metres).abs() < 1e-9 + m * 1e-4).map_or_else(|| format!("{metres} m"), |(_, word)| word.to_string())
}

pub fn base_word(base: Base, l: Language) -> &'static str {
    match base {
        Base::Loaded => l.text("Zoals geladen", "As loaded"),
        Base::Internal => l.text("Interne oorsprong", "Internal origin"),
        Base::World => l.text("Wereldcoördinaten", "World coordinates"),
        Base::Site => l.text("Site-plaatsing", "Site placement"),
        Base::Map => l.text("Kaartconversie", "Map conversion"),
    }
}

/// The box around the models beside `i`.
fn others_box(all: &[Lies], i: usize) -> Option<(DVec3, DVec3)> {
    all.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, m)| (m.low, m.high)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// What of model `i` is not as in the others, in words; the likeliest reason first.
pub fn findings(all: &[Lies], i: usize, l: Language) -> Vec<String> {
    let mut out = Vec::new();
    let Some(m) = all.get(i) else { return out };
    let Some((low, high)) = others_box(all, i) else { return out };
    // a unit taken wrong shows in the size
    let size = |low: DVec3, high: DVec3| (high - low).max_element();
    let mut sizes: Vec<f64> = all.iter().map(|o| size(o.low, o.high)).filter(|s| *s > 0.0).collect();
    sizes.sort_by(f64::total_cmp);
    if let Some(middle) = sizes.get(sizes.len().saturating_sub(1) / 2) {
        let times = size(m.low, m.high) / middle;
        if times >= OUT_OF_SCALE || (times > 0.0 && times <= 1.0 / OUT_OF_SCALE) {
            out.push(format!("{} {:.0} × {}", l.text("Het model is", "The model is"), if times >= 1.0 { times } else { 1.0 / times }, if times >= 1.0 {
                l.text("zo groot als de andere: controleer de lengte-eenheid van het bestand.", "as large as the others: check the length unit of its file.")
            } else {
                l.text("zo klein als de andere: controleer de lengte-eenheid van het bestand.", "as small as the others: check the length unit of its file.")
            }));
        }
    }
    let mut differs = |what: &str, own: Option<DVec3>, other: Option<DVec3>| {
        let (Some(own), Some(other)) = (own, other) else { return false };
        if far(own, other) < SAME {
            return false;
        }
        out.push(format!("{what}: {}; {} {}; {} {} m.", point(own), l.text("bij de andere modellen", "in the other models"), point(other), l.text("verschil", "difference"), point(own - other)));
        true
    };
    let world = differs(l.text("Nulpunt van het bestand in de wereld", "Origin of the file in the world"), m.world, usual(all, |o| o.world, far));
    differs(l.text("Site-plaatsing", "Site placement"), m.site, usual(all, |o| o.site, far));
    let map = usual(all, |o| o.map, far);
    differs(l.text("Kaartconversie", "Map conversion"), m.map, map);
    if m.map.is_none() && map.is_some() {
        out.push(l.text("Het bestand heeft geen kaartconversie; de andere modellen wel.", "The file has no map conversion; the other models do.").into());
    }
    let mut angles = |what: &str, own: Option<f64>, other: Option<f64>| {
        if let (Some(own), Some(other)) = (own, other) {
            if turned_apart(own, other) >= SAME {
                out.push(format!("{what}: {}°; {} {}°.", shown(own), l.text("bij de andere modellen", "in the other models"), shown(other)));
            }
        }
    };
    let apart = turned_apart;
    angles(l.text("Draaiing op de kaart", "Turn on the map"), m.map.and(m.map_turn.or(Some(0.0))), usual(all, |o| o.map.and(o.map_turn.or(Some(0.0))), apart));
    angles(l.text("Ware noorden", "True north"), m.north, usual(all, |o| o.north, apart));
    if let Some(own) = &m.system {
        if let Some(other) = all.iter().enumerate().filter(|(k, _)| *k != i).find_map(|(_, o)| o.system.as_ref().filter(|s| *s != own)) {
            out.push(format!("{}: {own}; {} {other}.", l.text("Coördinatenstelsel", "Coordinate system"), l.text("een ander model heeft", "another model has")));
        }
    }
    if far(m.moved, DVec3::ZERO) >= SAME || turned_apart(m.turned, 0.0) >= SAME {
        out.push(format!("{} {} m, {}°.", l.text("In dit project verplaatst en gedraaid:", "Moved and turned in this project:"), point(m.moved), shown(m.turned)));
    }
    let gap = (low - m.high).max(m.low - high).max(DVec3::ZERO).length();
    if gap >= APART {
        out.push(format!("{} {} m {}", l.text("Het ligt", "It lies"), shown((gap * 1000.0).round() / 1000.0), l.text("los van de andere modellen.", "apart from the other models.")));
    }
    // loaded by the internal origins, a file whose origin lies elsewhere stands off by just that
    let by = Base::parse(&m.base).unwrap_or(Base::Loaded);
    if world && matches!(by, Base::Loaded | Base::Internal) {
        out.push(l.text(
            "De modellen liggen nu met hun interne oorsprong op één punt. Kies ‘Wereldcoördinaten’ om ze te leggen zoals hun bestanden zeggen.",
            "The models now lie with their internal origins on one spot. Choose ‘World coordinates’ to lay them as their files say.",
        ).into());
    }
    out
}

/// The places side by side: per property what each model has. A property no file has is left out.
pub fn table(all: &[Lies], l: Language) -> Vec<(String, Vec<Told>)> {
    let none = || ("–".to_string(), false);
    let mut out: Vec<(String, Vec<Told>)> = Vec::new();
    let mut points = |what: &str, of: fn(&Lies) -> Option<DVec3>| {
        if all.iter().any(|m| of(m).is_some()) {
            out.push((what.into(), all.iter().map(|m| of(m).map_or_else(none, |p| (point(p), usual(all, of, far).is_some_and(|o| far(p, o) >= SAME)))).collect()));
        }
    };
    points(l.text("Nulpunt van het bestand in de wereld (m)", "Origin of the file in the world (m)"), |m| m.world);
    points(l.text("Site-plaatsing (m)", "Site placement (m)"), |m| m.site);
    points(l.text("Kaartconversie (m)", "Map conversion (m)"), |m| m.map);
    let mut angles = |what: &str, of: fn(&Lies) -> Option<f64>| {
        if all.iter().any(|m| of(m).is_some()) {
            out.push((what.into(), all.iter().map(|m| of(m).map_or_else(none, |a| (shown(a), usual(all, of, turned_apart).is_some_and(|o| turned_apart(a, o) >= SAME)))).collect()));
        }
    };
    angles(l.text("Draaiing op de kaart (°)", "Turn on the map (°)"), |m| m.map_turn);
    angles(l.text("Ware noorden (°)", "True north (°)"), |m| m.north);
    if all.iter().any(|m| m.system.is_some()) {
        out.push((l.text("Coördinatenstelsel", "Coordinate system").into(), all.iter().map(|m| m.system.clone().map_or_else(none, |s| (s, false))).collect()));
    }
    if all.iter().any(|m| m.unit.is_some()) {
        out.push((l.text("Lengte-eenheid", "Length unit").into(), all.iter().map(|m| m.unit.map_or_else(none, |u| (unit_word(u, l), false))).collect()));
    }
    let mut each = |what: &str, of: &dyn Fn(&Lies) -> String| out.push((what.into(), all.iter().map(|m| (of(m), false)).collect()));
    each(l.text("Geplaatst op", "Placed by"), &|m| base_word(Base::parse(&m.base).unwrap_or(Base::Loaded), l).into());
    each(l.text("Verplaatst in het project (m)", "Moved in the project (m)"), &|m| point(m.moved));
    each(l.text("Gedraaid in het project (°)", "Turned in the project (°)"), &|m| shown(m.turned));
    each(l.text("Ligt van (m)", "Lies from (m)"), &|m| point(m.low));
    each(l.text("Ligt tot (m)", "Lies to (m)"), &|m| point(m.high));
    out
}

/// The report as text: the table with tabs between, for a spreadsheet or a mail, and under it
/// what is not as in the others per model.
pub fn as_text(all: &[Lies], l: Language) -> String {
    let mut out = String::new();
    for m in all {
        out += &format!("\t{}", m.file);
    }
    for (what, told) in table(all, l) {
        out += &format!("\n{what}");
        for (value, _) in told {
            out += &format!("\t{value}");
        }
    }
    out.push('\n');
    for (i, m) in all.iter().enumerate() {
        let said = findings(all, i, l);
        if !said.is_empty() {
            out += &format!("\n{}\n", m.file);
            for line in said {
                out += &format!("- {line}\n");
            }
        }
    }
    out
}

impl App {
    /// The place of every open model but the elements modelled here and the map layers, which have
    /// none of their own; each with its number among the models.
    pub fn placements(&self) -> Vec<(usize, Lies)> {
        let Some(scene) = &self.model else { return Vec::new() };
        let mut origin = 0;
        let mut out = Vec::new();
        for (i, entry) in self.models.iter().enumerate() {
            let model = &entry.model;
            let first = origin;
            origin += model.origins.len().max(1);
            if self.modeller.shown == Some(model.id) || self.is_map_layer(model) || !model.bounds.is_valid() {
                continue;
            }
            let info = &model.project.info;
            let said = |key: &str| info.iter().find(|(k, _)| k == key).map(|(_, v)| v.trim().to_string());
            let pivot = model.origins.first().map_or(DVec3::ZERO, |o| o.shift);
            let shift = scene.origins.get(first).map_or(DVec3::ZERO, |o| o.shift);
            let mut lies = Lies {
                file: model.file_name(),
                unit: ["IFC length unit (metres)", "CAD metres per file unit"].into_iter().find_map(|key| said(key)?.parse().ok()),
                world: model.origins.iter().find_map(|o| o.anchor),
                site: site_point(info),
                map: map_point(info),
                map_turn: map_rotation(info),
                north: true_north(info),
                system: said("Georeference coordinate system"),
                moved: entry.placed.moved,
                turned: entry.placed.turned,
                base: entry.placed.base.clone(),
                ..Lies::default()
            };
            (lies.low, lies.high) = stands(&model.bounds, pivot, entry.placed.turned, shift - pivot);
            out.push((i, lies));
        }
        // where each would lie by the bases its file has the numbers for
        let all: Vec<Lies> = out.iter().map(|(_, m)| m.clone()).collect();
        for (k, (i, lies)) in out.iter_mut().enumerate() {
            let Some((low, high)) = others_box(&all, k) else { break };
            let pivot = self.models[*i].model.origins.first().map_or(DVec3::ZERO, |o| o.shift);
            let own = scene.origins.get(self.models[..*i].iter().map(|e| e.model.origins.len().max(1)).sum::<usize>()).map_or(DVec3::ZERO, |o| o.shift) - lies.moved;
            for base in Base::ALL.into_iter().skip(1) {
                if let Ok((moved, turned)) = self.placed_by(scene, *i, base) {
                    let (a, b) = stands(&self.models[*i].model.bounds, pivot, turned, own + moved - pivot);
                    lies.by_base.push((base, ((a + b) / 2.0).distance((low + high) / 2.0)));
                }
            }
        }
        out
    }

    /// Under the placement of model `picked`: what of it is not as in the others, how near each
    /// base brings it, and on request the places of all models side by side.
    pub fn placement_section(&self, look: Look, l: Language, picked: Option<usize>) -> Option<Element<'static, AppMessage>> {
        let (numbers, all): (Vec<usize>, Vec<Lies>) = self.placements().into_iter().unzip();
        if all.len() < 2 {
            return None;
        }
        let mut rows = column![].spacing(4);
        if let Some(k) = numbers.iter().position(|i| Some(*i) == picked) {
            for line in findings(&all, k, l) {
                rows = rows.push(w::note(look, &line));
            }
            let near: Vec<String> = all[k].by_base.iter().map(|(base, far)| format!("{} {} m", base_word(*base, l), shown((far * 100.0).round() / 100.0))).collect();
            if !near.is_empty() {
                rows = rows.push(w::note(look, &format!("{} {}", l.text("Afstand tot het midden van de andere modellen per basis:", "Distance to the middle of the other models by each base:"), near.join(" · "))));
            }
        }
        let open = self.placement_report;
        let press = |label: &str, message: Message| w::button(look, label, w::ButtonKind::Secondary, w::Density::Compact, None, Some(AppMessage::Origin(message)));
        let mut buttons = row![press(if open { l.text("Vergelijking sluiten", "Close the comparison") } else { l.text("Plaatsingen vergelijken", "Compare the placements") }, Message::Report(!open))].spacing(4);
        if open {
            buttons = buttons.push(press(l.text("Als tabel kopiëren", "Copy as a table"), Message::CopyReport));
        }
        rows = rows.push(buttons.wrap());
        if open {
            for (what, told) in table(&all, l) {
                rows = rows.push(w::secondary(look, what));
                for (m, (value, differs)) in all.iter().zip(told) {
                    let value = if differs { format!("{value} ≠") } else { value };
                    rows = rows.push(w::note(look, &format!("{}: {value}", m.file)));
                }
            }
        }
        Some(rows.into())
    }
}

/// The box of a model in the scene: turned about `pivot`, then moved.
fn stands(bounds: &crate::model::Bounds, pivot: DVec3, degrees: f64, moved: DVec3) -> (DVec3, DVec3) {
    let (lo, hi) = (DVec3::from(bounds.min.map(f64::from)), DVec3::from(bounds.max.map(f64::from)));
    let turn = DQuat::from_rotation_z(degrees.to_radians());
    let corners = (0..8).map(|k| {
        let corner = DVec3::new(if k & 1 == 0 { lo.x } else { hi.x }, if k & 2 == 0 { lo.y } else { hi.y }, if k & 4 == 0 { lo.z } else { hi.z });
        pivot + turn * (corner - pivot) + moved
    });
    corners.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lies(file: &str, world: [f64; 3]) -> Lies {
        Lies { file: file.into(), unit: Some(0.001), world: Some(world.into()), low: DVec3::ZERO, high: DVec3::new(20.0, 10.0, 9.0), ..Lies::default() }
    }

    #[test]
    fn a_model_whose_origin_lies_elsewhere_is_told_with_the_base_that_puts_it_right() {
        let all = [lies("a.ifc", [0.0; 3]), lies("w.ifc", [15.867, 23.452, 0.0]), lies("e.ifc", [0.0; 3])];
        assert!(findings(&all, 0, Language::English).is_empty() && findings(&all, 2, Language::English).is_empty(), "the others are not to blame");
        let said = findings(&all, 1, Language::English);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].starts_with("Origin of the file in the world: 15.867; 23.452; 0; in the other models 0; 0; 0; difference 15.867; 23.452; 0 m."), "{said:?}");
        assert!(said[1].contains("World coordinates"));
        // placed by the world it is right, and no advice is left
        let mut placed = all.clone();
        placed[1].base = "world".into();
        assert_eq!(findings(&placed, 1, Language::English).len(), 1);
        // side by side only its cell is marked
        let origin = &table(&all, Language::English)[0];
        assert_eq!(origin.1.iter().map(|t| t.1).collect::<Vec<_>>(), [false, true, false]);
        let text = as_text(&all, Language::English);
        assert!(text.starts_with("\ta.ifc\tw.ifc\te.ifc\nOrigin of the file in the world (m)\t0; 0; 0\t15.867; 23.452; 0\t0; 0; 0\n") && text.contains("Length unit\tmm\tmm\tmm") && text.contains("\nw.ifc\n- Origin"), "{text}");
    }

    #[test]
    fn a_wrong_unit_a_missing_map_and_a_model_far_away_are_told() {
        let mut all = vec![lies("a.ifc", [0.0; 3]), lies("b.ifc", [0.0; 3]), lies("c.ifc", [0.0; 3])];
        all[0].map = Some(DVec3::new(155000.0, 463000.0, 0.0));
        all[1].map = all[0].map;
        all[1].map_turn = Some(359.9999);
        (all[2].low, all[2].high) = (DVec3::new(30.0, 0.0, 0.0), DVec3::new(20_030.0, 10_000.0, 9000.0));
        let said = findings(&all, 2, Language::English);
        assert!(said[0].starts_with("The model is 1000 × as large as the others"), "{said:?}");
        assert!(said.iter().any(|s| s.contains("no map conversion")) && said.iter().any(|s| s.contains("It lies 10 m apart")), "{said:?}");
        // a turn of a hair less than a whole one is none
        assert!(findings(&all, 1, Language::English).iter().all(|s| !s.contains("Turn on the map")));
        // one model alone is compared with nothing
        assert!(findings(&all[..1], 0, Language::English).is_empty());
    }

    #[test]
    fn a_turned_model_takes_the_box_it_stands_in() {
        let bounds = crate::model::Bounds { min: [0.0, 0.0, 0.0], max: [4.0, 2.0, 3.0] };
        let (low, high) = stands(&bounds, DVec3::ZERO, 90.0, DVec3::new(10.0, 0.0, 1.0));
        assert!(far(low, DVec3::new(8.0, 0.0, 1.0)) < 1e-9 && far(high, DVec3::new(10.0, 4.0, 4.0)) < 1e-9, "{low} {high}");
    }
}
