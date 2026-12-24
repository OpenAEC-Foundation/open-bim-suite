//! Exporting the view or sheet shown as a drawing: the bar's Export button with its formats, the
//! drawing made from what the tab shows (the cuts of its views made first), and the file saved
//! where the dialog says (desktop) or downloaded (browser).

use crate::app::{App, Message};
use crate::drawing2d::{sheet_drawing_with_style, view_drawing, Datum2, Drawing2d};
use crate::export::drawing::{file_name, write, DrawingFormat};
use crate::theme::Palette;
use openaec_ui::design::a11y::action::button;
use iced::widget::{text, Row};
use iced::{Center, Element, Task};
use openaec_ui::Language;
use std::path::PathBuf;
use web_time::Instant;

impl App {
    /// The bar's Export button; open, the formats to export in follow it.
    pub fn export_control(&self, p: Palette, l: Language) -> Element<'static, Message> {
        let open = self.export_menu;
        let export = button(text(l.text("Exporteren", "Export")).size(12))
            .padding([3, 10])
            .style(move |_, s| p.ribbon_button(open, s))
            .on_press(Message::ExportMenu(!open));
        let mut row = Row::new().spacing(4).align_y(Center).push(export);
        if open {
            for format in DrawingFormat::ALL {
                row = row.push(button(text(format.name()).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::ExportDrawing(format)));
            }
        }
        row.into()
    }

    /// The drawing of the sheet or view shown, its views cut first where they are not yet;
    /// `None` when neither shows.
    pub fn drawing_to_export(&mut self) -> Option<Drawing2d> {
        if let Some(sheet) = self.active_doc_sheet.clone() {
            let views: Vec<String> = self.document.sheet(&sheet)?.views.iter().map(|v| v.plan.clone()).collect();
            self.cut_sheet_views(views);
            return sheet_drawing_with_style(&self.document, &self.house, &sheet, &|path| self.cuts.get(path).cloned(), &|path| self.view_datums(path), &|path, scale| self.view_rules_at(path, scale));
        }
        // a sheet read from the file, with the views it places cut first
        if let Some(sheet) = self.active_sheet.and_then(|i| self.sheets().get(i).cloned()) {
            let views: Vec<String> = sheet.viewports.iter().filter_map(|v| v.drawing.clone()).collect();
            self.cut_sheet_views(views);
            return Some(crate::drawing2d::model_sheet_drawing(&self.document, &sheet, &|path| self.cuts.get(path).cloned()));
        }
        let view = self.shown_view()?.to_string();
        self.cut_view(&view);
        let rules = self.view_rules(&view);
        let mut drawing = view_drawing(&self.document, &view, self.cuts.get(&view)?, &rules)?;
        drawing.datums(&self.view_datums(&view), &rules.grid, &|z| self.document.level_label(z));
        Some(drawing)
    }

    /// Writes the drawing of the sheet or view shown to `path`, in the format its extension names
    /// (pdf, svg, dxf, dwg, png, ifccad). How many bytes were written. For the remote control.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_shown_to(&mut self, path: &std::path::Path) -> Result<usize, String> {
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
        let format = match extension.as_str() {
            "pdf" => DrawingFormat::Pdf,
            "svg" => DrawingFormat::Svg,
            "dxf" => DrawingFormat::Dxf,
            "dwg" => DrawingFormat::Dwg,
            "png" => DrawingFormat::Png,
            "ifccad" => DrawingFormat::Ifccad,
            other => return Err(format!("a drawing is written as pdf, svg, dxf, dwg, png or ifccad, not '{other}'")),
        };
        let drawing = self.drawing_to_export().ok_or("no sheet or view is shown in this tab")?;
        let bytes = crate::export::drawing::write(&drawing, format)?;
        std::fs::write(path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(bytes.len())
    }

    /// Exports the drawing of the sheet or view shown in `format`.
    pub fn export_drawing(&mut self, format: DrawingFormat) -> Task<Message> {
        match self.drawing_to_export() {
            Some(drawing) => export_task(drawing, format, self.document_folder()),
            None => {
                self.status = crate::app::Status::Error("Nothing to export in this tab".to_string());
                Task::none()
            }
        }
    }

    /// Writes every sheet of the document as one PDF, a page per sheet in their order.
    pub fn export_booklet(&mut self, destination: Option<(PathBuf, bool)>) -> Task<Message> {
        let drawings = self.booklet_drawings();
        if drawings.is_empty() {
            self.status = crate::app::Status::Error("The document has no sheets".to_string());
            return Task::none();
        }
        let title = self.model.as_ref().and_then(|m| m.path.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Booklet".to_string());
        #[cfg(not(target_arch = "wasm32"))]
        if destination.is_some() {
            return desktop_booklet(drawings, title, None, destination);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = destination;
        booklet_task(drawings, title, self.document_folder())
    }

    /// The grid lines and levels a view's tab shows (none while the grid lines are off), on the
    /// view's drawing: a floor plan's in plan, a section's along its line and up.
    pub fn view_datums(&self, view: &str) -> Vec<Datum2> {
        if self.document.view_is_schedule(view) {
            return Vec::new();
        }
        if self.document.view_presentation(view)["grids"] == false { return Vec::new(); }
        let Some(model) = self.model.as_ref().filter(|_| self.grids_shown()) else { return Vec::new() };
        if let Some(plan) = self.document.plan(view) {
            let flat = |p: [f32; 3]| [f64::from(p[0]), f64::from(p[1])];
            // a grid line being dragged or edited shows where it is going
            return model.project.grids.iter().enumerate().filter_map(|(i, g)| {
                let g = self.grid_as_edited(i, g);
                if g.is_curved() {
                    let mut course = g.course();
                    if let Some((lo, hi)) = plan.crop {
                        let (from, to) = course.within(|_, p| (lo[0]..=hi[0]).contains(&p.x) && (lo[1]..=hi[1]).contains(&p.y))?;
                        course = course.part(from, to);
                    }
                    let points = course.points();
                    let via = points[1..points.len() - 1].iter().map(|p| p.to_array()).collect();
                    return Some(Datum2 { name: g.name.clone(), a: course.start.to_array(), b: course.end.to_array(), level: None, via, bare: g.bare });
                }
                let (a, b) = (flat(g.a), flat(g.b));
                let (a, b) = match plan.crop {
                    Some((lo, hi)) => crate::drawing2d::clip(a, b, lo, hi)?,
                    None => (a, b),
                };
                Some(Datum2 { name: g.name.clone(), a, b, level: None, via: Vec::new(), bare: g.bare })
            }).collect();
        }
        let Some(s) = self.document.section(view) else { return Vec::new() };
        let (along, _) = s.axes();
        let uv = |p: [f32; 3]| [(f64::from(p[0]) - s.from[0]) * along[0] + (f64::from(p[1]) - s.from[1]) * along[1], f64::from(p[2])];
        self.section_datums(s, &model.project.grids)
            .into_iter()
            .map(|d| Datum2 {
                bare: [matches!(d.kind, crate::annotations::DatumKind::Grid(_)), false],
                via: Vec::new(),
                a: uv(d.line.a),
                b: uv(d.line.b),
                level: match d.kind {
                    crate::annotations::DatumKind::Level(z) => Some(z),
                    crate::annotations::DatumKind::Grid(_) | crate::annotations::DatumKind::Outline => None,
                },
                name: d.line.name,
            })
            .collect()
    }

    /// Where the dialog starts: the model's folder, else the work folder.
    pub fn document_folder(&self) -> Option<PathBuf> {
        #[cfg(not(target_arch = "wasm32"))]
        return crate::ui::host_io::dialog_folder(self.model.as_ref().and_then(|m| m.path.parent().map(PathBuf::from)), crate::ui::host_io::work_folder());
        #[cfg(target_arch = "wasm32")]
        None
    }
}

/// The format of the file `path`: that of its extension when it is one of the formats (typed in
/// the dialog), else the one `chosen` with the button. The browser has no dialog.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn format_for(path: &std::path::Path, chosen: DrawingFormat) -> DrawingFormat {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // a drawing typed as `.ifcx`, as older exports were named, is an IFCCAD drawing too
    if ext == "ifcx" {
        return DrawingFormat::Ifccad;
    }
    DrawingFormat::ALL.into_iter().find(|f| f.extension() == ext).unwrap_or(chosen)
}

/// Asks where the drawing goes, then writes it there on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn export_task(drawing: Drawing2d, format: DrawingFormat, folder: Option<PathBuf>) -> Task<Message> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Export").set_file_name(file_name(&drawing, format)).add_filter(format.name(), &[format.extension()]);
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    Task::perform(
        async move {
            let path = dialog.save_file().await?.path().to_path_buf();
            let format = format_for(&path, format);
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let start = Instant::now();
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // the dialog asked before replacing a file
                let written = write(&drawing, format).and_then(|bytes| {
                    crate::export::write_file(&path, true, |out| out.write_all(&bytes)).map_err(|e| format!("Cannot export {name}: {e}"))
                });
                let _ = tx.send(written.map(|()| (path, start.elapsed().as_secs_f32())));
            });
            Some(rx.await.unwrap_or_else(|_| Err("export thread stopped".to_string())))
        },
        Message::Exported,
    )
}

/// The booklet as one PDF, a page per sheet, where the save dialog says.
#[cfg(not(target_arch = "wasm32"))]
pub fn booklet_task(drawings: Vec<Drawing2d>, title: String, folder: Option<PathBuf>) -> Task<Message> {
    desktop_booklet(drawings, title, folder, None)
}

#[cfg(not(target_arch = "wasm32"))]
fn desktop_booklet(drawings: Vec<Drawing2d>, title: String, folder: Option<PathBuf>, destination: Option<(PathBuf, bool)>) -> Task<Message> {
    let mut dialog = rfd::AsyncFileDialog::new().set_title("Export").set_file_name(format!("{title}.pdf")).add_filter("PDF", &["pdf"]);
    if let Some(folder) = folder {
        dialog = dialog.set_directory(folder);
    }
    Task::perform(
        async move {
            let (path, overwrite) = match destination {
                Some(to) => to,
                None => (dialog.save_file().await?.path().to_path_buf(), true),
            };
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let start = Instant::now();
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let bytes = crate::export::pdf::book(&drawings, &title);
                let written = crate::export::write_file(&path, overwrite, |out| out.write_all(&bytes)).map_err(|e| format!("Cannot export {name}: {e}"));
                let _ = tx.send(written.map(|()| (path, start.elapsed().as_secs_f32())));
            });
            Some(rx.await.unwrap_or_else(|_| Err("export thread stopped".to_string())))
        },
        Message::Exported,
    )
}

/// The browser has no save dialog: the booklet goes to the downloads.
#[cfg(target_arch = "wasm32")]
pub(crate) fn booklet_task(drawings: Vec<Drawing2d>, title: String, _folder: Option<PathBuf>) -> Task<Message> {
    Task::perform(
        async move {
            crate::ui::host_io::next_frame().await;
            let start = Instant::now();
            let name = format!("{title}.pdf");
            let done = crate::ui::host_io::download(&name, &crate::export::pdf::book(&drawings, &title), "application/pdf");
            Some(done.map(|()| (PathBuf::from(name), start.elapsed().as_secs_f32())))
        },
        Message::Exported,
    )
}

/// The browser has no save dialog: the drawing goes to the downloads.
#[cfg(target_arch = "wasm32")]
pub(crate) fn export_task(drawing: Drawing2d, format: DrawingFormat, _folder: Option<PathBuf>) -> Task<Message> {
    Task::perform(
        async move {
            crate::ui::host_io::next_frame().await;
            let start = Instant::now();
            let name = file_name(&drawing, format);
            let done = write(&drawing, format).and_then(|bytes| crate::ui::host_io::download(&name, &bytes, format.mime()));
            Some(done.map(|()| (PathBuf::from(name), start.elapsed().as_secs_f32())))
        },
        Message::Exported,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    
    
    
    

    #[test]
    fn the_typed_extension_picks_the_writer() {
        assert_eq!(format_for(std::path::Path::new("plan.pdf"), DrawingFormat::Dwg), DrawingFormat::Pdf);
        assert_eq!(format_for(std::path::Path::new("plan.IFCX"), DrawingFormat::Dwg), DrawingFormat::Ifccad);
        assert_eq!(format_for(std::path::Path::new("plan.ifccad"), DrawingFormat::Dwg), DrawingFormat::Ifccad);
        assert_eq!(format_for(std::path::Path::new("plan"), DrawingFormat::Dxf), DrawingFormat::Dxf);
        assert_eq!(format_for(std::path::Path::new("plan.txt"), DrawingFormat::Svg), DrawingFormat::Svg);
    }
}

