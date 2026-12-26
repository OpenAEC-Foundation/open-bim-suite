//! Picking, deleting, thinning out, moving and scaling the points of the cloud shown.
//!
//! The behaviour follows the point cloud application of the same owner: a rectangle dragged over
//! the view picks every point inside it (wherever it lies in depth), the picked points show in
//! colour, Delete takes them out, Move and Scale change them (all points when none is picked),
//! and Undo and Redo go back and forward through the last steps. Here the points are those the
//! 3D view draws; the file is not touched.

use crate::app::widgets::generated_language;
use crate::app::{App, Status};
use crate::cloud_color::CloudColor;
use crate::cloud_edit::{self, Kind, Selection};
use crate::{Event, Pick, PointcloudExt, Typed};
use glam::{Vec2, Vec3};
use iced::widget::{column, row};
use iced::{Element, Length};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
use openaec_ui::design::Look;
use openaec_ui::Language;

use crate::app::Message;
use crate::cloud_edit::classes;

/// The screen position of a scene point as the camera sees it, in viewport pixels of a viewport
/// of `size`: `None` behind the eye or beyond the far plane.
pub fn on_screen(view_proj: glam::Mat4, size: (f32, f32), p: [f32; 3]) -> Option<[f32; 2]> {
    let c = view_proj * Vec3::from(p).extend(1.0);
    if c.w <= 1e-6 {
        return None;
    }
    let depth = c.z / c.w;
    (0.0..=1.0).contains(&depth).then(|| [(c.x / c.w + 1.0) * 0.5 * size.0, (1.0 - c.y / c.w) * 0.5 * size.1])
}

/// The points are thinned out to this distance until another is typed, in millimetres.
pub const SPACING: &str = "20";

/// A number typed the Dutch or the English way.
pub fn number(text: &str) -> Option<f32> {
    crate::document::typed_number(text).map(|v| v as f32).filter(|v| v.is_finite())
}

#[easy_ext::ext(PointsExt)]
pub impl App {
    /// The rectangle `from`..`to` (viewport pixels of a viewport of width × height) is dragged:
    /// drawn while it grows, and picks when it is done. A pick replaces what was picked, with
    /// `add` (Shift) it joins it. The points picked are the ones of the layers that are shown
    /// and not cut away by the section.
    fn pick_points_box(&mut self, from: Vec2, to: Vec2, (width, height): (f32, f32), done: bool, add: bool) {
        self.box_select = (!done).then_some((from, to));
        if !done {
            return;
        }
        let Some(scene) = self.model.clone() else { return };
        let (width, height) = (width.max(1.0), height.max(1.0));
        let matrix = self.model_matrix();
        let view_proj = self.camera.view_proj(width / height) * matrix;
        let (shown, visible) = (self.shown(), self.visible.clone());
        let found = Selection::in_box(
            &scene.layers,
            |l, p| {
                if !visible.get(l).copied().unwrap_or(true) || !shown(matrix.transform_point3(Vec3::from(p))) {
                    return None;
                }
                on_screen(view_proj, (width, height), p)
            },
            from.to_array(),
            to.to_array(),
        );
        self.pick_points(found, add);
    }

    /// `found` is picked, in place of what was picked or (`add`) beside it. The picked points
    /// show in colour, in the colours the file stores them: another way of colouring is
    /// switched off for it.
    fn pick_points(&mut self, found: Selection, add: bool) -> usize {
        let stored = self.cloud_color != CloudColor::Stored && !found.is_empty();
        if stored {
            self.cloud_color = CloudColor::Stored;
        }
        let count = self
            .edit_cloud(|layers, points| {
                std::mem::take(&mut points.painted).restore(layers);
                let mut picked = if add { std::mem::take(&mut points.picked) } else { Selection::default() };
                picked.union(&found);
                points.painted = picked.paint(layers, crate::PICKED);
                let count = picked.len();
                points.picked = picked;
                count
            })
            .unwrap_or(0);
        let l = generated_language();
        self.status = Status::Loaded(l.text("{n} punten gekozen", "{n} points picked").replace("{n}", &crate::grouped(count as u64)));
        count
    }

    /// Takes the picked points out, moves them or scales them (`step`), the points as they were
    /// back in colour before and the picked ones in colour again after.
    fn change_points(&mut self, step: impl FnOnce(&mut cloud_edit::Edits, &mut [crate::model::Layer], &Selection) -> usize, keeps_pick: bool) -> usize {
        self.edit_cloud(|layers, points| {
            std::mem::take(&mut points.painted).restore(layers);
            // without a pick, the whole cloud is what changes
            let target = if points.picked.is_empty() { Selection::of_cloud(&*layers) } else { points.picked.clone() };
            let count = step(&mut points.edits, layers, &target);
            if count > 0 && !keeps_pick {
                points.picked = Selection::default();
            } else if !points.picked.is_empty() {
                points.painted = points.picked.paint(layers, crate::PICKED);
            }
            count
        })
        .unwrap_or(0)
    }

    /// What the editing events do. Nothing happens without a cloud shown.
    fn points_event(&mut self, event: Event) {
        let l = generated_language();
        let said = |text: String| Status::Loaded(text);
        match event {
            Event::Picking => {
                self.cloud.points.picking = !self.cloud.points.picking;
                if !self.cloud.points.picking {
                    self.box_select = None;
                }
            }
            Event::Pick(what) => {
                let found = match (&what, &self.model) {
                    (Pick::Class(class), Some(scene)) => Selection::of_class(&scene.layers, class),
                    (Pick::All, Some(scene)) => Selection::of_cloud(&scene.layers),
                    _ => Selection::default(),
                };
                self.pick_points(found, false);
            }
            Event::Delete => {
                if self.cloud.points.picked.is_empty() {
                    return;
                }
                let n = self.change_points(|edits, layers, target| edits.delete(layers, target), false);
                if n > 0 {
                    self.status = said(l.text("{n} punten verwijderd", "{n} points deleted").replace("{n}", &crate::grouped(n as u64)));
                }
            }
            Event::Thin => {
                let typed = &self.cloud.points.spacing;
                let Some(spacing) = number(if typed.trim().is_empty() { SPACING } else { typed }).filter(|s| *s > 0.0) else { return };
                let n = self.change_points(|edits, layers, target| edits.thin(layers, target, spacing / 1000.0), false);
                self.status = said(l.text("{n} punten weg bij het uitdunnen", "{n} points gone in thinning out").replace("{n}", &crate::grouped(n as u64)));
            }
            Event::Type(field, value) => match field {
                Typed::Spacing => self.cloud.points.spacing = value,
                Typed::Shift(axis) => self.cloud.points.shift[axis.min(2)] = value,
                Typed::Factor => self.cloud.points.factor = value,
                Typed::Pixel => self.cloud.ortho_pixel = value,
            },
            Event::Shift => {
                let by = [0, 1, 2].map(|k| number(&self.cloud.points.shift[k]).unwrap_or(0.0));
                if by == [0.0; 3] {
                    return;
                }
                let n = self.change_points(|edits, layers, target| edits.shift(layers, target, by), true);
                if n > 0 {
                    self.status = said(l.text("{n} punten verplaatst", "{n} points moved").replace("{n}", &crate::grouped(n as u64)));
                }
            }
            Event::Scale => {
                let Some(factor) = number(&self.cloud.points.factor).filter(|f| *f > 0.0 && *f != 1.0) else { return };
                let n = self.change_points(
                    |edits, layers, target| match target.centre(layers) {
                        Some(about) => edits.scale(layers, target, about, factor),
                        None => 0,
                    },
                    true,
                );
                if n > 0 {
                    self.status = said(l.text("{n} punten geschaald", "{n} points scaled").replace("{n}", &crate::grouped(n as u64)));
                }
            }
            _ => {}
        }
    }

    /// How many points are picked, and what the last step was.
    fn points_summary(&self) -> (usize, Option<Kind>) {
        (self.cloud.points.picked.len(), self.cloud.points.edits.last())
    }

    /// The editing of points in the right pane: pick (a drag over the view, a class or scan, all),
    /// delete, move and scale.
    fn points_card(&self, look: Look, l: Language) -> Element<'_, Message> {
        let go = |e: Event| Message::Pointcloud(e);
        let points = &self.cloud.points;
        let (picked, last) = self.points_summary();
        let open = self.cloud_file().is_some();
        let mut card = column![w::mono_label(look, l.text("Punten", "Points"))].spacing(6);
        let picking = if points.picking { K::Secondary } else { K::Quiet };
        card = card.push(
            row![
                w::button(look, l.text("Kader slepen", "Drag a box"), picking, D::Compact, None, open.then(|| go(Event::Picking))),
                w::button(look, l.text("Alles", "All"), K::Quiet, D::Compact, None, open.then(|| go(Event::Pick(Pick::All)))),
                w::button(look, l.text("Niets", "None"), K::Quiet, D::Compact, None, (picked > 0).then(|| go(Event::Pick(Pick::None)))),
            ]
            .spacing(4),
        );
        card = card.push(w::secondary(
            look,
            if points.picking {
                l.text("Sleep in de 3D-weergave een kader om de punten erin te kiezen; Shift voegt toe. Middelste knop pant, Shift + middelste knop draait.", "Drag a box in the 3D view to pick the points in it; Shift adds. Middle drag pans, Shift + middle drag orbits.")
            } else {
                l.text("Zet Kader slepen aan om punten te kiezen.", "Switch on Drag a box to pick points.")
            },
        ));
        // by class or by scan
        if let Some(scene) = &self.model {
            let found = classes(&scene.layers);
            if found.len() > 1 {
                let mut list = column![w::secondary(look, l.text("Kies per klasse of scan", "Pick by class or scan"))].spacing(2);
                for (name, count) in found.into_iter().take(12) {
                    let label = format!("{name} ({})", crate::grouped(count as u64));
                    let press = go(Event::Pick(Pick::Class(name)));
                    list = list.push(
                        iced::widget::button(iced::widget::text(label).size(look.text.body))
                            .padding([3, 8])
                            .width(Length::Fill)
                            .style(move |_, status| w::button_style(look, K::Quiet, status))
                            .on_press(press),
                    );
                }
                card = card.push(list);
            }
        }
        let picked_text = if picked > 0 {
            l.text("{n} punten gekozen", "{n} points picked").replace("{n}", &crate::grouped(picked as u64))
        } else {
            l.text("Geen punten gekozen: uitdunnen, verplaatsen en schalen gaan over de hele wolk.", "No points picked: thinning out, moving and scaling cover the whole cloud.").to_string()
        };
        card = card.push(w::secondary(look, picked_text));
        card = card.push(w::button(look, l.text("Gekozen punten verwijderen", "Delete the picked points"), K::Danger, D::Compact, None, (picked > 0).then(|| go(Event::Delete))));
        // one point left in every so many millimetres
        card = card
            .push(w::property_row(
                look,
                l.text("Afstand tussen punten (mm)", "Distance between points (mm)"),
                w::text_field(look, SPACING, &points.spacing, Some(move |t: String| go(Event::Type(Typed::Spacing, t))), D::Compact, None),
            ))
            .push(w::button(look, l.text("Punten uitdunnen", "Thin out points"), K::Secondary, D::Compact, None, open.then(|| go(Event::Thin))));
        // move and scale
        let field = |axis: usize, name: &'static str| {
            w::property_row(look, name, w::text_field(look, "0", &points.shift[axis], Some(move |t: String| go(Event::Type(Typed::Shift(axis), t))), D::Compact, None))
        };
        card = card
            .push(field(0, l.text("Verplaatsen over X (m)", "Move along X (m)")))
            .push(field(1, l.text("Verplaatsen over Y (m)", "Move along Y (m)")))
            .push(field(2, l.text("Verplaatsen over Z (m)", "Move along Z (m)")))
            .push(w::button(look, l.text("Punten verplaatsen", "Move points"), K::Secondary, D::Compact, None, open.then(|| go(Event::Shift))))
            .push(w::property_row(
                look,
                l.text("Schalen met factor", "Scale by factor"),
                w::text_field(look, "1", &points.factor, Some(move |t: String| go(Event::Type(Typed::Factor, t))), D::Compact, None),
            ))
            .push(w::button(look, l.text("Punten schalen", "Scale points"), K::Secondary, D::Compact, None, open.then(|| go(Event::Scale))));
        let note = match last {
            Some(Kind::Delete) => l.text("Laatste stap: punten verwijderd. Ctrl+Z maakt hem ongedaan.", "Last step: points deleted. Ctrl+Z takes it back."),
            Some(Kind::Thin) => l.text("Laatste stap: punten uitgedund. Ctrl+Z maakt hem ongedaan.", "Last step: points thinned out. Ctrl+Z takes it back."),
            Some(Kind::Move) => l.text("Laatste stap: punten verplaatst. Ctrl+Z maakt hem ongedaan.", "Last step: points moved. Ctrl+Z takes it back."),
            Some(Kind::Scale) => l.text("Laatste stap: punten geschaald. Ctrl+Z maakt hem ongedaan.", "Last step: points scaled. Ctrl+Z takes it back."),
            Some(Kind::Align) => l.text("Laatste stap: wolk over een andere gelegd. Ctrl+Z maakt hem ongedaan.", "Last step: cloud laid over another. Ctrl+Z takes it back."),
            None => l.text("Ctrl+Z maakt de laatste acht stappen ongedaan. Het bestand blijft ongemoeid.", "Ctrl+Z takes back the last eight steps. The file is left as it is."),
        };
        card.push(w::secondary(look, note)).width(Length::Fill).into()
    }
}
