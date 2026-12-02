//! Building services on their appliances: the connectors of a boiler, a radiator or a basin are
//! points a run lands on, a run drawn at another height gets its riser to the connector, and what
//! is connected is a network that is selected as one.

use crate::ext::modeller::*;
use crate::app::{prop_row, App, Message};
use crate::selection::Pickable;
use crate::theme::Palette;
use bim_core::{Connector, Element, LinearDef, Shape};
use iced::widget::{button, text, Column};
use openaec_ui::design::a11y;
use openaec_ui::Language;

use super::ModelTool;

/// How near in plan a run's end is to a connector to be on it (metres).
const ON: f64 = 1e-3;

#[easy_ext::ext(ModellerServicesExt)]
pub impl App {
    /// The service the runs of `tool` are drawn in, when the strip has one of its kind.
    fn tool_service(&self, tool: ModelTool) -> Option<bim_core::Service> {
        self.modeller.placement.of(tool).service.filter(|v| tool == ModelTool::Appliance || Some(v.role()) == tool.service())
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
        let Shape::Linear(run) = shape else { return Vec::new() };
        let open = self.open_connectors(tool);
        [run.start, run.end]
            .into_iter()
            .filter_map(|end| {
                let c = open.iter().find(|c| (c.at - end).truncate().length() < ON)?;
                ((c.at.z - end.z).abs() > 1e-6).then(|| Shape::Linear(LinearDef { start: end, end: c.at, profile: run.profile.clone(), roll: 0.0, role: run.role }))
            })
            .collect()
    }

    /// Selects the network of the selected element: every run, fitting and appliance connected
    /// to it.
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
                None if c.role == bim_core::LinearRole::Duct => l.text("Kanaal", "Duct"),
                None => l.text("Leiding", "Pipe"),
            };
            let state = match run.and_then(|id| model.get(id)) {
                Some(run) => run.name.clone(),
                None => l.text("open", "open").to_string(),
            };
            rows = rows.push(prop_row(p, format!("{} {}", l.text("Aansluiting", "Connector"), what.to_lowercase()), state));
        }
        let network = model.network(e.id);
        if network.len() < 2 {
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
