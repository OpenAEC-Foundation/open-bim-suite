//! A dormer on a sloping roof (see [`bim_core::dormer`]): its sizes typed among the properties of
//! the roof, its place clicked. It becomes a front, two sides, a flat roof and a hole in the roof
//! below, together a group: elements like any other, so a window goes in its front as in a wall.

use crate::app::kinds::modeller::dormers::{DormerField, DormerMessage};
use crate::app::{generated_language, App, Message};
use crate::element_props::number;
use crate::ext::modeller::*;
use crate::theme::Palette;
use crate::ModelTool;
use bim_core::dormer::{Dormer, Plane, Sizes};
use bim_core::{BuildUpDef, Element, ElementId, PlanarDef, PlanarForm, Refusal, Shape, SlabRole, Slope};
use glam::DVec2;
use iced::widget::{column, row, text, text_input};
use iced::{Center, Element as Widget, Length};
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;

/// The sloping roof an element is: its outline, the height of its eave and its slope, in project
/// coordinates.
fn sloping(e: &Element, grid: &bim_core::TileGrid) -> Option<(Vec<DVec2>, f64, Slope)> {
    if e.tilt.is_some() || e.surface.is_some() {
        return None;
    }
    let Shape::Planar(PlanarDef { form: PlanarForm::Slab { outline, top, slope: Some(slope), bulges, .. }, .. }) = e.shape_in_project(grid) else { return None };
    (bulges.iter().all(|b| b.abs() < 1e-9) && slope.angle > 0.05).then_some((outline, top, slope))
}

#[easy_ext::ext(DormersExt)]
pub impl App {
    fn dormer_update(&mut self, message: DormerMessage) {
        let typed = match message {
            DormerMessage::Typed(field, t) => {
                self.modeller.dormer_typed = Some((field, t));
                return;
            }
            _ => self.modeller.dormer_typed.take(),
        };
        if let Some((field, v)) = typed.and_then(|(f, t)| Some((f, number(t.trim())?))).filter(|(_, v)| *v > 0.0 && *v < 30.0) {
            match field {
                DormerField::Width => self.modeller.dormer_size.0 = v,
                DormerField::Height => self.modeller.dormer_size.1 = v,
            }
        }
        if let DormerMessage::Place = message {
            let id = self.defined().filter(|e| sloping(e, &self.modeller.model.grid).is_some()).map(|e| e.id);
            let on = self.modeller.dormer_on.is_none();
            self.set_model_tool(None);
            if let Some(id) = id.filter(|_| on) {
                self.set_model_tool(Some((ModelTool::Void, "Dormer")));
                self.modeller.dormer_on = self.modeller.tool.map(|_| id);
            }
        }
    }

    /// A click while a dormer is placed on roof `id`: the middle of its front lies there.
    fn place_dormer(&mut self, id: ElementId, x: f32, y: f32, width: f32, height: f32) {
        let grid = self.modeller.model.grid;
        let Some((outline, top, slope)) = self.modeller.model.get(id).and_then(|e| sloping(e, &grid)) else { return };
        // where the ray meets the roof itself; in a plan that is straight below the click
        let (o, d) = self.ray_under(x, y, width, height);
        let (a, b) = (outline[slope.edge % outline.len()], outline[(slope.edge + 1) % outline.len()]);
        let area: f64 = (0..outline.len()).map(|i| outline[i].perp_dot(outline[(i + 1) % outline.len()])).sum();
        let into = (b - a).normalize().perp() * area.signum();
        let normal = (-into * slope.angle.sin()).extend(slope.angle.cos());
        let across = d.dot(normal);
        if across.abs() < 1e-9 {
            return;
        }
        let at = (o + d * ((a.extend(top) - o).dot(normal) / across)).truncate();
        let at = DVec2::new((at.x * 1e2).round() / 1e2, (at.y * 1e2).round() / 1e2);
        match self.make_dormer(id, at) {
            Ok(_) => self.modeller.refusal = None,
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Makes a dormer on roof `id` with the middle of its front at `at`: one step.
    fn make_dormer(&mut self, id: ElementId, at: DVec2) -> Result<Vec<ElementId>, Refusal> {
        let grid = self.modeller.model.grid;
        let roof = self.modeller.model.get(id).cloned().ok_or(Refusal::Missing)?;
        let (outline, top, slope) = sloping(&roof, &grid).ok_or(Refusal::Degenerate)?;
        let kind = |role: bim_library::Role| self.library.buildups_of(role).next().and_then(|b| BuildUpDef::from_library(&self.library, &b.id));
        let crate::app::kinds::modeller::dormers::DormerSize(width, height) = self.modeller.dormer_size;
        let (wall, cover) = (kind(bim_library::Role::Wall).filter(|b| b.thickness() < width / 5.0), kind(bim_library::Role::Roof).filter(|b| b.thickness() < height / 3.0));
        let sizes = Sizes { width, height, wall: wall.as_ref().map_or(0.15, |b| b.thickness()), roof: cover.as_ref().map_or(0.2, |b| b.thickness()), over: 0.1 };
        let made = Dormer::on(Plane { outline: &outline, top, slope }, at, sizes).ok_or(Refusal::Degenerate)?;
        let l = generated_language();
        let new = |name: &str, shape: Shape, role: bim_core::BaseKind| {
            let number = self.modeller.model.iter().filter(|e| e.base() == role && e.name.starts_with(name)).count() + 1;
            let mut e = Element::in_project(&grid, format!("{name} {number}"), roof.level.clone(), shape);
            e.phase.made = self.phase_drawn_in();
            e
        };
        let mut elements = Vec::new();
        for (i, w) in made.walls.into_iter().enumerate() {
            let name = if i == 0 { l.text("Voorzijde dakkapel", "Dormer front") } else { l.text("Zijwang dakkapel", "Dormer side") };
            let shape = PlanarDef { form: PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height }, thickness: sizes.wall, openings: Vec::new(), build_up: None }.with_build_up(wall.clone());
            let mut e = new(name, Shape::Planar(shape), bim_core::BaseKind::Planar);
            if !w.profile.is_empty() {
                e.wall_profile = vec![w.profile];
            }
            elements.push(e);
        }
        let form = PlanarForm::Slab { outline: made.roof, holes: Vec::new(), top: made.top, bulges: Vec::new(), role: SlabRole::Roof, slope: None };
        let shape = PlanarDef { form, thickness: sizes.roof, openings: Vec::new(), build_up: None }.with_build_up(cover);
        elements.push(new(l.text("Dak dakkapel", "Dormer roof"), Shape::Planar(shape), bim_core::BaseKind::Planar));
        // the hole in the roof below, which keeps all else it is
        let mut shape = roof.shape_in_project(&grid);
        if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { holes, .. }, .. }) = &mut shape {
            holes.push(made.hole);
        }
        let mut cut = roof.reshaped(&grid, shape);
        cut.id = roof.id;
        cut.top = roof.top.clone();
        let mut model = self.modeller.model.clone();
        model.replace(cut)?;
        let ids = model.add_all(elements).map_err(|(_, refusal)| refusal)?;
        let count = model.groups().iter().filter(|g| g.name.starts_with(l.text("Dakkapel", "Dormer"))).count() + 1;
        model.add_group(&format!("{} {count}", l.text("Dakkapel", "Dormer")), &ids)?;
        self.modeller.model = model;
        self.joins_follow(&ids);
        self.show_modelled();
        self.select_modelled(id);
        Ok(ids)
    }

    /// The part of the properties of a sloping roof that places dormers on it.
    fn dormer_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        sloping(e, &self.modeller.model.grid)?;
        let placing = self.modeller.dormer_on.is_some();
        let says = if placing { l.text("Klik waar de voorkant komt", "Click where the front goes") } else { l.text("+ Dakkapel", "+ Dormer") };
        let place = button(text(says).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(placing, s)).on_press(Message::Dormer(DormerMessage::Place));
        let mut rows = column![row![text(l.text("Dakkapel", "Dormer")).size(12).color(p.text_secondary).width(Length::Fill), place].spacing(8).align_y(Center)].spacing(5);
        for (field, label, value) in [
            (DormerField::Width, l.text("Breedte (m)", "Width (m)"), self.modeller.dormer_size.0),
            (DormerField::Height, l.text("Hoogte voorkant (m)", "Height of the front (m)"), self.modeller.dormer_size.1),
        ] {
            let shown = self.modeller.dormer_typed.as_ref().filter(|(f, _)| *f == field).map_or_else(|| format!("{value}"), |(_, t)| t.clone());
            let input = text_input(label, &shown).on_input(move |t| Message::Dormer(DormerMessage::Typed(field, t))).on_submit(Message::Dormer(DormerMessage::Apply)).size(12).padding([2, 6]);
            let input = crate::app::common::view_props::said_field(input, label, &shown);
            rows = rows.push(row![text(label).size(12).color(p.text_secondary).width(Length::FillPortion(2)), iced::widget::container(input).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        }
        Some(rows.into())
    }
}
