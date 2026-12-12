use super::{App, ModelTool, PlanarForm, Settings, Shape};
use crate::app::{Message, Status};
use iced::Task;
use openaec_ui::Language;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy)]
pub enum Action {
    Place,
    Detail,
    Export,
}

fn straight(project: &Value, l: Language) -> Result<Settings, String> {
    let stair = &project["stair"];
    if project["units"] != "mm"
        || stair["type"] != "straight"
        || project["stairwell"]["instances"].as_array().is_some_and(|v| !v.is_empty())
    {
        return Err(l
            .text(
                "Kies één steektrap in mm of voeg het detailmodel toe.",
                "Choose one straight stair in mm or add the detail model.",
            )
            .into());
    }
    let mm = |key: &str| {
        stair[key]
            .as_f64()
            .filter(|v| (1.0..=100_000.).contains(v))
            .map(|v| v / 1000.)
            .ok_or_else(|| format!("{} {key}", l.text("Ongeldige maat", "Invalid dimension")))
    };
    let n = stair["risers"]
        .as_u64()
        .filter(|v| (2..=10_000).contains(v))
        .ok_or_else(|| l.text("Ongeldig aantal optreden", "Invalid riser count").to_string())?;
    let railing = match stair["railSide"].as_str() {
        Some("both") => true,
        Some("none") | None => false,
        _ => {
            return Err(l
                .text(
                    "Kies het detailmodel voor een eenzijdige leuning.",
                    "Use the detail model for a one-sided railing.",
                )
                .into())
        }
    };
    Ok(Settings {
        width: mm("width")?,
        depth: mm("going")?,
        height: Some(mm("floorHeight")?),
        sill: n as f64,
        railing,
        ..Settings::default_for(ModelTool::Stair)
    })
}

impl App {
    pub(crate) fn stair_project(&self) -> Option<Value> {
        let ids = self.selected_modelled();
        let [id] = ids.as_slice() else { return None };
        let el = self.modeller.model.get(*id)?;
        let Shape::Planar(def) = el.shape_in_project(&self.modeller.model.grid) else {
            return None;
        };
        let PlanarForm::Stair {
            shape: bim_core::StairShape::Run { path, width },
            height,
            risers,
            railing,
            ..
        } = def.form
        else {
            return None;
        };
        if path.len() != 2 || risers < 2 {
            return None;
        }
        let mm = |v: f64| (v * 1e6).round() / 1000.;
        Some(json!({"app":"Open Stair Studio","units":"mm","project":{"name":el.name},
            "stair":{"type":"straight","name":el.name,"width":mm(width),"floorHeight":mm(height),
            "going":mm(path[0].distance(path[1])/(risers-1) as f64),"risers":risers,"railSide":if railing {"both"} else {"none"}}}))
    }

    pub(in crate::app) fn stair_dialog(&self, action: Action, l: Language) -> Task<Message> {
        let export = self.stair_project();
        Task::perform(
            async move {
                let dialog = rfd::AsyncFileDialog::new()
                    .set_title("Open Stair Studio")
                    .add_filter("Stair Studio (*.oss.json)", &["json"]);
                if matches!(action, Action::Export) {
                    let Some(project) = export else { return Ok(None) };
                    let Some(file) = dialog.set_file_name("stair.oss.json").save_file().await else {
                        return Ok(None);
                    };
                    let data = serde_json::to_vec_pretty(&project).map_err(|e| e.to_string())?;
                    file.write(&data).await.map_err(|e| e.to_string())?;
                    return Ok(Some(Message::StairSaved(file.file_name())));
                }
                let Some(file) = dialog.pick_file().await else { return Ok(None) };
                let bytes = file.read().await;
                let project: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
                if !project["stair"].is_object() {
                    return Err(l.text("Geen trappenproject", "Not a stair project").to_string());
                }
                if matches!(action, Action::Place) {
                    straight(&project, l)?;
                    return Ok(Some(Message::StairReady(project, l)));
                }
                let data = detail(project, l)?;
                let name = format!("{}.ifc", file.file_name().trim_end_matches(".oss.json"));
                Ok(Some(Message::AddPicked(Some(crate::loaders::Source::Bytes {
                    name,
                    data: std::sync::Arc::new(data),
                }))))
            },
            |r: Result<Option<Message>, String>| match r {
                Ok(Some(m)) => m,
                Ok(None) => Message::Picked(None),
                Err(e) => Message::StairFailed(e),
            },
        )
    }

    pub(in crate::app) fn stair_ready(&mut self, project: &Value, l: Language) {
        match straight(project, l) {
            Ok(settings) => {
                let tool = ModelTool::Stair;
                if self.modeller.tool.is_some_and(|(t, _)| t == tool) {
                    self.set_model_tool(None);
                }
                self.modeller.placement.set_tool(tool, settings);
                self.start_model_tool(Some((tool, tool.label(l))));
                self.status = Status::Loaded(
                    l.text(
                        "Klik het voetpunt en daarna de stijgrichting.",
                        "Pick the foot and then the ascent direction.",
                    )
                    .into(),
                );
            }
            Err(e) => self.status = Status::Error(e),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn detail(project: Value, l: Language) -> Result<Vec<u8>, String> {
    use base64::Engine;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    // The converter path comes from the installation, never from the project.
    let api = std::env::var_os("OPEN_STAIR_STUDIO_API")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| Some(p.parent()?.join("stair-api.mjs")))
                .filter(|p| p.is_file())
        })
        .or_else(|| option_env!("OPEN_STAIR_STUDIO_API").map(std::path::PathBuf::from))
        .filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            l.text(
                "Stel OPEN_STAIR_STUDIO_API in op het pad naar stair-api.mjs.",
                "Set OPEN_STAIR_STUDIO_API to the path of stair-api.mjs.",
            )
            .to_string()
        })?;
    let mut cmd = Command::new("node");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg(api)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Stair Studio · Node.js · {e}"))?;
    let input = json!({"operation":"ifc","input":{"project":project}});
    let written = child.stdin.take().unwrap().write_all(input.to_string().as_bytes());
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    written.map_err(|e| e.to_string())?;
    let answer: Value = serde_json::from_slice(&out.stdout).map_err(|_| {
        format!(
            "Stair Studio · {}",
            String::from_utf8_lossy(&out.stderr).chars().take(240).collect::<String>()
        )
    })?;
    let b64 = answer["result"]["base64"]
        .as_str()
        .filter(|_| out.status.success() && answer["ok"] == true)
        .ok_or_else(|| answer["error"]["message"].as_str().unwrap_or("Stair Studio IFC").to_string())?;
    base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
fn detail(_: Value, l: Language) -> Result<Vec<u8>, String> {
    Err(l
        .text(
            "Gebruik de desktopversie voor de Stair Studio-API.",
            "Use the desktop version for the Stair Studio API.",
        )
        .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::modeller::tests::{click, modelling};

    #[test]
    fn straight_stair_round_trip_keeps_dimensions_and_appears_in_browser() {
        let mut app = modelling();
        let project =
            json!({"units":"mm","stair":{"type":"straight","width":880,"going":220,"risers":16,"floorHeight":3000,"railSide":"none"}});
        app.stair_ready(&project, Language::English);
        click(&mut app, 0., 0.);
        click(&mut app, 0., 5.);
        let id = app.modeller.model.iter().next().unwrap().id;
        assert_eq!(app.component_counts(), [("IfcStair", 1)]);
        app.select_modelled(id);
        let saved = app.stair_project().unwrap();
        let s = straight(&saved, Language::English).unwrap();
        assert_eq!((s.width, s.depth, s.height, s.sill, s.railing), (0.88, 0.22, Some(3.), 16., false));
    }

    #[test]
    fn refuses_unsupported_layouts_and_units() {
        let mut project = json!({"units":"mm","stair":{"type":"straight","width":900,"going":250,"floorHeight":3000,"risers":16}});
        assert!(straight(&project, Language::English).is_ok());
        project["stair"]["type"] = json!("quarter");
        assert!(straight(&project, Language::English).is_err());
        project["stair"]["type"] = json!("straight");
        project["units"] = json!("m");
        assert!(straight(&project, Language::English).is_err());
    }
}
