//! A label type changed from the right pane: what its labels say (which fields, with what
//! between, before and after them), how large, what is drawn round them, whether they have a
//! leader and where they stand by their element. Every label of the type follows at once.

use crate::app::common::view_props::{pick_row, said_field, Choice};
use crate::app::{App, Message};
use crate::document::{LabelField, LabelType};
use crate::theme::Palette;
use bim_library::annotate::{Frame, Place};
use iced::widget::text::Wrapping;
use iced::widget::{container, row, text, text_input, Column, Row};
use iced::{Center, Element, Length};
use openaec_ui::design::a11y::{action::button, menu::pick_list};
use openaec_ui::Language;

/// What is typed of a label type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTypeText {
    Name,
    /// What stands between two fields, before the first and after the last.
    Separator,
    Prefix,
    Suffix,
    /// The height of its letters, in millimetres on paper.
    Size,
    /// A text of its own, or a property as `=Name`, that becomes a field.
    Added,
}

/// What the pane changes of a label type.
#[derive(Debug, Clone, PartialEq)]
pub enum LabelTypeChange {
    /// Shows or hides what can be changed.
    Open,
    /// Another one like it, for the label picked.
    Copy,
    Typed(LabelTypeText, String),
    /// Puts a field at its end, or takes the one at that place off.
    Add(LabelField),
    Drop(usize),
    Frame(Frame),
    Place(Place),
    Leader(bool),
    /// The text type its letters are of; none: letters of a height of its own.
    TextType(Option<String>),
}

/// What a field is called.
pub fn field_name(field: &LabelField, l: Language) -> String {
    match field {
        LabelField::Name => l.text("Naam", "Name"),
        LabelField::Class => l.text("IFC-klasse", "IFC class"),
        LabelField::Profile => l.text("Profiel", "Profile"),
        LabelField::Grade => l.text("Sterkteklasse", "Strength class"),
        LabelField::Mark => l.text("Merk", "Mark"),
        LabelField::Level => l.text("Niveau", "Level"),
        LabelField::Length => l.text("Lengte", "Length"),
        LabelField::Height => l.text("Hoogte", "Height"),
        LabelField::Thickness => l.text("Dikte", "Thickness"),
        LabelField::Reinforcement => l.text("Wapening", "Reinforcement"),
        LabelField::Designation => l.text("Aanduiding", "Designation"),
        LabelField::Code => l.text("NL-SfB-code", "NL-SfB code"),
        LabelField::Material => l.text("Materiaal", "Material"),
        LabelField::Area => l.text("Oppervlak", "Area"),
        LabelField::TopOfSteel => l.text("Bovenkant staal", "Top of steel"),
        LabelField::Property(name) => return format!("={name}"),
        LabelField::Text(words) => return format!("“{words}”"),
    }
    .to_string()
}

/// `ty` with `typed` in `what`; none while that says nothing it can have (its name is not
/// changed here, but with its labels: [`crate::document::Document::rename_label_type`]).
pub fn retyped(ty: &LabelType, what: LabelTypeText, typed: &str) -> Option<LabelType> {
    let mut out = ty.clone();
    match what {
        LabelTypeText::Name | LabelTypeText::Added => return None,
        LabelTypeText::Separator => out.separator = typed.to_string(),
        LabelTypeText::Prefix => out.prefix = typed.to_string(),
        LabelTypeText::Suffix => out.suffix = typed.to_string(),
        LabelTypeText::Size => {
            out.size = crate::document::typed_number(typed).filter(|mm| (0.5..=50.0).contains(mm))? / 1000.0;
            // (a height of its own: no longer that of a text type)
            if out.text_type.take().is_some() {
                out.face = Default::default();
            }
        }
    }
    Some(out)
}

fn typed_of(ty: &LabelType, what: LabelTypeText) -> String {
    match what {
        LabelTypeText::Name => ty.name.clone(),
        LabelTypeText::Separator => ty.separator.clone(),
        LabelTypeText::Prefix => ty.prefix.clone(),
        LabelTypeText::Suffix => ty.suffix.clone(),
        LabelTypeText::Size => ((ty.size * 1e5).round() / 100.0).to_string(),
        LabelTypeText::Added => String::new(),
    }
}

impl App {
    /// Changes label type `name` as the pane asks; the labels of that type follow.
    pub fn change_label_type(&mut self, name: &str, change: LabelTypeChange) {
        use LabelTypeChange as C;
        let Some(mut ty) = self.document.label_type(name) else { return };
        let typed = self.modeller.label_type_typed.take();
        match change {
            C::Open => {
                self.modeller.label_type_open = !self.modeller.label_type_open;
                return;
            }
            C::Copy => {
                let free = bim_library::first_free(2, |n| format!("{name} ({n})"), |n| self.document.label_type(n).is_some());
                ty.name.clone_from(&free);
                self.document.set_label_type(ty);
                self.modeller.label_type_open = true;
                self.label_type.clone_from(&free);
                if let Some((view, index)) = self.picked_label() {
                    if let Some(label) = self.document.view_labels_mut(&view).and_then(|l| l.get_mut(index)) {
                        label.ty = free;
                    }
                }
            }
            C::Typed(LabelTypeText::Name, text) => {
                if self.document.rename_label_type(name, &text) {
                    if self.label_type == name {
                        self.label_type = text.trim().to_string();
                    }
                    self.modeller.label_type_typed = Some((text.trim().to_string(), LabelTypeText::Name, text));
                } else {
                    self.modeller.label_type_typed = Some((name.to_string(), LabelTypeText::Name, text));
                    return;
                }
            }
            C::Typed(what, text) => {
                let next = retyped(&ty, what, &text);
                self.modeller.label_type_typed = Some((name.to_string(), what, text));
                match next {
                    Some(mut next) => {
                        // (no longer the letters of a text type: those of the house style)
                        if ty.text_type.is_some() && next.text_type.is_none() {
                            next.face = self.house_face();
                        }
                        self.document.set_label_type(next);
                    }
                    None => return,
                }
            }
            C::Add(field) => {
                // (what was typed to be added is added now)
                self.modeller.label_type_typed = typed.filter(|(_, what, _)| *what != LabelTypeText::Added);
                ty.fields.push(field);
                self.document.set_label_type(ty);
            }
            C::Drop(k) if k < ty.fields.len() => {
                ty.fields.remove(k);
                self.document.set_label_type(ty);
            }
            C::Drop(_) => return,
            C::Frame(frame) => {
                ty.frame = frame;
                self.document.set_label_type(ty);
            }
            C::Place(place) => {
                ty.place = place;
                self.document.set_label_type(ty);
            }
            C::TextType(of) => {
                if of.is_none() && ty.text_type.is_some() {
                    ty.face = self.house_face();
                }
                ty.text_type = of;
                self.document.set_label_type(ty);
            }
            C::Leader(on) => {
                ty.leader = on;
                self.document.set_label_type(ty);
            }
        }
        self.tag_plans();
    }

    /// The label picked on the view shown: its view and its place among the labels there.
    pub fn picked_label(&self) -> Option<(String, usize)> {
        let view = self.shown_view()?;
        match self.mark_pick? {
            crate::app::marks::MarkPick::Note(k) => Some((view.to_string(), self.document.label_of_text(view, k)?)),
            _ => None,
        }
    }

    /// What can be changed of label type `name`, under a button that shows it.
    pub fn label_type_rows(&self, name: &str, p: Palette, l: Language) -> Element<'static, Message> {
        use LabelTypeChange as C;
        let Some(ty) = self.document.label_type(name) else { return Column::new().into() };
        let of = name.to_string();
        let send = move |change: C| Message::EditLabelType(of.clone(), change);
        let hint = |t: &'static str| text(t).size(11).color(p.text_secondary);
        let small = |words: String, on: bool, message: Message| -> Element<'static, Message> { button(text(words).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(message).into() };
        let wrap = |all: Vec<Element<'static, Message>>| Row::with_children(all).spacing(4).wrap();
        let open = self.modeller.label_type_open;
        let mut rows = Column::new().spacing(6).push(wrap(vec![
            small(l.text("Type wijzigen", "Edit type").to_string(), open, send(C::Open)),
            small(l.text("Nieuw type hiervan", "New type from this").to_string(), false, send(C::Copy)),
        ]));
        if !open {
            return rows.into();
        }
        let typed = |label: &'static str, what: LabelTypeText| {
            let shown = self.modeller.label_type_typed.as_ref().filter(|(n, w, _)| n == name && *w == what).map_or_else(|| typed_of(&ty, what), |(_, _, t)| t.clone());
            let send = send.clone();
            row![
                text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)),
                container(said_field(text_input("", &shown).on_input(move |t| send(C::Typed(what, t))).size(12).padding([2, 6]), label, &shown)).width(Length::FillPortion(3)),
            ]
            .spacing(8)
            .align_y(Center)
        };
        rows = rows.push(hint(l.text("Alle labels van dit type veranderen mee.", "Every label of this type changes with it.")));
        rows = rows.push(typed(l.text("Typenaam", "Type name"), LabelTypeText::Name));
        // its fields in order; a press takes one off
        rows = rows.push(hint(l.text("Velden (klik om weg te halen)", "Fields (click to take off)")));
        rows = rows.push(wrap(ty.fields.iter().enumerate().map(|(k, field)| small(format!("{} ×", field_name(field, l)), false, send(C::Drop(k)))).collect()));
        let fields: Vec<Choice> = LabelField::ALL.iter().map(|f| Choice { key: f.key(), label: field_name(f, l) }).collect();
        let label = l.text("Veld erbij", "Add a field");
        let add = send.clone();
        let pick = pick_list(fields, None::<Choice>, move |c: Choice| add(C::Add(LabelField::from_key(&c.key).unwrap_or(LabelField::Name)))).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
        rows = rows.push(pick_row(p, label, pick.into()));
        // a text of one's own, or a property
        let words = self.modeller.label_type_typed.as_ref().filter(|(n, w, _)| n == name && *w == LabelTypeText::Added).map_or(String::new(), |(_, _, t)| t.clone());
        let named = l.text("Eigen tekst, of =eigenschap (Enter)", "Text of your own, or =property (Enter)");
        let typing = send.clone();
        let mut input = text_input("", &words).on_input(move |t| typing(C::Typed(LabelTypeText::Added, t))).size(12).padding([3, 6]);
        if let Some(field) = field_typed(&words) {
            input = input.on_submit(send(C::Add(field)));
        }
        rows = rows.push(hint(named)).push(said_field(input, named, &words));
        rows = rows
            .push(typed(l.text("Tussen de velden", "Between the fields"), LabelTypeText::Separator))
            .push(typed(l.text("Ervoor", "Before"), LabelTypeText::Prefix))
            .push(typed(l.text("Erachter", "After"), LabelTypeText::Suffix))
            .push(typed(l.text("Letterhoogte (mm)", "Text height (mm)"), LabelTypeText::Size));
        {
            // the text types of the document, whose height and typeface it can take over
            let own = Choice { key: String::new(), label: l.text("Eigen letterhoogte", "Height of its own").to_string() };
            let all: Vec<Choice> = std::iter::once(own).chain(self.document.text_types().iter().map(|t| Choice { key: t.name.clone(), label: t.name.clone() })).collect();
            let now = all.iter().find(|c| c.key == ty.text_type.as_deref().unwrap_or_default()).cloned();
            let (label, give) = (l.text("Tekststijl", "Text style"), send.clone());
            let pick = pick_list(all, now, move |c: Choice| give(C::TextType(Some(c.key).filter(|k| !k.is_empty())))).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
            rows = rows.push(pick_row(p, label, pick.into()));
        }
        let frames = [
            (Frame::None, l.text("Geen kader", "No frame")), (Frame::Rectangle, l.text("Rechthoek", "Rectangle")), (Frame::Rounded, l.text("Afgeronde rechthoek", "Rounded rectangle")),
            (Frame::Circle, l.text("Cirkel", "Circle")), (Frame::Hexagon, l.text("Zeshoek", "Hexagon")),
        ];
        let places = [
            (Place::Centre, l.text("In het midden", "At the centre")), (Place::Along, l.text("Langs het element", "Along the element")), (Place::Above, l.text("Boven", "Above")),
            (Place::Below, l.text("Onder", "Below")), (Place::Left, l.text("Links", "Left")), (Place::Right, l.text("Rechts", "Right")),
            (Place::Swing, l.text("In de draaicirkel van een deur", "In the swing of a door")),
        ];
        let listed = |all: Vec<&'static str>| -> Vec<Choice> { all.into_iter().enumerate().map(|(k, label)| Choice { key: k.to_string(), label: label.to_string() }).collect() };
        let place_in = |c: &Choice| c.key.parse::<usize>().unwrap_or(0);
        let (all, label, give) = (listed(frames.iter().map(|f| f.1).collect()), l.text("Kader", "Frame"), send.clone());
        let now = frames.iter().position(|f| f.0 == ty.frame).and_then(|k| all.get(k).cloned());
        let kinds = frames.map(|f| f.0);
        let pick = pick_list(all, now, move |c: Choice| give(C::Frame(kinds[place_in(&c).min(kinds.len() - 1)]))).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
        rows = rows.push(pick_row(p, label, pick.into()));
        let (all, label, give) = (listed(places.iter().map(|f| f.1).collect()), l.text("Plaats", "Place"), send.clone());
        let now = places.iter().position(|f| f.0 == ty.place).and_then(|k| all.get(k).cloned());
        let kinds = places.map(|f| f.0);
        let pick = pick_list(all, now, move |c: Choice| give(C::Place(kinds[place_in(&c).min(kinds.len() - 1)]))).label(label).text_size(12).padding([2, 6]).width(Length::FillPortion(3));
        rows = rows.push(pick_row(p, label, pick.into()));
        rows.push(wrap(vec![small(l.text("Aanwijslijn", "Leader").to_string(), ty.leader, send(C::Leader(!ty.leader)))])).into()
    }
}

/// The field words typed by hand become: `=Name` the property of that name, else that text.
fn field_typed(words: &str) -> Option<LabelField> {
    match words.trim().strip_prefix('=') {
        Some(name) => Some(name.trim()).filter(|n| !n.is_empty()).map(|n| LabelField::Property(n.to_string())),
        None => Some(words.trim()).filter(|w| !w.is_empty()).map(|w| LabelField::Text(w.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_of_a_label_type_is_taken_once_it_says_something() {
        let ty = LabelType::defaults().remove(0);
        let size = |t: &str| retyped(&ty, LabelTypeText::Size, t).map(|t| typed_of(&t, LabelTypeText::Size));
        assert_eq!((size("3,5").as_deref(), size("0"), size("wide")), (Some("3.5"), None, None));
        for what in [LabelTypeText::Separator, LabelTypeText::Prefix, LabelTypeText::Suffix] {
            assert_eq!(typed_of(&retyped(&ty, what, " / ").unwrap(), what), " / ");
        }
        assert_eq!(field_typed(" =Fire rating "), Some(LabelField::Property("Fire rating".into())));
        assert_eq!((field_typed("d="), field_typed(" "), field_typed("=")), (Some(LabelField::Text("d=".into())), None, None));
    }
}
