//! Element drawings from the app: the drawings of the prefab units of the framed systems, the
//! elevations of the systems on a grid and the laying plans of floors and ceilings (see
//! [`crate::element_drawing`]) written into a folder, for the properties panel's button, the
//! remote control and the command line.

use crate::app::{App, Message, Status};
use crate::export::drawing::{file_name, write, DrawingFormat};
use bim_core::ElementId;
use iced::Task;
use openaec_ui::Language;
use std::path::{Path, PathBuf};

/// What [`App::write_element_drawings`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// How many systems had drawings, and how many drawings they had.
    pub systems: usize,
    pub drawings: usize,
    pub files: Vec<PathBuf>,
}

impl App {
    /// Writes the element drawings of `only` (of every framed system when none are named) into
    /// `folder`, made if it is not there, in `format`, the materials named in language `l`.
    pub fn write_element_drawings(&self, folder: &Path, format: DrawingFormat, only: &[ElementId], l: Language) -> Result<Written, String> {
        let model = &self.modeller.model;
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let named = |key: &str| self.library.material(key).map_or_else(|| key.to_string(), |m| m.name(lang).to_string());
        let mut made = Vec::new();
        let mut systems = 0;
        for element in model.iter().filter(|e| only.is_empty() || only.contains(&e.id)) {
            let drawings = crate::element_drawing::element_drawings(model, element, &named);
            systems += usize::from(!drawings.is_empty());
            made.extend(drawings);
        }
        if made.is_empty() {
            return Err("nothing to draw: element drawings are of framed systems, elevations of systems on a grid, and laying plans of floors and ceilings; a system without a type and brickwork have none".to_string());
        }
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let mut files = Vec::with_capacity(made.len());
        for d in &made {
            let path = folder.join(file_name(d, format));
            std::fs::write(&path, write(d, format)?).map_err(|e| format!("{}: {e}", path.display()))?;
            files.push(path);
        }
        Ok(Written { systems, drawings: files.len(), files })
    }

    /// Puts the element drawings of `only` (of every system that has them when none are named) on
    /// sheets of the project: a sheet for every prefab unit with the drawing of its frame and those
    /// of its layers, on the first also where the units stand; a floor or a roof its plan on one.
    /// The drawings are made again with every change of the model. An element that has its sheets
    /// keeps them. Gives the sheets, those there were with them.
    pub fn element_sheets(&mut self, only: &[ElementId], l: Language) -> Vec<String> {
        self.as_drawing_set(|app| if app.office_sheets() { app.office_element_sheets(only, l) } else { app.make_element_sheets(only, l) })
    }

    fn make_element_sheets(&mut self, only: &[ElementId], l: Language) -> Vec<String> {
        use crate::document::{PlanKind, PAPERS};
        use crate::drawing2d::Space;
        use crate::element_drawing::{marks, part_of, unit_of};
        const GAP: f64 = 0.012;
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let mut sheets = Vec::new();
        // per unit: the element, its sheet's name, the number of the unit, and its drawings (which
        // it is, its name, its scale, and what it takes in)
        type Drawn = (String, String, f64, [f64; 2], [f64; 2]);
        let mut units: Vec<(ElementId, Option<String>, String, usize, Vec<Drawn>)> = Vec::new();
        for element in self.modeller.model.iter().filter(|e| only.is_empty() || only.contains(&e.id)) {
            let named = |key: &str| self.library.material(key).map_or_else(|| key.to_string(), |m| m.name(lang).to_string());
            let drawings = crate::element_drawing::element_drawings(&self.modeller.model, element, &named);
            let count = drawings.iter().filter_map(|d| unit_of(part_of(d, element))).max().unwrap_or(1);
            let level = element.level.clone().or_else(|| self.document.levels().first().map(|v| v.path.clone()));
            for k in 1..=count {
                let mut own: Vec<Drawn> = drawings.iter().filter(|d| unit_of(part_of(d, element)).unwrap_or(1) == k).map(|d| {
                    let (m, scale) = (marks(d, element), match d.space { Space::Model { scale } => scale, _ => 1.0 });
                    (part_of(d, element).to_string(), d.name.clone(), scale, m.lo, m.hi)
                }).collect();
                // the frame first, then where it stands, then its layers
                own.sort_by_key(|d| (d.0.contains(' ') && !d.0.ends_with(" overview"), d.0.ends_with(" overview")));
                if !own.is_empty() {
                    let name = if count > 1 { format!("{}-{k}", element.name) } else { element.name.clone() };
                    units.push((element.id, level.clone(), format!("{} {name}", l.text("Elementtekening", "Element drawing")), k, own));
                }
            }
        }
        for (id, level, title, unit, drawings) in units {
            let of = |app: &App, view: &str| {
                let s = &app.document.view_presentation(view)["schedule"];
                s["of"] == "element" && s["element"] == id.0 && s["unit"] == unit
            };
            if let Some(there) = self.document.sheets().iter().find(|s| s.views.iter().any(|v| of(self, &v.plan))) {
                sheets.push(there.path.clone());
                continue;
            }
            let Some(level) = level else { continue };
            // in rows on the smallest paper they fit on; where each stands from the upper left
            let sizes: Vec<[f64; 2]> = drawings.iter().map(|(_, _, scale, lo, hi)| [(hi[0] - lo[0]) / scale, (hi[1] - lo[1]) / scale]).collect();
            let rows = |wide: f64| {
                let (mut at, mut x, mut y, mut high) = (Vec::new(), 0.0, 0.0, 0.0_f64);
                for s in &sizes {
                    if x > 0.0 && x + s[0] > wide {
                        (x, y, high) = (0.0, y + high + GAP, 0.0);
                    }
                    at.push([x, y]);
                    x += s[0] + GAP;
                    high = high.max(s[1]);
                }
                (at, y + high)
            };
            let sheet = self.document.add_sheet(&title);
            let mut laid = (Vec::new(), [0.0; 2]);
            for (_, paper) in PAPERS.iter().skip(1) {
                self.document.set_paper(&sheet, *paper);
                let (lo, hi) = self.placement_area(*paper);
                let (at, high) = rows(hi[0] - lo[0]);
                laid = (at, [lo[0], hi[1]]);
                if high <= hi[1] - lo[1] && sizes.iter().all(|s| s[0] <= hi[0] - lo[0]) {
                    break;
                }
            }
            for ((part, name, scale, lo, hi), at) in drawings.into_iter().zip(laid.0) {
                let Some(view) = self.document.add_plan_of(&level, PlanKind::Floor, &name) else { continue };
                self.document.set_view_name(&view, &name);
                self.document.set_view_scale(&view, scale);
                self.document.set_view_presentation(&view, serde_json::json!({ "schedule": { "of": "element", "element": id.0, "unit": unit, "part": part }, "grids": false, "section_marks": false, "sheet_caption": false }));
                self.document.set_crop(&view, Some((lo, hi)));
                let Some(i) = self.document.place_plan(&sheet, &view) else { continue };
                self.document.set_scale(&sheet, i, scale);
                let origin = self.document.view_origin(&view).unwrap_or_default();
                self.document.put_placed(&sheet, i, [laid.1[0] + at[0] - (lo[0] - origin[0]) / scale, laid.1[1] - at[1] - (hi[1] - origin[1]) / scale]);
            }
            sheets.push(sheet);
        }
        self.tag_plans();
        sheets
    }

    /// The properties panel's button: the drawings of the selected systems on sheets, the first of
    /// them shown.
    pub fn element_sheets_shown(&mut self, l: Language) {
        let only = self.selected_modelled();
        if only.is_empty() {
            return;
        }
        let sheets = self.element_sheets(&only, l);
        match sheets.first() {
            Some(first) => {
                self.open_doc_sheet(first);
                self.status = Status::Loaded(format!("{} {}", sheets.len(), l.text("bladen met elementtekeningen", "sheets with element drawings")));
            }
            None => self.status = Status::Error(l.text("Dit element heeft geen elementtekening.", "This element has no element drawing.").to_string()),
        }
    }

    /// The properties panel's button: asks for a folder for the drawings of the selected system.
    pub fn element_drawings_dialog(&mut self, l: Language) -> Task<Message> {
        #[cfg(not(target_arch = "wasm32"))]
        return Task::perform(async { rfd::AsyncFileDialog::new().set_title("Element drawings").pick_folder().await.map(|f| f.path().to_path_buf()) }, move |folder| Message::ElementDrawingsTo(folder, l));
        #[cfg(target_arch = "wasm32")]
        {
            let _ = l;
            Task::none()
        }
    }

    /// Writes the drawings of the selected systems into `folder` as PDF and says what was written.
    pub fn element_drawings_to(&mut self, folder: &Path, l: Language) {
        let only = self.selected_modelled();
        self.status = match self.write_element_drawings(folder, DrawingFormat::Pdf, &only, l) {
            Ok(w) => Status::Loaded(format!("{} {} → {}", w.drawings, l.text("elementtekeningen", "element drawings"), folder.display())),
            Err(e) => Status::Error(e),
        };
    }
}
