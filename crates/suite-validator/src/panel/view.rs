use crate::ext::validator::*;
use super::*;
use super::grip::PartHead;
use crate::app::kinds::validator::layout::{Place, PARTS};
use crate::app::kinds::validator::state::{IssueGrouping, IssueOrder, IssuesPer};
use iced::widget::column;

/// The room between the rows of the panel, the same everywhere.
pub(super) const GAP: f32 = 8.0;

/// A button as wide as the widest of `sizes` while it says `label`: so a button that becomes
/// another (Check into Stop) keeps its width, and buttons side by side can share one.
pub(super) fn sized_button<'a>(look: Look, label: &'a str, sizes: &[&'a str], kind: K, on_press: Option<Message>) -> Element<'a, Message> {
    let size = look.text.body;
    // the widest words, unseen, give the width; the label lies centred over them
    let room = iced::widget::Column::with_children(sizes.iter().map(|s| text(*s).size(size).color(iced::Color::TRANSPARENT).into())).height(Length::Fixed((size * 1.3).ceil()));
    let shown = container(text(label).size(size)).center_x(Length::Fill);
    button(iced::widget::stack![room, shown])
        .padding([4, 12])
        .style(move |_, s| w::button_style(look, kind, s))
        .on_press_maybe(on_press)
        .into()
}

/// A count in a soft pill: the tone's colour on a light wash of it, round at the ends. Warnings
/// in a clear orange.
pub(super) fn pill<'a>(look: Look, label: impl ToString, tone: Option<Tone>) -> Element<'a, Message> {
    let color = match tone {
        Some(Tone::Warning) => iced::Color::from_rgb8(0xF9, 0x73, 0x16),
        Some(tone) => tone.color(look),
        None => look.color.text_secondary,
    };
    container(text(label.to_string()).size(look.text.label).font(crate::app::FONT_BOLD).color(color))
        .padding([3, 10])
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(iced::Color { a: 0.13, ..color })),
            border: iced::Border { color: iced::Color { a: 0.35, ..color }, width: 1.0, radius: 999.0.into() },
            ..Default::default()
        })
        .into()
}

pub(crate) fn status_key(status: ValidationStatus) -> &'static str {
    match status {
        ValidationStatus::Passed => "passed",
        ValidationStatus::Failed => "failed",
        ValidationStatus::NotCheckable => "not_checkable",
    }
}

/// The statuses and priorities an issue can have, as BCF names them.
pub(crate) const STATUSES: [&str; 4] = ["Open", "In Progress", "Resolved", "Closed"];
pub(crate) const PRIORITIES: [&str; 4] = ["Low", "Normal", "High", "Critical"];

pub(crate) fn status_label(status: &str, l: Language) -> String {
    match status.to_ascii_lowercase().as_str() {
        "open" | "active" => l.text("Open", "Open").to_string(),
        "in progress" | "inprogress" => l.text("In behandeling", "In progress").to_string(),
        "resolved" | "done" => l.text("Opgelost", "Resolved").to_string(),
        "closed" => l.text("Gesloten", "Closed").to_string(),
        _ => status.to_string(),
    }
}

pub(crate) fn priority_label(priority: &str, l: Language) -> String {
    match priority.to_ascii_lowercase().as_str() {
        "low" => l.text("Laag", "Low").to_string(),
        "normal" | "medium" => l.text("Normaal", "Normal").to_string(),
        "high" | "major" => l.text("Hoog", "High").to_string(),
        "critical" => l.text("Kritiek", "Critical").to_string(),
        _ => priority.to_string(),
    }
}

fn status_tone(status: &str) -> Option<Tone> {
    match status.to_ascii_lowercase().as_str() {
        "open" | "active" => Some(Tone::Error),
        "in progress" | "inprogress" => Some(Tone::Warning),
        "resolved" | "done" => Some(Tone::Info),
        "closed" => Some(Tone::Success),
        _ => None,
    }
}

/// The kinds an issue can be, as BCF names them.
pub(crate) const KINDS: [&str; 5] = ["Issue", "Clash", "Remark", "Request", "Fault"];

pub(crate) fn kind_label(kind: &str, l: Language) -> String {
    match kind {
        "Issue" => l.text("Issue", "Issue").to_string(),
        "Clash" => l.text("Clash", "Clash").to_string(),
        "Remark" => l.text("Opmerking", "Remark").to_string(),
        "Request" => l.text("Verzoek", "Request").to_string(),
        // as other tools name a fault
        "Fault" | "Error" => l.text("Fout", "Fault").to_string(),
        "Warning" => l.text("Waarschuwing", "Warning").to_string(),
        other => other.to_string(),
    }
}

pub use crate::app::kinds::validator::view::Label;

pub use crate::app::kinds::validator::view::Choice;

fn status_text(status: ValidationStatus, l: Language) -> &'static str {
    match status {
        ValidationStatus::Passed => l.text("Voldoet", "Passed"),
        ValidationStatus::Failed => l.text("Voldoet niet", "Failed"),
        ValidationStatus::NotCheckable => l.text("Niet te controleren", "Not checkable"),
    }
}

/// How a specification came out; a failed one that only warns reads as a warning.
fn spec_text(spec: &SpecificationResult, l: Language) -> &'static str {
    if spec.status == ValidationStatus::Failed && spec.severity == Severity::Warning {
        return l.text("Waarschuwing", "Warning");
    }
    status_text(spec.status, l)
}

fn spec_tone(status: ValidationStatus, severity: Severity) -> Option<Tone> {
    Some(match (status, severity) {
        (ValidationStatus::Passed, _) => Tone::Success,
        (ValidationStatus::Failed, Severity::Warning) => Tone::Warning,
        (ValidationStatus::Failed, _) => Tone::Error,
        (ValidationStatus::NotCheckable, _) => Tone::Info,
    })
}

/// The box a list lies in when it lies over the panel.
pub(super) fn raised(look: Look) -> container::Style {
    container::Style {
        background: Some(iced::Background::Color(look.color.raised)),
        border: iced::Border { color: look.color.border_strong, width: 1.0, radius: 4.0.into() },
        shadow: iced::Shadow { color: iced::Color { a: 0.18, ..iced::Color::BLACK }, offset: iced::Vector::new(0.0, 3.0), blur_radius: 10.0 },
        ..Default::default()
    }
}

/// A list to choose from as the design has it, called `name`, whose menu has a line around it as
/// every list that lies over the panel: without one it runs into the fields under it.
pub(super) fn pick<'a, T: ToString + PartialEq + Clone + 'a>(look: Look, name: impl Into<String>, options: Vec<T>, selected: Option<T>, on_select: impl Fn(T) -> Message + 'a) -> Element<'a, Message> {
    use iced::widget::pick_list;
    let c = look.color;
    let choices = options.clone();
    let on_select: std::rc::Rc<dyn Fn(T) -> Message + 'a> = std::rc::Rc::new(on_select);
    let send = on_select.clone();
    let list = pick_list(options, selected.clone(), move |t| send(t))
        .width(Length::Fill)
        .text_size(look.text.body)
        .font(openaec_ui::fonts::BODY)
        .padding(iced::Padding::from([(D::Compact.height() - 16.0) / 2.0, 8.0]))
        .style(move |_, status| {
            let (color, width) = match status {
                pick_list::Status::Opened { .. } => (c.focus, 2.0),
                pick_list::Status::Hovered => (c.text, 1.0),
                pick_list::Status::Active => (c.border_strong, 1.0),
            };
            pick_list::Style { text_color: c.text, placeholder_color: c.text_secondary, handle_color: c.text_secondary, background: iced::Background::Color(c.field), border: iced::Border { color, width, radius: 6.0.into() } }
        })
        .menu_style(move |_| {
            let around = raised(look);
            iced::overlay::menu::Style {
                background: iced::Background::Color(c.raised),
                border: around.border,
                shadow: around.shadow,
                text_color: c.text,
                selected_text_color: c.text,
                selected_background: iced::Background::Color(if look.high_contrast() { c.hover } else { c.selected }),
            }
        });
    openaec_ui::design::a11y::menu::attach(openaec_ui::design::focus::focusable(look, list, true, 6.0), name.into(), None, choices, selected, on_select)
}

/// The way to the advanced settings, at the right of the buttons: a link, underlined.
pub(super) fn advanced_link<'a>(look: Look, l: Language, event: Event) -> Element<'a, Message> {
    let c = look.color;
    let link = column![
        text(l.text("Geavanceerd", "Advanced")).size(look.text.label).color(c.accent_text),
        container(Space::new().width(Length::Fill).height(1)).style(move |_| container::Style { background: Some(iced::Background::Color(c.accent_text)), ..Default::default() }),
    ]
    .width(Length::Shrink);
    let link = button(link).padding(0).style(|_, _| iced::widget::button::Style { background: None, ..Default::default() }).on_press(go(event));
    named(link, Node::new(Role::Link, l.text("Geavanceerd", "Advanced")))
}

/// The parts that can show in the right pane beside the panel, or under the 3D view: its own, and
/// the issues, which go with them (the Collaborator's).
pub(super) const BESIDE: [Tab; 6] = [Tab::Checks, Tab::Clashes, Tab::Issues, Tab::Compare, Tab::Colours, Tab::Classes];

fn part_name(part: Tab, l: Language) -> &'static str {
    match part {
        Tab::Issues => l.text("Issues", "Issues"),
        Tab::Checks => l.text("Controles", "Checks"),
        Tab::Clashes => l.text("Clashes", "Clashes"),
        Tab::Compare => l.text("Vergelijken", "Compare"),
        Tab::Colours => l.text("Kleuren", "Colours"),
        Tab::Takeoff => l.text("Staten", "Take-off"),
        Tab::Packages => l.text("Werkpakketten", "Work packages"),
        Tab::Classes => l.text("Classificatie", "Classification"),
    }
}

#[easy_ext::ext(ValidatorViewExt)]
pub impl App {
    /// The Validator's panel: its tabs, and under them the issues, the checks or the clashes.
    fn collab_body(&self, look: Look, l: Language) -> Element<'_, Message> {
        let state = &self.collab;
        // what the panel does, on the bar that stands out: three to a bar
        // (the issues and work packages are the Collaborator's, the take-offs Take-off's)
        let tabs: Vec<(Tab, String)> = PARTS.iter().map(|&t| (t, part_name(t, l).to_string())).collect();
        // (as wide as the bar has them: by their letters)
        let rows = tabs.chunks(3).map(|row| row.iter().map(|(t, name)| (*t, name.chars().count() as u16 + 4)).collect()).collect();
        let bar = w::choice_bar(look, w::ChoiceWeight::Main, &tabs, &[], 3, state.tab, |t| go(Event::Tab(t)));
        // under its heading
        let tabs = column![
            w::mono_label(look, l.text("Onderdeel", "Module")),
            self.part_heads(look, l, Place::Panel, rows, bar),
            self.beside_choice(look, l),
            self.named_layouts(look, l),
        ]
        .spacing(4);
        // what a click on a finding does, for every function: one of four, each told on hover
        let choices: Vec<(OnClick, String)> = OnClick::ALL.iter().map(|&c| (c, match c {
            OnClick::Nothing => l.text("Niets", "Nothing"),
            OnClick::Zoom => l.text("Inzoomen", "Zoom in"),
            OnClick::Isolate => l.text("Isoleren", "Isolate"),
            OnClick::Box => l.text("Section box", "Section box"),
        }.to_string())).collect();
        let tips = [
            l.text("Het element wordt alleen geselecteerd; het beeld blijft staan.", "The element is only selected; the view stays put."),
            l.text("De camera gaat naar het element, met ruimte eromheen voor de omgeving.", "The camera goes to the element, with room around it for its surroundings."),
            l.text("Alleen het element blijft zichtbaar; de rest van het model verdwijnt.", "Only the element stays visible; the rest of the model is hidden."),
            l.text("Een doos om het element en de ruimte eromheen; de camera gaat erop. De handgrepen maken hem groter of kleiner.", "A box around the element and the room around it, the camera on it. Its handles make it larger or smaller."),
        ];
        let on_click = column![
            w::mono_label(look, l.text("Elementgedrag", "Element behaviour")),
            w::choice_bar(look, w::ChoiceWeight::Setting, &choices, &tips, 4, state.on_click, |c| go(Event::OnClick(c))),
        ]
        .spacing(4);
        // the results enlarged: they take the panel, under what a click on them does
        if state.tab == Tab::Checks && state.results_full && !state.checked.is_empty() && !state.checking {
            return column![on_click, w::divider(look), self.collab_checks(look, l)].spacing(GAP).height(Length::Fill).into();
        }
        if state.tab == Tab::Clashes && self.clashes_full() {
            return column![on_click, w::divider(look), self.collab_clashes(look, l)].spacing(GAP).height(Length::Fill).into();
        }
        // the app's own settings first, then what the panel does, then what it found
        let mut body = column![on_click, tabs, w::divider(look)].spacing(GAP);
        if state.tab != Tab::Checks {
            body = body.push(self.collab_you(look, l));
        }
        // with the advanced settings open, what they did is told there and not here
        let advanced = state.show_advanced || state.show_clash_advanced;
        if !advanced {
            if let Some(notice) = self.collab_notice(look, l) {
                body = body.push(notice);
            }
        }
        // a check or a clash run says it runs at its own buttons
        if state.running && !advanced && !(state.tab == Tab::Checks && state.checking) && !(state.tab == Tab::Clashes && state.clashing) {
            body = body.push(
                row![w::secondary(look, if state.checking { l.text("Modelcontrole loopt…", "Checking models…") } else { l.text("Bezig…", "Working…") }).width(Length::Fill), w::button(look, l.text("Stoppen", "Stop"), K::Danger, D::Compact, None, Some(go(Event::Cancel)))].align_y(Alignment::Center),
            );
        }
        body.push(self.collab_part(look, l, state.tab)).height(Length::Fill).into()
    }

    /// Who works here: an issue, a comment or a decision is someone's.
    fn collab_you<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        row![w::secondary(look, l.text("Jij", "You")), container(w::text_field(look, l.text("Naam of e-mail", "Name or e-mail"), &self.collab.author, Some(|t| go(Event::User(t))), D::Compact, None)).width(Length::Fill)].spacing(6).align_y(Alignment::Center).into()
    }

    /// Which part shows in the right pane beside the one in the panel and which under the
    /// 3D view, and with anything other than at first the way back.
    fn beside_choice<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let choice = |k: usize| Choice(k + 1, part_name(BESIDE[k], l).to_string());
        let none = Choice(0, l.text("Niets", "Nothing").to_string());
        let options: Vec<Choice> = std::iter::once(none.clone()).chain((0..BESIDE.len()).filter(|&k| BESIDE[k] != state.tab).map(choice)).collect();
        let part_of = |c: Choice| c.0.checked_sub(1).and_then(|k| BESIDE.get(k).copied());
        let now = |shown: Option<Tab>| BESIDE.iter().position(|t| shown == Some(*t) && *t != state.tab).map_or(none.clone(), choice);
        let name = l.text("Rechts erbij", "Beside, at the right");
        let other = state.beside.is_some() || state.beside_height.is_some() || state.below.is_some() || state.below_height.is_some() || state.models_height.is_some() || state.apart_shown().is_some();
        let beside = row![
            w::secondary(look, name),
            container(pick(look, name, options.clone(), Some(now(state.beside)), move |c: Choice| go(Event::Beside(part_of(c))))).width(Length::Fill),
        ]
        .push(other.then(|| w::button(look, l.text("Indeling herstellen", "Reset layout"), K::Quiet, D::Compact, None, Some(go(Event::LayoutReset)))))
        .spacing(6)
        .align_y(Alignment::Center);
        // which one under the 3D view
        let name = l.text("Onder het 3D-beeld", "Under the 3D view");
        let below = row![
            w::secondary(look, name),
            container(pick(look, name, options.clone(), Some(now(state.below)), move |c: Choice| go(Event::Below(part_of(c))))).width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        // and which one in a window of its own, for a second screen
        let apart = state.windows.then(|| {
            let name = l.text("In een eigen venster", "In a window of its own");
            row![
                w::secondary(look, name),
                container(pick(look, name, options, Some(now(state.apart)), move |c: Choice| go(Event::Apart(part_of(c))))).width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        });
        column![beside, below].push(apart).spacing(4).into()
    }

    /// The layouts kept under a name: one to lay the panel out with, and the way to keep the one
    /// there is now.
    fn named_layouts<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let name = l.text("Indeling", "Layout");
        if let Some(typed) = &state.layout_name {
            let save = (!typed.trim().is_empty()).then(|| go(Event::LayoutSave));
            return row![
                container(w::text_field_submit(look, l.text("Naam van de indeling", "Name of the layout"), typed, Some(|t| go(Event::LayoutTyped(Some(t)))), go(Event::LayoutSave), D::Compact)).width(Length::Fill),
                w::button(look, l.text("Bewaren", "Keep"), K::Secondary, D::Compact, None, save),
                w::button(look, l.text("Annuleren", "Cancel"), K::Quiet, D::Compact, None, Some(go(Event::LayoutTyped(None)))),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into();
        }
        let now = state.layout_now();
        let choices: Vec<Choice> = state.layouts.iter().enumerate().map(|(k, kept)| Choice(k + 1, kept.name.clone())).collect();
        let shown = now.and_then(|k| choices.get(k).cloned());
        let names: Vec<String> = state.layouts.iter().map(|kept| kept.name.clone()).collect();
        // what is on the screen has no name of its own
        let loose = Choice(0, l.text("Zoals hij nu is", "As it is now").to_string());
        let options: Vec<Choice> = shown.is_none().then(|| loose.clone()).into_iter().chain(choices).collect();
        let picked = move |c: Choice| go(c.0.checked_sub(1).and_then(|k| names.get(k).cloned()).map_or(Event::LayoutKept, Event::LayoutPick));
        let gone = now.and_then(|k| state.layouts.get(k)).map(|kept| {
            let says = l.text("Deze indeling niet meer bewaren", "No longer keep this layout");
            w::with_tooltip(look, w::icon_button(look, crate::b2::small("edit.delete"), 20.0, false, says, Some(go(Event::LayoutDelete(kept.name.clone())))), says, None)
        });
        row![w::secondary(look, name)]
            .push((!state.layouts.is_empty()).then(|| container(pick(look, name, options, Some(shown.unwrap_or(loose)), picked)).width(Length::Fill)))
            .push(gone)
            .push(w::button(look, l.text("Bewaren als…", "Keep as…"), K::Quiet, D::Compact, None, Some(go(Event::LayoutTyped(Some(String::new()))))))
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
    }

    /// `under` with the heads of the parts in it, that can be dragged to another place.
    fn part_heads<'a>(&self, look: Look, l: Language, from: Place, rows: Vec<Vec<(Tab, u16)>>, under: Element<'a, Message>) -> Element<'a, Message> {
        let heads = iced::widget::canvas(PartHead { from, rows, windows: self.collab.windows, mark: look.color.accent }).width(Length::Fill).height(Length::Fill);
        let heads = iced::widget::stack![under, heads].width(Length::Fill);
        let says = match (from, self.collab.windows) {
            (Place::Panel, true) => l.text("Sleep een onderdeel naar rechts om het naast het paneel te zetten, naar onderen in het midden om het onder het 3D-beeld te zetten, of buiten het venster voor een eigen venster.", "Drag a part to the right to put it beside the panel, low in the middle to put it under the 3D view, or off the window for a window of its own."),
            (Place::Panel, false) => l.text("Sleep een onderdeel naar rechts om het naast het paneel te zetten, of naar onderen in het midden om het onder het 3D-beeld te zetten.", "Drag a part to the right to put it beside the panel, or low in the middle to put it under the 3D view."),
            _ => l.text("Sleep het naar links om het terug te zetten in het paneel.", "Drag it to the left to put it back in the panel."),
        };
        w::with_tooltip(look, heads.into(), says, None)
    }

    /// The part in a window of its own, over the whole of it; None when none has one.
    fn collab_apart(&self, look: Look, l: Language) -> Option<Element<'_, Message>> {
        let state = &self.collab;
        let part = state.apart_shown()?;
        let back = l.text("Terug in het paneel", "Back into the panel");
        let beside = l.text("Rechts naast het paneel", "At the right, beside the panel");
        let head = row![
            self.part_heads(look, l, Place::Apart, vec![vec![(part, 1)]], container(w::mono_label(look, part_name(part, l))).width(Length::Fill).into()),
            w::button(look, beside, K::Quiet, D::Compact, None, Some(go(Event::PartTo(part, Place::Beside)))),
        ]
        // (the issues are no part of the Validator's own panel)
        .push(PARTS.contains(&part).then(|| w::button(look, back, K::Quiet, D::Compact, None, Some(go(Event::PartTo(part, Place::Panel))))))
        .spacing(6)
        .align_y(Alignment::Center);
        let mut body = column![head].spacing(GAP);
        if part != Tab::Checks {
            body = body.push(self.collab_you(look, l));
        }
        if let Some(notice) = self.collab_notice(look, l) {
            body = body.push(notice);
        }
        Some(body.push(self.collab_part(look, l, part)).width(Length::Fill).height(Length::Fill).into())
    }

    /// The name of the part in a window of its own, for its title bar.
    fn collab_apart_name(&self, l: Language) -> Option<&'static str> {
        self.collab.apart_shown().map(|part| part_name(part, l))
    }

    /// The part shown in the right pane beside the one in the panel, `window` being the height of
    /// the window: under its name, over the same state, with an edge under it to drag. None when
    /// none was chosen.
    fn collab_beside(&self, look: Look, l: Language, window: f32) -> Option<Element<'_, Message>> {
        let state = &self.collab;
        let part = state.beside.filter(|t| *t != state.tab)?;
        let height = state.beside_height.unwrap_or(window * 0.5).min(window - super::grip::LEAST_UNDER).max(super::grip::LEAST_BESIDE);
        let close = l.text("Rechts niet meer tonen", "No longer show at the right");
        let head = row![
            self.part_heads(look, l, Place::Beside, vec![vec![(part, 1)]], container(w::mono_label(look, part_name(part, l))).width(Length::Fill).into()),
            w::icon_button(look, crate::b2::small("ui.close"), 20.0, false, close, Some(go(Event::Beside(None)))),
        ]
        .align_y(Alignment::Center);
        let mut body = column![head].spacing(GAP);
        // (the panel has it when it shows a part that needs it)
        if state.tab == Tab::Checks {
            body = body.push(self.collab_you(look, l));
        }
        let edge = iced::widget::canvas(super::grip::ListEdge { height, over: false, line: look.color.border, to: Event::BesideHeight }).width(Length::Fill).height(9);
        let says = l.text("Slepen: hoger of lager. Dubbelklik: weer zoals het was.", "Drag: higher or lower. Double click: back as it was.");
        let edge = w::with_tooltip(look, named(edge, Node::new(Role::Label, l.text("Rand onder het onderdeel rechts", "Edge under the part at the right"))), says, None);
        Some(column![container(body.push(self.collab_part(look, l, part))).height(height).width(Length::Fill), edge].width(Length::Fill).into())
    }

    /// The part shown in a pane under the 3D view, `window` being the height of the window: under
    /// its name, over the same state, with an edge over it to drag. None when none was chosen.
    fn collab_below(&self, look: Look, l: Language, window: f32) -> Option<Element<'_, Message>> {
        let state = &self.collab;
        let part = state.below.filter(|t| *t != state.tab)?;
        let height = state.below_height.unwrap_or(window / 3.0).min(window - super::grip::LEAST_OVER).max(super::grip::LEAST_BELOW);
        let close = l.text("Niet meer onder het 3D-beeld tonen", "No longer show under the 3D view");
        let head = row![
            self.part_heads(look, l, Place::Below, vec![vec![(part, 1)]], container(w::mono_label(look, part_name(part, l))).width(Length::Fill).into()),
            w::icon_button(look, crate::b2::small("ui.close"), 20.0, false, close, Some(go(Event::Below(None)))),
        ]
        .align_y(Alignment::Center);
        let mut body = column![head].spacing(GAP);
        // (the panel or the part at the right has it when it shows a part that needs it)
        if state.tab == Tab::Checks && !(state.beside.is_some() && state.beside_seen) {
            body = body.push(self.collab_you(look, l));
        }
        let mut shown = self.collab_part(look, l, part);
        // what stays in place in a part would leave its results no room in a low pane
        if height < super::grip::LEAST_WHOLE {
            shown = iced::widget::scrollable(container(shown).width(Length::Fill).height(super::grip::LEAST_WHOLE)).width(Length::Fill).height(Length::Fill).into();
        }
        let edge = iced::widget::canvas(super::grip::ListEdge { height, over: true, line: look.color.border, to: Event::BelowHeight }).width(Length::Fill).height(9);
        let says = l.text("Slepen: hoger of lager. Dubbelklik: weer zoals het was.", "Drag: higher or lower. Double click: back as it was.");
        let edge = w::with_tooltip(look, named(edge, Node::new(Role::Label, l.text("Rand boven het onderdeel onder het 3D-beeld", "Edge over the part under the 3D view"))), says, None);
        Some(column![edge, container(body.push(shown)).height(height).width(Length::Fill)].width(Length::Fill).into())
    }

    /// A part of the panel, filling its place. The checks and the clashes keep their buttons in
    /// place and scroll their results in a frame of their own; the others scroll whole.
    fn collab_part<'a>(&'a self, look: Look, l: Language, part: Tab) -> Element<'a, Message> {
        let state = &self.collab;
        let content: Element<'_, Message> = match part {
            Tab::Checks => return self.collab_checks(look, l),
            Tab::Clashes => return self.collab_clashes(look, l),
            Tab::Issues => self.collab_issues(look, l),
            Tab::Packages => self.package_panel(look, l, &state.sides),
            Tab::Compare => column![self.collab_compare(look, l), w::divider(look), self.cloud_view(look, l)].spacing(8).into(),
            Tab::Colours => self.inform_colours(look, l, &state.sides),
            Tab::Takeoff => self.inform_takeoffs(look, l, &state.sides),
            Tab::Classes => self.classify_panel(look, l, &state.sides),
        };
        scrollable(container(content).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(Length::Fill).into()
    }

    fn collab_issues<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        // the commands on issues are on the BCF tab of the ribbon; here the party a file goes to
        // and what went between this project and the others
        let mut list = column![container(w::text_field(look, l.text("Partij", "Party"), &state.party, Some(|t| go(Event::Party(t))), D::Compact, None)).width(Length::Fill)].spacing(6);
        for e in state.exchanges.iter().take(6) {
            let what = if e.incoming {
                format!("↓ {} · {} {}, {} {}", e.file, e.added, l.text("nieuw", "new"), e.updated, l.text("bijgewerkt", "updated"))
            } else {
                format!("↑ {} · {} issues", e.file, e.issues)
            };
            let whom = if e.party.is_empty() { e.date.chars().take(10).collect::<String>() } else { format!("{} · {}", e.party, e.date.chars().take(10).collect::<String>()) };
            list = list.push(named(column![text(what).size(12), w::secondary(look, whom)].spacing(1), Node::new(Role::Label, format!("{} {}", if e.incoming { "BCF in" } else { "BCF out" }, e.file))));
        }
        // what the last file taken in or sync changed in the issues
        if let Some(seen) = &state.overview {
            list = list.push(self.collab_overview(look, l, seen));
        }
        list = list.push(named(
            button(row![text(if state.setup_open { "▾" } else { "▸" }).size(12).color(look.color.text_secondary), w::secondary(look, l.text("Delen en huisstijl", "Sharing and house style"))].spacing(6).align_y(Alignment::Center))
                .padding([2, 0])
                .style(move |_, st| w::button_style(look, K::Quiet, st))
                .on_press(go(Event::Setup(!state.setup_open))),
            Node::new(Role::Button, l.text("Delen en huisstijl", "Sharing and house style")).expanded(state.setup_open),
        ));
        if state.setup_open || state.share_folder.is_some() || state.server.ready() {
        // the project shared through a folder
        list = list.push(match &state.share_folder {
            Some(folder) => row![
                w::secondary(look, format!("{}: {}", l.text("Gedeeld via", "Shared through"), folder.display())).width(Length::Fill),
                w::button(look, l.text("Synchroniseren", "Sync"), K::Secondary, D::Compact, None, Some(go(Event::Sync))),
                w::button(look, l.text("Stoppen", "Stop"), K::Quiet, D::Compact, None, Some(go(Event::Unshare))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            None => row![
                w::secondary(look, l.text("Deel issues en clashbesluiten via een gedeelde map.", "Share issues and clash decisions through a shared folder.")).width(Length::Fill),
                w::button(look, l.text("Map kiezen", "Choose folder"), K::Secondary, D::Compact, None, Some(go(Event::ShareFolder))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        });
        // the summary of each day in it, and the last one to read
        if state.share_folder.is_some() {
            let label = l.text("Elke dag een samenvatting van de controles in de map", "A summary of the checks in the folder each day");
            list = list.push(named(w::checkbox(look, label, state.daily, Some(|on| go(Event::Daily(on)))), Node::new(Role::CheckBox, label).checked(state.daily)));
        }
        if let Some((day, summary)) = &state.daily_last {
            let title = format!("{} {day}", l.text("Samenvatting van", "Summary of"));
            let icon = crate::b2::small(if state.daily_open { "panel.shrink" } else { "panel.grow" });
            list = list.push(w::button(look, &title, K::Quiet, D::Compact, Some(icon), Some(go(Event::DailyOpen(!state.daily_open)))));
            if state.daily_open {
                list = list.push(w::body(look, summary.as_str()));
                // (the app sends nothing: the mail opens in the person's own program, to nobody yet)
                list = list.push(
                    row![
                        w::button(look, l.text("Tekst kopiëren", "Copy text"), K::Quiet, D::Compact, None, Some(go(Event::DailyCopy))),
                        w::button(look, l.text("Als mail openen", "Open as mail"), K::Quiet, D::Compact, None, Some(go(Event::DailyMail))),
                    ]
                    .spacing(6),
                );
            }
        }
        // the project on a BCF server
        list = list.push(if state.server.ready() {
            let name = if state.server.project_name.is_empty() { state.server.project.clone() } else { state.server.project_name.clone() };
            Element::from(
                row![
                    w::secondary(look, format!("{}: {name} (BCF {})", l.text("Server", "Server"), state.server.version)).width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
        } else {
            let mut server = column![
                w::secondary(look, l.text("Of deel issues via een BCF-server: het adres en je token; verbinden en synchroniseren staan op het tabblad BCF.", "Or share issues through a BCF server: its address and your token; connecting and syncing are on the BCF tab.")),
                row![
                    container(w::text_field(look, "https://…", &state.server.base, Some(|t| go(Event::Server(0, t))), D::Compact, None)).width(Length::FillPortion(3)),
                    container(w::text_field(look, l.text("Token", "Token"), &state.server.token, Some(|t| go(Event::Server(1, t))), D::Compact, None)).width(Length::FillPortion(2)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(4);
            for (id, name) in &state.server_projects {
                server = server.push(w::button(look, if name.is_empty() { id.as_str() } else { name.as_str() }, K::Quiet, D::Compact, None, Some(go(Event::ServerProject(id.clone(), name.clone())))));
            }
            Element::from(server)
        });
        // the house the reports are in the style of
        let logo = state.house.logo.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        list = list.push(
            column![
                w::secondary(look, l.text("Huisstijl van de rapporten (wat leeg is, volgt de huisstijl van het project)", "House style of the reports (what is empty follows the house style of the project)")),
                row![
                    container(w::text_field(look, l.text("Naam van het bureau", "Name of the firm"), &state.house.company, Some(|t| go(Event::House(0, t))), D::Compact, None)).width(Length::FillPortion(3)),
                    container(w::text_field(look, l.text("Kleur #RRGGBB", "Colour #RRGGBB"), &state.house.accent, Some(|t| go(Event::House(1, t))), D::Compact, (!state.house.accent_reads()).then_some(l.text("Schrijf de kleur als #RRGGBB", "Write the colour as #RRGGBB")))).width(Length::FillPortion(2)),
                ]
                .spacing(6),
                row![
                    w::secondary(look, logo.unwrap_or_else(|| l.text("Logo van de huisstijl", "Logo of the house style").to_string())).width(Length::Fill),
                    w::button(look, l.text("Logo kiezen", "Choose logo"), K::Secondary, D::Compact, None, Some(go(Event::HouseLogo))),
                    w::button(look, l.text("Standaard", "Default"), K::Quiet, D::Compact, None, state.house.logo.is_some().then(|| go(Event::HouseLogoOff))),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(4),
        );
        }
        if state.issues.topics.is_empty() {
            return list
                .push(w::secondary(
                    look,
                    l.text(
                        "Nog geen issues. Maak er een van de weergave zoals die nu is, open een BCF-bestand, of maak issues van een controle of clashtest.",
                        "No issues yet. Make one of the view as it is, open a BCF file, or make issues of a check or a clash test.",
                    ),
                ))
                .into();
        }
        let shown = state.issues_listed();
        list = list.push(w::text_field(look, l.text("Zoeken in issues", "Search issues"), &state.search, Some(|t| go(Event::Search(t))), D::Compact, None));
        // the list narrowed to a status and to whom the issues are assigned
        let status_now = state.filter_statuses.iter().find(|c| c.0 > 0 && status_label(STATUSES[c.0 - 1], l) == status_label(&state.status_filter, l)).or(state.filter_statuses.first()).cloned();
        let whom_now = state.filter_people.iter().find(|c| c.0 > 0 && c.1 == state.assignee_filter).or(state.filter_people.first()).cloned();
        list = list.push(
            row![
                column![w::mono_label(look, l.text("Status", "Status")), w::select(look, &state.filter_statuses, status_now, |c: Choice| go(Event::FilterStatus(if c.0 == 0 { String::new() } else { STATUSES[c.0 - 1].to_string() })), D::Compact)].spacing(2).width(Length::FillPortion(1)),
                column![w::mono_label(look, l.text("Toegewezen aan", "Assigned to")), w::select(look, &state.filter_people, whom_now, |c: Choice| go(Event::FilterAssignee(if c.0 == 0 { String::new() } else { c.1 })), D::Compact)].spacing(2).width(Length::FillPortion(1)),
            ]
            .spacing(8),
        );
        // and put in order and under headings
        let order_now = IssueOrder::ALL.iter().position(|o| *o == state.issue_order).and_then(|k| state.issue_orders.get(k)).cloned();
        let grouping_now = IssueGrouping::ALL.iter().position(|g| *g == state.issue_grouping).and_then(|k| state.issue_groupings.get(k)).cloned();
        list = list.push(
            row![
                column![w::mono_label(look, l.text("Sorteren", "Sort")), w::select_named(look, l.text("Issues sorteren op", "Sort issues by"), &state.issue_orders, order_now, |c: Choice| go(Event::OrderIssues(IssueOrder::ALL[c.0])), D::Compact)].spacing(2).width(Length::FillPortion(1)),
                column![w::mono_label(look, l.text("Groeperen", "Group")), w::select_named(look, l.text("Issues groeperen op", "Group issues by"), &state.issue_groupings, grouping_now, |c: Choice| go(Event::GroupIssues(IssueGrouping::ALL[c.0])), D::Compact)].spacing(2).width(Length::FillPortion(1)),
            ]
            .spacing(8),
        );
        let name = state.issues_path.as_ref().and_then(|path| path.file_name()).map(|n| n.to_string_lossy().into_owned());
        let mut facts = vec![format!("{} / {}", shown.len(), state.issues.topics.len())];
        let ticked = state.issues_ticked().len();
        if ticked > 0 {
            facts.push(format!("{ticked} {}", l.text("aangevinkt", "ticked")));
        }
        facts.extend(name);
        if state.issues_changed {
            facts.push(l.text("gewijzigd", "changed").to_string());
        }
        list = list.push(
            row![
                w::secondary(look, facts.join(" · ")).width(Length::Fill),
                w::checkbox(look, l.text("Van mij", "Mine"), state.only_mine, Some(|on| go(Event::OnlyMine(on)))),
                w::checkbox(look, l.text("Gesloten", "Closed"), state.show_closed, Some(|on| go(Event::ShowClosed(on)))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        let all = !shown.is_empty() && shown.iter().all(|t| state.ticked.contains(&t.guid));
        list = list.push(w::checkbox(look, l.text("Alles aanvinken, om samen op te slaan of te versturen", "Tick all, to save or send together"), all, Some(|on| go(Event::TickShown(on)))));
        // how many stand under each heading: the list itself may stop before the last
        let mut counts: HashMap<String, usize> = HashMap::new();
        if state.issue_grouping != IssueGrouping::Off {
            for t in &shown {
                *counts.entry(state.issue_heading(t)).or_default() += 1;
            }
        }
        let (more, mut heading) = (shown.len().saturating_sub(SHOWN), None);
        for topic in shown.into_iter().take(SHOWN) {
            let picked = state.topic.as_deref() == Some(topic.guid.as_str());
            if state.issue_grouping != IssueGrouping::Off {
                let now = state.issue_heading(topic);
                if heading.as_ref() != Some(&now) {
                    let words = format!("{now} · {}", counts.get(&now).copied().unwrap_or(0));
                    list = list.push(named(w::heading(look, words.clone(), 12.0), Node::new(Role::Label, words)));
                    heading = Some(now);
                }
            }
            let mut about = vec![kind_label(&topic.kind, l)];
            if !topic.priority.is_empty() {
                about.push(priority_label(&topic.priority, l));
            }
            if !topic.assigned_to.is_empty() {
                about.push(topic.assigned_to.clone());
            }
            if !topic.comments.is_empty() {
                about.push(format!("{} {}", topic.comments.len(), l.text("opmerkingen", "comments")));
            }
            let words = column![
                w::body(look, topic.title.clone()),
                row![w::secondary(look, about.join(" · ")).width(Length::Fill), if topic.status.trim().is_empty() { Element::from(Space::new()) } else { pill(look, &status_label(&topic.status, l), status_tone(&topic.status)) }].spacing(6).align_y(Alignment::Center),
            ]
            .spacing(2)
            .width(Length::Fill);
            let mut line = row![].spacing(8).align_y(Alignment::Center);
            // the picture of its first viewpoint, small
            let small = topic.viewpoints.first().filter(|_| !picked).and_then(|v| state.pictures.get(&(v.guid.clone(), v.snapshot.as_ref()?.1.len())));
            if let Some((small, _)) = small {
                line = line.push(iced::widget::image(small.clone()).width(56).height(42).content_fit(iced::ContentFit::Cover));
            }
            let ticked = state.ticked.contains(&topic.guid);
            let guid = topic.guid.clone();
            list = list.push(
                row![
                    named(w::checkbox(look, "", ticked, Some(move |on| go(Event::TickIssue(guid.clone(), on)))), Node::new(Role::CheckBox, format!("{}: {}", l.text("Aanvinken", "Tick"), topic.title)).checked(ticked)),
                    named(button(line.push(words)).width(Length::Fill).padding([5, 6]).style(move |_, s| w::chip_style(look, picked, s)).on_press(go(Event::Topic((!picked).then(|| topic.guid.clone())))), Node::new(Role::Row, format!("{}: {}", l.text("Issue", "Issue"), topic.title)).selected(picked).value(topic.status.clone())),
                ]
                .align_y(Alignment::Center),
            );
            if picked {
                list = list.push(self.collab_topic(look, l, topic));
            }
        }
        if more > 0 {
            list = list.push(w::secondary(look, format!("+{more}")));
        }
        list.into()
    }

    /// What the last exchange of issues changed here: the issues new, changed, closed by it and
    /// gone, those still here to pick from the list.
    fn collab_overview<'a>(&'a self, look: Look, l: Language, seen: &'a Overview) -> Element<'a, Message> {
        let state = &self.collab;
        let title = format!("{}: {}", l.text("Veranderd sinds de vorige uitwisseling", "Changes since the last exchange"), seen.from);
        let close = named(button(text("×").size(14)).padding([0, 6]).style(move |_, s| w::button_style(look, K::Quiet, s)).on_press(go(Event::ChangesClose)), Node::new(Role::Button, l.text("Overzicht sluiten", "Close the overview")));
        let mut body = column![row![w::heading(look, title.clone(), 12.0).width(Length::Fill), close].align_y(Alignment::Center)].spacing(3);
        if seen.total() == 0 {
            body = body.push(w::secondary(look, l.text("Er is niets veranderd.", "Nothing changed.")));
        }
        let kinds = [
            (l.text("Nieuw", "New"), &seen.new, true),
            (l.text("Gewijzigd", "Changed"), &seen.changed, true),
            (l.text("Gesloten", "Closed"), &seen.closed, true),
            (l.text("Verdwenen", "Gone"), &seen.gone, false),
        ];
        for (label, issues, here) in kinds {
            if issues.is_empty() {
                continue;
            }
            body = body.push(w::secondary(look, format!("{label} · {}", issues.len())));
            for (guid, name) in issues.iter().take(8) {
                let name = if name.is_empty() { l.text("Zonder titel", "Untitled") } else { name.as_str() };
                // one that is not in the list any more cannot be picked
                let here = here && state.issues.topics.iter().any(|t| &t.guid == guid);
                let node = Node::new(if here { Role::Button } else { Role::Row }, format!("{label}: {name}"));
                body = body.push(if here {
                    let picked = state.topic.as_deref() == Some(guid.as_str());
                    named(button(text(name).size(12)).width(Length::Fill).padding([2, 6]).style(move |_, s| w::chip_style(look, picked, s)).on_press(go(Event::Topic((!picked).then(|| guid.clone())))), node)
                } else {
                    named(container(w::secondary(look, name)).padding([2, 6]).width(Length::Fill), node)
                });
            }
            if issues.len() > 8 {
                body = body.push(w::secondary(look, format!("+{}", issues.len() - 8)));
            }
        }
        let (edge, fill) = (Tone::Info.color(look), Tone::Info.tint(look));
        named(
            container(body).padding([6, 8]).width(Length::Fill).style(move |_| container::Style { background: Some(iced::Background::Color(fill)), border: iced::Border { color: edge, width: 1.0, radius: 4.0.into() }, ..Default::default() }),
            Node::new(Role::Group, title),
        )
    }

    /// An issue in full: what it says, how it stands, its viewpoints and its comments.
    fn collab_topic<'a>(&'a self, look: Look, l: Language, topic: &'a Topic) -> Element<'a, Message> {
        let state = &self.collab;
        let status = state.statuses.iter().find(|s| topic.status.eq_ignore_ascii_case(s.0)).cloned();
        let priority = state.priorities.iter().find(|s| topic.priority.eq_ignore_ascii_case(s.0)).cloned();
        let mut detail = column![
            w::text_field(look, l.text("Titel", "Title"), &topic.title, Some(|t| go(Event::Title(t))), D::Compact, None),
            w::text_field(look, l.text("Omschrijving", "Description"), &topic.description, Some(|t| go(Event::Description(t))), D::Compact, None),
            row![
                column![w::mono_label(look, l.text("Status", "Status")), w::select_named(look, l.text("Status", "Status"), &state.statuses, status, |s: Label| go(Event::Status(s.0)), D::Compact)].spacing(2).width(Length::FillPortion(1)),
                column![w::mono_label(look, l.text("Prioriteit", "Priority")), w::select_named(look, l.text("Prioriteit", "Priority"), &state.priorities, priority, |s: Label| go(Event::Priority(s.0)), D::Compact)].spacing(2).width(Length::FillPortion(1)),
            ]
            .spacing(8),
            row![
                container(w::text_field(look, l.text("Toegewezen aan", "Assigned to"), &topic.assigned_to, Some(|t| go(Event::Assigned(t))), D::Compact, None)).width(Length::FillPortion(3)),
                container(w::select_named(look, l.text("Toewijzen aan", "Assign to"), &state.team, None::<Choice>, |c: Choice| go(Event::AssignTo(c)), D::Compact)).width(Length::FillPortion(2)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
            row![
                container(w::text_field(look, l.text("Uiterlijk (JJJJ-MM-DD)", "Due (YYYY-MM-DD)"), &topic.due_date, Some(|t| go(Event::Due(t))), D::Compact, None)).width(Length::FillPortion(1)),
                container(w::text_field(look, l.text("Labels, met komma's", "Labels, with commas"), &state.labels_text, Some(|t| go(Event::Labels(t))), D::Compact, None)).width(Length::FillPortion(1)),
            ]
            .spacing(4),
            row(KINDS.iter().map(|&k| {
                let active = topic.kind.eq_ignore_ascii_case(k);
                named(button(text(kind_label(k, l)).size(12)).padding([3, 8]).style(move |_, s| w::chip_style(look, active, s)).on_press(go(Event::KindOf(k))), Node::new(Role::ToggleButton, format!("{}: {}", l.text("Soort", "Type"), kind_label(k, l))).selected(active))
            }))
            .spacing(4)
            .wrap(),
        ]
        .spacing(6);
        if let Some(first) = topic.viewpoints.first() {
            let mut views = row![].spacing(4).align_y(Alignment::Center);
            for k in 0..topic.viewpoints.len() {
                let label = format!("{} {}", l.text("Standpunt", "Viewpoint"), k + 1);
                views = views.push(named(button(text(label.clone()).size(12)).padding([3, 8]).style(move |_, s| w::chip_style(look, true, s)).on_press(go(Event::Viewpoint(topic.guid.clone(), k))), Node::new(Role::Button, label)));
            }
            if self.collab.markup {
                let label = l.text("Markeringen wissen", "Clear markups");
                views = views.push(named(button(text(label).size(12)).padding([3, 8]).style(move |_, s| w::button_style(look, K::Quiet, s)).on_press(go(Event::ClearMarkup)), Node::new(Role::Button, label)));
            }
            detail = detail.push(views.wrap());
            let mut facts = vec![format!("{} {}", first.selection.len(), l.text("geselecteerd", "selected"))];
            if !first.exceptions.is_empty() {
                facts.push(format!("{} {}", first.exceptions.len(), if first.default_visibility { l.text("verborgen", "hidden") } else { l.text("getoond", "shown") }));
            }
            if !first.clipping_planes.is_empty() {
                facts.push(format!("{} {}", first.clipping_planes.len(), l.text("snijvlakken", "clipping planes")));
            }
            if !first.coloring.is_empty() {
                facts.push(l.text("kleuren (niet getoond)", "colours (not shown)").to_string());
            }
            detail = detail.push(w::secondary(look, facts.join(" · ")));
            if let Some((_, whole)) = first.snapshot.as_ref().and_then(|(_, bytes)| self.collab.pictures.get(&(first.guid.clone(), bytes.len()))) {
                detail = detail.push(iced::widget::image(whole.clone()).width(Length::Fill));
            }
        }
        let day = |date: &str| date.get(..10).unwrap_or(date).to_string();
        detail = detail.push(w::secondary(look, format!("{} {} · {}", l.text("Gemaakt door", "Made by"), topic.creation_author, day(&topic.creation_date))));
        if !topic.comments.is_empty() {
            detail = detail.push(w::divider(look));
        }
        for comment in &topic.comments {
            detail = detail.push(column![w::secondary(look, format!("{} · {}", comment.author, day(&comment.date))), w::body(look, comment.text.clone())].spacing(1));
        }
        detail = detail.push(
            row![
                container(w::text_field(look, l.text("Opmerking", "Comment"), &state.comment, Some(|t| go(Event::Comment(t))), D::Compact, None)).width(Length::Fill),
                w::button(look, l.text("Plaatsen", "Post"), K::Secondary, D::Compact, None, (!state.comment.trim().is_empty()).then(|| go(Event::AddComment))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        detail = detail.push(w::button(look, l.text("Issue verwijderen", "Remove issue"), K::Danger, D::Compact, None, Some(go(Event::RemoveTopic))));
        container(detail).padding(iced::Padding { left: 8.0, bottom: 10.0, top: 2.0, right: 0.0 }).into()
    }

    fn collab_checks<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let mut list = column![].spacing(GAP);
        if self.model.is_none() {
            return list.push(w::heading(look, l.text("Model controleren", "Check model"), 14.0))
                .push(w::secondary(look, l.text("Open een IFC-bestand en kies Model controleren. De basiscontrole staat al klaar.", "Open an IFC file and choose Check model. The basic checks are ready.")))
                .push(w::button(look, l.text("Model openen", "Open model"), K::Primary, D::Compact, None, Some(Message::OpenDialog))).into();
        }
        // what to check and the buttons that check it stay; under them the results, scrolling
        // by themselves (optimizing an IFC file is not a check: its button is on the ribbon)
        // the results over the whole panel when asked
        if state.results_full && !state.checked.is_empty() && !state.checking {
            // (a notice over them, or it would not be seen)
            return column![].push(self.collab_notice(look, l)).push(self.check_results(look, l)).spacing(GAP).height(Length::Fill).into();
        }
        // while a check runs, the button that started it is its Stop, red and as wide as it was,
        // the other one is out of use, and beside them it says so
        let (check_words, ids_words, stop_words) = (l.text("Model controleren", "Check model"), l.text("IDS laden", "Load IDS"), l.text("Stoppen", "Stop"));
        let idle = !state.running;
        let check = if state.checking {
            sized_button(look, stop_words, &[check_words], K::Danger, Some(go(Event::Cancel)))
        } else {
            sized_button(look, check_words, &[check_words], K::Primary, idle.then(|| go(Event::Check)))
        };
        let ids = sized_button(look, ids_words, &[ids_words], K::Secondary, idle.then(|| go(Event::Open(File::Ids))));
        let mut buttons = row![check, ids].spacing(6).align_y(Alignment::Center);
        if state.checking {
            buttons = buttons.push(w::secondary(look, l.text("Model wordt gecontroleerd…", "Checking model…")));
        }
        // at the right of the buttons the way to one's own measures and rules
        buttons = buttons.push(Space::new().width(Length::Fill)).push(advanced_link(look, l, Event::ShowAdvanced(true)));
        list = list.push(self.model_ticks(look, l, !state.checking, |k| self.checks_model(k), Event::CheckModel)).push(self.check_picker(look, l)).push(buttons);
        if state.checking || state.checked.is_empty() {
            return list.into();
        }
        list.push(w::divider(look)).push(self.check_results(look, l)).height(Length::Fill).into()
    }

    /// Whether the results shown are not of what is ticked now: other checks, or a model ticked
    /// since that was not checked.
    fn check_stale(&self) -> bool {
        let state = &self.collab;
        let ifc = |e: &crate::app::ModelEntry| checkable_ifc(&e.model.path);
        state.check_set_places() != state.checked_sets
            || self.models.iter().enumerate().any(|(k, e)| self.checks_model(k) && ifc(e) && !state.checked.iter().any(|c| c.model == k))
    }

    /// Which of the open models to check or to clash, each with a tick; none when there is but
    /// one, for then there is nothing to choose. (Which models show is set on the ribbon's View
    /// tab.) Not while a run goes (`free` is off): its results are for the models it began with.
    fn model_ticks<'a>(&'a self, look: Look, l: Language, free: bool, ticked: impl Fn(usize) -> bool, event: fn(usize, bool) -> Event) -> Option<Element<'a, Message>> {
        if self.models.len() < 2 {
            return None;
        }
        let mut rows = column![].spacing(4);
        for (k, entry) in self.models.iter().enumerate() {
            let name = entry.model.path.file_name().and_then(|n| n.to_str()).unwrap_or("3D");
            let tick = free.then_some(move |on| go(event(k, on)));
            rows = rows.push(row![container(w::checkbox(look, name, ticked(k), tick)).width(Length::Fill), w::secondary(look, entry.model.format.clone())].spacing(6).align_y(Alignment::Center));
        }
        // many models: their list scrolls in a few rows, so the results keep their room; the edge
        // under it is dragged for more or fewer
        const FEW: f32 = 140.0;
        const MOST: f32 = 600.0;
        let height = match self.collab.models_height {
            Some(height) => Some(height.clamp(super::grip::LEAST_HEIGHT, MOST)),
            None if self.models.len() > 6 => Some(FEW),
            None => None,
        };
        let shown = self.models.len() as f32 * 22.0;
        let rows: Element<'a, Message> = match height {
            Some(height) => scrollable(container(rows).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(height).into(),
            None => rows.into(),
        };
        let grip = iced::widget::canvas(super::grip::ListEdge { height: height.unwrap_or(shown), over: false, line: look.color.border, to: Event::ModelsHeight }).width(Length::Fill).height(9);
        let says = l.text("Slepen: meer of minder modellen in beeld. Dubbelklik: weer zoals het was.", "Drag: more or fewer models in view. Double click: back as it was.");
        let edge = w::with_tooltip(look, named(grip, Node::new(Role::Label, l.text("Rand van de lijst met modellen", "Edge of the list of models"))), says, None);
        Some(column![w::mono_label(look, l.text("Modellen", "Models")), rows, edge].spacing(4).into())
    }

    /// The checks to run: one field that opens into the rule sets, each with a tick and what it
    /// checks. A tick leaves the list open, so several are ticked at once; they run together.
    /// The list lies over the panel and scrolls when it is long; a press outside it closes it.
    /// Rule sets that only hold clash tests are the Clashes', not here.
    fn check_picker<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let ticked = state.check_set_places();
        let open = state.check_sets_open;
        // in the order one thinks of them: the model checks, the standards (the IDS files and
        // the app's own ILS profile under them), the focus on rooms, one's own, and
        // last the IDS files loaded
        let kind = |k: usize, set: &RuleSet| match () {
            _ if state.loaded_ids.contains(&k) => 4,
            _ if Some(k) == state.custom_set => 3,
            _ if set.rooms.on || set.clashes.iter().any(|r| r.on && !is_clash(r)) => 2,
            _ if set.ils || !set.ids.is_empty() => 1,
            _ => 0,
        };
        let mut shown: Vec<(usize, &RuleSet)> = state.rule_sets.iter().enumerate().filter(|(_, set)| asks_checks(set)).collect();
        shown.sort_by_key(|&(k, set)| (kind(k, set), k));
        let mut sets = column![].spacing(GAP);
        for (k, set) in shown {
            // (a loaded file can be taken out again)
            let out = state.loaded_ids.contains(&k).then(|| w::button(look, l.text("Weg", "Remove"), K::Danger, D::Compact, None, Some(go(Event::RemoveIds(k)))));
            sets = sets.push(column![
                row![container(w::checkbox(look, &set.name, ticked.contains(&k), Some(move |on| go(Event::CheckSet(k, on))))).width(Length::Fill)].push(out).spacing(6).align_y(Alignment::Center),
                container(w::secondary(look, set.description.clone())).padding(iced::Padding { left: 26.0, ..iced::Padding::ZERO }),
            ].spacing(2));
        }
        let names = ticked.iter().filter_map(|&k| state.rule_sets.get(k)).map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ");
        self.set_picker(look, l.text("Controles", "Checks"), l.text("Kies controles", "Choose checks"), names, open, Event::CheckSetsOpen, sets)
    }

    /// A field that says what is ticked (`names`) and opens into `sets`, the list to tick in,
    /// under its heading `label`; `hint` while nothing is ticked.
    fn set_picker<'a>(&'a self, look: Look, label: &'a str, hint: &str, names: String, open: bool, event: fn(bool) -> Event, sets: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
        let c = look.color;
        let shown = row![
            text(if names.is_empty() { hint.to_string() } else { names.clone() }).size(look.text.body).color(c.text).width(Length::Fill),
            text(if open { "▴" } else { "▾" }).size(12).color(c.text_secondary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let field = button(shown).width(Length::Fill).padding([5, 8]).on_press(go(event(!open))).style(move |_, s| {
            let mut style = w::row_style(look, false, s);
            style.background = style.background.or(Some(iced::Background::Color(c.field)));
            style.border = iced::Border { color: if open { c.accent } else { c.border_strong }, width: 1.0, radius: 4.0.into() };
            style
        });
        // as high as the list is; it scrolls only when the window has no room for it
        let list = container(scrollable(container(sets).padding(iced::Padding { top: 8.0, bottom: 8.0, left: 8.0, right: 14.0 })).height(Length::Shrink))
            .width(Length::Fill)
            .style(move |_| raised(look));
        let field = named(field, Node::new(Role::ComboBox, label).value(names).expanded(open));
        column![w::mono_label(look, label), super::dropdown::dropdown(field, list.into(), open, go(event(false)))]
        .spacing(4)
        .into()
    }

    /// The notice of the panel, in a box of its own: what it says can take several lines in a
    /// narrow panel.
    fn collab_notice<'a>(&'a self, look: Look, l: Language) -> Option<Element<'a, Message>> {
        let (tone, message) = self.collab.notice.as_ref()?;
        let (edge, fill) = (tone.color(look), tone.tint(look));
        let close = named(button(text("×").size(14)).padding([0, 6]).style(move |_, s| w::button_style(look, K::Quiet, s)).on_press(go(Event::Dismiss)), Node::new(Role::Button, l.text("Melding sluiten", "Close the notice")));
        Some(
            container(row![w::body(look, message.clone()).width(Length::Fill), close].spacing(6).align_y(Alignment::Start))
                .padding([6, 8])
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(iced::Background::Color(fill)), border: iced::Border { color: edge, width: 1.0, radius: 4.0.into() }, ..Default::default() })
                .into(),
        )
    }

    /// The advanced settings of the checks, in a pop-up: one's own measures of rooms, doors,
    /// escape routes and fire, one's own rules (and those as an IDS), the IDS files loaded. They
    /// make one's own set (Custom), ticked among the checks and coming before their measures.
    fn check_advanced<'a>(&'a self, look: Look, l: Language, close_icon: &'static str) -> Element<'a, Message> {
        let state = &self.collab;
        let rules = state.custom_rules();
        let mut list = column![w::secondary(look, l.text(
            "Wat je hier instelt komt in je eigen controle Aangepast. Die staat daarna in de lijst Controles. Elke aangevinkte controle toetst met haar eigen maten; bij elke bevinding staat bij welke controle hij hoort.",
            "What you set here goes into your own check Custom. It is then in the Checks list. Each ticked check tests with its own measures; each finding says which check it belongs to.",
        ))]
        .spacing(GAP);
        // what the pop-up did (bSDD's properties added, an IDS saved) is told in it
        if let Some(notice) = self.collab_notice(look, l) {
            list = list.push(notice);
        }
        if state.running {
            list = list.push(w::secondary(look, l.text("Bezig…", "Working…")));
        }
        // the measures of rooms, doors, escape routes and fire
        let rooms_on = rules.is_some_and(|r| r.rooms.on);
        list = list.push(w::mono_label(look, l.text("Ruimtes, deuren, vluchtwegen en brand", "Rooms, doors, escape routes and fire")));
        list = list.push(w::checkbox(look, l.text("Eigen maten gebruiken", "Use own measures"), rooms_on, Some(|on| go(Event::Rooms(on)))));
        if rooms_on {
            let names = [l.text("Vrije hoogte ruimte", "Free height of a room"), l.text("Breedte deur", "Width of a door"), l.text("Hoogte deur", "Height of a door"), l.text("Loopafstand tot uitgang", "Walk to a way out"), l.text("Drempel deur", "Threshold of a door"), l.text("Helling 1 op", "Ramp 1 in"), l.text("Draaicirkel", "Turning circle"), l.text("Vrije ruimte bij deur", "Free space at a door"), l.text("Vloer per brandcompartiment", "Floor per fire compartment")];
            for (k, name) in names.into_iter().enumerate() {
                let typed = state.room_amounts.get(k).map(String::as_str).unwrap_or("");
                list = list.push(
                    // the unit in a room of its own width, so the fields stand in one column
                    container(row![w::secondary(look, name).width(Length::Fill), container(w::text_field(look, "m", typed, Some(move |t| go(Event::RoomAmount(k, t))), D::Compact, None)).width(64), container(w::secondary(look, if k == 8 { "m²" } else if k == 5 { "" } else { "m" })).width(22)].spacing(4).align_y(Alignment::Center))
                        .padding(iced::Padding { left: 26.0, ..iced::Padding::ZERO }),
                );
            }
        }
        // one's own rules: a class, a property and, when asked, its value
        list = list.push(w::divider(look));
        let any = rules.is_some_and(|r| !r.info_rules.is_empty());
        list = list.push(row![
            w::mono_label(look, l.text("Eigen regels", "Own rules")).width(Length::Fill),
            w::button(look, l.text("Alle regels verwijderen", "Remove all rules"), K::Danger, D::Compact, None, any.then(|| go(Event::RemoveAllInfoRules))),
            w::button(look, l.text("Regel toevoegen", "Add rule"), K::Secondary, D::Compact, None, Some(go(Event::AddInfoRule))),
        ]
        .spacing(6)
        .align_y(Alignment::Center));
        for (k, rule) in rules.map(|r| r.info_rules.as_slice()).unwrap_or_default().iter().enumerate() {
            let field = |n: u8, hint: &'a str, value: &'a str, portion: u16| container(w::text_field(look, hint, value, Some(move |t| go(Event::InfoRuleField(k, n, t))), D::Compact, None)).width(Length::FillPortion(portion));
            list = list.push(
                column![
                    row![
                        named(w::checkbox(look, "", rule.on, Some(move |on| go(Event::InfoRuleOn(k, on)))),
                            Node::new(Role::CheckBox, format!("{} {}", l.text("Eigen regel", "Custom rule"), k + 1)).checked(rule.on)),
                        field(0, l.text("Naam van de regel", "Name of the rule"), &rule.name, 5),
                        w::button(look, l.text("Weg", "Remove"), K::Danger, D::Compact, None, Some(go(Event::RemoveInfoRule(k)))),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    // from wide to narrow: the class, its property set, a property of that set,
                    // then the value it must have
                    row![
                        container(self.info_class_picker(look, l, k, rule)).width(Length::FillPortion(1)),
                        container(self.info_set_picker(look, l, k, rule)).width(Length::FillPortion(1)),
                        w::button(look, "bSDD", K::Quiet, D::Compact, None, (!state.running && !rule.class.trim().is_empty()).then(|| go(Event::Bsdd(k)))),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                    row![
                        container(self.info_property_picker(look, l, k, rule)).width(Length::FillPortion(1)),
                        container(self.info_condition_picker(look, l, k, rule)).width(Length::FillPortion(1)),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                ]
                .push(self.info_values(look, l, k, rule))
                .spacing(3),
            );
        }
        if rules.and_then(|r| r.own_ids()).is_some() {
            list = list.push(row![w::secondary(look, l.text("De regels worden als IDS gecontroleerd.", "The rules are checked as an IDS.")).width(Length::Fill), w::button(look, l.text("Als IDS opslaan", "Save as IDS"), K::Quiet, D::Compact, None, Some(go(Event::Export(Report::OwnIds))))].align_y(Alignment::Center));
        }
        let body = scrollable(container(list).padding(iced::Padding { right: 12.0, ..iced::Padding::ZERO })).height(Length::Shrink);
        // Done keeps it, the cross throws what was changed away
        let done = go(Event::ShowAdvanced(false));
        w::dialog(look, l.text("Geavanceerde controles", "Advanced checks"), close_icon, Some(go(Event::DropAdvanced)), container(body).max_height(560).into(), None, vec![w::button(look, l.text("Klaar", "Done"), K::Primary, D::Regular, None, Some(done))], true)
    }

    /// The class of an own rule, picked: from the classes of the open model (with how many
    /// elements each has), from IFC 4.3 as bSDD has it, or as typed.
    fn info_class_picker<'a>(&'a self, look: Look, l: Language, k: usize, rule: &'a crate::collab::rules::InfoRule) -> Element<'a, Message> {
        let state = &self.collab;
        let c = look.color;
        let open = state.info_pick == Some((k, 1));
        let field = self.info_picker_field(look, &rule.class, l.text("Kies IFC-klasse", "Choose IFC class"), open, (k, 1));
        let field = named(field, Node::new(Role::ComboBox, l.text("IFC-klasse", "IFC class")).value(rule.class.clone()).expanded(open));
        if !open {
            return super::dropdown::dropdown(field, Space::new().into(), false, go(Event::InfoPick(None)));
        }
        let needle = state.info_search.trim().to_ascii_lowercase();
        let hit = |s: &str| s.to_ascii_lowercase().contains(&needle);
        let bsdd = match &state.bsdd_classes {
            Some(Ok(classes)) => classes.as_slice(),
            _ => &[],
        };
        // Enter takes a class known by that name as it is written, else the text as typed
        let typed = state.info_search.trim();
        let known = state.info_classes.iter().map(|(c, _)| c.as_str()).chain(bsdd.iter().map(|c| c.code.as_str())).find(|c| c.eq_ignore_ascii_case(typed));
        let mut rows = column![];
        if !typed.is_empty() && known != Some(typed) {
            rows = rows.push(self.info_picker_row(look, format!("{} '{typed}'", l.text("Gebruik", "Use")), String::new(), false, go(Event::InfoClass(k, typed.to_string()))));
        }
        let in_model: Vec<_> = state.info_classes.iter().filter(|(class, _)| hit(class)).collect();
        if !in_model.is_empty() {
            rows = rows.push(self.info_picker_head(look, l.text("In dit model", "In this model")));
            for (class, count) in in_model {
                rows = rows.push(self.info_picker_row(look, class.clone(), count.to_string(), rule.class.eq_ignore_ascii_case(class), go(Event::InfoClass(k, class.clone()))));
            }
        }
        // all of IFC 4.3 only when asked for on purpose: bSDD limits how often it answers
        rows = rows.push(self.info_picker_head(look, "IFC 4.3 (bSDD)"));
        if !state.info_bsdd {
            rows = rows.push(self.info_picker_row(look, l.text("Zoeken in IFC 4.3 (bSDD)…", "Search IFC 4.3 (bSDD)…").to_string(), String::new(), false, go(Event::InfoBsdd)));
        } else if state.bsdd_asking.contains("") {
            rows = rows.push(w::secondary(look, l.text("Laden…", "Loading…")));
        } else if let Some(Err(e)) = &state.bsdd_classes {
            rows = rows.push(text(e.clone()).size(look.text.label).color(c.error));
        } else {
            const MOST: usize = 50;
            let found: Vec<_> = bsdd.iter().filter(|class| hit(&class.code) || hit(&class.name)).collect();
            for class in found.iter().take(MOST) {
                rows = rows.push(self.info_picker_row(look, class.code.clone(), String::new(), rule.class.eq_ignore_ascii_case(&class.code), go(Event::InfoClass(k, class.code.clone()))));
            }
            if found.is_empty() {
                rows = rows.push(w::secondary(look, l.text("Niets gevonden.", "Nothing found.")));
            } else if found.len() > MOST {
                rows = rows.push(w::secondary(look, format!("{} {}", found.len() - MOST, l.text("meer; typ verder.", "more; keep typing."))));
            }
        }
        let search = self.info_picker_search(look, l.text("Zoek of typ een klasse", "Search or type a class"), go(Event::InfoClass(k, known.unwrap_or(typed).to_string())));
        super::dropdown::dropdown(field, self.info_picker_list(look, search, rows), true, go(Event::InfoPick(None)))
    }

    /// The property set of an own rule, picked from the sets bSDD has for its class (with how
    /// many properties each holds), or as typed; the properties to pick are then that set's.
    fn info_set_picker<'a>(&'a self, look: Look, l: Language, k: usize, rule: &'a crate::collab::rules::InfoRule) -> Element<'a, Message> {
        let state = &self.collab;
        let c = look.color;
        let open = state.info_pick == Some((k, 2));
        let field = self.info_picker_field(look, &rule.set, l.text("Kies eigenschappenset", "Choose property set"), open, (k, 2));
        let field = named(field, Node::new(Role::ComboBox, l.text("Eigenschappenset", "Property set")).value(rule.set.clone()).expanded(open));
        if !open {
            return super::dropdown::dropdown(field, Space::new().into(), false, go(Event::InfoPick(None)));
        }
        let needle = state.info_search.trim().to_ascii_lowercase();
        let key = rule.class.trim().to_ascii_lowercase();
        let found = state.bsdd_properties.get(&key);
        // the sets, each once, with how many of the class's properties they hold
        let mut sets: Vec<(String, usize)> = Vec::new();
        if let Some(Ok(list)) = found {
            for p in list.iter().filter(|p| !p.set.is_empty()) {
                match sets.iter_mut().find(|(s, _)| s == &p.set) {
                    Some((_, n)) => *n += 1,
                    None => sets.push((p.set.clone(), 1)),
                }
            }
        }
        sets.sort();
        let typed = state.info_search.trim();
        let mut rows = column![];
        if !typed.is_empty() && !sets.iter().any(|(s, _)| s.eq_ignore_ascii_case(typed)) {
            rows = rows.push(self.info_picker_row(look, format!("{} '{typed}'", l.text("Gebruik", "Use")), String::new(), false, go(Event::InfoRuleField(k, 2, typed.to_string()))));
        }
        // any set: the property is looked for in every set the element has
        rows = rows.push(self.info_picker_row(look, l.text("Elke set", "Any set").to_string(), String::new(), rule.set.is_empty(), go(Event::InfoRuleField(k, 2, String::new()))));
        if key.is_empty() {
            rows = rows.push(w::secondary(look, l.text("Kies eerst een klasse, of typ een set.", "Choose a class first, or type a set.")));
        } else if state.bsdd_asking.contains(&key) {
            rows = rows.push(w::secondary(look, l.text("Laden…", "Loading…")));
        } else if let Some(Err(e)) = found {
            rows = rows.push(text(e.clone()).size(look.text.label).color(c.error));
        } else {
            for (set, count) in sets.iter().filter(|(s, _)| s.to_ascii_lowercase().contains(&needle)) {
                rows = rows.push(self.info_picker_row(look, set.clone(), count.to_string(), rule.set.eq_ignore_ascii_case(set), go(Event::InfoRuleField(k, 2, set.clone()))));
            }
        }
        let search = self.info_picker_search(look, l.text("Zoek of typ een set", "Search or type a set"), go(Event::InfoRuleField(k, 2, typed.to_string())));
        super::dropdown::dropdown(field, self.info_picker_list(look, search, rows), true, go(Event::InfoPick(None)))
    }

    /// What an own rule asks of the value: one of the conditions an IDS can say.
    fn info_condition_picker<'a>(&'a self, look: Look, l: Language, k: usize, rule: &'a crate::collab::rules::InfoRule) -> Element<'a, Message> {
        use crate::collab::rules::ValueCondition as Condition;
        let open = self.collab.info_pick == Some((k, 4));
        let name = |c: Condition| match c {
            Condition::Exists => l.text("Bestaat (elke waarde)", "Exists (any value)"),
            Condition::Is => l.text("Is gelijk aan", "Equals"),
            Condition::OneOf => l.text("Is een van", "Is one of"),
            Condition::Contains => l.text("Bevat", "Contains"),
            Condition::StartsWith => l.text("Begint met", "Starts with"),
            Condition::AtLeast => l.text("Minimaal", "At least"),
            Condition::AtMost => l.text("Maximaal", "At most"),
            Condition::Between => l.text("Tussen", "Between"),
        };
        let field = self.info_picker_field(look, name(rule.condition), l.text("Voorwaarde", "Condition"), open, (k, 4));
        let field = named(field, Node::new(Role::ComboBox, l.text("Voorwaarde", "Condition")).value(name(rule.condition)).expanded(open));
        if !open {
            return super::dropdown::dropdown(field, Space::new().into(), false, go(Event::InfoPick(None)));
        }
        let mut rows = column![];
        for condition in Condition::ALL {
            rows = rows.push(self.info_picker_row(look, name(condition).to_string(), String::new(), rule.condition == condition, go(Event::InfoCondition(k, condition))));
        }
        let list = container(rows).padding(4).width(Length::Fill).style(move |_| container::Style {
            background: Some(iced::Background::Color(look.color.raised)),
            border: iced::Border { color: look.color.border_strong, width: 1.0, radius: 4.0.into() },
            shadow: iced::Shadow { color: iced::Color { a: 0.18, ..iced::Color::BLACK }, offset: iced::Vector::new(0.0, 3.0), blur_radius: 10.0 },
            ..Default::default()
        });
        super::dropdown::dropdown(field, list.into(), true, go(Event::InfoPick(None)))
    }

    /// The value (or the two of a range) an own rule's condition is held to; none when the
    /// condition asks only that the property is there.
    fn info_values<'a>(&'a self, look: Look, l: Language, k: usize, rule: &'a crate::collab::rules::InfoRule) -> Option<Element<'a, Message>> {
        use crate::collab::rules::ValueCondition as Condition;
        let field = |n: u8, hint: &'a str, value: &'a str| container(w::text_field(look, hint, value, Some(move |t| go(Event::InfoRuleField(k, n, t))), D::Compact, None)).width(Length::Fill);
        let hint = match rule.condition {
            Condition::Exists => return None,
            Condition::Is => l.text("waarde; leeg voor elke, * voor een patroon", "value; empty for any, * for a pattern"),
            Condition::OneOf => l.text("waarden, apart door |", "values, apart by |"),
            Condition::Contains | Condition::StartsWith => l.text("tekst", "text"),
            Condition::AtLeast | Condition::AtMost => l.text("getal", "number"),
            Condition::Between => {
                return Some(row![field(4, l.text("van", "from"), &rule.value), w::secondary(look, l.text("tot en met", "up to")), field(5, l.text("tot", "to"), &rule.upto)].spacing(6).align_y(Alignment::Center).into());
            }
        };
        Some(field(4, hint, &rule.value).into())
    }

    /// The property of an own rule, picked from those bSDD has for its class (by property set),
    /// or as typed; picking one sets its property set too.
    fn info_property_picker<'a>(&'a self, look: Look, l: Language, k: usize, rule: &'a crate::collab::rules::InfoRule) -> Element<'a, Message> {
        use crate::collab::bsdd::Property;
        let state = &self.collab;
        let c = look.color;
        let open = state.info_pick == Some((k, 3));
        let field = self.info_picker_field(look, &rule.property, l.text("Kies eigenschap", "Choose property"), open, (k, 3));
        let field = named(field, Node::new(Role::ComboBox, l.text("Eigenschap", "Property")).value(rule.property.clone()).expanded(open));
        if !open {
            return super::dropdown::dropdown(field, Space::new().into(), false, go(Event::InfoPick(None)));
        }
        let needle = state.info_search.trim().to_ascii_lowercase();
        let hit = |s: &str| s.to_ascii_lowercase().contains(&needle);
        let key = rule.class.trim().to_ascii_lowercase();
        let found = state.bsdd_properties.get(&key);
        let known: &[Property] = match found {
            Some(Ok(list)) => list,
            _ => &[],
        };
        // Enter takes the property of that code when bSDD has it, else the text as typed (the
        // rule keeps its set)
        let typed = state.info_search.trim();
        let exact = known.iter().find(|p| p.code.eq_ignore_ascii_case(typed));
        let submit = exact.cloned().unwrap_or_else(|| Property { set: String::new(), code: typed.to_string(), name: String::new() });
        let mut rows = column![];
        if !typed.is_empty() && exact.is_none() {
            rows = rows.push(self.info_picker_row(look, format!("{} '{typed}'", l.text("Gebruik", "Use")), String::new(), false, go(Event::InfoProperty(k, submit.clone()))));
        }
        if key.is_empty() {
            rows = rows.push(w::secondary(look, l.text("Kies eerst een klasse, of typ een eigenschap.", "Choose a class first, or type a property.")));
        } else if state.bsdd_asking.contains(&key) {
            rows = rows.push(w::secondary(look, l.text("Laden…", "Loading…")));
        } else if let Some(Err(e)) = found {
            rows = rows.push(text(e.clone()).size(look.text.label).color(c.error));
            rows = rows.push(w::secondary(look, l.text("Typ de eigenschap zelf.", "Type the property yourself.")));
        } else if known.is_empty() {
            rows = rows.push(w::secondary(look, l.text("bSDD kent geen eigenschappen voor deze klasse; typ er een.", "bSDD has no properties for this class; type one.")));
        } else {
            // by property set, the sets and their properties in order; with a set chosen only
            // that set's
            let in_set = |p: &Property| rule.set.trim().is_empty() || p.set.eq_ignore_ascii_case(rule.set.trim());
            let mut shown: Vec<&Property> = known.iter().filter(|p| in_set(p) && (hit(&p.set) || hit(&p.code) || hit(&p.name))).collect();
            shown.sort_by(|a, b| (&a.set, &a.name).cmp(&(&b.set, &b.name)));
            let mut set = None;
            for p in &shown {
                if set != Some(&p.set) {
                    set = Some(&p.set);
                    rows = rows.push(self.info_picker_head(look, if p.set.is_empty() { "—" } else { p.set.as_str() }));
                }
                let name = if p.name.is_empty() { p.code.clone() } else { p.name.clone() };
                let chosen = rule.property == p.code && (rule.set.is_empty() || rule.set == p.set);
                rows = rows.push(self.info_picker_row(look, name, String::new(), chosen, go(Event::InfoProperty(k, (*p).clone()))));
            }
            if shown.is_empty() {
                rows = rows.push(w::secondary(look, l.text("Niets gevonden.", "Nothing found.")));
            }
        }
        let search = self.info_picker_search(look, l.text("Zoek of typ een eigenschap", "Search or type a property"), go(Event::InfoProperty(k, submit)));
        super::dropdown::dropdown(field, self.info_picker_list(look, search, rows), true, go(Event::InfoPick(None)))
    }

    /// The field of a picker of an own rule: what is chosen, else what to do; a press opens or
    /// closes its list.
    fn info_picker_field<'a>(&'a self, look: Look, chosen: &str, hint: &str, open: bool, pick: (usize, u8)) -> Element<'a, Message> {
        let c = look.color;
        let empty = chosen.trim().is_empty();
        let shown = row![
            text(if empty { hint.to_string() } else { chosen.to_string() }).size(look.text.body).color(if empty { c.text_secondary } else { c.text }).width(Length::Fill),
            text(if open { "▴" } else { "▾" }).size(12).color(c.text_secondary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        button(shown)
            .width(Length::Fill)
            .padding([5, 8])
            .on_press(go(Event::InfoPick((!open).then_some(pick))))
            .style(move |_, s| {
                let mut style = w::row_style(look, false, s);
                style.background = style.background.or(Some(iced::Background::Color(c.field)));
                style.border = iced::Border { color: if open { c.accent } else { c.border_strong }, width: 1.0, radius: 4.0.into() };
                style
            })
            .into()
    }

    /// The search over a picker's list; Enter sends `on_submit`.
    fn info_picker_search<'a>(&'a self, look: Look, hint: &'a str, on_submit: Message) -> Element<'a, Message> {
        use iced::widget::text_input;
        let c = look.color;
        let typed = self.collab.info_search.as_str();
        let input = text_input(hint, typed)
            .id(INFO_SEARCH)
            .on_input(|t| go(Event::InfoSearch(t)))
            .on_submit(on_submit)
            .size(look.text.body)
            .padding([4, 8])
            .style(move |_, status| text_input::Style {
                background: iced::Background::Color(c.field),
                border: iced::Border { color: if matches!(status, text_input::Status::Focused { .. }) { c.accent } else { c.border_strong }, width: 1.0, radius: 4.0.into() },
                icon: c.text_secondary,
                placeholder: c.text_secondary,
                value: c.text,
                selection: iced::Color { a: 0.35, ..c.accent },
            });
        named(input, Node::new(Role::TextField, hint).value(typed))
    }

    /// The list of a picker: its search on top, under it the rows, which scroll.
    fn info_picker_list<'a>(&'a self, look: Look, search: Element<'a, Message>, rows: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
        let c = look.color;
        container(column![
            container(search).padding(6),
            scrollable(container(rows.spacing(1)).padding(iced::Padding { top: 0.0, bottom: 6.0, left: 6.0, right: 14.0 })).height(Length::Shrink),
        ])
        .width(Length::Fill)
        .max_height(340)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(c.raised)),
            border: iced::Border { color: c.border_strong, width: 1.0, radius: 4.0.into() },
            shadow: iced::Shadow { color: iced::Color { a: 0.18, ..iced::Color::BLACK }, offset: iced::Vector::new(0.0, 3.0), blur_radius: 10.0 },
            ..Default::default()
        })
        .into()
    }

    /// A heading in a picker's list.
    fn info_picker_head<'a>(&'a self, look: Look, title: &str) -> Element<'a, Message> {
        container(text(title.to_string()).size(look.text.label).color(look.color.text_secondary)).padding(iced::Padding { top: 6.0, bottom: 2.0, left: 4.0, right: 0.0 }).into()
    }

    /// A row of a picker's list to pick: its text, at the right a little more (a count), the
    /// one chosen in the accent's colour.
    fn info_picker_row<'a>(&'a self, look: Look, main: String, side: String, chosen: bool, on_press: Message) -> Element<'a, Message> {
        let c = look.color;
        let line = row![
            text(main).size(look.text.body).color(if chosen { c.accent_text } else { c.text }).width(Length::Fill),
            text(side).size(look.text.label).color(c.text_secondary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        button(line).width(Length::Fill).padding([3, 6]).on_press(on_press).style(move |_, s| w::row_style(look, false, s)).into()
    }

    /// What the checks found, under a heading as the panel's other parts: on top how it came out
    /// and what to make of it, under that a card for each rule, which scroll by themselves.
    fn check_results<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        // a group's class stands out from its storey
        const SEMIBOLD: iced::Font = iced::Font { weight: iced::font::Weight::Semibold, ..openaec_ui::fonts::BODY };
        let state = &self.collab;
        let c = look.color;
        // the button that gives the results the whole panel (or takes it back)
        let full = state.results_full;
        // (arrows out of the corners to grow, into the middle to shrink)
        let grow_words = if full { l.text("Resultaten verkleinen", "Shrink the results") } else { l.text("Resultaten over het hele paneel", "Results over the whole panel") };
        let grow = w::with_tooltip(look, w::icon_button(look, crate::b2::small(if full { "panel.shrink" } else { "panel.grow" }), 24.0, false, grow_words, Some(go(Event::ResultsFull(!full)))), grow_words, None);
        let mut list = column![].spacing(GAP);
        // how the rules came out, over all models
        let specs = || state.checked.iter().filter_map(|c| c.report.as_ref().ok()).flat_map(|r| &r.specifications);
        let count = |f: &dyn Fn(&SpecificationResult) -> bool| specs().filter(|s| f(s)).count();
        let failed = count(&|s| s.status == ValidationStatus::Failed && s.severity != Severity::Warning);
        let warned = count(&|s| s.status == ValidationStatus::Failed && s.severity == Severity::Warning);
        let unknown = count(&|s| s.status == ValidationStatus::NotCheckable);
        let passed = count(&|s| s.status == ValidationStatus::Passed);
        // how many rules came out how, in soft pills
        let mut summary = row![].spacing(4).align_y(Alignment::Center);
        for (n, label, tone) in [
            (failed, l.text("voldoen niet", "fail"), Tone::Error),
            (warned, l.text("met waarschuwing", "with a warning"), Tone::Warning),
            (unknown, l.text("niet te controleren", "not checkable"), Tone::Info),
            (passed, l.text("voldoen", "pass"), Tone::Success),
        ] {
            if n > 0 {
                summary = summary.push(pill(look, format!("{n} {label}"), Some(tone)));
            }
        }
        // the results are of what was ticked when they were made: said when that has changed
        let stale = self.check_stale().then(|| {
            row![
                text(l.text("Je keuze is veranderd. Dit zijn de resultaten van de vorige controle.", "Your choice has changed. These are the results of the check before.")).size(look.text.label).color(c.text).width(Length::Fill),
                w::button(look, l.text("Opnieuw controleren", "Check again"), K::Secondary, D::Compact, None, (!state.running).then(|| go(Event::Check))),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        });
        let mut head = column![row![w::mono_label(look, l.text("Resultaten", "Results")).width(Length::Fill), grow].spacing(6).align_y(Alignment::Center)]
            .push(stale)
            .push(summary.wrap())
            .spacing(6);
        // what to make of them: issues, and the reports in one list of formats
        let formats: [(&str, Report); 6] = [("PDF", Report::Pdf), ("Excel", Report::Xlsx), ("HTML", Report::Html), ("CSV", Report::Csv), ("JSON", Report::Json), (l.text("Samenvatting", "Summary"), Report::Summary)];
        let mut items = column![].spacing(2);
        for (label, report) in formats {
            items = items.push(button(text(label).size(look.text.body).color(c.text)).width(Length::Fill).padding([4, 8]).style(move |_, s| w::row_style(look, false, s)).on_press(go(Event::Export(report))));
        }
        let menu = container(items).padding(4).width(Length::Fill).style(move |_| container::Style {
            background: Some(iced::Background::Color(c.raised)),
            border: iced::Border { color: c.border_strong, width: 1.0, radius: 4.0.into() },
            shadow: iced::Shadow { color: iced::Color { a: 0.18, ..iced::Color::BLACK }, offset: iced::Vector::new(0.0, 3.0), blur_radius: 10.0 },
            ..Default::default()
        });
        let open = state.export_open;
        // Make issues and Export as wide as each other, and as the longest format, so the list
        // under Export reads in full
        let (make_words, export_words) = (l.text("Issues maken", "Make issues"), if open { l.text("Exporteren ▴", "Export ▴") } else { l.text("Exporteren ▾", "Export ▾") });
        let sizes = [make_words, l.text("Exporteren ▴", "Export ▴"), l.text("Samenvatting", "Summary")];
        let export = sized_button(look, export_words, &sizes, K::Secondary, Some(go(Event::ExportOpen(!open))));
        head = head.push(
            row![
                sized_button(look, make_words, &sizes, K::Secondary, (failed + warned > 0).then(|| go(Event::IssuesFromChecks))),
                super::dropdown::dropdown(export, menu.into(), open, go(Event::ExportOpen(false))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        // what each issue made holds
        let per: Vec<Choice> = [l.text("Een issue per regel", "An issue per rule"), l.text("Een issue per element", "An issue per element"), l.text("Een issue per regel en bouwlaag", "An issue per rule and storey")].into_iter().enumerate().map(|(k, words)| Choice(k, words.to_string())).collect();
        let per_now = IssuesPer::ALL.iter().position(|p| *p == state.issues_per).and_then(|k| per.get(k)).cloned();
        head = head.push(pick(look, l.text("Wat een issue bevat", "What an issue holds"), per, per_now, |c: Choice| go(Event::IssuesPer(IssuesPer::ALL[c.0.min(2)]))));
        head = head.push(w::checkbox(look, l.text("Verberg wat voldoet", "Hide passed"), state.only_failed, Some(|on| go(Event::OnlyFailed(on)))));
        head = head.push(self.class_filter_field(look, l));
        // the findings held to the classes asked: those on an element of one of them
        let filter = self.class_filter();
        // a rule's card: raised, with an edge, the accent edge when it is open
        let card = move |content: Element<'a, Message>, open: bool| -> Element<'a, Message> {
            container(content)
                .padding(4)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(c.raised)),
                    border: iced::Border { color: if open { c.accent } else { c.border }, width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                })
                .into()
        };
        for (c, checked) in state.checked.iter().enumerate() {
            // the file's name over its results, with one file as with more: it folds them away, and
            // says how many of its rules did not pass
            let folded = state.folded_results.contains(&checked.model);
            let bad = checked.report.as_ref().map_or(0, |r| r.specifications.iter().filter(|s| s.status == ValidationStatus::Failed).count());
            let worst = checked.report.as_ref().map_or(Tone::Error, |r| if r.specifications.iter().any(|s| s.status == ValidationStatus::Failed && s.severity != Severity::Warning) { Tone::Error } else { Tone::Warning });
            let place = checked.model;
            let line = row![
                text(if folded { "▸" } else { "▾" }).size(20).line_height(1.0).color(look.color.text).width(18),
                w::heading(look, checked.name.clone(), 13.0).wrapping(iced::widget::text::Wrapping::WordOrGlyph).width(Length::Fill),
            ]
            .push((bad > 0).then(|| pill(look, bad, Some(worst))))
            .spacing(6)
            .align_y(Alignment::Center);
            list = list.push(named(button(line).width(Length::Fill).padding([4, 2]).style(move |_, st| w::row_style(look, false, st)).on_press(go(Event::ResultsModel(place, folded))), Node::new(Role::Row, checked.name.clone()).expanded(!folded)));
            if folded {
                continue;
            }
            let report = match &checked.report {
                Ok(report) => report,
                Err(e) => {
                    list = list.push(pill(look, l.text("Controle mislukt", "Check failed"), Some(Tone::Error)))
                        .push(w::secondary(look, e.clone()));
                    continue;
                }
            };
            if !report.ids_title.is_empty() {
                list = list.push(w::secondary(look, format!("IDS · {}", report.ids_title)));
            }
            let mut any = false;
            let in_class = |f: &bim_validator_core::Finding| filter.as_ref().is_none_or(|ids| self.finding_element(checked.model, f.express_id).is_some_and(|id| ids.contains(&id)));
            for (s, spec) in report.specifications.iter().enumerate() {
                if spec.source == bim_validator_core::RuleSource::ModelChecks && spec.identifier.as_deref() == Some(FILE_CHECK_ERROR) {
                    any = true;
                    list = list.push(pill(look, l.text("Bestandscontrole mislukt", "File check failed"), Some(Tone::Error)))
                        .push(w::body(look, if report.specifications.len() > 1 {
                            l.text("Alleen de 3D-geometrie is gecontroleerd. Controleer het bronbestand en de regelset.", "Only the 3D geometry was checked. Review the source file and the rule set.")
                        } else {
                            l.text("Geen controle uitgevoerd. Controleer het bronbestand en de regelset.", "No checks completed. Review the source file and the rule set.")
                        }))
                        .push(w::secondary(look, spec.reasons.join(" ")));
                    continue;
                }
                if state.only_failed && spec.status == ValidationStatus::Passed {
                    continue;
                }
                // held to a class: only the rules an element of it does not meet, and how many
                let held = filter.as_ref().map(|_| spec.findings.iter().filter(|f| f.status != ValidationStatus::Passed && in_class(f)).count());
                if held == Some(0) {
                    continue;
                }
                any = true;
                // a rule opens only when there is something to show: one that passed does nothing
                let more = !spec.reasons.is_empty() || spec.findings.iter().any(|f| f.status != ValidationStatus::Passed);
                let open = more && state.open_spec == Some((c, s));
                let name = spec_name(spec.identifier.as_deref(), &spec.name, l);
                let title = match &spec.identifier {
                    Some(code) if !code.is_empty() && !spec.name.starts_with(code.as_str()) => format!("{code} · {name}"),
                    _ => name.to_string(),
                };
                // the name over its count and how it came out: a panel is narrow
                let line = column![
                    w::body(look, title),
                    row![
                        w::secondary(look, if let Some(held) = held {
                            format!("{held} {}", l.text("in deze klasse", "in this class"))
                        } else if spec.applicable_count == 0 && spec.source == bim_validator_core::RuleSource::Ids && spec.status != ValidationStatus::NotCheckable {
                            l.text("Geen objecten gevonden", "No matching objects").to_string()
                        } else {
                            format!("{} / {} {}", spec.passed_count, spec.applicable_count, l.text("voldoen", "pass"))
                        }).width(Length::Fill),
                        pill(look, spec_text(spec, l), spec_tone(spec.status, spec.severity)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                ]
                .spacing(2);
                let rule = named(button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| w::row_style(look, false, st)).on_press_maybe(more.then(|| go(Event::Spec((!open).then_some((c, s)))))), Node::new(Role::Row, format!("{}: {}", l.text("Regel", "Rule"), spec.identifier.clone().unwrap_or_else(|| spec.name.clone()))).expanded(open).value(spec_text(spec, l)));
                if !open {
                    list = list.push(card(rule, false));
                } else {
                    // (`c` is the model here; the colours under another name)
                    let lc = look.color;
                    let small = |s: String| text(s).size(look.text.label).color(lc.text_secondary);
                    let mut findings = column![].spacing(GAP);
                    // why the rule came out so: short and quiet
                    if !spec.reasons.is_empty() {
                        findings = findings.push(column(spec.reasons.iter().map(|r| small(r.clone()).into())).spacing(2));
                    }
                    const PAGE: usize = 40;
                    let mut groups = std::collections::BTreeMap::new();
                    for f in spec.findings.iter().filter(|f| f.status != ValidationStatus::Passed && in_class(f)) {
                        groups.entry((f.storey.as_ref(), &f.entity_type)).or_insert_with(Vec::new).push(f);
                    }
                    let grouped = groups.len() > 1;
                    let failing: usize = groups.values().map(Vec::len).sum();
                    // what the list under it is, so a row needs no explaining
                    if failing > 0 {
                        let what = format!("{failing} {}", l.text("elementen voldoen niet", "elements do not pass"));
                        findings = findings.push(w::mono_label(look, &if grouped { format!("{what} · {}", l.text("per klasse en bouwlaag", "by class and storey")) } else { what }));
                    }
                    let mut tree = column![].spacing(2);
                    for ((storey, class), rows) in groups {
                        let group = (storey.cloned(), class.clone());
                        let storey = storey.map_or(l.text("Zonder bouwlaag", "No storey"), String::as_str);
                        if grouped {
                            // a group: chevron, the class, its storey quiet, the count at the right
                            let selected = state.finding_group.as_ref() == Some(&group);
                            let name = format!("{class} · {storey} ({})", rows.len());
                            let line = row![
                                text(if selected { "▾" } else { "▸" }).size(20).line_height(1.0).color(if selected { lc.accent_text } else { lc.text }).width(18),
                                text(class.clone()).size(look.text.body).font(SEMIBOLD).color(if selected { lc.accent_text } else { lc.text }),
                                text(storey).size(look.text.label).color(lc.text_secondary).width(Length::Fill),
                                pill(look, &rows.len().to_string(), None),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center);
                            tree = tree.push(named(button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| w::row_style(look, false, st))
                                .on_press(go(Event::FindingGroup((!selected).then_some(group)))), Node::new(Role::Row, name).expanded(selected)));
                            if !selected { continue; }
                        }
                        // the group's elements: the name, the reason under it; the class only when no group says it
                        let mut items = column![].spacing(4);
                        // a reason they all share is said once over them, not under each
                        let shared = rows.first().map(|f| f.explanation(l == Language::Dutch)).filter(|r| rows.len() > 1 && !r.is_empty() && rows.iter().all(|f| &f.explanation(l == Language::Dutch) == r));
                        if let Some(reason) = &shared {
                            items = items.push(small(reason.clone()));
                        }
                        let pages = rows.len().div_ceil(PAGE);
                        let page = state.finding_page.min(pages - 1);
                        for f in rows.iter().skip(page * PAGE).take(PAGE) {
                            let name = f.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("#{}", f.express_id));
                            let reason = f.explanation(l == Language::Dutch);
                            let mut top = row![text(name.clone()).size(look.text.body).font(SEMIBOLD).color(lc.text).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
                            if !grouped {
                                top = top.push(small(format!("{class} · {storey}")));
                            }
                            // each in a box of its own, so where one ends shows without the pointer
                            let under = shared.is_none().then(|| small(reason.clone()));
                            items = items.push(named(button(column![top].push(under).spacing(2)).width(Length::Fill).padding([5, 8]).style(move |_, st| {
                                let mut style = w::row_style(look, false, st);
                                let hovered = matches!(st, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
                                if !hovered {
                                    style.background = Some(iced::Background::Color(lc.panel));
                                }
                                style.border = iced::Border { color: if hovered { lc.accent } else { lc.border }, width: 1.0, radius: 5.0.into() };
                                style
                            }).on_press(go(Event::Finding(c, f.express_id))),
                                Node::new(Role::Row, format!("{}: {name}", l.text("Element", "Element"))).value(reason)));
                        }
                        // paging only when there is more than a page
                        if pages > 1 {
                            let n = rows.len();
                            items = items.push(row![
                                w::button(look, l.text("‹ Vorige", "‹ Previous"), K::Quiet, D::Compact, None, page.checked_sub(1).map(|i| go(Event::FindingPage(i)))),
                                small(format!("{}–{} {} {n}", page * PAGE + 1, ((page + 1) * PAGE).min(n), l.text("van", "of"))),
                                w::button(look, l.text("Volgende ›", "Next ›"), K::Quiet, D::Compact, None, (page + 1 < pages).then(|| go(Event::FindingPage(page + 1)))),
                            ].spacing(4).align_y(Alignment::Center));
                        }
                        // under a group, indented past its chevron
                        tree = tree.push(container(items).padding(iced::Padding { left: if grouped { 24.0 } else { 0.0 }, bottom: if grouped { 6.0 } else { 0.0 }, ..iced::Padding::ZERO }));
                    }
                    if failing > 0 {
                        findings = findings.push(tree);
                    }
                    // the rule and what it found, in one card
                    list = list.push(card(column![rule, w::divider(look), container(findings).padding(iced::Padding { top: 0.0, bottom: 4.0, left: 6.0, right: 6.0 })].spacing(GAP).into(), true));
                }
            }
            if !any {
                list = list.push(w::secondary(look, if filter.is_some() {
                    l.text("Geen bevindingen in deze klasse.", "No findings in this class.")
                } else if report.specifications.is_empty() { l.text("Geen controles uitgevoerd.", "No checks performed.") } else { l.text("Alle uitgevoerde controles voldoen.", "All completed checks passed.") }));
            }
        }
        // the head stays, the cards scroll under it, and nothing of the panel above
        let cards = scrollable(container(list).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(Length::Fill);
        column![head, cards].spacing(GAP).width(Length::Fill).height(Length::Fill).into()
    }

    /// Two versions of a model compared: which, and what was added, removed and changed.
    fn collab_compare<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let mut list = column![w::secondary(
            look,
            l.text(
                "Open de oude en de nieuwe versie van een model samen (Toevoegen) en vergelijk ze: elementen worden herkend aan hun GlobalId.",
                "Open the old and the new version of a model together (Add) and compare them: elements are known by their GlobalId.",
            )
        )]
        .spacing(6);
        let (old, new) = state.compare_pair;
        list = list.push(
            column![
                column![w::mono_label(look, l.text("Oud", "Old")), w::select_named(look, l.text("Oud", "Old"), &state.model_names, state.model_names.get(old).cloned(), |c: Choice| go(Event::CompareOld(c)), D::Compact)].spacing(2).width(Length::FillPortion(1)),
                column![w::mono_label(look, l.text("Nieuw", "New")), w::select_named(look, l.text("Nieuw", "New"), &state.model_names, state.model_names.get(new).cloned(), |c: Choice| go(Event::CompareNew(c)), D::Compact)].spacing(2).width(Length::FillPortion(1)),
            ]
            .spacing(8),
        );
        list = list.push(w::button(look, l.text("Vergelijken", "Compare"), K::Primary, D::Compact, None, (state.model_names.len() >= 2 && old != new).then(|| go(Event::Compare))));
        let Some(c) = &state.comparison else { return list.into() };
        list = list.push(w::divider(look)).push(w::secondary(look, format!("{} ({}) → {} ({} {})", c.old, c.counts.0, c.new, c.counts.1, l.text("elementen", "elements"))));
        let mut summary = row![].spacing(4);
        summary = summary.push(pill(look, &format!("{} {}", c.added.len(), l.text("toegevoegd", "added")), Some(Tone::Success)));
        summary = summary.push(pill(look, &format!("{} {}", c.removed.len(), l.text("verwijderd", "removed")), Some(Tone::Error)));
        summary = summary.push(pill(look, &format!("{} {}", c.changed.len(), l.text("gewijzigd", "changed")), Some(Tone::Warning)));
        list = list.push(summary.wrap());
        let group = |list: iced::widget::Column<'a, Message>, title: String, rows: Vec<(String, String)>, kind: u8| -> iced::widget::Column<'a, Message> {
            if rows.is_empty() {
                return list;
            }
            let mut list = list.push(w::heading(look, title, 13.0));
            for (k, (name, why)) in rows.iter().enumerate().take(SHOWN) {
                let mut line = column![w::body(look, name.clone())].spacing(1);
                if !why.is_empty() {
                    line = line.push(w::secondary(look, why.clone()));
                }
                list = list.push(named(button(line).width(Length::Fill).padding([3, 6]).style(move |_, s| w::button_style(look, K::Quiet, s)).on_press(go(Event::ComparePick(kind, k))), Node::new(Role::Row, format!("{}: {name}", l.text("Element", "Element")))));
            }
            if rows.len() > SHOWN {
                list = list.push(w::secondary(look, format!("+ {}", rows.len() - SHOWN)));
            }
            list
        };
        list = group(list, format!("{} · {}", l.text("Gewijzigd", "Changed"), c.changed.len()), c.changed.iter().map(|x| (x.1.clone(), x.2.clone())).collect(), 2);
        list = group(list, format!("{} · {}", l.text("Toegevoegd", "Added"), c.added.len()), c.added.iter().map(|x| (x.1.clone(), String::new())).collect(), 0);
        list = group(list, format!("{} · {}", l.text("Verwijderd", "Removed"), c.removed.len()), c.removed.iter().map(|x| (x.1.clone(), String::new())).collect(), 1);
        list.into()
    }

    /// The Collaborator's panel: the project's models, and on its bar the issues or the work
    /// packages, which were tabs of the Validator's panel and keep its state.
    fn collaborator_body(&self, look: Look, l: Language) -> Element<'_, Message> {
        let state = &self.collab;
        let count = |n: usize| if n == 0 { String::new() } else { format!(" {n}") };
        // the one state of the three products: on any other tab, the issues
        let tab = if state.tab == Tab::Packages { Tab::Packages } else { Tab::Issues };
        let tabs: Vec<(Tab, String)> = vec![
            (Tab::Issues, format!("{}{}", l.text("Issues", "Issues"), count(state.open_issues()))),
            (Tab::Packages, l.text("Werkpakketten", "Work packages").to_string()),
        ];
        let tabs = w::choice_bar(look, w::ChoiceWeight::Main, &tabs, &[], 2, tab, |t| go(Event::Tab(t)));
        // an issue, a comment or a package is someone's: who works here
        let you = row![w::secondary(look, l.text("Jij", "You")), container(w::text_field(look, l.text("Naam of e-mail", "Name or e-mail"), &state.author, Some(|t| go(Event::User(t))), D::Compact, None)).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
        let body = self.collab_status(look, l, column![].push(self.collab_model_list(look, l)).push(tabs).push(w::divider(look)).push(you).spacing(GAP));
        let content = if tab == Tab::Packages { self.package_panel(look, l, &state.sides) } else { self.collab_issues(look, l) };
        body.push(scrollable(container(content).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(Length::Fill)).height(Length::Fill).into()
    }

    /// Take-off's panel: the project's models and the take-offs, which were a tab of the
    /// Validator's panel and keep its state.
    fn takeoff_body(&self, look: Look, l: Language) -> Element<'_, Message> {
        let body = self.collab_status(look, l, column![].push(self.collab_model_list(look, l)).spacing(GAP));
        let content = self.inform_takeoffs(look, l, &self.collab.sides);
        body.push(scrollable(container(content).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(Length::Fill)).height(Length::Fill).into()
    }

    /// The project's models, for the Collaborator and Take-off, with a line under them: shown or
    /// not, the one picked for the right pane, moved or turned. None when there is but one.
    fn collab_model_list(&self, look: Look, l: Language) -> Option<Element<'_, Message>> {
        if self.models.len() < 2 {
            return None;
        }
        let mut rows = column![].spacing(2);
        for (i, entry) in self.models.iter().enumerate() {
            let name = entry.model.path.file_name().and_then(|n| n.to_str()).unwrap_or("3D").to_string();
            let picked = self.picked_model == Some(i);
            let pick = named(
                button(text(name.clone()).size(12)).padding([1, 4]).width(Length::Fill).style(move |_, s| w::chip_style(look, picked, s)).on_press(Message::PickModel(i)),
                Node::new(Role::Button, format!("{} {name}", l.text("Kies model", "Pick model"))).selected(picked),
            );
            let placed = match (entry.placed.moved != glam::DVec3::ZERO, entry.placed.turned != 0.0) {
                (false, false) => String::new(),
                (true, false) => l.text("verplaatst", "moved").to_string(),
                (false, true) => format!("{} {:.1}°", l.text("gedraaid", "turned"), entry.placed.turned),
                (true, true) => format!("{} · {:.1}°", l.text("verplaatst", "moved"), entry.placed.turned),
            };
            let line = row![
                named(w::checkbox(look, "", entry.visible, Some(move |on| Message::ModelVisible(i, on))), Node::new(Role::CheckBox, format!("{} {name}", l.text("Toon", "Show"))).selected(entry.visible)),
                pick,
                w::secondary(look, placed),
                w::secondary(look, entry.model.format.clone()),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            rows = rows.push(line);
        }
        // many models: their list scrolls in a few rows, so what is under it stays in view
        let rows: Element<'_, Message> = if self.models.len() > 6 { scrollable(container(rows).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(128).into() } else { rows.into() };
        Some(column![rows, w::divider(look)].spacing(GAP).into())
    }

    /// `body` with the panel's notice and what is running under it, as the Validator's panel
    /// has them.
    fn collab_status<'a>(&'a self, look: Look, l: Language, mut body: iced::widget::Column<'a, Message>) -> iced::widget::Column<'a, Message> {
        let state = &self.collab;
        if let Some((tone, message)) = &state.notice {
            let (edge, fill) = (tone.color(look), tone.tint(look));
            let close = named(button(text("×").size(14)).padding([0, 6]).style(move |_, s| w::button_style(look, K::Quiet, s)).on_press(go(Event::Dismiss)), Node::new(Role::Button, l.text("Melding sluiten", "Close the notice")));
            body = body.push(
                container(row![w::body(look, message.clone()).width(Length::Fill), close].spacing(6).align_y(Alignment::Start))
                    .padding([6, 8])
                    .width(Length::Fill)
                    .style(move |_| container::Style { background: Some(iced::Background::Color(fill)), border: iced::Border { color: edge, width: 1.0, radius: 4.0.into() }, ..Default::default() }),
            );
        }
        // shapes with less detail than in their file: what is checked on them is about right
        for said in self.models.iter().filter_map(|entry| suite_app::app::project::coverage_text(&entry.model, l)) {
            let said = format!("{said}. {}", l.text("Controles op hun vorm zijn een benadering.", "Checks on their shape are approximate."));
            body = body.push(named(w::body(look, said.clone()).color(Tone::Warning.color(look)), Node::new(Role::Label, said)));
        }
        if state.running {
            body = body.push(
                row![w::secondary(look, if state.checking { l.text("Modelcontrole loopt…", "Checking models…") } else { l.text("Bezig…", "Working…") }).width(Length::Fill), w::button(look, l.text("Stoppen", "Stop"), K::Danger, D::Compact, None, Some(go(Event::Cancel)))].align_y(Alignment::Center),
            );
        }
        body
    }
}

/// A kind of clash rule as the pick list shows it.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct KindChoice {
    pub(super) kind: ClashKind,
    pub(super) label: &'static str,
}

impl std::fmt::Display for KindChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

/// What a clash test can look for. (The other kinds are checks: see [`is_clash`].)
pub(super) const KIND_CHOICES_NL: [KindChoice; 4] = [
    KindChoice { kind: ClashKind::Hard, label: "Harde clash" },
    KindChoice { kind: ClashKind::Clearance, label: "Vrije ruimte" },
    KindChoice { kind: ClashKind::Above, label: "Boven elkaar" },
    KindChoice { kind: ClashKind::Free, label: "Werkruimte" },
];

pub(super) const KIND_CHOICES_EN: [KindChoice; 4] = [
    KindChoice { kind: ClashKind::Hard, label: "Hard clash" },
    KindChoice { kind: ClashKind::Clearance, label: "Clearance" },
    KindChoice { kind: ClashKind::Above, label: "Above each other" },
    KindChoice { kind: ClashKind::Free, label: "Room to work" },
];

/// The name of a built-in rule in the language of the window: Dutch by the rule's code, the name
/// as the rule gives it (English) otherwise and for rules of a file the user brought.
fn spec_name<'a>(code: Option<&str>, name: &'a str, l: Language) -> std::borrow::Cow<'a, str> {
    let dutch = match code.unwrap_or("") {
        "PJS101" => "Project aanwezig",
        "SPS001" => "Basis van de ruimtelijke structuur voor gebouwen",
        "SPS002" => "Juiste ruimtelijke indeling",
        "SPS007" => "Ruimtelijke insluiting",
        "OBV-UNIT01" => "Lengte-eenheid van het project",
        "OBV-UNIT02" => "Eenheden van oppervlakte, volume en hoek van het project",
        "OBV-MATERIAL" => "Elementen met materiaal",
        "OBV-TYPE" => "Elementen met type",
        "OBV-PROXY" => "Proxy-elementen",
        "OJT001" => "Voorgedefinieerd type van het object",
        "IfcRoot.UR1" => "Unieke GlobalId",
        "GRP001" => "Groepen zonder kringverwijzing",
        "GEO-LOOSE" => "Elementen die geen ander element raken",
        "GEO-STRAY" => "Elementen ver van het model",
        "ILS-FILE" => "Bestandsnaam",
        "ILS-MATERIAL" => "Materiaal",
        "ILS-NLSFB" => "NL-SfB-classificatie",
        "RMT-COMPARTMENT" => "Verdieping van een brandcompartiment",
        "RMT-DOOR" => "Breedte en hoogte van deuren",
        "RMT-DOORSPACE" => "Vrije ruimte bij deuren",
        "RMT-ESCAPE" => "Loopafstand naar een uitgang",
        "RMT-FIREDOOR" => "Deuren in brandwerende wanden",
        "RMT-FIREOPENING" => "Openingen in brandwerende wanden en vloeren",
        "RMT-HEIGHT" => "Hoogte van ruimten",
        "RMT-NUMBER" => "Nummers van ruimten",
        "RMT-RAMP" => "Helling van hellingbanen",
        "RMT-ROOMS" => "Ruimten op elke verdieping",
        "RMT-THRESHOLD" => "Drempels van deuren",
        "RMT-TURN" => "Draaicirkel in ruimten",
        _ => return std::borrow::Cow::Borrowed(name),
    };
    std::borrow::Cow::Borrowed(if l == Language::Dutch { dutch } else { name })
}

#[cfg(test)]
mod name_tests {
    use super::*;

    #[test]
    fn a_built_in_rule_has_a_dutch_name_by_its_code_and_a_rule_of_a_file_keeps_its_own() {
        let name = spec_name(Some("OBV-MATERIAL"), "Elements with material", Language::Dutch);
        assert_eq!(name, "Elementen met materiaal");
        assert_eq!(spec_name(Some("OBV-MATERIAL"), "Elements with material", Language::English), "Elements with material");
        assert_eq!(spec_name(Some("MIJN-1"), "Mijn eigen regel", Language::Dutch), "Mijn eigen regel");
        assert_eq!(spec_name(None, "Walls have a fire rating", Language::Dutch), "Walls have a fire rating");
    }
}

/// The search of the picker of an own rule open, focused as it opens.
pub(crate) const INFO_SEARCH: &str = "validator-info-search";
