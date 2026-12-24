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

/// How near in plan a run's end is to a connector to be on it (metres).
const ON: f64 = 1e-3;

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

    /// The fitting connection `c` is made with by the type of its runs: a bend of the radius
    /// that type has, or the sharpest the kernel makes where the type has a sharper one. None
    /// when its runs are of no type of the library, or the fitting is that already.
    fn fitting_of_type(&self, c: &bim_core::ConnectionDef) -> Option<bim_core::ConnectionKind> {
        let bim_core::ConnectionKind::Bend(bend) = c.kind else { return None };
        // (a bend has the profile of its first run, so that one's type goes first)
        let fittings = c.members().find_map(|id| self.library.service_type(self.modeller.model.get(id)?.service_type.as_deref()?))?.fittings;
        let radius = fittings.radius.max(0.5);
        (radius != bend.radius).then_some(bim_core::ConnectionKind::Bend(bim_core::join::Bend { radius, ..bend }))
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
        let reached = self.modeller.model.network(e.id);
        let mut changed: Vec<Element> = Vec::new();
        for id in reached.iter().copied().chain((!reached.contains(&e.id)).then_some(e.id)) {
            let Some(other) = self.modeller.model.get(id).filter(|o| o.service == e.service && !matches!(o.shape, Shape::Point(_))) else { continue };
            let mut other = other.clone();
            other.service = service;
            changed.push(other);
        }
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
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

    /// The risers a run just drawn needs to the connectors its ends are over or under: a
    /// vertical run of its profile from each such end to the connector. Taken before the run is
    /// added, so the connectors are still open.
    fn risers_to_connectors(&self, tool: ModelTool, shape: &Shape) -> Vec<Shape> {
        let (Shape::Linear(run), Some(kind)) = (shape, tool.linear_kind().filter(|k| k.has_risers())) else { return Vec::new() };
        let open = self.open_connectors(tool);
        [run.start, run.end]
            .into_iter()
            .filter_map(|end| {
                let c = open.iter().find(|c| (c.at - end).truncate().length() < ON)?;
                ((c.at.z - end.z).abs() > 1e-6).then(|| vertical_run(kind, end, c.at, run.profile.clone(), 0.0))
            })
            .collect()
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
        if let (true, Shape::Linear(run)) = (e.linear_kind().is_some_and(bim_core::LinearKind::is_service), e.shape_in_project(&model.grid)) {
            let label = l.text("Systeem", "System");
            let options = crate::placement::served(Some(run.role), l);
            let picked = options.iter().find(|o| o.0 == e.service).copied();
            rows = rows.push(
                iced::widget::row![
                    text(label).size(12).color(p.text_secondary).width(iced::Length::FillPortion(2)),
                    iced::widget::pick_list(options, picked, |o: crate::placement::Served| Message::NetworkService(o.0)).text_size(12).padding([2, 6]).width(iced::Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(iced::Center),
            );
            if let Some((_, end)) = crate::element_props::inverts(&run) {
                rows = rows.push(prop_row(p, l.text("Binnenonderkant eind (m)", "Invert at end (m)").to_string(), format!("{end:.3}")));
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
        let length: f64 = network.iter().filter_map(|id| model.get(*id)).filter_map(|e| if let Shape::Linear(l) = &e.shape { Some((l.end - l.start).length()) } else { None }).sum();
        rows = rows
            .push(prop_row(p, l.text("Netwerk", "Network").to_string(), format!("{runs} {} · {fittings} {} · {appliances} {}", l.text("leidingen", "runs"), l.text("hulpstukken", "fittings"), l.text("toestellen", "appliances"))))
            .push(prop_row(p, l.text("Lengte netwerk", "Network length").to_string(), format!("{length:.2} m")));
        let label = l.text("Netwerk selecteren", "Select network");
        rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::SelectNetwork), a11y::Role::Button, label))
    }
}
