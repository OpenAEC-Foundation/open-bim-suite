//! The levels of a section or an elevation, and the spot elevations on it.
//!
//! - **Picking.** A click on a level line or on what it says (its name and height) picks that
//!   level. The right pane then shows its name and elevation to change, its NAP height, and
//!   buttons to copy and remove it; its form is the Modeller's level form.
//! - **Its reach.** The level picked has a grip on both ends of its line: a drag makes its area
//!   that much larger or smaller. The area is the level's own: every section that runs the same
//!   way shows it, and in 3D it is the rectangle at the level's height.
//! - **Copying.** Copy (CO, or its button) with a level picked copies it to a height: clicked on
//!   the drawing, or typed as a distance in millimetres up (positive) or down (negative) from the
//!   level. The copy gets a name no other level has, and a floor plan like any new level.
//! - **Spot elevations.** The Level mark tool says a height on a basis of its own choice (the
//!   project zero, NAP or both); a mark keeps its basis, which its properties change.

use super::marks::{datum_label, near, ViewMarks};
use crate::app::kinds::modeller::levels::LevelEdit;
use crate::app::{App, Message, Status};
use crate::measure::hover::Screen;
use crate::theme::Palette;
use bim_core::LevelBasis;
use iced::widget::{column, text, Row};
use openaec_ui::design::a11y::action::button;
use iced::{Element, Point};
use openaec_ui::design::widgets as w;
use openaec_ui::Language;
use std::sync::Arc;

/// How near a click must come to a level's line to pick it (logical pixels).
const LEVEL_PICK: f32 = 8.0;
/// How wide a letter of a level's text is, in millimetres of paper.
const LETTER_MM: f32 = 2.0;

impl App {
    /// The levels of a view as lines of its drawing, for picking: the level's path, what its line
    /// says, and where it runs.
    pub(crate) fn level_hits(&self, view: &str) -> Vec<(String, String, [f64; 2], [f64; 2])> {
        let heights = (self.document.reference_height(), self.document.level_basis());
        let all = self.view_datums(view);
        // (as far as the view draws them, where it says that itself)
        let lines: Vec<_> = if crate::signs::has_look(&self.document, view) {
            crate::signs::runs(&self.document, view, &all).into_iter().map(|r| (r.name, r.level, r.ends[0], r.ends[1])).collect()
        } else {
            all.into_iter().map(|d| (d.name, d.level, d.a, d.b)).collect()
        };
        lines
            .into_iter()
            .filter(|(_, height, ..)| height.is_some())
            .filter_map(|(name, height, a, b)| {
                let level = self.document.levels().iter().find(|l| l.name == name)?;
                Some((level.path.clone(), datum_label(&name, height, heights), a, b))
            })
            .collect()
    }

    /// Picks the level at `path` of the view shown (`None`: lets go): nothing else stays picked,
    /// and the level's form opens with its name and elevation.
    pub fn pick_level(&mut self, path: Option<Arc<str>>) {
        let level = path.and_then(|p| self.document.level(&p).cloned());
        self.level_copy = None;
        let Some(level) = level else {
            self.picked_level = None;
            return;
        };
        self.sel.set(None);
        self.selection_changed();
        self.mark_pick = None;
        self.more_marks.clear();
        self.reference_target = None;
        self.modeller.level_edit = Some(LevelEdit { level: level.path.clone(), name: level.name.clone(), elevation: format!("{:.3}", level.elevation), error: None });
        self.picked_level = Some(level.path);
    }

    /// The level picked on the view shown, when it still exists.
    pub fn picked_level_now(&self) -> Option<&crate::document::Level> {
        self.picked_level.as_deref().and_then(|p| self.document.level(p))
    }

    /// Copy with a level picked: waits for the height of the copy, clicked or typed. Copy again
    /// lets go of it. False when no level is picked (then Copy is the copy of elements).
    pub fn begin_level_copy(&mut self) -> bool {
        if !self.annotates || self.picked_level_now().is_none() {
            return false;
        }
        self.level_copy = if self.level_copy.is_some() { None } else { Some(String::new()) };
        true
    }

    /// The copy of the picked level, `distance` millimetres above it (below when negative).
    pub fn copy_level_by(&mut self, distance: f64) {
        let Some(from) = self.picked_level_now().map(|l| l.elevation) else { return };
        if distance == 0.0 || !distance.is_finite() {
            self.status = Status::Error(crate::app::generated_language().text("Geef een afstand boven (+) of onder (-) het niveau.", "Give a distance above (+) or below (-) the level.").to_string());
            return;
        }
        self.copy_level_to(from + distance / 1000.0);
    }

    /// Copies the picked level to `elevation` (metres): one step to take back. The copy is the
    /// level picked then.
    pub fn copy_level_to(&mut self, elevation: f64) {
        let Some(path) = self.picked_level_now().map(|l| l.path.clone()) else { return };
        let word = crate::app::generated_language().text("kopie", "copy");
        match self.document.copy_level(&path, elevation, word) {
            Ok(index) => {
                self.modeller.touched = true;
                if let Some(new) = self.document.levels().get(index).map(|l| l.path.clone()) {
                    self.level_added(&new);
                    self.pick_level(Some(Arc::from(new.as_str())));
                }
            }
            Err(_) => self.status = Status::Error(crate::app::generated_language().text("Het niveau kan daar niet gekopieerd worden.", "The level cannot be copied there.").to_string()),
        }
    }

    /// Enter in the field of a copy: the distance typed (millimetres; a comma or a point for the
    /// decimals).
    pub fn apply_level_copy(&mut self) {
        let Some(typed) = self.level_copy.clone() else { return };
        match crate::document::typed_number(&typed) {
            Some(distance) => self.copy_level_by(distance),
            None => self.status = Status::Error(crate::app::generated_language().text("De afstand is geen getal.", "The distance is not a number.").to_string()),
        }
    }

    /// The picked level was removed, or the view changed: nothing is picked.
    pub fn let_go_level(&mut self) {
        self.picked_level = None;
        self.level_copy = None;
    }

    /// The right pane for the level picked on the view shown: its name and elevation, its NAP
    /// height, and what can be done with it.
    pub fn level_properties(&self, p: Palette, l: Language) -> Option<Element<'static, Message>> {
        let level = self.picked_level_now().filter(|_| self.annotates)?;
        let hint = |line: &'static str| text(line).size(12).color(p.text_secondary);
        let tool = |label: &'static str, on: bool, message: Message| -> Element<'static, Message> {
            button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(message).into()
        };
        let field = |name: &str, hint: &str, value: &str, typed: Box<dyn Fn(String) -> Message>, done: Message| -> Element<'static, Message> {
            w::text_field_named(p.look, name, hint, value, Some(typed), Some(done), w::Density::Compact, None)
        };
        let mut rows = column![].spacing(6);
        rows = rows.push(text(level.name.clone()).size(13).font(crate::app::FONT_BOLD));
        // the heights it has: against the project zero, and against NAP where the project knows it
        let peil = bim_core::nap::level_label(level.elevation, None, LevelBasis::Peil);
        rows = rows.push(text(format!("{}  {peil}", l.text("Peil", "Level"))).size(12));
        match self.document.reference_height() {
            Some(zero) => rows = rows.push(text(format!("{}  {}", l.text("NAP-maat", "NAP height"), bim_core::nap::level_label(level.elevation, Some(zero), LevelBasis::Nap))).size(12)),
            None => rows = rows.push(hint(l.text("NAP-maat onbekend: geef in het tabblad Niveaus de hoogte van het nulpeil boven NAP.", "NAP height unknown: give the height of the project zero above NAP in the Levels tab."))),
        }
        if let Some(form) = self.modeller.level_edit.as_ref().filter(|f| f.level == level.path) {
            let send = |m: crate::app::kinds::modeller::levels::LevelEditMessage| Message::LevelEdit(m);
            use crate::app::kinds::modeller::levels::LevelEditMessage as M;
            rows = rows.push(hint(l.text("Naam", "Name")));
            rows = rows.push(field(l.text("Naam", "Name"), "", &form.name, Box::new(move |s| send(M::Name(s))), send(M::Apply)));
            rows = rows.push(hint(l.text("Hoogte (m)", "Elevation (m)")));
            rows = rows.push(field(l.text("Hoogte (m)", "Elevation (m)"), "0.000", &form.elevation, Box::new(move |s| send(M::Elevation(s))), send(M::Apply)));
            if let Some(error) = form.error {
                use crate::app::kinds::modeller::levels::LevelEditError as E;
                let why = match error {
                    E::Level(crate::document::LevelError::EmptyName) => l.text("Geef het niveau een naam.", "Give the level a name.").to_string(),
                    E::Level(crate::document::LevelError::DuplicateName) => l.text("Er is al een niveau met deze naam.", "A level with this name exists.").to_string(),
                    E::Level(crate::document::LevelError::BadElevation) => l.text("De hoogte is geen getal.", "The elevation is not a number.").to_string(),
                    E::Element(refusal) => format!("{} {}", l.text("Een element van dit niveau kan daar niet staan:", "An element of this level cannot stand there:"), l.translate(refusal.reason())),
                };
                rows = rows.push(text(why).size(11).color(if p.dark { iced::Color::from_rgb8(0xF8, 0x71, 0x71) } else { iced::Color::from_rgb8(0xDC, 0x26, 0x26) }));
            }
            rows = rows.push(tool(l.text("Toepassen", "Apply"), false, send(M::Apply)));
        }
        if let Some([lo, hi]) = level.area.or_else(|| self.usual_level_area()) {
            rows = rows.push(text(format!("{}  {:.0} × {:.0} mm", l.text("Gebied", "Area"), (hi[0] - lo[0]) * 1000.0, (hi[1] - lo[1]) * 1000.0)).size(12));
        }
        if level.area.is_some() {
            rows = rows.push(tool(l.text("Gebied volgt het gebouw", "Area follows the building"), false, Message::LevelAreaReset(Arc::from(level.path.as_str()))));
        } else if self.shown_view().is_some() {
            rows = rows.push(hint(l.text("Sleep de grepen links en rechts om de lijn langer of korter te maken.", "Drag the grips left and right to make the line longer or shorter.")));
        }
        let mut actions: Vec<Element<'static, Message>> = vec![tool(l.text("Kopiëren (CO)", "Copy (CO)"), self.level_copy.is_some(), Message::Transform(crate::app::kinds::modeller::transform::TransformKind::Copy))];
        if level.added {
            actions.push(tool(l.text("Niveau verwijderen", "Remove level"), false, Message::RemoveLevel(Arc::from(level.path.as_str()))));
        }
        rows = rows.push(Row::with_children(actions).spacing(4).wrap());
        if let Some(typed) = &self.level_copy {
            rows = rows.push(hint(l.text(
                "Klik de hoogte van de kopie in de tekening, of typ de afstand in mm (negatief: eronder) en druk Enter. Esc stopt.",
                "Click the height of the copy in the drawing, or type the distance in mm (negative: below) and press Enter. Esc stops.",
            )));
            rows = rows.push(field(l.text("Afstand (mm)", "Distance (mm)"), "3000", typed, Box::new(Message::LevelCopyText), Message::LevelCopyApply));
        } else if !level.added {
            rows = rows.push(hint(l.text("Een niveau van het model kan hier niet worden verwijderd.", "A level of the model cannot be removed here.")));
        }
        Some(rows.into())
    }

    /// The choice of the basis a spot elevation says its height on, as buttons: the project zero,
    /// NAP or both; `chosen` is the basis in use, `message` makes the message of a choice.
    pub(crate) fn spot_basis_choice(&self, p: Palette, l: Language, chosen: LevelBasis, message: impl Fn(LevelBasis) -> Message) -> Element<'static, Message> {
        let one = |label: &'static str, basis: LevelBasis| -> Element<'static, Message> {
            button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(chosen == basis, s)).on_press(message(basis)).into()
        };
        let mut rows = column![].spacing(4);
        rows = rows.push(Row::with_children(vec![
            one(l.text("Peil", "Level"), LevelBasis::Peil),
            one("NAP", LevelBasis::Nap),
            one(l.text("Peil en NAP", "Level and NAP"), LevelBasis::Both),
        ]).spacing(4).wrap());
        if self.document.reference_height().is_none() && chosen != LevelBasis::Peil {
            rows = rows.push(text(l.text("NAP is onbekend: geef in het tabblad Niveaus de hoogte van het nulpeil boven NAP.", "NAP is unknown: give the height of the project zero above NAP in the Levels tab.")).size(12).color(p.text_secondary));
        }
        rows.into()
    }
}

impl ViewMarks {
    /// The grips of the level picked: its path, whether it is the right one, and where it is on
    /// screen.
    pub fn level_grips(&self, screen: &Screen) -> Vec<(Arc<str>, bool, Point)> {
        let Some(name) = self.picked_level.as_deref().filter(|_| !self.busy() && !self.transforming) else { return Vec::new() };
        let Some((path, _, a, b)) = self.level_hits.iter().find(|(_, label, ..)| label.split("  ").next() == Some(name)) else { return Vec::new() };
        let path: Arc<str> = Arc::from(path.as_str());
        [(*a, a[0] > b[0]), (*b, b[0] >= a[0])].into_iter().filter_map(|(at, right)| Some((path.clone(), right, self.px(screen, at)?))).collect()
    }

    /// How far along the section the end of a level dragged to `p` comes: straight over or under
    /// the end of another level when it is near that, else on whole centimetres.
    pub(crate) fn level_end_at(&self, screen: &Screen, p: Point) -> Option<f64> {
        let u = self.at(screen, p)?[0];
        let others = self.level_hits.iter().filter(|(_, label, ..)| label.split("  ").next() != self.picked_level.as_deref()).flat_map(|(_, _, a, b)| [*a, *b]);
        let near = others.filter_map(|q| Some((q[0], (self.px(screen, q)?.x - p.x).abs()))).filter(|(_, d)| *d <= 10.0).min_by(|a, b| a.1.total_cmp(&b.1));
        Some(near.map_or((u * 100.0).round() / 100.0, |(u, _)| u))
    }

    /// The name of the grid line whose bubble or line, as the view on paper draws it, is within
    /// `reach` pixels of the pointer.
    pub(crate) fn grid_at(&self, screen: &Screen, pointer: Point, reach: f32) -> Option<String> {
        self.grid_near(screen, pointer, reach).map(|(name, _)| name)
    }

    /// [`Self::grid_at`] and how many pixels off it is.
    fn grid_near(&self, screen: &Screen, pointer: Point, reach: f32) -> Option<(String, f32)> {
        if let Some(own) = &self.own {
            return own.runs.iter()
                .filter(|r| r.level.is_none())
                .filter_map(|r| {
                    let on_head = self.run_heads(screen, r).into_iter().any(|(_, c, radius)| c.distance(pointer) <= radius.max(reach));
                    Some((&r.name, if on_head { 0.0 } else { near(self.px(screen, r.ends[0])?, self.px(screen, r.ends[1])?, pointer) }))
                })
                .filter(|(_, d)| *d <= reach)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(name, d)| (name.clone(), d));
        }
        self.datums
            .iter()
            .filter(|d| d.level.is_none())
            .filter_map(|d| {
                let line = d.extended(crate::annotations::GRID_EXTENSION as f64).into_iter().map(|q| self.px(screen, q)).collect::<Option<Vec<Point>>>()?;
                let per_mm = self.paper(screen, d.a) / 1000.0;
                let radius = crate::annotations::grid_label_radius(4.0 * per_mm, crate::kept_canvas::text_size(2.5 * per_mm / 0.72).0, &d.name);
                let heads = super::marks::bubble_places(&line, radius)?;
                let on_head = heads.into_iter().zip(d.bare).any(|(c, bare)| !bare && c.distance(pointer) <= radius.max(reach));
                Some((&d.name, if on_head { 0.0 } else { line.windows(2).map(|w| near(w[0], w[1], pointer)).fold(f32::INFINITY, f32::min) }))
            })
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(name, d)| (name.clone(), d))
    }

    /// The level whose line, or whose text past its end, is under the pointer: its path. None where
    /// a grid line drawn here is nearer: that one is meant.
    pub(crate) fn level_at(&self, screen: &Screen, pointer: Point) -> Option<Arc<str>> {
        self.level_hits
            .iter()
            .filter_map(|(path, said, a, b)| {
                let (pa, pb) = (self.px(screen, *a)?, self.px(screen, *b)?);
                let line = near(pa, pb, pointer);
                // what it says stands past its right end
                let end = if pa.x >= pb.x { pa } else { pb };
                let per_mm = self.paper(screen, *a) / 1000.0;
                let (from, to) = (end.x, end.x + (1.5 + LETTER_MM * said.chars().count() as f32) * per_mm);
                let on_text = pointer.x >= from && pointer.x <= to && (pointer.y - end.y).abs() <= (2.0 * per_mm).max(super::marks::PICK);
                Some((path, if on_text { 0.0 } else { line }))
            })
            .filter(|(_, d)| *d <= LEVEL_PICK)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, d)| self.own.is_none() || self.grid_near(screen, pointer, LEVEL_PICK).is_none_or(|(_, g)| g >= *d))
            .map(|(path, _)| Arc::from(path.as_str()))
    }
}
