//! The steps of a connection type that is made of them (`bim_library::steps`) in the right pane:
//! each with its sizes to type, what is done with its body, and a button to take it away; below
//! them the steps to add.

use crate::app::kinds::library::connections::{ConnectionMessage, Field, StepField};
use crate::theme::Palette;
use bim_library::connection::ConnectionType;
use bim_library::steps::{Act, Along, Repeat, Size, Step};
use bim_library::Lang;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, text_input};
use iced::{Center, Element, Fill, Length};
use openaec_ui::design::a11y::menu::pick_list;
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

/// A choice of a list, under its name.
#[derive(Debug, Clone, PartialEq)]
struct Named<T>(T, &'static str);

impl<T> std::fmt::Display for Named<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

fn mm(v: f64) -> String {
    bim_library::millimetres(v, Lang::En)
}

/// The three sizes of a place on one line: `25 | 0 | -0.5h - 25`.
fn three(of: &[Size; 3], lang: Lang) -> String {
    of.iter().map(|s| s.text(lang)).collect::<Vec<_>>().join(" | ")
}

/// What `step` is, on one line.
pub(crate) fn said(step: &Step, lang: Lang) -> String {
    let times = |r: &Repeat| if r.count == 1 { String::new() } else { format!("{} × ", r.count) };
    match step {
        Step::Stop { gap } => gap.text(lang),
        Step::Block { size, repeat, .. } => format!("{}{}", times(repeat), three(size, lang)),
        Step::Rod { diameter, length, repeat, .. } => format!("{}Ø{} × {}", times(repeat), mm(*diameter), length.text(lang)),
        Step::Bolt { diameter, repeat, .. } => format!("{}M{}", times(repeat), mm(*diameter)),
    }
}

/// What is typed into `field` put on `step`; false where it is no size, or the step has none such.
pub(crate) fn put(step: &mut Step, field: StepField, typed: &str) -> bool {
    use StepField as F;
    if let F::Diameter | F::Hole = field {
        let to = match (step, field) {
            (Step::Rod { diameter, .. } | Step::Bolt { diameter, .. }, F::Diameter) => diameter,
            (Step::Bolt { hole, .. }, F::Hole) => hole,
            _ => return false,
        };
        return crate::document::typed_number(typed).map(|v| *to = v / 1000.0).is_some();
    }
    if field == F::Count {
        let (Step::Block { repeat, .. } | Step::Rod { repeat, .. } | Step::Bolt { repeat, .. }) = step else { return false };
        return typed.trim().parse().map(|n| repeat.count = n).is_ok();
    }
    let Some(size) = Size::typed(typed) else { return false };
    let to = match (step, field) {
        (Step::Stop { gap }, F::Gap) => Some(gap),
        (Step::Block { at, .. } | Step::Rod { at, .. } | Step::Bolt { at, .. }, F::At(k)) => at.get_mut(k),
        (Step::Block { size, .. }, F::Size(k)) => size.get_mut(k),
        (Step::Rod { length, .. } | Step::Bolt { grip: length, .. }, F::Length) => Some(length),
        (Step::Block { repeat, .. } | Step::Rod { repeat, .. } | Step::Bolt { repeat, .. }, F::By(k)) => repeat.by.get_mut(k),
        _ => None,
    };
    to.map(|to| *to = size).is_some()
}

/// The fields of `step`, line by line: what the line says, and its fields with what they show.
fn lines(step: &Step, l: Language) -> Vec<(&'static str, Vec<(StepField, String)>)> {
    use StepField as F;
    let size = |s: &Size| s.text(Lang::En);
    let places = |of: &[Size; 3], field: fn(usize) -> F| of.iter().enumerate().map(|(k, s)| (field(k), size(s))).collect::<Vec<_>>();
    let mut lines = Vec::new();
    let repeat = match step {
        Step::Stop { gap } => return vec![(l.text("Ruimte tot het vlak", "Gap to the face"), vec![(F::Gap, size(gap))])],
        Step::Block { at, size: of, repeat, .. } => {
            lines.push((l.text("Midden: uit, dwars, op", "Middle: out, across, up"), places(at, F::At)));
            lines.push((l.text("Maat: uit, dwars, op", "Size: out, across, up"), places(of, F::Size)));
            repeat
        }
        Step::Rod { at, diameter, length, repeat, .. } => {
            lines.push((l.text("Midden: uit, dwars, op", "Middle: out, across, up"), places(at, F::At)));
            lines.push((l.text("Diameter, lengte", "Diameter, length"), vec![(F::Diameter, mm(*diameter)), (F::Length, size(length))]));
            repeat
        }
        Step::Bolt { at, diameter, hole, grip, repeat, .. } => {
            lines.push((l.text("Midden: uit, dwars, op", "Middle: out, across, up"), places(at, F::At)));
            lines.push((l.text("Bout, gat, klemlengte", "Bolt, hole, grip"), vec![(F::Diameter, mm(*diameter)), (F::Hole, mm(*hole)), (F::Length, size(grip))]));
            repeat
        }
    };
    lines.push((l.text("Aantal", "Count"), vec![(F::Count, repeat.count.to_string())]));
    if repeat.count > 1 {
        lines.push((l.text("Om de: uit, dwars, op", "Apart: out, across, up"), places(&repeat.by, F::By)));
    }
    lines
}

/// The steps of `connection`, a type of the project, to change; `draft`: what is typed in a field
/// that does not hold together yet.
pub(crate) fn rows<'a>(p: Palette, l: Language, connection: &ConnectionType, draft: Option<&(Field, String)>) -> Element<'a, ConnectionMessage> {
    let act = |label: &'static str, message: ConnectionMessage| a11y::named(button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message), Aria::Button, label);
    let hint = l.text("Maten in mm; b, h en d zijn de breedte en de hoogte van wat stopt en de diepte van wat doorloopt: 50 + 0,5h.", "Sizes in mm; b, h and d are the width and the height of what stops and the depth of what runs through: 50 + 0.5h.");
    let mut pane = column![text(l.text("Stappen", "Steps")).size(12).color(p.text), text(hint).size(11).color(p.text_muted).wrapping(Wrapping::Word)].spacing(4);
    for (k, step) in connection.steps.iter().enumerate() {
        let (nl, en) = step.names();
        pane = pane.push(row![text(format!("{}. {}", k + 1, l.text(nl, en))).size(12).color(p.text).width(Fill), act(l.text("Stap weg", "Remove step"), ConnectionMessage::RemoveStep(k))].align_y(Center));
        for (label, fields) in lines(step, l) {
            let mut line = row![].spacing(4);
            for (of, value) in fields {
                let field = Field::Step(k, of);
                let value = draft.filter(|(at, _)| *at == field).map_or(value, |(_, typed)| typed.clone());
                line = line.push(a11y::named(text_input("", &value).on_input(move |typed| ConnectionMessage::Typed(field, typed)).size(12).padding([2, 4]), Aria::TextField, label));
            }
            pane = pane.push(row![text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2)), container(line).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        }
        if let Step::Rod { along, .. } | Step::Bolt { along, .. } = step {
            let ways = [(Along::Out, l.text("uit het vlak", "out of the face")), (Along::Across, l.text("dwars", "across")), (Along::Up, l.text("omhoog", "up"))].map(|(a, name)| Named(a, name));
            let now = ways.iter().find(|n| n.0 == *along).cloned();
            let pick = pick_list(ways.to_vec(), now, move |n: Named<Along>| ConnectionMessage::StepAlong(k, n.0)).text_size(12).padding([2, 6]).width(Fill);
            pane = pane.push(a11y::named(pick, Aria::ComboBox, l.text("Richting", "Direction")));
        }
        if let Step::Block { act: now, .. } | Step::Rod { act: now, .. } = step {
            let acts: Vec<Named<Act>> = Act::ALL.iter().map(|a| Named(*a, l.text(a.names().0, a.names().1))).collect();
            let now = acts.iter().find(|n| n.0 == *now).cloned();
            let pick = pick_list(acts, now, move |n: Named<Act>| ConnectionMessage::StepAct(k, n.0)).text_size(12).padding([2, 6]).width(Fill);
            pane = pane.push(a11y::named(pick, Aria::ComboBox, l.text("Wat ermee gebeurt", "What is done with it")));
        }
    }
    // a step to add, of a size to begin with
    let material = connection.material.clone();
    let at = [Size::of(0.05), Size::NONE, Size::NONE];
    let block = Step::Block { at, size: [Size::of(0.1), Size::wide(1.0, 0.0), Size::of(0.01)], act: Act::Part, material: material.clone(), repeat: Repeat::default() };
    let rod = Step::Rod { at, along: Along::Across, diameter: 0.02, length: Size::wide(1.0, 0.0), act: Act::Part, material, repeat: Repeat::default() };
    let bolt = Step::Bolt { at, along: Along::Across, diameter: 0.016, hole: 0.018, grip: Size::wide(1.0, 0.0), repeat: Repeat::default() };
    let mut add = row![act(l.text("+ Blok", "+ Block"), ConnectionMessage::AddStep(block)), act(l.text("+ Staaf", "+ Rod"), ConnectionMessage::AddStep(rod)), act(l.text("+ Bout", "+ Bolt"), ConnectionMessage::AddStep(bolt))].spacing(4);
    if !connection.steps.iter().any(|s| matches!(s, Step::Stop { .. })) {
        add = add.push(act(l.text("+ Eind", "+ End"), ConnectionMessage::AddStep(Step::Stop { gap: Size::NONE })));
    }
    pane.push(add.wrap()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_of_a_step_takes_what_it_shows() {
        let bolt = Step::Bolt { at: [Size::of(0.05), Size::NONE, Size::high(0.25, 0.0)], along: Along::Up, diameter: 0.016, hole: 0.018, grip: Size::wide(1.0, 0.01), repeat: Repeat::up(2, Size::of(0.08)) };
        for step in bim_library::steps::on_a_bearer().into_iter().chain([bolt]) {
            for (label, fields) in lines(&step, Language::English) {
                for (field, shown) in fields {
                    let mut again = step.clone();
                    assert!(put(&mut again, field, &shown), "{label}: {shown}");
                    assert_eq!(again, step, "{label}: {shown}");
                    assert!(!put(&mut again, field, "wide"), "{label}");
                }
            }
        }
        let mut end = Step::Stop { gap: Size::NONE };
        assert!(put(&mut end, StepField::Gap, "-0,5d") && end == Step::Stop { gap: Size::deep(-0.5, 0.0) });
        assert!(!put(&mut end, StepField::Hole, "12"));
    }
}
