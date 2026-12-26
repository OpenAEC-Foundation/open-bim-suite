//! Area reinforcement in the Modeller: nets over a part of a slab, an object of its own on the
//! slab that carries it (`bim_core::reinforcement::BarArea`).
//!
//! It is drawn as a sketch on the slab (the Area reinforcement tool, or the slab's
//! properties), picked with a click in it once its slab is selected, in the model explorer or
//! in the slab's properties, and its sizes are typed there in millimetres. While one is picked
//! the properties are its own, Delete takes it away and Esc goes back to its slab. Every change
//! is one undo step; one the bars do not fit with is refused and told.

use crate::app::kinds::modeller::rebar::{AreaField, AreaMessage};
use crate::app::{App, Message};
use crate::element_props::{bars_of, field_row, number};
use crate::ext::modeller::*;
use crate::app::prop_row;
use crate::sketch::{Segment, Sketch, SketchTool};
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::reinforcement::detailing::{lap_length, Bond};
use bim_core::reinforcement::{BarArea, Frame, Net};
use bim_core::{Element, ElementId, PlanarDef, Shape};
use glam::{DVec2, Vec3};
use iced::widget::{button, column, text};
use openaec_ui::design::a11y;
use openaec_ui::Language;

/// Millimetres as they are typed: whole ones without decimals.
fn mm(v: f64) -> String {
    let v = (v * 10_000.0).round() / 10.0;
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

/// What an area has in a line: "onder Ø10-150, boven Ø10-150".
pub(crate) fn area_text(area: &BarArea, below: &str, above: &str) -> String {
    let net = |word: &str, n: Net| format!("{word} Ø{}-{}", mm(n.diameter), mm(n.spacing));
    area.bottom.map(|n| net(below, n)).into_iter().chain(area.top.map(|n| net(above, n))).collect::<Vec<_>>().join(", ")
}

fn field_text(area: &BarArea, field: AreaField) -> String {
    match field {
        AreaField::Name => area.name.clone(),
        AreaField::BottomBar => mm(area.bottom.map_or(0.0, |n| n.diameter)),
        AreaField::BottomSpacing => mm(area.bottom.map_or(0.0, |n| n.spacing)),
        AreaField::TopBar => mm(area.top.map_or(0.0, |n| n.diameter)),
        AreaField::TopSpacing => mm(area.top.map_or(0.0, |n| n.spacing)),
        AreaField::Cover => area.cover.map_or(String::new(), mm),
        AreaField::Beyond => mm(area.beyond),
        AreaField::Turn => mm(area.turn / 1000.0),
    }
}

/// `area` with `field` as typed, when it can be that. A diameter of 0 takes a net away, unless
/// it is the only one; an empty cover gives it that of its slab again.
fn with_field(mut area: BarArea, field: AreaField, typed: &str) -> Option<BarArea> {
    let typed = typed.trim();
    if field == AreaField::Name {
        area.name = Some(typed.to_string()).filter(|n| !n.is_empty())?;
        return Some(area);
    }
    if field == AreaField::Cover && typed.is_empty() {
        area.cover = None;
        return Some(area);
    }
    let v = number(typed)?;
    let size = v / 1000.0;
    match field {
        AreaField::BottomBar | AreaField::TopBar => {
            let (net, other) = if field == AreaField::TopBar { (&mut area.top, area.bottom) } else { (&mut area.bottom, area.top) };
            if v == 0.0 && other.is_some() {
                *net = None;
            } else if v > 0.0 {
                let spacing = net.or(other).map_or(0.15, |n| n.spacing);
                *net = Some(Net { diameter: size, spacing });
            } else {
                return None;
            }
        }
        // (closer than 20 mm is a number half typed: 1 of 150)
        AreaField::BottomSpacing if v >= 20.0 => area.bottom.as_mut()?.spacing = size,
        AreaField::TopSpacing if v >= 20.0 => area.top.as_mut()?.spacing = size,
        AreaField::Cover if v > 0.0 => area.cover = Some(size),
        AreaField::Beyond if v >= 0.0 => area.beyond = size,
        AreaField::Turn => area.turn = v,
        _ => return None,
    }
    Some(area)
}

#[easy_ext::ext(BarAreasExt)]
pub impl App {
    /// The area picked of the selected slab.
    fn picked_area(&self) -> Option<usize> {
        let (id, k) = self.modeller.area_on?;
        self.defined().filter(|e| e.id == id && k < e.bar_areas.len()).map(|_| k)
    }

    fn area_message(&mut self, message: AreaMessage, l: Language) {
        if let AreaMessage::Pick(id, k) = message {
            if self.defined().is_none_or(|e| e.id != id) {
                self.select_modelled(id);
            }
            self.modeller.area_on = Some((id, k));
            self.modeller.typing = None;
            self.modeller.refusal = None;
            return;
        }
        let Some(e) = self.defined().cloned() else { return };
        self.modeller.refusal = None;
        let changed = |k: usize, change: &dyn Fn(&mut BarArea)| {
            let mut areas = e.bar_areas.clone();
            areas.get_mut(k).map(change)?;
            Some(areas)
        };
        let areas = match message {
            AreaMessage::Pick(..) => None,
            AreaMessage::Element => {
                self.modeller.area_on = None;
                None
            }
            AreaMessage::Draw => {
                self.open_area_sketch(e.id, None, None);
                None
            }
            AreaMessage::Outline(k) => {
                self.open_area_sketch(e.id, Some(k), None);
                None
            }
            AreaMessage::Remove(k) => {
                self.remove_area(k);
                None
            }
            AreaMessage::Instead(k, instead) => changed(k, &|a| a.instead = instead),
            AreaMessage::Lap(k) => {
                let lap = e.bar_areas.get(k).map_or(0.0, |a| self.area_lap(&e, a));
                changed(k, &|a| a.beyond = lap)
            }
            AreaMessage::Typed(k, field, typed) => {
                let area = e.bar_areas.get(k).cloned().and_then(|a| with_field(a, field, &typed));
                let areas = area.and_then(|area| changed(k, &|a| *a = area.clone()));
                if let Some(areas) = areas {
                    self.change_areas(&e, areas);
                }
                self.modeller.typing = Some((e.id, crate::element_props::ElementField::Area(k, field), typed));
                return;
            }
        };
        let _ = l;
        if let Some(areas) = areas {
            self.modeller.typing = None;
            self.change_areas(&e, areas);
        }
    }

    /// The lap the rules of the project ask of the thickest bar of `area`, in whole centimetres.
    fn area_lap(&self, e: &Element, area: &BarArea) -> f64 {
        let rules = self.document.bar_rules().in_concrete(e.grade.as_deref());
        let lap = |net: Option<Net>, bond| net.map_or(0.0, |n| lap_length(n.diameter, rules.fyk, rules.fck, bond, rules.lapped));
        (lap(area.bottom, Bond::Good).max(lap(area.top, Bond::Poor)) * 100.0).ceil() / 100.0
    }

    /// Gives slab `e` the areas `areas`, when its reinforcement can be made with them; else the
    /// refusal is told and it stays as it was.
    fn change_areas(&mut self, e: &Element, areas: Vec<BarArea>) {
        let mut changed = e.clone();
        changed.bar_areas = areas;
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != *e => {
                self.modeller.refusal = None;
                self.change_element(changed);
            }
            _ => {}
        }
    }

    /// Takes area `k` of the selected slab away; the slab stays selected.
    fn remove_area(&mut self, k: usize) {
        let Some(e) = self.defined().cloned() else { return };
        if k < e.bar_areas.len() {
            let mut areas = e.bar_areas.clone();
            areas.remove(k);
            (self.modeller.area_on, self.modeller.typing) = (None, None);
            self.change_areas(&e, areas);
        }
    }

    /// Delete while an area is picked takes that away, not its slab. False when none is.
    fn delete_picked_area(&mut self) -> bool {
        let Some(k) = self.picked_area() else { return false };
        self.remove_area(k);
        true
    }

    /// A click in the view: on the slab that was selected already (`had`) it picks the area
    /// under the cursor, the one drawn last where more lie there; beside them the slab itself.
    fn area_clicked(&mut self, had: Option<ElementId>, x: f32, y: f32, width: f32, height: f32) {
        let picked = self.defined().filter(|e| had == Some(e.id) && !e.bar_areas.is_empty()).and_then(|e| {
            let Shape::Planar(PlanarDef { form, .. }) = e.shape_in_project(&self.modeller.model.grid) else { return None };
            let PlanarForm::Slab { top, .. } = &form else { return None };
            let at = Frame::of(&form)?.own(self.plane_point(x, y, width, height, *top)?.truncate());
            e.bar_areas.iter().rposition(|a| a.holds(at)).map(|k| (e.id, k))
        });
        self.modeller.area_on = picked;
    }

    /// Opens a sketch on slab `id`: of a new area, with the Rectangle tool on and `first` as its
    /// first corner, or of the outline of area `k`.
    fn open_area_sketch(&mut self, id: ElementId, k: Option<usize>, first: Option<DVec2>) {
        let Some(e) = self.modeller.model.get(id) else { return };
        let Shape::Planar(PlanarDef { form, .. }) = e.shape_in_project(&self.modeller.model.grid) else { return };
        let PlanarForm::Slab { top, slope: None, .. } = &form else {
            self.modeller.refusal = Some(bim_core::Refusal::NotRectangular);
            return;
        };
        let top = *top;
        let ring = k.and_then(|k| e.bar_areas.get(k)).map(|a| a.placed(&form)).unwrap_or_default();
        let segments: Vec<Segment> = (0..ring.len()).map(|i| Segment { a: ring[i], b: ring[(i + 1) % ring.len()], bulge: 0.0, curve: false }).collect();
        self.select_tool();
        self.modeller.refusal = None;
        self.modeller.typing = None;
        let tool = if k.is_some() { SketchTool::Pick } else { SketchTool::Rectangle };
        self.modeller.sketch = Some(Sketch { surface: None, file: None, vertex: None, corners: Vec::new(), moving: None, rise: None, element: None, new: None, stair: false, zone: false, body: false, bars: Some((id, k)), path: Vec::new(), slopes: Vec::new(), top, segments, tool, first, second: None, cursor: None, picked: None, selection: Vec::new(), tracing: None, held: None, error: None, pending: None, spline: Vec::new(), face: None });
    }

    /// The sketch of an area is done: `rings`, in plan, each an area of its own on slab `id`; the
    /// first is the new outline of area `k` when its sketch it was. One the slab cannot have is
    /// refused, and the sketch stays open.
    fn finish_area_sketch(&mut self, id: ElementId, k: Option<usize>, rings: Vec<Vec<DVec2>>) {
        let Some(e) = self.modeller.model.get(id).cloned() else { return self.leave_sketch() };
        let Shape::Planar(def) = e.shape_in_project(&self.modeller.model.grid) else { return };
        let Some(frame) = Frame::of(&def.form) else { return };
        let mut changed = e.clone();
        let mut picked = k;
        for ring in rings {
            let outline: Vec<DVec2> = ring.iter().map(|p| frame.own(*p)).collect();
            match picked.filter(|_| k.is_some() && changed.bar_areas == e.bar_areas).and_then(|k| changed.bar_areas.get_mut(k)) {
                Some(area) => area.outline = outline,
                None => {
                    let word = crate::app::widgets::standalone_language().text("Gebied", "Area");
                    let name = (1..).map(|n| format!("{word} {n}")).find(|n| changed.bar_areas.iter().all(|a| a.name != *n)).unwrap_or_default();
                    changed.bar_areas.push(BarArea::new(name, outline));
                    picked = picked.or(Some(changed.bar_areas.len() - 1));
                }
            }
        }
        // each must have bars in the slab
        let laid = changed.plate_bars().map(|b| b.laid(&def, &self.modeller.model.openings_of(id)));
        let refusal = match &laid {
            Some(Err(refusal)) => Some(*refusal),
            Some(Ok(bars)) if picked.is_some_and(|k| !bars.iter().any(|b| b.area == Some(k))) => Some(bim_core::Refusal::BarsDoNotFit),
            _ => None,
        };
        if refusal.is_some() {
            self.modeller.refusal = refusal;
            return;
        }
        self.leave_sketch();
        self.select_modelled(id);
        if changed != e {
            self.change_element(changed);
        }
        self.modeller.area_on = picked.map(|k| (id, k));
    }

    /// The lines over the view of the areas of the selected slab: their outlines, and of the one
    /// picked its bars too.
    fn area_lines(&self) -> Vec<[Vec3; 2]> {
        let Some(e) = self.defined().filter(|e| !e.bar_areas.is_empty()) else { return Vec::new() };
        let Shape::Planar(def) = e.shape_in_project(&self.modeller.model.grid) else { return Vec::new() };
        let PlanarForm::Slab { top, .. } = &def.form else { return Vec::new() };
        let up = |p: DVec2| p.extend(*top).as_vec3();
        let mut lines: Vec<[Vec3; 2]> = e.bar_areas.iter().flat_map(|a| { let ring = a.placed(&def.form); (0..ring.len()).map(|i| [up(ring[i]), up(ring[(i + 1) % ring.len()])]).collect::<Vec<_>>() }).collect();
        if let Some(k) = self.picked_area() {
            let bars = e.plate_bars().and_then(|b| b.laid(&def, &self.modeller.model.openings_of(e.id)).ok()).unwrap_or_default();
            lines.extend(bars.iter().filter(|b| b.area == Some(k)).map(|b| [b.a, b.b].map(|p| p.extend(top - b.depth).as_vec3())));
        }
        lines
    }

    /// The areas of slab `e` in its properties: each to pick, and a button that draws one.
    fn area_list(&self, e: &Element, p: Palette, l: Language) -> iced::widget::Column<'static, Message> {
        let press = |label: String, message: AreaMessage| a11y::named(button(text(label.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Area(message, l)), a11y::Role::Button, label);
        let mut rows = column![].spacing(5);
        if !matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Slab { slope: None, .. }, .. })) {
            return rows;
        }
        for (k, area) in e.bar_areas.iter().enumerate() {
            rows = rows.push(press(format!("{}: {}", area.name, area_text(area, l.text("onder", "bottom"), l.text("boven", "top"))), AreaMessage::Pick(e.id, k)));
        }
        rows.push(press(l.text("Vlakwapening tekenen", "Draw area reinforcement").into(), AreaMessage::Draw))
    }

    /// The properties of the area picked, in place of those of its slab.
    fn area_rows(&self, p: Palette, l: Language) -> Option<iced::Element<'static, Message>> {
        let k = self.picked_area()?;
        let e = self.defined()?;
        let area = e.bar_areas.get(k)?;
        let shown = |field: AreaField| match &self.modeller.typing {
            Some((id, crate::element_props::ElementField::Area(of, f), typed)) if *id == e.id && *of == k && *f == field => typed.clone(),
            _ => field_text(area, field),
        };
        let field = |label: &str, f: AreaField| field_row(p, label, shown(f), crate::element_props::ElementField::Area(k, f));
        let press = |label: String, on: bool, message: AreaMessage| a11y::named(button(text(label.clone()).size(12)).padding([3, 10]).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(Message::Area(message, l)), a11y::Role::Button, label);
        let bars = bars_of(&self.modeller.model, e).and_then(Result::ok).unwrap_or_default();
        let own: Vec<_> = bars.iter().filter(|b| b.area == Some(k)).collect();
        let rules = self.document.bar_rules().in_concrete(e.grade.as_deref());
        let weight: f64 = own.iter().map(|b| b.made_weight(&rules)).sum();

        let count: u32 = own.iter().map(|b| b.count).sum();
        let mut rows = column![
            text(l.text("Vlakwapening", "Area reinforcement")).size(13),
            field(l.text("Naam", "Name"), AreaField::Name),
            press(format!("{} {}", l.text("In", "In"), e.name), false, AreaMessage::Element),
            field(l.text("Onder Ø (mm)", "Bottom Ø (mm)"), AreaField::BottomBar),
        ]
        .spacing(5);
        if area.bottom.is_some() {
            rows = rows.push(field(l.text("Onder h.o.h. (mm)", "Bottom spacing (mm)"), AreaField::BottomSpacing));
        }
        rows = rows.push(field(l.text("Boven Ø (mm)", "Top Ø (mm)"), AreaField::TopBar));
        if area.top.is_some() {
            rows = rows.push(field(l.text("Boven h.o.h. (mm)", "Top spacing (mm)"), AreaField::TopSpacing));
        }
        rows = rows.push(text(l.text("Ø 0: geen net in dat vlak", "Ø 0: no net in that face")).size(11).color(p.text_secondary));
        // beside the nets all over the slab, or instead of them
        if e.nets.is_some() {
            rows = rows
                .push(press(l.text("Bij het basisnet", "Besides the base net").into(), !area.instead, AreaMessage::Instead(k, false)))
                .push(press(l.text("In plaats van het basisnet", "Instead of the base net").into(), area.instead, AreaMessage::Instead(k, true)));
        }
        rows = rows.push(field(l.text("Eigen dekking (mm)", "Own cover (mm)"), AreaField::Cover));
        if area.cover.is_none() {
            let words = [l.text("boven", "top"), l.text("onder", "bottom"), l.text("zijkant", "sides")];
            rows = rows.push(prop_row(p, l.text("Dekking vloer", "Cover of the slab").to_string(), crate::element_props::cover_text(&crate::element_props::shown_cover(e), words)));
        }
        let lap = self.area_lap(e, area);
        rows = rows
            .push(field(l.text("Doorlopen buiten gebied (mm)", "Run on past the area (mm)"), AreaField::Beyond))
            .push(press(format!("{} {} mm", l.text("Overlap volgens regels:", "Lap by the rules:"), mm(lap)), false, AreaMessage::Lap(k)))
            .push(field(l.text("Draaiing (°)", "Turn (°)"), AreaField::Turn))
            .push(prop_row(p, l.text("Oppervlakte", "Area").to_string(), format!("{:.2} m²", area.surface())))
            .push(prop_row(p, l.text("Wapening", "Reinforcement").to_string(), format!("{count} {} · {weight:.0} kg", l.text("staven", "bars"))));
        // cut out of the base net without a lap, the two do not work together
        if area.instead && e.nets.is_some() && area.beyond + 1e-9 < lap {
            rows = rows.push(text(l.text("De overlap met het basisnet is korter dan de regels vragen.", "The lap with the base net is shorter than the rules ask.")).size(12).color(p.accent));
        }
        if let Some(refusal) = &self.modeller.refusal {
            rows = rows.push(text(l.translate(refusal.reason())).size(12));
        }
        Some(rows.push(press(l.text("Omtrek bewerken", "Edit outline").into(), false, AreaMessage::Outline(k))).push(press(l.text("Vlakwapening verwijderen", "Remove area reinforcement").into(), false, AreaMessage::Remove(k))).into())
    }
}
