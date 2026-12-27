//! Elements between levels: a wall, a standing system and a column stand on their level (the
//! element's `level`) and reach either a height of their own or a level above, with an offset
//! (the element's `top`, see `bim_core::Top`).
//!
//! The shape keeps the absolute geometry; it is worked out again from the levels whenever one
//! moves or a top changes: a wall's or a system's height, a column's upper end. Moving a level
//! moves what stands on it and stretches what reaches up to it; what cannot be made so (a top at
//! or below its base) is refused and nothing changes. Removing a level frees the tops that reach
//! it, each keeping its height.

use crate::ext::modeller::*;
use crate::transform::TransformExt as _;
use crate::app::{App, Message};
use crate::theme::Palette;
use bim_core::element::PlanarForm;
use bim_core::{ElementId, PlanarDef, Refusal, Shape, Top};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{column, row, text, text_input};
use iced::{Center, Element as Widget, Length};
use openaec_ui::Language;

/// A member is a column when its ends lie this near above each other in plan (metres).
const UPRIGHT: f64 = 1e-6;

/// Whether an element of `shape` can reach a level with its top: a wall, a standing system, a
/// column.
pub(crate) fn has_top(shape: &Shape) -> bool {
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }) => true,
        Shape::System(s) => !s.lies(),
        Shape::Linear(l) => (l.end - l.start).truncate().length() <= UPRIGHT && l.end.z != l.start.z,
        _ => false,
    }
}

/// Where `shape` stands and how high its top is: (base, top), in its own coordinates.
pub fn base_and_top(shape: &Shape) -> Option<(f64, f64)> {
    if !has_top(shape) {
        return None;
    }
    match shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { base, height, .. }, .. }) => Some((*base, base + height)),
        Shape::System(s) => Some((s.base, s.base + s.height)),
        Shape::Linear(l) => Some((l.start.z.min(l.end.z), l.start.z.max(l.end.z))),
        _ => None,
    }
}

/// `shape` with its top at height `z`, its base where it was; a top at or below the base is
/// refused. `None` for a shape that has no top.
pub(crate) fn topped(shape: &Shape, z: f64) -> Option<Result<Shape, Refusal>> {
    let (base, _) = base_and_top(shape)?;
    if z - base <= bim_core::LINEAR_TOLERANCE {
        return Some(Err(Refusal::NotPositive));
    }
    let mut shape = shape.clone();
    match &mut shape {
        Shape::Planar(PlanarDef { form: PlanarForm::Wall { height, .. }, .. }) => *height = z - base,
        Shape::System(s) => *s = s.on_face(s.start, s.end, s.base, z - base),
        Shape::Linear(l) => {
            if l.end.z >= l.start.z {
                l.end.z = z;
            } else {
                l.start.z = z;
            }
        }
        _ => {}
    }
    Some(Ok(shape))
}

/// Gives every element of `model` that reaches a level the top that level says (`elevation`: a
/// level's height by its path; a level that is gone leaves its elements as they are). Returns
/// the elements that changed; the first one the kernel cannot make so is the refusal.
pub(crate) fn fit_tops(model: &mut bim_core::Model, elevation: &dyn Fn(&str) -> Option<f64>) -> Result<Vec<ElementId>, Refusal> {
    let grid = model.grid;
    let reaching: Vec<bim_core::Element> = model.iter().filter(|e| e.top.is_some()).cloned().collect();
    let mut changed = Vec::new();
    for e in reaching {
        let Some(top) = &e.top else { continue };
        let Some(z) = elevation(&top.level).map(|z| z + top.offset) else { continue };
        let shape = e.shape_in_project(&grid);
        let Some(fitted) = topped(&shape, z) else { continue };
        let fitted = fitted?;
        if fitted != shape {
            model.replace(e.reshaped(&grid, fitted))?;
            changed.push(e.id);
        }
    }
    Ok(changed)
}

#[easy_ext::ext(TopsExt)]
pub impl App {
    /// Gives element `id` the top `top` (`None`: a height of its own, the one it has): its shape
    /// follows. When the kernel cannot make it so, nothing changes.
    fn set_top(&mut self, id: ElementId, top: Option<Top>) -> Result<(), Refusal> {
        let mut model = self.modeller.model.clone();
        let mut element = model.get(id).cloned().ok_or(Refusal::Missing)?;
        if top.is_some() && !has_top(&element.shape) {
            return Err(Refusal::NotPositive);
        }
        element.top = top;
        model.replace(element)?;
        fit_tops(&mut model, &|path| self.document.level(path).map(|l| l.elevation))?;
        self.modeller.model = model;
        self.joins_follow(&[id]);
        self.show_modelled();
        self.select_modelled(id);
        Ok(())
    }

    /// Puts element `id` on the level at `path`: it stands as far above that level as it stood
    /// above its own, and a top that reaches a level stays there. One without a level gets this
    /// one and stays where it is. When the kernel cannot make it so, nothing changes.
    fn set_base_level(&mut self, id: ElementId, path: &str) -> Result<(), Refusal> {
        let Some(element) = self.modeller.model.get(id).cloned() else { return Ok(()) };
        let Some(to) = self.document.level(path).map(|l| l.elevation) else { return Ok(()) };
        if element.level.as_deref() == Some(path) {
            return Ok(());
        }
        let from = element.level.as_deref().and_then(|own| self.document.level(own)).map_or(to, |l| l.elevation);
        let before = self.modeller.model.clone();
        let result = self.lift_to_level(&element, path, to - from);
        if result.is_err() {
            self.modeller.model = before;
        }
        self.show_modelled();
        self.select_modelled(id);
        result
    }

    /// Moves `element` up by `dz`, with what is cast into it and joined to it, and puts it and
    /// what stands in it (its doors and windows) on the level at `path`.
    fn lift_to_level(&mut self, element: &bim_core::Element, path: &str, dz: f64) -> Result<(), Refusal> {
        let id = element.id;
        // (a door moved alone would close its opening here: the wall and its doors go at once)
        let same = |part: &ElementId| self.modeller.model.get(*part).is_some_and(|e| e.level == element.level);
        let standing: Vec<ElementId> = self.modeller.model.standing_in(id).into_iter().filter(same).collect();
        let cast: Vec<ElementId> = self.modeller.model.cast_ins_of(id).into_iter().filter(same).collect();
        let lifted: Vec<ElementId> = std::iter::once(id).chain(standing).collect();
        if dz != 0.0 && self.transform_elements(&lifted, &crate::transform::Map::Shift(glam::DVec3::Z * dz), false).is_empty() {
            return Err(self.modeller.refusal.take().unwrap_or(Refusal::NotPositive));
        }
        for part in lifted.into_iter().chain(cast) {
            let Some(mut e) = self.modeller.model.get(part).cloned() else { continue };
            e.level = Some(path.to_string());
            self.modeller.model.replace(e)?;
        }
        let moved = fit_tops(&mut self.modeller.model, &|path| self.document.level(path).map(|l| l.elevation))?;
        self.joins_follow(&moved);
        Ok(())
    }

    /// A level is gone: the elements that reached it keep their height as their own.
    fn free_tops_of(&mut self, level: &str) {
        let reaching: Vec<bim_core::Element> = self.modeller.model.iter().filter(|e| e.top.as_ref().is_some_and(|t| t.level == level)).cloned().collect();
        for mut e in reaching {
            e.top = None;
            let _ = self.modeller.model.replace(e);
        }
    }
}

/// What a top can be in the properties' list: free (no level), or a level by its name.
#[derive(Debug, Clone, PartialEq)]
pub struct TopChoice {
    pub level: Option<String>,
    pub name: String,
}

impl std::fmt::Display for TopChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

pub use crate::app::kinds::modeller::tops::TopMessage;

#[easy_ext::ext(TopsExt2)]
pub impl App {
    /// The level above the one at `level` (its path): the next one up, if there is one.
    fn level_above(&self, level: Option<&str>) -> Option<String> {
        let base = self.document.level(level?)?.elevation;
        self.document.levels().iter().find(|l| l.elevation > base + 0.1).map(|l| l.path.clone())
    }

    /// The tops element `e` can take, for the properties' list: free, then the levels above its
    /// base. Nothing for an element that has no top to set.
    fn top_choices(&self, e: &bim_core::Element, l: Language) -> Vec<TopChoice> {
        let Some((base, _)) = base_and_top(&e.shape_in_project(&self.modeller.model.grid)) else { return Vec::new() };
        let free = TopChoice { level: None, name: l.text("Vrij", "Free").to_string() };
        let above = self.document.levels().iter().filter(|level| level.elevation > base + bim_core::LINEAR_TOLERANCE).map(|level| TopChoice { level: Some(level.path.clone()), name: level.name.clone() });
        std::iter::once(free).chain(above).collect()
    }

    /// A message of the properties' rows of a top, for the element selected.
    fn top_message(&mut self, message: TopMessage) {
        let Some(e) = self.defined().cloned() else { return };
        self.modeller.refusal = None;
        let result = match message {
            TopMessage::Base(level) => self.set_base_level(e.id, &level),
            TopMessage::Level(level) => {
                self.modeller.top_offset = None;
                self.set_top(e.id, level.map(|level| Top { level, offset: 0.0 }))
            }
            TopMessage::Offset(typed) => {
                let offset = crate::document::parse_elevation(typed.trim());
                self.modeller.top_offset = Some((e.id, typed));
                match (offset, e.top) {
                    (Some(offset), Some(top)) => self.set_top(e.id, Some(Top { offset, ..top })),
                    _ => Ok(()),
                }
            }
            TopMessage::OffsetDone => {
                self.modeller.top_offset = None;
                Ok(())
            }
        };
        if let Err(refusal) = result {
            self.modeller.refusal = Some(refusal);
        }
    }

    /// The level the element stands on, to choose; none for a connection, which goes with what
    /// it connects, and in a model without levels.
    fn base_level_row(&self, e: &bim_core::Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let levels = self.document.levels();
        if levels.is_empty() || matches!(e.shape, Shape::Connection(_)) {
            return None;
        }
        let choices: Vec<TopChoice> = levels.iter().map(|level| TopChoice { level: Some(level.path.clone()), name: level.name.clone() }).collect();
        let picked = choices.iter().find(|c| c.level == e.level).cloned();
        let name = l.text("Basisniveau", "Base level");
        let list = pick_list(choices, picked, |c: TopChoice| Message::Top(TopMessage::Base(c.level.unwrap_or_default())))
            .placeholder(l.text("geen", "none")).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
        let label = text(name.to_string()).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2));
        Some(row![label, list].spacing(8).align_y(Center).into())
    }

    /// The rows of an element between levels in the properties: how far above its base level
    /// it stands, the level its top reaches (to choose) and the offset above that (to type).
    /// `None` for an element that has no top to set.
    fn top_rows(&self, e: &bim_core::Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let choices = self.top_choices(e, l);
        let (base, _) = base_and_top(&e.shape_in_project(&self.modeller.model.grid))?;
        let level = e.level.as_deref().and_then(|path| self.document.level(path));
        let label = |s: &str| text(s.to_string()).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2));
        let mut rows = column![
            crate::app::prop_row(p, l.text("Basis boven niveau", "Base above level").to_string(), level.map_or_else(String::new, |v| format!("{} mm", crate::element_props::shown_mm(&format!("{:.4}", base - v.elevation))))),
        ]
        .spacing(5);
        let picked = choices.iter().find(|c| c.level.as_deref() == e.top.as_ref().map(|t| t.level.as_str())).cloned();
        let list = pick_list(choices, picked, |c: TopChoice| Message::Top(TopMessage::Level(c.level))).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
        rows = rows.push(row![label(l.text("Bovenkant", "Top")), list].spacing(8).align_y(Center));
        if let Some(top) = &e.top {
            let typed = self.modeller.top_offset.as_ref().filter(|(id, _)| *id == e.id).map_or_else(|| format!("{:.4}", top.offset), |(_, typed)| typed.clone());
            let typed = crate::element_props::shown_mm(&typed);
            let input = text_input("0", &typed).on_input(|typed| Message::Top(TopMessage::Offset(crate::element_props::typed_mm(&typed)))).on_submit(Message::Top(TopMessage::OffsetDone)).size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(row![label(l.text("Boven dat niveau (mm)", "Above that level (mm)")), input].spacing(8).align_y(Center));
        }
        Some(rows.into())
    }
}
