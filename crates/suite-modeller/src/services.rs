//! Building services on their appliances: the connectors of a boiler, a radiator or a basin are
//! points a run lands on, a run drawn at another height gets its riser to the connector, and what
//! is connected is a network that is selected as one.

use crate::ext::modeller::*;
use crate::app::{prop_row, App, Message};
use crate::selection::Pickable;
use crate::theme::Palette;
use bim_core::{Connector, Element, ElementId, Shape};
use iced::widget::{button, text, Column};
use openaec_ui::design::a11y;
use openaec_ui::Language;

use super::{vertical_run, ModelTool};
use crate::placement::Choice;

/// How near in plan a run's end is to a connector to be on it (metres).
const ON: f64 = 1e-3;

/// How far beside a run the next one is drawn while no distance was typed (metres).
pub const BESIDE: f64 = 0.15;
/// How many runs are drawn beside one at once at most.
pub const MOST_BESIDE: usize = 50;

/// How fast air in a duct and water in a pipe usually flow at most (m/s).
const DUCT_SPEED: f64 = 4.0;
const PIPE_SPEED: f64 = 1.0;

/// The insulation `round` a run in words: what it is of and how thick.
pub(crate) fn insulation_text(round: &bim_core::Insulation, library: &bim_library::Library, lang: bim_library::Lang) -> String {
    format!("{} {} mm", library.material(&round.material).map_or(round.material.as_str(), |m| m.name(lang)), bim_library::millimetres(round.thickness, lang))
}

/// How large the Appliance tool makes a part of a run: along it, across it and high.
fn part_size(s: &crate::app::kinds::modeller::placement::Settings) -> glam::DVec3 {
    glam::DVec3::new(s.width, s.depth.max(0.01), s.height.unwrap_or(s.appliance.usual().0.z))
}

/// How a run is laid, named in the interface language.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LaidAs(bim_core::Laid, Language);

impl std::fmt::Display for LaidAs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            bim_core::Laid::Rigid => self.1.text("Star", "Rigid"),
            bim_core::Laid::Flexible => self.1.text("Flexibel", "Flexible"),
            bim_core::Laid::Provisional => self.1.text("Voorlopig", "Provisional"),
        })
    }
}

#[easy_ext::ext(ModellerServicesExt)]
pub impl App {
    fn start_service_run(&mut self, service: bim_core::Service, l: Language) {
        let Some(kind) = bim_core::LinearKind::of_service(service.role()) else { return };
        let tool = ModelTool::Linear(kind);
        let mut settings = self.modeller.placement.of(tool);
        let stop = self.modeller.tool.is_some_and(|t| t.0 == tool) && settings.service == Some(service);
        self.set_model_tool(None);
        if !stop {
            settings.service = Some(service);
            self.modeller.placement.set(tool, settings);
            self.set_model_tool(Some((tool, crate::placement::service_label(service, l))));
        }
    }

    /// Select only the runs that have an unconnected end. Equipment ports
    /// and branches are matched by the same systems as network selection.
    fn select_open_runs(&mut self, l: Language) {
        let model = &self.modeller.model;
        let mut count=0;
        let mut runs=Vec::new();
        for el in model.iter().filter(|e|e.linear_kind().is_some_and(bim_core::LinearKind::is_service)) {
            let Some(id) = self.shown_modelled(el.id) else { continue };
            let n=model.open_service_ends(el.id).len();
            if n>0 {
                count+=n;
                runs.push(Pickable::Element(id));
            }
        }
        let n=runs.len();
        self.sel.clear();
        self.sel.extend(runs);
        self.selection_changed();
        self.status=crate::app::Status::Loaded(format!("{count} {} · {n} {}",l.text("open uiteinden","open ends"),l.text("trajecten","runs")));
    }

    /// The selected runs of a building service.
    fn selected_runs(&self) -> Vec<ElementId> {
        let is_run = |id: &ElementId| self.modeller.model.get(*id).and_then(Element::linear_kind).is_some_and(bim_core::LinearKind::is_service);
        self.selected_modelled().into_iter().filter(is_run).collect()
    }

    /// Whether a run is selected that has an open end.
    fn selected_open_runs(&self) -> bool {
        self.selected_runs().into_iter().any(|id| !self.modeller.model.open_service_ends(id).is_empty())
    }

    /// Closes every open end of the selected runs with a cap. A run too short for one keeps its
    /// open end, and the pane says so.
    fn cap_open_ends(&mut self) {
        use bim_core::{join::Cap, ConnectionDef, ConnectionKind};
        self.modeller.refusal = None;
        let mut added = Vec::new();
        for id in self.selected_runs() {
            let model = &mut self.modeller.model;
            let Some(run) = model.get(id).cloned() else { continue };
            let Shape::Linear(line) = run.shape_in_project(&model.grid) else { continue };
            for open in model.open_service_ends(id) {
                let cap = Cap { at_end: open.distance(line.end) < open.distance(line.start), ..Cap::of(line.role) };
                let shape = Shape::Connection(ConnectionDef::new(ConnectionKind::Cap(cap), id, id));
                let mut e = Element::in_project(&model.grid, "", run.level.clone(), shape);
                e.service = run.service;
                match model.add(e) {
                    Ok(cap) => added.push(cap),
                    Err(refusal) => self.modeller.refusal = Some(refusal),
                }
            }
        }
        if !added.is_empty() {
            let selected = self.selected_modelled();
            self.name_fittings(added);
            self.show_modelled();
            self.select_modelled_all(&selected);
        }
    }

    /// Makes room wherever the runs selected go through a wall or a floor: a sleeve round a round
    /// run, an opening round another one or in a framed wall. Where there is room already nothing
    /// is made, and what has become too tight for its run is made anew, so it can be done again
    /// after a run was moved or made larger. One step to take back.
    fn sleeve_runs(&mut self) {
        use crate::voids::CLEARANCE;
        let selected = self.selected_modelled();
        let before = self.modeller.model.clone();
        let mut made = false;
        for id in self.selected_runs() {
            let tight = self.modeller.model.tight_rooms(id).unwrap_or_default();
            let stops = self.stops_of(&tight);
            self.modeller.model.remove_all(&tight);
            for c in self.modeller.model.crossings(id).unwrap_or_default() {
                match self.room_for_run(&c, CLEARANCE) {
                    Ok(room) => {
                        self.keep_stop(room, c.at, &stops);
                        made = true;
                    }
                    Err(refusal) => {
                        // all of them or none
                        self.modeller.model = before;
                        self.modeller.refusal = Some(refusal);
                        return;
                    }
                }
            }
        }
        self.modeller.refusal = (!made).then_some(bim_core::Refusal::HasRoom);
        if made {
            self.show_modelled();
            self.select_modelled_all(&selected);
        }
    }

    /// The sleeve or the opening a run needs at `c`, `clearance` larger all round.
    fn room_for_run(&mut self, c: &bim_core::crossing::Crossing, clearance: f64) -> Result<ElementId, bim_core::Refusal> {
        use crate::VoidsExt;
        use bim_core::element::PlanarForm;
        use bim_core::{Refusal, VoidForm};
        let model = &self.modeller.model;
        let host = model.get(c.host).ok_or(Refusal::Missing)?.shape_in_project(&model.grid);
        // (planks and slabs, not the studs of a framed wall)
        if c.round && !matches!(&host, Shape::System(s) if !s.lies()) {
            let mut sleeve = model.sleeve_at(c, clearance);
            let designation = sleeve.cast_in.as_ref().map(|c| c.designation.clone()).unwrap_or_default();
            let number = model.iter().filter(|e| e.class() == sleeve.class()).count() + 1;
            let word = crate::placement::cast_in_label(bim_core::cast_in::CastInKind::Sleeve, crate::app::generated_language());
            sleeve.name = format!("{word} {designation} {number}");
            return self.modeller.model.add(sleeve);
        }
        let size = c.size + 2.0 * clearance;
        let form = VoidForm { round: c.round, clearance, ..Default::default() };
        let (start, end, base) = match &host {
            Shape::Planar(p) => match &p.form {
                PlanarForm::Wall { start, end, base, .. } => (*start, *end, *base),
                _ => return self.void_through(c.host, c.at.truncate(), size, form),
            },
            Shape::System(s) if !s.lies() => (s.start, s.end, s.base),
            _ => return Err(Refusal::NotTouching),
        };
        let along = (c.at.truncate() - start).dot((end - start).normalize_or_zero());
        self.void_in(c.host, along, c.at.z - base - size.y / 2.0, size.x, size.y, form)
    }

    /// Whether the two elements selected are runs of one kind that an offset can join.
    fn selected_beside(&self) -> Option<bim_core::LinearRole> {
        let [a, b] = self.selected_modelled()[..] else { return None };
        let kind = |id| self.modeller.model.get(id)?.linear_kind().filter(|k: &bim_core::LinearKind| k.is_service());
        kind(a).filter(|k| kind(b) == Some(*k)).map(bim_core::LinearKind::service_role)
    }

    /// Joins the two runs selected, which run the same way beside each other, by one fitting that
    /// goes from the one line to the other.
    fn offset_runs(&mut self) {
        self.modeller.refusal = None;
        let chosen = self.selected_modelled();
        let (Some(role), &[a, b]) = (self.selected_beside(), &chosen[..]) else {
            self.modeller.refusal = Some(bim_core::Refusal::NotLinear);
            return;
        };
        let word = if self.modeller.join_word.is_empty() { "Connection" } else { self.modeller.join_word };
        let kind = bim_core::ConnectionKind::Transition(bim_core::join::Transition::beside(role, bim_core::join::Offset::Round));
        self.put_join(word, bim_core::ConnectionDef::new(kind, a, b));
    }

    /// The fitting connection `c` is made with by the type of its runs: a tee of the make that type
    /// has, or a bend of its make and radius, or the sharpest the kernel makes where the type has a
    /// sharper one. None
    /// when its runs are of no type of the library, or the fitting is that already.
    fn fitting_of_type(&self, c: &bim_core::ConnectionDef) -> Option<bim_core::ConnectionKind> {
        // (a bend has the profile of its first run, so that one's type goes first; a tee that of the
        // run that ends on the other)
        let of = |id: ElementId| self.library.service_type(self.modeller.model.get(id)?.service_type.as_deref()?);
        let bend = match c.kind {
            bim_core::ConnectionKind::Bend(bend) => bend,
            bim_core::ConnectionKind::Tee(tee) => {
                use bim_library::service::TeeStyle;
                let make = match of(c.secondary).or_else(|| of(c.primary))?.fittings.tee {
                    TeeStyle::Tee => bim_core::join::TeeMake::Straight,
                    TeeStyle::Saddle => bim_core::join::TeeMake::Saddle,
                    TeeStyle::Wye => bim_core::join::TeeMake::Wye,
                    TeeStyle::Shoe => bim_core::join::TeeMake::Shoe,
                    TeeStyle::Cone => bim_core::join::TeeMake::Cone,
                };
                return (make != tee.make).then_some(bim_core::ConnectionKind::Tee(bim_core::join::Tee { make, ..tee }));
            }
            _ => return None,
        };
        let fittings = c.members().find_map(of)?.fittings;
        let radius = fittings.radius.max(0.5);
        let make = match fittings.bend {
            bim_library::service::BendStyle::Elbow | bim_library::service::BendStyle::Bent => bim_core::join::BendMake::Smooth,
            bim_library::service::BendStyle::Segmented => bim_core::join::BendMake::Segments,
            bim_library::service::BendStyle::Mitre => bim_core::join::BendMake::Mitre,
        };
        let of_type = bim_core::join::Bend { radius, make, ..bend };
        (of_type != bend).then_some(bim_core::ConnectionKind::Bend(of_type))
    }

    /// Makes fitting `id` as the type of its runs has it, where there is room for that; else it
    /// stays as it is.
    fn fit_to_type(&mut self, id: ElementId) {
        let Some(e) = self.modeller.model.get(id).cloned() else { return };
        let Shape::Connection(c) = &e.shape else { return };
        let Some(kind) = self.fitting_of_type(c) else { return };
        let members: Vec<ElementId> = c.members().collect();
        let mut typed = e.clone();
        typed.shape = Shape::Connection(bim_core::ConnectionDef { kind, ..c.clone() });
        let model = &mut self.modeller.model;
        if model.replace(typed).is_ok() && members.iter().any(|m| model.evaluate(*m).is_err()) {
            // two bends that fit apart can take all of a short run between them
            let _ = model.replace(e);
        }
    }

    /// The service the runs of `tool` are drawn in, when the strip has one of its kind.
    fn tool_service(&self, tool: ModelTool) -> Option<bim_core::Service> {
        self.modeller.placement.of(tool).service.filter(|v| tool == ModelTool::Appliance || Some(v.role()) == tool.service())
    }

    /// The service a run of `tool` from `a` to `b` is of: the strip's, or with none there the one
    /// of the run or the connector it starts on, else of the one it ends on. Over or under it
    /// counts, as a riser goes there.
    fn run_service(&self, tool: ModelTool, a: glam::DVec3, b: glam::DVec3) -> Option<bim_core::Service> {
        let role = tool.service()?;
        if let Some(service) = self.tool_service(tool) {
            return Some(service);
        }
        let model = &self.modeller.model;
        let on_run = |q: glam::DVec3| {
            model.iter().filter(|e| tool.linear_kind().is_some() && e.linear_kind() == tool.linear_kind()).find_map(|e| {
                let Shape::Linear(l) = e.shape_in_project(&model.grid) else { return None };
                let ends = [l.start, l.end].into_iter().any(|end| (end - q).truncate().length() < ON);
                e.service.filter(|_| ends || bim_core::join::to_segment(q, l.start, l.end) < ON)
            })
        };
        let on_connector = |q: glam::DVec3| {
            model.iter().filter(|e| matches!(e.shape, Shape::Point(_))).flat_map(|e| model.connectors(e.id).into_iter().map(|(c, _)| (c, e.service))).find_map(|(c, own)| c.service.or(own).filter(|v| c.role == role && v.role() == role && (c.at - q).truncate().length() < ON))
        };
        [a, b].into_iter().find_map(|q| on_run(q).or_else(|| on_connector(q)))
    }

    /// Gives the selected run `service`, and with it every run and fitting connected to it that
    /// is in the same service as it was, so that they stay joined. What it lands on is not
    /// changed: a connector of an appliance keeps its own service.
    fn set_network_service(&mut self, service: Option<bim_core::Service>) {
        let Some(e) = self.defined().filter(|e| e.linear_kind().is_some_and(bim_core::LinearKind::is_service)).cloned() else { return };
        self.modeller.refusal = None;
        if e.service == service {
            return;
        }
        // through its own service only: past a boiler the return pipe is another system
        let model = &self.modeller.model;
        let changed: Vec<Element> = model.connected_in_service(e.id).into_iter().filter_map(|id| model.get(id)).map(|other| Element { service, ..other.clone() }).collect();
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Gives the runs selected the insulation of type `id` of the library round them, or takes
    /// away what they have: one step to take back. What takes none (a cable tray) stays as it is.
    fn insulate_runs(&mut self, id: Option<&str>) {
        self.cover_runs(bim_library::service::Place::Insulation, id);
    }

    /// Gives the ducts selected the lining `id` of the library inside them, or none: one step to
    /// take back.
    fn line_runs(&mut self, id: Option<&str>) {
        self.cover_runs(bim_library::service::Place::Lining, id);
    }

    /// Gives the runs selected that take it the cover `id` of the library at `place`, or none.
    fn cover_runs(&mut self, place: bim_library::service::Place, id: Option<&str>) {
        let inside = place == bim_library::service::Place::Lining;
        let cover = match id {
            None => None,
            Some(id) => {
                let Some(cover) = self.library.cover_type(id).filter(|c| c.place == place) else { return };
                Some(Box::new(bim_core::Insulation { kind: Some(cover.id.clone()), material: cover.material.clone(), thickness: cover.thickness }))
            }
        };
        let changed: Vec<Element> = self
            .selected_runs()
            .into_iter()
            .filter_map(|id| self.modeller.model.get(id))
            .filter(|e| match inside {
                true => e.linear_kind().is_some_and(bim_core::LinearKind::takes_lining) && e.lining != cover,
                false => e.linear_kind().is_some_and(bim_core::LinearKind::takes_insulation) && e.insulation != cover,
            })
            .map(|e| match inside {
                true => Element { lining: cover.clone(), ..e.clone() },
                false => Element { insulation: cover.clone(), ..e.clone() },
            })
            .collect();
        if changed.is_empty() {
            return;
        }
        let selected = self.selected_modelled();
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled_all(&selected);
            }
            Err(why) => self.modeller.refusal = Some(why),
        }
    }

    /// Lays the runs selected as `laid` says, those that can be laid so: one step to take back.
    /// The bends and the transitions a hose or a provisional run has no use for go, and what is
    /// made rigid gets its own.
    fn lay_runs(&mut self, laid: bim_core::Laid) {
        let changed: Vec<Element> = self
            .selected_runs()
            .into_iter()
            .filter_map(|id| self.modeller.model.get(id))
            .filter(|e| e.laid_as() != laid && e.ways_laid().contains(&laid))
            .map(|e| Element { laid, ..e.clone() })
            .collect();
        if changed.is_empty() {
            return;
        }
        let selected = self.selected_modelled();
        let before = self.modeller.model.clone();
        let ids: Vec<ElementId> = changed.iter().map(|e| e.id).collect();
        self.modeller.refusal = None;
        for e in changed {
            if let Err(why) = self.modeller.model.replace(e) {
                self.modeller.model = before;
                self.modeller.refusal = Some(why);
                return;
            }
        }
        self.joins_follow(&ids);
        self.show_modelled();
        self.select_modelled_all(&selected);
    }

    /// The covers of the library at `place` for the pane, none first, and which of them `e` has. What it
    /// has that is of no type of the library is offered as it is.
    fn cover_choices(&self, e: &Element, place: bim_library::service::Place, l: Language) -> (Vec<Choice>, Choice) {
        let none = Choice { id: None, name: l.text("Geen", "None").to_string() };
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let mut all = vec![none.clone()];
        all.extend(self.library.cover_types.iter().filter(|c| c.place == place).map(|c| Choice { id: Some(c.id.clone()), name: c.name(&self.library.materials, lang) }));
        let own = if place == bim_library::service::Place::Lining { e.lined() } else { e.insulated() };
        let now = match own {
            None => none,
            Some(round) => all.iter().find(|c| c.id.is_some() && c.id == round.kind).cloned().unwrap_or_else(|| {
                let own = Choice { id: round.kind.clone(), name: insulation_text(round, &self.library, lang) };
                all.push(own.clone());
                own
            }),
        };
        (all, now)
    }

    /// The open connectors a run of `tool` can land on: those of its kind of run and of its
    /// service, no run on them yet.
    fn open_connectors(&self, tool: ModelTool) -> Vec<Connector> {
        let Some(role) = tool.service() else { return Vec::new() };
        let service = self.tool_service(tool);
        let model = &self.modeller.model;
        model
            .iter()
            .filter(|e| matches!(e.shape, Shape::Point(_)))
            .flat_map(|e| model.connectors(e.id))
            .filter(|(c, run)| run.is_none() && c.role == role && (service.is_none() || c.service.is_none() || c.service == service))
            .map(|(c, _)| c)
            .collect()
    }

    /// Where the type of a run asks for an eccentric reducer: takes a level run of another size
    /// that goes on in line from the end of a run up or down, so that the top of the two is one
    /// line, and of a drain the bottom. The runs drawn on from it stay at that height. Whether it
    /// meets a run of another size so.
    fn keep_side_flush(&mut self, tool: ModelTool, shape: &mut Shape) -> bool {
        use bim_core::Service;
        let going_on = self.modeller.placement.last_wall.is_some();
        let before = if going_on { self.modeller.placement.flush } else { 0.0 };
        self.modeller.placement.flush = 0.0;
        let Shape::Linear(run) = shape else { return false };
        let level = |l: &bim_core::LinearDef| (l.end.z - l.start.z).abs() < 1e-6 && (l.end - l.start).length() > ON;
        let eccentric = self.modeller.placement.of(tool).kind.as_deref().and_then(|id| self.library.service_type(id))
            .is_some_and(|t| t.fittings.transition == bim_library::service::TransitionStyle::Eccentric);
        let Some(kind) = tool.linear_kind().filter(|k| k.is_service() && eccentric && level(run)) else { return false };
        let mut by = before;
        let service = self.run_service(tool, run.start, run.end);
        let drain = matches!(service, Some(Service::Waste | Service::RainWater));
        // how far a run reaches over its line, or under it
        let reach = |l: &bim_core::LinearDef| -> Option<f64> {
            let (axes, _) = bim_core::element::linear_axes(l).ok()?;
            let way = if drain { -glam::DVec3::Z } else { glam::DVec3::Z };
            Some(l.profile.profile().ok()?.support(glam::DVec2::new(way.dot(axes.x), way.dot(axes.y))))
        };
        let along = (run.end - run.start).normalize_or_zero();
        let mine = reach(run);
        let model = &self.modeller.model;
        let shift = model.iter().filter(|e| e.linear_kind() == Some(kind) && e.service == service).find_map(|e| {
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { return None };
            if !level(&l) || l.profile == run.profile || (l.end - l.start).normalize_or_zero().cross(along).length() > 1e-6 {
                return None;
            }
            // one of its ends is where that run ends, and it goes on from there
            let raised = run.start + glam::DVec3::Z * by;
            let ended = run.end + glam::DVec3::Z * by;
            let meets = [(l.start, l.end), (l.end, l.start)].into_iter().any(|(end, far)| {
                (raised.distance(end) < ON && (end - far).dot(along) > 0.0) || (ended.distance(end) < ON && (far - end).dot(along) > 0.0)
            });
            meets.then_some((reach(&l)? - mine?) * if drain { -1.0 } else { 1.0 })
        });
        by += shift.unwrap_or(0.0);
        run.start.z += by;
        run.end.z += by;
        self.modeller.placement.flush = by;
        shift.is_some()
    }

    /// The risers a run just drawn needs to the connectors its ends are over or under: a
    /// vertical run of its profile from each such end to the connector, its width across the run.
    /// Taken before the run is added, so the connectors are still open.
    fn risers_to_connectors(&self, tool: ModelTool, shape: &Shape) -> Vec<Shape> {
        let (Shape::Linear(run), Some(kind)) = (shape, tool.linear_kind().filter(|k| k.has_risers())) else { return Vec::new() };
        let open = self.open_connectors(tool);
        let flat = (run.end - run.start).truncate().try_normalize();
        [run.start, run.end]
            .into_iter()
            .filter_map(|end| {
                let c = open.iter().find(|c| (c.at - end).truncate().length() < ON)?;
                ((c.at.z - end.z).abs() > 1e-6).then(|| vertical_run(kind, end, c.at, run.profile.clone(), flat.map_or(0.0, |flat| crate::upright_roll(flat, c.at.z > end.z))))
            })
            .collect()
    }

    /// The line run `id` is part of: the runs that go on from each other end to end in one
    /// service, from one end to the other or up to a branch, and the points they go through.
    fn line_of_runs(&self, id: ElementId) -> Option<(Vec<ElementId>, Vec<glam::DVec3>)> {
        let model = &self.modeller.model;
        let first = model.get(id)?;
        let kind = first.linear_kind().filter(|k| k.is_service())?;
        let mut runs: Vec<(ElementId, glam::DVec3, glam::DVec3)> = Vec::new();
        for e in model.iter().filter(|e| e.linear_kind() == Some(kind) && e.service == first.service) {
            if let Shape::Linear(l) = e.shape_in_project(&model.grid) {
                runs.push((e.id, l.start, l.end));
            }
        }
        let own = *runs.iter().find(|r| r.0 == id)?;
        let (mut ids, mut points) = (std::collections::VecDeque::from([id]), std::collections::VecDeque::from([own.1, own.2]));
        for forward in [true, false] {
            loop {
                let end = if forward { *points.back()? } else { *points.front()? };
                let mut here = runs.iter().filter(|r| r.1.distance(end) < ON || r.2.distance(end) < ON);
                // (two ends here: this run's and that of the one it goes on in)
                let (Some(a), Some(b), None) = (here.next(), here.next(), here.next()) else { break };
                let next = if ids.contains(&a.0) { b } else { a };
                if ids.contains(&next.0) {
                    break;
                }
                let far = if next.1.distance(end) < ON { next.2 } else { next.1 };
                if forward {
                    ids.push_back(next.0);
                    points.push_back(far);
                } else {
                    ids.push_front(next.0);
                    points.push_front(far);
                }
            }
        }
        Some((ids.into(), points.into()))
    }

    /// Draws the line of runs the selected one is part of again beside itself, at the distance
    /// typed, as many times as typed: runs of the same type, size and service, with their own
    /// bends. The new run farthest from the selected one is selected, so the next goes beside that.
    fn run_beside(&mut self) {
        let Some(id) = self.selected_runs().first().copied() else { return };
        let Some((ids, points)) = self.line_of_runs(id) else { return };
        self.modeller.refusal = None;
        // (the side is that of the selected run as it was drawn, whichever way the line was read)
        let k = ids.iter().position(|run| *run == id).unwrap_or(0);
        let turned = match self.modeller.model.get(id).map(|e| e.shape_in_project(&self.modeller.model.grid)) {
            Some(Shape::Linear(l)) => l.start.distance(points[k]) > ON,
            _ => false,
        };
        let distance = self.modeller.beside.unwrap_or(BESIDE) * if turned { -1.0 } else { 1.0 };
        let times = self.modeller.beside_count.unwrap_or(1);
        let lines: Vec<Vec<glam::DVec3>> = (1..=times).map_while(|n| bim_core::parallel::beside(&points, distance * n as f64)).collect();
        let mut model = self.modeller.model.clone();
        let (mut added, mut next) = (Vec::new(), None);
        for (beside, (n, run)) in lines.iter().flat_map(|line| ids.iter().enumerate().map(move |run| (line, run))) {
            let Some(e) = model.get(*run).cloned() else { continue };
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { continue };
            let (a, b) = if l.start.distance(points[n]) < ON { (beside[n], beside[n + 1]) } else { (beside[n + 1], beside[n]) };
            // (inside a sharp corner a short run has no room)
            if a.distance(b) < 0.01 || (b - a).dot(l.end - l.start) <= 0.0 {
                continue;
            }
            let shape = Shape::Linear(bim_core::LinearDef { start: a, end: b, ..l });
            let number = model.iter().filter(|o| o.class() == e.class()).count() + 1;
            let word = e.name.trim_end_matches(|c: char| c.is_ascii_digit()).trim_end().to_string();
            let mut new = Element::in_project(&model.grid, format!("{word} {number}").trim(), e.level.clone(), shape);
            (new.service, new.service_type, new.grade, new.insulation, new.lining) = (e.service, e.service_type.clone(), e.grade.clone(), e.insulation.clone(), e.lining.clone());
            new.phase.made = self.phase_drawn_in();
            match model.add(new) {
                Ok(made) => {
                    added.push(made);
                    if *run == id {
                        next = Some(made);
                    }
                }
                Err(refusal) => {
                    self.modeller.refusal = Some(refusal);
                    return;
                }
            }
        }
        if added.is_empty() {
            return;
        }
        self.modeller.model = model;
        self.joins_follow(&added);
        self.show_modelled();
        self.select_modelled(next.unwrap_or(added[0]));
    }

    /// Finds the systems of the building services again where something of them changed since the
    /// model was shown last, and lets their names go along.
    fn find_systems(&mut self) {
        let model = &self.modeller.model;
        let of_services = |e: &Element| match &e.shape {
            Shape::Linear(_) => e.linear_kind().is_some_and(bim_core::LinearKind::is_service),
            Shape::Connection(c) => c.kind.is_fitting(),
            Shape::Point(p) => !p.role.is_object(),
            _ => false,
        };
        // (a run that has gone is no longer in the model: it was in one of the systems)
        let changed = match self.modeller.kept.model.as_ref() {
            Some(before) => model.differing(before).into_iter().any(|(now, was)| now.into_iter().chain(was).any(of_services)),
            None => true,
        };
        // (how rough a run is inside is said by its type)
        let retyped = !changed && !self.modeller.flows.is_empty() && self.modeller.kept.library.as_ref() != Some(&self.library);
        if changed {
            self.modeller.systems = model.service_systems();
            self.modeller.flows = model.flows();
            self.modeller.model.follow_systems(&self.modeller.systems);
        }
        if changed || retyped {
            self.follow_flows();
        }
    }

    /// What system `k` of those there are is called: as the user says, else by its service, with
    /// a number where there are more of one service.
    fn system_label(&self, k: usize, l: Language) -> String {
        let Some((service, members)) = self.modeller.systems.get(k) else { return String::new() };
        if let Some(said) = self.modeller.model.named_system(*service, members).filter(|s| !s.name.trim().is_empty()) {
            return said.name.clone();
        }
        let label = crate::placement::service_label(*service, l);
        let same = |systems: &[(bim_core::Service, Vec<ElementId>)]| systems.iter().filter(|(s, _)| s == service).count();
        if same(&self.modeller.systems) > 1 { format!("{label} {}", same(&self.modeller.systems[..=k])) } else { label.to_string() }
    }

    /// Takes the name or the colour typed for the system `e` is part of. A colour is taken once it
    /// is one; an empty field gives back that of the service.
    fn type_of_system(&mut self, e: &Element, field: crate::app::kinds::modeller::element_props::ElementField, typed: &str) {
        use crate::app::kinds::modeller::element_props::ElementField;
        let Some((service, members)) = self.modeller.systems.iter().find(|(service, members)| Some(*service) == e.service && members.contains(&e.id)).cloned() else { return };
        let typed = typed.trim();
        let colour = match typed {
            "" => None,
            _ => match crate::drawing::signs::edit::colour_typed(typed) {
                Some(colour) => Some(colour),
                None if field == ElementField::SystemColour => return,
                None => None,
            },
        };
        let mut model = self.modeller.model.clone();
        model.say_of_system(service, &members, |said| match field {
            ElementField::SystemName => said.name = typed.to_string(),
            _ => said.colour = colour,
        });
        if model != self.modeller.model {
            self.modeller.model = model;
            self.show_modelled();
            self.select_modelled(e.id);
        }
    }

    /// Selects the network of the selected element: every run, fitting and appliance connected
    /// to it. A beam or a column selects the frame it is part of.
    fn select_network(&mut self) {
        let Some(id) = self.selected_modelled().first().copied() else { return };
        let network = self.modeller.model.network(id);
        if network.len() < 2 {
            return;
        }
        let shown: Vec<Pickable> = network.iter().filter_map(|id| self.shown_modelled(*id)).map(Pickable::Element).collect();
        self.sel.clear();
        self.sel.extend(shown);
        self.selection_changed();
    }

    /// The terminals selected, where nothing else is: they say how much flows.
    fn selected_terminals(&self) -> Vec<ElementId> {
        let ids = self.selected_modelled();
        let terminal = |id: &ElementId| matches!(self.modeller.model.get(*id).map(|e| &e.shape), Some(Shape::Point(p)) if p.opening.is_none() && p.role.takes_flow());
        if ids.iter().all(terminal) { ids } else { Vec::new() }
    }

    /// The field of how much the terminals selected take or give; open where they differ. It is
    /// given to all of them on Enter, as one step to take back.
    fn flow_row(&self, p: Palette, l: Language) -> Option<iced::Element<'static, Message>> {
        use crate::app::kinds::modeller::element_props::ElementField;
        let ids = self.selected_terminals();
        let first = *ids.first()?;
        let flow = |id: &ElementId| self.modeller.model.get(*id).and_then(|e| e.flow);
        let typed = self.modeller.typing.as_ref().filter(|(id, f, _)| *id == first && *f == ElementField::Flow).map(|(_, _, typed)| typed.clone());
        let own = flow(&first).filter(|own| ids.iter().all(|id| flow(id) == Some(*own)));
        let shown = typed.unwrap_or_else(|| own.map_or(String::new(), |v| v.to_string()));
        Some(crate::element_props::field_row(p, l.text("Volumestroom (m³/h)", "Flow (m³/h)"), shown, ElementField::Flow))
    }

    /// Gives the terminals selected the flow typed; nothing typed takes it away.
    fn give_flow(&mut self, typed: &str) {
        let flow = crate::element_props::number(typed).filter(|v| v.is_finite() && *v > 0.0 && *v <= 1e6);
        if flow.is_none() && !typed.trim().is_empty() {
            return;
        }
        let ids = self.selected_terminals();
        let changed: Vec<Element> = ids.iter().filter_map(|id| self.modeller.model.get(*id)).filter(|e| e.flow != flow).map(|e| Element { flow, ..e.clone() }).collect();
        if changed.is_empty() {
            return;
        }
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.show_modelled();
                self.select_modelled_all(&ids);
            }
            Err(why) => self.modeller.refusal = Some(why),
        }
    }

    /// How fast it may flow in run `e` when it is sized by its flow (m/s): as typed, else what is
    /// usual in a duct and in a pipe.
    fn speed_limit(&self, e: &Element) -> f64 {
        self.modeller.speed_limit.unwrap_or(if e.linear_kind() == Some(bim_core::LinearKind::Duct) { DUCT_SPEED } else { PIPE_SPEED })
    }

    /// The pressure lost to friction in run `e` by what flows through it (pascals a metre); none
    /// where it is of no type, whose wall is not known, or of a service that says no fluid.
    fn friction_in(&self, e: &Element) -> Option<f64> {
        let Shape::Linear(l) = &e.shape else { return None };
        let hourly = self.modeller.flows.get(&e.id)?.hourly;
        bim_core::flow::friction(&l.profile, hourly, e.service?.fluid()?, self.roughness_of(e)?)
    }

    /// Run `e` in the smallest size of its type in which what it carries flows no faster than the
    /// limit and, where that is typed, loses no more to friction, or in the largest there is; none when it carries nothing or is of no type.
    fn sized_by_flow(&self, e: &Element) -> Option<Element> {
        let hourly = self.modeller.flows.get(&e.id)?.hourly;
        let series = self.library.service_type(e.service_type.as_deref()?)?;
        let (Shape::Linear(l), Some(kind)) = (&e.shape, e.linear_kind()) else { return None };
        let limit = self.speed_limit(e);
        let mut sizes: Vec<(f64, bim_core::ProfileDef, bool)> = series
            .sizes
            .iter()
            .map(|size| crate::run_profile(Some(series), kind, series.section == bim_library::service::Section::Round, size.width, size.height, Some(size.wall)))
            .map(|profile| {
                // (with the lining it has, which takes room in every size)
                let sized = Element { shape: Shape::Linear(bim_core::LinearDef { profile: profile.clone(), ..l.clone() }), ..e.clone() };
                let fits = self.modeller.friction_limit.is_none_or(|most| self.friction_in(&sized).is_none_or(|lost| lost <= most));
                (bim_core::flow::clear_area_of(&sized), profile, fits)
            })
            .collect();
        sizes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let fits = sizes.iter().position(|(area, _, fits)| *fits && hourly / 3600.0 <= limit * area).or(sizes.len().checked_sub(1))?;
        let profile = sizes.swap_remove(fits).1;
        Some(Element { shape: Shape::Linear(bim_core::LinearDef { profile, ..l.clone() }), ..e.clone() })
    }

    /// Gives the runs selected the size their flow asks for: one step to take back.
    fn size_runs(&mut self) {
        self.finish_element_field();
        let runs = self.selected_runs();
        let changed: Vec<Element> = runs.iter().filter_map(|id| self.modeller.model.get(*id)).filter_map(|e| self.sized_by_flow(e).filter(|sized| sized != e)).collect();
        if changed.is_empty() {
            return;
        }
        let selected = self.selected_modelled();
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
                self.select_modelled_all(&selected);
            }
            Err(why) => self.modeller.refusal = Some(why),
        }
    }

    /// The run of `role` under the cursor and the point of its axis there: in a plan one of the
    /// storey worked on, in 3D the first the cursor's ray meets.
    fn run_under(&self, role: bim_core::LinearRole, x: f32, y: f32, width: f32, height: f32) -> Option<(ElementId, glam::DVec3)> {
        use glam::{DVec3, Vec3};
        let plan = self.shown_view().is_some_and(|view| self.document.plan(view).is_some());
        let (z, storey, _) = self.work_plane();
        let (from, way) = if plan {
            (self.plane_point(x, y, width, height, z)? + DVec3::Z * (storey + 1.0), -DVec3::Z)
        } else {
            let inv = (self.camera.view_proj(width / height) * self.model_matrix()).inverse();
            let (nx, ny) = (2.0 * x / width - 1.0, 1.0 - 2.0 * y / height);
            let near = inv.project_point3(Vec3::new(nx, ny, 0.0)).as_dvec3();
            (near, (inv.project_point3(Vec3::new(nx, ny, 1.0)).as_dvec3() - near).try_normalize()?)
        };
        let model = &self.modeller.model;
        let mut found: Option<(f64, ElementId, DVec3)> = None;
        for e in model.iter().filter(|e| matches!(&e.shape, Shape::Linear(l) if l.role == role)) {
            let Shape::Linear(l) = e.shape_in_project(&model.grid) else { continue };
            if plan && !(z - 0.15..=z + storey).contains(&l.start.z.min(l.end.z)) {
                continue;
            }
            let Ok(profile) = l.profile.profile() else { continue };
            let reach = profile.outer().iter().map(|q| q.length()).fold(0.0, f64::max);
            // where the ray and the axis are nearest each other
            let (axis, off) = (l.end - l.start, from - l.start);
            let long = axis.length();
            let (b, c) = (way.dot(axis), axis.length_squared());
            let across = c - b * b;
            if across < 1e-9 {
                continue;
            }
            let along = ((axis.dot(off) - b * way.dot(off)) / across).clamp(0.0, 1.0);
            // (on whole centimetres along the run, as a free click is)
            let along = ((along * long * 100.0).round() / 100.0 / long).min(1.0);
            let on = l.start + axis * along;
            let far = (on - from).dot(way);
            if far > 0.0 && (from + way * far).distance(on) <= reach && found.as_ref().is_none_or(|(d, ..)| far < *d) && self.shown_modelled(e.id).is_some() {
                found = Some((far, e.id, on));
            }
        }
        found.map(|(_, id, at)| (id, at))
    }

    /// The part of a run the Appliance tool would put in the run under the cursor.
    fn part_under(&self, x: f32, y: f32, width: f32, height: f32) -> Option<bim_core::PointDef> {
        self.modeller.tool.filter(|(tool, _)| *tool == ModelTool::Appliance)?;
        let s = self.modeller.placement.of(ModelTool::Appliance);
        let (run, at) = self.run_under(s.appliance.in_line()?, x, y, width, height)?;
        self.modeller.model.part_in_run(run, at, s.appliance, part_size(&s)).ok()
    }

    /// A click of the Appliance tool with a part of a run (a damper, a valve, a pump) on such a
    /// run: the part is put in it, turned along it, and the run goes on past it. Whether the click
    /// was on one.
    fn place_in_run(&mut self, tool: ModelTool, name: &'static str, x: f32, y: f32, width: f32, height: f32) -> bool {
        let s = self.modeller.placement.of(tool);
        let Some(role) = s.appliance.in_line().filter(|_| tool == ModelTool::Appliance) else { return false };
        let Some((run, at)) = self.run_under(role, x, y, width, height) else { return false };
        let at = self.modeller.exact.take().unwrap_or(at);
        let model = &self.modeller.model;
        let numbered = |name: &str, class: &str| format!("{name} {}", model.iter().filter(|e| e.class() == class).count() + 1);
        let part = numbered(self.placed_name(tool, name), s.appliance.class());
        let goes_on = model.get(run).map_or(String::new(), |e| {
            let base = e.name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(e.name.as_str(), |(base, _)| base);
            numbered(base, e.class())
        });
        let size = part_size(&s);
        self.modeller.refusal = None;
        match self.modeller.model.put_in_run(run, at, s.appliance, size, &part, &goes_on) {
            Ok((part, beyond)) => {
                if let Some(mut e) = self.modeller.model.get(part).cloned() {
                    e.phase.made = self.phase_drawn_in();
                    // (a type with connectors of its own may have them elsewhere than in the run)
                    e.object_type = s.kind.filter(|id| self.library.object_type(id).is_some_and(|t| t.connectors.is_empty()));
                    self.modeller.model.insert(e);
                }
                self.joins_follow(&[run, beyond]);
                self.show_modelled();
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
        true
    }

    /// The rows of an element of the building services: the connectors of an appliance, each
    /// connected or open, and the network it is part of with a button that selects it.
    fn service_rows<'a>(&self, e: &Element, mut rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        let model = &self.modeller.model;
        for (c, run) in model.connectors(e.id) {
            let what = match c.service {
                Some(service) => crate::placement::service_label(service, l),
                None if bim_core::LinearKind::of_service(c.role) == Some(bim_core::LinearKind::Duct) => l.text("Kanaal", "Duct"),
                None if bim_core::LinearKind::of_service(c.role) == Some(bim_core::LinearKind::CableTray) => l.text("Kabel", "Cable"),
                None => l.text("Leiding", "Pipe"),
            };
            let state = match run.and_then(|id| model.get(id)) {
                Some(run) => run.name.clone(),
                None => l.text("open", "open").to_string(),
            };
            rows = rows.push(prop_row(p, format!("{} {}", l.text("Aansluiting", "Connector"), what.to_lowercase()), state));
        }
        rows = rows.push(self.flow_row(p, l));
        rows = self.fitting_fields(p, l).into_iter().fold(rows, Column::push);
        if let Some(flow) = self.modeller.flows.get(&e.id) {
            rows = rows.push(prop_row(p, l.text("Volumestroom", "Flow").to_string(), format!("{} m³/h", (flow.hourly * 100.0).round() / 100.0)));
            if let Some(speed) = flow.speed {
                rows = rows.push(prop_row(p, l.text("Snelheid", "Speed").to_string(), format!("{speed:.2} m/s")));
            }
            if let Some(friction) = self.friction_in(e) {
                rows = rows.push(prop_row(p, l.text("Wrijving", "Friction").to_string(), format!("{friction:.2} Pa/m")));
            }
            // the size it asks for, of the type the run is of
            if self.sized_by_flow(e).is_some() {
                use crate::app::kinds::modeller::element_props::ElementField;
                let make = l.text("Maat op snelheid en wrijving", "Size by speed and friction");
                rows = rows
                    .push(crate::element_props::field_row(p, l.text("Hoogste snelheid [m/s]", "Highest speed [m/s]"), self.element_field_text(e, ElementField::SpeedLimit), ElementField::SpeedLimit))
                    .push(crate::element_props::field_row(p, l.text("Hoogste wrijving [Pa/m]", "Highest friction [Pa/m]"), self.element_field_text(e, ElementField::FrictionLimit), ElementField::FrictionLimit))
                    .push(a11y::named(button(text(make).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::SizeRuns), a11y::Role::Button, make));
            }
        }
        rows = self.route_rows(e, rows, p, l);
        if let (true, Shape::Linear(run)) = (e.linear_kind().is_some_and(bim_core::LinearKind::is_service), e.shape_in_project(&model.grid)) {
            let label = l.text("Systeem", "System");
            let options = crate::placement::served(Some(run.role), l);
            let picked = options.iter().find(|o| o.0 == e.service).copied();
            rows = rows.push(
                iced::widget::row![
                    text(label).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)),
                    openaec_ui::design::a11y::menu::pick_list(options, picked, |o: crate::placement::Served| Message::NetworkService(o.0)).text_size(12).padding([2, 6]).width(iced::Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
            // the name and the colour of the system it is part of
            if e.service.is_some() {
                use crate::app::kinds::modeller::element_props::ElementField;
                let own = self.modeller.systems.iter().position(|(service, members)| Some(*service) == e.service && members.contains(&e.id));
                let usual = own.map_or(String::new(), |k| self.system_label(k, l));
                for (label, field, hint) in [(l.text("Naam systeem", "Name of the system"), ElementField::SystemName, usual.as_str()), (l.text("Kleur systeem", "Colour of the system"), ElementField::SystemColour, "#rrggbb")] {
                    let shown = self.element_field_text(e, field);
                    let input = crate::element_props::waiting_field(iced::widget::text_input(hint, &shown).size(12).padding([3, 6]), field, label, &shown);
                    rows = rows.push(
                        iced::widget::row![
                            text(label).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)),
                            iced::widget::container(input).width(iced::Length::FillPortion(3)),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    );
                }
            }
            // how it is laid
            {
                let label = l.text("Uitvoering", "Laid");
                let options: Vec<LaidAs> = e.ways_laid().iter().map(|laid| LaidAs(*laid, l)).collect();
                rows = rows.push(openaec_ui::design::widgets::select_row(p.look, label, options, Some(LaidAs(e.laid_as(), l)), |c: LaidAs| Message::LayRuns(c.0)));
            }
            if e.linear_kind().is_some_and(bim_core::LinearKind::takes_insulation) {
                let label = l.text("Isolatie", "Insulation");
                let (options, now) = self.cover_choices(e, bim_library::service::Place::Insulation, l);
                rows = rows.push(openaec_ui::design::widgets::select_row(p.look, label, options, Some(now), |c: Choice| Message::InsulateRuns(c.id)));
            }
            if e.linear_kind().is_some_and(bim_core::LinearKind::takes_lining) {
                let label = l.text("Binnenbekleding", "Lining");
                let (options, now) = self.cover_choices(e, bim_library::service::Place::Lining, l);
                rows = rows.push(openaec_ui::design::widgets::select_row(p.look, label, options, Some(now), |c: Choice| Message::LineRuns(c.id)));
            }
            if let Some((_, end)) = crate::element_props::inverts(&run) {
                rows = rows.push(prop_row(p, l.text("Binnenonderkant eind (m)", "Invert at end (m)").to_string(), format!("{end:.3}")));
            }
            // the next one beside it
            {
                use crate::app::kinds::modeller::element_props::ElementField;
                let label = l.text("Afstand hart op hart (mm)", "Distance between centres (mm)");
                let shown = self.element_field_text(e, ElementField::Beside);
                let input = iced::widget::text_input("150", &shown).on_input(|t| Message::ElementField(ElementField::Beside, t)).on_submit(Message::RunBeside).size(12).padding([3, 6]);
                let count = l.text("Aantal ernaast", "Number beside it");
                let times = self.element_field_text(e, ElementField::BesideCount);
                let number = iced::widget::text_input("1", &times).on_input(|t| Message::ElementField(ElementField::BesideCount, t)).on_submit(Message::RunBeside).size(12).padding([3, 6]);
                let make = l.text("Evenwijdig ernaast", "Another beside it");
                rows = rows
                    .push(
                        iced::widget::row![
                            text(label).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)),
                            iced::widget::container(crate::app::common::view_props::said_field(input, label, &shown)).width(iced::Length::FillPortion(3)),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .push(
                        iced::widget::row![
                            text(count).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)),
                            iced::widget::container(crate::app::common::view_props::said_field(number, count, &times)).width(iced::Length::FillPortion(3)),
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .push(a11y::named(button(text(make).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::RunBeside), a11y::Role::Button, make));
            }
            let open = model.open_service_ends(e.id);
            rows = rows.push(prop_row(p,l.text("Open uiteinden","Open ends").to_string(),open.len().to_string()));
            for (i,pt) in open.iter().enumerate() {
                rows=rows.push(prop_row(p,format!("XYZ {} (m)",i+1),format!("{:.3}, {:.3}, {:.3}",pt.x,pt.y,pt.z)));
            }
            if !open.is_empty() {
                let label = l.text("Eindkap plaatsen", "Cap open ends");
                rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::CapOpenEnds), a11y::Role::Button, label));
            }
        }
        let network = model.network(e.id);
        // the summary is of building services; a frame of members is selected the same way
        // (`select_network`) but has runs and fittings of no pipes
        if network.len() < 2 || !network.iter().any(|id| model.get(*id).and_then(Element::linear_kind).is_some_and(bim_core::LinearKind::is_service)) {
            return rows;
        }
        let count = |of: fn(&Shape) -> bool| network.iter().filter(|id| model.get(**id).is_some_and(|e| of(&e.shape))).count();
        let (runs, fittings, appliances) = (count(|s| matches!(s, Shape::Linear(_))), count(|s| matches!(s, Shape::Connection(_))), count(|s| matches!(s, Shape::Point(_))));
        let length: f64 = network.iter().filter_map(|id| model.get(*id)).filter_map(|e| if let Shape::Linear(l) = &e.shape { model.run_length(e.id).or(Some((l.end - l.start).length())) } else { None }).sum();
        rows = rows
            .push(prop_row(p, l.text("Netwerk", "Network").to_string(), format!("{runs} {} · {fittings} {} · {appliances} {}", l.text("leidingen", "runs"), l.text("hulpstukken", "fittings"), l.text("toestellen", "appliances"))))
            .push(prop_row(p, l.text("Lengte netwerk", "Network length").to_string(), crate::document::metres_text(length, 2)));
        let label = l.text("Netwerk selecteren", "Select network");
        rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::SelectNetwork), a11y::Role::Button, label))
    }
}
