use crate::ext::validator::*;
use super::*;
use crate::app::kinds::validator::state::{IssueGrouping, IssueOrder};
use iced::widget::column;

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

#[easy_ext::ext(ValidatorViewExt)]
pub impl App {
    /// The Validator's panel: its tabs, and under them the issues, the checks or the clashes.
    fn collab_body(&self, look: Look, l: Language) -> Element<'_, Message> {
        if self.collab.models_height.is_none() {
            return self.collab_body_in(look, l, None);
        }
        // a height dragged for the list of models leaves room for the tabs, however low the window
        iced::widget::responsive(move |size| self.collab_body_in(look, l, Some(size.height))).into()
    }

    /// The panel in a height of `room` (pixels), where that is known.
    fn collab_body_in(&self, look: Look, l: Language, room: Option<f32>) -> Element<'_, Message> {
        let p = self.theme.palette();
        let state = &self.collab;
        let tab = |which: Tab, label: String| {
            let active = state.tab == which;
            named(button(text(label.clone()).size(12).font(if active { crate::app::FONT_BOLD } else { crate::app::FONT })).padding([4, 10]).style(move |_, s| p.ribbon_button(active, s)).on_press(go(Event::Tab(which))), Node::new(Role::Tab, label.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ')).selected(active))
        };
        let count = |n: usize| if n == 0 { String::new() } else { format!(" {n}") };
        let failed: usize = state.checked.iter().filter_map(|c| c.report.as_ref().ok()).flat_map(|r| &r.specifications).filter(|s| s.status == ValidationStatus::Failed).count();
        let tabs = row![
            tab(Tab::Checks, format!("{}{}", l.text("Controles", "Checks"), count(failed))),
            tab(Tab::Issues, format!("{}{}", l.text("Issues", "Issues"), count(state.open_issues()))),
            tab(Tab::Clashes, format!("{}{}", l.text("Clashes", "Clashes"), count(state.clashes.iter().filter(|c| c.decision != Decision::Accepted).count()))),
            tab(Tab::Packages, l.text("Werkpakketten", "Work packages").to_string()),
            tab(Tab::Compare, l.text("Vergelijken", "Compare").to_string()),
            tab(Tab::Colours, l.text("Kleuren", "Colours").to_string()),
            tab(Tab::Takeoff, l.text("Staat", "Takeoff").to_string()),
            tab(Tab::Classes, l.text("Classificatie", "Classification").to_string()),
        ]
        .spacing(2)
        .wrap();
        // the models of the project, as the viewer's explorer has them: shown or not, and more to add
        let mut models = column![row![
            w::heading(look, format!("{} · {}", l.text("Modellen", "Models"), self.models.len()), 13.0).width(Length::Fill),
            w::button(look, l.text("Model toevoegen", "Add model"), K::Secondary, D::Compact, None, Some(if self.models.is_empty() { Message::OpenDialog } else { Message::AddDialog })),
        ]
        .spacing(6)
        .align_y(Alignment::Center)]
        .spacing(2);
        let mut rows = column![].spacing(2);
        for (i, entry) in self.models.iter().enumerate() {
            // the checkbox shows it; its name picks it, for its place in the right pane
            let name = entry.model.path.file_name().and_then(|n| n.to_str()).unwrap_or("3D").to_string();
            let picked = self.picked_model == Some(i);
            let pick = named(
                button(text(name.clone()).size(12)).padding([1, 4]).width(Length::Fill).style(move |_, s| p.ribbon_button(picked, s)).on_press(Message::PickModel(i)),
                Node::new(Role::Button, format!("{} {name}", l.text("Kies model", "Pick model"))).selected(picked),
            );
            // a model moved or turned in the project says so (its file is as it came)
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
        // many models: their list scrolls in a few rows, so the tabs under it stay in view; the
        // edge under it is dragged for more or fewer
        const FEW: f32 = 128.0;
        let height = match (state.models_height, self.models.len()) {
            (Some(height), n) if n > 0 => Some(height.min(room.unwrap_or(f32::MAX) * 0.6).max(super::grip::LEAST_HEIGHT)),
            (_, n) if n > 6 => Some(FEW),
            _ => None,
        };
        models = match height {
            Some(height) => models.push(scrollable(container(rows).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(height)),
            None => models.push(rows),
        };
        let edge: Element<'_, Message> = if self.models.is_empty() {
            w::divider(look).into()
        } else {
            let grip = iced::widget::canvas(super::grip::ListEdge { height: height.unwrap_or(self.models.len() as f32 * 22.0), line: p.border }).width(Length::Fill).height(9);
            let says = l.text("Slepen: meer of minder modellen in beeld. Dubbelklik: weer zoals het was.", "Drag: more or fewer models in view. Double click: back as it was.");
            iced::widget::tooltip(named(grip, Node::new(Role::Label, l.text("Rand van de lijst met modellen", "Edge of the list of models"))), container(w::secondary(look, says)).padding([4, 8]).style(move |_| container::Style { background: Some(iced::Background::Color(p.surface)), border: iced::Border { color: p.border, width: 1.0, radius: 4.0.into() }, ..Default::default() }), iced::widget::tooltip::Position::Bottom)
                .delay(std::time::Duration::from_millis(600))
                .into()
        };
        let mut body = column![
            models,
            edge,
            tabs,
            w::divider(look),
        ]
        .spacing(6);
        if state.tab != Tab::Checks {
            body = body.push(row![w::secondary(look, l.text("Jij", "You")), container(w::text_field(look, l.text("Naam of e-mail", "Name or e-mail"), &state.author, Some(|t| go(Event::User(t))), D::Compact, None)).width(Length::Fill)].spacing(6).align_y(Alignment::Center));
        }
        if let Some((tone, message)) = &state.notice {
            // a notice of its own: what it says can take several lines in a narrow panel
            let (edge, fill) = (tone.color(look), tone.tint(look));
            let close = named(button(text("×").size(14)).padding([0, 6]).style(move |_, s| p.ribbon_button(false, s)).on_press(go(Event::Dismiss)), Node::new(Role::Button, l.text("Melding sluiten", "Close the notice")));
            body = body.push(
                container(row![w::body(look, message.clone()).width(Length::Fill), close].spacing(6).align_y(Alignment::Start))
                    .padding([6, 8])
                    .width(Length::Fill)
                    .style(move |_| container::Style { background: Some(iced::Background::Color(fill)), border: iced::Border { color: edge, width: 1.0, radius: 4.0.into() }, ..Default::default() }),
            );
        }
        body = body.push(w::switch(look, l.text("Isoleren: alleen tonen wat je aanklikt", "Isolate: show only what you click"), state.isolate, Some(|on| go(Event::Isolate(on)))));
        if state.running {
            body = body.push(
                row![w::secondary(look, if state.checking { l.text("Modelcontrole loopt…", "Checking models…") } else { l.text("Bezig…", "Working…") }).width(Length::Fill), w::button(look, l.text("Stoppen", "Stop"), K::Quiet, D::Compact, None, Some(go(Event::Cancel)))].align_y(Alignment::Center),
            );
        }
        let content: Element<'_, Message> = match state.tab {
            Tab::Issues => self.collab_issues(look, l),
            Tab::Packages => self.package_panel(look, l, &state.sides),
            Tab::Checks => self.collab_checks(look, l),
            Tab::Clashes => self.collab_clashes(look, l),
            Tab::Compare => column![self.collab_compare(look, l), w::divider(look), self.cloud_view(look, l)].spacing(8).into(),
            Tab::Colours => self.inform_colours(look, l, &state.sides),
            Tab::Takeoff => self.inform_takeoffs(look, l, &state.sides),
            Tab::Classes => self.classify_panel(look, l, &state.sides),
        };
        body.push(scrollable(container(content).padding(iced::Padding { right: 10.0, ..iced::Padding::ZERO })).height(Length::Fill)).height(Length::Fill).into()
    }

    /// The rule set in use, to choose and to keep.
    fn collab_rule_set<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let description = state.rules().map(|r| r.description.clone()).unwrap_or_default();
        column![
            w::mono_label(look, l.text("Regelset", "Rule set")),
            row![
                container(w::select_named(look, l.text("Regelset", "Rule set"), &state.rule_names, state.rule_names.get(state.rule_set).cloned(), |c: Choice| go(Event::RuleSet(c.0)), D::Compact)).width(Length::Fill),
                w::button(look, l.text("Openen", "Open"), K::Quiet, D::Compact, None, Some(go(Event::Open(File::Rules)))),
                w::button(look, l.text("Opslaan", "Save"), K::Quiet, D::Compact, None, Some(go(Event::SaveRules))),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
            w::secondary(look, description),
        ]
        .spacing(4)
        .into()
    }

    fn collab_issues<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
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
            button(row![text(if state.setup_open { "▾" } else { "▸" }).size(12).color(p.text_secondary), w::secondary(look, l.text("Delen en huisstijl", "Sharing and house style"))].spacing(6).align_y(Alignment::Center))
                .padding([2, 0])
                .style(move |_, st| p.ribbon_button(false, st))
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
                row![w::secondary(look, about.join(" · ")).width(Length::Fill), if topic.status.trim().is_empty() { Element::from(Space::new()) } else { site::chip(look, &status_label(&topic.status, l), status_tone(&topic.status)) }].spacing(6).align_y(Alignment::Center),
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
                    named(button(line.push(words)).width(Length::Fill).padding([5, 6]).style(move |_, s| p.ribbon_button(picked, s)).on_press(go(Event::Topic((!picked).then(|| topic.guid.clone())))), Node::new(Role::Row, format!("{}: {}", l.text("Issue", "Issue"), topic.title)).selected(picked).value(topic.status.clone())),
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
        let p = self.theme.palette();
        let title = format!("{}: {}", l.text("Veranderd sinds de vorige uitwisseling", "Changes since the last exchange"), seen.from);
        let close = named(button(text("×").size(14)).padding([0, 6]).style(move |_, s| p.ribbon_button(false, s)).on_press(go(Event::ChangesClose)), Node::new(Role::Button, l.text("Overzicht sluiten", "Close the overview")));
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
                    named(button(text(name).size(12)).width(Length::Fill).padding([2, 6]).style(move |_, s| p.ribbon_button(picked, s)).on_press(go(Event::Topic((!picked).then(|| guid.clone())))), node)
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
        let p = self.theme.palette();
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
                let p = self.theme.palette();
                named(button(text(kind_label(k, l)).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press(go(Event::KindOf(k))), Node::new(Role::ToggleButton, format!("{}: {}", l.text("Soort", "Type"), kind_label(k, l))).selected(active))
            }))
            .spacing(4)
            .wrap(),
        ]
        .spacing(6);
        if let Some(first) = topic.viewpoints.first() {
            let mut views = row![].spacing(4).align_y(Alignment::Center);
            for k in 0..topic.viewpoints.len() {
                let label = format!("{} {}", l.text("Standpunt", "Viewpoint"), k + 1);
                views = views.push(named(button(text(label.clone()).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(true, s)).on_press(go(Event::Viewpoint(topic.guid.clone(), k))), Node::new(Role::Button, label)));
            }
            if self.collab.markup {
                let label = l.text("Markeringen wissen", "Clear markups");
                views = views.push(named(button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(go(Event::ClearMarkup)), Node::new(Role::Button, label)));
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
        let mut list = column![].spacing(6);
        if self.model.is_none() {
            return list.push(w::heading(look, l.text("Model controleren", "Check model"), 14.0))
                .push(w::secondary(look, l.text("Open een IFC-bestand en kies Model controleren. De basiscontrole staat al klaar.", "Open an IFC file and choose Check model. The basic checks are ready.")))
                .push(w::button(look, l.text("Model openen", "Open model"), K::Primary, D::Compact, None, Some(Message::OpenDialog))).into();
        }
        let name = state.rules().map_or("", |r| r.name.as_str());
        if state.checking {
            return list.push(w::heading(look, name, 13.0))
                .push(w::secondary(look, l.text("Je kunt het model tijdens de controle blijven bekijken. De resultaten verschijnen hier.", "You can keep viewing the model. Results will appear here."))).into();
        }
        let results = !state.checked.is_empty();
        let settings = !results || state.show_check_settings;
        let mut actions = row![
            w::button(look, l.text("Model controleren", "Check model"), K::Primary, D::Compact, None, (!state.running).then(|| go(Event::Check))),
        ].spacing(6);
        if results {
            let toggle = if settings { l.text("Resultaten tonen", "Show results") } else { l.text("Regels wijzigen", "Edit rules") };
            actions = actions.push(w::button(look, toggle, K::Secondary, D::Compact, None, Some(go(Event::ShowCheckSettings(!settings)))));
        } else {
            actions = actions.push(w::button(look, l.text("IDS laden", "Load IDS"), K::Secondary, D::Compact, None, Some(go(Event::Open(File::Ids)))));
        }
        actions = actions.push(w::button(look, l.text("IFC optimaliseren", "Optimize IFC"), K::Secondary, D::Compact, None,
            self.optimizer_source().map(|_| go(Event::Optimize))));
        list = list.push(actions.wrap());
        if settings {
            list = list.push(self.check_settings(look, l));
            if results {
                list = list.push(w::button(look, l.text("IDS laden", "Load IDS"), K::Secondary, D::Compact, None, Some(go(Event::Open(File::Ids)))));
            }
            return list.into();
        }
        list = list.push(w::heading(look, format!("{} · {name}", l.text("Resultaten", "Results")), 13.0));
        self.check_results(look, l, list)
    }

    fn check_settings<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let mut list = column![self.collab_rule_set(look, l)].spacing(6);
        if let Some(rules) = state.rules() {
            list = list.push(w::checkbox(look, l.text("Modelcontroles", "Model checks"), rules.model_checks, Some(|on| go(Event::ModelChecks(on)))));
            list = list.push(w::checkbox(look, l.text("BIM basis ILS", "BIM basis ILS"), rules.ils, Some(|on| go(Event::Ils(on)))));
            list = list.push(w::checkbox(look, l.text("Ruimtes, deuren, vluchtwegen en brand", "Rooms, doors, escape routes and fire"), rules.rooms.on, Some(|on| go(Event::Rooms(on)))));
            if rules.rooms.on {
                let names = [l.text("Vrije hoogte ruimte", "Free height of a room"), l.text("Breedte deur", "Width of a door"), l.text("Hoogte deur", "Height of a door"), l.text("Loopafstand tot uitgang", "Walk to a way out"), l.text("Drempel deur", "Threshold of a door"), l.text("Helling 1 op", "Ramp 1 in"), l.text("Draaicirkel", "Turning circle"), l.text("Vrije ruimte bij deur", "Free space at a door"), l.text("Vloer per brandcompartiment", "Floor per fire compartment")];
                for (k, name) in names.into_iter().enumerate() {
                    let typed = state.room_amounts.get(k).map(String::as_str).unwrap_or("");
                    list = list.push(
                        container(row![w::secondary(look, name).width(Length::Fill), container(w::text_field(look, "m", typed, Some(move |t| go(Event::RoomAmount(k, t))), D::Compact, None)).width(64), w::secondary(look, if k == 8 { "m²" } else if k == 5 { "" } else { "m" })].spacing(4).align_y(Alignment::Center))
                            .padding(iced::Padding { left: 24.0, ..iced::Padding::ZERO }),
                    );
                }
            }
            // the project's own rules: a class, a property and, when asked, its value
            list = list.push(row![w::heading(look, l.text("Eigen regels", "Own rules"), 13.0).width(Length::Fill), w::button(look, l.text("Regel toevoegen", "Add rule"), K::Secondary, D::Compact, None, Some(go(Event::AddInfoRule)))].align_y(Alignment::Center));
            for (k, rule) in rules.info_rules.iter().enumerate() {
                let field = |n: u8, hint: &'a str, value: &'a str, portion: u16| container(w::text_field(look, hint, value, Some(move |t| go(Event::InfoRuleField(k, n, t))), D::Compact, None)).width(Length::FillPortion(portion));
                list = list.push(
                    column![
                        row![
                            named(w::checkbox(look, "", rule.on, Some(move |on| go(Event::InfoRuleOn(k, on)))),
                                Node::new(Role::CheckBox, format!("{} {}", l.text("Eigen regel", "Custom rule"), k + 1)).checked(rule.on)),
                            field(0, l.text("Naam van de regel", "Name of the rule"), &rule.name, 5),
                            w::button(look, l.text("Weg", "Remove"), K::Quiet, D::Compact, None, Some(go(Event::RemoveInfoRule(k)))),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        row![field(1, "IfcWall", &rule.class, 3), field(2, "Pset_WallCommon", &rule.set, 4), w::button(look, "bSDD", K::Quiet, D::Compact, None, (!state.running && !rule.class.trim().is_empty()).then(|| go(Event::Bsdd(k))))].spacing(4).align_y(Alignment::Center),
                        row![field(3, l.text("eigenschap", "property"), &rule.property, 4), field(4, l.text("waarde, * voor iets", "value, * for any"), &rule.value, 3)].spacing(4),
                    ]
                    .spacing(3),
                );
            }
            if rules.own_ids().is_some() {
                list = list.push(row![w::secondary(look, l.text("De regels worden als IDS gecontroleerd.", "The rules are checked as an IDS.")).width(Length::Fill), w::button(look, l.text("Als IDS opslaan", "Save as IDS"), K::Quiet, D::Compact, None, Some(go(Event::Export(Report::OwnIds))))].align_y(Alignment::Center));
            }
            for (k, ids) in rules.ids.iter().enumerate() {
                let name = crate::collab::rules::ids_name(ids);
                list = list.push(row![w::body(look, format!("IDS · {name}")).width(Length::Fill), w::button(look, l.text("Weg", "Remove"), K::Quiet, D::Compact, None, Some(go(Event::RemoveIds(k))))].align_y(Alignment::Center));
            }
        }
        list.into()
    }

    fn check_results<'a>(&'a self, look: Look, l: Language, mut list: iced::widget::Column<'a, Message>) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
        // how the rules came out, over all models
        let specs = || state.checked.iter().filter_map(|c| c.report.as_ref().ok()).flat_map(|r| &r.specifications);
        let count = |f: &dyn Fn(&SpecificationResult) -> bool| specs().filter(|s| f(s)).count();
        let failed = count(&|s| s.status == ValidationStatus::Failed && s.severity != Severity::Warning);
        let warned = count(&|s| s.status == ValidationStatus::Failed && s.severity == Severity::Warning);
        let unknown = count(&|s| s.status == ValidationStatus::NotCheckable);
        let passed = count(&|s| s.status == ValidationStatus::Passed);
        let mut summary = row![].spacing(4);
        // the models' quality as one number: how much of what was checked passes
        let incomplete = state.checked.iter().any(|file| file.report.is_err());
        if let Some((score, letter)) = (!incomplete).then(|| quality_score(specs())).flatten() {
            summary = summary.push(site::chip(look, &format!("{} {score} · {letter}", l.text("Kwaliteit", "Quality")), Some(if score >= 80 { Tone::Success } else if score >= 60 { Tone::Warning } else { Tone::Error })));
        }
        for (n, label, tone) in [
            (failed, l.text("voldoen niet", "failed"), Tone::Error),
            (warned, l.text("waarschuwingen", "warnings"), Tone::Warning),
            (unknown, l.text("niet te controleren", "not checkable"), Tone::Info),
            (passed, l.text("voldoen", "pass"), Tone::Success),
        ] {
            if n > 0 {
                summary = summary.push(site::chip(look, &format!("{n} {label}"), Some(tone)));
            }
        }
        list = list.push(w::divider(look)).push(summary.wrap());
        list = list.push(
            row![
                w::button(look, l.text("Issues maken", "Make issues"), K::Secondary, D::Compact, None, (failed + warned > 0).then(|| go(Event::IssuesFromChecks))),
                w::button(look, "PDF", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Pdf)))),
                w::button(look, "Excel", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Xlsx)))),
                w::button(look, "HTML", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Html)))),
                w::button(look, "CSV", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Csv)))),
                w::button(look, "JSON", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Json)))),
                w::button(look, l.text("Samenvatting", "Summary"), K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Summary)))),
            ]
            .spacing(4)
            .wrap(),
        );
        list = list.push(w::checkbox(look, l.text("Alleen afwijkingen en niet te controleren regels", "Only issues and uncheckable rules"), state.only_failed, Some(|on| go(Event::OnlyFailed(on)))));
        list = list.push(self.class_filter_field(look, l));
        // the findings held to the classes asked: those on an element of one of them
        let filter = self.class_filter();
        for (c, checked) in state.checked.iter().enumerate() {
            let report = match &checked.report {
                Ok(report) => report,
                Err(e) => {
                    list = list.push(w::heading(look, checked.name.clone(), 13.0))
                        .push(site::chip(look, l.text("Controle mislukt", "Check failed"), Some(Tone::Error)))
                        .push(w::secondary(look, e.clone()));
                    continue;
                }
            };
            list = list.push(w::heading(look, checked.name.clone(), 13.0));
            if !report.ids_title.is_empty() {
                list = list.push(w::secondary(look, format!("IDS · {}", report.ids_title)));
            }
            if let Some(m) = &report.model {
                list = list.push(w::secondary(
                    look,
                    format!("{} {} · {} proxy · {} {}", m.element_count, l.text("elementen", "elements"), m.proxy_count, m.without_storey, l.text("zonder bouwlaag", "without storey")),
                ));
            }
            let mut any = false;
            let in_class = |f: &bim_validator_core::Finding| filter.as_ref().is_none_or(|ids| self.finding_element(checked.model, f.express_id).is_some_and(|id| ids.contains(&id)));
            for (s, spec) in report.specifications.iter().enumerate() {
                if spec.source == bim_validator_core::RuleSource::ModelChecks && spec.identifier.as_deref() == Some(FILE_CHECK_ERROR) {
                    any = true;
                    list = list.push(site::chip(look, l.text("Bestandscontrole mislukt", "File check failed"), Some(Tone::Error)))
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
                let open = state.open_spec == Some((c, s));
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
                        site::chip(look, spec_text(spec, l), spec_tone(spec.status, spec.severity)),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                ]
                .spacing(2);
                list = list.push(named(button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| p.ribbon_button(open, st)).on_press(go(Event::Spec((!open).then_some((c, s))))), Node::new(Role::Row, format!("{}: {}", l.text("Regel", "Rule"), spec.identifier.clone().unwrap_or_else(|| spec.name.clone()))).expanded(open).value(spec_text(spec, l))));
                if open {
                    let mut findings = column![].spacing(2);
                    for reason in &spec.reasons {
                        findings = findings.push(w::secondary(look, reason.clone()));
                    }
                    const PAGE: usize = 40;
                    let mut groups = std::collections::BTreeMap::new();
                    for f in spec.findings.iter().filter(|f| f.status != ValidationStatus::Passed && in_class(f)) {
                        groups.entry((f.storey.as_ref(), &f.entity_type)).or_insert_with(Vec::new).push(f);
                    }
                    let grouped = groups.len() > 1;
                    for ((storey, class), rows) in groups {
                        let group = (storey.cloned(), class.clone());
                        if grouped {
                            let selected = state.finding_group.as_ref() == Some(&group);
                            let name = format!("{} · {class} ({})", storey.map_or(l.text("Zonder bouwlaag", "No storey"), String::as_str), rows.len());
                            let line = w::body(look, format!("{} {name}", if selected { "−" } else { "+" }));
                            findings = findings.push(named(button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| p.ribbon_button(selected, st))
                                .on_press(go(Event::FindingGroup((!selected).then_some(group)))), Node::new(Role::Row, name).expanded(selected)));
                            if !selected { continue; }
                        }
                        let pages = rows.len().div_ceil(PAGE);
                        let page = state.finding_page.min(pages - 1);
                        if pages > 1 {
                            findings = findings.push(row![
                                w::button(look, l.text("Vorige", "Previous"), K::Quiet, D::Compact, None, page.checked_sub(1).map(|i| go(Event::FindingPage(i)))),
                                w::secondary(look, format!("{} / {pages}", page + 1)),
                                w::button(look, l.text("Volgende", "Next"), K::Quiet, D::Compact, None, (page + 1 < pages).then(|| go(Event::FindingPage(page + 1)))),
                            ].spacing(4).align_y(Alignment::Center));
                        }
                        for f in rows.into_iter().skip(page * PAGE).take(PAGE) {
                            let name = f.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("#{}", f.express_id));
                            let reason = f.explanation(l == Language::Dutch);
                            let line = column![w::body(look, format!("{name} ({class})")), w::secondary(look, reason.clone())].spacing(1);
                            findings = findings.push(named(button(line).width(Length::Fill).padding([3, 6]).style(move |_, st| p.ribbon_button(false, st)).on_press(go(Event::Finding(c, f.express_id))),
                                Node::new(Role::Row, format!("{}: {name}", l.text("Element", "Element"))).value(reason)));
                        }
                    }
                    list = list.push(container(findings).padding(iced::Padding { left: 10.0, ..iced::Padding::ZERO }));
                }
            }
            if !any {
                list = list.push(w::secondary(look, if filter.is_some() {
                    l.text("Geen bevindingen in deze klasse.", "No findings in this class.")
                } else if report.specifications.is_empty() { l.text("Geen controles uitgevoerd.", "No checks performed.") } else { l.text("Alle uitgevoerde controles voldoen.", "All completed checks passed.") }));
            }
        }
        list.into()
    }

    fn collab_clashes<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
        let everything = l.text("alles", "everything");
        let mut list = column![self.collab_rule_set(look, l)].spacing(6);
        // the tests and the matrix fold away, so the clashes found show
        let open = state.show_tests;
        let fold = row![text(if open { "▾" } else { "▸" }).size(12).color(p.text_secondary), w::heading(look, l.text("Clashtests en disciplinematrix", "Clash tests and discipline matrix"), 13.0)].spacing(6).align_y(Alignment::Center);
        list = list.push(named(button(fold).width(Length::Fill).padding([3, 0]).style(move |_, s| p.row_button(s)).on_press(go(Event::ShowTests(!open))), Node::new(Role::Button, l.text("Clashtests en disciplinematrix", "Clash tests and discipline matrix")).value(if open { "open" } else { "closed" })));
        if let Some(rules) = state.rules().filter(|_| open) {
            for (k, rule) in rules.clashes.iter().enumerate() {
                let amount = state.amounts.get(k).map(String::as_str).unwrap_or("");
                let kind_choices: &'static [KindChoice] = if l == Language::Dutch { &KIND_CHOICES_NL } else { &KIND_CHOICES_EN };
                list = list.push(
                    column![
                        row![
                            container(w::checkbox(look, &rule.name, rule.on, Some(move |on| go(Event::ClashOn(k, on))))).width(Length::Fill),
                            w::button(look, l.text("Weg", "Remove"), K::Quiet, D::Compact, None, Some(go(Event::RemoveClashRule(k)))),
                        ]
                        .align_y(Alignment::Center),
                        {
                            // each side to choose; one a file set otherwise shows as it is
                            let side = |first: bool| {
                                let now = if first { &rule.a } else { &rule.b };
                                let picked = state.sides.iter().find(|s| &s.selector == now).cloned();
                                let known = picked.is_some();
                                let list: Element<'a, Message> = w::select_named(look, if first { l.text("Eerste groep", "First group") } else { l.text("Tweede groep", "Second group") }, &state.sides, picked, move |s: Side| go(Event::ClashSide(k, first, s)), D::Compact);
                                let mut col = column![container(list).width(Length::Fill)].spacing(1).width(Length::FillPortion(1));
                                if !known {
                                    col = col.push(w::secondary(look, now.summary(everything)));
                                }
                                col
                            };
                            row![side(true), w::secondary(look, "×"), side(false)].spacing(4).align_y(Alignment::Start)
                        },
                        row![
                            named(
                                container(w::select(look, kind_choices, kind_choices.iter().find(|c| c.kind == rule.kind).copied(), move |c: KindChoice| go(Event::ClashKindOf(k, c.kind)), D::Compact)).width(Length::FillPortion(1)),
                                Node::new(Role::ComboBox, format!("{} {}", rule.name, l.text("Soort regel", "Rule kind"))).value(kind_choices.iter().find(|c| c.kind == rule.kind).map_or("", |c| c.label)),
                            ),
                            Space::new().width(Length::Fill),
                            container(w::text_field(look, "", amount, Some(move |t| go(Event::ClashAmount(k, t))), D::Compact, None)).width(64),
                            w::secondary(look, if rule.kind == ClashKind::Sight { "m" } else { "mm" }),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        // room to work at a device: before or behind it, or both
                        if rule.kind == ClashKind::Free {
                            let label = l.text("Vrij aan voor- én achterkant (anders één van beide)", "Free before and behind (else one of the two)");
                            named(w::checkbox(look, label, rule.both_sides, Some(move |on| go(Event::ClashBothSides(k, on)))), Node::new(Role::CheckBox, format!("{} {label}", rule.name)).checked(rule.both_sides))
                        } else {
                            Element::from(Space::new())
                        },
                        named(
                            w::checkbox(look, l.text("Alleen tussen modellen", "Only between models"), rule.between_models, Some(move |on| go(Event::ClashBetween(k, on)))),
                            Node::new(Role::CheckBox, format!("{} {}", rule.name, l.text("Alleen tussen modellen", "Only between models"))).checked(rule.between_models),
                        ),
                        row![
                            w::secondary(look, l.text("Bouwlagen", "Storeys")).width(96),
                            container(w::text_field(look, l.text("alle; bijv. 00*, 01*", "all; e.g. 00*, 01*"), &rule.storeys, Some(move |t| go(Event::ClashStoreys(k, t))), D::Compact, None)).width(Length::Fill),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        row![
                            w::secondary(look, l.text("Eigenschap", "Property")).width(96),
                            container(w::text_field(look, l.text("naam, bijv. LoadBearing", "name, e.g. LoadBearing"), &rule.property, Some(move |t| go(Event::ClashProperty(k, t))), D::Compact, None)).width(Length::FillPortion(3)),
                            container(w::text_field(look, l.text("waarde, * voor iets", "value, * for any"), &rule.value, Some(move |t| go(Event::ClashValue(k, t))), D::Compact, None)).width(Length::FillPortion(2)),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        row![
                            w::secondary(look, l.text("Te zien", "To be seen")).width(96),
                            container(w::text_field(look, "*exit*, *vlucht*", &rule.sight_names, (rule.kind == ClashKind::Sight).then_some(move |t| go(Event::ClashSightNames(k, t))), D::Compact, None)).width(Length::FillPortion(3)),
                            container(w::text_field(look, "%", state.sight_shares.get(k).map(String::as_str).unwrap_or(""), (rule.kind == ClashKind::Sight).then_some(move |t| go(Event::ClashSightShare(k, t))), D::Compact, None)).width(Length::FillPortion(1)),
                            w::secondary(look, l.text("% zonder zicht", "% out of sight")),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        row![
                            w::secondary(look, l.text("Behalve", "Except")).width(96),
                            container(w::text_field(look, "class:IfcWall* & !name:*buiten*; layer:Temp*", &rule.except, Some(move |t| go(Event::ClashExcept(k, t))), D::Compact, None)).width(Length::Fill),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        row![
                            w::secondary(look, l.text("Uitkomst van", "Found by")).width(96),
                            container(w::text_field(look, l.text("eerste zijde: eerdere test", "first side: earlier test"), &rule.a.found_by, Some(move |t| go(Event::ClashFoundBy(k, true, t))), D::Compact, None)).width(Length::FillPortion(1)),
                            container(w::text_field(look, l.text("tweede zijde: eerdere test", "second side: earlier test"), &rule.b.found_by, Some(move |t| go(Event::ClashFoundBy(k, false, t))), D::Compact, None)).width(Length::FillPortion(1)),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        {
                            // a measure test: what is measured, and the bounds it keeps to
                            let measuring = matches!(rule.kind, ClashKind::Measure | ClashKind::Must);
                            let counting = rule.kind == ClashKind::Must;
                            let measure = |label: &'static str, which: Measure| {
                                let active = rule.measure == which;
                                named(button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press_maybe(measuring.then(|| go(Event::ClashMeasure(k, which)))), Node::new(Role::ToggleButton, format!("{} {}", rule.name, label)).selected(active))
                            };
                            let bound = |max: bool| state.bounds.get(k).map(|b| b[max as usize].as_str()).unwrap_or("");
                            column![
                                row![
                                    w::secondary(look, l.text("Maat", "Measure")).width(96),
                                    measure(l.text("Inhoud", "Volume"), Measure::Volume),
                                    measure(l.text("Oppervlak", "Area"), Measure::Area),
                                    measure(l.text("Hoogte", "Height"), Measure::Height),
                                    named(button(text(l.text("Oriëntatie", "Orientation")).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(rule.measure == Measure::Orientation, s)).on_press_maybe((!counting && measuring).then(|| go(Event::ClashMeasure(k, Measure::Orientation)))), Node::new(Role::ToggleButton, format!("{} {}", rule.name, l.text("Oriëntatie", "Orientation"))).selected(rule.measure == Measure::Orientation)),
                                    named(button(text(l.text("Aantal", "Count")).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(rule.measure == Measure::Count, s)).on_press_maybe(counting.then(|| go(Event::ClashMeasure(k, Measure::Count)))), Node::new(Role::ToggleButton, format!("{} {}", rule.name, l.text("Aantal", "Count"))).selected(rule.measure == Measure::Count)),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                                row![
                                    w::secondary(look, l.text("Grenzen", "Bounds")).width(96),
                                    container(w::text_field(look, l.text("minstens", "at least"), bound(false), measuring.then_some(move |t| go(Event::ClashBound(k, false, t))), D::Compact, None)).width(Length::FillPortion(1)),
                                    container(w::text_field(look, l.text("hooguit", "at most"), bound(true), measuring.then_some(move |t| go(Event::ClashBound(k, true, t))), D::Compact, None)).width(Length::FillPortion(1)),
                                    w::secondary(look, rule.measure.unit()),
                                ]
                                .spacing(4)
                                .align_y(Alignment::Center),
                                // what the two numbers of an orientation say, only where it is measured
                                if measuring && rule.measure == Measure::Orientation {
                                    Element::from(w::secondary(look, l.text("Graden vanaf het noorden (Y), met de klok mee, van … tot …; 315 tot 45 gaat door het noorden. De kant die van het midden van het gebouw af kijkt telt.", "Degrees from north (Y), clockwise, from … to …; 315 to 45 goes through north. The side that looks away from the middle of the building counts.")))
                                } else {
                                    Element::from(Space::new())
                                },
                            ]
                            .spacing(2)
                        },
                        row![
                            w::secondary(look, l.text("In wanden", "In walls")).width(96),
                            container(w::text_field(look, l.text("alle; bijv. *sandwich*", "all; e.g. *sandwich*"), &rule.frame_walls, (rule.kind == ClashKind::Frame).then_some(move |t| go(Event::ClashFrameWalls(k, t))), D::Compact, None)).width(Length::Fill),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                        row![
                            w::secondary(look, l.text("Per typepaar", "Per pair of types")).width(96),
                            container(w::text_field(look, "IfcPipe* x IfcWall* = 25; …", &rule.pair_tolerances, Some(move |t| go(Event::ClashPairs(k, t))), D::Compact, None)).width(Length::Fill),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(3),
                );
            }
        }
        if open {
            list = list.push(w::divider(look)).push(self.collab_matrix(look, l)).push(w::divider(look));
            let bad = !state.clash_limit.1.trim().parse::<usize>().is_ok_and(|n| CLASH_LIMITS.contains(&n));
            list = list.push(
                row![
                    w::secondary(look, l.text("Bewaar per zoekactie hooguit", "Keep of a run at most")),
                    container(w::text_field(look, l.text("aantal", "number"), &state.clash_limit.1, Some(|t| go(Event::ClashLimit(t))), D::Compact, bad.then_some(l.text("1 tot 200000", "1 to 200000")))).width(84),
                    w::secondary(look, l.text("clashes", "clashes")),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        list = list.push(
            row![
                w::button(look, l.text("Clashes zoeken", "Find clashes"), K::Primary, D::Compact, None, (!state.running).then(|| go(Event::Clash))),
                w::button(look, l.text("Nieuwe test", "New test"), K::Secondary, D::Compact, None, Some(go(Event::AddClashRule))),
                w::button(look, l.text("Selectie clashen", "Clash selection"), K::Secondary, D::Compact, None, (!state.running && self.sel.items().iter().any(|i| matches!(i, Pickable::Element(_)))).then(|| go(Event::ClashSelection))),
            ]
            .spacing(6)
            .wrap(),
        );
        if state.clashes.is_empty() {
            return list.push(w::secondary(look, l.text("Geen clashes gevonden, of nog niet gezocht.", "No clashes found, or not looked for yet."))).into();
        }
        let place = state.clash.map_or(String::new(), |k| format!("{} / ", k + 1));
        list = list.push(w::divider(look)).push(
            row![
                w::icon_button(look, crate::b2::small("page.previous"), 16.0, false, l.text("Vorige clash", "Previous clash"), Some(go(Event::Step(-1)))),
                w::icon_button(look, crate::b2::small("page.next"), 16.0, false, l.text("Volgende clash", "Next clash"), Some(go(Event::Step(1)))),
                w::secondary(look, format!("{place}{} {}", state.clashes.len(), l.text("clashes", "clashes"))).width(Length::Fill),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
        // the clash picked, seen here without looking for it in the list: what it looks like,
        // its two elements in the colours the view draws them in, and what is thought of it
        if let Some((k, clash)) = state.clash.and_then(|k| Some((k, state.clashes.get(k)?))) {
            let dot = |c: [u8; 3]| {
                container(Space::new().width(9).height(9)).style(move |_| container::Style {
                    background: Some(iced::Color::from_rgb8(c[0], c[1], c[2]).into()),
                    border: iced::Border { radius: 4.5.into(), ..iced::Border::default() },
                    ..container::Style::default()
                })
            };
            let mut card = column![].spacing(6);
            if let Some(tile) = state.clash_tiles.get(&clash.key) {
                card = card.push(iced::widget::image(tile.clone()).width(Length::Fill).height(150).content_fit(iced::ContentFit::Contain));
            }
            card = card
                .push(row![dot([214, 40, 40]), w::body(look, clash.a_name.clone())].spacing(6).align_y(Alignment::Center))
                .push(row![dot([30, 100, 220]), w::body(look, clash.b_name.clone())].spacing(6).align_y(Alignment::Center));
            let decide = |label: &'static str, d: Decision| {
                let active = clash.decision == d;
                w::button(look, label, if active { K::Primary } else { K::Secondary }, D::Compact, None, Some(go(Event::Decide(k, if active { Decision::Open } else { d }))))
            };
            card = card.push(
                row![
                    decide(l.text("Akkoord", "Accept"), Decision::Accepted),
                    decide(l.text("Afwijzen", "Reject"), Decision::Rejected),
                    w::button(look, l.text("Issue maken", "Make issue"), K::Secondary, D::Compact, None, Some(go(Event::IssueFromClash(k)))),
                ]
                .spacing(4)
                .wrap(),
            );
            let whom = state.team.iter().find(|c| c.1 == clash.assigned).cloned();
            card = card
                .push(w::property_row(look, l.text("Voor", "For"), w::select_named(look, l.text("Voor", "For"), &state.team, whom, move |c: Choice| go(Event::ClashFor(k, c)), D::Compact)))
                .push(w::text_field(look, l.text("Opmerking", "Remark"), &clash.note, Some(move |t: String| go(Event::ClashNote(k, t))), D::Compact, None));
            list = list.push(container(card).padding(8).width(Length::Fill).style(move |_| site::card_style(look, true)));
        }
        list = list.push(
            row![
                w::button(look, l.text("Issues maken", "Make issues"), K::Secondary, D::Compact, None, Some(go(Event::IssuesFromClashes))),
                w::button(look, "PDF", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Pdf)))),
                w::button(look, "Excel", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::Xlsx)))),
                w::button(look, "CSV", K::Quiet, D::Compact, None, Some(go(Event::Export(Report::ClashesCsv)))),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
        // against the run before: what is new, what stayed, what is solved; and the runs so far
        if state.compared {
            let new = state.clashes.iter().filter(|c| c.fresh).count();
            list = list.push(
                row![
                    site::chip(look, &format!("{new} {}", l.text("nieuw", "new")), Some(if new > 0 { Tone::Error } else { Tone::Success })),
                    site::chip(look, &format!("{} {}", state.clashes.len() - new, l.text("gebleven", "stayed")), None),
                    site::chip(look, &format!("{} {}", state.resolved.len(), l.text("opgelost", "solved")), Some(Tone::Success)),
                ]
                .spacing(4)
                .wrap(),
            );
        }
        let runs = state.rules().map(|r| r.clash_runs.as_slice()).unwrap_or(&[]);
        if let Some(run) = runs.last() {
            let mut about = column![w::secondary(look, format!("{} {}", l.text("Run van", "Run of"), run.date))].spacing(1);
            for (name, written) in run.models.iter().take(12) {
                about = about.push(w::secondary(look, if written.is_empty() { name.clone() } else { format!("{name} · {written}") }));
            }
            if run.models.len() > 12 {
                about = about.push(w::secondary(look, format!("+ {}", run.models.len() - 12)));
            }
            list = list.push(about);
        }
        if runs.len() > 1 {
            // the last runs as bars of how many clashes are open, the latest at the right
            let last: Vec<&crate::collab::rules::ClashRun> = runs.iter().rev().take(12).rev().collect();
            let most = last.iter().map(|r| r.open).max().unwrap_or(1).max(1) as f32;
            let mut bars = row![].spacing(3).align_y(Alignment::End).height(36);
            for r in &last {
                let h = (r.open as f32 / most * 30.0).max(2.0);
                let fill = if std::ptr::eq(*r, *last.last().unwrap_or(r)) { p.accent } else { p.text_muted };
                bars = bars.push(named(
                    container(Space::new().width(10).height(h)).style(move |_| container::Style { background: Some(iced::Background::Color(fill)), ..Default::default() }),
                    Node::new(Role::Label, format!("{}: {} {}", r.date, r.open, l.text("open", "open"))),
                ));
            }
            let (first, latest) = (last[0], last[last.len() - 1]);
            list = list.push(row![bars, w::secondary(look, format!("{} {} · {} → {} {}", last.len(), l.text("runs", "runs"), first.open, latest.open, l.text("open", "open")))].spacing(8).align_y(Alignment::End));
            // per test: how many were open at the first of these runs that knew it, and now
            for (name, now) in &latest.per_test {
                let Some(then) = last.iter().find_map(|r| r.per_test.iter().find(|(n, _)| n == name).map(|(_, open)| *open)) else { continue };
                let tone = match now.cmp(&then) {
                    std::cmp::Ordering::Less => Some(Tone::Success),
                    std::cmp::Ordering::Greater => Some(Tone::Error),
                    std::cmp::Ordering::Equal => None,
                };
                list = list.push(row![w::secondary(look, name.clone()).width(Length::Fill), site::chip(look, &format!("{then} → {now}"), tone)].spacing(6).align_y(Alignment::Center));
            }
            for (name, then) in last.iter().flat_map(|r| r.per_test.iter()).filter(|(n, _)| !latest.per_test.iter().any(|(m, _)| m == n)).fold(Vec::<(&String, usize)>::new(), |mut seen, (n, open)| {
                if !seen.iter().any(|(m, _)| *m == n) {
                    seen.push((n, *open));
                }
                seen
            }) {
                list = list.push(row![w::secondary(look, name.clone()).width(Length::Fill), site::chip(look, &format!("{then} → 0"), Some(Tone::Success))].spacing(6).align_y(Alignment::Center));
            }
        }
        if let Some(rules) = state.rules() {
            list = list.push(w::checkbox(look, l.text("Opnieuw zoeken als een model verandert", "Find again when a model changes"), rules.auto_rerun, Some(|on| go(Event::AutoRerun(on)))));
        }
        let grouped = state.groupings.iter().find(|c| c.0 == state.grouping).cloned();
        let accepted = state.clashes.iter().filter(|c| c.decision == Decision::Accepted).count();
        let mut options = row![container(w::select_named(look, l.text("Clashes groeperen", "Group clashes"), &state.groupings, grouped, |c| go(Event::GroupBy(c)), D::Compact)).width(150)].spacing(8).align_y(Alignment::Center);
        if state.grouping == Grouping::Property {
            options = options.push(container(w::text_field(look, l.text("eigenschap, bijv. Systeem", "property, e.g. System"), &state.group_property, Some(|t| go(Event::GroupProperty(t))), D::Compact, None)).width(150));
        }
        if accepted > 0 {
            options = options.push(w::checkbox(look, l.text("Geaccepteerde tonen", "Show accepted"), state.show_accepted, Some(|on| go(Event::ShowAccepted(on)))));
        }
        list = list.push(options).push(self.class_filter_field(look, l));
        let filter = self.class_filter();
        let in_class = |c: &ClashRow| filter.as_ref().is_none_or(|ids| ids.contains(&c.a) || ids.contains(&c.b));
        // how a clash is said: how far, or that it lies inside, or that it is one element twice
        let says = |clash: &ClashRow| -> (String, Tone) {
            let mm = (clash.distance * 1000.0).round();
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
                Kind::Measured(m) => (format!("{} {}", crate::collab::measure::measure_name(m, l == Language::Dutch), crate::collab::measure::value_text(m, clash.distance)), Tone::Error),
                Kind::Counted(m) => (format!("{} {}", crate::collab::measure::measure_name(m, l == Language::Dutch), crate::collab::measure::value_text(m, clash.distance)), Tone::Error),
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
        };
        let clash_row = |k: usize, indent: f32| -> Element<'a, Message> {
            let clash = &state.clashes[k];
            let picked = state.clash == Some(k);
            let (what, tone) = says(clash);
            let tile = state.clash_tiles.get(&clash.key);
            let mut line = row![].spacing(6).align_y(Alignment::Center);
            // what it looks like, small, once it was looked at
            if let Some(tile) = tile.filter(|_| !picked) {
                line = line.push(iced::widget::image(tile.clone()).width(56).height(42).content_fit(iced::ContentFit::Cover));
            }
            let line = line.push(column![w::body(look, clash.a_name.clone()), w::secondary(look, format!("× {}", clash.b_name))].spacing(1).width(Length::Fill)).push(site::chip(look, &what, Some(tone)));
            let mut out = column![named(button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| p.ribbon_button(picked, st)).on_press(go(Event::PickClash(k))), Node::new(Role::Row, format!("{} {}: {} × {}", l.text("Clash", "Clash"), k + 1, clash.a_name, clash.b_name)).selected(picked).value(clash.decision.key()))].spacing(4);
            if picked {
                let decide = |label: &'static str, d: Decision| {
                    let active = clash.decision == d;
                    named(button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press(go(Event::Decide(k, if active { Decision::Open } else { d }))), Node::new(Role::ToggleButton, label).selected(active))
                };
                out = out.push(
                    container(
                        row![
                            w::button(look, l.text("Issue maken", "Make issue"), K::Secondary, D::Compact, None, Some(go(Event::IssueFromClash(k)))),
                            decide(l.text("Akkoord", "Accept"), Decision::Accepted),
                            decide(l.text("Afwijzen", "Reject"), Decision::Rejected),
                            w::button(look, l.text("Doorsnede", "Section"), K::Quiet, D::Compact, None, Some(go(Event::SectionAround))),
                        ]
                        .spacing(4)
                        .wrap(),
                    )
                    .padding(iced::Padding { left: 8.0, ..iced::Padding::ZERO }),
                );
            }
            container(out).padding(iced::Padding { left: indent, ..iced::Padding::ZERO }).into()
        };
        let hidden = |k: usize| (!state.show_accepted && state.clashes[k].decision == Decision::Accepted && state.clash != Some(k)) || !in_class(&state.clashes[k]);
        let groups = self.collab_groups();
        let (mut rule, mut shown, mut covered): (Option<&str>, usize, usize) = (None, 0, 0);
        for group in &groups {
            if shown >= SHOWN {
                break;
            }
            covered += group.len();
            let first = &state.clashes[group[0]];
            // the clashes of one test under its name
            if rule != Some(first.rule.as_str()) {
                rule = Some(first.rule.as_str());
                let of_rule = state.clashes.iter().filter(|c| c.rule == first.rule && in_class(c)).count();
                if of_rule > 0 {
                    list = list.push(w::heading(look, format!("{} · {of_rule}", first.rule), 13.0));
                }
            }
            let visible: Vec<usize> = group.iter().copied().filter(|&k| !hidden(k)).collect();
            if visible.is_empty() {
                continue;
            }
            if group.len() == 1 {
                list = list.push(clash_row(group[0], 0.0));
                shown += 1;
                continue;
            }
            // a group: what it shares, how many, the worst of them; open, its clashes under it
            let g = first.group;
            let open = state.open_group == Some(g);
            let rows: Vec<&ClashRow> = group.iter().map(|&k| &state.clashes[k]).collect();
            let shared = group_title(&rows);
            let (words, priority) = self.clash_words(&rows, l);
            let title = words.unwrap_or_else(|| shared.clone());
            let undecided = rows.iter().filter(|c| c.decision == Decision::Open).count();
            let worst = rows.iter().filter(|c| c.decision != Decision::Accepted).max_by(|x, y| x.reach.cmp(&y.reach).then(x.distance.total_cmp(&y.distance))).copied().unwrap_or(first);
            let (what, tone) = if undecided == 0 && rows.iter().all(|c| c.decision == Decision::Accepted) { (l.text("akkoord", "accepted").to_string(), Tone::Success) } else { says(worst) };
            let count = format!(
                "{}{} {}{} · {}",
                // the element they share, cut short: its full name is in the clashes under it
                if title == shared { String::new() } else { format!("{} · ", if shared.chars().count() > 34 { shared.chars().take(33).collect::<String>() + "…" } else { shared.clone() }) },
                rows.len(),
                l.text("clashes", "clashes"),
                if undecided < rows.len() { format!(" · {undecided} {}", l.text("open", "open")) } else { String::new() },
                priority.word(l)
            );
            let line = row![
                text(if open { "▾" } else { "▸" }).size(12).color(p.text_secondary),
                column![w::body(look, if title.chars().count() > 44 { title.chars().take(43).collect::<String>() + "…" } else { title.clone() }), w::secondary(look, count)].spacing(1).width(Length::Fill),
                site::chip(look, &what, Some(tone)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            let picked = open && state.clash.is_none();
            list = list.push(named(
                button(line).width(Length::Fill).padding([4, 6]).style(move |_, st| p.ribbon_button(picked, st)).on_press(go(Event::PickGroup(g))),
                Node::new(Role::Row, format!("{} {title}: {} {}", l.text("Groep", "Group"), rows.len(), l.text("clashes", "clashes"))).selected(open),
            ));
            shown += 1;
            if open {
                let all = |d: Decision| rows.iter().all(|c| c.decision == d);
                let decide = |label: &'static str, d: Decision| {
                    let active = all(d);
                    named(button(text(label).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(active, s)).on_press(go(Event::DecideGroup(g, if active { Decision::Open } else { d }))), Node::new(Role::ToggleButton, format!("{label} ({})", l.text("groep", "group"))).selected(active))
                };
                list = list.push(
                    container(
                        row![
                            w::button(look, l.text("Eén issue", "One issue"), K::Secondary, D::Compact, None, Some(go(Event::IssueFromGroup(g)))),
                            decide(l.text("Alle akkoord", "Accept all"), Decision::Accepted),
                            decide(l.text("Alle afwijzen", "Reject all"), Decision::Rejected),
                            w::button(look, l.text("Doorsnede", "Section"), K::Quiet, D::Compact, None, Some(go(Event::SectionAround))),
                        ]
                        .spacing(4)
                        .wrap(),
                    )
                    .padding(iced::Padding { left: 16.0, ..iced::Padding::ZERO }),
                );
                // whom the group is for and what is said of it, for all its clashes at once; with
                // differing answers within it the fields stay empty until one is given
                let assigned: &str = rows.first().map(|r| r.assigned.as_str()).filter(|v| rows.iter().all(|r| r.assigned == *v)).unwrap_or("");
                let note: &str = rows.first().map(|r| r.note.as_str()).filter(|v| rows.iter().all(|r| r.note == *v)).unwrap_or("");
                let whom = state.team.iter().find(|c| !assigned.is_empty() && c.1 == assigned).cloned();
                list = list.push(
                    container(
                        column![
                            w::property_row(look, l.text("Groep voor", "Group for"), w::select(look, &state.team, whom, move |c: Choice| go(Event::GroupFor(g, c)), D::Compact)),
                            w::text_field(look, l.text("Opmerking bij de groep", "Remark on the group"), note, Some(move |t: String| go(Event::GroupNote(g, t))), D::Compact, None),
                        ]
                        .spacing(4),
                    )
                    .padding(iced::Padding { left: 16.0, ..iced::Padding::ZERO }),
                );
                for &k in &visible {
                    list = list.push(clash_row(k, 16.0));
                    shown += 1;
                }
            }
        }
        if covered < state.clashes.len() {
            list = list.push(w::secondary(look, format!("+ {} {}", state.clashes.len() - covered, l.text("meer, zie het CSV-bestand", "more, see the CSV file"))));
        }
        // what the run before had and this one no longer finds
        if !state.resolved.is_empty() {
            let open = state.show_resolved;
            let fold = row![text(if open { "▾" } else { "▸" }).size(12).color(p.text_secondary), w::heading(look, format!("{} · {}", l.text("Opgelost sinds de vorige run", "Solved since the run before"), state.resolved.len()), 13.0)].spacing(6).align_y(Alignment::Center);
            list = list.push(w::divider(look)).push(named(button(fold).width(Length::Fill).padding([3, 0]).style(move |_, s| p.row_button(s)).on_press(go(Event::ShowResolved(!open))), Node::new(Role::Button, l.text("Opgelost sinds de vorige run", "Solved since the run before")).value(if open { "open" } else { "closed" })));
            if open {
                for memo in state.resolved.iter().take(SHOWN) {
                    list = list.push(row![column![w::body(look, memo.a.clone()), w::secondary(look, format!("× {}", memo.b))].spacing(1).width(Length::Fill), site::chip(look, l.text("opgelost", "solved"), Some(Tone::Success))].spacing(6).align_y(Alignment::Center));
                }
            }
        }
        list.into()
    }

    /// The matrix of the rule set: its disciplines, each with what it takes, and which of them
    /// are tested against which, one tick for each pair.
    fn collab_matrix<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let Some(rules) = state.rules() else { return column![].into() };
        let mut out = column![w::heading(look, l.text("Disciplinematrix", "Discipline matrix"), 13.0)].spacing(4);
        for (k, d) in rules.disciplines.iter().enumerate() {
            let picked = state.sides.iter().find(|s| s.selector == d.take).cloned();
            let mut side = column![container(w::select_named(look, l.text("Discipline", "Discipline"), &state.sides, picked.clone(), move |s: Side| go(Event::DisciplineSide(k, s)), D::Compact)).width(Length::Fill)].spacing(1).width(Length::FillPortion(3));
            if picked.is_none() {
                side = side.push(w::secondary(look, d.take.summary(l.text("alles", "everything"))));
            }
            out = out.push(
                row![
                    container(w::text_field(look, l.text("Naam", "Name"), &d.name, Some(move |t: String| go(Event::DisciplineName(k, t))), D::Compact, None)).width(Length::FillPortion(2)),
                    side,
                    w::button(look, l.text("Weg", "Remove"), K::Quiet, D::Compact, None, Some(go(Event::RemoveDiscipline(k)))),
                ]
                .spacing(4)
                .align_y(Alignment::Start),
            );
        }
        // the pairs: each pair once, in the row of the discipline that comes later
        if !rules.disciplines.is_empty() {
            // the rows by name and number, the columns by number: names would not fit above;
            // a column is picked by its number to move it or change its width
            let p = self.theme.palette();
            let layout = rules.matrix_layout();
            let mut head = row![Space::new().width(Length::Fill)].spacing(super::grip::COLUMN_GAP);
            for (at, &(k, width)) in layout.iter().enumerate() {
                let picked = state.matrix_column == Some(k);
                let label = format!("{} {}", l.text("Kolom", "Column"), rules.disciplines[k].name);
                let pick = named(
                    button(container(text((k + 1).to_string()).size(12)).width(Length::Fill).center_x(Length::Fill)).width(width).padding([2, 0]).style(move |_, s| p.ribbon_button(picked, s)).on_press(go(Event::MatrixColumnPick(if picked { None } else { Some(k) }))),
                    Node::new(Role::ToggleButton, label).selected(picked),
                );
                // dragged it goes to another place, by its edge to another width
                let drag = iced::widget::canvas(super::grip::ColumnHead { column: k, at, widths: layout.iter().map(|c| c.1).collect() }).width(Length::Fill).height(Length::Fill);
                head = head.push(iced::widget::stack![pick, drag]);
            }
            let mut grid = column![head].spacing(4);
            for (i, a) in rules.disciplines.iter().enumerate() {
                let mut line = row![container(w::body(look, format!("{} {}", i + 1, a.name))).width(Length::Fill)].spacing(2).align_y(Alignment::Center);
                for &(j, cell) in &layout {
                    if !rules.matrix_cell_shown(i, j) {
                        line = line.push(Space::new().width(cell));
                        continue;
                    }
                    let b = &rules.disciplines[j];
                    let on = rules.in_matrix(&a.name, &b.name);
                    line = line.push(named(
                        container(w::checkbox(look, "", on, Some(move |_| go(Event::MatrixCell(i, j))))).width(cell).center_x(cell),
                        Node::new(Role::CheckBox, format!("{} × {}", a.name, b.name)).checked(on),
                    ));
                }
                grid = grid.push(line);
            }
            out = out.push(grid);
            if let Some(k) = state.matrix_column.filter(|&k| k < rules.disciplines.len()) {
                out = out.push(
                    row![
                        w::secondary(look, format!("{} {}", l.text("Kolom", "Column"), rules.disciplines[k].name)),
                        Space::new().width(Length::Fill),
                        w::button(look, l.text("Naar links", "Move left"), K::Quiet, D::Compact, None, Some(go(Event::MatrixColumnMove(-1)))),
                        w::button(look, l.text("Naar rechts", "Move right"), K::Quiet, D::Compact, None, Some(go(Event::MatrixColumnMove(1)))),
                        w::secondary(look, l.text("Breedte", "Width")),
                        container(w::text_field(look, "px", &state.matrix_column_width, Some(|t: String| go(Event::MatrixColumnWidth(t))), D::Compact, None)).width(64),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                );
            }
        }
        out = out.push(
            row![
                w::button(look, l.text("Discipline toevoegen", "Add discipline"), K::Secondary, D::Compact, None, Some(go(Event::AddDiscipline))),
                Space::new().width(Length::Fill),
                w::secondary(look, l.text("Tolerantie", "Tolerance")),
                container(w::text_field(look, "mm", &state.matrix_amount, Some(|t: String| go(Event::MatrixAmount(t))), D::Compact, None)).width(64),
                w::secondary(look, "mm"),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
        out.push(named(
            w::checkbox(look, l.text("Matrix alleen tussen modellen", "Matrix only between models"), rules.matrix_between_models, Some(|on| go(Event::MatrixBetween(on)))),
            Node::new(Role::CheckBox, l.text("Matrix alleen tussen modellen", "Matrix only between models")).checked(rules.matrix_between_models),
        ))
        .into()
    }

    /// Two versions of a model compared: which, and what was added, removed and changed.
    fn collab_compare<'a>(&'a self, look: Look, l: Language) -> Element<'a, Message> {
        let state = &self.collab;
        let p = self.theme.palette();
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
        summary = summary.push(site::chip(look, &format!("{} {}", c.added.len(), l.text("toegevoegd", "added")), Some(Tone::Success)));
        summary = summary.push(site::chip(look, &format!("{} {}", c.removed.len(), l.text("verwijderd", "removed")), Some(Tone::Error)));
        summary = summary.push(site::chip(look, &format!("{} {}", c.changed.len(), l.text("gewijzigd", "changed")), Some(Tone::Warning)));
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
                list = list.push(named(button(line).width(Length::Fill).padding([3, 6]).style(move |_, s| p.ribbon_button(false, s)).on_press(go(Event::ComparePick(kind, k))), Node::new(Role::Row, format!("{}: {name}", l.text("Element", "Element")))));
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
}

/// A kind of clash rule as the pick list shows it.
#[derive(Clone, Copy, PartialEq)]
struct KindChoice {
    kind: ClashKind,
    label: &'static str,
}

impl std::fmt::Display for KindChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

const KIND_CHOICES_NL: [KindChoice; 8] = [
    KindChoice { kind: ClashKind::Hard, label: "Doorsnijding" },
    KindChoice { kind: ClashKind::Clearance, label: "Vrije ruimte" },
    KindChoice { kind: ClashKind::Sight, label: "Zichtlijn" },
    KindChoice { kind: ClashKind::Frame, label: "Kozijnstaal" },
    KindChoice { kind: ClashKind::Above, label: "Erboven" },
    KindChoice { kind: ClashKind::Free, label: "Werkruimte" },
    KindChoice { kind: ClashKind::Measure, label: "Maat" },
    KindChoice { kind: ClashKind::Must, label: "Moet" },
];

const KIND_CHOICES_EN: [KindChoice; 8] = [
    KindChoice { kind: ClashKind::Hard, label: "Crossing" },
    KindChoice { kind: ClashKind::Clearance, label: "Clearance" },
    KindChoice { kind: ClashKind::Sight, label: "Sight line" },
    KindChoice { kind: ClashKind::Frame, label: "Frame steel" },
    KindChoice { kind: ClashKind::Above, label: "Above" },
    KindChoice { kind: ClashKind::Free, label: "Room to work" },
    KindChoice { kind: ClashKind::Measure, label: "Measure" },
    KindChoice { kind: ClashKind::Must, label: "Must" },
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
