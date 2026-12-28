//! The Clashes of the Validator's panel, laid out as its Checks: which models and which clash
//! tests, the buttons that look for them, and what was found under them, scrolling by itself.
//! The tests themselves are set in a pop-up.

use super::view::{advanced_link, pick, pill, raised, sized_button, KindChoice, GAP, KIND_CHOICES_EN, KIND_CHOICES_NL};
use super::*;
use crate::ext::validator::*;
use iced::advanced::widget::operation::{scrollable::scroll_to, Operation, Outcome, Scrollable};
use iced::widget::scrollable::AbsoluteOffset;
use iced::widget::{column, Id};
use iced::{Rectangle, Vector};

/// The list of clashes, and in it the clash (or the group) picked.
const LIST: &str = "clash-list";
const PICKED: &str = "clash-picked";

/// A name in a list, heavier than what is said under it.
const SEMIBOLD: iced::Font = iced::Font { weight: iced::font::Weight::Semibold, ..openaec_ui::fonts::BODY };

/// Names of elements have words longer than the panel is wide.
const ANYWHERE: iced::widget::text::Wrapping = iced::widget::text::Wrapping::WordOrGlyph;

/// How wide the names of the fields of a clash test are, so the fields stand in one column.
const NAMES: f32 = 120.0;

/// A tick whose name (made here) ticks it as well.
fn tick<'a>(look: Look, name: String, on: bool, event: Event) -> iced::widget::Row<'a, Message> {
    let press = go(event.clone());
    row![
        named(w::checkbox(look, "", on, Some(move |_| go(event.clone()))), Node::new(Role::CheckBox, name.clone()).checked(on)),
        button(w::body(look, name)).width(Length::Fill).padding(0).style(|_, _| iced::widget::button::Style { background: None, ..Default::default() }).on_press(press),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill)
}

/// What was said of the clashes `rows`, the first first: each comment once, with on how many of
/// them it is.
fn said_of<'r>(rows: &[&'r ClashRow]) -> Vec<(&'r crate::collab::rules::ClashComment, usize)> {
    let mut said: Vec<(&crate::collab::rules::ClashComment, usize)> = Vec::new();
    for comment in rows.iter().flat_map(|r| &r.comments) {
        match said.iter_mut().find(|(c, _)| c.id == comment.id) {
            Some((_, n)) => *n += 1,
            None => said.push((comment, 1)),
        }
    }
    said.sort_by(|x, y| x.0.date.cmp(&y.0.date));
    said
}

/// Scrolls the list of clashes to the one picked, when it is not in view.
pub(super) fn show_picked() -> Task<Message> {
    #[derive(Default)]
    struct ShowPicked {
        list: Option<(Rectangle, Rectangle, f32)>,
        picked: Option<Rectangle>,
    }
    impl Operation<Message> for ShowPicked {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Message>)) {
            operate(self);
        }
        fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
            if id == Some(&Id::new(PICKED)) {
                self.picked = Some(bounds);
            }
        }
        fn scrollable(&mut self, id: Option<&Id>, bounds: Rectangle, content: Rectangle, translation: Vector, _state: &mut dyn Scrollable) {
            if id == Some(&Id::new(LIST)) {
                self.list = Some((bounds, content, translation.y));
            }
        }
        fn finish(&self) -> Outcome<Message> {
            let (Some((view, content, at)), Some(picked)) = (self.list, self.picked) else { return Outcome::None };
            let (top, bottom) = (picked.y - content.y, picked.y - content.y + picked.height);
            let y = if top < at || picked.height > view.height {
                top - GAP
            } else if bottom > at + view.height {
                bottom - view.height + GAP
            } else {
                return Outcome::None;
            };
            Outcome::Chain(Box::new(scroll_to(Id::new(LIST), AbsoluteOffset { x: None, y: Some(y.max(0.0)) })))
        }
    }
    iced::advanced::widget::operate(ShowPicked::default())
}

/// How a clash is said: how far, or that it lies inside, or that it is one element twice.
fn says(clash: &ClashRow, l: Language) -> (String, Tone) {
    let mm = (clash.distance * 1000.0).round();
    let measured = |m| format!("{} {}", crate::collab::measure::measure_name(m, l == Language::Dutch), crate::collab::measure::value_text(m, clash.distance));
    let (what, tone) = match clash.kind {
        _ if clash.copy => (l.text("dubbel element", "double element").to_string(), Tone::Error),
        Kind::Crossing => match clash.reach {
            Reach::Graze => (format!("{} · {mm} mm", l.text("schampt", "grazes")), Tone::Warning),
            Reach::Through => (format!("{} · {mm} mm", l.text("erdoorheen", "through")), Tone::Error),
            _ => (format!("{mm} mm"), Tone::Error),
        },
        Kind::Inside => (l.text("ligt erin", "lies inside").to_string(), Tone::Error),
        Kind::Near => (format!("{mm} mm {}", l.text("ertussen", "apart")), Tone::Warning),
        Kind::Above => (format!("{mm} mm {}", l.text("erboven", "above")), Tone::Warning),
        Kind::Blocked => (format!("{mm} mm {}", l.text("vrij", "free")), Tone::Error),
        Kind::Measured(m) | Kind::Counted(m) => (measured(m), Tone::Error),
        Kind::Hidden => (format!("{:.0}% {}", clash.distance * 100.0, l.text("niet te zien", "out of sight")), Tone::Error),
        Kind::Unframed => (format!("{}: {}", l.text("geen", "no"), crate::collab::frame::words(clash.distance as u8, l == Language::Dutch)), Tone::Error),
    };
    let what = if clash.fresh { format!("{} · {what}", l.text("nieuw", "new")) } else { what };
    // a test that weighs more or less than most says so
    let what = match clash.severity {
        crate::collab::rules::Severity::Moderate => what,
        severity => format!("{} · {what}", crate::classify::severity_word(severity, l)),
    };
    match clash.decision {
        Decision::Accepted => (l.text("akkoord", "accepted").to_string(), Tone::Success),
        Decision::Rejected => (format!("{what} · {}", l.text("afgewezen", "rejected")), tone),
        Decision::Open => (what, tone),
    }
}

/// A clash in a word or a number, for the right end of its row.
fn short(clash: &ClashRow, l: Language) -> String {
    let what = match clash.decision {
        Decision::Accepted => l.text("akkoord", "accepted").to_string(),
        Decision::Rejected => l.text("afgewezen", "rejected").to_string(),
        Decision::Open if clash.copy => l.text("dubbel", "double").to_string(),
        Decision::Open => match clash.kind {
            Kind::Crossing | Kind::Near | Kind::Above | Kind::Blocked => format!("{} mm", (clash.distance * 1000.0).round()),
            Kind::Inside => l.text("erin", "inside").to_string(),
            Kind::Hidden => format!("{:.0}%", clash.distance * 100.0),
            Kind::Measured(m) | Kind::Counted(m) => crate::collab::measure::value_text(m, clash.distance),
            Kind::Unframed => says(clash, l).0,
        },
    };
    if clash.fresh && clash.decision == Decision::Open { format!("{} · {what}", l.text("nieuw", "new")) } else { what }
}

/// An element's name as one reads it, and beside it what it is and its number: of Revit's
/// `Floor:Concrete 280:1823544 (IfcSlab)` it is `Concrete 280`, a floor, 1823544.
fn bare_name(full: &str, l: Language) -> (String, String) {
    let (name, class) = match full.rsplit_once(" (").and_then(|(name, class)| Some((name, class.strip_suffix(')')?))) {
        Some((name, class)) if class.starts_with("Ifc") => (name, class),
        _ => (full, ""),
    };
    let (name, number) = match name.rsplit_once(':') {
        Some((name, number)) if !name.is_empty() && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()) => (name, number),
        _ => (name, ""),
    };
    // the family a wall, floor or roof always is of says nothing
    const SYSTEM: [&str; 14] = ["Floor", "Basic Wall", "Curtain Wall", "Basic Roof", "Basic Ceiling", "Compound Ceiling", "Wall Foundation", "Foundation Slab", "Vloer", "Basiswand", "Basisdak", "Vliesgevel", "Basisplafond", "Samengesteld plafond"];
    let name = match name.split_once(':') {
        Some((family, kind)) if SYSTEM.contains(&family.trim()) && !kind.trim().is_empty() => kind.trim(),
        _ => name.trim(),
    };
    let what = crate::clash_words::class_word(class, l).unwrap_or(class.trim_start_matches("Ifc"));
    (name.to_string(), [what, number].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
}

/// A dot in a colour.
fn dot<'a>(color: iced::Color, size: f32) -> Element<'a, Message> {
    container(Space::new().width(size).height(size))
        .style(move |_| container::Style { background: Some(color.into()), border: iced::Border { radius: (size / 2.0).into(), ..iced::Border::default() }, ..container::Style::default() })
        .into()
}

/// The colour of words that say how bad it is; warnings in the orange of the pills.
fn tone_ink(tone: Tone, look: Look) -> iced::Color {
    if tone == Tone::Warning { iced::Color::from_rgb8(0xF9, 0x73, 0x16) } else { tone.color(look) }
}

/// Of a test's clashes: how many there are, how many are not accepted, and how bad those are.
#[derive(Default, Clone, Copy)]
struct Tally {
    total: usize,
    left: usize,
    bad: bool,
}

#[easy_ext::ext(ClashViewExt)]
pub impl App {
    /// Whether there is something to show under the buttons: a run that is done.
    fn clashes_shown(&self) -> bool {
        let state = &self.collab;
        !state.clashing && (state.clash_ran.is_some() || !state.clashes.is_empty())
    }

    /// Whether the clashes take the whole panel.
    fn clashes_full(&self) -> bool {
        self.collab.results_full && self.clashes_shown()
    }

    fn collab_clashes<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        if self.clashes_full() {
            // (a notice over them, or it would not be seen)
            return column![].push(self.collab_notice(look, l)).push(self.clash_results(look, l)).spacing(GAP).height(Length::Fill).into();
        }
        // while a run goes, the button that started it is its Stop, red and as wide as it was
        let (find_words, pick_words, stop_words) = (l.text("Clashes zoeken", "Find clashes"), l.text("Selectie", "Selection"), l.text("Stoppen", "Stop"));
        let idle = !state.running && self.model.is_some();
        let find = if state.clashing {
            sized_button(look, stop_words, &[find_words], K::Danger, Some(go(Event::Cancel)))
        } else {
            sized_button(look, find_words, &[find_words], K::Primary, idle.then(|| go(Event::Clash)))
        };
        let selected = self.sel.items().iter().any(|i| matches!(i, Pickable::Element(_)));
        let mut buttons = row![find].spacing(6).align_y(Alignment::Center);
        // (the panel is narrow: what it does takes the place of the button that is out of use)
        buttons = if state.clashing {
            buttons.push(w::secondary(look, l.text("Clashes worden gezocht…", "Looking for clashes…")))
        } else {
            let pick = sized_button(look, pick_words, &[pick_words], K::Secondary, (idle && selected).then(|| go(Event::ClashSelection)));
            buttons.push(w::with_tooltip(look, pick, l.text("Zoek clashes van wat je geselecteerd hebt met al het andere", "Look for clashes of what you selected with everything else"), None))
        };
        buttons = buttons.push(Space::new().width(Length::Fill)).push(advanced_link(look, l, Event::ShowClashAdvanced(true)));
        let list = column![].spacing(GAP).push(self.model_ticks(look, l, !state.clashing, |k| self.clashes_model(k), Event::ClashModel)).push(self.clash_picker(look, l)).push(buttons);
        if self.model.is_none() {
            return list
                .push(w::secondary(look, l.text("Open een model om clashes te zoeken.", "Open a model to look for clashes.")))
                .push(w::button(look, l.text("Model openen", "Open model"), K::Primary, D::Compact, None, Some(Message::OpenDialog)))
                .into();
        }
        if !self.clashes_shown() {
            return list.into();
        }
        list.push(w::divider(look)).push(self.clash_results(look, l)).height(Length::Fill).into()
    }

    /// The clash tests to run, each by what it looks for, with a tick: a test, or a few that go
    /// together, ticked one by one. A ticked one can be changed.
    fn clash_picker<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let ticked = state.clash_set_places();
        let mut sets = column![].spacing(GAP);
        for (k, set) in state.rule_sets.iter().enumerate().filter(|(_, set)| asks_clashes(set)) {
            let on = ticked.contains(&k);
            let mut under = column![w::secondary(look, state.clash_set_says(k))].spacing(4);
            // (by their place in the rule set, which may hold tests that are checks)
            let own = set.clashes.iter().enumerate().filter(|(_, r)| is_clash(r)).map(|(n, r)| (n, r.name.clone(), r.on));
            let tests: Vec<(usize, String, bool)> = own.chain(set.class_matrix.iter().enumerate().map(|(n, p)| (set.clashes.len() + n, p.name(), p.on))).collect();
            if on && (tests.len() > 1 || !set.matrix.is_empty() || tests.iter().any(|t| !t.2)) {
                for (n, name, on) in tests {
                    under = under.push(tick(look, name, on, Event::ClashTestOn(k, n, !on)));
                }
                if !set.matrix.is_empty() {
                    let pairs = set.matrix.iter().map(|[a, b]| if a == b { a.clone() } else { format!("{a} × {b}") }).collect::<Vec<_>>().join(", ");
                    under = under.push(w::secondary(look, format!("{}: {pairs}", l.text("Per discipline", "By discipline"))));
                }
            }
            let edit = on.then(|| w::button(look, l.text("Aanpassen", "Edit"), K::Quiet, D::Compact, None, (!state.running).then(|| go(Event::EditClashSet(k)))));
            sets = sets.push(
                column![
                    row![tick(look, state.clash_set_name(k), on, Event::ClashSet(k, !on))].push(edit).spacing(6).align_y(Alignment::Center),
                    container(under).padding(iced::Padding { left: 26.0, ..iced::Padding::ZERO }),
                ]
                .spacing(2),
            );
        }
        let names = ticked.iter().map(|&k| state.clash_set_name(k)).collect::<Vec<_>>().join(", ");
        self.set_picker(look, l.text("Clashtests", "Clash tests"), l.text("Kies clashtests", "Choose clash tests"), names, state.clash_sets_open, Event::ClashSetsOpen, sets)
    }

    /// The advanced settings of the clash tests, in a pop-up, as those of the checks: one's own
    /// tests, or (opened with Edit) the tests of the one that is changed. Each test is a line
    /// that opens into what it asks; under them the disciplines against each other.
    fn clash_advanced<'a>(&'a self, look: Look, l: Language, close_icon: &'static str) -> Element<'a, Message> {
        let state = &self.collab;
        let own = Some(state.clash_edit) == state.custom_set;
        let mut list = column![].spacing(GAP);
        list = list.push(if own {
            column![w::secondary(look, l.text(
                "Maak hier je eigen clashtests. Ze staan daarna samen als Aangepast in de lijst Clashtests.",
                "Make your own clash tests here. They are then in the Clash tests list, together as Custom.",
            ))]
        } else {
            column![w::heading(look, state.clash_set_name(state.clash_edit), 14.0), w::secondary(look, l.text("Je past deze clashtest zelf aan.", "You are changing this clash test itself."))].spacing(2)
        });
        list = list.push(self.collab_notice(look, l));
        let Some(rules) = state.rules() else { return list.into() };
        let any = rules.clashes.iter().any(is_clash);
        list = list.push(
            row![
                w::mono_label(look, l.text("Tests", "Tests")).width(Length::Fill),
                w::button(look, l.text("Tests verwijderen", "Remove tests"), K::Danger, D::Compact, None, any.then(|| go(Event::RemoveAllClashRules))),
                w::button(look, l.text("Nieuwe test", "New test"), K::Secondary, D::Compact, None, Some(go(Event::AddClashRule))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        if !any {
            list = list.push(w::secondary(look, l.text(
                "Nog geen tests. In een test zeg je welke elementen je vergelijkt, en wanneer het een clash is.",
                "No tests yet. In a test you say which elements to compare, and when it is a clash.",
            )));
        }
        for (k, rule) in rules.clashes.iter().enumerate().filter(|(_, r)| is_clash(r)) {
            list = list.push(self.clash_test(look, l, k, rule));
        }
        // how many clashes each test keeps
        let bad = !state.clash_limit.1.trim().parse::<usize>().is_ok_and(|n| CLASH_LIMITS.contains(&n));
        list = list.push(
            row![
                w::secondary(look, l.text("Bewaar per test hooguit", "Keep of a test at most")),
                container(w::text_field(look, l.text("aantal", "number"), &state.clash_limit.1, Some(|t| go(Event::ClashLimit(t))), D::Compact, bad.then_some(l.text("1 tot 200000", "1 to 200000")))).width(84),
                w::secondary(look, l.text("clashes", "clashes")),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        // the disciplines against each other: many tests at once
        let open = state.clash_matrix_open;
        let count = (!rules.matrix.is_empty()).then(|| pill(look, rules.matrix.len(), None));
        list = list.push(w::divider(look)).push(self.clash_fold(look, l.text("Tussen disciplines", "Between disciplines"), open, count, Event::ClashMatrixOpen(!open)));
        if open {
            list = list.push(container(self.clash_disciplines(look, l, close_icon)).padding([4, 8]));
        }
        let body = scrollable(container(list).padding(iced::Padding { right: 12.0, ..iced::Padding::ZERO })).height(Length::Shrink);
        let again = rules.auto_rerun || state.clash_set_places().iter().any(|&k| state.rule_sets[k].auto_rerun);
        let again = w::checkbox(look, l.text("Opnieuw zoeken als een model verandert", "Find again when a model changes"), again, Some(|on| go(Event::AutoRerun(on))));
        // Done keeps it, the cross throws what was changed away
        let done = go(Event::ShowClashAdvanced(false));
        let title = if own { l.text("Eigen clashtests", "Your own clash tests") } else { l.text("Clashtest aanpassen", "Edit clash test") };
        w::dialog(look, title, close_icon, Some(go(Event::DropClashAdvanced)), container(body).max_height(560).into(), Some(again), vec![w::button(look, l.text("Klaar", "Done"), K::Primary, D::Regular, None, Some(done))], true)
    }

    /// Clash test `k` of the rule set being changed: its name and what it looks for in a line;
    /// open, a field for each thing it asks, the ones most tests need first.
    fn clash_test<'a>(&'a self, look: Look, l: Language, k: usize, rule: &'a ClashRule) -> Element<'a, Message> {
        let state = &self.collab;
        let c = look.color;
        let open = state.clash_rule_open == Some(k);
        let card = move |content: Element<'a, Message>| -> Element<'a, Message> {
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
        let line = row![
            text(if open { "▾" } else { "▸" }).size(20).line_height(1.0).color(c.text).width(18),
            column![text(rule.name.as_str()).size(look.text.body).font(SEMIBOLD).color(c.text), w::secondary(look, test_says(rule, l))].spacing(2).width(Length::Fill),
        ]
        .spacing(6);
        let head = row![
            container(named(w::checkbox(look, "", rule.on, Some(move |on| go(Event::ClashOn(k, on)))), Node::new(Role::CheckBox, rule.name.clone()).checked(rule.on))).padding(iced::Padding { left: 6.0, ..iced::Padding::ZERO }),
            named(
                button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| w::row_style(look, false, st)).on_press(go(Event::ClashRuleOpen((!open).then_some(k)))),
                Node::new(Role::Row, format!("{}: {}", l.text("Test", "Test"), rule.name)).expanded(open),
            ),
        ]
        .align_y(Alignment::Center);
        if !open {
            return card(head.into());
        }
        let field = |name: &'static str, value: Element<'a, Message>| row![w::secondary(look, name).width(NAMES), container(value).width(Length::Fill)].spacing(8).align_y(Alignment::Center);
        let help = |words: &'static str| container(w::secondary(look, words)).padding(iced::Padding { left: NAMES + 8.0, ..iced::Padding::ZERO });
        // each side to choose; one a file set otherwise shows as it is
        let side = |first: bool| -> Element<'a, Message> {
            let now = if first { &rule.a } else { &rule.b };
            let bare = Selector { found_by: String::new(), ..now.clone() };
            let picked = state.sides.iter().find(|s| s.selector == bare).cloned();
            let known = picked.is_some();
            let list = pick(look, if first { l.text("Eerste groep", "First group") } else { l.text("Tweede groep", "Second group") }, state.sides.clone(), picked, move |s: Side| go(Event::ClashSide(k, first, s)));
            column![list].push((!known).then(|| w::secondary(look, side_words(&bare, l)))).spacing(1).into()
        };
        let kinds: &'static [KindChoice] = if l == Language::Dutch { &KIND_CHOICES_NL } else { &KIND_CHOICES_EN };
        let kind = pick(look, format!("{} {}", rule.name, l.text("Soort regel", "Rule kind")), kinds.to_vec(), kinds.iter().find(|c| c.kind == rule.kind).copied(), move |c: KindChoice| go(Event::ClashKindOf(k, c.kind)));
        let means = match rule.kind {
            ClashKind::Clearance => l.text("Er zit te weinig ruimte tussen de elementen.", "There is too little space between the elements."),
            ClashKind::Above => l.text("Het ene element ligt vlak boven het andere.", "One element lies just above the other."),
            ClashKind::Free => l.text("Er staat iets in de ruimte die je bij een toestel nodig hebt om te werken.", "Something stands in the room needed to work at a device."),
            _ => l.text("De elementen gaan door elkaar heen.", "The elements go through each other."),
        };
        // between what, and when it is a clash
        let (first, second, when, words) = match rule.kind {
            ClashKind::Clearance => (l.text("Tussen", "Between"), l.text("en", "and"), l.text("Nodig", "Needed"), l.text("mm ertussen", "mm in between")),
            ClashKind::Above => (l.text("Wat erboven ligt", "What lies above"), l.text("Wat eronder ligt", "What lies below"), l.text("Binnen", "Within"), l.text("mm erboven", "mm above it")),
            ClashKind::Free => (l.text("Toestellen", "Devices"), l.text("Wat in de weg staat", "What stands in the way"), l.text("Nodig", "Needed"), l.text("mm vrij", "mm free")),
            _ => (l.text("Tussen", "Between"), l.text("en", "and"), l.text("Toegestaan", "Allowed"), l.text("mm in elkaar", "mm into each other")),
        };
        let typed = state.amounts.get(k).map(String::as_str).unwrap_or("");
        let mut out = column![
            field(l.text("Naam", "Name"), w::text_field(look, l.text("Naam van de test", "Name of the test"), &rule.name, Some(move |t| go(Event::ClashName(k, t))), D::Compact, None)),
            field(l.text("Soort", "Type"), kind),
            help(means),
            field(first, side(true)),
            field(second, side(false)),
            field(when, row![container(w::text_field(look, "", typed, Some(move |t| go(Event::ClashAmount(k, t))), D::Compact, None)).width(64), w::secondary(look, words)].spacing(6).align_y(Alignment::Center).into()),
        ]
        .spacing(6);
        out = out.push(
            container(named(
                w::checkbox(look, l.text("Alleen tussen verschillende modellen", "Only between different models"), rule.between_models, Some(move |on| go(Event::ClashBetween(k, on)))),
                Node::new(Role::CheckBox, format!("{} {}", rule.name, l.text("Alleen tussen modellen", "Only between models"))).checked(rule.between_models),
            ))
            .padding(iced::Padding { left: NAMES + 8.0, ..iced::Padding::ZERO }),
        );
        // room to work at a device: before or behind it, or both
        if rule.kind == ClashKind::Free {
            let label = l.text("Vrij aan voor- én achterkant (anders één van beide)", "Free before and behind (else one of the two)");
            out = out.push(
                container(named(w::checkbox(look, label, rule.both_sides, Some(move |on| go(Event::ClashBothSides(k, on)))), Node::new(Role::CheckBox, format!("{} {label}", rule.name)).checked(rule.both_sides)))
                    .padding(iced::Padding { left: NAMES + 8.0, ..iced::Padding::ZERO }),
            );
        }
        // what few tests need lies folded away, with how much of it is filled in
        let used = [!rule.storeys.trim().is_empty(), !rule.property.trim().is_empty(), !rule.except.trim().is_empty(), !rule.a.found_by.trim().is_empty() || !rule.b.found_by.trim().is_empty(), !rule.pair_tolerances.trim().is_empty()].into_iter().filter(|u| *u).count();
        let more = state.clash_rule_more;
        out = out.push(self.clash_fold(look, l.text("Verder beperken", "Narrow it down"), more, (used > 0).then(|| pill(look, used, None)), Event::ClashRuleMore(!more)));
        if more {
            out = out
                .push(field(l.text("Bouwlagen", "Storeys"), w::text_field(look, l.text("alle; bijv. 00*, 01*", "all; e.g. 00*, 01*"), &rule.storeys, Some(move |t| go(Event::ClashStoreys(k, t))), D::Compact, None)))
                .push(field(
                    l.text("Eigenschap", "Property"),
                    row![
                        container(w::text_field(look, l.text("naam, bijv. LoadBearing", "name, e.g. LoadBearing"), &rule.property, Some(move |t| go(Event::ClashProperty(k, t))), D::Compact, None)).width(Length::FillPortion(3)),
                        w::secondary(look, "="),
                        container(w::text_field(look, l.text("waarde of *", "value or *"), &rule.value, Some(move |t| go(Event::ClashValue(k, t))), D::Compact, None)).width(Length::FillPortion(2)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into(),
                ))
                .push(field(l.text("Behalve", "Except"), w::text_field(look, "class:IfcWall* & !name:*buiten*; layer:Temp*", &rule.except, Some(move |t| go(Event::ClashExcept(k, t))), D::Compact, None)))
                .push(help(l.text("Wat je overslaat, op class, name of layer. & is en, ; is of, ! is niet.", "What to skip, by class, name or layer. & is and, ; is or, ! is not.")));
            if rule.kind == ClashKind::Hard || !rule.pair_tolerances.trim().is_empty() {
                out = out
                    .push(field(l.text("Per soort", "By kind"), w::text_field(look, "IfcPipe* x IfcWall* = 25; …", &rule.pair_tolerances, Some(move |t| go(Event::ClashPairs(k, t))), D::Compact, None)))
                    .push(help(l.text("Hoeveel mm twee soorten elementen in elkaar mogen.", "How many mm two kinds of elements may go into each other.")));
            }
            // a side can take only what an earlier test found
            let earlier: Vec<Choice> = std::iter::once(Choice(0, l.text("Alles", "Everything").to_string()))
                .chain(state.rules().into_iter().flat_map(|r| r.clashes.iter().take(k)).enumerate().map(|(n, r)| Choice(n + 1, r.name.clone())))
                .collect();
            for first in [true, false] {
                let now = if first { &rule.a.found_by } else { &rule.b.found_by };
                if earlier.len() < 2 && now.is_empty() {
                    continue;
                }
                let picked = if now.is_empty() { earlier.first() } else { earlier.iter().skip(1).find(|c| &c.1 == now) }.cloned();
                let gone = picked.is_none().then(|| w::secondary(look, now.clone()));
                let label = if first { l.text("Eerste groep uit", "First group from") } else { l.text("Tweede groep uit", "Second group from") };
                let list = pick(look, label, earlier.clone(), picked, move |c: Choice| go(Event::ClashFoundBy(k, first, if c.0 == 0 { String::new() } else { c.1 })));
                out = out.push(field(label, column![list].push(gone).spacing(1).into()));
            }
            if earlier.len() > 1 {
                out = out.push(help(l.text("Neem alleen elementen die een eerdere test al vond.", "Take only elements that an earlier test found.")));
            }
        }
        out = out.push(row![Space::new().width(Length::Fill), w::button(look, l.text("Test verwijderen", "Remove test"), K::Danger, D::Compact, None, Some(go(Event::RemoveClashRule(k))))]);
        card(column![head, w::divider(look), container(out).padding(iced::Padding { top: 0.0, bottom: 4.0, left: 8.0, right: 8.0 })].spacing(GAP).into())
    }

    /// The disciplines, each with its elements; under them a table of which to compare with
    /// which, a tick for each pair once; under that what holds for all of them.
    fn clash_disciplines<'a>(&'a self, look: Look, l: Language, close_icon: &'static str) -> Element<'a, Message> {
        /// How wide the cross at the end of a discipline is.
        const CROSS: f32 = 28.0;
        /// How high a row of the table is: two lines of a long name.
        const ROW: f32 = 36.0;
        let state = &self.collab;
        let c = look.color;
        let Some(rules) = state.rules() else { return column![].into() };
        let all = &rules.disciplines;
        let mut list = column![w::heading(look, l.text("Disciplines", "Disciplines"), 13.0)].spacing(6);
        if !all.is_empty() {
            list = list.push(
                row![
                    w::secondary(look, l.text("Naam", "Name")).width(Length::FillPortion(2)),
                    w::secondary(look, l.text("Elementen", "Elements")).width(Length::FillPortion(3)),
                    Space::new().width(CROSS),
                ]
                .spacing(GAP),
            );
        }
        for (k, d) in all.iter().enumerate() {
            // elements a file set otherwise are in the list as they are
            let mut sides = state.sides.clone();
            let picked = sides.iter().find(|s| s.selector == d.take).cloned().unwrap_or_else(|| {
                sides.insert(0, Side { label: side_words(&d.take, l), selector: d.take.clone() });
                sides[0].clone()
            });
            list = list.push(
                row![
                    container(w::text_field(look, l.text("Naam", "Name"), &d.name, Some(move |t: String| go(Event::DisciplineName(k, t))), D::Compact, None)).width(Length::FillPortion(2)),
                    container(pick(look, format!("{} {}", d.name, l.text("Elementen", "Elements")), sides, Some(picked), move |s: Side| go(Event::DisciplineSide(k, s)))).width(Length::FillPortion(3)),
                    container(w::icon_button(look, close_icon, 14.0, false, &format!("{} {}", d.name, l.text("verwijderen", "remove")), Some(go(Event::RemoveDiscipline(k))))).center_x(CROSS),
                ]
                .spacing(GAP)
                .align_y(Alignment::Center),
            );
        }
        list = list.push(w::button(look, l.text("Discipline toevoegen", "Add discipline"), K::Secondary, D::Compact, None, Some(go(Event::AddDiscipline))));
        let mut out = column![list].spacing(14);
        // one alone has nothing to be compared with
        if all.len() < 2 && rules.matrix.is_empty() {
            return out.push((!all.is_empty()).then(|| w::secondary(look, l.text("Voeg nog een discipline toe om ze te vergelijken.", "Add another discipline to compare them.")))).into();
        }
        // the table: lines of one pixel show between its cells
        let cell = move |inside: Element<'a, Message>, fill: iced::Color| container(inside).center_y(ROW).padding([0, 6]).clip(true).style(move |_| container::Style { background: Some(iced::Background::Color(fill)), ..Default::default() });
        let name = |name: &'a str| Element::from(text(name).size(look.text.label).color(c.text).wrapping(ANYWHERE));
        let mut heads = row![cell(Space::new().into(), c.raised).width(NAMES)].spacing(1);
        for d in all {
            heads = heads.push(cell(name(&d.name), c.raised).center_x(Length::Fill));
        }
        let mut table = column![heads].spacing(1);
        for (i, a) in all.iter().enumerate() {
            let mut line = row![cell(name(&a.name), c.raised).width(NAMES)].spacing(1);
            for (j, b) in all.iter().enumerate() {
                line = line.push(if j < i {
                    // this pair has its tick above
                    cell(Space::new().into(), c.hover).width(Length::Fill)
                } else {
                    let on = rules.in_matrix(&a.name, &b.name);
                    let pair = if i == j { format!("{} {}", a.name, l.text("onderling", "with itself")) } else { format!("{} × {}", a.name, b.name) };
                    cell(named(w::checkbox(look, "", on, Some(move |_| go(Event::MatrixCell(j, i)))), Node::new(Role::CheckBox, pair).checked(on)), c.raised).center_x(Length::Fill)
                });
            }
            table = table.push(line);
        }
        let table = container(table).padding(1).style(move |_| container::Style { background: Some(iced::Background::Color(c.border)), ..Default::default() });
        out = out.push(w::divider(look)).push(column![w::heading(look, l.text("Wat vergelijken", "What to compare"), 13.0), table].spacing(6));
        let setting = |name: &'static str, value: Element<'a, Message>| row![w::secondary(look, name).width(NAMES + 40.0), value].spacing(GAP).align_y(Alignment::Center);
        let between = l.text("Alleen tussen modellen", "Only between models");
        out.push(w::divider(look))
            .push(
                column![
                    w::heading(look, l.text("Instellingen", "Settings"), 13.0),
                    setting(
                        l.text("Toegestane overlap", "Allowed overlap"),
                        row![container(w::text_field(look, "", &state.matrix_amount, Some(|t: String| go(Event::MatrixAmount(t))), D::Compact, None)).width(64), w::secondary(look, "mm")].spacing(6).align_y(Alignment::Center).into(),
                    ),
                    setting(between, named(w::checkbox(look, "", rules.matrix_between_models, Some(|on| go(Event::MatrixBetween(on)))), Node::new(Role::CheckBox, between).checked(rules.matrix_between_models))),
                ]
                .spacing(6),
            )
            .into()
    }

    /// What the clash tests found, as the results of the checks: on top how it came out and what
    /// to make of it, under that a card for each test.
    fn clash_results<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let c = look.color;
        let full = state.results_full;
        let grow_words = if full { l.text("Resultaten verkleinen", "Shrink the results") } else { l.text("Resultaten over het hele paneel", "Results over the whole panel") };
        let grow = w::with_tooltip(look, w::icon_button(look, crate::b2::small(if full { "panel.shrink" } else { "panel.grow" }), 24.0, false, grow_words, Some(go(Event::ResultsFull(!full)))), grow_words, None);
        // how many were decided how, and against the run before
        let count = |d: Decision| state.clashes.iter().filter(|c| c.decision == d).count();
        let accepted = count(Decision::Accepted);
        let mut summary = row![].spacing(4).align_y(Alignment::Center);
        for (n, words, tone) in [(count(Decision::Open), l.text("open", "open"), Tone::Error), (count(Decision::Rejected), l.text("afgewezen", "rejected"), Tone::Warning), (accepted, l.text("akkoord", "accepted"), Tone::Success)] {
            summary = summary.push((n > 0).then(|| pill(look, format!("{n} {words}"), Some(tone))));
        }
        if state.clashes.is_empty() {
            summary = summary.push(pill(look, l.text("geen clashes gevonden", "no clashes found"), Some(Tone::Success)));
        }
        if state.compared {
            let new = state.clashes.iter().filter(|c| c.fresh).count();
            summary = summary
                .push(pill(look, format!("{new} {}", l.text("nieuw", "new")), (new > 0).then_some(Tone::Error)))
                .push(pill(look, format!("{} {}", state.clashes.len() - new, l.text("gebleven", "stayed")), None))
                .push(pill(look, format!("{} {}", state.resolved.len(), l.text("opgelost", "solved")), Some(Tone::Success)));
        }
        let stale = self.clash_stale().then(|| {
            row![
                text(l.text("Je keuze is veranderd. Dit zijn de clashes van de vorige keer.", "Your choice has changed. These are the clashes of the time before.")).size(look.text.label).color(c.text).width(Length::Fill),
                w::button(look, l.text("Opnieuw zoeken", "Find again"), K::Secondary, D::Compact, None, (!state.running).then(|| go(Event::Clash))),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        });
        let mut head = column![row![w::mono_label(look, l.text("Resultaten", "Results")).width(Length::Fill), grow].spacing(6).align_y(Alignment::Center)].push(stale).push(summary.wrap()).push(self.shapes_reduced(l).map(|said| w::note(look, &said))).spacing(6);
        if !state.clashes.is_empty() {
            // what to make of them: issues, and the reports in one list of formats
            let mut items = column![].spacing(2);
            for (words, report) in [("PDF", Report::Pdf), ("Excel", Report::Xlsx), ("CSV", Report::ClashesCsv)] {
                items = items.push(button(text(words).size(look.text.body).color(c.text)).width(Length::Fill).padding([4, 8]).style(move |_, s| w::row_style(look, false, s)).on_press(go(Event::Export(report))));
            }
            let open = state.export_open;
            let (make_words, export_words) = (l.text("Issues maken", "Make issues"), if open { l.text("Exporteren ▴", "Export ▴") } else { l.text("Exporteren ▾", "Export ▾") });
            let sizes = [make_words, l.text("Exporteren ▴", "Export ▴")];
            let export = sized_button(look, export_words, &sizes, K::Secondary, Some(go(Event::ExportOpen(!open))));
            head = head.push(
                row![
                    sized_button(look, make_words, &sizes, K::Secondary, (state.clashes.iter().any(|c| c.decision != Decision::Accepted)).then(|| go(Event::IssuesFromClashes))),
                    super::dropdown::dropdown(export, container(items).padding(4).width(Length::Fill).style(move |_| raised(look)).into(), open, go(Event::ExportOpen(false))),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
            // how they are put together, and through them one by one
            let grouped = state.groupings.iter().find(|c| c.0 == state.grouping).cloned();
            let place = state.clash.map_or(String::new(), |k| format!("{} / ", k + 1));
            head = head.push(
                row![
                    container(pick(look, l.text("Clashes groeperen", "Group clashes"), state.groupings.clone(), grouped, |c| go(Event::GroupBy(c)))).width(Length::Fill),
                    w::icon_button(look, crate::b2::small("page.previous"), 16.0, false, l.text("Vorige clash", "Previous clash"), Some(go(Event::Step(-1)))),
                    w::secondary(look, format!("{place}{}", state.clashes.len())),
                    w::icon_button(look, crate::b2::small("page.next"), 16.0, false, l.text("Volgende clash", "Next clash"), Some(go(Event::Step(1)))),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            );
            if state.grouping == Grouping::Property {
                head = head.push(w::text_field(look, l.text("eigenschap, bijv. Systeem", "property, e.g. System"), &state.group_property, Some(|t| go(Event::GroupProperty(t))), D::Compact, None));
            }
        }
        head = head.push(self.class_filter_field(look, l));
        // (nothing accepted yet: nothing to hide)
        head = head.push((accepted > 0 || !state.show_accepted).then(|| w::checkbox(look, l.text("Verberg wat akkoord is", "Hide accepted"), !state.show_accepted, Some(|on: bool| go(Event::ShowAccepted(!on))))));

        // the tests under the rule set they are of, in the order they ran
        let mut tally: HashMap<&str, Tally> = HashMap::new();
        for clash in &state.clashes {
            let t = tally.entry(clash.rule.as_str()).or_default();
            t.total += 1;
            if clash.decision != Decision::Accepted {
                t.left += 1;
                t.bad |= says(clash, l).1 == Tone::Error;
            }
        }
        let of = |name: &str| tally.get(name).copied().unwrap_or_default();
        let told = state.clash_told.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let list_of = self.clash_list();
        let mut list = column![].spacing(GAP);
        for set in state.clash_memory_sets() {
            let tests: Vec<&(String, Vec<Vec<usize>>)> = list_of.iter().filter(|(name, _)| state.clash_test_of(name).0 == set).collect();
            if tests.is_empty() || state.rule_sets.get(set).is_none() {
                continue;
            }
            // tests that go together: their name folds them away, and says how many clashes are
            // not accepted (a test alone says so itself)
            if tests.len() > 1 {
                let folded = state.folded_clash_sets.contains(&set);
                let left: usize = tests.iter().map(|t| of(&t.0).left).sum();
                let bad = tests.iter().any(|t| of(&t.0).bad);
                list = list.push(self.clash_fold(look, &state.clash_set_name(set), !folded, (left > 0).then(|| pill(look, left, Some(if bad { Tone::Error } else { Tone::Warning }))), Event::ResultsClashSet(set, folded)));
                if folded {
                    continue;
                }
            }
            let mut any = false;
            for (test, groups) in tests {
                let t = of(test);
                // what it says beside its clashes: found by an earlier test, or not looked at all
                let ClashTold { elsewhere, whole } = told.get(test).copied().unwrap_or(ClashTold { elsewhere: 0, whole: true });
                if !state.show_accepted && t.left == 0 && groups.is_empty() && whole {
                    continue;
                }
                any = true;
                let open = !groups.is_empty() && state.open_test.as_deref() == Some(test.as_str());
                // how many are left to look at, at the right of the name
                let (words, tone) = match t {
                    Tally { total: 0, .. } => (l.text("geen", "none").to_string(), if elsewhere > 0 { Tone::Info } else { Tone::Success }),
                    Tally { left: 0, .. } => (l.text("akkoord", "accepted").to_string(), Tone::Success),
                    _ => (t.left.to_string(), if t.bad { Tone::Error } else { Tone::Warning }),
                };
                // and what more there is to say, quiet under it
                let mut more = Vec::new();
                more.extend((t.total > groups.len() && !groups.is_empty()).then(|| format!("{} {}", groups.len(), l.text("groepen", "groups"))));
                more.extend((t.total > t.left && t.left > 0).then(|| format!("{} {}", t.total - t.left, l.text("akkoord", "accepted"))));
                more.extend((elsewhere > 0).then(|| format!("{elsewhere} {}", l.text("al gevonden door een test hierboven", "found by a test above already"))));
                more.extend((!whole).then(|| l.text("er zijn er meer dan hier staan", "there are more than are listed").to_string()));
                let line = column![row![text(test.clone()).size(look.text.body).font(SEMIBOLD).color(c.text).width(Length::Fill), pill(look, &words, Some(tone))].spacing(6).align_y(Alignment::Center)]
                    .push((!more.is_empty()).then(|| w::secondary(look, more.join(" · "))))
                    .spacing(2);
                // a test opens only when there is something to show
                let press = (!groups.is_empty()).then(|| go(Event::OpenTest((!open).then(|| test.clone()))));
                let rule = named(button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| w::row_style(look, false, st)).on_press_maybe(press), Node::new(Role::Row, format!("{}: {test}", l.text("Test", "Test"))).expanded(open).value(words));
                let inside: Element<'a, Message> = if open {
                    column![rule, w::divider(look), self.clash_groups(look, l, groups)].spacing(4).into()
                } else {
                    rule
                };
                list = list.push(container(inside).padding(4).width(Length::Fill).style(move |_| container::Style {
                    background: Some(iced::Background::Color(c.raised)),
                    border: iced::Border { color: if open { c.accent } else { c.border }, width: 1.0, radius: 6.0.into() },
                    ..Default::default()
                }));
            }
            if !any {
                list = list.push(w::secondary(look, l.text("Alles is akkoord.", "Everything is accepted.")));
            }
        }
        // what the run before had and this one no longer finds, and the runs so far
        if !state.resolved.is_empty() {
            let open = state.show_resolved;
            let count = pill(look, state.resolved.len(), Some(Tone::Success));
            list = list.push(self.clash_fold(look, l.text("Opgelost sinds de vorige run", "Solved since the run before"), open, Some(count), Event::ShowResolved(!open)));
            if open {
                for memo in state.resolved.iter().take(SHOWN) {
                    list = list.push(row![column![w::body(look, memo.a.clone()), w::secondary(look, format!("× {}", memo.b))].spacing(1).width(Length::Fill), pill(look, l.text("opgelost", "solved"), Some(Tone::Success))].spacing(6).align_y(Alignment::Center));
                }
                if state.resolved.len() > SHOWN {
                    list = list.push(w::secondary(look, format!("+ {}", state.resolved.len() - SHOWN)));
                }
            }
        }
        if let Some(runs) = self.clash_runs(look, l) {
            let open = state.show_runs;
            list = list.push(self.clash_fold(look, l.text("Verloop per run", "Run by run"), open, None, Event::ShowRuns(!open)));
            if open {
                list = list.push(runs);
            }
        }
        // the head stays, the cards scroll under it
        let cards = scrollable(container(list).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).id(Id::new(LIST)).height(Length::Fill);
        column![head, cards].spacing(GAP).width(Length::Fill).height(Length::Fill).into()
    }

    /// A heading that folds what is under it away, with a count at its right.
    fn clash_fold<'a>(&'a self, look: Look, title: &str, open: bool, count: Option<Element<'a, Message>>, event: Event) -> Element<'a, Message> {
        let line = row![text(if open { "▾" } else { "▸" }).size(20).line_height(1.0).color(look.color.text).width(18), w::heading(look, title.to_string(), 13.0).wrapping(ANYWHERE).width(Length::Fill)].push(count).spacing(6).align_y(Alignment::Center);
        named(button(line).width(Length::Fill).padding([4, 2]).style(move |_, st| w::row_style(look, false, st)).on_press(go(event)), Node::new(Role::Row, title.to_string()).expanded(open))
    }

    /// The groups of the test opened, a page of them: a line for each, with how bad the worst of
    /// it is as a dot, that opens into what is done with all of it and its clashes. A clash on
    /// its own has the same line, that opens into that clash.
    fn clash_groups<'a>(&'a self, look: Look, l: Language, groups: &[Vec<usize>]) -> Element<'a, Message> {
        let state = &self.collab;
        let c = look.color;
        let page = state.clash_page.min((groups.len().max(1) - 1) / CLASH_PAGE);
        let mut out = column![].spacing(2);
        for visible in groups.iter().skip(page * CLASH_PAGE).take(CLASH_PAGE) {
            let g = state.clashes[visible[0]].group;
            // all of the group, also what is hidden: its rows follow each other
            let first = state.clashes[..visible[0]].iter().rposition(|c| c.group != g).map_or(0, |k| k + 1);
            let rows: Vec<&ClashRow> = state.clashes[first..].iter().take_while(|c| c.group == g).collect();
            let single = (rows.len() == 1).then(|| visible[0]);
            // what goes wrong, under it the element they share (of one clash: its two); at the
            // right how many
            let open = state.open_group == Some(g);
            let shared = group_title(&rows);
            let (words, priority) = self.clash_words(&rows, l);
            let (main, aside) = match rows[..] {
                [one] if one.a != one.b => (format!("{} × {}", bare_name(&one.a_name, l).0, bare_name(&one.b_name, l).0), String::new()),
                _ => bare_name(&shared, l),
            };
            let title = words.clone().unwrap_or_else(|| main.clone());
            let undecided = rows.iter().filter(|c| c.decision == Decision::Open).count();
            let worst = rows.iter().filter(|c| c.decision != Decision::Accepted).max_by(|x, y| x.reach.cmp(&y.reach).then(x.distance.total_cmp(&y.distance))).copied();
            let tone = worst.map_or(Tone::Success, |c| says(c, l).1);
            let mut facts = Vec::new();
            facts.extend(single.map(|k| short(&state.clashes[k], l)));
            facts.push(if words.is_some() { main } else { aside });
            facts.extend((single.is_none() && undecided < rows.len()).then(|| format!("{undecided} {}", l.text("open", "open"))));
            facts.extend((priority == crate::clash_words::Priority::High && undecided > 0).then(|| l.text("eerst oplossen", "solve first").to_string()));
            let said = said_of(&rows).len();
            facts.extend((said > 0).then(|| format!("{said} {}", if said == 1 { l.text("reactie", "comment") } else { l.text("reacties", "comments") })));
            facts.retain(|f| !f.is_empty());
            let ink = if open { c.accent_text } else { c.text };
            let line = row![
                text(if open { "▾" } else { "▸" }).size(20).line_height(1.0).color(ink).width(18),
                column![
                    row![dot(tone.color(look), 8.0), text(title.clone()).wrapping(ANYWHERE).size(look.text.body).font(SEMIBOLD).color(ink).width(Length::Fill)].spacing(6).align_y(Alignment::Center),
                    w::secondary(look, facts.join(" · ")).wrapping(ANYWHERE),
                ]
                .spacing(2)
                .width(Length::Fill),
                pill(look, rows.len(), None),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            let said = worst.map_or_else(|| l.text("akkoord", "accepted").to_string(), |c| says(c, l).0);
            let press = match single {
                Some(k) if !open => Event::PickClash(k),
                _ => Event::PickGroup(g),
            };
            let head = named(
                button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| w::row_style(look, false, st)).on_press(go(press)),
                Node::new(Role::Row, format!("{} {title}: {} {}", l.text("Groep", "Group"), rows.len(), l.text("clashes", "clashes"))).value(said).selected(open).expanded(open),
            );
            if !open {
                out = out.push(head);
                continue;
            }
            // (it is what the list scrolls to while none of its clashes is picked)
            let head = container(head).width(Length::Fill);
            out = out.push(if state.clash.is_none() { head.id(Id::new(PICKED)) } else { head });
            let under = iced::Padding { top: 2.0, left: 24.0, right: 4.0, bottom: 8.0 };
            if let Some(k) = single {
                out = out.push(container(self.clash_box(look, l, k, None)).padding(under));
                continue;
            }
            let decide = |label: &'static str, name: &'static str, d: Decision| {
                let active = rows.iter().all(|c| c.decision == d);
                named(w::button(look, label, if active { K::Primary } else { K::Secondary }, D::Compact, None, Some(go(Event::DecideGroup(g, if active { Decision::Open } else { d })))), Node::new(Role::ToggleButton, format!("{name} ({})", l.text("groep", "group"))).selected(active))
            };
            // whom the group is for and what is said of it, for all its clashes at once; with
            // differing answers within it the fields stay empty until one is given
            let assigned: &str = rows.first().map(|r| r.assigned.as_str()).filter(|v| rows.iter().all(|r| r.assigned == *v)).unwrap_or("");
            let note: &'a str = state.clashes[first..].first().map(|r| r.note.as_str()).filter(|v| rows.iter().all(|r| r.note == *v)).unwrap_or("");
            let whom = state.team.iter().find(|c| !assigned.is_empty() && c.1 == assigned).cloned();
            let actions = column![
                row![
                    decide(l.text("Alle akkoord", "Accept all"), l.text("Alle akkoord", "Accept all"), Decision::Accepted),
                    decide(l.text("Alle afwijzen", "Reject all"), l.text("Alle afwijzen", "Reject all"), Decision::Rejected),
                    w::button(look, l.text("Eén issue", "One issue"), K::Secondary, D::Compact, None, Some(go(Event::IssueFromGroup(g)))),
                ]
                .spacing(4)
                .wrap(),
                row![
                    w::secondary(look, l.text("Groep voor", "Group for")),
                    container(pick(look, l.text("Groep voor", "Group for"), state.team.clone(), whom, move |c: Choice| go(Event::GroupFor(g, c)))).width(Length::FillPortion(2)),
                    container(w::text_field(look, l.text("Opmerking", "Remark"), note, Some(move |t: String| go(Event::GroupNote(g, t))), D::Compact, None)).width(Length::FillPortion(3)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                self.clash_comments(look, l, ClashPart::Group(g), &rows),
            ]
            .spacing(6);
            let mut inside = column![].spacing(6);
            let at = state.clash_group_page.min((visible.len() - 1) / CLASH_PAGE);
            for &k in visible.iter().skip(at * CLASH_PAGE).take(CLASH_PAGE) {
                inside = inside.push(self.clash_box(look, l, k, Some(&shared)));
            }
            // what is done with all of them, under them
            inside = inside.push(self.clash_pager(look, l, at, visible.len(), Event::ClashGroupPage)).push(actions);
            out = out.push(container(inside).padding(under));
        }
        out.push(self.clash_pager(look, l, page, groups.len(), Event::ClashPage)).into()
    }

    /// The way through the pages of `n` rows; none when they fit on one.
    fn clash_pager<'a>(&'a self, look: Look, l: Language, page: usize, n: usize, event: fn(usize) -> Event) -> Option<Element<'a, Message>> {
        (n > CLASH_PAGE).then(|| {
            row![
                w::button(look, l.text("‹ Vorige", "‹ Previous"), K::Quiet, D::Compact, None, page.checked_sub(1).map(|i| go(event(i)))),
                text(format!("{}–{} {} {n}", page * CLASH_PAGE + 1, ((page + 1) * CLASH_PAGE).min(n), l.text("van", "of"))).size(look.text.label).color(look.color.text_secondary),
                w::button(look, l.text("Volgende ›", "Next ›"), K::Quiet, D::Compact, None, ((page + 1) * CLASH_PAGE < n).then(|| go(event(page + 1)))),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        })
    }

    /// Clash `k` in a box of its own: in a group only the element it does not share with the
    /// others (`shared`, as their group is called) and how bad it is. Picked, or on its own, it
    /// shows both, what is thought of it, whom it is for and what is said of it.
    fn clash_box<'a>(&'a self, look: Look, l: Language, k: usize, shared: Option<&str>) -> Element<'a, Message> {
        let state = &self.collab;
        let c = look.color;
        let clash = &state.clashes[k];
        let picked = state.clash == Some(k) || shared.is_none();
        let (what, tone) = says(clash, l);
        let node = Node::new(Role::Row, format!("{} {}: {} × {}", l.text("Clash", "Clash"), k + 1, clash.a_name, clash.b_name)).selected(picked).value(clash.decision.key());
        // a test on one element has no second
        let alone = clash.a == clash.b;
        let name = |full: &str| {
            let (main, aside) = bare_name(full, l);
            column![text(main).wrapping(ANYWHERE).size(look.text.body).font(SEMIBOLD).color(c.text)].push((!aside.is_empty()).then(|| w::secondary(look, aside))).spacing(1).width(Length::Fill)
        };
        if !picked {
            let names = match shared {
                _ if alone => name(&clash.a_name),
                Some(s) if s == clash.a_name => name(&clash.b_name),
                Some(s) if s == clash.b_name => name(&clash.a_name),
                _ => column![
                    text(bare_name(&clash.a_name, l).0).wrapping(ANYWHERE).size(look.text.body).font(SEMIBOLD).color(c.text),
                    w::secondary(look, format!("× {}", bare_name(&clash.b_name, l).0)).wrapping(ANYWHERE),
                ]
                .spacing(1)
                .width(Length::Fill),
            };
            let line = row![names, text(short(clash, l)).size(look.text.label).font(SEMIBOLD).color(tone_ink(tone, look))].spacing(8).align_y(Alignment::Center);
            let line = button(line).width(Length::Fill).padding([5, 8]).on_press(go(Event::PickClash(k))).style(move |_, st| {
                let mut style = w::row_style(look, false, st);
                let hovered = matches!(st, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
                if !hovered {
                    style.background = Some(iced::Background::Color(c.panel));
                }
                style.border = iced::Border { color: if hovered { c.accent } else { c.border }, width: 1.0, radius: 5.0.into() };
                style
            });
            return named(line, node);
        }
        // its two elements in the colours the view draws them in
        let element = |colour: [u8; 3], full: &str| row![container(dot(iced::Color::from_rgb8(colour[0], colour[1], colour[2]), 9.0)).padding(iced::Padding { top: 4.0, ..iced::Padding::ZERO }), name(full)].spacing(6);
        let names = column![element([214, 40, 40], &clash.a_name)].push((!alone).then(|| element([30, 100, 220], &clash.b_name))).spacing(4).width(Length::Fill);
        // a press on it goes to it again
        let said = text(what).size(look.text.label).font(SEMIBOLD).color(tone_ink(tone, look));
        let head = named(button(column![names, said].spacing(4)).width(Length::Fill).padding([3, 0]).style(move |_, st| w::row_style(look, false, st)).on_press(go(Event::PickClash(k))), node);
        let decide = |label: &'static str, d: Decision| {
            let active = clash.decision == d;
            named(w::button(look, label, if active { K::Primary } else { K::Secondary }, D::Compact, None, Some(go(Event::Decide(k, if active { Decision::Open } else { d })))), Node::new(Role::ToggleButton, label).selected(active))
        };
        let whom = state.team.iter().find(|c| c.1 == clash.assigned).cloned();
        let card = column![head]
            .push(
                row![
                    decide(l.text("Akkoord", "Accept"), Decision::Accepted),
                    decide(l.text("Afwijzen", "Reject"), Decision::Rejected),
                    named(w::button(look, l.text("Issue", "Issue"), K::Secondary, D::Compact, None, Some(go(Event::IssueFromClash(k)))), Node::new(Role::Button, l.text("Issue maken", "Make issue"))),
                    w::button(look, l.text("Doorsnede", "Section"), K::Secondary, D::Compact, None, Some(go(Event::SectionAround))),
                ]
                .spacing(4)
                .wrap(),
            )
            .push(
                row![
                    w::secondary(look, l.text("Voor", "For")),
                    container(pick(look, l.text("Voor", "For"), state.team.clone(), whom, move |c: Choice| go(Event::ClashFor(k, c)))).width(Length::FillPortion(2)),
                    container(w::text_field(look, l.text("Opmerking", "Remark"), &clash.note, Some(move |t: String| go(Event::ClashNote(k, t))), D::Compact, None)).width(Length::FillPortion(3)),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .push(self.clash_comments(look, l, ClashPart::One(k), &[clash]))
            .spacing(6);
        container(card)
            .id(Id::new(PICKED))
            .padding([5, 8])
            .width(Length::Fill)
            .style(move |_| container::Style { background: Some(iced::Background::Color(c.panel)), border: iced::Border { color: c.accent, width: 1.0, radius: 5.0.into() }, ..Default::default() })
            .into()
    }

    /// What was said of the clashes `rows`, by whom and when, and the field to say something of
    /// all of them. What is not on each of them says on how many.
    fn clash_comments<'a>(&'a self, look: Look, l: Language, on: ClashPart, rows: &[&ClashRow]) -> Element<'a, Message> {
        let mut out = column![].spacing(4);
        for (said, n) in said_of(rows) {
            let mut head = format!("{} · {}", said.author, said.date.get(..10).unwrap_or(&said.date));
            if n < rows.len() {
                head += &format!(" · {n}/{}", rows.len());
            }
            out = out.push(column![w::secondary(look, head), w::body(look, said.text.clone()).wrapping(ANYWHERE)].spacing(1));
        }
        let typed = self.collab.clash_comment.as_ref().filter(|(at, _)| *at == on).map_or("", |(_, text)| text.as_str());
        let what = match on {
            ClashPart::One(_) => l.text("Reactie op de clash", "Comment on the clash"),
            ClashPart::Group(_) => l.text("Reactie op de groep", "Comment on the group"),
        };
        out.push(
            row![
                container(w::text_field(look, what, typed, Some(move |t: String| go(Event::ClashComment(on, t))), D::Compact, None)).width(Length::Fill),
                w::button(look, l.text("Plaatsen", "Post"), K::Secondary, D::Compact, None, (!typed.trim().is_empty()).then(|| go(Event::AddClashComment(on)))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .into()
    }

    /// The runs so far of the rule sets shown: the last one with its models, how many clashes
    /// were open in the last twelve, and per test then and now. None before the first.
    fn clash_runs<'a>(&'a self, look: Look, l: Language) -> Option<Element<'a, Message>> {
        let runs = self.collab.clash_history();
        let run = runs.last()?;
        let mut out = column![w::secondary(look, format!("{} {}", l.text("Run van", "Run of"), run.date))].spacing(2);
        for (name, written) in run.models.iter().take(12) {
            out = out.push(w::secondary(look, if written.is_empty() { name.clone() } else { format!("{name} · {written}") }));
        }
        if run.models.len() > 12 {
            out = out.push(w::secondary(look, format!("+ {}", run.models.len() - 12)));
        }
        if runs.len() < 2 {
            return Some(out.into());
        }
        // the last runs as bars of how many clashes are open, the latest at the right
        let last = &runs[runs.len().saturating_sub(12)..];
        let (first, latest) = (last[0], last[last.len() - 1]);
        let most = last.iter().map(|r| r.open).max().unwrap_or(1).max(1) as f32;
        let mut bars = row![].spacing(3).align_y(Alignment::End).height(36);
        for (k, r) in last.iter().enumerate() {
            let h = (r.open as f32 / most * 30.0).max(2.0);
            let fill = if k + 1 == last.len() { look.color.accent } else { look.color.text_secondary };
            bars = bars.push(named(
                container(Space::new().width(10).height(h)).style(move |_| container::Style { background: Some(iced::Background::Color(fill)), ..Default::default() }),
                Node::new(Role::Label, format!("{}: {} {}", r.date, r.open, l.text("open", "open"))),
            ));
        }
        out = out.push(row![bars, w::secondary(look, format!("{} {} · {} → {} {}", last.len(), l.text("runs", "runs"), first.open, latest.open, l.text("open", "open")))].spacing(8).align_y(Alignment::End));
        // per test: how many were open at the first of these runs that knew it, and now
        let mut tests: Vec<(&str, usize)> = Vec::new();
        for (name, open) in last.iter().flat_map(|r| &r.per_test) {
            if !tests.iter().any(|(n, _)| n == name) {
                tests.push((name, *open));
            }
        }
        for (name, then) in tests {
            let now = latest.per_test.iter().find(|(n, _)| n == name).map_or(0, |(_, open)| *open);
            let tone = match now.cmp(&then) {
                std::cmp::Ordering::Less => Some(Tone::Success),
                std::cmp::Ordering::Greater => Some(Tone::Error),
                std::cmp::Ordering::Equal => None,
            };
            out = out.push(row![w::secondary(look, name.to_string()).width(Length::Fill), pill(look, format!("{then} → {now}"), tone)].spacing(6).align_y(Alignment::Center));
        }
        Some(out.into())
    }
}
