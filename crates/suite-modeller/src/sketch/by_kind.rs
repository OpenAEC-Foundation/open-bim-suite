//! What a sketch is for: roofs with their slopes, ceilings in a room, ramps, zones and bodies,
//! and the hint each gives.

use super::*;

#[easy_ext::ext(SketchByKindExt)]
pub impl App {
    /// Joins the planes `made` of one roof along the ridges and hips they share: each pair by a
    /// mitre, so that none runs through another. A pair the kernel cannot join stays as it is.
    fn mitre_roof(&mut self, made: &[ElementId]) {
        let grid = self.modeller.model.grid;
        let ring = |id: &ElementId| match self.modeller.model.get(*id)?.shape_in_project(&grid) {
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, .. }, .. }) => Some((*id, outline)),
            _ => None,
        };
        let planes: Vec<(ElementId, Vec<DVec2>)> = made.iter().filter_map(ring).collect();
        let word = if self.modeller.join_word.is_empty() { "Connection" } else { self.modeller.join_word };
        let mut joined = false;
        for (k, (a, ring)) in planes.iter().enumerate() {
            for (b, other) in &planes[k + 1..] {
                if !beside(ring, other) {
                    continue;
                }
                let n = self.modeller.model.iter().filter(|e| matches!(e.shape, Shape::Connection(_))).count() + 1;
                let level = self.modeller.model.get(*a).and_then(|e| e.level.clone());
                let mitre = bim_core::ConnectionDef::new(bim_core::ConnectionKind::Mitre, *a, *b);
                joined |= self.modeller.model.add(bim_core::Element::in_project(&grid, format!("{word} {n}"), level, Shape::Connection(mitre))).is_ok();
            }
        }
        if joined {
            self.show_modelled();
        }
    }

    /// Whether the sketch open is a new roof's: the Slab tool makes a roof.
    fn sketching_roof(&self) -> bool {
        self.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && !s.stair) && self.modeller.placement.of(super::super::ModelTool::Slab).role == bim_core::SlabRole::Roof
    }

    /// The slope of the picked line of a roof's outline: a field for its angle, and a button
    /// that takes its slope away or gives it back (H).
    fn sketch_slope_row(&self, p: crate::theme::Palette, l: Language) -> Option<iced::Element<'static, crate::app::Message>> {
        use crate::app::Message;
        use iced::widget::{button, row, text, text_input};
        let sketch = self.modeller.sketch.as_ref().filter(|_| self.sketching_roof())?;
        let line = sketch.picked.and_then(|k| sketch.segments.get(k))?;
        let own = sketch.slopes.iter().find(|(a, b, _)| same_line(*a, *b, line)).map(|(_, _, degrees)| *degrees);
        let angle = own.unwrap_or(self.modeller.placement.of(super::super::ModelTool::Slab).sill);
        let field = text_input("", &format!("{angle}")).on_input(Message::SketchSlope).size(12).padding([2, 6]).width(60);
        let none = angle == 0.0;
        let toggle = button(text(l.text("Geen helling (H)", "No slope (H)")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(none, s)).on_press(Message::EditKey('h'));
        Some(row![text(l.text("Helling van deze rand (°)", "Slope of this edge (°)")).size(12).color(p.text_secondary), field, toggle].spacing(6).align_y(iced::Center).into())
    }

    /// The angle typed for the picked line of a roof's outline (degrees, 0 to 85).
    fn sketch_slope_typed(&mut self, typed: String) {
        let Ok(degrees) = typed.trim().replace(',', ".").parse::<f64>() else { return };
        if !(0.0..=85.0).contains(&degrees) || !self.sketching_roof() {
            return;
        }
        let Some(sketch) = self.modeller.sketch.as_mut() else { return };
        let Some(line) = sketch.picked.and_then(|k| sketch.segments.get(k)).copied() else { return };
        match sketch.slopes.iter_mut().find(|(a, b, _)| same_line(*a, *b, &line)) {
            Some(own) => own.2 = degrees,
            None => sketch.slopes.push((line.a, line.b, degrees)),
        }
    }

    /// Picks line `index` of the open sketch, as a click on it with the Pick tool does, and with
    /// `slope` gives it that angle (degrees; 0: no slope, a gable) when the sketch is a roof's.
    /// Tells how many lines the sketch has; an error when none is open or it has no such line.
    fn sketch_pick_line(&mut self, index: usize, slope: Option<f64>) -> Result<usize, String> {
        let sketch = self.modeller.sketch.as_mut().ok_or("no sketch is open")?;
        let lines = sketch.segments.len();
        if index >= lines {
            return Err(format!("the sketch has {lines} lines: 0 to {}", lines.saturating_sub(1)));
        }
        sketch.tool = SketchTool::Pick;
        sketch.choose(vec![index]);
        if let Some(degrees) = slope {
            if !self.sketching_roof() {
                return Err("only the lines of a roof's outline slope: start the sketch with the Roof tool".into());
            }
            if !(0.0..=85.0).contains(&degrees) {
                return Err("slope: 0 to 85 degrees".into());
            }
            self.sketch_slope_typed(format!("{degrees}"));
        }
        Ok(lines)
    }

    /// The Roof tool: the Slab tool making a roof, its sketch open; a roof that would be flat
    /// gets the usual pitch.
    fn start_roof_tool(&mut self, name: &'static str) {
        let mut s = self.modeller.placement.of(super::super::ModelTool::Slab);
        s.role = bim_core::SlabRole::Roof;
        s.kind = None;
        if s.sill <= 0.0 {
            s.sill = ROOF_PITCH;
        }
        self.modeller.placement.set_tool(super::super::ModelTool::Slab, s);
        if self.modeller.tool.is_some_and(|(t, _)| t == super::super::ModelTool::Slab) {
            self.set_model_tool(None);
        }
        self.start_model_tool(Some((super::super::ModelTool::Slab, name)));
    }

    /// What the Slab tool makes becomes a ceiling: of no type yet, and at the usual height above
    /// its level when it lay on the level itself.
    fn ceiling_settings(&mut self) {
        let mut s = self.modeller.placement.of(super::super::ModelTool::Slab);
        if s.role != bim_core::SlabRole::Ceiling {
            s.kind = None;
        }
        s.role = bim_core::SlabRole::Ceiling;
        if s.offset.abs() < 1e-9 {
            s.offset = CEILING_HEIGHT;
        }
        self.modeller.placement.set_tool(super::super::ModelTool::Slab, s);
    }

    /// The Ceiling button: the sketch of a new ceiling, drawn as a floor is.
    fn start_ceiling_tool(&mut self, name: &'static str) {
        self.ceiling_settings();
        if self.modeller.tool.is_some_and(|(t, _)| t == super::super::ModelTool::Slab) {
            self.set_model_tool(None);
        }
        self.start_model_tool(Some((super::super::ModelTool::Slab, name)));
    }

    /// Automatic ceiling on, or off again: with it on a click in a room makes its ceiling.
    fn toggle_ceiling_room(&mut self) {
        let on = !self.modeller.ceiling_room;
        self.set_model_tool(None);
        self.modeller.transform = None;
        self.modeller.refusal = None;
        if on {
            self.ceiling_settings();
        }
        self.modeller.ceiling_room = on;
    }

    /// A click at (x, y) while Automatic ceiling is on: the room under it, of the level worked
    /// on, gets a ceiling along the walls around it, and the tool stays on for the next room.
    /// False when the tool is off, so the click is another's.
    fn ceiling_room_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if !self.modeller.ceiling_room {
            return false;
        }
        self.modeller.refusal = None;
        let (z, _, level) = self.work_plane();
        let Some(p) = self.plane_point(x, y, width, height, z) else { return true };
        let spaces = self.spaces();
        // the room of this level; where the walls are on none, the one whose floor is nearest
        let Some(room) = spaces.iter().filter(|s| crate::spaces::inside(&s.outline, p.truncate())).min_by(|a, b| {
            let far = |s: &crate::spaces::Space| (u8::from(s.level != level), (s.z - z).abs());
            let (a, b) = (far(a), far(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        }) else { return true };
        let (lo, hi) = room.outline.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), c| (lo.min(*c), hi.max(*c)));
        let mut shape = self.shape_for(super::super::ModelTool::Slab, lo.extend(z), hi.extend(z));
        match &mut shape {
            Shape::System(s) => s.outline = room.outline.clone(),
            Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, bulges, .. }, .. }) => {
                *outline = room.outline.clone();
                holes.clear();
                bulges.clear();
            }
            _ => return true,
        }
        let name = self.placed_name(super::super::ModelTool::Slab, "Ceiling");
        match self.add_element(name, level, shape) {
            Ok(made) => {
                self.keep_model_history();
                self.select_modelled(made);
                // selecting ends no tool: the next room can be clicked
                self.modeller.ceiling_room = true;
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        true
    }

    /// What Automatic ceiling waits for, said over the view while it is on.
    fn ceiling_room_hint(&self, l: Language) -> Option<String> {
        self.modeller.ceiling_room.then(|| l.text("Automatisch plafond · klik in een ruimte: het plafond volgt de wanden eromheen · Esc: stoppen", "Automatic ceiling · click in a room: the ceiling follows the walls around it · Esc: stop").to_string())
    }

    /// The Ramp button: on, or off again. With it on two clicks draw a ramp: where it starts, on
    /// the level worked on, and where it ends, a storey higher.
    fn toggle_ramp(&mut self) {
        let on = self.modeller.ramp.is_none();
        self.set_model_tool(None);
        self.modeller.transform = None;
        self.modeller.refusal = None;
        self.modeller.ramp = on.then_some(None);
        self.modeller.cursor = None;
    }

    /// How far the ramp being drawn rises: to the level above the one worked on, else a metre.
    fn ramp_rise(&self) -> f64 {
        let (_, storey, _) = self.work_plane();
        if storey > 1e-6 { storey } else { RAMP_RISE }
    }

    /// The ramp from `from` up to `to` (scene points on the work plane): a slab [`RAMP_WIDTH`]
    /// wide about the line between them, that rises from its lower end at the level to
    /// [`ramp_rise`](Self::ramp_rise) above it at its upper end. None while the two are one point.
    fn ramp_shape(&self, from: DVec3, to: DVec3) -> Option<Shape> {
        let (a, b) = (from.truncate(), to.truncate());
        let length = a.distance(b);
        if length < 0.05 {
            return None;
        }
        let along = (b - a) / length;
        let half = along.perp() * (RAMP_WIDTH / 2.0);
        let (z, ..) = self.work_plane();
        let mut shape = self.shape_for(super::super::ModelTool::Slab, from, to);
        let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, holes, top, bulges, role, slope }, .. }) = &mut shape else { return None };
        // anticlockwise, its last edge the lower end: the slab rises from there
        *outline = vec![a - half, b - half, b + half, a + half];
        holes.clear();
        bulges.clear();
        *top = z;
        *role = bim_core::SlabRole::Ramp;
        *slope = Some(bim_core::element::Slope { edge: 3, angle: (self.ramp_rise() / length).atan() });
        Some(shape)
    }

    /// A click at (x, y) while the Ramp tool is on: the first is where the ramp starts, the
    /// second where it ends, and the ramp is made; the tool stays on for the next. False when
    /// the tool is off, so the click is another's.
    fn ramp_click(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        let Some(first) = self.modeller.ramp else { return false };
        self.modeller.refusal = None;
        let (z, _, level) = self.work_plane();
        let Some(p) = self.plane_point(x, y, width, height, z) else { return true };
        let p = self.snapped(p, x, y, width, height);
        let Some(from) = first else {
            self.modeller.ramp = Some(Some(p));
            self.modeller.cursor = Some(p);
            return true;
        };
        let Some(shape) = self.ramp_shape(from, p) else { return true };
        let name = self.placed_name(super::super::ModelTool::Slab, "Ramp");
        match self.add_element(name, level, shape) {
            Ok(made) => {
                self.keep_model_history();
                self.select_modelled(made);
                self.modeller.ramp = Some(None);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        true
    }

    /// What the Ramp tool waits for, said over the view while it is on, with how steep the ramp
    /// drawn so far is.
    fn ramp_hint(&self, l: Language) -> Option<String> {
        let first = self.modeller.ramp?;
        let rise = self.ramp_rise();
        Some(match (first, self.modeller.cursor) {
            (Some(from), Some(to)) if from.truncate().distance(to.truncate()) > 0.05 => {
                let run = from.truncate().distance(to.truncate());
                format!("{} · {:.2} m · 1:{:.1} ({:.1}%) · Esc", l.text("Hellingbaan: klik het bovenste eind", "Ramp: click its upper end"), rise, run / rise, 100.0 * rise / run)
            }
            (Some(_), _) => l.text("Hellingbaan: klik het bovenste eind · Esc: stoppen", "Ramp: click its upper end · Esc: stop").to_string(),
            (None, _) => l.text("Hellingbaan: klik het onderste eind · Esc: stoppen", "Ramp: click its lower end · Esc: stop").to_string(),
        })
    }

    /// The Driving zone button: opens the sketch of a new driving zone, or closes it when it is
    /// open. The zone is a slab of the usual thickness, so there is no strip to ask for one.
    fn start_zone_tool(&mut self) {
        if self.modeller.sketch.as_ref().is_some_and(|s| s.zone) {
            return self.leave_sketch();
        }
        self.set_model_tool(None);
        let (z, _, level) = self.work_plane();
        self.modeller.points.clear();
        self.modeller.refusal = None;
        self.modeller.sketch = Some(Sketch { surface: None, file: None, vertex: None, corners: Vec::new(), moving: None, rise: None, element: None, new: Some(("Zone", level)), stair: false, zone: true, body: false, bars: None, path: Vec::new(), slopes: Vec::new(), top: z, segments: Vec::new(), tool: SketchTool::Line, first: None, second: None, cursor: None, picked: None, selection: Vec::new(), tracing: None, held: None, error: None, pending: None, spline: Vec::new(), face: None });
    }

    /// Draws the face of a free body on the work plane with `tool`; the tool that is on stops it.
    fn start_body_tool(&mut self, tool: SketchTool) {
        if let Some(sketch) = self.modeller.sketch.as_ref().filter(|s| s.body) {
            if sketch.tool == tool {
                return self.leave_sketch();
            }
            return self.sketch_set_tool(tool);
        }
        self.start_zone_tool();
        if let Some(sketch) = self.modeller.sketch.as_mut() {
            (sketch.zone, sketch.body) = (false, true);
            sketch.new = Some((crate::app::generated_language().text("Vrije vorm", "Free body"), sketch.new.take().and_then(|(_, level)| level)));
        }
        self.sketch_set_tool(tool);
    }

    /// The face drawn becomes a thin body, a linear element with the face as its section, which
    /// is then pushed up or down.
    fn finish_body_sketch(&mut self, outer: Vec<DVec2>, holes: Vec<Vec<DVec2>>, name: &str, level: Option<String>) {
        let (z, ..) = self.work_plane();
        let (lo, hi) = outer.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let middle = (lo + hi) / 2.0;
        // a section runs anticlockwise round its middle, its holes the other way
        let ring = |mut points: Vec<DVec2>, left: bool| {
            if (area2(&points) > 0.0) != left {
                points.reverse();
            }
            points.into_iter().map(|p| p - middle).collect::<Vec<_>>()
        };
        let profile = bim_core::profile::ProfileDef::Polygon { outer: ring(outer, true), holes: holes.into_iter().map(|h| ring(h, false)).collect() };
        let shape = Shape::Linear(bim_core::LinearDef { start: middle.extend(z), end: middle.extend(z + FACE), profile, roll: 0.0, role: Default::default() });
        match self.add_element(name, level, shape) {
            Ok(id) => {
                self.leave_sketch();
                self.show_modelled();
                self.select_modelled(id);
                self.push_pull();
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Push/pull: the upper end of the upright element selected follows the cursor, or a height
    /// typed; a click puts it down and Esc leaves it as it was.
    fn push_pull(&mut self) {
        let picked = self.selected_modelled();
        let upright = |id: &ElementId| self.modeller.model.get(*id).is_some_and(|e| matches!(&e.shape, Shape::Linear(l) if (l.end - l.start).truncate().length() < 1e-9));
        let [id] = picked[..] else {
            self.status = crate::app::Status::Error(crate::app::generated_language().text("Kies één vrije vorm of kolom om omhoog of omlaag te trekken.", "Select one free body or column to push or pull.").to_string());
            return;
        };
        if !upright(&id) {
            self.status = crate::app::Status::Error(crate::app::generated_language().text("Duwen/trekken werkt op een vrije vorm of een rechtopstaande kolom.", "Push/pull works on a free body or an upright column.").to_string());
            return;
        }
        self.open_edit_mode(id);
        // the end that lies highest
        let top = self.edit_points_now().map_or(1, |(p, _)| usize::from(p[1].z >= p[0].z));
        if let Some(edit) = self.modeller.edit.as_mut() {
            (edit.picked, edit.grips) = (vec![top], true);
        }
        self.begin_grab(top, true);
        if let Some(grab) = self.modeller.edit.as_mut().and_then(|e| e.grab.as_mut()) {
            grab.axis = Some(crate::edit::Axis::Z);
        }
    }

    /// The sketch of a new driving zone is finished over `outline`: the zone is made, named for
    /// the next letter free (Zone A, Zone B, ...) and selected.
    fn finish_zone_sketch(&mut self, outline: Vec<DVec2>, name: &str, level: Option<String>) {
        let (z, ..) = self.work_plane();
        let form = PlanarForm::Slab { outline, holes: Vec::new(), top: z, bulges: Vec::new(), role: Default::default(), slope: None };
        let slab = PlanarDef { form, thickness: super::super::SLAB_THICKNESS, openings: Vec::new(), build_up: None };
        let id = match self.add_element(name, level, Shape::Planar(slab)) {
            Ok(id) => id,
            Err(refusal) => {
                self.modeller.refusal = Some(refusal);
                return;
            }
        };
        if let Some(mut zone) = self.modeller.model.get(id).cloned() {
            zone.zone = Some(Default::default());
            zone.name = self.next_zone_name();
            let _ = self.modeller.model.replace(zone);
        }
        self.leave_sketch();
        self.show_modelled();
        self.select_modelled(id);
    }

    /// The name of the next driving zone: "Zone " and the first letter (then pair of letters, as
    /// a spreadsheet counts its columns) no zone has.
    fn next_zone_name(&self) -> String {
        let taken: Vec<&str> = self.modeller.model.iter().filter(|e| e.is_zone()).map(|e| e.name.as_str()).collect();
        (0..).map(zone_name).find(|name| !taken.contains(&name.as_str())).unwrap_or_default()
    }

    /// Cancel: the sketch leaves with the floor unchanged, whatever tool is on.
    fn cancel_sketch(&mut self) {
        self.leave_sketch();
    }

    /// The banner while the sketch is open: why it could not finish, and what the keys do.
    fn sketch_hint(&self, l: Language) -> Option<String> {
        let sketch = self.modeller.sketch.as_ref()?;
        if let (Some(drag), Some(i)) = (&sketch.held, sketch.picked) {
            if drag.before.get(i).is_some_and(|s| s.bulge != 0.0) {
                let s = sketch.segments.get(i)?;
                let label = l.text("Boog buigen: hoogte", "Bend arc: rise");
                return Some(format!("{label} {:.0} mm · Esc", s.at(0.5).distance((s.a + s.b) / 2.0) * 1000.0));
            }
            let label = l.text("Rand verplaatsen", "Move edge");
            let mm = sketch.segments.get(i)?.a.distance(drag.targets[0]) * 1000.;
            return Some(format!("{label} · {mm:.0} mm · Esc"));
        }
        if let Some(m) = &sketch.moving {
            use super::super::edit::Axis;
            let axes = match (sketch.face, m.motion.axis) {
                (None, Some(Axis::Z)) => l.text("Kies X of Y in dit profiel","Choose X or Y in this profile"),
                (Some(f), Some(Axis::X)) if f.along.x.abs() < 1e-10 => l.text("Kies Y of Z","Choose Y or Z"),
                (Some(f), Some(Axis::Y)) if f.along.y.abs() < 1e-10 => l.text("Kies X of Z","Choose X or Z"),
                (Some(_), _) => l.text("Wandvlak","Wall plane"),
                _ => "XY",
            };
            return Some(format!("{axes} · {}",m.motion.hint(l)));
        }
        let hint = match sketch.tool {
            SketchTool::Pick if sketch.face.is_some() => l.text(
                "Sleep een hoek of ruitje · G verplaats · Tab klaar",
                "Drag a corner or diamond · G move · Tab finish",
            ),
            SketchTool::Pick => l.text(
                "Punt of lijn (Shift of kader: meer) · G verplaats · CO kopieert · Del verwijdert · Tab klaar · Esc terug",
                "Point or line (Shift or a box: more) · G move · CO copies · Del removes · Tab finish · Esc back",
            ),
            SketchTool::Copy if sketch.picked.is_none() => l.text("Kopiëren: kies een contourlijn", "Copy: select an outline segment"),
            SketchTool::Copy if sketch.first.is_none() => l.text("Kopiëren: kies het basispunt", "Copy: pick the base point"),
            SketchTool::Copy => l.text("Kopiëren: kies het doelpunt", "Copy: pick the destination point"),
            SketchTool::Line => l.text("Lijn: klik de punten · Esc: stoppen · Tab: klaar", "Line: click the points · Esc: stop · Tab: done"),
            SketchTool::Rectangle => l.text("Rechthoek: klik twee hoeken · Esc: stoppen · Tab: klaar", "Rectangle: click two corners · Esc: stop · Tab: done"),
            SketchTool::Path => l.text(
                "Looplijn: klik de voet, dan de punten tot de kop (een knik wordt een bordes) · Esc: klaar met de lijn · Tab: trap maken",
                "Climb line: click the foot, then the points up to the head (a corner becomes a landing) · Esc: line done · Tab: make the stair",
            ),
            SketchTool::Circle => l.text("Cirkel: klik het middelpunt en een punt op de cirkel · Esc: stoppen · Tab: klaar", "Circle: click its centre and a point on it · Esc: stop · Tab: done"),
            SketchTool::Trace => l.text(
                "Overnemen (PK): klik een wandzijde, vloerrand, balk of stramien · Esc: stoppen · Tab: klaar",
                "Pick lines (PK): click a side of a wall, an edge of a floor, a beam or a grid line · Esc: stop · Tab: done",
            ),
            SketchTool::Ellipse if sketch.second.is_some() => l.text("Klik een punt dat de andere halve as geeft", "Click a point that gives the other half axis"),
            SketchTool::Ellipse if sketch.first.is_some() => l.text("Klik het eind van een as", "Click the end of an axis"),
            SketchTool::Ellipse => l.text("Ellips: klik het middelpunt, het eind van een as en een punt voor de andere halve as · Esc: stoppen · Tab: klaar", "Ellipse: click its centre, the end of an axis and a point for the other half axis · Esc: stop · Tab: done"),
            SketchTool::Arc if sketch.second.is_some() => l.text("Klik een punt op de boog", "Click a point on the arc"),
            SketchTool::Arc if sketch.first.is_some() => l.text("Klik het eindpunt van de boog", "Click the end of the arc"),
            SketchTool::Arc => l.text(
                "Boog: klik het begin, het eind en een punt op de boog · Esc: stoppen · Tab: klaar",
                "Arc: click its start, its end and a point on it · Esc: stop · Tab: done",
            ),
            SketchTool::Spline => l.text(
                "Spline: klik de punten, de kromme loopt er glad doorheen · klik het eerste punt om te sluiten · Enter of rechtermuisknop: klaar met de spline · Esc: weg",
                "Spline: click the points, the curve runs smoothly through them · click the first point to close it · Enter or right button: end the spline · Esc: drop it",
            ),
            SketchTool::Trim => l.text("Trimmen (TR): klik het stuk dat weg moet · Esc: stoppen · Tab: klaar", "Trim (TR): click the stretch to take away · Esc: stop · Tab: done"),
        };
        let why = sketch.error.map(|e| e.reason(l)).or_else(|| self.modeller.refusal.map(|r| l.translate(r.reason())));
        let name = if sketch.stair {
            l.text("Trapschets", "Stair sketch")
        } else if sketch.bars.is_some() {
            l.text("Vlakwapening", "Area reinforcement")
        } else if sketch.face.is_some() {
            l.text("Wandprofiel bewerken", "Edit wall profile")
        } else {
            let role = sketch.element.and_then(|id| self.modeller.model.get(id)).and_then(|e| match &e.shape {
                Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, .. }) => Some(*role),
                _ => None,
            }).or_else(|| sketch.surface.as_ref().map(|e| e.role)).unwrap_or_else(|| if sketch.new.is_some() { self.modeller.placement.of(super::super::ModelTool::Slab).role } else { bim_core::SlabRole::Floor });
            match role {
                bim_core::SlabRole::Roof => l.text("Dakprofiel bewerken", "Edit roof profile"),
                bim_core::SlabRole::Ceiling => l.text("Plafondprofiel bewerken", "Edit ceiling profile"),
                bim_core::SlabRole::Floor => l.text("Vloerprofiel bewerken", "Edit floor profile"),
                bim_core::SlabRole::Ramp => l.text("Profiel van de hellingbaan bewerken", "Edit ramp profile"),
            }
        };
        Some(match why {
            Some(why) => format!("{name}: {why} · {hint}"),
            None => {
                // a new floor: which way its slabs go, and whether it shows where it is drawn
                let slab = super::super::ModelTool::Slab;
                let new = sketch.new.is_some() && !sketch.stair && sketch.face.is_none() && self.modeller.tool.is_some_and(|(t, _)| t == slab);
                let laid = new && sketch.segments.is_empty() && self.floor_type(&self.modeller.placement.of(slab)).is_some();
                let bears = if laid { l.text(" · de platen rusten op de lijn die je het eerst tekent", " · the slabs bear on the line drawn first") } else { "" };
                format!("{name}: {hint}{bears}{}", if new { self.unseen_note(slab, l) } else { String::new() })
            }
        })
    }
}
