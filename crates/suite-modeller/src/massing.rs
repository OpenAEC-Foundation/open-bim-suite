//! A mass study: what a free body measures as a building on the levels of the project, and the
//! floors, walls and roofs made of it in one step (see [`bim_core::massing`]).

use crate::app::kinds::modeller::massing::{MassMessage, MassPart};
use crate::app::{generated_language, App, Message};
use crate::ext::modeller::*;
use crate::theme::Palette;
use crate::ModelTool;
use bim_core::massing::{self, Sizes};
use bim_core::profile::ProfileDef;
use bim_core::solid::Solid;
use bim_core::{BuildUpDef, Element, ElementId, LinearDef, LinearRole, PlanarDef, PlanarForm, Shape, Slope, SlabRole};
use glam::DVec3;
use iced::widget::{checkbox, column, row, text};
use iced::{Element as Widget, Length};
use openaec_ui::design::a11y::action::button;
use openaec_ui::Language;

/// A body smaller than this in any way is a part, not a mass (metres).
const LEAST: f64 = 2.0;

/// The body of `e` in project coordinates when it is a mass: a free shape as large as a room.
fn mass(model: &bim_core::Model, e: &Element) -> Option<Solid> {
    let Shape::Linear(LinearDef { profile: ProfileDef::Polygon { .. }, role: LinearRole::Member, .. }) = &e.shape else { return None };
    let parts = model.evaluate(e.id).ok()?;
    let part = parts.first()?;
    let solid = part.solid.translated(model.grid.origin(part.tile));
    let (lo, hi) = solid.bounds();
    ((hi - lo).min_element() >= LEAST).then_some(solid)
}

#[easy_ext::ext(MassingExt)]
pub impl App {
    fn massing_update(&mut self, message: MassMessage) {
        match message {
            MassMessage::Part(part, on) => self.modeller.massing.set(part, on),
            MassMessage::Make => self.build_masses(),
        }
    }

    /// The type a mass is given for `role`: the one its tool draws with when that is of this
    /// role, else the first of the library.
    fn mass_type(&self, tool: ModelTool, role: bim_library::Role) -> Option<BuildUpDef> {
        let drawn = self.modeller.placement.of(tool).kind.filter(|id| self.library.buildup(id).is_some_and(|b| b.role == role));
        let id = drawn.or_else(|| self.library.buildups_of(role).next().map(|b| b.id.clone()))?;
        BuildUpDef::from_library(&self.library, &id)
    }

    /// Makes the selected masses into floors, walls and roofs: one step.
    fn build_masses(&mut self) {
        let masses: Vec<(ElementId, Solid)> = self.selected_modelled().into_iter().filter_map(|id| Some((id, mass(&self.modeller.model, self.modeller.model.get(id)?)?))).collect();
        if masses.is_empty() {
            return;
        }
        let wanted = self.modeller.massing;
        let levels: Vec<(String, f64)> = self.document.levels().iter().map(|l| (l.path.clone(), l.elevation)).collect();
        let heights: Vec<f64> = levels.iter().map(|l| l.1).collect();
        let level_at = |z: f64| levels.iter().filter(|l| l.1 <= z + 0.01).max_by(|a, b| a.1.total_cmp(&b.1)).or_else(|| levels.iter().min_by(|a, b| a.1.total_cmp(&b.1))).map(|l| l.0.clone());
        let planar = |form: PlanarForm, kind: &Option<BuildUpDef>, thickness: f64| Shape::Planar(PlanarDef { form, thickness, openings: Vec::new(), build_up: None }.with_build_up(kind.clone()));
        let (wall, floor, roof) = (self.mass_type(ModelTool::Wall, bim_library::Role::Wall), self.mass_type(ModelTool::Slab, bim_library::Role::Floor), self.mass_type(ModelTool::Slab, bim_library::Role::Roof));
        let thick = |kind: &Option<BuildUpDef>, other: f64| kind.as_ref().map_or(other, |b| b.thickness());
        let sizes = Sizes { wall: thick(&wall, crate::WALL_THICKNESS), roof: thick(&roof, crate::SLAB_THICKNESS) };
        let l = generated_language();
        let words = [l.text("Vloer", "Floor"), l.text("Wand", "Wall"), l.text("Dak", "Roof")];
        let mut made: Vec<(&str, Option<String>, Shape, Vec<Vec<glam::DVec2>>)> = Vec::new();
        for (_, solid) in &masses {
            // what is not made leaves no room for itself
            let sizes = Sizes { wall: if wanted.walls { sizes.wall } else { 0.0 }, roof: if wanted.roofs { sizes.roof } else { 0.0 } };
            let building = massing::building(solid, &heights, sizes);
            if wanted.floors {
                made.extend(building.floors.into_iter().map(|f| {
                    let form = PlanarForm::Slab { outline: f.outline, holes: f.holes, top: f.top, bulges: Vec::new(), role: SlabRole::Floor, slope: None };
                    (words[0], level_at(f.top), planar(form, &floor, crate::SLAB_THICKNESS), Vec::new())
                }));
            }
            if wanted.walls {
                made.extend(building.walls.into_iter().map(|w| {
                    let form = PlanarForm::Wall { start: w.start, end: w.end, base: w.base, height: w.height };
                    (words[1], level_at(w.base), planar(form, &wall, crate::WALL_THICKNESS), if w.profile.is_empty() { Vec::new() } else { vec![w.profile] })
                }));
            }
            if wanted.roofs {
                made.extend(building.roofs.into_iter().map(|r| {
                    let form = PlanarForm::Slab { outline: r.outline, holes: r.holes, top: r.top, bulges: Vec::new(), role: SlabRole::Roof, slope: r.slope.map(|(edge, angle)| Slope { edge, angle }) };
                    (words[2], level_at(r.top), planar(form, &roof, crate::SLAB_THICKNESS), Vec::new())
                }));
            }
        }
        if made.is_empty() {
            return;
        }
        let grid = self.modeller.model.grid;
        let phase = self.phase_drawn_in();
        let mut numbers = std::collections::HashMap::<&'static str, usize>::new();
        for e in self.modeller.model.iter() {
            *numbers.entry(e.class()).or_default() += 1;
        }
        let mut added = Vec::new();
        self.modeller.refusal = None;
        for (word, level, shape, profile) in made {
            let mut e = Element::in_project(&grid, word, level, shape);
            e.wall_profile = profile;
            e.phase.made = phase.clone();
            let number = numbers.entry(e.class()).or_default();
            *number += 1;
            e.name = format!("{word} {number}");
            match self.modeller.model.add(e) {
                Ok(id) => added.push(id),
                Err(refusal) => self.modeller.refusal = Some(refusal),
            }
        }
        if !wanted.keep && !added.is_empty() {
            for (id, _) in &masses {
                self.modeller.model.remove(*id);
            }
        }
        self.joins_follow(&added);
        self.show_modelled();
        self.sel.clear();
        self.selection_changed();
    }

    /// The part of the properties of `e` about what it is as a building; none when it is no mass.
    fn mass_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let solid = mass(&self.modeller.model, e)?;
        let heights: Vec<f64> = self.document.levels().iter().map(|l| l.elevation).collect();
        let areas = massing::floor_areas(&solid, &heights);
        let says = |label: &'static str, value: String| row![text(label).size(12).color(p.text_secondary).width(Length::Fill), text(value).size(12).color(p.text)].spacing(8);
        let mut rows = column![
            text(l.text("Massastudie", "Mass study")).size(12).color(p.text_secondary),
            says(l.text("Bouwlagen", "Storeys"), areas.len().to_string()),
            says(l.text("Bruto vloeroppervlak", "Gross floor area"), format!("{:.1} m²", areas.iter().sum::<f64>())),
            says(l.text("Geveloppervlak", "Facade area"), format!("{:.1} m²", massing::wall_area(&solid))),
        ]
        .spacing(5);
        let wanted = self.modeller.massing;
        for (part, label, on) in [
            (MassPart::Floors, l.text("Vloer op elk peil", "A floor on every level"), wanted.floors),
            (MassPart::Walls, l.text("Gevels per bouwlaag", "Outer walls per storey"), wanted.walls),
            (MassPart::Roofs, l.text("Daken", "Roofs"), wanted.roofs),
            (MassPart::Keep, l.text("Vorm laten staan", "Keep the body"), wanted.keep),
        ] {
            rows = rows.push(checkbox(on).label(label).on_toggle(move |on| Message::Massing(MassMessage::Part(part, on))).size(14).text_size(12));
        }
        let make = button(text(l.text("Maak er een gebouw van", "Make a building of it")).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(false, s));
        Some(rows.push(make.on_press_maybe((wanted.floors || wanted.walls || wanted.roofs).then_some(Message::Massing(MassMessage::Make)))).into())
    }
}

/// What a mass measures, among its properties.
pub fn properties(model: &bim_core::Model, e: &Element) -> Vec<(&'static str, String)> {
    let Some(solid) = mass(model, e) else { return Vec::new() };
    let (lo, hi): (DVec3, DVec3) = solid.bounds();
    vec![("FacadeArea", format!("{:.1} m²", massing::wall_area(&solid))), ("MassHeight", crate::document::metres_text(hi.z - lo.z, 2))]
}
