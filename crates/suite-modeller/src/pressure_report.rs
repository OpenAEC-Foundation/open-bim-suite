//! The report of the pressure lost in the ducts and the pipes, as a PDF in the style of the
//! office: for each network what it is worked out with, the way that loses most place by place,
//! and what is lost on the way to every terminal with what is to be throttled there. What no
//! figure is known of is named, and nothing is filled in for it.

use crate::app::{App, Message};
use bim_core::flow::loss::{Routes, Step};
use bim_core::{Element, Shape};
use iced::Task;
use openaec_ui::Language;
use serde_json::{json, Value};
use crate::export::report::{report_pdf, Block, Cover, House, Mark, Row};

/// A figure with `decimals`, as `l` writes it.
fn figure(value: f64, decimals: usize, l: Language) -> String {
    let text = format!("{value:.decimals$}");
    if l.decimal_comma() { text.replace('.', ",") } else { text }
}

fn plain(cells: Vec<String>) -> Row {
    Row { cells, mark: None }
}

fn table(columns: &[(&str, f64)], rows: Vec<Row>) -> Block {
    Block::Table { widths: columns.iter().map(|c| c.1).collect(), headings: columns.iter().map(|c| c.0.to_string()).collect(), rows }
}

#[easy_ext::ext(PressureReportExt)]
pub impl App {
    /// The row of one place on a way: what it is, its size, what flows there and what it loses.
    fn step_row(&self, all: &Routes, step: &Step, l: Language) -> Row {
        let e = self.modeller.model.get(step.id);
        let is_run = e.is_some_and(|e: &Element| matches!(e.shape, Shape::Linear(_)));
        let corner = is_run && step.length <= 0.0;
        let name = match e {
            _ if corner => l.text("Hoek zonder hulpstuk", "Corner without a fitting").to_string(),
            Some(e) => e.name.clone(),
            None => String::new(),
        };
        let run = e.filter(|_| is_run && !corner);
        let size = run.and_then(|e| match &e.shape {
            Shape::Linear(line) => Some(line.profile.name()),
            _ => None,
        });
        let speed = run.and_then(|e| self.modeller.flows.get(&e.id)?.speed);
        let unknown = all.unknown.contains(&step.id) && !corner;
        Row {
            cells: vec![
                name,
                size.unwrap_or_default(),
                if step.length > 0.0 { figure(step.length, 2, l) } else { String::new() },
                speed.map_or(String::new(), |v| figure(v, 2, l)),
                all.fitted.get(&step.id).map_or(String::new(), |(factor, _)| figure(*factor, 2, l)),
                if unknown { l.text("niet bekend", "not known").to_string() } else { figure(step.lost, 1, l) },
            ],
            mark: unknown.then_some(Mark::Warning),
        }
    }

    /// What the report says of one network.
    fn network_blocks(&self, all: &Routes, l: Language) -> Vec<Block> {
        let Some(most) = all.critical() else { return Vec::new() };
        let name = |id: bim_core::ElementId| self.modeller.model.get(id).map_or_else(String::new, |e| e.name.clone());
        let services: Vec<&str> = all.services.iter().map(|s| crate::placement::service_label(*s, l)).collect();
        let from = all.source.map_or_else(|| l.text("open eind", "open end").to_string(), name);
        let unknown = all.unknown_on(most);
        let hourly: f64 = all.routes.iter().map(|way| way.hourly).sum();
        let at_least = if unknown > 0 { l.text("ten minste ", "at least ") } else { "" };
        let mut blocks = vec![
            Block::Heading(format!("{} - {from}", services.join(", "))),
            table(
                &[(l.text("Uitgangspunt", "Basis"), 3.0), (l.text("Waarde", "Value"), 2.0)],
                vec![
                    plain(vec![l.text("Volumestroom van alle eindpunten samen", "Flow of all terminals together").into(), format!("{} m³/h", figure(hourly, 0, l))]),
                    plain(vec![l.text("Dichtheid", "Density").into(), format!("{} kg/m³", figure(all.fluid.density, 1, l))]),
                    plain(vec![l.text("Kinematische viscositeit", "Kinematic viscosity").into(), format!("{} mm²/s", figure(all.fluid.viscosity * 1e6, 3, l))]),
                    plain(vec![l.text("Drukverlies van de maatgevende route", "Pressure loss of the critical route").into(), format!("{at_least}{} Pa", figure(most.total(), 1, l))]),
                ],
            ),
            Block::Subheading(format!("{}: {}", l.text("Maatgevende route naar", "Critical route to"), name(most.terminal))),
        ];
        let columns = [
            (l.text("Onderdeel", "Part"), 3.4),
            (l.text("Maat", "Size"), 2.4),
            (l.text("Lengte (m)", "Length (m)"), 1.2),
            (l.text("Snelheid (m/s)", "Speed (m/s)"), 1.3),
            (l.text("Weerstandsgetal", "Loss factor"), 1.5),
            (l.text("Verlies (Pa)", "Loss (Pa)"), 1.3),
        ];
        let mut rows: Vec<Row> = most.steps.iter().map(|step| self.step_row(all, step, l)).collect();
        rows.push(plain(vec![l.text("Samen", "Together").into(), String::new(), figure(most.length, 2, l), String::new(), String::new(), figure(most.total(), 1, l)]));
        blocks.push(table(&columns, rows));
        blocks.push(Block::Subheading(l.text("Alle routes", "All routes").into()));
        let columns = [
            (l.text("Eindpunt", "Terminal"), 3.0),
            (l.text("Volumestroom (m³/h)", "Flow (m³/h)"), 1.6),
            (l.text("Lengte (m)", "Length (m)"), 1.2),
            (l.text("Wrijving (Pa)", "Friction (Pa)"), 1.3),
            (l.text("Hulpstukken (Pa)", "Fittings (Pa)"), 1.5),
            (l.text("Toestellen (Pa)", "Equipment (Pa)"), 1.5),
            (l.text("Samen (Pa)", "Together (Pa)"), 1.3),
            (l.text("Af te regelen (Pa)", "To throttle (Pa)"), 1.4),
        ];
        let rows = all.routes.iter().map(|way| Row {
            cells: vec![name(way.terminal), figure(way.hourly, 0, l), figure(way.length, 2, l), figure(way.friction, 1, l), figure(way.fittings, 1, l), figure(way.parts, 1, l), figure(way.total(), 1, l), figure(all.surplus(way), 1, l)],
            mark: (all.unknown_on(way) > 0).then_some(Mark::Warning),
        });
        blocks.push(table(&columns, rows.collect()));
        if !all.unknown.is_empty() {
            let names: Vec<String> = all.unknown.iter().map(|id| name(*id)).collect();
            blocks.push(Block::Text(format!("{}: {}.", l.text("Zonder gegevens, en daarom niet meegeteld", "Without figures, and so not counted"), names.join(", "))));
        }
        blocks
    }

    /// The report of the pressure loss as a PDF; none while nothing flows.
    fn pressure_report(&self, l: Language) -> Option<Vec<u8>> {
        if self.modeller.routes.is_empty() {
            return None;
        }
        let title = l.text("Drukverlies", "Pressure loss").to_string();
        let project = self.model.as_ref().and_then(|m| Some(m.path.file_stem()?.to_string_lossy().into_owned())).unwrap_or_default();
        let date = crate::export::ifcx::timestamp();
        let date = date.get(..10).unwrap_or(&date).to_string();
        let terminals: usize = self.modeller.routes.iter().map(|all| all.routes.len()).sum();
        let facts = vec![
            (l.text("Netten", "Networks").to_string(), self.modeller.routes.len().to_string()),
            (l.text("Eindpunten", "Terminals").to_string(), terminals.to_string()),
            (l.text("Datum", "Date").to_string(), date.clone()),
        ];
        let mut blocks: Vec<Block> = self.modeller.routes.iter().flat_map(|all| self.network_blocks(all, l)).collect();
        blocks.push(Block::Heading(l.text("Hoe dit is berekend", "How this is worked out").into()));
        blocks.push(Block::Text(l.text(
            "De wrijving volgt uit de formules van Darcy-Weisbach en Colebrook, met de ruwheid van het type uit de bibliotheek. Een hulpstuk verliest zijn weerstandsgetal maal de snelheidsdruk. Staat er geen getal bij het hulpstuk of zijn type, dan is het geraamd met algemene formules. Gegevens van de fabrikant gaan voor.",
            "The friction follows from the formulas of Darcy-Weisbach and Colebrook, with the roughness of the type in the library. A fitting loses its loss factor times the velocity pressure. Where neither the fitting nor its type has a factor, it is estimated by general formulas. What the maker says goes first.",
        ).into()));
        let cover = Cover { title: title.clone(), subtitle: project, facts, picture: None };
        Some(report_pdf(&House::default().in_style(&self.house), &cover, &title, &date, &blocks))
    }

    /// The command `mep.report`: what is lost in each network, and the report as a PDF where
    /// `path` says.
    fn pressure_command(&self, args: &Value) -> Result<Value, String> {
        if self.modeller.routes.is_empty() {
            return Err("nothing flows: give the terminals or the equipment of a network a flow first".into());
        }
        let networks: Vec<Value> = self.modeller.routes.iter().filter_map(|all| {
            let most = all.critical()?;
            Some(json!({
                "terminals": all.routes.len(),
                "critical": most.terminal.0,
                "length": most.length,
                "loss": most.total(),
                "without_figures": all.unknown_on(most),
            }))
        }).collect();
        let mut answer = json!({ "networks": networks });
        let Some(path) = args.get("path").and_then(Value::as_str).filter(|p| !p.trim().is_empty()) else { return Ok(answer) };
        if cfg!(target_arch = "wasm32") {
            return Err("a browser has no files to write to: use the Pressure loss report button".into());
        }
        let path = std::path::Path::new(path);
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            return Err("the report is a PDF: give a path that ends in .pdf".into());
        }
        if path.exists() && args.get("overwrite").and_then(Value::as_bool) != Some(true) {
            return Err(format!("{} is there already: pass overwrite: true to write over it", path.display()));
        }
        let l = args.get("language").and_then(Value::as_str).and_then(Language::from_code).unwrap_or_else(crate::app::generated_language);
        let bytes = self.pressure_report(l).ok_or("nothing flows")?;
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        answer["saved"] = json!(path.display().to_string());
        Ok(answer)
    }

    /// Saves the report of the pressure loss where the dialog says.
    fn save_pressure_report(&self) -> Task<Message> {
        let l = crate::app::generated_language();
        let Some(bytes) = self.pressure_report(l) else { return Task::none() };
        let stem = self.model.as_ref().and_then(|m| Some(m.path.file_stem()?.to_string_lossy().into_owned()));
        let name = [Some(l.text("Drukverlies", "Pressure loss").to_string()), stem].into_iter().flatten().collect::<Vec<_>>().join(" ");
        self.save_made(format!("{name}.pdf"), bytes, ("PDF", "pdf"), "application/pdf")
    }
}
