#![allow(unused_imports)]
use suite_app::app::common::analysis_props::*;
use crate::app::*;
use crate::app::ext::*;
use crate::app::{App, Message, Palette};
use crate::structural::diagrams::{Change, DeformedAs, Force, Part, ReactionsAs, Style, Values};
use bim_structural::{AnalysisModel, ResultFor};
use iced::widget::text::Wrapping;
use iced::widget::{checkbox, column, container, pick_list, row, slider, text, text_input};
use iced::{Center, Element, Length};
use openaec_ui::Language;

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::path::PathBuf;

    fn portal() -> App {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("crates/bim-structural/tests/fixtures/portal_frame.samjson");
        let mut app = App::default();
        app.set_model(std::sync::Arc::new(crate::loaders::load(&path).expect("the portal frame")));
        app
    }

    #[test]
    fn the_right_pane_has_a_visibility_and_a_results_section() {
        let mut app = portal();
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            for wording in ["VISIBILITY", "Nodes", "Members", "Supports", "Loads of", "RESULTS", "Results of", "Internal force", "Deformed as", "Reactions as", "Scale", "Force lines", "Values at"] {
                assert!(ui.find(wording).is_ok(), "{wording}");
            }
        }
        // a choice of a list is taken as it is
        let _ = app.update(Message::Analysis(Change::Style(Style::Outline)));
        let _ = app.update(Message::Analysis(Change::Values(Values::Members)));
        let _ = app.update(Message::Analysis(Change::CaseAt(Some(0))));
        let _ = app.update(Message::Analysis(Change::ForceIs(Some(Force::My))));
        assert_eq!((app.analysis.style, app.analysis.values, app.analysis.loads, app.analysis.force), (Style::Outline, Values::Members, Some(0), Some(Force::My)));
    }

    #[test]
    fn a_plate_is_shown_in_colour_with_its_legend() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("crates/bim-structural/tests/fixtures/plate_floor.samjson");
        let mut app = App::default();
        app.set_model(std::sync::Arc::new(crate::loaders::load(&path).expect("the floor plate")));
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            for wording in ["Plates in colour", "Plate value", "Mesh of the plates"] {
                assert!(ui.find(wording).is_ok(), "{wording}");
            }
            assert!(ui.find("12.5 kNm/m").is_err(), "no legend until the plates show");
        }
        // the bending moment across the short span: 12.5 kNm/m at most, the top of the legend
        let _ = app.update(Message::Analysis(Change::PlatesOn(true)));
        let _ = app.update(Message::Analysis(Change::PlateValue(2)));
        assert!(!app.overlay_faces.is_empty());
        {
            let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
            for wording in ["12.5 kNm/m", "Colour from", "Colour to", "Colour steps", "smooth", "Size of deformation"] {
                assert!(ui.find(wording).is_ok(), "{wording}");
            }
        }
        // the stress along y at the bottom: 6 m / t² = 1.88 MPa, the top of its legend
        let _ = app.update(Message::Analysis(Change::PlateValue(4 + 6 + 1)));
        let mut ui = crate::app::test_ui(&app, iced::Size::new(1400.0, 900.0));
        assert!(ui.find("1.88 MPa").is_ok());
    }

    #[test]
    fn nodes_and_members_are_switched_off_and_on() {
        let mut app = portal();
        assert!(app.structural.shown_marks.is_none(), "all of it shows");
        let _ = app.update(Message::Analysis(Change::NodesOn(false)));
        let without_nodes = app.structural.shown_marks.clone().expect("some left out");
        assert!(without_nodes.glyphs.is_empty() && !without_nodes.segs.is_empty());
        let _ = app.update(Message::Analysis(Change::MembersOn(false)));
        assert!(app.structural.shown_marks.as_deref().is_some_and(|m| m.is_empty()));
        let _ = app.update(Message::Analysis(Change::NodesOn(true)));
        let _ = app.update(Message::Analysis(Change::MembersOn(true)));
        assert!(app.structural.shown_marks.is_none());
    }

    #[test]
    fn a_model_switched_off_shows_none_of_its_results() {
        let mut app = portal();
        let _ = app.update(Message::Analysis(Change::DeformedOn(true)));
        let _ = app.update(Message::Analysis(Change::ReactionsOn(true)));
        assert!(!app.overlay_lines.is_empty() && !app.overlay_faces.is_empty());
        let _ = app.update(Message::ModelVisible(0, false));
        assert!(app.overlay_lines.is_empty() && app.overlay_faces.is_empty(), "nothing of the model that is off");
        let _ = app.update(Message::ModelVisible(0, true));
        assert!(!app.overlay_lines.is_empty() && !app.overlay_faces.is_empty());
    }

    #[test]
    fn a_typed_scale_is_drawn_at_once_and_a_half_typed_one_is_kept_as_text() {
        let mut app = portal();
        let _ = app.update(Message::AnalysisScale("2,5".into()));
        assert_eq!((app.analysis.scale, app.analysis_scale_text().as_str()), (2.5, "2,5"));
        let _ = app.update(Message::AnalysisScale("abc".into()));
        assert_eq!((app.analysis.scale, app.analysis_scale_text().as_str()), (2.5, "abc"));
        // Enter shows the scale in use again
        let _ = app.update(Message::AnalysisScaleDone);
        assert_eq!(app.analysis_scale_text(), "2.5");
        // the ribbon's Larger clears what was typed
        let _ = app.update(Message::Analysis(Change::Scale(true)));
        assert_eq!(app.analysis_scale_text(), "3.75");
    }
}
