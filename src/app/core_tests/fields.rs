#![allow(unused_imports)]
use suite_app::app::common::fields::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message, ModelEntry, Palette};
use crate::fields::{number, Fields};
use crate::model::Model;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, pick_list, row, text, Space};
use iced::{Center, Element, Length};
use openaec_ui::Language;
use std::sync::Arc;

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::loaders::{load_with, Progress, Source};

    const PLATE: &str = "# vtk DataFile Version 3.0
a plate of two quads
ASCII
DATASET POLYDATA
POINTS 6 float
0 0 0 1 0 0 2 0 0 0 1 0 1 1 0 2 1 0
POLYGONS 2 10
4 0 1 4 3
4 1 2 5 4
POINT_DATA 6
SCALARS temperature float 1
LOOKUP_TABLE default
0 5 10 0 5 10
CELL_DATA 2
SCALARS pressure float 1
LOOKUP_TABLE default
1 2
";

    fn plate() -> App {
        let source = Source::Bytes { name: "plate.vtk".into(), data: Arc::new(PLATE.as_bytes().to_vec()) };
        let mut app = App::default();
        app.set_model(Arc::new(load_with(&source, &Progress::default()).expect("the plate")));
        app
    }

    #[test]
    fn a_simulation_file_opens_coloured_and_shows_its_legend() {
        let app = plate();
        assert_eq!(app.field, FieldView { channel: Some(0), step: 0 });
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        for wording in ["FIELD", "Colour by", "temperature (at the points)", "10"] {
            assert!(ui.find(wording).is_ok(), "{wording}");
        }
    }

    #[test]
    fn another_field_recolours_the_mesh_and_none_gives_its_own_colour() {
        let mut app = plate();
        let before = app.model.as_ref().unwrap().layers[0].colors.clone().expect("coloured");
        let _ = app.update(Message::Field(FieldChange::NextChannel(true)));
        assert_eq!(app.field.channel, Some(1));
        let model = app.model.clone().unwrap();
        let after = model.layers[0].colors.clone().expect("coloured");
        assert_ne!(before, after);
        // per cell: the two vertices of a cell alike
        assert_eq!(after[0], after[1]);
        let _ = app.update(Message::Field(FieldChange::Channel(None)));
        assert!(app.model.as_ref().unwrap().layers[0].colors.is_none());
        // round past none
        let _ = app.update(Message::Field(FieldChange::NextChannel(false)));
        assert_eq!(app.field.channel, Some(1));
    }
}
