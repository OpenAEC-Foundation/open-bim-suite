//! Sections in the Modeller: a section line placed in a floor plan, gone to, and changed from
//! the plan.
//!
//! - **Placing.** The section tool (C, SE) takes two clicks on a floor plan; the section looks to
//!   the left of its line as far as the model reaches, and opens.
//! - **Its mark.** A click on a section's mark in a floor plan picks it; the right pane then has
//!   its view depth (metres, Enter), Flip direction, Open section and Remove section. The marks
//!   of the sections that have a tab open show in the accent colour, the picked one with a grip
//!   at each end.
//! - **Going to it.** A double click on the mark, or Open section, opens the section's tab.
//! - **Moving and turning.** A drag from the picked mark takes an end of it (it snaps as the
//!   dimension tool does) or, away from the ends, the whole line. The section is cut anew at
//!   once, and the dimensions that hold on to elements in it follow its new line.
//! - **Flipping.** The line runs the other way, so the section looks to the other side; what is
//!   drawn on it is mirrored with it and stays where it was on what it is about.
//!
//! Elements are edited in a section as in any view of the model: what is changed there is the
//! model itself, so a floor plan shows the change as soon as it is made, and the other way round.

use crate::ext::modeller::*;
use crate::app::App;

#[easy_ext::ext(SectionsExt)]
pub impl App {
    /// After the line, depth or direction of section `path` changed: it is cut anew, and the
    /// dimensions that hold on to elements in it follow.
    fn section_changed(&mut self, path: &str) {
        self.cuts.remove(path);
        self.cut_epoch += 1;
        self.follow_dimensions();
        self.tag_plans();
    }

    /// The path of the section at place `index` among the document's.
    fn section_path(&self, index: usize) -> Option<String> {
        self.document.sections().get(index).map(|s| s.path.clone())
    }

    /// Gives section `index` the line `from` → `to`: a drag of its mark in a floor plan.
    fn set_section_line_at(&mut self, index: usize, from: [f64; 2], to: [f64; 2]) {
        let Some(path) = self.section_path(index) else { return };
        if self.document.set_section_line(&path, from, to) {
            self.section_changed(&path);
        }
    }

    /// Enter in the depth field of the picked section's mark: the length typed.
    fn apply_section_depth(&mut self) {
        let Some(text) = self.modeller.section_depth.take() else { return };
        let Some(path) = (match self.mark_pick {
            Some(crate::app::drawings::marks::MarkPick::Section(k)) => self.section_path(k),
            _ => None,
        }) else { return };
        if let Some(depth) = crate::document::parse_elevation(&text) {
            if self.document.set_section_depth(&path, depth) {
                self.section_changed(&path);
            }
        }
    }

    /// Makes section `index` look the other way.
    fn flip_section_at(&mut self, index: usize) {
        let Some(path) = self.section_path(index) else { return };
        if self.document.flip_section(&path) {
            self.section_changed(&path);
        }
    }

    /// Goes to section `index`: its tab opens.
    fn open_section_at(&mut self, index: usize) {
        if let Some(path) = self.section_path(index) {
            self.open_plan(&path);
        }
    }
}
