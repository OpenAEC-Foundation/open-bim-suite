//! The loads of the floors in the properties pane: typed for one floor or for all floors selected,
//! and said by the structural plan in the field of each (see [`crate::structure`]).

use crate::app::kinds::modeller::element_props::ElementField;
use crate::app::{prop_row, App, Message};
use crate::ext::modeller::*;
use crate::theme::Palette;
use bim_core::{Element, ElementId, FloorLoad, Shape};
use iced::widget::Column;
use iced::Element as Widget;
use openaec_ui::Language;

/// Every load a floor may have, in the order they are shown.
pub(crate) const LOADS: [FloorLoad; 3] = [FloorLoad::Imposed, FloorLoad::Partitions, FloorLoad::Finish];

/// What load `of` is called in the pane.
fn label(of: FloorLoad, l: Language) -> &'static str {
    match of {
        FloorLoad::Imposed => l.text("Veranderlijk (kN/m²)", "Imposed (kN/m²)"),
        FloorLoad::Partitions => l.text("Wanden (kN/m²)", "Partitions (kN/m²)"),
        FloorLoad::Finish => l.text("Afwerking (kN/m²)", "Finish (kN/m²)"),
    }
}

/// `value` with no more decimals than it has, two at most, and a comma in Dutch.
fn figure(value: f64, dutch: bool) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if dutch { text.replace('.', ",") } else { text.to_string() }
}

/// The lines a structural plan says of the loads of floor `e`: none of a load it has not.
pub(crate) fn lines(e: &Element, dutch: bool) -> Vec<String> {
    let Some(loads) = e.loads else { return Vec::new() };
    LOADS.into_iter().filter(|of| loads.of(*of) > 0.0).map(|of| {
        let word = match (of, dutch) {
            (FloorLoad::Imposed, true) => "veranderlijk",
            (FloorLoad::Imposed, false) => "imposed",
            (FloorLoad::Partitions, true) => "wanden",
            (FloorLoad::Partitions, false) => "partitions",
            (FloorLoad::Finish, true) => "afwerking",
            (FloorLoad::Finish, false) => "finish",
        };
        format!("{word} {} kN/m²", figure(loads.of(of), dutch))
    }).collect()
}

/// What the field of load `of` shows of element `e`.
pub(crate) fn field_text(e: &Element, of: FloorLoad) -> String {
    figure(e.loads.map_or(0.0, |l| l.of(of)), false)
}

/// Whether `e` is a floor laid of a system, that a structural plan names field by field.
fn is_floor(e: &Element) -> bool {
    matches!(&e.shape, Shape::System(s) if s.lies())
}

#[easy_ext::ext(FloorLoadsExt)]
pub impl App {
    /// The floors selected, where nothing but floors is.
    fn selected_floors(&self) -> Vec<ElementId> {
        let ids = self.selected_modelled();
        if ids.iter().all(|id| self.modeller.model.get(*id).is_some_and(is_floor)) { ids } else { Vec::new() }
    }

    /// Takes load `of` as it is typed: every floor selected gets it, as one step to take back.
    fn type_floor_load(&mut self, of: FloorLoad, typed: String) {
        let ids = self.selected_floors();
        let Some(first) = ids.first().copied() else { return };
        self.modeller.refusal = None;
        let value = if typed.trim().is_empty() { Some(0.0) } else { crate::element_props::number(&typed) };
        if let Some(value) = value.filter(|v| v.is_finite() && *v >= 0.0) {
            let changed: Vec<Element> = ids.iter().filter_map(|id| self.modeller.model.get(*id)).filter_map(|e| {
                let loads = Some(e.loads.unwrap_or_default().with(of, value)).filter(|l| !l.is_none());
                (loads != e.loads).then(|| Element { loads, ..e.clone() })
            }).collect();
            if !changed.is_empty() {
                match self.modeller.model.edit_connected(changed, &[]) {
                    Ok(_) => {
                        self.show_modelled();
                        self.select_modelled_all(&ids);
                    }
                    Err(why) => self.modeller.refusal = Some(why),
                }
            }
        }
        self.modeller.typing = Some((first, ElementField::Load(of), typed));
    }

    /// The rows with the loads of the floors selected: a load they do not share stays open.
    fn floor_load_rows(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        if !self.annotates {
            return None;
        }
        let ids = self.selected_floors();
        let first = *ids.first()?;
        let floors: Vec<&Element> = ids.iter().filter_map(|id| self.modeller.model.get(*id)).collect();
        let mut rows = Column::new().spacing(5);
        if ids.len() > 1 {
            rows = rows.push(prop_row(p, l.text("Samen", "Together").to_string(), l.text("{n} vloeren", "{n} floors").replace("{n}", &ids.len().to_string())));
        }
        for of in LOADS {
            let typing = self.modeller.typing.as_ref().filter(|(id, f, _)| *id == first && *f == ElementField::Load(of));
            let shown = typing.map(|(_, _, typed)| typed.clone()).unwrap_or_else(|| {
                let own = field_text(floors[0], of);
                if floors.iter().all(|e| field_text(e, of) == own) { own } else { String::new() }
            });
            rows = rows.push(crate::element_props::field_row(p, label(of, l), shown, ElementField::Load(of)));
        }
        Some(rows.into())
    }
}
