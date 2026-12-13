use crate::app::{App, Message};
use crate::document::{Document, PlanKind, SectionKind};
use bim_library::{drawing::Discipline, house::Field};
use iced::Task;
use serde::Deserialize;

type Point = [f64; 2];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Register {
    project: String,
    number: String,
    client: String,
    sheets: Vec<Sheet>,
    #[serde(default)]
    grids: Vec<bim_core::GridDef>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    number: String,
    title: String,
    paper_mm: Point,
    views: Vec<View>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    name: String,
    kind: String,
    level: Option<String>,
    line: Option<[Point; 2]>,
    discipline: Discipline,
    scale: u32,
    centre_mm: Point,
    crop: [Point; 2],
    cut: Option<f64>,
    depth: Option<f64>,
    #[serde(default)]
    dimensions: Vec<Vec<Point>>,
    #[serde(default)]
    notes: Vec<(Point, String)>,
    #[serde(default)]
    layers: crate::document::LayerSwitches,
    grids: Option<bool>,
    section_marks: Option<bool>,
}

impl View {
    fn create(&self, doc: &mut Document, paper: Point) -> Option<String> {
        if self.name.trim().is_empty() || doc.view_name_taken(&self.name, "") {
            return None;
        }
        let [lo, hi] = self.crop;
        for i in 0..2 {
            let half = (hi[i] - lo[i]) * 500. / self.scale as f64;
            if self.scale == 0 || self.centre_mm[i] < half || self.centre_mm[i] + half > paper[i] {
                return None;
            }
        }
        let path = match self.kind.as_str() {
            "section" | "elevation" => {
                let [a, b] = self.line?;
                let kind = if self.kind == "section" {
                    SectionKind::Section
                } else {
                    SectionKind::Elevation
                };
                if self.level.is_some() || self.cut.is_some() {
                    return None;
                }
                doc.add_section_of(kind, &self.name, a, b, self.depth?)?
            }
            key => {
                if self.line.is_some() {
                    return None;
                }
                let kind = match key {
                    "floor" => PlanKind::Floor,
                    "ceiling" => PlanKind::Ceiling,
                    "structure" => PlanKind::Structural,
                    "structure-up" => PlanKind::StructuralUp,
                    _ => return None,
                };
                let level = self.level.as_ref()?;
                let id = doc.levels().iter().find(|l| l.name == *level)?.path.clone();
                let path = doc.add_plan_of(&id, kind, "")?;
                if !doc.set_view_name(&path, &self.name) && doc.plan(&path)?.name != self.name {
                    return None;
                }
                if let Some(depth) = self.depth {
                    doc.set_view_depth(&path, depth);
                    if doc.plan(&path)?.depth != depth {
                        return None;
                    }
                }
                if let Some(cut) = self.cut {
                    if !doc.set_cut(&path, cut) {
                        return None;
                    }
                }
                path
            }
        };
        doc.set_view_discipline(&path, Some(self.discipline));
        doc.set_view_layers(&path, self.layers.clone());
        doc.set_view_scale(&path, self.scale.into());
        if !doc.set_crop(&path, Some((lo, hi))) {
            return None;
        }
        for points in &self.dimensions {
            if !doc.add_dimension_chain(&path, points) {
                return None;
            }
        }
        for (at, text) in &self.notes {
            if !doc.add_note(&path, *at, text) {
                return None;
            }
        }
        let centre = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
        doc.set_view_layout(
            &path,
            centre,
            self.grids.unwrap_or(true),
            self.section_marks.unwrap_or(true),
        )
        .then_some(path)
    }
}

impl App {
    pub(in crate::app) fn drawing_set_dialog(&self) -> Task<Message> {
        Task::perform(
            async {
                let file = rfd::AsyncFileDialog::new()
                    .set_title("Open BIM Suite - Drawing set")
                    .add_filter("JSON", &["json"])
                    .pick_file()
                    .await?;
                Some(file.read().await)
            },
            |data| match data {
                Some(data) => Message::DrawingSetRead(data),
                None => Message::Picked(None),
            },
        )
    }

    /// Sheet coordinates are in millimetres. Grids, crops and view annotations
    /// use model metres. Validate the entire set before changing the project.
    pub(in crate::app) fn import_drawing_set(&mut self, data: &[u8]) -> Result<(), String> {
        let register: Register = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        let mut doc = self.document.clone();
        let mut first = None;
        for sheet in register.sheets {
            if sheet.views.is_empty()
                || sheet.number.trim().is_empty()
                || sheet.title.trim().is_empty()
                || doc
                    .sheets()
                    .iter()
                    .any(|s| s.number.eq_ignore_ascii_case(&sheet.number))
                || sheet.paper_mm.iter().any(|v| !(100.0..=5000.0).contains(v))
            {
                return Err(format!("Sheet: {}", sheet.number));
            }
            let id = doc.add_sheet(&sheet.title);
            doc.set_paper(&id, sheet.paper_mm.map(|v| v / 1000.));
            for (field, value) in [
                (Field::Number, &sheet.number),
                (Field::Project, &register.project),
                (Field::ProjectNumber, &register.number),
                (Field::Client, &register.client),
            ] {
                if field == Field::Number
                    || (!value.is_empty()
                        && doc.title_value(doc.sheet(&id).unwrap(), field).is_empty())
                {
                    doc.set_title_value(&id, field, value.clone());
                }
            }
            for view in sheet.views {
                let path = view
                    .create(&mut doc, sheet.paper_mm)
                    .ok_or_else(|| format!("{} / {}", sheet.number, view.name))?;
                let index = doc
                    .place_plan(&id, &path)
                    .ok_or_else(|| view.name.clone())?;
                doc.put_placed(&id, index, view.centre_mm.map(|v| v / 1000.));
                first.get_or_insert_with(|| id.clone());
            }
        }
        let Some(first) = first else {
            return Err("Empty drawing set".into());
        };
        if !register.grids.is_empty() {
            let mut model = self.modeller.model.clone();
            for grid in register.grids {
                if grid.name.trim().is_empty()
                    || model
                        .grids()
                        .iter()
                        .any(|g| g.name.eq_ignore_ascii_case(&grid.name))
                {
                    return Err(format!("Grid: {}", grid.name));
                }
                model
                    .insert_grid(grid)
                    .map_err(|_| "Invalid grid line".to_string())?;
            }
            self.modeller.model = model;
            self.show_modelled();
        }
        self.document = doc;
        self.open_doc_sheet(&first);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layers::tests::room;
    use serde_json::json;

    #[test]
    fn discipline_register_rejects_partial_sets_and_centres_views() {
        let mut app = App::default();
        app.set_model(room());
        let mut data = json!({
            "project":"Example", "number":"01", "client":"Client",
            "grids":[{"name":"A", "start":[0,-1], "end":[0,6]}],
            "sheets":[{"number":"P1","title":"Plan","paper_mm":[420,297],
                "views":[{"name":"Floor","kind":"floor","level":"00","discipline":"architecture",
                "crop":[[0,0],[8,5]],"centre_mm":[180,150],"scale":50}]}]
        });
        let mut invalid = data["sheets"][0].clone();
        invalid["number"] = "P2".into();
        invalid["views"][0]["name"] = "Other".into();
        invalid["views"][0]["level"] = "missing".into();
        data["sheets"].as_array_mut().unwrap().push(invalid);
        assert!(app.import_drawing_set(data.to_string().as_bytes()).is_err());
        assert!(app.document.sheets().is_empty() && app.document.plans().is_empty());
        assert!(app.modeller.model.grids().is_empty());
        data["sheets"].as_array_mut().unwrap().pop();
        app.import_drawing_set(data.to_string().as_bytes()).unwrap();
        let sheet = &app.document.sheets()[0];
        let path = &sheet.views[0].plan;
        assert_eq!(
            app.document.view_discipline(path),
            Some(Discipline::Architecture)
        );
        assert_eq!(app.document.view_origin(path), Some([4., 2.5]));
        assert_eq!(sheet.views[0].at, [0.18, 0.15]);
        assert_eq!(app.modeller.model.grids()[0].name, "A");
        assert!(app.import_drawing_set(data.to_string().as_bytes()).is_err());
        assert_eq!(app.document.sheets().len(), 1);
    }
}
