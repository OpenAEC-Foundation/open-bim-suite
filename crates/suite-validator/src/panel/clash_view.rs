//! The Clashes of the Validator's panel, laid out as its Checks: which models and which clash
//! tests, the buttons that look for them, and what was found under them, scrolling by itself.
//! The tests themselves are set in a pop-up.

use super::view::{advanced_link, pill, raised, sized_button, KindChoice, GAP, KIND_CHOICES_EN, KIND_CHOICES_NL};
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

    /// The clash tests to run: the rule sets that hold any, each with a tick, what it looks for
    /// and, ticked, its tests to tick one by one.
    fn clash_picker<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let ticked = state.clash_set_places();
        let mut sets = column![].spacing(GAP);
        for (k, set) in state.rule_sets.iter().enumerate().filter(|(_, set)| asks_clashes(set)) {
            let on = ticked.contains(&k);
            let mut under = column![w::secondary(look, set.description.clone())].spacing(4);
            let tests = set.clashes.len() + set.class_matrix.len();
            if on && (tests > 1 || !set.matrix.is_empty() || set.clashes.iter().any(|r| !r.on)) {
                for (n, rule) in set.clashes.iter().enumerate() {
                    under = under.push(w::checkbox(look, &rule.name, rule.on, Some(move |on| go(Event::ClashTestOn(k, n, on)))));
                }
                for (n, pair) in set.class_matrix.iter().enumerate() {
                    let n = set.clashes.len() + n;
                    let name = pair.name();
                    let tick = named(w::checkbox(look, "", pair.on, Some(move |on| go(Event::ClashTestOn(k, n, on)))), Node::new(Role::CheckBox, name.clone()).checked(pair.on));
                    under = under.push(row![tick, w::body(look, name)].spacing(2).align_y(Alignment::Center));
                }
                if !set.matrix.is_empty() {
                    let pairs = set.matrix.iter().map(|[a, b]| if a == b { a.clone() } else { format!("{a} × {b}") }).collect::<Vec<_>>().join(", ");
                    under = under.push(w::secondary(look, format!("{}: {pairs}", l.text("Disciplinematrix", "Discipline matrix"))));
                }
            }
            sets = sets.push(column![w::checkbox(look, &set.name, on, Some(move |on| go(Event::ClashSet(k, on)))), container(under).padding(iced::Padding { left: 26.0, ..iced::Padding::ZERO })].spacing(2));
        }
        self.set_picker(look, l.text("Clashtests", "Clash tests"), l.text("Kies clashtests", "Choose clash tests"), &ticked, state.clash_sets_open, Event::ClashSetsOpen, sets)
    }

    /// The advanced settings of the clash tests, in a pop-up: the tests of a rule set with all
    /// they ask, its matrix of disciplines, and the rule set itself to open and to keep.
    fn clash_advanced<'a>(&'a self, look: Look, l: Language, close_icon: &'static str) -> Element<'a, Message> {
        let state = &self.collab;
        let c = look.color;
        let mut list = column![self.collab_rule_set(look, l)].spacing(GAP);
        if let Some(notice) = self.collab_notice(look, l) {
            list = list.push(notice);
        }
        list = list.push(w::divider(look)).push(
            row![w::mono_label(look, l.text("Clashtests", "Clash tests")).width(Length::Fill), w::button(look, l.text("Nieuwe test", "New test"), K::Secondary, D::Compact, None, Some(go(Event::AddClashRule)))]
                .spacing(6)
                .align_y(Alignment::Center),
        );
        let Some(rules) = state.rules() else { return list.into() };
        if rules.clashes.is_empty() {
            list = list.push(w::secondary(look, l.text("Deze regelset heeft nog geen clashtests.", "This rule set has no clash tests yet.")));
        }
        for (k, rule) in rules.clashes.iter().enumerate() {
            list = list.push(container(self.clash_test(look, l, k, rule)).padding(8).width(Length::Fill).style(move |_| container::Style {
                border: iced::Border { color: c.border, width: 1.0, radius: 6.0.into() },
                ..Default::default()
            }));
        }
        list = list.push(w::divider(look)).push(self.collab_matrix(look, l)).push(w::divider(look));
        let again = rules.auto_rerun || state.clash_set_places().iter().any(|&k| state.rule_sets[k].auto_rerun);
        list = list.push(w::checkbox(look, l.text("Opnieuw zoeken als een model verandert", "Find again when a model changes"), again, Some(|on| go(Event::AutoRerun(on)))));
        let body = scrollable(container(list).padding(iced::Padding { right: 12.0, ..iced::Padding::ZERO })).height(Length::Shrink);
        // Done keeps it, the cross throws what was changed away
        let done = go(Event::ShowClashAdvanced(false));
        w::dialog(look, l.text("Geavanceerde clashtests", "Advanced clash tests"), close_icon, Some(go(Event::DropClashAdvanced)), container(body).max_height(560).into(), None, vec![w::button(look, l.text("Klaar", "Done"), K::Primary, D::Regular, None, Some(done))], true)
    }

    /// Clash test `k` of the rule set being changed, with everything it asks. What only one kind
    /// of test asks shows for that kind.
    fn clash_test<'a>(&'a self, look: Look, l: Language, k: usize, rule: &'a ClashRule) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
        let everything = l.text("alles", "everything");
        let kinds: &'static [KindChoice] = if l == Language::Dutch { &KIND_CHOICES_NL } else { &KIND_CHOICES_EN };
        let label = |words: &'static str| w::secondary(look, words).width(96);
        let line = |cells: iced::widget::Row<'a, Message>| cells.spacing(4).align_y(Alignment::Center);
        // each side to choose; one a file set otherwise shows as it is
        let side = |first: bool| {
            let now = if first { &rule.a } else { &rule.b };
            let picked = state.sides.iter().find(|s| &s.selector == now).cloned();
            let known = picked.is_some();
            let list: Element<'a, Message> = w::select_named(look, if first { l.text("Eerste groep", "First group") } else { l.text("Tweede groep", "Second group") }, &state.sides, picked, move |s: Side| go(Event::ClashSide(k, first, s)), D::Compact);
            column![container(list).width(Length::Fill)].push((!known).then(|| w::secondary(look, now.summary(everything)))).spacing(1).width(Length::FillPortion(1))
        };
        let measuring = matches!(rule.kind, ClashKind::Measure | ClashKind::Must);
        let kind = named(
            container(w::select(look, kinds, kinds.iter().find(|c| c.kind == rule.kind).copied(), move |c: KindChoice| go(Event::ClashKindOf(k, c.kind)), D::Compact)).width(Length::FillPortion(1)),
            Node::new(Role::ComboBox, format!("{} {}", rule.name, l.text("Soort regel", "Rule kind"))).value(kinds.iter().find(|c| c.kind == rule.kind).map_or("", |c| c.label)),
        );
        let amount = state.amounts.get(k).map(String::as_str).unwrap_or("");
        let mut out = column![
            line(row![
                container(w::checkbox(look, &rule.name, rule.on, Some(move |on| go(Event::ClashOn(k, on))))).width(Length::Fill),
                w::button(look, l.text("Weg", "Remove"), K::Danger, D::Compact, None, Some(go(Event::RemoveClashRule(k)))),
            ]),
            row![side(true), w::secondary(look, "×"), side(false)].spacing(4).align_y(Alignment::Start),
            // (a test that measures keeps to its bounds, further on)
            line(row![kind, Space::new().width(Length::Fill)]
                .push((!measuring).then(|| container(w::text_field(look, "", amount, Some(move |t| go(Event::ClashAmount(k, t))), D::Compact, None)).width(64)))
                .push((!measuring).then(|| w::secondary(look, if rule.kind == ClashKind::Sight { "m" } else { "mm" })))),
        ]
        .spacing(4);
        if rule.kind == ClashKind::Sight {
            out = out.push(line(row![
                label(l.text("Te zien", "To be seen")),
                container(w::text_field(look, "*exit*, *vlucht*", &rule.sight_names, Some(move |t| go(Event::ClashSightNames(k, t))), D::Compact, None)).width(Length::FillPortion(3)),
                container(w::text_field(look, "%", state.sight_shares.get(k).map(String::as_str).unwrap_or(""), Some(move |t| go(Event::ClashSightShare(k, t))), D::Compact, None)).width(Length::FillPortion(1)),
                w::secondary(look, l.text("% zonder zicht", "% out of sight")),
            ]));
        }
        if rule.kind == ClashKind::Frame {
            out = out.push(line(row![
                label(l.text("In wanden", "In walls")),
                container(w::text_field(look, l.text("alle; bijv. *sandwich*", "all; e.g. *sandwich*"), &rule.frame_walls, Some(move |t| go(Event::ClashFrameWalls(k, t))), D::Compact, None)).width(Length::Fill),
            ]));
        }
        if measuring {
            // what is measured, and the bounds it keeps to
            let measure = |words: &'static str, which: Measure| {
                let active = rule.measure == which;
                named(button(text(words).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press(go(Event::ClashMeasure(k, which))), Node::new(Role::ToggleButton, format!("{} {words}", rule.name)).selected(active))
            };
            let bound = |max: bool| state.bounds.get(k).map(|b| b[max as usize].as_str()).unwrap_or("");
            out = out
                .push(line(
                    row![
                        label(l.text("Maat", "Measure")),
                        measure(l.text("Inhoud", "Volume"), Measure::Volume),
                        measure(l.text("Oppervlak", "Area"), Measure::Area),
                        measure(l.text("Hoogte", "Height"), Measure::Height),
                    ]
                    .push((rule.kind == ClashKind::Must).then(|| measure(l.text("Aantal", "Count"), Measure::Count))),
                ))
                .push(line(row![
                    label(l.text("Grenzen", "Bounds")),
                    container(w::text_field(look, l.text("minstens", "at least"), bound(false), Some(move |t| go(Event::ClashBound(k, false, t))), D::Compact, None)).width(Length::FillPortion(1)),
                    container(w::text_field(look, l.text("hooguit", "at most"), bound(true), Some(move |t| go(Event::ClashBound(k, true, t))), D::Compact, None)).width(Length::FillPortion(1)),
                    w::secondary(look, rule.measure.unit()),
                ]));
        }
        out.push(named(
            w::checkbox(look, l.text("Alleen tussen modellen", "Only between models"), rule.between_models, Some(move |on| go(Event::ClashBetween(k, on)))),
            Node::new(Role::CheckBox, format!("{} {}", rule.name, l.text("Alleen tussen modellen", "Only between models"))).checked(rule.between_models),
        ))
        .push(line(row![
            label(l.text("Bouwlagen", "Storeys")),
            container(w::text_field(look, l.text("alle; bijv. 00*, 01*", "all; e.g. 00*, 01*"), &rule.storeys, Some(move |t| go(Event::ClashStoreys(k, t))), D::Compact, None)).width(Length::Fill),
        ]))
        .push(line(row![
            label(l.text("Eigenschap", "Property")),
            container(w::text_field(look, l.text("naam, bijv. LoadBearing", "name, e.g. LoadBearing"), &rule.property, Some(move |t| go(Event::ClashProperty(k, t))), D::Compact, None)).width(Length::FillPortion(3)),
            container(w::text_field(look, l.text("waarde, * voor iets", "value, * for any"), &rule.value, Some(move |t| go(Event::ClashValue(k, t))), D::Compact, None)).width(Length::FillPortion(2)),
        ]))
        .push(line(row![
            label(l.text("Behalve", "Except")),
            container(w::text_field(look, "class:IfcWall* & !name:*buiten*; layer:Temp*", &rule.except, Some(move |t| go(Event::ClashExcept(k, t))), D::Compact, None)).width(Length::Fill),
        ]))
        .push(line(row![
            label(l.text("Uitkomst van", "Found by")),
            container(w::text_field(look, l.text("eerste zijde: eerdere test", "first side: earlier test"), &rule.a.found_by, Some(move |t| go(Event::ClashFoundBy(k, true, t))), D::Compact, None)).width(Length::FillPortion(1)),
            container(w::text_field(look, l.text("tweede zijde: eerdere test", "second side: earlier test"), &rule.b.found_by, Some(move |t| go(Event::ClashFoundBy(k, false, t))), D::Compact, None)).width(Length::FillPortion(1)),
        ]))
        .push(line(row![
            label(l.text("Per typepaar", "Per pair of types")),
            container(w::text_field(look, "IfcPipe* x IfcWall* = 25; …", &rule.pair_tolerances, Some(move |t| go(Event::ClashPairs(k, t))), D::Compact, None)).width(Length::Fill),
        ]))
        .into()
    }

    /// What the clash tests found, as the results of the checks: on top how it came out and what
    /// to make of it, under that the tests of each rule set, a card for each.
    fn clash_results<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
        let c = look.color;
        let full = state.results_full;
        let grow_words = if full { l.text("Resultaten verkleinen", "Shrink the results") } else { l.text("Resultaten over het hele paneel", "Results over the whole panel") };
        let grow = w::with_tooltip(look, w::icon_button(look, crate::b2::small(if full { "panel.shrink" } else { "panel.grow" }), 24.0, false, grow_words, Some(go(Event::ResultsFull(!full)))), grow_words, None);
        // how many were decided how, and against the run before
        let count = |d: Decision| state.clashes.iter().filter(|c| c.decision == d).count();
        let mut summary = row![].spacing(4).align_y(Alignment::Center);
        for (n, words, tone) in [(count(Decision::Open), l.text("open", "open"), Tone::Error), (count(Decision::Rejected), l.text("afgewezen", "rejected"), Tone::Warning), (count(Decision::Accepted), l.text("akkoord", "accepted"), Tone::Success)] {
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
        let mut head = column![row![w::mono_label(look, l.text("Resultaten", "Results")).width(Length::Fill), grow].spacing(6).align_y(Alignment::Center)].push(stale).push(summary.wrap()).spacing(6);
        if !state.clashes.is_empty() {
            // what to make of them: issues, and the reports in one list of formats
            let mut items = column![].spacing(2);
            for (words, report) in [("PDF", Report::Pdf), ("Excel", Report::Xlsx), ("CSV", Report::ClashesCsv)] {
                items = items.push(button(text(words).size(look.text.body).color(c.text)).width(Length::Fill).padding([4, 8]).style(move |_, s| p.row_button(s)).on_press(go(Event::Export(report))));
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
                    container(w::select_named(look, l.text("Clashes groeperen", "Group clashes"), &state.groupings, grouped, |c| go(Event::GroupBy(c)), D::Compact)).width(Length::Fill),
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
        head = head.push(w::checkbox(look, l.text("Verberg wat akkoord is", "Hide accepted"), !state.show_accepted, Some(|on: bool| go(Event::ShowAccepted(!on)))));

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
            let Some(name) = state.rule_sets.get(set).map(|r| r.name.as_str()).filter(|_| !tests.is_empty()) else { continue };
            // the rule set's name folds its tests away, and says how many clashes are not accepted
            let folded = state.folded_clash_sets.contains(&set);
            let left: usize = tests.iter().map(|t| of(&t.0).left).sum();
            let bad = tests.iter().any(|t| of(&t.0).bad);
            list = list.push(self.clash_fold(look, name, !folded, (left > 0).then(|| pill(look, left, Some(if bad { Tone::Error } else { Tone::Warning }))), Event::ResultsClashSet(set, folded)));
            if folded {
                continue;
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
                let (words, tone) = match t {
                    Tally { total: 0, .. } if elsewhere > 0 => (l.text("geen andere clashes", "no other clashes").to_string(), Tone::Info),
                    Tally { total: 0, .. } => (l.text("geen clashes", "no clashes").to_string(), Tone::Success),
                    Tally { left: 0, .. } => (l.text("akkoord", "accepted").to_string(), Tone::Success),
                    _ => (format!("{} {}", t.left, l.text("niet akkoord", "not accepted")), if t.bad { Tone::Error } else { Tone::Warning }),
                };
                let said = if t.total == groups.len() || groups.is_empty() { format!("{} {}", t.total, l.text("clashes", "clashes")) } else { format!("{} {} · {} {}", t.total, l.text("clashes", "clashes"), groups.len(), l.text("groepen", "groups")) };
                let mut more = Vec::new();
                more.extend((elsewhere > 0).then(|| format!("{elsewhere} {}", l.text("al gevonden door een test hierboven", "found by a test above already"))));
                more.extend((!whole).then(|| l.text("Niet alles is bekeken: er waren te veel clashes.", "Not everything was looked at: there were too many clashes.").to_string()));
                let line = column![w::body(look, test.clone()), row![w::secondary(look, said).width(Length::Fill), pill(look, &words, Some(tone))].spacing(6).align_y(Alignment::Center)].extend(more.into_iter().map(|s| w::secondary(look, s).into())).spacing(2);
                // a test opens only when there is something to show
                let press = (!groups.is_empty()).then(|| go(Event::OpenTest((!open).then(|| test.clone()))));
                let rule = named(button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| p.row_button(st)).on_press_maybe(press), Node::new(Role::Row, format!("{}: {test}", l.text("Test", "Test"))).expanded(open).value(words));
                let inside: Element<'a, Message> = if open {
                    column![rule, w::divider(look), container(self.clash_groups(look, l, groups)).padding(iced::Padding { bottom: 4.0, left: 6.0, right: 6.0, ..iced::Padding::ZERO })].spacing(GAP).into()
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
        let p = self.theme.palette();
        let line = row![text(if open { "▾" } else { "▸" }).size(20).line_height(1.0).color(look.color.text).width(18), w::heading(look, title.to_string(), 13.0).wrapping(ANYWHERE).width(Length::Fill)].push(count).spacing(6).align_y(Alignment::Center);
        named(button(line).width(Length::Fill).padding([4, 2]).style(move |_, st| p.row_button(st)).on_press(go(event)), Node::new(Role::Row, title.to_string()).expanded(open))
    }

    /// The groups of the test opened, a page of them: a clash on its own in a box, a group as a
    /// line that opens into what is done with all of it and its clashes.
    fn clash_groups<'a>(&'a self, look: Look, l: Language, groups: &[Vec<usize>]) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
        let c = look.color;
        let small = |s: String| text(s).wrapping(ANYWHERE).size(look.text.label).color(c.text_secondary);
        let page = state.clash_page.min((groups.len().max(1) - 1) / CLASH_PAGE);
        let mut out = column![].spacing(4);
        for visible in groups.iter().skip(page * CLASH_PAGE).take(CLASH_PAGE) {
            let g = state.clashes[visible[0]].group;
            // all of the group, also what is hidden: its rows follow each other
            let first = state.clashes[..visible[0]].iter().rposition(|c| c.group != g).map_or(0, |k| k + 1);
            let rows: Vec<&ClashRow> = state.clashes[first..].iter().take_while(|c| c.group == g).collect();
            if rows.len() == 1 {
                out = out.push(self.clash_box(look, l, visible[0]));
                continue;
            }
            // what it shares, how many, the worst of them
            let open = state.open_group == Some(g);
            let shared = group_title(&rows);
            let (words, priority) = self.clash_words(&rows, l);
            let title = words.unwrap_or_else(|| shared.clone());
            let undecided = rows.iter().filter(|c| c.decision == Decision::Open).count();
            let worst = rows.iter().filter(|c| c.decision != Decision::Accepted).max_by(|x, y| x.reach.cmp(&y.reach).then(x.distance.total_cmp(&y.distance))).copied();
            let (what, tone) = worst.map_or_else(|| (l.text("akkoord", "accepted").to_string(), Tone::Success), |c| says(c, l));
            let mut facts = Vec::new();
            facts.extend((title != shared).then(|| shared.clone()));
            facts.push(format!("{} {}", rows.len(), l.text("clashes", "clashes")));
            facts.extend((undecided < rows.len()).then(|| format!("{undecided} {}", l.text("open", "open"))));
            facts.push(priority.word(l).to_string());
            let ink = if open { c.accent_text } else { c.text };
            let line = row![
                text(if open { "▾" } else { "▸" }).size(20).line_height(1.0).color(ink).width(18),
                // (the names are long: they get the whole width, under the title and its pill)
                column![
                    row![text(title.clone()).size(look.text.body).font(SEMIBOLD).color(ink).width(Length::Fill), pill(look, &what, Some(tone))].spacing(6).align_y(Alignment::Center),
                    small(facts.join(" · ")),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(6);
            let head = named(
                button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| p.row_button(st)).on_press(go(Event::PickGroup(g))),
                Node::new(Role::Row, format!("{} {title}: {} {}", l.text("Groep", "Group"), rows.len(), l.text("clashes", "clashes"))).selected(open).expanded(open),
            );
            if !open {
                out = out.push(head);
                continue;
            }
            // (it is what the list scrolls to while none of its clashes is picked)
            let head = container(head).width(Length::Fill);
            out = out.push(if state.clash.is_none() { head.id(Id::new(PICKED)) } else { head });
            let decide = |label: &'static str, d: Decision| {
                let active = rows.iter().all(|c| c.decision == d);
                named(w::button(look, label, if active { K::Primary } else { K::Secondary }, D::Compact, None, Some(go(Event::DecideGroup(g, if active { Decision::Open } else { d })))), Node::new(Role::ToggleButton, format!("{label} ({})", l.text("groep", "group"))).selected(active))
            };
            // whom the group is for and what is said of it, for all its clashes at once; with
            // differing answers within it the fields stay empty until one is given
            let assigned: &str = rows.first().map(|r| r.assigned.as_str()).filter(|v| rows.iter().all(|r| r.assigned == *v)).unwrap_or("");
            let note: &'a str = state.clashes[first..].first().map(|r| r.note.as_str()).filter(|v| rows.iter().all(|r| r.note == *v)).unwrap_or("");
            let whom = state.team.iter().find(|c| !assigned.is_empty() && c.1 == assigned).cloned();
            let mut inside = column![
                row![
                    decide(l.text("Alle akkoord", "Accept all"), Decision::Accepted),
                    decide(l.text("Alle afwijzen", "Reject all"), Decision::Rejected),
                    w::button(look, l.text("Eén issue", "One issue"), K::Secondary, D::Compact, None, Some(go(Event::IssueFromGroup(g)))),
                    w::button(look, l.text("Doorsnede", "Section"), K::Secondary, D::Compact, None, Some(go(Event::SectionAround))),
                ]
                .spacing(4)
                .wrap(),
                w::property_row(look, l.text("Groep voor", "Group for"), w::select(look, &state.team, whom, move |c: Choice| go(Event::GroupFor(g, c)), D::Compact)),
                w::text_field(look, l.text("Opmerking bij de groep", "Remark on the group"), note, Some(move |t: String| go(Event::GroupNote(g, t))), D::Compact, None),
            ]
            .spacing(4);
            let at = state.clash_group_page.min((visible.len() - 1) / CLASH_PAGE);
            for &k in visible.iter().skip(at * CLASH_PAGE).take(CLASH_PAGE) {
                inside = inside.push(self.clash_box(look, l, k));
            }
            inside = inside.push(self.clash_pager(look, l, at, visible.len(), Event::ClashGroupPage));
            out = out.push(container(inside).padding(iced::Padding { left: 24.0, bottom: 6.0, ..iced::Padding::ZERO }));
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

    /// Clash `k` in a box of its own: its two elements and how bad it is; picked, also what it
    /// looks like, what is thought of it, whom it is for and what is said of it.
    fn clash_box<'a>(&'a self, look: Look, l: Language, k: usize) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
        let c = look.color;
        let clash = &state.clashes[k];
        let picked = state.clash == Some(k);
        let (what, tone) = says(clash, l);
        let tile = state.clash_tiles.get(&clash.key);
        let node = Node::new(Role::Row, format!("{} {}: {} × {}", l.text("Clash", "Clash"), k + 1, clash.a_name, clash.b_name)).selected(picked).value(clash.decision.key());
        // a test on one element has no second
        let alone = clash.a == clash.b;
        if !picked {
            let under = text(if alone { String::new() } else { format!("× {}", clash.b_name) }).wrapping(ANYWHERE).size(look.text.label).color(c.text_secondary).width(Length::Fill);
            let line = row![]
                // what it looks like, small, once it was looked at
                .push(tile.map(|tile| iced::widget::image(tile.clone()).width(56).height(42).content_fit(iced::ContentFit::Cover)))
                .push(
                    column![
                        text(clash.a_name.clone()).wrapping(ANYWHERE).size(look.text.body).font(SEMIBOLD).color(c.text),
                        row![under, pill(look, &what, Some(tone))].spacing(6).align_y(Alignment::Center),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                )
                .spacing(6)
                .align_y(Alignment::Center);
            let line = button(line).width(Length::Fill).padding([5, 8]).on_press(go(Event::PickClash(k))).style(move |_, st| {
                let mut style = p.row_button(st);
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
        let dot = |c: [u8; 3]| {
            container(Space::new().width(9).height(9)).style(move |_| container::Style {
                background: Some(iced::Color::from_rgb8(c[0], c[1], c[2]).into()),
                border: iced::Border { radius: 4.5.into(), ..iced::Border::default() },
                ..container::Style::default()
            })
        };
        let element = |colour: [u8; 3], name: &str| row![dot(colour), text(name.to_string()).wrapping(ANYWHERE).size(look.text.body).font(SEMIBOLD).color(c.text)].spacing(6).align_y(Alignment::Center);
        let names = column![element([214, 40, 40], &clash.a_name)].push((!alone).then(|| element([30, 100, 220], &clash.b_name))).spacing(4).width(Length::Fill);
        // a press on it goes to it again
        let head = named(button(column![names, pill(look, &what, Some(tone))].spacing(4)).width(Length::Fill).padding([3, 0]).style(move |_, st| p.row_button(st)).on_press(go(Event::PickClash(k))), node);
        let decide = |label: &'static str, d: Decision| {
            let active = clash.decision == d;
            named(w::button(look, label, if active { K::Primary } else { K::Secondary }, D::Compact, None, Some(go(Event::Decide(k, if active { Decision::Open } else { d })))), Node::new(Role::ToggleButton, label).selected(active))
        };
        let whom = state.team.iter().find(|c| c.1 == clash.assigned).cloned();
        let card = column![head]
            .push(tile.map(|tile| iced::widget::image(tile.clone()).width(Length::Fill).height(150).content_fit(iced::ContentFit::Contain)))
            .push(
                row![
                    decide(l.text("Akkoord", "Accept"), Decision::Accepted),
                    decide(l.text("Afwijzen", "Reject"), Decision::Rejected),
                    w::button(look, l.text("Issue maken", "Make issue"), K::Secondary, D::Compact, None, Some(go(Event::IssueFromClash(k)))),
                    w::button(look, l.text("Doorsnede", "Section"), K::Secondary, D::Compact, None, Some(go(Event::SectionAround))),
                ]
                .spacing(4)
                .wrap(),
            )
            .push(w::property_row(look, l.text("Voor", "For"), w::select_named(look, l.text("Voor", "For"), &state.team, whom, move |c: Choice| go(Event::ClashFor(k, c)), D::Compact)))
            .push(w::text_field(look, l.text("Opmerking", "Remark"), &clash.note, Some(move |t: String| go(Event::ClashNote(k, t))), D::Compact, None))
            .spacing(6);
        container(card)
            .id(Id::new(PICKED))
            .padding([5, 8])
            .width(Length::Fill)
            .style(move |_| container::Style { background: Some(iced::Background::Color(c.panel)), border: iced::Border { color: c.accent, width: 1.0, radius: 5.0.into() }, ..Default::default() })
            .into()
    }

    /// The runs so far of the rule sets shown: the last one with its models, how many clashes
    /// were open in the last twelve, and per test then and now. None before the first.
    fn clash_runs<'a>(&'a self, look: Look, l: Language) -> Option<Element<'a, Message>> {
        let p = self.theme.palette();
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
            let fill = if k + 1 == last.len() { p.accent } else { p.text_muted };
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
