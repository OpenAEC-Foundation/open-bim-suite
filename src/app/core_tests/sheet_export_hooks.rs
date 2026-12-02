#![allow(unused_imports, dead_code)]
use suite_app::app::drawings::sheet_export::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message};
use crate::drawing2d::Drawing2d;
use crate::export::drawing::{file_name, write, DrawingFormat};
use iced::widget::{column, row, scrollable, Space};
use iced::{Alignment, Element, Length, Task};
use openaec_ui::design::a11y::{node as named, Node, Role};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub mod tests {
    use super::*;

    fn drawing(name: &str) -> Drawing2d {
        Drawing2d {
            polygons: Vec::new(),
            images: Vec::new(),
            name: name.into(),
            space: crate::drawing2d::Space::Paper,
            paper: Some(crate::document::A3_LANDSCAPE),
            lines: vec![crate::drawing2d::Line2d::new(crate::drawing2d::Pen::Cut, [0.05, 0.05], [0.30, 0.05])],
            texts: Vec::new(),
            dimensions: Vec::new(),
        }
    }

    #[test]
    fn the_remote_writes_the_sheets_named_as_dwg_each_or_as_one_pdf() {
        use serde_json::json;
        let mut app = App::default();
        app.set_model(std::sync::Arc::new(crate::model::Model::new(PathBuf::from("house.ifc"), "IFC", Vec::new())));
        app.new_sheet("Plattegrond");
        app.new_sheet("Doorsnede");
        app.new_sheet("Gevels");
        let listed = app.export_sheets_command(&json!({ "action": "list" })).unwrap();
        assert_eq!(listed["sheets"].as_array().unwrap().len(), 3);
        let folder = std::env::temp_dir().join(format!("o3v-sheet-series-{}", std::process::id()));
        // two of the three, by name, a DWG each
        let done = app.export_sheets_command(&json!({ "sheets": ["plattegrond", "*doorsnede*"], "format": "dwg", "folder": folder.display().to_string() })).unwrap();
        assert_eq!(done["sheets"], 2, "{done}");
        let written: Vec<PathBuf> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.path()).collect();
        assert_eq!(written.len(), 2);
        assert!(written.iter().all(|p| p.extension().is_some_and(|e| e == "dwg") && std::fs::metadata(p).unwrap().len() > 0));
        // all of them as one PDF, to print
        let pdf = folder.join("series.pdf");
        let done = app.export_sheets_command(&json!({ "format": "pdf", "path": pdf.display().to_string() })).unwrap();
        assert_eq!(done["sheets"], 3);
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
        assert!(app.export_sheets_command(&json!({ "sheets": ["nothing"], "folder": "x" })).is_err());
        // while the drawings of a model are still read, nothing comes out empty
        app.drawings_pending.insert(1);
        let waiting = app.export_sheets_command(&json!({ "format": "pdf", "path": pdf.display().to_string() })).unwrap_err();
        assert!(waiting.contains("still being read"), "{waiting}");
        app.drawings_pending.clear();
        // the dialog: every sheet picked to start with, one left out
        assert_eq!(app.picked_sheets().len(), 3);
        let first = app.exportable_sheets()[0].0.clone();
        let _ = app.sheet_export_handle(Event::Pick(first, false));
        assert_eq!(app.picked_sheets().len(), 2);
        let _ = app.sheet_export_handle(Event::All(false));
        assert!(app.picked_sheets().is_empty());
        let _ = std::fs::remove_dir_all(folder);
    }

}
