//! Openings (sparingen) as elements of their own (see `bim_core::void`): what the properties show
//! of one and take typed, and the opening made for a door or a window, which follows it.

use crate::app::kinds::modeller::voids::VoidMessage;
use crate::app::{prop_row, App};
use crate::element_props::{field_row, number, ElementField};
use crate::ext::modeller::*;
use crate::app::Message;
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::predicates::{point_in_ring, Inside};
use bim_core::{Element, ElementId, OpeningKind, PointDef, Refusal, Shape, VoidForm};
use glam::{DVec2, DVec3};
use iced::widget::{text, Column};
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;

/// The space an opening keeps around its door or window when none is given (metres).
pub const CLEARANCE: f64 = 0.01;

/// Whether `field` is one of an opening element alone.
pub fn is_void_field(field: ElementField) -> bool {
    matches!(field, ElementField::VoidAlong | ElementField::VoidX | ElementField::VoidY | ElementField::VoidSill | ElementField::VoidDraft | ElementField::VoidAngle | ElementField::VoidClearance)
}

/// Whether `e` is a door or a window.
fn is_frame(e: &Element) -> bool {
    matches!(e.shape, Shape::Point(PointDef { opening: Some(OpeningKind::Door | OpeningKind::Window), .. }))
}

/// Whether `e` is a level slab: a floor, a roof or a ceiling an opening can go down through.
pub fn is_level_slab(e: &Element) -> bool {
    matches!(&e.shape, Shape::Planar(bim_core::PlanarDef { form: PlanarForm::Slab { slope: None, .. }, .. })) && e.tilt.is_none()
}

/// Whether `e` is a wall an opening can be made in: a wall, or a framed system.
fn is_wall(e: &Element) -> bool {
    match &e.shape {
        Shape::Planar(p) => matches!(p.form, PlanarForm::Wall { .. }),
        Shape::System(s) => !s.lies() && s.system_type.as_ref().is_some_and(|t| t.framing.is_some()),
        _ => false,
    }
}

/// A new opening's width and length or height when it is chosen for what is selected (metres).
fn usual(floor: bool, round: bool) -> DVec2 {
    match (floor, round) {
        (_, true) => DVec2::splat(0.2),
        (true, _) => DVec2::splat(0.6),
        (false, _) => DVec2::new(1.0, 1.0),
    }
}

/// Opening `e` with `field` at `v` (in what the field shows), its level at `floor`; `None` for a
/// value it cannot take.
fn with_field(e: &Element, field: ElementField, v: f64, floor: f64, grid: &bim_core::TileGrid) -> Option<Element> {
    let mut form = e.void_form()?;
    let Shape::Point(mut p) = e.shape_in_project(grid) else { return None };
    let thick = form.through(p.size);
    match field {
        // the foot of a shaft goes up or down, its top stays
        ElementField::VoidSill if form.shaft => {
            let top = p.at.z + p.size.z;
            p.at.z = floor + v;
            p.size.z = Some(top - p.at.z).filter(|h| *h > 0.0)?;
        }
        ElementField::VoidSill => p.at.z = floor + v,
        ElementField::VoidX => p.at.x = v,
        ElementField::VoidY => p.at.y = v,
        ElementField::VoidDraft if v >= 0.0 => form.draft = v / 1000.0,
        ElementField::VoidAngle if (0.0..60.0).contains(&v) => form.draft = thick * v.to_radians().tan(),
        ElementField::VoidClearance if v >= 0.0 => form.clearance = v / 1000.0,
        _ => return None,
    }
    let mut changed = e.reshaped(grid, Shape::Point(p));
    changed.void = Some(form);
    Some(changed)
}

/// Whether `e` is a slab an opening can go down through: level or sloping, of one plane.
fn takes_voids(e: &Element) -> bool {
    matches!(&e.shape, Shape::Planar(bim_core::PlanarDef { form: PlanarForm::Slab { .. }, .. })) && e.tilt.is_none() && (is_level_slab(e) || e.surface.is_none())
}

#[easy_ext::ext(VoidsExt)]
pub impl App {
    /// How high the level of `e` lies; 0 for one on no level.
    fn floor_of(&self, e: &Element) -> f64 {
        e.level.as_deref().and_then(|path| self.document.levels().iter().find(|l| l.path == path)).map_or(0.0, |l| l.elevation)
    }

    /// What `field` of opening `e` shows; `None` for another field or element.
    fn void_field_text(&self, e: &Element, field: ElementField) -> Option<String> {
        let form = e.void_form().filter(|_| is_void_field(field))?;
        let Shape::Point(p) = e.shape_in_project(&self.modeller.model.grid) else { return None };
        // whole millimetres, or with a decimal where there is one
        let mm = crate::document::short_mm;
        Some(match field {
            ElementField::VoidSill => format!("{:.3}", p.at.z - self.floor_of(e)),
            ElementField::VoidX => format!("{:.3}", p.at.x),
            ElementField::VoidY => format!("{:.3}", p.at.y),
            ElementField::VoidAlong => {
                let (start, run) = self.run_through(e.id)?;
                format!("{:.3}", (p.at.truncate() - start).dot(run))
            }
            ElementField::VoidDraft => mm(form.draft),
            ElementField::VoidAngle => format!("{:.1}", form.angle(form.through(p.size)).to_degrees()),
            _ => mm(form.clearance),
        })
    }

    /// The start and the direction in plan of the wall opening `id` is in.
    fn run_through(&self, id: ElementId) -> Option<(DVec2, DVec2)> {
        let model = &self.modeller.model;
        model.iter().filter(|w| is_wall(w)).find(|w| model.standing_in(w.id).contains(&id)).and_then(|w| {
            let (start, end) = match w.shape_in_project(&model.grid) {
                Shape::Planar(bim_core::PlanarDef { form: PlanarForm::Wall { start, end, .. }, .. }) => (start, end),
                Shape::System(s) => (s.start, s.end),
                _ => return None,
            };
            // (along an arc there is no one line it goes along)
            if w.arc().is_some() {
                return None;
            }
            Some((start, (end - start).try_normalize()?))
        })
    }

    fn type_void_field(&mut self, e: &Element, field: ElementField, typed: &str) {
        let grid = self.modeller.model.grid;
        if field == ElementField::VoidAlong {
            // it goes along its wall only: what is across the wall stays
            let (Some(v), Some((start, run)), Shape::Point(mut p)) = (number(typed), self.run_through(e.id), e.shape_in_project(&grid)) else { return };
            let shift = run * (v - (p.at.truncate() - start).dot(run));
            p.at += shift.extend(0.0);
            let mut moved = e.reshaped(&grid, Shape::Point(p));
            moved.void = e.void;
            if shift.length() > 1e-9 {
                self.change_element(moved);
            }
            return;
        }
        let floor = self.floor_of(e);
        if let Some(changed) = number(typed).and_then(|v| with_field(e, field, v, floor, &grid)).filter(|c| c != e) {
            self.change_element(changed);
        }
    }

    fn void_message(&mut self, message: VoidMessage) {
        match message {
            VoidMessage::Around => {
                let frames = self.selected_modelled();
                let s = self.modeller.placement.of(crate::ModelTool::Void);
                match self.voids_around(&frames, VoidForm { draft: s.depth, left: s.mirrored, clearance: CLEARANCE, ..Default::default() }) {
                    Ok(made) => {
                        self.modeller.refusal = None;
                        self.show_modelled();
                        self.sel.clear();
                        self.select_modelled_all(&made);
                    }
                    Err(refusal) => self.modeller.refusal = Some(refusal),
                }
            }
            VoidMessage::In(round) => {
                let hosts = self.selected_modelled();
                match self.voids_in(&hosts, round) {
                    Ok(made) => {
                        self.modeller.refusal = None;
                        self.show_modelled();
                        self.sel.clear();
                        self.select_modelled_all(&made);
                    }
                    Err(refusal) => self.modeller.refusal = Some(refusal),
                }
            }
            VoidMessage::Round(round) => self.change_void(|form| form.round = round),
            VoidMessage::Select(id) => {
                self.sel.clear();
                self.select_modelled_all(&[id]);
            }
            VoidMessage::WideLeft(left) => self.change_void(|form| form.left = left),
            VoidMessage::LetGo => self.change_void(|form| form.around = None),
            VoidMessage::Shaft(on) => self.make_shaft(on),
            VoidMessage::Stop(material) => self.set_stop(material),
        }
    }

    /// The opening selected with another form.
    fn change_void(&mut self, change: impl FnOnce(&mut VoidForm)) {
        let Some(mut e) = self.defined().cloned() else { return };
        let Some(mut form) = e.void_form() else { return };
        change(&mut form);
        e.void = Some(form);
        self.change_element(e);
    }

    /// Lets the opening selected in a floor go through every floor over and under it, from the
    /// lowest to the highest, or through the one floor at its foot again.
    fn make_shaft(&mut self, on: bool) {
        let grid = self.modeller.model.grid;
        let Some(e) = self.defined().cloned() else { return };
        let (Some(form), Shape::Point(mut p)) = (e.void_form().filter(|f| f.lying && f.shaft != on), e.shape_in_project(&grid)) else { return };
        if on {
            let Some((low, high)) = self.modeller.model.shaft_span(&e) else { return };
            (p.at.z, p.size.z) = (low, high - low);
        } else {
            // the lowest floor it goes through keeps it
            let lowest = self.modeller.model.iter().filter(|s| self.modeller.model.lies_in(s, &e)).filter_map(|s| match s.shape_in_project(&grid) {
                Shape::Planar(d) => match d.form { PlanarForm::Slab { top, .. } => Some((top - d.total_thickness(), top)), _ => None },
                _ => None,
            });
            if let Some((low, high)) = lowest.min_by(|a, b| a.0.total_cmp(&b.0)) {
                (p.at.z, p.size.z) = (low, high - low);
            }
        }
        let mut changed = e.reshaped(&grid, Shape::Point(p));
        changed.void = Some(VoidForm { shaft: on, ..form });
        self.change_element(changed);
    }

    /// Makes an opening with `form` for each door and window of `frames` that has none, which
    /// follows it; the openings made. Nothing is made when one cannot be.
    fn voids_around(&mut self, frames: &[ElementId], form: VoidForm) -> Result<Vec<ElementId>, Refusal> {
        let name = crate::app::generated_language().text("Sparing", "Opening");
        let mut next = self.modeller.model.clone();
        let mut made = Vec::new();
        for id in frames {
            let Some(frame) = next.get(*id).filter(|e| is_frame(e)).cloned() else { continue };
            if next.void_around(*id).is_some() { continue }
            let Shape::Point(p) = frame.shape_in_project(&next.grid) else { continue };
            let number = next.iter().filter(|e| e.void_form().is_some()).count() + 1;
            // (its place and its size are those of the frame: see `Model::fit_voids`)
            let mut void = Element::in_project(&next.grid, next.free_name(name, number), frame.level.clone(), Shape::Point(PointDef { opening: Some(OpeningKind::Void), mirrored: false, ..p }));
            void.void = Some(VoidForm { around: Some(*id), lying: false, round: false, shaft: false, ..form });
            made.push(next.add(void)?);
        }
        if made.is_empty() { return Err(Refusal::Missing) }
        next.fit_voids();
        self.modeller.model = next;
        Ok(made)
    }

    /// Makes an opening in the middle of each wall and level slab of `hosts`, or beside the openings
    /// already there; the openings made. Nothing is made when one cannot be.
    fn voids_in(&mut self, hosts: &[ElementId], round: bool) -> Result<Vec<ElementId>, Refusal> {
        let was = self.modeller.model.clone();
        let grid = was.grid;
        let mut made = Vec::new();
        let result = hosts.iter().filter_map(|id| was.get(*id)).try_for_each(|host| {
            let taken: Vec<PointDef> = was.standing_in(host.id).into_iter().filter_map(|id| match was.get(id)?.shape_in_project(&grid) { Shape::Point(p) => Some(p), _ => None }).collect();
            // one beside another keeps this much between them
            let free = |at: DVec2, along: DVec2, width: f64| taken.iter().all(|p| (p.at.truncate() - at).dot(along).abs() >= (p.size.x + width) / 2.0 + 0.1);
            let form = VoidForm { round, ..Default::default() };
            if takes_voids(host) {
                let size = usual(true, round);
                let Shape::Planar(bim_core::PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) = host.shape_in_project(&grid) else { return Ok(()) };
                let ring = bim_core::element::bowed(&outline, &bulges);
                let at = middle_of(&ring, &holes, |at| free(at, DVec2::X, size.x)).ok_or(Refusal::NotTouching)?;
                made.push(self.void_through(host.id, at, size, form)?);
            } else if is_wall(host) {
                let size = usual(false, round);
                let (start, end, height) = match host.shape_in_project(&grid) {
                    Shape::Planar(bim_core::PlanarDef { form: PlanarForm::Wall { start, end, height, .. }, .. }) => (start, end, height),
                    Shape::System(s) => (s.start, s.end, s.height),
                    _ => return Ok(()),
                };
                let length = host.arc().map_or(start.distance(end), |arc| arc.length());
                let run = (end - start).try_normalize().ok_or(Refusal::ZeroLength)?;
                let size = size.min(DVec2::new((length - 2.0 * crate::openings::JAMB).max(0.0), (height - 2.0 * crate::openings::JAMB).max(0.0)));
                let size = if round { DVec2::splat(size.min_element()) } else { size };
                if size.min_element() <= 0.0 { return Err(Refusal::NotTouching) }
                // from the middle outward, on whole decimetres
                let reach = (length - size.x) / 2.0 - crate::openings::JAMB;
                let along = (0..=(reach.max(0.0) / 0.1) as i32)
                    .flat_map(|k| [k, -k])
                    .map(|k| length / 2.0 + f64::from(k) * 0.1)
                    .find(|a| match host.arc() {
                        Some(arc) => {
                            let (at, way) = arc.at(*a);
                            free(at + grid.origin(host.tile).truncate(), way, size.x)
                        }
                        None => free(start + run * *a, run, size.x),
                    })
                    .ok_or(Refusal::NotTouching)?;
                made.push(self.void_in(host.id, along, ((height - size.y) / 2.0 * 100.0).round() / 100.0, size.x, size.y, form)?);
            }
            Ok(())
        });
        if let Err(refusal) = result {
            self.modeller.model = was;
            return Err(refusal);
        }
        if made.is_empty() { return Err(Refusal::Missing) }
        self.modeller.model.fit_voids();
        Ok(made)
    }

    /// An opening down through level slab `slab`, its middle at `at`, its width and its length.
    fn void_through(&mut self, slab: ElementId, at: DVec2, size: DVec2, form: VoidForm) -> Result<ElementId, Refusal> {
        let grid = self.modeller.model.grid;
        let host = self.modeller.model.get(slab).filter(|e| takes_voids(e)).ok_or(Refusal::NotTouching)?;
        let Shape::Planar(p) = host.shape_in_project(&grid) else { return Err(Refusal::NotTouching) };
        let PlanarForm::Slab { top, .. } = p.form else { return Err(Refusal::NotTouching) };
        let number = self.modeller.model.iter().filter(|e| e.void_form().is_some()).count() + 1;
        let thick = p.total_thickness();
        let shape = Shape::Point(PointDef { at: at.extend(top - thick), rotation: 0.0, size: size.extend(thick), opening: Some(OpeningKind::Void), mirrored: false, role: Default::default() });
        let mut e = Element::in_project(&grid, self.modeller.model.free_name(crate::app::generated_language().text("Sparing", "Opening"), number), host.level.clone(), shape);
        e.void = Some(VoidForm { lying: true, around: None, ..form });
        // (through a sloping one: where that is there)
        if let (Some((top, thick)), Shape::Point(p)) = (self.modeller.model.slab_through(host, &e), &mut e.shape) {
            p.at.z = top - thick + grid.offset(host.tile, e.tile).z;
            p.size.z = thick;
        }
        self.modeller.model.add(e)
    }

    /// For a wall or a level slab: the openings in it, each to select, and the choice of a new one.
    fn host_void_rows<'a>(&self, e: &Element, mut rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        if !(is_wall(e) || takes_voids(e)) { return rows }
        let press = |label: String, message: VoidMessage| button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Void(message));
        rows = rows.push(text(l.text("Sparing toevoegen", "Add opening")).size(12).color(p.text_secondary));
        rows = rows.push(iced::widget::row![press(l.text("Rechthoekig", "Rectangular").into(), VoidMessage::In(false)), press(l.text("Rond", "Round").into(), VoidMessage::In(true))].spacing(6));
        for void in self.modeller.model.standing_in(e.id).into_iter().filter(|id| self.modeller.model.is_void(*id)).filter_map(|id| self.modeller.model.get(id)) {
            rows = rows.push(press(void.name.clone(), VoidMessage::Select(void.id)));
        }
        rows
    }

    /// The rows of opening `e`.
    fn void_rows<'a>(&self, e: & Element, mut rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        use ElementField as F;
        let Some(form) = e.void_form() else { return rows };
        let field = |label: &str, f: F| field_row(p, label, self.element_field_text(e, f), f);
        let press = |label: &'static str, message: VoidMessage| button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Void(message));
        let frame = form.around.and_then(|id| self.modeller.model.get(id));
        let width = if form.round { (l.text("Diameter (m)", "Diameter (m)"), F::Width) } else { (l.text("Breedte (m)", "Width (m)"), F::Width) };
        let mut sizes = Vec::new();
        if frame.is_none() {
            if form.lying {
                sizes.extend([(l.text("Hart x (m)", "Middle x (m)"), F::VoidX), (l.text("Hart y (m)", "Middle y (m)"), F::VoidY)]);
            } else if self.run_through(e.id).is_some() {
                sizes.push((l.text("Hart vanaf begin wand (m)", "Middle from the start of the wall (m)"), F::VoidAlong));
            }
        }
        sizes.push(width);
        if form.lying {
            sizes.extend((!form.round).then_some((l.text("Lengte (m)", "Length (m)"), F::Depth)));
            sizes.push((l.text("Draaiing (°)", "Turn (°)"), F::Turn));
        } else {
            sizes.extend((!form.round).then_some((l.text("Hoogte (m)", "Height (m)"), F::Height)));
            sizes.push((l.text("Borstwering (m)", "Sill (m)"), F::VoidSill));
        }
        if frame.is_none() {
            let shape = |label: &'static str, round: bool| {
                let on = form.round == round;
                button(text(label).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Void(VoidMessage::Round(round)))
            };
            rows = rows.push(iced::widget::row![shape(l.text("Rechthoekig", "Rectangular"), false), shape(l.text("Rond", "Round"), true)].spacing(4));
        }
        for (label, f) in sizes {
            // around a door or a window it has the sizes that gives
            rows = rows.push(if frame.is_some() { crate::element_props::given_row(p, label, self.element_field_text(e, f)) } else { field(label, f) });
        }
        if let Shape::Point(point) = &e.shape {
            let through = if form.shaft { l.text("Lengte van de schacht (m)", "Length of the shaft (m)") } else if form.lying { l.text("Lengte door de vloer (m)", "Length through the floor (m)") } else { l.text("Lengte door de wand (m)", "Length through the wall (m)") };
            rows = rows.push(crate::element_props::given_row(p, through, format!("{:.4}", form.through(point.size))));
        }
        if form.lying && frame.is_none() {
            let on = form.shaft;
            rows = rows.push(button(text(l.text("Schacht door alle vloeren", "Shaft through all floors")).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Void(VoidMessage::Shaft(!on))));
            if on {
                let floors = self.modeller.model.iter().filter(|s| self.modeller.model.lies_in(s, e)).count();
                rows = rows
                    .push(field(l.text("Onderkant vanaf het niveau (m)", "Foot from the level (m)"), F::VoidSill))
                    .push(field(l.text("Hoogte (m)", "Height (m)"), F::Height))
                    .push(prop_row(p, l.text("Gaat door vloeren", "Goes through floors").into(), floors.to_string()));
            }
        }
        rows = rows
            .push(field(l.text("Lossing (mm)", "Draft (mm)"), F::VoidDraft))
            .push(field(l.text("Lossing (°)", "Draft (°)"), F::VoidAngle));
        let mut sides = iced::widget::Row::new().spacing(4);
        let faces = if form.lying { [(false, l.text("Boven", "Top")), (true, l.text("Onder", "Underside"))] } else { [(false, l.text("Buiten", "Outside")), (true, l.text("Binnen", "Inside"))] };
        for (left, name) in faces {
            let on = form.left == left;
            sides = sides.push(button(text(name).size(12)).padding([3, 10]).style(move |_, st| p.ribbon_button(on, st)).on_press(Message::Void(VoidMessage::WideLeft(left))));
        }
        rows = rows.push(prop_row(p, l.text("Wijde kant", "Wide side").into(), String::new())).push(sides);
        if let Some(frame) = frame {
            rows = rows
                .push(field(l.text("Stelruimte (mm)", "Clearance (mm)"), F::VoidClearance))
                .push(prop_row(p, l.text("Volgt", "Follows").into(), frame.name.clone()))
                .push(press(l.text("Kozijn selecteren", "Select the frame"), VoidMessage::Select(frame.id)))
                .push(press(l.text("Losmaken van het kozijn", "Let go of the frame"), VoidMessage::LetGo));
        }
        self.stop_rows(e, rows, p, l)
    }

    /// For a door or a window: the opening made for it, or the button that makes one.
    fn frame_void_row<'a>(&self, e: & Element, rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        if !is_frame(e) { return rows }
        let (label, message) = match self.modeller.model.void_around(e.id) {
            Some(id) => (l.text("Sparing selecteren", "Select the opening"), VoidMessage::Select(id)),
            None => (l.text("Sparing maken", "Make an opening"), VoidMessage::Around),
        };
        rows.push(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Void(message)))
    }

    /// An opening in wall `wall`, the middle of its foot `along` from the start of the wall and
    /// `sill` above its base.
    fn void_in(&mut self, wall: ElementId, along: f64, sill: f64, width: f64, height: f64, form: VoidForm) -> Result<ElementId, Refusal> {
        let grid = self.modeller.model.grid;
        let host = self.modeller.model.get(wall).ok_or(Refusal::Missing)?;
        let (start, end, base, thick) = match host.shape_in_project(&grid) {
            Shape::Planar(p) => match p.form {
                bim_core::element::PlanarForm::Wall { start, end, base, .. } => (start, end, base, p.total_thickness()),
                _ => return Err(Refusal::NotTouching),
            },
            Shape::System(s) if !s.lies() => (s.start, s.end, s.base, s.member.max_element()),
            _ => return Err(Refusal::NotTouching),
        };
        let (start, run): (DVec2, DVec2) = match host.arc() {
            Some(arc) => {
                let (start, run) = arc.line_at(along);
                (start + grid.origin(host.tile).truncate(), run)
            }
            None => (start, (end - start).try_normalize().ok_or(Refusal::ZeroLength)?),
        };
        let number = self.modeller.model.iter().filter(|e| e.void_form().is_some()).count() + 1;
        let shape = Shape::Point(PointDef { at: (start + run * along).extend(base + sill), rotation: run.y.atan2(run.x), size: DVec3::new(width, thick, height), opening: Some(OpeningKind::Void), mirrored: false, role: Default::default() });
        let mut e = Element::in_project(&grid, self.modeller.model.free_name(crate::app::generated_language().text("Sparing", "Opening"), number), host.level.clone(), shape);
        e.void = Some(form);
        self.modeller.model.add(e)
    }
}

/// The middle of `ring` when it lies within it, outside its `holes` and is `free`; else the point
/// nearest to it where that is so.
fn middle_of(ring: &[DVec2], holes: &[Vec<DVec2>], free: impl Fn(DVec2) -> bool) -> Option<DVec2> {
    let (lo, hi) = ring.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), q| (lo.min(*q), hi.max(*q)));
    let middle = (lo + hi) / 2.0;
    let good = |q: &DVec2| point_in_ring(*q, ring) == Inside::Inside && holes.iter().all(|h| point_in_ring(*q, h) == Inside::Outside) && free(*q);
    if good(&middle) {
        return Some(middle);
    }
    const STEPS: i32 = 40;
    let step = (hi - lo) / f64::from(STEPS);
    let near = |a: &DVec2, b: &DVec2| a.distance_squared(middle).total_cmp(&b.distance_squared(middle));
    (1..STEPS).flat_map(|i| (1..STEPS).map(move |k| lo + step * DVec2::new(f64::from(i), f64::from(k)))).filter(good).min_by(near)
}
