//! The pit a floor below the ground needs (see [`bim_core::excavation`]), among its properties:
//! the height of the ground, the room to work and the slope of the sides are typed once for all
//! floors.

use crate::app::kinds::modeller::excavation::{DigField, DigMessage, DigSizes};
use crate::app::{App, Message};
use crate::element_props::number;
use crate::theme::Palette;
use bim_core::excavation::{Dig, Pit};
use bim_core::{Element, PlanarDef, PlanarForm, Shape, SlabRole};
use iced::widget::{column, row, text, text_input};
use iced::{Center, Element as Widget, Length};
use openaec_ui::Language;

/// The pit a level floor needs with `dig`; none when it lies on or above the ground.
pub fn pit(e: &Element, grid: &bim_core::TileGrid, dig: Dig) -> Option<Pit> {
    if e.zone.is_some() || e.tilt.is_some() {
        return None;
    }
    let shape = e.shape_in_project(grid);
    let Shape::Planar(p @ PlanarDef { form: PlanarForm::Slab { outline, top, bulges, role: SlabRole::Floor, slope: None, .. }, .. }) = &shape else { return None };
    Pit::of(&bim_core::element::bowed(outline, bulges), top - p.total_thickness(), dig)
}

#[easy_ext::ext(ExcavationExt)]
pub impl App {
    fn dig(&self) -> Dig {
        let DigSizes(ground, room, batter) = self.modeller.dig;
        Dig { ground, room, batter }
    }

    fn dig_update(&mut self, message: DigMessage) {
        let (field, typed) = match message {
            DigMessage::Typed(field, typed) => {
                self.modeller.dig_typed = Some((field, typed));
                return;
            }
            DigMessage::Apply => match self.modeller.dig_typed.take() {
                Some(typed) => typed,
                None => return,
            },
        };
        let Some(v) = number(typed.trim()) else { return };
        match field {
            DigField::Ground => self.modeller.dig.0 = v,
            DigField::Room if (0.0..=20.0).contains(&v) => self.modeller.dig.1 = v,
            DigField::Batter if (0.0..=10.0).contains(&v) => self.modeller.dig.2 = v,
            _ => {}
        }
    }

    /// The pit of floor `e`: what is typed, and what comes out of the ground.
    fn dig_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let pit = pit(e, &self.modeller.model.grid, self.dig())?;
        let DigSizes(ground, room, batter) = self.modeller.dig;
        let mut rows = column![text(l.text("Ontgraving", "Excavation")).size(12).color(p.text_secondary)].spacing(5);
        for (field, label, value) in [
            (DigField::Ground, l.text("Maaiveld (m)", "Ground level (m)"), ground),
            (DigField::Room, l.text("Werkruimte (m)", "Room to work (m)"), room),
            (DigField::Batter, l.text("Talud (m per m hoogte)", "Batter (m per m of height)"), batter),
        ] {
            let shown = self.modeller.dig_typed.as_ref().filter(|(f, _)| *f == field).map_or_else(|| format!("{value}"), |(_, t)| t.clone());
            let input = text_input(label, &shown).on_input(move |t| Message::Dig(DigMessage::Typed(field, t))).on_submit(Message::Dig(DigMessage::Apply)).size(12).padding([2, 6]);
            let input = crate::app::common::view_props::said_field(input, label, &shown);
            rows = rows.push(row![text(label).size(12).color(p.text_secondary).width(Length::FillPortion(2)), iced::widget::container(input).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        }
        for (label, value) in [
            (l.text("Diepte", "Depth"), crate::document::metres_text(pit.depth, 2)),
            (l.text("Oppervlakte op maaiveld", "Area at ground level"), format!("{:.1} m²", pit.top)),
            (l.text("Grond eruit", "Ground dug out"), format!("{:.1} m³", pit.dug)),
            (l.text("Aanvulling", "Backfill"), format!("{:.1} m³", pit.back)),
        ] {
            rows = rows.push(row![text(label).size(12).color(p.text_secondary).width(Length::Fill), text(value).size(12).color(p.text)].spacing(8));
        }
        Some(rows.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    #[test]
    fn a_basement_floor_needs_a_pit_and_a_roof_does_not() {
        let grid = bim_core::TileGrid::default();
        let slab = |role: SlabRole, top: f64| {
            let outline = vec![DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(10.0, 6.0), DVec2::new(0.0, 6.0)];
            let form = PlanarForm::Slab { outline, holes: Vec::new(), top, bulges: Vec::new(), role, slope: None };
            Element::in_project(&grid, "Slab", None, Shape::Planar(PlanarDef { form, thickness: 0.3, openings: Vec::new(), build_up: None }))
        };
        let dig = Dig { ground: 0.0, room: 0.0, batter: 0.0 };
        assert!((pit(&slab(SlabRole::Floor, -2.7), &grid, dig).unwrap().dug - 180.0).abs() < 1e-9);
        assert!(pit(&slab(SlabRole::Floor, 3.0), &grid, dig).is_none() && pit(&slab(SlabRole::Roof, -2.7), &grid, dig).is_none());
    }
}
