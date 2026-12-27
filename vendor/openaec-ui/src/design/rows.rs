//! The rows a side panel is built of: a property that is read, a property that is set, a slider,
//! a group that opens, a row that holds more than words, and the words of a panel that has
//! nothing to show. Every size comes from the look, so the text size setting reaches them all.

use super::a11y::{self, Node, Role};
use super::focus::focusable;
use super::widgets::{chip_style, row_style, select_of, slider_track, text_field_named, Density};
use super::{radius, Look};
use crate::fonts;
use crate::icons::Icon;
use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Color, Element, Length, Padding};

/// A label longer than this stands on a line of its own, over its value.
const LONG_LABEL: usize = 16;

/// A word longer than this does not fit beside a value: it would break in the middle.
const LONG_WORD: usize = 13;

/// Whether `label` stands on a line of its own.
fn stands_over(label: &str) -> bool {
    label.chars().count() > LONG_LABEL || label.split_whitespace().any(|word| word.chars().count() > LONG_WORD)
}

/// Words that go on over more lines rather than run out of the panel.
fn words<'a>(look: Look, content: &str, color: Color) -> text::Text<'a> {
    text(content.to_string()).size(look.text.body).font(fonts::BODY).color(color).wrapping(text::Wrapping::WordOrGlyph)
}

/// A property that is read: label and value side by side, 2 : 3, both over more lines when they
/// are long. A long label gets a line of its own with the value under it, set in.
pub fn value_row<'a, M: 'a>(look: Look, label: &str, value: &str) -> Element<'a, M> {
    let c = look.color;
    let (name, said) = (words(look, label, c.text_secondary), words(look, value, c.text));
    if stands_over(label) {
        return column![name, container(said).padding(Padding { left: 10.0, ..Padding::ZERO })].spacing(1).into();
    }
    row![name.width(Length::FillPortion(2)), said.width(Length::FillPortion(3))].spacing(8).into()
}

/// A property that is set: its label, and the field, the list or the tick that sets it, 2 : 3 as
/// [`value_row`]; a label with a word that would break there stands over it. The control brings
/// its own name along; a list without one takes the label.
pub fn control_row<'a, M: 'a>(look: Look, label: &str, control: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let name = words(look, label, look.color.text_secondary);
    if label.split_whitespace().any(|word| word.chars().count() > LONG_WORD) {
        return column![name, container(control).width(Length::Fill)].spacing(3).into();
    }
    row![name.width(Length::FillPortion(2)), container(control).width(Length::FillPortion(3))]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
}

/// A property that is picked from a list.
pub fn select_row<'a, T: ToString + PartialEq + Clone + 'a, M: Clone + 'a>(look: Look, label: &str, options: Vec<T>, selected: Option<T>, on_select: impl Fn(T) -> M + 'a) -> Element<'a, M> {
    control_row(look, label, select_of(look, label, None, options, selected, on_select, Density::Compact))
}

/// A property that is typed; with `on_submit` its field also sends that at Enter.
pub fn text_row<'a, M: Clone + 'a>(look: Look, label: &str, placeholder: &str, value: &str, on_input: impl Fn(String) -> M + 'a, on_submit: Option<M>) -> Element<'a, M> {
    control_row(look, label, text_field_named(look, label, placeholder, value, Some(on_input), on_submit, Density::Compact, None))
}

/// A property that is slid: its label and its value over the track, which goes in steps of `step`.
pub fn slider_row<'a, M: Clone + 'a>(look: Look, label: &str, range: std::ops::RangeInclusive<f32>, step: f32, value: f32, on_change: impl Fn(f32) -> M + 'a, value_label: &str) -> Element<'a, M> {
    let c = look.color;
    let said = text(value_label.to_string()).size(look.text.label).font(fonts::NUMBERS).color(c.text_secondary);
    let head = row![words(look, label, c.text_secondary).width(Length::Fill), said].spacing(6).align_y(Alignment::Center);
    a11y::node(column![head, slider_track(look, range, step, value, on_change)].spacing(2), Node::new(Role::Slider, label).value(value_label))
}

/// A small button that stays on, such as a filter or the unit in use.
pub fn toggle_chip<'a, M: Clone + 'a>(look: Look, label: &str, on: bool, on_press: Option<M>) -> Element<'a, M> {
    toggle_chip_named(look, label, label, on, on_press)
}

/// A [`toggle_chip`] whose words are too few to know it by, such as a plus: `name` is what a
/// screen reader and a command read.
pub fn toggle_chip_named<'a, M: Clone + 'a>(look: Look, label: &str, name: &str, on: bool, on_press: Option<M>) -> Element<'a, M> {
    let enabled = on_press.is_some();
    let words = text(label.to_string()).size(look.text.label).font(if on { fonts::STRONG } else { fonts::BODY }).wrapping(text::Wrapping::None);
    let control = button(container(words).height(Length::Fill).align_y(Vertical::Center))
        .height(Density::Compact.height())
        .padding([0, 8])
        .on_press_maybe(on_press)
        .style(move |_, status| chip_style(look, on, status));
    a11y::node(focusable(look, control, enabled, radius::MEDIUM), Node::new(Role::ToggleButton, name).checked(on).disabled(!enabled))
}

/// A row that a click picks and that holds more than words: an eye, a swatch, a count. `name` is
/// what a screen reader and a command read. A row of words alone is a
/// [`list_row`](super::widgets::list_row).
pub fn content_row<'a, M: Clone + 'a>(look: Look, name: &str, content: impl Into<Element<'a, M>>, selected: bool, on_press: Option<M>) -> Element<'a, M> {
    content_row_with(look, Node::new(Role::Button, name).selected(selected).disabled(on_press.is_none()), content, on_press)
}

/// A [`content_row`] with its accessible node given in full, such as a switch; it shows as picked
/// where the node says that it is selected.
pub fn content_row_with<'a, M: Clone + 'a>(look: Look, node: Node, content: impl Into<Element<'a, M>>, on_press: Option<M>) -> Element<'a, M> {
    let enabled = on_press.is_some();
    let picked = node.state.selected;
    let control = button(content).padding([4, 6]).width(Length::Fill).on_press_maybe(on_press).style(move |_, status| row_style(look, picked, status));
    a11y::node(focusable(look, control, enabled, radius::SMALL), node)
}

/// A [`content_row`] of words with a short word at its end, such as a count.
pub fn entry_row<'a, M: Clone + 'a>(look: Look, label: &str, end: Option<String>, selected: bool, on_press: Option<M>) -> Element<'a, M> {
    let c = look.color;
    let face = if selected { fonts::STRONG } else { fonts::BODY };
    let end = end.map(|end| text(end).size(look.text.label).font(fonts::NUMBERS).color(c.text_secondary));
    let line = row![words(look, label, c.text).font(face).width(Length::Fill)].push(end).spacing(6).align_y(Alignment::Center);
    content_row(look, label, line, selected, on_press)
}

/// The arrow of a group: down while it is open, to the right while it is folded.
pub fn fold_arrow<'a, M: 'a>(look: Look, open: bool) -> Element<'a, M> {
    let arrow = if open { Icon::DisclosureExpanded } else { Icon::DisclosureCollapsed };
    arrow.view(12, look.color.text_secondary).into()
}

/// A [`fold_arrow`] to press on its own, beside a row that does something else. `name` is what a
/// screen reader and a command read.
pub fn fold_button<'a, M: Clone + 'a>(look: Look, name: &str, open: bool, on_press: M) -> Element<'a, M> {
    let control = button(container(fold_arrow(look, open)).center(Length::Fill)).width(20).height(20).padding(0).on_press(on_press).style(move |_, status| row_style(look, false, status));
    a11y::node(focusable(look, control, true, radius::SMALL), Node::new(Role::Button, name).expanded(open))
}

/// The head of a group that opens and folds: an arrow, its title, a word in the accent colour
/// after it and what is said at the end of the row, such as a count.
pub fn expander<'a, M: Clone + 'a>(look: Look, title: &str, tag: Option<&str>, end: Option<String>, open: bool, on_press: M) -> Element<'a, M> {
    let c = look.color;
    let mut line = row![fold_arrow(look, open), text(title.to_string()).size(look.text.body).font(fonts::STRONG).color(c.text).wrapping(text::Wrapping::WordOrGlyph)].spacing(6).align_y(Alignment::Center);
    if let Some(tag) = tag {
        line = line.push(text(tag.to_string()).size(look.text.label).font(fonts::BODY).color(c.accent_text));
    }
    line = line.push(Space::new().width(Length::Fill));
    if let Some(end) = end {
        line = line.push(text(end).size(look.text.label).font(fonts::NUMBERS).color(c.text_secondary));
    }
    content_row_with(look, Node::new(Role::Button, title).expanded(open), line, Some(on_press))
}

/// A remark under a control: smaller, over more lines.
pub fn note<'a>(look: Look, content: &str) -> text::Text<'a> {
    words(look, content, look.color.text_secondary).size(look.text.label)
}

/// What a panel or a list says when there is nothing to show, and how to come by something.
pub fn empty_note<'a, M: 'a>(look: Look, content: &str) -> Element<'a, M> {
    container(words(look, content, look.color.text_secondary)).padding([4, 8]).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::widgets as w;
    use crate::design::{StatusbarSetting, TextSize, ThemeId, WorkspaceSetting};
    use iced::advanced::layout::{Layout, Limits};
    use iced::advanced::widget::tree::Tree;
    use iced::widget::column;
    use iced::Size;

    fn look(theme: ThemeId) -> Look {
        Look::new(theme, WorkspaceSetting::Theme, StatusbarSetting::Theme)
    }

    /// What a screen reader finds in `element`, and how high it is in a panel of 260 px.
    fn read(mut element: Element<'static, u8>) -> (a11y::Collect, f32) {
        let renderer = iced_tiny_skia::Renderer::new(fonts::BODY, iced::Pixels(12.0));
        #[cfg(feature = "gpu-renderer")]
        let renderer = iced::Renderer::Secondary(renderer);
        let mut tree = Tree::new(&element);
        let node = element.as_widget_mut().layout(&mut tree, &renderer, &Limits::new(Size::ZERO, Size::new(260.0, 600.0)));
        let mut found = a11y::Collect::default();
        element.as_widget_mut().operate(&mut tree, Layout::new(&node), &renderer, &mut found);
        (found, node.size().height)
    }

    /// Every control of a panel, each made once.
    fn panel(look: Look) -> Element<'static, u8> {
        column![
            text_row(look, "Naam", "", "Begane grond", |_| 0, Some(1)),
            select_row(look, "Soort", vec!["Vloer", "Dak"], None, |_| 2),
            slider_row(look, "Draaiing", -180.0..=180.0, 0.5, 12.5, |_| 3, "12,5°"),
            toggle_chip(look, "mm", true, Some(4)),
            w::button_named(look, "+", "Meer decimalen", w::ButtonKind::Quiet, Density::Compact, None, Some(5)),
            content_row(look, "Wanden", text("Wanden"), false, Some(6)),
            expander(look, "Weergaven", Some("beta"), Some("3".into()), true, 7),
            w::checkbox(look, "Knopen", true, Some(|_| 8)),
            fold_button(look, "Inklappen: Wanden", true, 9),
        ]
        .into()
    }

    #[test]
    fn every_control_of_a_panel_has_a_name_and_says_how_it_stands() {
        let (found, _) = read(panel(look(ThemeId::Light)));
        assert!(found.unnamed.is_empty(), "{:?}", found.unnamed);
        let names = found.summary();
        for name in ["TextField: Naam", "ComboBox: Soort", "Slider: Draaiing", "ToggleButton: mm", "Button: Meer decimalen", "Button: Wanden", "Button: Weergaven", "CheckBox: Knopen", "Button: Inklappen: Wanden"] {
            assert_eq!(names.iter().filter(|n| *n == name).count(), 1, "{name} in {names:?}");
        }
        let state = |name: &str| found.nodes.iter().find(|f| f.node.name == name).map(|f| f.node.clone()).unwrap();
        assert_eq!(state("Draaiing").value.as_deref(), Some("12,5°"));
        assert_eq!((state("mm").state.checked, state("Wanden").state.selected), (Some(true), false));
        assert_eq!(state("Weergaven").state.expanded, Some(true));
    }

    #[test]
    fn the_text_size_setting_reaches_every_row() {
        let light = look(ThemeId::Light);
        let height = |look: Look| read(column![value_row(look, "Naam", "Wand"), note(look, "Een opmerking"), empty_note(look, "Niets")].into()).1;
        assert!(height(light.with_text_size(TextSize::Large)) > height(light) + 4.0);
        assert!(height(light.with_text_size(TextSize::Compact)) < height(light));
    }

    #[test]
    fn a_long_label_stands_over_its_value() {
        let light = look(ThemeId::Light);
        let height = |label: &str| read(value_row(light, label, "Ja")).1;
        assert!(height("projectmanager opdrachtgever") > 1.5 * height("Naam"));
        // a word that would break beside a list goes over it; words that wrap stay beside it
        let list = |label: &str| read(select_row(light, label, vec!["Geen"], None, |_| 1)).1;
        assert!(list("Tekeningtemplate") > list("Tekeningsoort") + 8.0);
        assert!(list("Eigen schaal 1 :") < list("Tekeningtemplate"));
    }

    #[test]
    fn a_row_and_a_chip_show_an_edge_with_high_contrast() {
        use iced::widget::button::Status;
        let hc = look(ThemeId::HighContrastDark);
        for style in [row_style(hc, true, Status::Active), row_style(hc, false, Status::Hovered), chip_style(hc, true, Status::Active)] {
            assert!(style.border.width >= 1.0 && style.border.color == hc.color.accent, "{style:?}");
        }
    }
}
