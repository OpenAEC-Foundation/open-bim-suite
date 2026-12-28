//! The material editor of the Library product: the materials of the project's library.
//!
//! The Project page shows the materials as chips, each with its hatch and its colour; a click
//! picks one, and the right pane is its editor: its name in the library's four languages, its
//! colour in the 3D model (typed as six hexadecimal digits, or set a channel at a time) and the
//! hatch a cut through it is drawn with, picked from the hatches drawn. Its key stays what it is:
//! layers, types and files refer to it. A material is `IfcMaterial` in a file.
//!
//! The editor also chooses the hatch standard the project hatches by, adds one as a copy of the
//! chosen one, and sets the material's hatch under it: of a cut, of a face seen, the scale it is
//! drawn from and what a smaller drawing shows (`bim_library::standard`). In place of a hatch of
//! the catalogue it can have lines of its own: their colours, angle and spacing are typed.
//!
//! A material that a type of any kind is made of is not removed. A material of another library
//! is edited as a copy in the project, under the key it had.
//!
//! The model takes a material's colour as it is. A material hatched as air is a cavity in the
//! walls and slabs made of it: they follow when its hatch changes (see `type_follow`).

use crate::ext::library::*;
use crate::{Category, Editor, Shelf};
use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_library::items::apart;
use bim_library::link::LinkKind;
use bim_library::{Below, HatchKind, HatchPattern, HatchStandard, Lang, Library, LibraryError, Material, Names};
use bim_library::class::State;
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, column, container, row, slider, text, text_input, Column, Space};
use iced::{Center, Color, Element, Fill, Length, Task};
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

pub use crate::app::kinds::library::materials::{MakerProp, Prop};

/// The maker's data of a material as its fields show them: each value as text, empty where open.
pub fn maker_of(library: &Library, key: &str) -> [String; 6] {
    match library.maker(&bim_library::ifcx::material_path(key)) {
        Some((m, origin)) => [m.name.unwrap_or_default(), m.article.unwrap_or_default(), m.gtin.unwrap_or_default(), m.link.unwrap_or_default(), origin.source.clone(), origin.date.clone()],
        None => Default::default(),
    }
}

/// The maker's data the fields say, with where they are from.
pub fn maker_read(typed: &[String; 6]) -> (bim_library::maker::Maker, bim_library::aspect::Origin) {
    let part = |at: MakerProp| Some(typed[at.at()].trim().to_string()).filter(|text| !text.is_empty());
    let maker = bim_library::maker::Maker { name: part(MakerProp::Name), article: part(MakerProp::Article), gtin: part(MakerProp::Gtin), link: part(MakerProp::Link) };
    (maker, bim_library::aspect::Origin { source: typed[MakerProp::Source.at()].trim().to_string(), date: typed[MakerProp::Date.at()].trim().to_string(), region: None })
}

/// The physics of a material as its fields show them: each value as text, empty where open.
pub fn props_of(library: &Library, key: &str) -> [String; 7] {
    let number = |v: Option<f64>| v.map_or(String::new(), |v| v.to_string());
    match library.physics(key) {
        Some((p, origin)) => [number(p.density), number(p.conductivity), number(p.specific_heat), number(p.vapour_resistance), p.fire_class.unwrap_or_default(), origin.source.clone(), origin.date.clone()],
        None => Default::default(),
    }
}

/// The physics the fields say, with where they are from; why not when a field is no value.
pub fn props_read(typed: &[String; 7]) -> Result<(bim_library::physics::Physics, bim_library::aspect::Origin), &'static str> {
    let number = |at: Prop| -> Result<Option<f64>, &'static str> {
        let text = typed[at.at()].trim();
        if text.is_empty() {
            return Ok(None);
        }
        crate::document::typed_number(text).map(Some).ok_or("a number")
    };
    let fire = Some(typed[Prop::Fire.at()].trim().to_string()).filter(|class| !class.is_empty());
    let physics = bim_library::physics::Physics { density: number(Prop::Density)?, conductivity: number(Prop::Conductivity)?, specific_heat: number(Prop::SpecificHeat)?, vapour_resistance: number(Prop::Vapour)?, fire_class: fire };
    Ok((physics, bim_library::aspect::Origin { source: typed[Prop::Source.at()].trim().to_string(), date: typed[Prop::Date.at()].trim().to_string(), region: None }))
}

pub use crate::app::kinds::library::materials::Price;

/// The price of a material as its fields show it.
pub fn price_of(library: &Library, key: &str) -> ([String; 11], bim_library::cost::Unit, bool) {
    price_at(library, &bim_library::ifcx::material_path(key), bim_library::cost::Unit::CubicMetre)
}

/// The price of the item at `item` as its fields show it: each part as text, empty where
/// nothing; one without a price is to be priced per `unit`.
pub fn price_at(library: &Library, item: &str, unit: bim_library::cost::Unit) -> ([String; 11], bim_library::cost::Unit, bool) {
    let number = |v: f64| if v == 0.0 { String::new() } else { v.to_string() };
    match library.cost(item) {
        Some((c, origin)) => {
            let (index_name, index_value) = c.index.as_ref().map_or((String::new(), String::new()), |i| (i.name.clone(), i.value.to_string()));
            ([c.currency.clone(), number(c.material), number(c.labour), number(c.equipment), number(c.subcontractor), number(c.other), index_name, index_value, origin.source.clone(), origin.date.clone(), origin.region.clone().unwrap_or_default()], c.unit, c.verified)
        }
        None => {
            let mut fields: [String; 11] = Default::default();
            fields[Price::Currency.at()] = "EUR".into();
            (fields, unit, false)
        }
    }
}

/// The price the fields say, with where it is from; why not when a field is no value.
pub fn price_read(typed: &[String; 11], unit: bim_library::cost::Unit, verified: bool) -> Result<(bim_library::cost::Cost, bim_library::aspect::Origin), &'static str> {
    let text = |at: Price| typed[at.at()].trim().to_string();
    let number = |at: Price| -> Result<f64, &'static str> {
        let text = text(at);
        if text.is_empty() {
            return Ok(0.0);
        }
        crate::document::typed_number(&text).ok_or("a number")
    };
    let index = match (text(Price::IndexName), number(Price::IndexValue)?) {
        (name, value) if name.is_empty() && value == 0.0 => None,
        (name, value) => Some(bim_library::cost::Index { name, value }),
    };
    let cost = bim_library::cost::Cost { unit, currency: text(Price::Currency).to_uppercase(), material: number(Price::Material)?, labour: number(Price::Labour)?, equipment: number(Price::Equipment)?, subcontractor: number(Price::Subcontractor)?, other: number(Price::Other)?, verified, index };
    Ok((cost, bim_library::aspect::Origin { source: text(Price::Source), date: text(Price::Date), region: Some(text(Price::Region)).filter(|r| !r.is_empty()) }))
}

/// A level of detail with what it shows, to pick.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailChoice(pub bim_library::detail::Detail, String);

impl std::fmt::Display for DetailChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// A strength class to pick for a material's grade, shown with its family.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassChoice {
    pub name: String,
    label: String,
}

impl std::fmt::Display for ClassChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// The name of a family of strength classes.
pub fn family_name(family: bim_library::Family, l: Language) -> &'static str {
    use bim_library::Family;
    match family {
        Family::Concrete => l.text("beton", "concrete"),
        Family::Steel => l.text("constructiestaal", "structural steel"),
        Family::Reinforcement => l.text("betonstaal", "reinforcing steel"),
        Family::Prestressing => l.text("voorspanstaal", "prestressing steel"),
        Family::Bolt => l.text("bouten", "bolts"),
        Family::Aluminium => l.text("aluminium", "aluminium"),
        Family::Mortar => l.text("metselmortel", "masonry mortar"),
        Family::Timber => l.text("hout", "timber"),
    }
}

/// A unit of a price with its name, to pick.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitChoice(pub bim_library::cost::Unit, pub &'static str);

impl std::fmt::Display for UnitChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

pub use crate::app::kinds::library::materials::MaterialMessage;

pub use crate::app::kinds::library::materials::{HatchSide, LineField};

use crate::app::kinds::library::prices::PriceMessage;

pub use crate::app::kinds::library::materials::MaterialView;

/// A colour as it is typed: "#b9b9b9".
pub fn hex(colour: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", colour[0], colour[1], colour[2])
}

/// The colour typed as six hexadecimal digits, with or without "#".
pub fn colour_of(typed: &str) -> Option<[u8; 3]> {
    let digits = typed.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |k: usize| u8::from_str_radix(&digits[2 * k..2 * k + 2], 16).ok();
    Some([channel(0)?, channel(1)?, channel(2)?])
}

/// A language of the library's names, as it names itself.
pub(crate) fn lang_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Nl => "Nederlands",
        Lang::En => "English",
        Lang::De => "Deutsch",
        Lang::Fr => "Français",
    }
}

fn name_mut(names: &mut Names, lang: Lang) -> &mut String {
    match lang {
        Lang::Nl => &mut names.nl,
        Lang::En => &mut names.en,
        Lang::De => &mut names.de,
        Lang::Fr => &mut names.fr,
    }
}

/// The material of the general library a hatch kind is named after: brickwork, concrete, ...
pub(crate) fn hatch_material(kind: HatchKind) -> &'static str {
    match kind {
        HatchKind::Brick => "brick",
        HatchKind::SandLime => "sand-lime",
        HatchKind::Concrete => "concrete",
        HatchKind::Timber => "timber",
        HatchKind::Steel => "steel",
        HatchKind::Insulation => "insulation",
        HatchKind::Gypsum => "gypsum-board",
        HatchKind::Air => "air",
        HatchKind::Generic => "generic",
    }
}

/// Changes material `key` of `library`; whether it is there.
pub fn change(library: &mut Library, key: &str, change: impl FnOnce(&mut Material)) -> bool {
    library.materials.iter_mut().find(|m| m.key == key).map(change).is_some()
}

/// A key no material of the library has: "own-material-1".
fn fresh_key(library: &Library) -> String {
    bim_library::first_free(1, |n| format!("own-material-{n}"), |key| library.material(key).is_some())
}

/// A material more, grey and with the general hatch, to be named; its key.
pub fn add(library: &mut Library) -> Result<String, LibraryError> {
    let key = fresh_key(library);
    let names = apart(&Names::new("nieuw materiaal", "new material", "neues Material", "nouveau matériau"), library.materials.iter().map(|m| &m.names));
    library.add_material(Material::new(&key, names, HatchKind::Generic, [175, 182, 195]))?;
    Ok(key)
}

/// A copy of material `key`, right after it, its names told apart by a number, with what is
/// known of it; the copy's key.
pub fn duplicate(library: &mut Library, key: &str) -> Result<String, LibraryError> {
    let at = library.materials.iter().position(|m| m.key == key).ok_or(LibraryError::NoKey)?;
    let mut copy = library.materials[at].clone();
    copy.key = fresh_key(library);
    copy.names = apart(&copy.names, library.materials.iter().map(|m| &m.names));
    let new = copy.key.clone();
    library.materials.insert(at + 1, copy);
    library.copy_aspects(&bim_library::ifcx::material_path(key), &bim_library::ifcx::material_path(&new));
    Ok(new)
}

/// Material `key` of `from` in `library`, under the same key: the one it has, or a copy.
pub fn copy(library: &mut Library, from: &Library, key: &str) -> Result<String, LibraryError> {
    if library.material(key).is_none() && from.material(key).is_none() {
        return Err(LibraryError::NoKey);
    }
    library.bring_material(from, key)?;
    Ok(key.to_string())
}

/// How many types of each kind of the library are made of material `key`, in the order of
/// `LinkKind::ALL`: build-ups, linear types, systems, objects, connections, services and covers.
pub fn users(library: &Library, key: &str) -> [usize; 7] {
    let made = library.made_of(key);
    LinkKind::ALL.map(|kind| made.iter().filter(|(of, _)| *of == kind).count())
}

/// The names a standard more starts with.
fn own_standard() -> Names {
    Names::new("Eigen standaard", "Own standard", "Eigener Standard", "Norme propre")
}

/// Whether a standard is one the suite brings: those keep their names.
fn given(standard: &HatchStandard) -> bool {
    bim_library::standard::starter().iter().chain(&bim_library::standard::offered()).any(|s| s.key == standard.key)
}

/// The lines a material's own hatch starts with: what `standard` draws it with by its kind, or
/// lines at 45° where that has none.
fn first_lines(standard: &HatchStandard, m: &Material) -> HatchPattern {
    let by_kind = standard.pattern(m).unwrap_or_else(|| m.hatch.pattern(standard.drawing.unwrap_or_default()));
    let lines = HatchPattern { zigzag: false, ..by_kind };
    if lines.spacing > 0.0 {
        return lines;
    }
    // (a line in the colour behind it would not be seen)
    HatchPattern { angle: 45.0, spacing: 0.05, line: if lines.line == lines.fill { [0; 3] } else { lines.line }, ..lines }
}

/// The own lines of one side of a material's hatch.
fn lines_of(own: &mut bim_library::MaterialHatch, side: HatchSide) -> &mut Option<HatchPattern> {
    match side {
        HatchSide::Cut => &mut own.lines,
        HatchSide::Face => &mut own.face_lines,
    }
}

/// `field` of `lines` as it is typed: colours as hexadecimal digits, sizes in millimetres.
fn line_text(lines: &HatchPattern, field: LineField) -> String {
    let mm = |v: f64| ((v * 1e4).round() / 10.0).to_string();
    match field {
        LineField::Fill => hex(lines.fill),
        LineField::Colour => hex(lines.line),
        LineField::Angle => ((lines.angle * 100.0).round() / 100.0).to_string(),
        LineField::Spacing => mm(lines.spacing),
        LineField::Pair if lines.pair == 0.0 => String::new(),
        LineField::Pair => mm(lines.pair),
    }
}

/// `lines` with `field` as typed; none when it is no value.
fn line_typed(mut lines: HatchPattern, field: LineField, typed: &str) -> Option<HatchPattern> {
    let number = || crate::document::typed_number(typed.trim());
    match field {
        LineField::Fill => lines.fill = colour_of(typed)?,
        LineField::Colour => lines.line = colour_of(typed)?,
        LineField::Angle => lines.angle = number()?,
        LineField::Spacing => lines.spacing = number().filter(|v| *v > 0.0)? / 1000.0,
        LineField::Pair if typed.trim().is_empty() => lines.pair = 0.0,
        LineField::Pair => lines.pair = number()? / 1000.0,
    }
    Some(lines)
}

/// Changes the hatch of material `key` under the chosen standard of `library`: what it has
/// there now (its own, else what its sign gives) as `change` leaves it. False when the library
/// lacks the material or a standard, or the result does not hold together.
fn rehatch(library: &mut Library, key: &str, change: impl FnOnce(&mut bim_library::MaterialHatch)) -> bool {
    let Some((standard, mut own)) = library.hatch_standard().and_then(|s| Some((s.key.clone(), s.of(library.material(key)?)))) else { return false };
    change(&mut own);
    library.set_material_hatch(key, &standard, Some(own)).is_ok()
}

/// A scale as it is typed: "100", "1:100" or "1 : 100"; empty: 0, at every scale.
pub fn scale_of(typed: &str) -> Option<f64> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Some(0.0);
    }
    let number = typed.strip_prefix('1').map(str::trim_start).and_then(|rest| rest.strip_prefix(':')).unwrap_or(typed);
    crate::document::typed_number(number).filter(|scale| *scale >= 0.0)
}

/// A field of the right pane: its label, and beside it what sets it.
fn labelled<'a>(p: Palette, label: &'static str, control: Element<'a, MaterialMessage>) -> Element<'a, MaterialMessage> {
    row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(control).width(Length::FillPortion(3))].spacing(8).align_y(Center).into()
}

/// A hatch of the catalogue to pick for a material, or none, or lines of its own.
#[derive(Debug, Clone, PartialEq, Default)]
struct SignChoice {
    key: Option<String>,
    own: bool,
    label: String,
}

/// A hatch standard to choose.
#[derive(Debug, Clone, PartialEq)]
struct StandardChoice {
    key: String,
    label: String,
}

impl std::fmt::Display for StandardChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

impl std::fmt::Display for SignChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[easy_ext::ext(MaterialsExt)]
pub impl App {
    fn material_update(&mut self, message: MaterialMessage) -> Task<Message> {
        self.follow_refused.clear();
        let picked = self.material_view.picked.clone();
        // whether the library changed, and whether the model is to show it now
        let (mut changed, mut show) = (false, true);
        match message {
            MaterialMessage::Pick(key) => self.material_show(key),
            MaterialMessage::Add => {
                if let Ok(key) = add(&mut self.library) {
                    self.material_view = MaterialView { picked: Some(key), ..MaterialView::default() };
                    changed = true;
                }
            }
            MaterialMessage::Duplicate => {
                if let Some(Ok(new)) = picked.as_deref().map(|key| duplicate(&mut self.library, key)) {
                    self.material_view = MaterialView { picked: Some(new), ..MaterialView::default() };
                    changed = true;
                }
            }
            MaterialMessage::Remove => {
                if let Some(key) = &picked {
                    match self.library.remove_material(key) {
                        Ok(()) => {
                            self.material_view = MaterialView::default();
                            changed = true;
                        }
                        Err(used) => self.material_view.in_use = Some(used),
                    }
                }
            }
            MaterialMessage::Named(lang, typed) => {
                let name = typed.trim().to_string();
                if let (Some(key), false) = (&picked, name.is_empty()) {
                    changed = change(&mut self.library, key, |m| *name_mut(&mut m.names, lang) = name);
                }
                // (what was typed stays in its field: a space at its end, or nothing at all)
                self.material_view.name = Some((lang, typed));
            }
            MaterialMessage::Hex(typed) => {
                if let (Some(key), Some(colour)) = (&picked, colour_of(&typed)) {
                    changed = change(&mut self.library, key, |m| m.colour = colour);
                }
                self.material_view.hex = Some(typed);
            }
            MaterialMessage::Channel(channel, value) => {
                if let Some(key) = &picked {
                    changed = change(&mut self.library, key, |m| {
                        if let Some(of) = m.colour.get_mut(channel) {
                            *of = value;
                        }
                    });
                }
                self.material_view.hex = None;
                // a slider that is dragged sets many values: the model follows when it is let go
                show = false;
            }
            MaterialMessage::Shown => changed = picked.is_some(),
            MaterialMessage::Graded(grade) => {
                if let Some(key) = &picked {
                    let grade = Some(grade.trim().to_string()).filter(|grade| !grade.is_empty());
                    changed = change(&mut self.library, key, |m| m.grade = grade);
                    // (a grade changes no drawing: the model is not made again)
                    show = false;
                }
            }
            MaterialMessage::Exposed(class, on) => {
                if let Some(key) = &picked {
                    changed = change(&mut self.library, key, |m| m.expose(&class, on));
                    // (nor does what it stands in)
                    show = false;
                }
            }
            MaterialMessage::Sign(sign) => {
                if let Some(key) = &picked {
                    changed = change(&mut self.library, key, |m| m.sign = sign.filter(|key| bim_library::hatch::hatch(key).is_some()));
                }
            }
            MaterialMessage::Hatch(hatch) => {
                if let Some(key) = &picked {
                    changed = change(&mut self.library, key, |m| m.hatch = hatch);
                    // air is a cavity in a wall: the walls and slabs made of it follow
                    self.follow_material(key);
                }
            }
            MaterialMessage::MakerData(prop, typed) => {
                if let Some(key) = picked.as_deref() {
                    let mut fields = self.material_view.maker.clone().unwrap_or_else(|| maker_of(&self.library, key));
                    fields[prop.at()] = typed;
                    // taken when the fields make data with a source and a date; else they stay as typed
                    let (maker, origin) = maker_read(&fields);
                    let taken = self.library.set_maker(&bim_library::ifcx::material_path(key), &maker, origin).map_err(|why| why.to_string());
                    self.material_view.maker_refused = taken.err();
                    self.material_view.maker = Some(fields);
                    changed = self.material_view.maker_refused.is_none();
                    // (the maker's data change no drawing)
                    show = false;
                }
            }
            MaterialMessage::Property(prop, typed) => {
                if let Some(key) = picked.as_deref() {
                    let mut fields = self.material_view.props.clone().unwrap_or_else(|| props_of(&self.library, key));
                    fields[prop.at()] = typed;
                    // taken when the fields make physics with a source and a date; else they stay as typed
                    let taken = props_read(&fields).map_err(str::to_string).and_then(|(physics, origin)| self.library.set_physics(key, &physics, origin).map_err(|why| why.to_string()));
                    self.material_view.props_refused = taken.err();
                    self.material_view.props = Some(fields);
                    changed = self.material_view.props_refused.is_none();
                    // (physics change no drawing)
                    show = false;
                }
            }
            message @ (MaterialMessage::Priced(..) | MaterialMessage::PriceUnit(_) | MaterialMessage::PriceVerified(_)) => {
                if let Some(key) = picked.as_deref() {
                    let (mut fields, mut unit, mut verified) = self.material_view.price.clone().unwrap_or_else(|| price_of(&self.library, key));
                    match message {
                        MaterialMessage::Priced(field, typed) => fields[field.at()] = typed,
                        MaterialMessage::PriceUnit(to) => unit = to,
                        MaterialMessage::PriceVerified(on) => verified = on,
                        _ => {}
                    }
                    // taken when the fields make a price with a source and a date; else they stay as typed
                    let item = bim_library::ifcx::material_path(key);
                    let taken = price_read(&fields, unit, verified).map_err(str::to_string).and_then(|(cost, origin)| self.library.set_cost(&item, &cost, origin).map_err(|why| why.to_string()));
                    self.material_view.price_refused = taken.err();
                    self.material_view.price = Some((fields, unit, verified));
                    changed = self.material_view.price_refused.is_none();
                    // (a price changes no drawing)
                    show = false;
                }
            }
            MaterialMessage::PriceRemove => {
                if let Some(key) = picked.as_deref() {
                    changed = self.library.remove_aspect(&bim_library::ifcx::material_path(key), bim_library::aspect::Kind::Cost);
                    (self.material_view.price, self.material_view.price_refused) = (None, None);
                    show = false;
                }
            }
            MaterialMessage::Detail(detail) => {
                changed = self.library.shown_detail() != detail;
                self.library.detail = Some(detail);
            }
            MaterialMessage::Standard(key) => {
                changed = self.library.hatch_standard().is_some_and(|s| s.key != key) && self.library.choose_hatch_standard(&key);
                (self.material_view.from, self.material_view.standard, self.material_view.lines) = (None, None, None);
            }
            MaterialMessage::AddStandard => {
                if self.library.hatch_standards.is_empty() {
                    self.library.hatch_standards = bim_library::standard::starter();
                }
                let from = self.library.hatch_standard().map(|s| s.key.clone()).unwrap_or_default();
                let names = apart(&own_standard(), self.library.hatch_standards.iter().map(|s| &s.names));
                if let Ok(key) = self.library.copy_hatch_standard(&from, names) {
                    changed = self.library.choose_hatch_standard(&key);
                    (self.material_view.from, self.material_view.standard) = (None, None);
                }
            }
            MaterialMessage::StandardNamed(typed) => {
                let name = typed.trim().to_string();
                if let Some(s) = self.library.hatch_standards.iter_mut().find(|s| s.chosen).filter(|s| !given(s) && !name.is_empty()) {
                    s.names = Names::same(&name);
                    changed = true;
                    // (a name changes no drawing)
                    show = false;
                }
                self.material_view.standard = Some(typed);
            }
            MaterialMessage::Cut(cut) => {
                if let Some(key) = &picked {
                    changed = rehatch(&mut self.library, key, |own| (own.cut, own.lines) = (cut, None));
                }
                self.material_view.lines = None;
            }
            MaterialMessage::Face(face) => {
                if let Some(key) = &picked {
                    changed = rehatch(&mut self.library, key, |own| (own.face, own.face_lines) = (face, None));
                }
                self.material_view.lines = None;
            }
            MaterialMessage::OwnLines(side) => {
                let first = picked.as_deref().and_then(|key| Some(first_lines(self.library.hatch_standard()?, self.library.material(key)?)));
                if let (Some(key), Some(first)) = (&picked, first) {
                    changed = rehatch(&mut self.library, key, |own| {
                        lines_of(own, side).get_or_insert(first);
                    });
                }
                self.material_view.lines = None;
            }
            MaterialMessage::Lines(side, field, typed) => {
                if let Some(key) = &picked {
                    changed = rehatch(&mut self.library, key, |own| {
                        let lines = lines_of(own, side);
                        *lines = lines.map(|now| line_typed(now, field, &typed).unwrap_or(now));
                    });
                }
                self.material_view.lines = Some((side, field, typed));
            }
            MaterialMessage::Crossed(side, crossed) => {
                if let Some(key) = &picked {
                    changed = rehatch(&mut self.library, key, |own| {
                        if let Some(lines) = lines_of(own, side) {
                            lines.crossed = crossed;
                        }
                    });
                }
            }
            MaterialMessage::From(typed) => {
                if let (Some(key), Some(scale)) = (&picked, scale_of(&typed)) {
                    changed = rehatch(&mut self.library, key, |own| own.from = scale);
                }
                self.material_view.from = Some(typed);
            }
            MaterialMessage::Below(below) => {
                if let Some(key) = &picked {
                    changed = rehatch(&mut self.library, key, |own| own.below = below);
                }
            }
            MaterialMessage::Usual => {
                if let (Some(key), Some(standard)) = (&picked, self.library.hatch_standard().map(|s| s.key.clone())) {
                    changed = self.library.material(key).is_some_and(|m| m.hatches.contains_key(&standard)) && self.library.set_material_hatch(key, &standard, None).is_ok();
                    (self.material_view.from, self.material_view.lines) = (None, None);
                }
            }
            MaterialMessage::Copy(shelf, key) => {
                let from = self.shelf(shelf).clone();
                if let Ok(key) = copy(&mut self.library, &from, &key) {
                    self.material_show(key);
                    changed = true;
                }
            }
        }
        if changed {
            self.material_view.in_use = None;
            // what the model shows of its materials (their colours, the names of its types) is
            // made again
            if show {
                self.show_hatches();
            }
        }
        if self.material_view.picked.is_some() {
            self.edit_only(Editor::Material);
        }
        Task::none()
    }

    /// Makes what is drawn of the materials again: the modelled elements with their parts, else
    /// the cuts of the views, which hatch what is no material of the library by its kind.
    fn show_hatches(&mut self) {
        if self.modeller.shown.is_some() && self.modeller.model.iter().next().is_some() {
            self.show_modelled();
        } else {
            self.cuts.clear();
            self.cut_epoch += 1;
        }
    }

    /// The fields of a hatch of its own lines: a look at it, and its colours, angle and spacing.
    fn line_fields(&self, p: Palette, l: Language, side: HatchSide, lines: HatchPattern) -> Element<'_, MaterialMessage> {
        let mut fields = Column::new().spacing(6).push(crate::hatch_look(lines, p, 56.0));
        let of = [
            (LineField::Fill, l.text("Kleur achter de lijnen", "Colour behind the lines")),
            (LineField::Colour, l.text("Lijnkleur", "Line colour")),
            (LineField::Angle, l.text("Hoek (°)", "Angle (°)")),
            (LineField::Spacing, l.text("Tussenafstand (mm)", "Spacing (mm)")),
            (LineField::Pair, l.text("Dubbele lijn op (mm)", "Double line at (mm)")),
        ];
        for (field, label) in of.into_iter().filter(|(field, _)| side == HatchSide::Cut || *field != LineField::Fill) {
            let typed = match &self.material_view.lines {
                Some((s, f, typed)) if (*s, *f) == (side, field) => typed.clone(),
                _ => line_text(&lines, field),
            };
            let input = text_input("", &typed).on_input(move |typed| MaterialMessage::Lines(side, field, typed)).size(12).padding([2, 6]);
            fields = fields.push(labelled(p, label, a11y::named(input, Aria::TextField, label)));
        }
        let crossed = l.text("Gekruist", "Crossed");
        let on = lines.crossed;
        let cross = button(text(crossed).size(12).color(if on { p.text } else { p.text_secondary })).padding([3, 8]).style(move |_, s| if on { p.ribbon_button(true, s) } else { p.row_button(s) }).on_press(MaterialMessage::Crossed(side, !on));
        fields.push(row![a11y::named(cross, Aria::Button, crossed), Space::new().width(Fill)]).into()
    }

    /// A material of the project in its editor, on the project's page (from the page or a search).
    fn material_show(&mut self, key: String) {
        self.material_view = MaterialView { picked: Some(key), ..MaterialView::default() };
        self.show_in_project(Category::Materials);
    }

    /// The right pane of the Project page while a material is picked: its editor.
    fn material_pane(&self, p: Palette, l: Language) -> Element<'_, Message> {
        let lang = crate::explorer_tab::lang(l);
        let view = &self.material_view;
        let library = &self.library;
        let Some(m) = view.picked.as_deref().and_then(|key| library.material(key)) else {
            let hint = l.text("Kies een materiaal op de pagina om het te bewerken.", "Pick a material on the page to edit it.");
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into();
        };
        let caption = |caption: &'static str| text(caption).size(11).color(p.text_muted);
        // how it looks: the hatch of a cut through it, and its colour in the 3D model
        let [r, g, b] = m.colour;
        let solid = container(Space::new().width(Fill).height(60)).style(move |_| Palette::swatch(Color::from_rgb8(r, g, b)));
        let looks = row![
            column![caption(l.text("Doorsnede", "Section")), crate::explorer_tab::material_hatch(p, m)].spacing(2).width(Length::FillPortion(3)),
            column![caption(l.text("3D-model", "3D model")), solid].spacing(2).width(Length::FillPortion(2)),
        ]
        .spacing(8);
        let mut fields = Column::new().spacing(6);
        // its name in each language of the library
        for of in Lang::ALL {
            let now = match &view.name {
                Some((typed_in, typed)) if *typed_in == of => typed.as_str(),
                _ => m.name(of),
            };
            let input = text_input("", now).on_input(move |typed| MaterialMessage::Named(of, typed)).size(12).padding([2, 6]);
            fields = fields.push(labelled(p, lang_name(of), a11y::named(input, Aria::TextField, lang_name(of))));
        }
        // its colour: typed, or a channel at a time
        let colour_name = l.text("Kleur", "Colour");
        let typed = view.hex.clone().unwrap_or_else(|| hex(m.colour));
        fields = fields.push(labelled(p, colour_name, a11y::named(text_input("#b9b9b9", &typed).on_input(MaterialMessage::Hex).size(12).padding([2, 6]), Aria::TextField, colour_name)));
        for (channel, name) in ["R", "G", "B"].into_iter().enumerate() {
            let value = m.colour[channel];
            let set = a11y::named(slider(0..=255, value, move |value| MaterialMessage::Channel(channel, value)).on_release(MaterialMessage::Shown).width(Fill), Aria::Slider, name);
            fields = fields.push(row![text(name).size(11).color(p.text_muted).width(12), set, text(value.to_string()).size(11).color(p.text_secondary).width(26)].spacing(6).align_y(Center));
        }
        // its hatch: one of the kinds, each drawn as a section draws it and named after the
        // general library's material of that kind
        let general = self.shelf(Shelf::General);
        let hatches = row(HatchKind::ALL.map(|kind| {
            let on = m.hatch == kind;
            let name = general.material(hatch_material(kind)).map_or("", |named| named.name(lang));
            // (three to a row of the pane; a long name stays inside its tile)
            let tile = column![crate::hatch_tile(kind.pattern(crate::hatching::by_kind(library)), p), text(name).size(10).color(if on { p.text } else { p.text_secondary }).wrapping(Wrapping::None)].spacing(2).align_x(Center).width(70);
            button(container(tile).clip(true)).padding(4).style(move |_, s| if on { p.ribbon_button(true, s) } else { p.row_button(s) }).on_press(MaterialMessage::Hatch(kind)).into()
        }))
        .spacing(2)
        .wrap();
        fields = fields.push(caption(l.text("Arcering", "Hatch"))).push(hatches);
        // its grade, and what a timber class says of it
        let grade_name = l.text("Kwaliteit", "Grade");
        let grade = text_input("C24", m.grade.as_deref().unwrap_or_default()).on_input(MaterialMessage::Graded).size(12).padding([2, 6]);
        fields = fields.push(labelled(p, grade_name, a11y::named(grade, Aria::TextField, grade_name)));
        // or picked: a class of a standard, by its family
        let class_name = l.text("Klasse van een norm", "Class of a standard");
        let classes: Vec<ClassChoice> = bim_library::class::classes().iter().map(|c| ClassChoice { name: c.name.clone(), label: format!("{} · {}", family_name(c.family, l), c.name) }).collect();
        let now = m.class().and_then(|of| classes.iter().find(|c| c.name == of.name).cloned());
        let pick = pick_list(classes, now, |c: ClassChoice| MaterialMessage::Graded(c.name)).text_size(12).padding([2, 6]).width(Fill);
        fields = fields.push(labelled(p, class_name, a11y::named(pick, Aria::ComboBox, class_name)));
        if let Some(class) = m.timber_grade() {
            let strength = format!("fm,k {} · ft,0,k {} · fc,0,k {} · fv,k {} N/mm²", class.fm_k, class.ft_0_k, class.fc_0_k, class.fv_k);
            let stiffness = format!("E0,mean {} · Gmean {} N/mm² · ρk {} kg/m³", class.e_0_mean, class.g_mean, class.density());
            fields = fields.push(text(strength).size(11).color(p.text_secondary).wrapping(Wrapping::Word)).push(text(stiffness).size(11).color(p.text_secondary).wrapping(Wrapping::Word));
        }
        // what any other class says of it, its partial factors, and the standard it is from
        match m.class() {
            Some(class) => {
                let lines = class.lines();
                let skip = if m.timber_grade().is_some() { lines.len().saturating_sub(2) } else { 0 };
                for line in lines.into_iter().skip(skip) {
                    fields = fields.push(text(line).size(11).color(p.text_secondary).wrapping(Wrapping::Word));
                }
                let state = match class.source.state {
                    State::Named => l.text("De sterkte volgt uit de naam van de klasse.", "The strength follows from the name of the class."),
                    State::Derived => l.text("De waarden zijn berekend met de formules van de norm.", "The values are worked out with the formulae of the standard."),
                    State::Listed => l.text("De waarden zijn overgenomen uit de genoemde bron.", "The values are taken from the source named."),
                };
                fields = fields.push(text(state).size(11).color(p.text_muted).wrapping(Wrapping::Word));
                if !class.source.checked {
                    fields = fields.push(text(l.text("Niet nagekeken in de norm: controleer ze voor gebruik in een berekening.", "Not checked in the standard: check them before use in a calculation.")).size(11).color(p.text_muted).wrapping(Wrapping::Word));
                }
            }
            None if m.grade.is_some() => {
                fields = fields.push(text(l.text("Geen sterkteklasse van een norm: er zijn geen waarden bij.", "No strength class of a standard: it has no values.")).size(11).color(p.text_secondary).wrapping(Wrapping::Word));
            }
            None => {}
        }
        // the exposure classes of a concrete: each to be set, what the set ones stand for with
        // the least strength class of each, and whether its own class is under that
        if m.hatch == HatchKind::Concrete || m.class().is_some_and(|c| c.family == bim_library::Family::Concrete) || !m.exposure.is_empty() {
            let exposed = m.exposures();
            let classes = row(bim_library::exposure::CLASSES.iter().map(|c| {
                let on = exposed.iter().any(|e| e.name == c.name);
                let set = button(text(c.name).size(11).color(if on { p.text } else { p.text_secondary })).padding([2, 5]).style(move |_, s| if on { p.ribbon_button(true, s) } else { p.row_button(s) }).on_press(MaterialMessage::Exposed(c.name.into(), !on));
                a11y::named(set, Aria::Button, c.name).into()
            }))
            .spacing(2)
            .wrap();
            fields = fields.push(caption(l.text("Milieuklassen", "Exposure classes"))).push(classes);
            for c in &exposed {
                fields = fields.push(text(c.line(lang)).size(11).color(p.text_secondary).wrapping(Wrapping::Word));
            }
            if let Some(short) = m.below() {
                let told = format!("{} {}: {} ({})", l.text("Te zwak voor", "Too weak for"), short.name, short.least, short.source());
                fields = fields.push(text(told).size(11).color(p.accent).wrapping(Wrapping::Word));
            }
        }
        // its physics, with where they are from: taken once they have a source and a date
        let props = view.props.clone().unwrap_or_else(|| props_of(library, &m.key));
        fields = fields.push(caption(l.text("Bouwfysica", "Physics")));
        for (prop, label, hint) in [
            (Prop::Density, l.text("Dichtheid ρ (kg/m³)", "Density ρ (kg/m³)"), "2400"),
            (Prop::Conductivity, l.text("Warmtegeleiding λ (W/mK)", "Conductivity λ (W/mK)"), "0.035"),
            (Prop::SpecificHeat, l.text("Soortelijke warmte c (J/kgK)", "Specific heat c (J/kgK)"), "1030"),
            (Prop::Vapour, l.text("Dampdiffusieweerstand μ", "Vapour resistance μ"), "1"),
            (Prop::Fire, l.text("Brandklasse", "Fire class"), "A2-s1,d0"),
            (Prop::Source, l.text("Bron", "Source"), ""),
            (Prop::Date, l.text("Datum", "Date"), "2026-11-23"),
        ] {
            let input = text_input(hint, &props[prop.at()]).on_input(move |typed| MaterialMessage::Property(prop, typed)).size(12).padding([2, 6]);
            fields = fields.push(labelled(p, label, a11y::named(input, Aria::TextField, label)));
        }
        if let Some(why) = &view.props_refused {
            fields = fields.push(text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        }
        // its maker's data, with where they are from: taken once they have a source and a date
        let maker = view.maker.clone().unwrap_or_else(|| maker_of(library, &m.key));
        fields = fields.push(caption(l.text("Fabrikant", "Maker")));
        for (prop, label, hint) in [
            (MakerProp::Name, l.text("Naam van de fabrikant", "Name of the maker"), ""),
            (MakerProp::Article, l.text("Artikelnummer", "Article number"), ""),
            (MakerProp::Gtin, "GTIN", "4006381333931"),
            (MakerProp::Link, l.text("Link", "Link"), "https://"),
            (MakerProp::Source, l.text("Bron van de gegevens", "Source of the data"), ""),
            (MakerProp::Date, l.text("Datum van de gegevens", "Date of the data"), "2026-12-03"),
        ] {
            let input = text_input(hint, &maker[prop.at()]).on_input(move |typed| MaterialMessage::MakerData(prop, typed)).size(12).padding([2, 6]);
            fields = fields.push(labelled(p, label, a11y::named(input, Aria::TextField, label)));
        }
        if let Some(why) = &view.maker_refused {
            fields = fields.push(text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        }
        // its price per unit, split into what it is made up of, with where it is from
        let (price, unit, verified) = view.price.clone().unwrap_or_else(|| price_of(library, &m.key));
        fields = fields.push(caption(l.text("Kosten", "Costs")));
        let taken = library.cost(&bim_library::ifcx::material_path(&m.key)).map(|(cost, _)| cost.label());
        let prices = crate::prices::price_fields(p, l, &price, unit, verified, view.price_refused.as_deref(), taken);
        fields = fields.push(Element::from(prices).map(|message| match message {
            PriceMessage::Typed(field, typed) => MaterialMessage::Priced(field, typed),
            PriceMessage::Unit(unit) => MaterialMessage::PriceUnit(unit),
            PriceMessage::Verified(on) => MaterialMessage::PriceVerified(on),
            PriceMessage::Remove => MaterialMessage::PriceRemove,
        }));
        // its own hatch of the catalogue: the sign of its kind of material, in its colour
        let own_hatch = l.text("Eigen arcering", "Hatch of its own");
        let by_kind = SignChoice { label: l.text("volgens soort", "by its kind").to_string(), ..SignChoice::default() };
        let signs: Vec<SignChoice> = std::iter::once(by_kind)
            .chain(bim_library::hatch::of(bim_library::HatchSet::OpenAec).map(|h| SignChoice { key: Some(h.key.clone()), label: format!("{} · {}", h.sign, h.name(lang)), own: false }))
            .collect();
        let now = signs.iter().find(|c| c.key == m.sign).cloned();
        let pick = pick_list(signs, now, |c: SignChoice| MaterialMessage::Sign(c.key)).text_size(12).padding([2, 6]).width(Fill);
        fields = fields.push(labelled(p, own_hatch, a11y::named(pick, Aria::ComboBox, own_hatch)));
        if let Some(hatch) = m.catalogue_hatch() {
            fields = fields.push(crate::tile_hatch_look(hatch, p, 56.0, crate::HATCH_LOOK_SCALE));
        }
        // the hatch standard the project hatches by, and the material's hatch under it
        let standards: Vec<StandardChoice> = library.hatch_choices().iter().map(|s| StandardChoice { key: s.key.clone(), label: s.name(lang).to_string() }).collect();
        let chosen = library.hatch_standard();
        let standard_name = l.text("Standaard", "Standard");
        let now = chosen.and_then(|s| standards.iter().find(|c| c.key == s.key).cloned());
        let pick = pick_list(standards, now, |c: StandardChoice| MaterialMessage::Standard(c.key)).text_size(12).padding([2, 6]).width(Fill);
        let more_label = l.text("+ Standaard", "+ Standard");
        let more = a11y::named(button(text(more_label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(MaterialMessage::AddStandard), Aria::Button, more_label);
        // the level of detail the project's drawings show at: at 200 a cut is an outline alone
        let levels: Vec<DetailChoice> = bim_library::detail::Detail::ALL.map(|d| DetailChoice(d, format!("{} · {}", d.name(), l.text(d.says().0, d.says().1)))).to_vec();
        let now = levels.iter().find(|c| c.0 == library.shown_detail()).cloned();
        let level_name = l.text("Detailniveau van het project", "Level of detail of the project");
        let level = pick_list(levels, now, |c: DetailChoice| MaterialMessage::Detail(c.0)).text_size(12).padding([2, 6]).width(Fill);
        fields = fields.push(caption(level_name)).push(a11y::named(level, Aria::ComboBox, level_name));
        fields = fields.push(caption(l.text("Arcering volgens standaard", "Hatch by standard"))).push(labelled(p, standard_name, a11y::named(pick, Aria::ComboBox, standard_name))).push(row![Space::new().width(Fill), more]);
        if let Some(standard) = chosen {
            if !given(standard) {
                let name = l.text("Naam van de standaard", "Name of the standard");
                let typed = view.standard.clone().unwrap_or_else(|| standard.name(lang).to_string());
                fields = fields.push(labelled(p, name, a11y::named(text_input("", &typed).on_input(MaterialMessage::StandardNamed).size(12).padding([2, 6]), Aria::TextField, name)));
            }
            let own = standard.of(m);
            let choices = |none: &'static str| -> Vec<SignChoice> {
                let own = SignChoice { key: None, own: true, label: l.text("eigen lijnen", "lines of its own").to_string() };
                [SignChoice { label: none.to_string(), ..SignChoice::default() }, own]
                    .into_iter()
                    .chain(bim_library::hatch::catalogue().iter().map(|h| SignChoice { key: Some(h.key.clone()), label: format!("{} · {} · {}", h.set.name(), h.sign, h.name(lang)), own: false }))
                    .collect()
            };
            let cut_name = l.text("Doorsnede", "Section");
            let cuts = choices(l.text("volgens soort", "by its kind"));
            let now = cuts.iter().find(|c| if own.lines.is_some() { c.own } else { !c.own && c.key == own.cut }).cloned();
            let pick = pick_list(cuts, now, |c: SignChoice| if c.own { MaterialMessage::OwnLines(HatchSide::Cut) } else { MaterialMessage::Cut(c.key) }).text_size(12).padding([2, 6]).width(Fill);
            fields = fields.push(labelled(p, cut_name, a11y::named(pick, Aria::ComboBox, cut_name)));
            if let Some(hatch) = own.cut_hatch() {
                fields = fields.push(crate::tile_hatch_look(hatch, p, 56.0, crate::HATCH_LOOK_SCALE));
            } else if let Some(lines) = own.lines {
                fields = fields.push(self.line_fields(p, l, HatchSide::Cut, lines));
            } else if let Some(by_kind) = standard.pattern(m) {
                fields = fields.push(crate::hatch_look(by_kind, p, 56.0));
            }
            let face_name = l.text("Aanzicht", "Face seen");
            let faces = choices(l.text("geen arcering", "no hatch"));
            let now = faces.iter().find(|c| if own.face_lines.is_some() { c.own } else { !c.own && c.key == own.face }).cloned();
            let pick = pick_list(faces, now, |c: SignChoice| if c.own { MaterialMessage::OwnLines(HatchSide::Face) } else { MaterialMessage::Face(c.key) }).text_size(12).padding([2, 6]).width(Fill);
            fields = fields.push(labelled(p, face_name, a11y::named(pick, Aria::ComboBox, face_name)));
            if let Some(hatch) = own.face_hatch() {
                fields = fields.push(crate::tile_hatch_look(hatch, p, 56.0, crate::HATCH_LOOK_SCALE));
            } else if let Some(lines) = own.face_lines {
                fields = fields.push(self.line_fields(p, l, HatchSide::Face, lines));
            }
            let from_name = l.text("Arceren vanaf schaal 1 :", "Hatched from scale 1 :");
            let typed = view.from.clone().unwrap_or_else(|| if own.from > 0.0 { own.from.to_string() } else { String::new() });
            let always = l.text("altijd", "always");
            fields = fields.push(labelled(p, from_name, a11y::named(text_input(always, &typed).on_input(MaterialMessage::From).size(12).padding([2, 6]), Aria::TextField, from_name)));
            let below_name = l.text("Op een kleinere tekening", "On a smaller drawing");
            let below = row([(Below::Fill, l.text("vulling", "fill")), (Below::Nothing, l.text("niets", "nothing"))].map(|(below, label)| {
                let on = own.below == below;
                a11y::named(button(text(label).size(12).color(if on { p.text } else { p.text_secondary })).padding([3, 8]).style(move |_, s| if on { p.ribbon_button(true, s) } else { p.row_button(s) }).on_press(MaterialMessage::Below(below)), Aria::Button, label)
            }))
            .spacing(2);
            fields = fields.push(labelled(p, below_name, below.into()));
            if m.hatches.contains_key(&standard.key) {
                let usual = l.text("Volgens het teken van het materiaal", "By the material's sign");
                fields = fields.push(a11y::named(button(text(usual).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(MaterialMessage::Usual), Aria::Button, usual));
            }
        }
        // what is made of it
        let kinds = [l.text("Opbouwen", "Build-ups"), l.text("Staaftypen", "Linear types"), l.text("Systemen", "Systems"), l.text("Objecten", "Objects"), l.text("Verbindingen", "Connections"), l.text("Installaties", "Services"), l.text("Isolatie en bekleding", "Insulation and lining")];
        let made: Vec<String> = kinds.into_iter().zip(users(library, &m.key)).filter(|(_, count)| *count > 0).map(|(what, count)| format!("{what} {count}")).collect();
        let made = if made.is_empty() { l.text("geen type", "no type").to_string() } else { made.join(" · ") };
        fields = fields.push(labelled(p, l.text("Gebruikt door", "Used by"), text(made).size(12).color(p.text_secondary).wrapping(Wrapping::Word).into()));
        let act = |label: &'static str, message: MaterialMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        let held = view.in_use.map(|used| {
            let held = l.text("Niet verwijderd: het materiaal is nog in gebruik. Aantal types:", "Not removed: the material is still in use. Number of types:");
            text(format!("{held} {used}")).size(11).color(p.accent).wrapping(Wrapping::Word)
        });
        let editor = fields.push(row![act(l.text("Dupliceren", "Duplicate"), MaterialMessage::Duplicate), act(l.text("Verwijderen", "Remove"), MaterialMessage::Remove), Space::new().width(Fill)].spacing(4)).push(held);
        let pane = column![
            text(m.name(lang)).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            text(format!("IfcMaterial · {}", m.key)).size(11).color(p.text_muted),
            looks,
            Element::from(editor).map(Message::Material),
        ]
        .spacing(8);
        container(pane).padding(8).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_is_typed_with_or_without_its_one() {
        assert_eq!((scale_of("100"), scale_of("1:50"), scale_of(" 1 : 200 "), scale_of(""), scale_of("12,5")), (Some(100.0), Some(50.0), Some(200.0), Some(0.0), Some(12.5)));
        assert_eq!((scale_of("-5"), scale_of("x"), scale_of("1:")), (None, None, None));
    }

    #[test]
    fn the_dutch_library_has_the_usual_layered_build_ups() {
        let app = App::default();
        let dutch = app.shelf(Shelf::Netherlands);
        let cavity = dutch.buildup("nl.wall.cavity-mineral-wool-sand-lime-100").expect("a cavity wall");
        assert_eq!((cavity.layers.len(), cavity.nlsfb(&dutch.materials).as_str()), (4, "21"));
        assert_eq!(dutch.buildups.iter().filter(|b| b.id.starts_with("nl.")).count(), bim_library::dutch::buildups().len());
    }

    #[test]
    fn a_colour_is_typed_as_six_hexadecimal_digits() {
        assert_eq!(hex([185, 185, 185]), "#b9b9b9");
        assert_eq!((colour_of("#A0522D"), colour_of(" a0522d ")), (Some([160, 82, 45]), Some([160, 82, 45])));
        // not while it is being typed, and not what is no colour
        assert_eq!((colour_of("#a05"), colour_of("#a0522dff"), colour_of("#a0522g"), colour_of("")), (None, None, None, None));
    }

}
