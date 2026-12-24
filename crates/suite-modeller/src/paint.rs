//! The sides of a wall or a slab in a finish of their own (see [`bim_core::paint`]): picked per
//! side among the properties, shown in the colour of the material, with the area it covers.

use crate::app::{App, Message};
use crate::theme::Palette;
use bim_core::paint::{Finishes, Paint, Side};
use bim_core::{Element, Part};
use iced::widget::{column, row, text};
use openaec_ui::design::a11y::menu::pick_list;
use iced::{Center, Element as Widget, Length};
use openaec_ui::Language;

fn label(side: Side, l: Language) -> &'static str {
    match side {
        Side::Outside => l.text("Buitenzijde", "Outside"),
        Side::Inside => l.text("Binnenzijde", "Inside"),
        Side::Top => l.text("Bovenkant", "Top"),
        Side::Bottom => l.text("Onderkant", "Bottom"),
        Side::Edge => l.text("Randen", "Edges"),
    }
}

/// A material by its key, none for a bare side.
#[derive(Clone, PartialEq)]
struct Finish(Option<String>, String);

impl std::fmt::Display for Finish {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// The finishes of `e` among its properties, each with the area it covers.
pub fn properties(e: &Element, parts: &[Part], library: &bim_library::Library) -> Vec<(&'static str, String)> {
    let Some(finishes) = Finishes::of(e, parts) else { return Vec::new() };
    let areas = finishes.areas(parts);
    e.paint
        .iter()
        .map(|p| {
            let key = match p.side {
                Side::Outside => "FinishOutside",
                Side::Inside => "FinishInside",
                Side::Top => "FinishTop",
                Side::Bottom => "FinishBottom",
                Side::Edge => "FinishEdges",
            };
            let name = library.material(&p.material).map_or(p.material.as_str(), |m| m.name(bim_library::Lang::En));
            let area = areas.iter().find(|(s, _)| *s == p.side).map_or(0.0, |(_, a)| *a);
            (key, format!("{name}, {area:.2} m²"))
        })
        .collect()
}

#[easy_ext::ext(PaintExt)]
pub impl App {
    /// Finishes `side` of the elements selected with `material`, or leaves it bare: one step.
    fn paint_side(&mut self, side: Side, material: Option<String>) {
        let mut changed = Vec::new();
        for id in self.selected_modelled() {
            let Some(e) = self.modeller.model.get(id).filter(|e| Side::of(e).contains(&side)) else { continue };
            let mut e = e.clone();
            e.paint.retain(|p| p.side != side);
            e.paint.extend(material.clone().map(|material| Paint { side, material }));
            if self.modeller.model.get(id) != Some(&e) {
                changed.push(e);
            }
        }
        if changed.is_empty() {
            return;
        }
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(_) => {
                self.modeller.refusal = None;
                self.show_modelled();
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// The finish of every side of `e`, to be picked.
    fn paint_rows(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let sides = Side::of(e);
        if sides.is_empty() || e.zone.is_some() {
            return None;
        }
        let lang = crate::app::kinds::library::explorer_tab::lang(l);
        let choices: Vec<Finish> = std::iter::once(Finish(None, "-".into())).chain(self.library.materials.iter().map(|m| Finish(Some(m.key.clone()), m.name(lang).to_string()))).collect();
        let mut rows = column![text(l.text("Afwerking", "Finish")).size(12).color(p.text_secondary)].spacing(5);
        for &side in sides {
            let now = e.paint.iter().find(|f| f.side == side).map(|f| f.material.clone());
            let picked = choices.iter().find(|c| c.0 == now).cloned();
            let pick = pick_list(choices.clone(), picked, move |c: Finish| Message::PaintSide(side, c.0)).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(row![text(label(side, l)).size(12).color(p.text_secondary).width(Length::FillPortion(2)), pick].spacing(8).align_y(Center));
        }
        Some(rows.into())
    }
}
