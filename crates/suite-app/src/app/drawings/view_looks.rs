//! How a view of a drawing looks, set for that view alone in the right pane
//! (`crate::drawing::view_look`), the sizes of a type of dimension, and where a view stands on its
//! sheet to the tenth of a millimetre. What is typed counts as soon as it says something; until
//! then the field keeps it.

use crate::app::common::view_props::Choice;
use crate::app::{App, Message};
use crate::document::DimensionStyle;
use crate::drawing::view_look::{self, ClassLook, ClassPart, Drawn, Field};
use crate::theme::Palette;
use iced::widget::{Column, Row};
use iced::Element;
use openaec_ui::design::widgets as w;
use openaec_ui::Language;
use std::sync::Arc;

/// Where the rows of [`App::look_rows`] lie in the pane at the right, whose list scrolls under
/// [`PANE`].
pub const LOOKS: iced::widget::Id = iced::widget::Id::new("view-looks");
pub const PANE: iced::widget::Id = iced::widget::Id::new("properties");

/// The scale (1 : this) from which a structural plan draws a beam as its line: one of 200 mm wide
/// is a millimetre on paper there. The suite's own choice; no standard says it.
const LINED_FROM: f64 = 200.0;

/// Scrolls the pane at the right to the rows of [`App::look_rows`]; nothing when it has none.
#[derive(Default)]
pub struct ToLooks {
    pane: Option<f32>,
    rows: Option<f32>,
}

impl<T: 'static> iced::advanced::widget::Operation<T> for ToLooks {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<T>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle) {
        if id == Some(&LOOKS) {
            self.rows = Some(bounds.y);
        }
    }

    fn scrollable(&mut self, id: Option<&iced::widget::Id>, bounds: iced::Rectangle, _: iced::Rectangle, _: iced::Vector, _: &mut dyn iced::advanced::widget::operation::Scrollable) {
        if id == Some(&PANE) {
            self.pane = Some(bounds.y);
        }
    }

    fn finish(&self) -> iced::advanced::widget::operation::Outcome<T> {
        use iced::advanced::widget::operation::{scrollable, Outcome};
        match (self.pane, self.rows) {
            (Some(pane), Some(rows)) => Outcome::Chain(Box::new(scrollable::scroll_to(PANE, scrollable::AbsoluteOffset { x: None, y: Some((rows - pane).max(0.0)) }))),
            _ => Outcome::None,
        }
    }
}

/// A size of a type of dimension, in millimetres on paper, or something of it that is on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionSize {
    Height,
    Tick,
    Extension,
    Gap,
    Overshoot,
    LabelGap,
    /// Extension lines run from what is measured.
    Witness,
    /// Nothing of the drawing shows behind the figure.
    Opaque,
}

impl DimensionSize {
    /// Those typed, in the order of the pane.
    const TYPED: [DimensionSize; 6] = [Self::Height, Self::Tick, Self::Extension, Self::Gap, Self::Overshoot, Self::LabelGap];

    fn label(self, l: Language) -> &'static str {
        match self {
            Self::Height => l.text("Cijferhoogte (mm)", "Figure height (mm)"),
            Self::Tick => l.text("Eindteken (mm)", "End mark (mm)"),
            Self::Extension => l.text("Hulplijn voorbij (mm)", "Witness line past (mm)"),
            Self::Gap => l.text("Hulplijn vrij (mm)", "Witness line gap (mm)"),
            Self::Overshoot => l.text("Maatlijn voorbij (mm)", "Dimension line past (mm)"),
            Self::LabelGap => l.text("Cijfer boven lijn (mm)", "Figure above line (mm)"),
            Self::Witness => l.text("Hulplijnen", "Witness lines"),
            Self::Opaque => l.text("Dekkend cijfer", "Opaque figure"),
        }
    }

    /// What `style` has here: millimetres, or `on`.
    pub fn typed(self, style: &DimensionStyle) -> String {
        let mm = |v: f64| ((v * 1e5).round() / 100.0).to_string();
        let flag = |on: bool| if on { "on" } else { "" }.to_string();
        match self {
            Self::Height => mm(style.paper_font_size()),
            Self::Tick => mm(style.tick_size),
            Self::Extension => mm(style.extension),
            Self::Gap => mm(style.gap),
            Self::Overshoot => mm(style.overshoot),
            Self::LabelGap => mm(style.label_gap),
            Self::Witness => flag(style.witness_lines),
            Self::Opaque => flag(style.opaque),
        }
    }

    /// `style` with `text` here; none while that is no size it can have.
    pub fn retyped(self, style: &DimensionStyle, text: &str) -> Option<DimensionStyle> {
        let size = |least: f64| crate::document::typed_number(text).filter(|v| (least..=50.0).contains(v)).map(|v| v / 1000.0);
        let mut out = style.clone();
        match self {
            Self::Height => {
                let height = size(0.5)?;
                out.size = height;
                // (a height in points gives way to the one typed)
                out.font_size_pt = style.font_size_pt.map(|_| height * 72.0 / 0.0254);
            }
            Self::Tick => out.tick_size = size(0.0)?,
            Self::Extension => out.extension = size(0.0)?,
            Self::Gap => out.gap = size(0.0)?,
            Self::Overshoot => out.overshoot = size(0.0)?,
            Self::LabelGap => out.label_gap = size(0.0)?,
            Self::Witness => out.witness_lines = text == "on",
            Self::Opaque => out.opaque = text == "on",
        }
        Some(out)
    }
}

/// A button that is on or off, and sends what it becomes.
fn switch(p: Palette, label: String, on: bool, message: impl Fn(String) -> Message) -> Element<'static, Message> {
    let next = if on { String::new() } else { "on".to_string() };
    w::toggle_chip(p.look, &label, on, Some(message(next)))
}

/// A list of how much a cut shows of an element, with what is said now; the first: `as_is`.
fn detail_row(p: Palette, l: Language, as_is: &'static str, now: &str, message: impl Fn(String) -> Message + 'static) -> Element<'static, Message> {
    let all = [
        ("", as_is),
        ("outline", l.text("Omtrek (LOD 200)", "Outline (LOD 200)")),
        ("coarse", l.text("Eén arcering", "One hatch")),
        ("layers", l.text("Lagen (LOD 350)", "Layers (LOD 350)")),
    ]
    .map(|(key, label)| Choice { key: key.into(), label: label.to_string() })
    .to_vec();
    // (all of it is drawn as its layers are)
    let now = all.iter().find(|c| c.key == if now == "full" { "layers" } else { now }).cloned();
    w::select_row(p.look, l.text("Detailniveau", "Level of detail"), all, now, move |c: Choice| message(c.key))
}

/// A label with a field to type in.
fn typed_row(p: Palette, label: &str, shown: &str, message: impl Fn(String) -> Message + 'static) -> Element<'static, Message> {
    w::text_row(p.look, label, "", shown, message, None)
}

impl App {
    /// The names of the grid lines and levels there are on view `path`.
    fn datum_names(&self, path: &str) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for datum in self.view_datums(path) {
            if !names.contains(&datum.name) {
                names.push(datum.name);
            }
        }
        names
    }

    /// Typed or switched for how view `path` looks.
    pub fn set_view_look(&mut self, path: &str, field: Field, typed: String) {
        let names = self.datum_names(path);
        if self.document.set_view_look(path, &field, &typed, &names) {
            if matches!(field, Field::Class(_, ClassPart::Drawn | ClassPart::Detail) | Field::Type(_, _, ClassPart::Hidden) | Field::Detail) {
                // its symbols and labels come or go with it
                self.tag_plans();
                self.update_units();
            }
            // what is cut may be filled or joined otherwise
            self.cut_again(path);
        }
        self.modeller.look_typed = Some((path.to_string(), field, typed));
    }

    /// What `field` of view `path` shows: what is being typed there while it says nothing or is
    /// what the view has, else what the view has.
    fn look_shown(&self, path: &str, field: &Field) -> String {
        let shown = self.document.view_presentation(path);
        if let Some((_, _, typed)) = self.modeller.look_typed.as_ref().filter(|(p, f, _)| p == path && f == field) {
            if view_look::retyped(shown, field, typed, &[]).is_none_or(|next| next == *shown) {
                return typed.clone();
            }
        }
        view_look::typed(shown, field)
    }

    /// The look of view `path` in the right pane: its lines and fill, its grid lines and levels,
    /// its caption on a sheet.
    pub fn look_rows(&self, path: &str, p: Palette, l: Language) -> Element<'static, Message> {
        let key: Arc<str> = Arc::from(path);
        let is_plan = self.document.plan(path).is_some();
        let isometric = self.document.section(path).is_some_and(|s| s.is_isometric());
        let heading = |words: &str| w::note(p.look, words);
        let typed = |label: &'static str, field: Field| {
            let (key, shown) = (key.clone(), self.look_shown(path, &field));
            typed_row(p, label, &shown, move |t| Message::ViewLook(key.clone(), field.clone(), t))
        };
        let flag = |label: String, field: Field| {
            let on = self.look_shown(path, &field) == "on";
            switch(p, label, on, |next| Message::ViewLook(key.clone(), field.clone(), next))
        };
        let wrap = |all: Vec<Element<'static, Message>>| Row::with_children(all).spacing(4).wrap();
        let mut rows = Column::new().spacing(5).push(heading(l.text("Opmaak van deze weergave (leeg: zoals de tekeningsoort)", "Look of this view (empty: as its kind of drawing)")));
        rows = rows
            .push(typed(l.text("Snijlijn (mm)", "Cut line (mm)"), Field::Cut))
            .push(typed(l.text("Aanzichtlijn (mm)", "Line beyond (mm)"), Field::Beyond))
            .push(typed(l.text("Streepjes aanzicht (mm)", "Dashes beyond (mm)"), Field::BeyondDashes))
            .push(typed(l.text("Vulling doorsnede (kleur)", "Fill of the cut (colour)"), Field::Solid));
        if !isometric {
            let of = key.clone();
            rows = rows.push(detail_row(p, l, l.text("Zoals de tekensjabloon", "As the drawing template"), &self.look_shown(path, &Field::Detail), move |t| Message::ViewLook(of.clone(), Field::Detail, t)));
        }
        let mut flags = vec![
            flag(l.text("Arcering", "Hatch").to_string(), Field::Hatched),
            flag(l.text("Eén geheel", "One piece").to_string(), Field::OnePiece),
            flag(l.text("Wapening", "Reinforcement").to_string(), Field::Bars(!is_plan)),
        ];
        if isometric {
            flags.push(flag(l.text("Vlakken in toon", "Shaded faces").to_string(), Field::Shade));
        } else {
            flags.push(flag(l.text("Stramienen en niveaus", "Grid lines and levels").to_string(), Field::Grids));
            flags.push(flag(l.text("Maten", "Dimensions").to_string(), Field::Dimensions));
            if !is_plan {
                flags.push(flag(l.text("Peilen", "Levels").to_string(), Field::Levels));
            }
        }
        if is_plan {
            flags.push(flag(l.text("Doorsnedelijnen", "Section lines").to_string(), Field::SectionMarks));
        }
        if !isometric {
            flags.push(flag(l.text("Eigen stramienopmaak", "Own grid look").to_string(), Field::Own));
        }
        rows = rows.push(wrap(flags));
        if self.look_shown(path, &Field::Own) == "on" {
            let names = self.datum_names(path);
            rows = rows.push(heading(l.text("Deze stramienen en niveaus tonen", "Show these grid lines and levels")));
            rows = rows.push(wrap(names.into_iter().map(|name| flag(name.clone(), Field::Shows(name))).collect()));
            let sides = vec![
                Choice { key: "low".into(), label: l.text("Links en onder", "Left and below").to_string() },
                Choice { key: "high".into(), label: l.text("Rechts en boven", "Right and above").to_string() },
                Choice { key: "both".into(), label: l.text("Beide kanten", "Both sides").to_string() },
            ];
            let now = self.look_shown(path, &Field::Heads);
            let now = sides.iter().find(|c| c.key == now).cloned();
            let (label, of) = (l.text("Stramienbollen", "Grid bubbles"), key.clone());
            rows = rows
                .push(w::select_row(p.look, label, sides, now, move |c: Choice| Message::ViewLook(of.clone(), Field::Heads, c.key)))
                .push(typed(l.text("Kleur stramien", "Grid colour"), Field::GridColour))
                .push(typed(l.text("Kleur niveaus", "Level colour"), Field::LevelColour));
        }
        rows = rows.push(self.class_look_rows(path, p, l));
        rows = rows.push(heading(l.text("Onderschrift op een blad", "Caption on a sheet")));
        let framed = {
            let key = key.clone();
            switch(p, l.text("Kader om uitsnede", "Frame round the crop").to_string(), self.document.view_has_sheet_frame(path), move |next| Message::ViewLook(key.clone(), Field::Frame, next))
        };
        rows = rows.push(wrap(vec![flag(l.text("Eigen onderschrift", "Own caption").to_string(), Field::Caption), framed]));
        if self.look_shown(path, &Field::Caption) == "on" {
            rows = rows
                .push(typed(l.text("Tekst (leeg: de naam)", "Text (empty: the name)"), Field::CaptionText))
                .push(typed(l.text("Tussen naam en schaal", "Between name and scale"), Field::Separator))
                .push(typed(l.text("Letterhoogte (mm)", "Text height (mm)"), Field::CaptionSize))
                .push(typed(l.text("Naar rechts (mm)", "To the right (mm)"), Field::CaptionRight))
                .push(typed(l.text("Naar boven (mm)", "Upwards (mm)"), Field::CaptionUp))
                .push(wrap(vec![
                    flag(l.text("Cursief", "Italic").to_string(), Field::CaptionItalic),
                    flag(l.text("Vet", "Bold").to_string(), Field::CaptionBold),
                ]));
        }
        iced::widget::container(rows).id(LOOKS).into()
    }

    /// The classes of the elements there are, in the order of the alphabet.
    fn look_classes(&self) -> Vec<String> {
        let layers = self.model.iter().flat_map(|m| &m.layers).filter(|layer| !layer.points && !layer.elements.is_empty());
        let all: std::collections::BTreeSet<&str> = layers.map(|layer| crate::app::drawings::templates::class_of(&layer.name)).collect();
        all.into_iter().map(str::to_string).collect()
    }

    /// The layers with the elements of a class, of every model there is.
    pub fn class_layers(&self, class: &str) -> Vec<usize> {
        let layers = self.model.iter().flat_map(|m| m.layers.iter().enumerate());
        layers.filter(|(_, layer)| crate::app::drawings::templates::class_of(&layer.name) == class).map(|(i, _)| i).collect()
    }

    /// The names of the types the elements of a class are of, in the order of the alphabet.
    fn types_of_class(&self, class: &str) -> Vec<String> {
        let Some(model) = self.model.as_deref() else { return Vec::new() };
        let mut kept = self.modeller.class_types.borrow_mut();
        if let Some((_, _, types)) = kept.as_ref().filter(|(of, named, _)| *of == model.id && named == class) {
            return types.clone();
        }
        let ids = model.layers.iter().filter(|layer| !layer.points && crate::app::drawings::templates::class_of(&layer.name) == class).flat_map(|layer| layer.elements.iter().map(|e| e.0));
        let all: std::collections::BTreeSet<String> = ids.filter_map(|id| view_look::type_name(&model.element_props(id)).map(str::to_string)).collect();
        let types: Vec<String> = all.into_iter().collect();
        *kept = Some((model.id, class.to_string(), types.clone()));
        types
    }

    /// What view `path` says itself of the elements of a type, by element.
    pub(crate) fn type_looks(&self, path: &str) -> Vec<(u64, ClassLook)> {
        let own = ClassLook::types(self.document.view_presentation(path));
        let Some(model) = self.model.as_deref().filter(|_| !own.is_empty()) else { return Vec::new() };
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for layer in &model.layers {
            let types = own.get(crate::app::drawings::templates::class_of(&layer.name));
            for &(id, _, _) in &layer.elements {
                // (an element on two layers is drawn as on its own one, the first)
                if !seen.insert(id) {
                    continue;
                }
                let Some(types) = types else { continue };
                if let Some(look) = view_look::type_name(&model.element_props(id)).and_then(|ty| types.get(ty)) {
                    out.push((id, *look));
                }
            }
        }
        out
    }

    /// The elements view `path` leaves out by their type.
    pub fn types_out(&self, path: &str) -> Vec<u64> {
        if !ClassLook::types(self.document.view_presentation(path)).values().flat_map(|types| types.values()).any(|look| look.hidden) {
            return Vec::new();
        }
        self.type_looks(path).into_iter().filter(|(_, look)| look.hidden).map(|(id, _)| id).collect()
    }

    /// Whether view `path` draws the elements of a class as one line by itself: the beams of a
    /// structural plan at a scale where their two sides would run into one.
    pub(crate) fn lined_by_scale(&self, path: &str, class: &str) -> bool {
        class == "IfcBeam" && self.document.plan(path).is_some_and(|p| p.kind == crate::document::PlanKind::Structural && p.scale >= LINED_FROM)
    }

    /// Whether view `path` can draw the elements of a class by a symbol as well as by their
    /// geometry, and which of the two it does by itself; `None` when there is nothing to choose.
    /// A floor plan has the swing of a door and the pane of a window, a structural plan the marks
    /// of its piles, an object the 2D component of its type (in a section and an elevation that of
    /// the side it sees); what runs along a line is one line, which a beam on a structural plan is by
    /// itself at a small scale. Only what is modelled here has these.
    pub fn usually_drawn(&self, path: &str, class: &str) -> Option<Drawn> {
        let is = |kind: Option<bim_core::LinearKind>| kind.is_some_and(|k| k != bim_core::LinearKind::Pile);
        let symbolised = || {
            let Some(model) = self.model.as_deref() else { return false };
            let by_symbol = &model.project.symbolised;
            let has = |k: usize| by_symbol.get(by_symbol.partition_point(|s| s.0 < k)).is_some_and(|s| s.0 == k);
            (0..model.layers.len()).any(|k| crate::app::drawings::templates::class_of(&model.layers[k].name) == class && has(k))
        };
        match (class, self.document.plan(path)) {
            (_, Some(plan)) if !plan.kind.structural() && symbolised() => Some(Drawn::Symbol),
            (_, None) if self.document.section(path).is_some() && self.has_faces(class) => Some(Drawn::Symbol),
            ("IfcPile", Some(plan)) if plan.kind.structural() => Some(if plan.pile_symbols { Drawn::Symbol } else { Drawn::Geometry }),
            _ => self.modeller.model.iter().any(|e| e.class() == class && is(e.linear_kind())).then(|| if self.lined_by_scale(path, class) { Drawn::Symbol } else { Drawn::Geometry }),
        }
    }

    /// The pens, the colour, the detail, the hatch and the halftone of a class or a type, each
    /// typed or picked for the field `of` gives; `as_is`: how one left empty is drawn.
    fn look_part_rows(&self, path: &str, of: impl Fn(ClassPart) -> Field, as_is: &'static str, p: Palette, l: Language) -> Vec<Element<'static, Message>> {
        let key: Arc<str> = Arc::from(path);
        let mut rows = Vec::new();
        for (label, part) in [(l.text("Snijlijn (mm)", "Cut line (mm)"), ClassPart::Cut), (l.text("Aanzichtlijn (mm)", "Line beyond (mm)"), ClassPart::Beyond), (l.text("Kleur", "Colour"), ClassPart::Colour)] {
            let field = of(part);
            let (key, shown) = (key.clone(), self.look_shown(path, &field));
            rows.push(typed_row(p, label, &shown, move |t| Message::ViewLook(key.clone(), field.clone(), t)));
        }
        let (at, field) = (key.clone(), of(ClassPart::Detail));
        rows.push(detail_row(p, l, as_is, &self.look_shown(path, &field), move |t| Message::ViewLook(at.clone(), field.clone(), t)));
        for (label, part) in [(l.text("Arcering", "Hatch"), ClassPart::Hatched), (l.text("Grijs", "Faint"), ClassPart::Faint)] {
            rows.push(self.said_row(path, label, of(part), [("", as_is), ("on", l.text("Aan", "On")), ("off", l.text("Uit", "Off"))], p));
        }
        rows
    }

    /// A list of what can be said in `field` of view `path`, with what is said now.
    fn said_row(&self, path: &str, label: &str, field: Field, all: [(&'static str, &'static str); 3], p: Palette) -> Element<'static, Message> {
        let key: Arc<str> = Arc::from(path);
        let said = all.map(|(key, label)| Choice { key: key.into(), label: label.to_string() }).to_vec();
        let shown = self.look_shown(path, &field);
        let now = said.iter().find(|c| c.key == shown).cloned();
        w::select_row(p.look, label, said, now, move |c: Choice| Message::ViewLook(key.clone(), field.clone(), c.key))
    }

    /// How view `path` draws the elements of one class, over its template: the class to pick, and
    /// whether it is there at all, its pens, colour, hatch and halftone; then a type of it to pick,
    /// with the same. A class or a type that has a look of its own has a dot.
    fn class_look_rows(&self, path: &str, p: Palette, l: Language) -> Element<'static, Message> {
        let shown = self.document.view_presentation(path);
        let mut own: std::collections::BTreeSet<String> = ClassLook::all(shown).into_keys().chain(ClassLook::types(shown).into_keys()).collect();
        let mut classes = self.look_classes();
        own.extend(classes.iter().filter(|class| Drawn::of(shown, class).is_some()).cloned().collect::<Vec<_>>());
        classes.extend(own.iter().filter(|class| !classes.contains(class)).cloned().collect::<Vec<_>>());
        let mut rows = Column::new().spacing(5).push(w::note(p.look, l.text("Opmaak per soort element", "Look per kind of element")));
        let mut choices = vec![Choice { key: String::new(), label: l.text("Kies een soort", "Pick a kind").to_string() }];
        choices.extend(classes.into_iter().map(|class| Choice { label: if own.contains(&class) { format!("{class} •") } else { class.clone() }, key: class }));
        let picked = self.modeller.look_class.clone().filter(|class| choices.iter().any(|c| c.key == *class));
        let now = choices.iter().find(|c| c.key == picked.as_deref().unwrap_or("")).cloned();
        rows = rows.push(w::select_row(p.look, l.text("Soort", "Kind"), choices, now, |c: Choice| Message::ViewLookClass(c.key)));
        let Some(class) = picked else { return rows.into() };

        // the switch of its layers in this view, the one of the Layers tab
        let layers = self.class_layers(&class);
        let switches = self.view_visibility(path);
        let shown = layers.iter().any(|&i| switches.get(i) == Some(&true));
        let of = class.clone();
        let switch = (!layers.is_empty()).then_some(move |on| Message::ClassShown(of.clone(), on));
        rows = rows.push(w::checkbox(p.look, l.text("Zichtbaar", "Visible"), shown, switch));
        let (symbol, geometry) = (l.text("Symbool", "Symbol"), l.text("Geometrie", "Geometry"));
        if let Some(usual) = self.usually_drawn(path, &class) {
            let usual = if usual == Drawn::Symbol { l.text("Zoals gewoonlijk (symbool)", "As usual (symbol)") } else { l.text("Zoals gewoonlijk (geometrie)", "As usual (geometry)") };
            rows = rows.push(self.said_row(path, l.text("Getekend als", "Drawn as"), Field::Class(class.clone(), ClassPart::Drawn), [("", usual), ("symbol", symbol), ("geometry", geometry)], p));
        }
        for row in self.look_part_rows(path, |part| Field::Class(class.clone(), part), l.text("Zoals de weergave", "As the view"), p, l) {
            rows = rows.push(row);
        }
        // and one of its types, over what is said of the class
        let own = ClassLook::types(self.document.view_presentation(path)).remove(&class).unwrap_or_default();
        let mut types = self.types_of_class(&class);
        types.extend(own.keys().filter(|ty| !types.contains(ty)).cloned().collect::<Vec<_>>());
        if types.is_empty() {
            return rows.into();
        }
        let mut choices = vec![Choice { key: String::new(), label: l.text("Alle typen", "All types").to_string() }];
        choices.extend(types.into_iter().map(|ty| {
            // (a type of the library is known by its key: it is listed by its name)
            let lang = crate::app::kinds::library::explorer_tab::lang(l);
            let name = self.library.object_type(&ty).map(|o| o.name(lang)).or_else(|| self.library.service_type(&ty).map(|s| s.name(lang))).unwrap_or(&ty);
            Choice { label: if own.contains_key(&ty) { format!("{name} •") } else { name.to_string() }, key: ty }
        }));
        let picked = self.modeller.look_type.clone().filter(|ty| choices.iter().any(|c| c.key == *ty));
        let now = choices.iter().find(|c| c.key == picked.as_deref().unwrap_or("")).cloned();
        rows = rows.push(w::select_row(p.look, l.text("Type", "Type"), choices, now, |c: Choice| Message::ViewLookType(c.key)));
        let Some(ty) = picked else { return rows.into() };
        let hidden = Field::Type(class.clone(), ty.clone(), ClassPart::Hidden);
        let there = self.look_shown(path, &hidden) != "on";
        let key: Arc<str> = Arc::from(path);
        rows = rows.push(w::checkbox(p.look, l.text("Type zichtbaar", "Type visible"), there, Some(move |on: bool| Message::ViewLook(key.clone(), hidden.clone(), if on { "" } else { "on" }.to_string()))));
        for row in self.look_part_rows(path, |part| Field::Type(class.clone(), ty.clone(), part), l.text("Zoals de soort", "As the kind"), p, l) {
            rows = rows.push(row);
        }
        rows.into()
    }

    /// The type of the dimension picked: its place among the styles.
    fn picked_style(&self) -> Option<usize> {
        let (view, k) = self.picked_dimension()?;
        Some(self.document.view_marks(&view)?.0.get(k)?.style)
    }

    /// Typed or switched for a size of the type of the dimension picked.
    pub fn type_dimension_size(&mut self, size: DimensionSize, typed: String) {
        let Some(at) = self.picked_style() else { return };
        if let Some(next) = size.retyped(self.document.dimension_style(at), &typed) {
            self.document.edit_dimension_style(at, |style| *style = next);
        }
        self.modeller.dimension_typed = Some((size, typed));
    }

    /// The sizes of dimension type `style` in the pane.
    pub(crate) fn dimension_size_rows(&self, style: &DimensionStyle, p: Palette, l: Language) -> Element<'static, Message> {
        let mut rows = Column::new().spacing(5);
        for size in DimensionSize::TYPED {
            let now = size.typed(style);
            let typing = self.modeller.dimension_typed.as_ref().filter(|(s, typed)| *s == size && size.retyped(style, typed).is_none_or(|next| size.typed(&next) == now));
            rows = rows.push(typed_row(p, size.label(l), typing.map_or(&now, |(_, typed)| typed), move |t| Message::DimensionSize(size, t)));
        }
        let flags = [DimensionSize::Witness, DimensionSize::Opaque].map(|size| switch(p, size.label(l).to_string(), size.typed(style) == "on", |next| Message::DimensionSize(size, next)));
        rows.push(Row::with_children(flags).spacing(4).wrap()).into()
    }

    /// Typed for how far figure `figure` of dimension `k` of view `view` stands aside, in
    /// millimetres on paper; nothing puts it back in the middle.
    pub fn type_figure_shift(&mut self, view: &str, k: usize, figure: usize, typed: String) {
        let mm = if typed.trim().is_empty() { Some(0.0) } else { millimetres(&typed) };
        if let (Some(mm), Some(dimension)) = (mm, self.document.dimension_mut(view, k)) {
            dimension.set_figure_shift(figure, mm / 1000.0);
        }
        self.modeller.figure_typed = Some((k, figure, typed));
    }

    /// The place of each figure of dimension `k` of view `view` along its line, to type.
    pub(crate) fn figure_rows(&self, view: &str, k: usize, p: Palette, l: Language) -> Element<'static, Message> {
        let mut rows = Column::new().spacing(5);
        let Some(dimension) = self.document.view_marks(view).and_then(|(all, _)| all.get(k)) else { return rows.into() };
        let count = dimension.references().count().saturating_sub(1);
        for figure in 0..count {
            let has = dimension.figure_shift(figure);
            let now = ((has * 1e5).round() / 100.0).to_string();
            let typing = self.modeller.figure_typed.as_ref().filter(|(d, f, typed)| (*d, *f) == (k, figure) && millimetres(typed).is_none_or(|mm| (mm / 1000.0 - has).abs() < 1e-9));
            let mut label = l.text("Cijfer opzij (mm)", "Figure aside (mm)").to_string();
            if count > 1 {
                label = format!("{label} {}", figure + 1);
            }
            let view: Arc<str> = Arc::from(view);
            rows = rows.push(typed_row(p, &label, typing.map_or(&now, |(_, _, typed)| typed), move |t| Message::FigureShift(view.clone(), k, figure, t)));
        }
        rows.into()
    }

    /// Typed for where view `index` of `sheet` stands: its middle, in millimetres from the lower
    /// left corner of the paper, across or up.
    pub fn type_placed(&mut self, sheet: &str, index: usize, up: bool, typed: String) {
        if let Some(mut at) = self.document.sheet(sheet).and_then(|s| s.views.get(index)).map(|v| v.at) {
            if let Some(mm) = millimetres(&typed) {
                at[usize::from(up)] = mm / 1000.0;
                self.document.put_placed(sheet, index, at);
            }
            self.modeller.place_typed = Some((up, typed));
        }
    }

    /// Where view `index` of `sheet`, whose middle is at `at`, stands, to type.
    pub(crate) fn placed_rows(&self, sheet: &Arc<str>, index: usize, at: [f64; 2], p: Palette, l: Language) -> Element<'static, Message> {
        let mut rows = Column::new().spacing(5);
        for (up, label) in [(false, l.text("Midden van links (mm)", "Middle from the left (mm)")), (true, l.text("Midden van onder (mm)", "Middle from below (mm)"))] {
            let now = ((at[usize::from(up)] * 1e5).round() / 100.0).to_string();
            let typing = self.modeller.place_typed.as_ref().filter(|(u, typed)| *u == up && millimetres(typed).is_none_or(|mm| (mm / 1000.0 - at[usize::from(up)]).abs() < 1e-9));
            let sheet = sheet.clone();
            rows = rows.push(typed_row(p, label, typing.map_or(&now, |(_, typed)| typed), move |t| Message::PlacedTyped(sheet.clone(), index, up, t)));
        }
        rows.into()
    }
}

/// A place on paper as typed.
fn millimetres(typed: &str) -> Option<f64> {
    crate::document::typed_number(typed).filter(|v| v.abs() <= 5000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_size_of_a_dimension_type_is_typed_and_read_back() {
        let mut style = DimensionStyle::standard();
        for (size, text) in [(DimensionSize::Height, "3.53"), (DimensionSize::Tick, "1"), (DimensionSize::Extension, "1.8"), (DimensionSize::Gap, "0"), (DimensionSize::Overshoot, "1.8"), (DimensionSize::LabelGap, "1.86"), (DimensionSize::Witness, ""), (DimensionSize::Opaque, "on")] {
            style = size.retyped(&style, text).unwrap();
            assert_eq!(size.typed(&style), text, "{size:?}");
            assert_eq!(size.retyped(&style, "wide").is_none(), DimensionSize::TYPED.contains(&size), "{size:?}");
        }
        // a height in points is one still
        style.font_size_pt = Some(8.0);
        let style = DimensionSize::Height.retyped(&style, "2.5").unwrap();
        assert!((style.paper_font_size() - 0.0025).abs() < 1e-9 && style.font_size_pt.is_some());
    }
}
