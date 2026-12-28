//! The pressure lost in the ducts and the pipes, in the properties pane: what a fitting and an
//! appliance lose is typed there, for one or for all of them selected, and of every element on the
//! way the way that loses most through it is told (see [`bim_core::flow::loss`]). What is found is
//! said among the properties too, so a schedule lists it, and the runs show it in colours.

use crate::app::kinds::modeller::element_props::ElementField;
use crate::app::kinds::modeller::pressure::{RunColour, RunColours};
use crate::app::{joined, prop_row, App, Message};
use crate::ext::modeller::*;
use crate::theme::Palette;
use crate::document::own_schedule::{Only, OwnColumn, OwnSchedule, Test};
use bim_core::flow::check::Fault;
use bim_core::flow::loss::{valve_coefficient, FittingData, Route, Routes};
use bim_core::{ConnectionKind, Element, ElementId, LinearKind, PointRole, Shape};
use bim_library::object::ObjectType;
use iced::widget::{column, row, text, Column, Space};
use iced::{Element as Widget, Length, Task};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;
use std::collections::{BTreeMap, HashMap};

/// What is typed of a fitting or an appliance, in the order it is shown.
const FIELDS: [ElementField; 3] = [ElementField::LossFactor, ElementField::PressureLoss, ElementField::Article];

/// Whether `field` is one of those.
pub(crate) fn is_field(field: ElementField) -> bool {
    FIELDS.contains(&field)
}

fn label(field: ElementField, l: Language) -> &'static str {
    match field {
        ElementField::LossFactor => l.text("Weerstandsgetal ζ", "Loss factor ζ"),
        ElementField::PressureLoss => l.text("Drukverlies (Pa)", "Pressure loss (Pa)"),
        _ => l.text("Artikelnummer", "Article number"),
    }
}

/// Whether `field` is said of `e`: a loss factor of a fitting, a pressure of an appliance air or
/// water goes through, a number to order by of both.
fn has(e: &Element, field: ElementField) -> bool {
    match &e.shape {
        Shape::Connection(c) if c.kind.is_fitting() => match field {
            ElementField::LossFactor => !matches!(c.kind, ConnectionKind::Cap(_)),
            field => field == ElementField::Article,
        },
        Shape::Point(p) if p.opening.is_none() && !p.role.is_object() && e.cast_in.is_none() && e.void.is_none() => match field {
            ElementField::PressureLoss => e.connectors().iter().any(|c| matches!(LinearKind::of_service(c.role), Some(LinearKind::Duct | LinearKind::Pipe))),
            field => field == ElementField::Article,
        },
        _ => false,
    }
}

/// What `field` says of `e`; nothing where it is not said.
fn said(e: &Element, field: ElementField) -> String {
    let Some(f) = &e.fitting else { return String::new() };
    match field {
        ElementField::LossFactor => f.factor.map_or(String::new(), |v| v.to_string()),
        ElementField::PressureLoss => f.pressure.map_or(String::new(), |v| v.to_string()),
        _ => f.article.clone(),
    }
}

/// The property that says what is to be looked at of an element of the services.
const TO_CHECK: &str = "To check";

/// What a fault is called.
fn fault_name(fault: Fault, l: Language) -> String {
    let word = match fault {
        Fault::Open(1) => l.text("open uiteinde", "open end"),
        Fault::Open(_) => l.text("open uiteinden", "open ends"),
        Fault::Loose => l.text("nergens op aangesloten", "not connected"),
        Fault::Unfed => l.text("wordt nergens door gevoed", "nothing feeds it"),
        Fault::NoCircuit => l.text("staat op geen groep", "on no circuit"),
        Fault::Overloaded(_) => l.text("overbelaste groep", "overloaded circuit"),
        Fault::Full(_) => l.text("te veel kabels", "too many cables"),
    };
    match fault {
        Fault::Open(ends) => format!("{ends} {word}"),
        Fault::Overloaded(number) => format!("{word} {number}"),
        Fault::Full(part) => format!("{word}: {:.0}%", part * 100.0),
        _ => word.to_string(),
    }
}

/// `value` with two decimals at most.
fn figure(value: f64) -> String {
    ((value * 100.0).round() / 100.0).to_string()
}

#[easy_ext::ext(PressureExt)]
pub impl App {
    /// Of a run the roughness of its inside, as its type in the library has it (metres). None of
    /// one with a lining: what flows then goes along that, and how rough it is is not known. None
    /// of a hose either: its type tells of its stiff pipes.
    fn roughness_of(&self, e: &Element) -> Option<f64> {
        if e.lined().is_some() || e.laid_as() == bim_core::Laid::Flexible {
            return None;
        }
        self.library.service_type(e.service_type.as_deref()?)?.roughness()
    }

    /// The type of the library fitting `e` is of: what is not said of the fitting itself, its type
    /// may say.
    fn type_of_fitting(&self, e: &Element) -> Option<&bim_library::connection::ConnectionType> {
        joined::type_of_fitting(&self.library, &self.modeller.model, e)
    }

    /// Works out again what follows from what the runs carry: what is lost on every way, what is
    /// said of it among the properties, and the colours.
    fn follow_flows(&mut self) {
        self.modeller.routes = match self.modeller.flows.is_empty() {
            true => Vec::new(),
            false => self.modeller.model.pressure_routes(|e| self.roughness_of(e), |e| self.type_of_fitting(e)?.loss_factor),
        };
        self.modeller.kept.told = self.told_of_flows();
        self.colour_the_runs();
    }

    /// What is worked out of the runs, the fittings and the terminals, by the names it has among
    /// their properties.
    fn told_of_flows(&self) -> HashMap<ElementId, Vec<(&'static str, String)>> {
        let mut told: HashMap<ElementId, Vec<(&'static str, String)>> = HashMap::new();
        for (id, flow) in &self.modeller.flows {
            let of = told.entry(*id).or_default();
            of.push(("Flow", format!("{} m³/h", figure(flow.hourly))));
            of.extend(flow.speed.map(|speed| ("Speed", format!("{speed:.2} m/s"))));
            of.extend(self.modeller.model.get(*id).and_then(|e| self.friction_in(e)).map(|friction| ("Friction", format!("{friction:.2} Pa/m"))));
        }
        for all in &self.modeller.routes {
            for (id, (factor, pascals)) in &all.fitted {
                told.entry(*id).or_default().extend([("Loss factor", format!("{factor:.2}")), ("Pressure loss", format!("{pascals:.1} Pa"))]);
            }
            for way in &all.routes {
                let of = told.entry(way.terminal).or_default();
                of.push(("Route loss", format!("{:.1} Pa", way.total())));
                of.push(("To throttle", format!("{:.1} Pa", all.surplus(way))));
                of.extend(kv(all, way).map(|kv| ("Kv", format!("{kv:.2}"))));
                let unknown = all.unknown_on(way);
                if unknown > 0 {
                    of.push(("Without figures", unknown.to_string()));
                }
            }
        }
        for e in self.modeller.model.iter() {
            let pieces = self.pieces_told(e);
            if !pieces.is_empty() {
                told.entry(e.id).or_default().extend(pieces);
            }
        }
        let l = crate::app::generated_language();
        let faults = self.modeller.model.service_faults().into_iter().map(|(id, fault)| (id, fault_name(fault, l)));
        for (id, name) in faults.chain(self.beyond_types(l)) {
            let of = told.entry(id).or_default();
            match of.iter_mut().find(|(key, _)| *key == TO_CHECK) {
                Some((_, said)) => *said = format!("{said}, {name}"),
                None => of.push((TO_CHECK, name)),
            }
        }
        told
    }

    /// What is asked of every terminal and of every unit: how much goes through it (cubic metres an
    /// hour), and of a unit how much pressure the way that loses most takes (pascals; what is not
    /// known on it comes on top). Of one that feeds more than one network the most of them.
    fn asked_of_types(&self) -> BTreeMap<ElementId, (f64, f64)> {
        let mut asked: BTreeMap<ElementId, (f64, f64)> = BTreeMap::new();
        for e in self.modeller.model.iter().filter(|e| matches!(&e.shape, Shape::Point(p) if p.role.takes_flow())) {
            asked.extend(e.flow.filter(|hourly| *hourly > 0.0).map(|hourly| (e.id, (hourly, 0.0))));
        }
        for all in &self.modeller.routes {
            let Some(unit) = all.source else { continue };
            let of = asked.entry(unit).or_default();
            of.0 = of.0.max(all.routes.iter().map(|way| way.hourly).sum());
            of.1 = of.1.max(all.critical().map_or(0.0, Route::total));
        }
        asked
    }

    /// The terminals and the units that are asked more than their type of the library can carry:
    /// more air or water than may go through it, or more pressure than it gives.
    fn beyond_types(&self, l: Language) -> Vec<(ElementId, String)> {
        let mut found = Vec::new();
        for (id, (hourly, pascals)) in self.asked_of_types() {
            let Some(of) = self.modeller.model.get(id).and_then(|e| self.library.object_type(e.object_type.as_deref()?)) else { continue };
            if let Some(most) = of.most_flow.filter(|most| hourly > most + 1e-6) {
                found.push((id, format!("{}: {hourly:.0} > {} m³/h", l.text("te groot debiet", "too much flow"), figure(most))));
            }
            if let Some(most) = of.most_pressure.filter(|most| pascals > most + 1e-6) {
                found.push((id, format!("{}: {pascals:.0} > {} Pa", l.text("te weinig druk", "too little pressure"), figure(most))));
            }
        }
        found
    }

    /// The type of the library for what is placed as `role` that can carry the least of those that
    /// can carry `hourly` and give `pascals`. One that does not say what it can carry is left out.
    fn least_type(&self, role: PointRole, (hourly, pascals): (f64, f64)) -> Option<String> {
        let fits = |t: &&ObjectType| t.most_flow.is_some_and(|most| most >= hourly - 1e-6) && (pascals <= 0.0 || t.most_pressure.is_some_and(|most| most >= pascals - 1e-6));
        let most = |t: &ObjectType| (t.most_flow.unwrap_or(0.0), t.most_pressure.unwrap_or(0.0));
        let types = self.library.object_types.iter().filter(|t| crate::placement::takes_object(role, t));
        types.filter(fits).min_by(|a, b| most(a).partial_cmp(&most(b)).unwrap_or(std::cmp::Ordering::Equal)).map(|t| t.id.clone())
    }

    /// Whether a type can be chosen for `e` by what is asked of it: a type for it says what it can
    /// carry.
    fn has_types_by_flow(&self, e: &Element) -> bool {
        let Shape::Point(p) = &e.shape else { return false };
        self.asked_of_types().contains_key(&e.id) && self.library.object_types.iter().any(|t| t.most_flow.is_some() && crate::placement::takes_object(p.role, t))
    }

    /// Gives every terminal and unit selected the smallest type that can carry what is asked of it,
    /// as one step; one for which there is none stays as it is, and that is said.
    fn type_by_flow(&mut self) {
        let asked = self.asked_of_types();
        let chosen = |app: &App, e: &Element| match &e.shape {
            Shape::Point(p) => asked.get(&e.id).map(|of| app.least_type(p.role, *of)),
            _ => None,
        };
        let without = self.selected_modelled().iter().filter_map(|id| self.modeller.model.get(*id)).filter(|e| chosen(self, e) == Some(None)).count();
        self.retype_each(|app, s| chosen(app, s.element()?).flatten());
        if without > 0 {
            let l = crate::app::widgets::standalone_language();
            self.status = crate::app::Status::Loaded(format!("{}: {without}", l.text("Geen type in de bibliotheek kan dit aan", "No type of the library can carry this")));
        }
    }

    /// The elements selected `field` is said of, where nothing else is selected.
    fn selected_with(&self, field: ElementField) -> Vec<ElementId> {
        let ids = self.selected_modelled();
        if ids.iter().all(|id| self.modeller.model.get(*id).is_some_and(|e| has(e, field))) { ids } else { Vec::new() }
    }

    /// The fields of what is said of the fittings or the appliances selected; one they do not
    /// share stays open. It is given to all of them on Enter, as one step to take back.
    fn fitting_fields(&self, p: Palette, l: Language) -> Vec<Widget<'static, Message>> {
        let row = |field: ElementField| {
            let ids = self.selected_with(field);
            let first = *ids.first()?;
            let of = |id: &ElementId| self.modeller.model.get(*id).map_or(String::new(), |e| said(e, field));
            let typed = self.modeller.typing.as_ref().filter(|(id, f, _)| *id == first && *f == field).map(|(_, _, typed)| typed.clone());
            let shown = typed.unwrap_or_else(|| Some(of(&first)).filter(|own| ids.iter().all(|id| of(id) == *own)).unwrap_or_default());
            Some(crate::element_props::field_row(p, label(field, l), shown, field))
        };
        let mut rows: Vec<Widget<'static, Message>> = FIELDS.into_iter().filter_map(row).collect();
        // what the type of the one selected says, which counts where its own field is empty
        let of = match self.selected_modelled()[..] {
            [id] => self.modeller.model.get(id).and_then(|e| self.type_of_fitting(e)),
            _ => None,
        };
        if let Some(of) = of {
            let said = [of.loss_factor.map(|v| format!("ζ {v}")), of.article.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            if !said.is_empty() {
                rows.push(prop_row(p, l.text("Volgens het type", "By its type").to_string(), said));
            }
        }
        rows
    }

    /// Gives the elements selected what was typed in `field`; nothing typed takes it away.
    fn give_fitting(&mut self, field: ElementField, typed: &str) {
        let typed = typed.trim();
        let value = crate::element_props::number(typed).filter(|v| v.is_finite() && (0.0..=1e7).contains(v));
        if field != ElementField::Article && value.is_none() && !typed.is_empty() {
            return;
        }
        let ids = self.selected_with(field);
        let changed: Vec<Element> = ids
            .iter()
            .filter_map(|id| self.modeller.model.get(*id))
            .filter_map(|e| {
                let mut of = e.fitting.as_deref().cloned().unwrap_or_default();
                match field {
                    ElementField::LossFactor => of.factor = value,
                    ElementField::PressureLoss => of.pressure = value,
                    _ => of.article = typed.to_string(),
                }
                let fitting = Some(Box::new(of)).filter(|of| **of != FittingData::default());
                (fitting != e.fitting).then(|| Element { fitting, ..e.clone() })
            })
            .collect();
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

    /// The way to a terminal; through another element the one that loses most.
    fn route_through(&self, id: ElementId) -> Option<(&Routes, &Route)> {
        let ways = || self.modeller.routes.iter().flat_map(|all| all.routes.iter().map(move |way| (all, way)));
        ways().find(|(_, way)| way.terminal == id).or_else(|| ways().filter(|(_, way)| way.through.contains(&id)).max_by(|a, b| a.1.total().total_cmp(&b.1.total())))
    }

    /// Selects everything on the way through the element selected, or on the critical way of all
    /// there are when none is on one.
    fn select_route(&mut self) {
        let on = self.selected_modelled().first().and_then(|id| self.route_through(*id));
        let critical = || self.modeller.routes.iter().filter_map(|all| Some((all, all.critical()?))).max_by(|a, b| a.1.total().total_cmp(&b.1.total()));
        let Some(ids) = on.or_else(critical).map(|(_, way)| way.through.clone()) else { return };
        self.select_modelled_all(&ids);
    }

    /// Makes the schedule of what is lost on the way to every terminal, with what is to be
    /// throttled there, or (`runs`) of what flows through every run and what that loses.
    fn pressure_schedule(&mut self, runs: bool) -> Task<Message> {
        let Some(level) = self.document.levels().first().map(|l| l.path.clone()) else { return Task::none() };
        let l = crate::app::generated_language();
        let column = |heading: &str, says: &str| OwnColumn { heading: heading.to_string(), says: says.to_string() };
        let mut columns = vec![column(l.text("Naam", "Name"), "Name"), column(l.text("Volumestroom", "Flow"), "Flow")];
        if runs {
            columns.extend([
                column(l.text("Profiel", "Profile"), "Profile"),
                column(l.text("Snelheid", "Speed"), "Speed"),
                column(l.text("Wrijving", "Friction"), "Friction"),
            ]);
        } else {
            columns.extend([
                column(l.text("Verlies route", "Route loss"), "Route loss"),
                column(l.text("Af te regelen", "To throttle"), "To throttle"),
                column("Kv", "Kv"),
                column(l.text("Zonder gegevens", "Without figures"), "Without figures"),
            ]);
        }
        let says = if runs { "Speed" } else { "Route loss" };
        let own = OwnSchedule { columns, only: vec![Only { says: says.into(), test: Test::Over, than: "0".into() }], ..Default::default() };
        let word = if runs { l.text("Kanalen en leidingen", "Ducts and pipes") } else { l.text("Drukverlies per route", "Pressure loss per route") };
        self.add_own_schedule(&level, &own, word)
    }

    /// Makes the schedule of what is not right yet in the building services; it goes along with
    /// what is drawn. Where nothing is wrong it says so, and there is no schedule.
    fn check_services(&mut self) -> Task<Message> {
        let l = crate::app::generated_language();
        if !self.modeller.kept.told.values().flatten().any(|(key, _)| *key == TO_CHECK) {
            self.status = crate::app::Status::Loaded(l.text("Niets gevonden in de installaties", "Nothing found in the services").to_string());
            return Task::none();
        }
        let Some(level) = self.document.levels().first().map(|l| l.path.clone()) else { return Task::none() };
        let columns = vec![
            OwnColumn { heading: l.text("Naam", "Name").into(), says: "Name".into() },
            OwnColumn { heading: l.text("Te controleren", "To check").into(), says: TO_CHECK.into() },
        ];
        let own = OwnSchedule { columns, only: vec![Only { says: TO_CHECK.into(), test: Test::IsNot, than: String::new() }], ..Default::default() };
        self.add_own_schedule(&level, &own, l.text("Controle van de installaties", "Check of the services"))
    }

    /// The rows with what is lost in `e` and on the way through it.
    fn route_rows<'a>(&self, e: &Element, mut rows: Column<'a, Message>, p: Palette, l: Language) -> Column<'a, Message> {
        if let Some((factor, pascals)) = self.modeller.routes.iter().find_map(|all| all.fitted.get(&e.id)) {
            rows = rows.push(prop_row(p, l.text("Gerekend met", "Counted with").to_string(), format!("ζ {factor:.2} · {pascals:.1} Pa")));
        }
        let Some((all, way)) = self.route_through(e.id) else { return rows };
        let name = |id: ElementId| self.modeller.model.get(id).map_or_else(String::new, |e| e.name.clone());
        let unknown = all.unknown_on(way);
        let from = all.source.map_or_else(|| l.text("open eind", "open end").to_string(), name);
        rows = rows
            .push(prop_row(p, l.text("Route", "Route").to_string(), format!("{from} → {}", name(way.terminal))))
            .push(prop_row(p, l.text("Verlies route", "Route loss").to_string(), format!("{}{:.1} Pa", if unknown > 0 { "≥ " } else { "" }, way.total())))
            .push(prop_row(p, l.text("Wrijving", "Friction").to_string(), format!("{:.1} Pa", way.friction)))
            .push(prop_row(p, l.text("Hulpstukken", "Fittings").to_string(), format!("{:.1} Pa", way.fittings)))
            .push(prop_row(p, l.text("Toestellen", "Equipment").to_string(), format!("{:.1} Pa", way.parts)));
        if unknown > 0 {
            rows = rows.push(prop_row(p, l.text("Zonder gegevens", "Without figures").to_string(), unknown.to_string()));
        }
        let surplus = all.surplus(way);
        let balance = if surplus < 0.05 {
            l.text("maatgevend", "critical").to_string()
        } else {
            let kv = kv(all, way).map_or(String::new(), |kv| format!(" · Kv {kv:.2}"));
            // (what is not known yet on either way may turn it round)
            let open = unknown > 0 || all.critical().is_some_and(|most| all.unknown_on(most) > 0);
            format!("{surplus:.1} Pa{kv}{}", if open { l.text(" (voorlopig)", " (provisional)") } else { "" })
        };
        rows.push(prop_row(p, l.text("Af te regelen", "To throttle").to_string(), balance))
            .push(w::button(p.look, l.text("Route selecteren", "Select route"), w::ButtonKind::Secondary, w::Density::Compact, None, Some(Message::SelectRoute)))
            .push(w::note(p.look, l.text("Raming met algemene formules. Gegevens van de fabrikant gaan voor.", "An estimate by general formulas. What the maker says goes first.")))
    }

    /// Colours the runs by `by`, or by their services again.
    fn colour_runs(&mut self, by: Option<RunColour>) {
        self.modeller.run_colours.by = by;
        self.colour_the_runs();
        self.update_units();
    }

    /// Finds the colours again: from the least to the most there is, the ducts and the pipes apart.
    /// A fitting has the colour of the run of which it is most.
    fn colour_the_runs(&mut self) {
        let Some(by) = self.modeller.run_colours.by else {
            self.modeller.run_colours = RunColours::default();
            return;
        };
        let model = &self.modeller.model;
        let mut values: HashMap<ElementId, (LinearKind, f64)> = HashMap::new();
        for (id, flow) in &self.modeller.flows {
            let Some((e, kind)) = model.get(*id).and_then(|e| Some((e, e.linear_kind()?))) else { continue };
            let value = match by {
                RunColour::Flow => Some(flow.hourly),
                RunColour::Speed => flow.speed,
                RunColour::Friction => self.friction_in(e),
            };
            values.extend(value.map(|v| (*id, (kind, v))));
        }
        let mut ranges: Vec<(LinearKind, f64, f64)> = Vec::new();
        for kind in [LinearKind::Duct, LinearKind::Pipe] {
            let of = || values.values().filter(|(k, _)| *k == kind).map(|(_, v)| *v);
            if let (Some(low), Some(high)) = (of().reduce(f64::min), of().reduce(f64::max)) {
                ranges.push((kind, low, high));
            }
        }
        for e in model.iter() {
            let Shape::Connection(c) = &e.shape else { continue };
            if c.kind.is_fitting() {
                let most = c.members().filter_map(|id| values.get(&id).copied()).max_by(|a, b| a.1.total_cmp(&b.1));
                values.extend(most.map(|most| (e.id, most)));
            }
        }
        let colour = |(kind, value): (LinearKind, f64)| {
            let (_, low, high) = *ranges.iter().find(|(k, ..)| *k == kind)?;
            let part = if high - low > 1e-9 { (value - low) / (high - low) } else { 0.0 };
            Some(suite_app::cloud_color::ramp(part as f32))
        };
        let of = values.iter().filter_map(|(id, value)| Some((*id, colour(*value)?))).collect();
        self.modeller.run_colours = RunColours { by: Some(by), of, ranges };
    }

    /// What the colours of the runs stand for; none while they have those of their services.
    fn run_colour_rows(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let RunColours { by, ranges, .. } = &self.modeller.run_colours;
        let by = (*by)?;
        let mut rows = column![w::secondary(p.look, by.label(l))].spacing(5);
        if ranges.is_empty() {
            rows = rows.push(w::note(p.look, l.text("Nog geen volumestroom. Geef de eindtoestellen er een.", "No flow yet. Give the terminals one.")));
        }
        for (kind, low, high) in ranges {
            let what = if *kind == LinearKind::Duct { l.text("Kanalen", "Ducts") } else { l.text("Leidingen", "Pipes") };
            let value = |v: f64| text(format!("{} {}", figure(v), by.unit())).size(p.look.text.label).color(p.text_secondary);
            rows = rows.push(w::body(p.look, what)).push(suite_app::app::common::fields::ramp_bar()).push(row![value(*low), Space::new().width(Length::Fill), value(*high)]);
        }
        let own = l.text("Eigen kleuren", "Own colours");
        Some(rows.push(w::button(p.look, own, w::ButtonKind::Secondary, w::Density::Compact, None, Some(Message::ColourRuns(None)))).into())
    }
}

/// The flow coefficient of the valve that throttles `way` to balance it: where water flows.
fn kv(all: &Routes, way: &Route) -> Option<f64> {
    valve_coefficient(way.hourly, all.surplus(way), all.fluid).filter(|_| all.fluid.density > 100.0 && all.surplus(way) >= 0.05)
}
