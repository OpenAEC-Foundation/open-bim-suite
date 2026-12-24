use crate::ext::validator::*;
use super::*;

#[easy_ext::ext(ValidatorUpdateExt)]
pub impl App {
    fn collab_update(&mut self, event: Event) -> Task<Message> {
        if let Event::Package(action) = event {
            return self.package_action(action);
        }
        let looked = matches!(event, Event::Tab(Tab::Issues | Tab::Clashes));
        self.collab.refresh();
        if let Event::ClashAmount(k, typed) = &event {
            if let Some(kept) = self.collab.amounts.get_mut(*k) {
                *kept = typed.clone();
            }
        }
        if let Event::ClashSightShare(k, typed) = &event {
            if let Some(kept) = self.collab.sight_shares.get_mut(*k) {
                *kept = typed.clone();
            }
        }
        if let Event::RoomAmount(k, typed) = &event {
            if let Some(kept) = self.collab.room_amounts.get_mut(*k) {
                *kept = typed.clone();
            }
        }
        if let Event::MatrixAmount(typed) = &event {
            self.collab.matrix_amount = typed.clone();
        }
        let task = self.collab_handle(event);
        self.collab.refresh();
        self.collab_refresh_sides();
        self.inform_refresh();
        // a project shared through a folder: what changed here goes to it, and what the others
        // wrote comes in when the issues or the clashes are looked at
        if self.collab.share_folder.is_some() && !self.collab.running && (self.collab_share_mark() != self.collab.share_seen || looked) {
            self.collab_sync(false);
        }
        task
    }

    fn collab_handle(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        if self.collab.rule_sets.is_empty() {
            self.collab.rule_sets = RuleSet::built_in(l == Language::Dutch);
        }
        // a file dialog answered: its notice goes
        if matches!(event, Event::Opened(..) | Event::SaveSelectionTo(_) | Event::SaveIssuesTo(_) | Event::SendTo(_) | Event::SaveRulesTo(_) | Event::ExportTo(..) | Event::OptimizeTo(_)) && self.collab.dialog_open {
            self.collab.dialog_open = false;
            self.collab.notice = None;
        }
        if self.collab.running && matches!(event, Event::Export(_) | Event::ExportTo(_, Some(_))) {
            self.collab_note(Tone::Info, l.text("Wacht tot de lopende taak klaar is.", "Wait for the current task to finish."));
            return Task::none();
        }
        if matches!(event, Event::Export(Report::Html) | Event::ExportTo(Report::Html, Some(_))) && self.collab.checked.is_empty() {
            self.collab.tab = Tab::Checks;
            self.collab_note(Tone::Info, l.text("Controleer het model voordat je een rapport opslaat.", "Check the model before saving a report."));
            return Task::none();
        }
        let asks = matches!(event, Event::Open(_) | Event::SaveSelection | Event::SaveIssues | Event::Send | Event::SaveRules | Event::Export(_) | Event::Optimize);
        let task = self.collab_dispatch(event);
        // a file dialog asked for: say it is coming until it answers
        if asks {
            self.collab.dialog_open = true;
            self.collab_note(Tone::Info, l.text("Het bestandsvenster wordt geopend; de eerste keer kan dat even duren.", "The file dialog is opening; the first time it can take a moment."));
        }
        task
    }

    fn prepare_check_results(&mut self, checked: &mut Vec<Checked>, rules: &RuleSet) {
        for file in checked.iter_mut() {
            if let Err(error) = &file.report {
                let schema = self.models.get(file.model).map_or("", |entry| &entry.model.format);
                file.report = Ok(Arc::new(partial_report(error, schema, self.collab.language)));
            }
        }
        self.collab.routes = self.shape_checks(checked, rules);
        self.collab.route_shown = None;
        self.collab.finding_page = 0;
        self.collab.finding_group = None;
    }

    fn collab_dispatch(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        if matches!(&event, Event::ModelChecks(_) | Event::Ils(_) | Event::Rooms(_)
            | Event::RoomAmount(..) | Event::RemoveIds(_) | Event::AddInfoRule
            | Event::RemoveInfoRule(_) | Event::InfoRuleOn(..) | Event::InfoRuleField(..))
        {
            self.collab.discard_checks();
        }
        match event {
            Event::Package(action) => return self.package_action(action),
            Event::Tab(tab) => {
                self.collab.tab = tab;
                if tab == Tab::Packages { self.refresh_package_index(); }
            }
            Event::Dismiss => self.collab.notice = None,
            Event::Cancel => {
                if self.collab.report_job.is_some() {
                    self.report_restore();
                    self.collab_note(Tone::Info, l.text("Rapport gestopt.", "Report stopped."));
                    return Task::none();
                }
                if self.collab.checking {
                    self.collab.discard_checks();
                    self.collab_note(Tone::Info, l.text("Controle gestopt.", "Check stopped."));
                    return Task::none();
                }
                self.collab.clashing = false;
                self.collab.cancel.store(true, Ordering::Relaxed);
                self.collab.run += 1;
                self.collab.running = false;
            }
            Event::Open(kind) => {
                let (name, extensions): (&str, &[&str]) = match kind {
                    File::Bcf => ("BCF", &["bcfzip", "bcf"]),
                    File::Ids => ("IDS", &["ids"]),
                    File::Rules => ("Rule set", &["json"]),
                };
                let (name, extensions) = (name.to_string(), extensions.iter().map(|e| e.to_string()).collect::<Vec<_>>());
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter(&name, &extensions), false, move |path| Message::Collab(Event::Opened(kind, path)));
            }
            Event::Opened(_, None) => {}
            Event::Opened(File::Bcf, Some(path)) => match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| Issues::read(&bytes)) {
                Ok(issues) => {
                    self.collab_clear_markup();
                    let before = self.collab.issues.clone();
                    let count = issues.topics.len();
                    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    // who it comes from: the name typed, else who wrote most of it
                    let party = if self.collab.party.trim().is_empty() {
                        most(issues.topics.iter().map(|t| if t.modified_author.is_empty() { t.creation_author.as_str() } else { t.modified_author.as_str() }))
                    } else {
                        self.collab.party.trim().to_string()
                    };
                    let done = if self.collab.issues.topics.is_empty() {
                        self.collab.issues = issues;
                        self.collab.issues_path = Some(path);
                        self.collab.issues_changed = false;
                        self.collab.topic = None;
                        self.collab_note(Tone::Success, format!("{count} {}", l.text("issues geopend", "issues opened")));
                        bim_bcf::issues::Merged { added: count, ..Default::default() }
                    } else {
                        // issues are here already: what the file brings is taken in with them
                        let done = self.collab.issues.merge(issues);
                        self.collab.issues_changed |= done.added + done.updated > 0;
                        self.collab_note(
                            Tone::Success,
                            format!("{file}: {} {}, {} {}, {} {}", done.added, l.text("nieuw", "new"), done.updated, l.text("bijgewerkt", "updated"), done.unchanged, l.text("ongewijzigd", "unchanged")),
                        );
                        done
                    };
                    self.collab.overview = Some(Overview::of(&file, &before, &self.collab.issues));
                    self.collab.exchanges.insert(0, Exchange { incoming: true, file, party, date: bim_bcf::issues::now(), issues: count, added: done.added, updated: done.updated });
                    self.collab.tab = Tab::Issues;
                }
                Err(e) => self.collab_note(Tone::Error, e),
            },
            Event::Opened(File::Ids, Some(path)) => {
                self.collab.tab = Tab::Checks;
                let name = crate::collab::rules::ids_name(&path);
                let info = crate::collab::rules::ids_text(&path).and_then(|xml| bim_validator_core::ids_summary(&xml));
                match info {
                    Err(e) => self.collab_note(Tone::Error, format!("{} · {name} · {e}", l.text("IDS niet geladen", "IDS not loaded"))),
                    Ok((title, count)) => {
                        let duplicate = self.collab.rules().is_some_and(|r| r.ids.contains(&path));
                        if !duplicate {
                            self.collab.discard_checks();
                            if let Some(rules) = self.collab.rules_mut() { rules.ids.push(path); }
                        }
                        let action = if duplicate { l.text("IDS al geladen", "IDS already loaded") } else { l.text("IDS geladen", "IDS loaded") };
                        self.collab_note(Tone::Info, format!("{action} · {title} · {count} {}", l.text("specificaties", "specifications")));
                    }
                }
            }
            Event::Opened(File::Rules, Some(path)) => match RuleSet::read(&path) {
                Ok(set) => {
                    self.collab.discard_checks();
                    self.collab.rule_sets.push(set);
                    self.collab.tab = Tab::Checks;
                    self.collab.rule_set = self.collab.rule_sets.len() - 1;
                    self.collab.classify.picked = 0;
                    self.classes_changed();
                }
                Err(e) => self.collab_note(Tone::Error, e),
            },
            Event::SaveIssues => {
                let at = self.collab.issues_path.clone();
                let make = move || {
                    let dialog = rfd::AsyncFileDialog::new().add_filter("BCF", &["bcfzip"]).set_file_name("issues.bcfzip");
                    match at.as_ref().and_then(|p| Some((p.parent()?, p.file_name()?))) {
                        Some((folder, name)) => dialog.set_directory(folder).set_file_name(name.to_string_lossy()),
                        None => dialog,
                    }
                };
                return ask_file(make, true, |path| Message::Collab(Event::SaveIssuesTo(path)));
            }
            Event::TickIssue(guid, on) => {
                if on {
                    self.collab.ticked.insert(guid);
                } else {
                    self.collab.ticked.remove(&guid);
                }
            }
            Event::TickShown(true) => {
                let shown: Vec<String> = self.collab.issues_listed().into_iter().map(|t| t.guid.clone()).collect();
                self.collab.ticked.extend(shown);
            }
            // the hidden ones too, so that nothing goes along unseen
            Event::TickShown(false) => self.collab.ticked.clear(),
            Event::OrderIssues(order) => self.collab.issue_order = order,
            Event::GroupIssues(by) => self.collab.issue_grouping = by,
            // the issues ticked or the one picked, alone in a file: the project's own file stays as it was
            Event::SaveSelection => {
                let chosen = self.collab.issues_chosen();
                let title = self.collab.issues.topics.iter().find(|t| chosen.first() == Some(&t.guid)).map(|t| t.title.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>()).unwrap_or_default();
                let name = if chosen.len() > 1 { format!("issues-{}.bcf", chosen.len()) } else { format!("issue-{title}.bcf") };
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("BCF", &["bcf", "bcfzip"]).set_file_name(name.clone()), true, |path| Message::Collab(Event::SaveSelectionTo(path)));
            }
            Event::SaveSelectionTo(Some(path)) => {
                let chosen = self.collab.issues_chosen();
                let out = self.collab.issues.only(|t| chosen.contains(&t.guid));
                if out.topics.is_empty() {
                    self.collab_note(Tone::Error, l.text("Vink eerst issues aan of kies er een in de lijst.", "Tick issues or pick one in the list first."));
                } else {
                    match out.write_as(self.collab.bcf3).and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string())) {
                        Ok(()) => self.collab_note(Tone::Success, format!("{} {} ({} issues)", l.text("Opgeslagen:", "Saved:"), path.display(), out.topics.len())),
                        Err(e) => self.collab_note(Tone::Error, e),
                    }
                }
            }
            Event::ChangesClose => self.collab.overview = None,
            Event::Bcf3(on) => self.collab.bcf3 = on,
            Event::Party(name) => self.collab.party = name,
            Event::SendOpen(on) => self.collab.send_open = on,
            Event::Send => {
                let party: String = self.collab.party.trim().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
                let name = format!("issues-{}{}.bcf", if party.is_empty() { String::new() } else { format!("{party}-") }, &bim_bcf::issues::now()[..10]);
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("BCF", &["bcf", "bcfzip"]).set_file_name(name.clone()), true, |path| Message::Collab(Event::SendTo(path)));
            }
            Event::SendTo(Some(path)) => {
                // what was ticked goes as it was ticked, closed or not
                let (open_only, ticked) = (self.collab.send_open, self.collab.issues_ticked());
                let out = self.collab.issues.only(|t| if ticked.is_empty() { !open_only || !closed(&t.status) } else { ticked.contains(&t.guid) });
                match out.write_as(self.collab.bcf3).and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string())) {
                    Ok(()) => {
                        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        self.collab_note(Tone::Success, format!("{} {} ({} issues)", l.text("Verstuurd als", "Sent as"), path.display(), out.topics.len()));
                        self.collab.exchanges.insert(0, Exchange { incoming: false, file, party: self.collab.party.trim().to_string(), date: bim_bcf::issues::now(), issues: out.topics.len(), added: 0, updated: 0 });
                    }
                    Err(e) => self.collab_note(Tone::Error, e),
                }
            }
            Event::SaveIssuesTo(Some(path)) => match self.collab.issues.write_as(self.collab.bcf3).and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string())) {
                Ok(()) => {
                    self.collab_note(Tone::Success, format!("{} {}", l.text("Opgeslagen:", "Saved:"), path.display()));
                    self.collab.issues_path = Some(path);
                    self.collab.issues_changed = false;
                }
                Err(e) => self.collab_note(Tone::Error, e),
            },
            Event::SaveRules => {
                let name = self.collab.rules().map(|r| r.name.clone()).unwrap_or_default();
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("Rule set", &["json"]).set_file_name(format!("{name}.rules.json")), true, |path| Message::Collab(Event::SaveRulesTo(path)));
            }
            Event::SaveRulesTo(Some(path)) => {
                // the decisions on the clashes as they are now go with the file
                self.collab_remember();
                if let Some(Err(e)) = self.collab.rules().map(|r| r.write(&path)) {
                    self.collab_note(Tone::Error, e);
                } else {
                    self.collab_note(Tone::Success, format!("{} {}", l.text("Opgeslagen:", "Saved:"), path.display()));
                }
            }
            Event::SaveIssuesTo(None) | Event::SaveSelectionTo(None) | Event::SendTo(None) | Event::SaveRulesTo(None) | Event::ExportTo(_, None) => {}
            Event::Topic(guid) => {
                self.collab.topic = guid.clone();
                self.collab.labels_text = guid.as_ref().and_then(|g| self.collab.issues.topics.iter().find(|t| &t.guid == g)).map(|t| t.labels.join(", ")).unwrap_or_default();
                self.collab.comment.clear();
                let view = guid.and_then(|g| self.collab.issues.topics.iter().find(|t| t.guid == g)).and_then(|t| t.viewpoints.first().cloned());
                match view {
                    Some(view) => self.collab_show_viewpoint(&view),
                    // another issue, or none: the dimensions of the one before go
                    None => self.collab_clear_markup(),
                }
            }
            Event::Viewpoint(guid, k) => {
                let view = self.collab.issues.topics.iter().find(|t| t.guid == guid).and_then(|t| t.viewpoints.get(k).cloned());
                if let Some(view) = view {
                    self.collab_show_viewpoint(&view);
                }
            }
            Event::NewIssue => {
                let mut topic = Topic::new(l.text("Nieuw issue", "New issue"), &self.collab.author);
                topic.priority = "Normal".into();
                if self.model.is_some() {
                    topic.viewpoints.push(self.collab_viewpoint_now());
                    self.collab.shot_for = Some(topic.guid.clone());
                }
                self.collab.topic = Some(topic.guid.clone());
                self.collab.issues.topics.push(topic);
                self.collab.issues_changed = true;
                self.collab.tab = Tab::Issues;
                if self.collab.shot_for.is_some() {
                    return suite_app::app::window_picture().map(|shot| Message::Collab(Event::Shot(Arc::new(shot))));
                }
            }
            Event::ClashShot(shot) => {
                if self.collab.clash_shots.is_empty() {
                    return Task::none();
                }
                let (guid, rows) = self.collab.clash_shots.remove(0);
                let png = self.viewport_png(&shot);
                let mut now = self.collab_viewpoint_now();
                if let Some(cut) = self.section.filter(|_| self.section_on && rows.len() == 1) {
                    now.clipping_planes.clear();
                    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                        for (point, direction) in [(cut.min, -axis), (cut.max, axis)] {
                            now.clipping_planes.push(ClippingPlane { location: self.collab_to_world(point), direction: direction.as_dvec3().to_array() });
                        }
                    }
                }
                if let Some(view) = self.collab.issues.topics.iter_mut().find(|t| t.guid == guid).and_then(|t| t.viewpoints.first_mut()) {
                    // the viewpoint looks as the picture does
                    view.camera = now.camera;
                    view.clipping_planes = now.clipping_planes;
                    if let Some(png) = png {
                        view.snapshot = Some(("snapshot.png".into(), png));
                    }
                }
                return self.collab_clash_shot_next();
            }
            Event::Shot(shot) => {
                let Some(guid) = self.collab.shot_for.take() else { return Task::none() };
                if let Some(png) = self.viewport_png(&shot) {
                    if let Some(view) = self.collab.issues.topics.iter_mut().find(|t| t.guid == guid).and_then(|t| t.viewpoints.first_mut()) {
                        view.snapshot = Some(("snapshot.png".into(), png));
                    }
                }
            }
            Event::Title(title) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.title = title;
                    topic.touch(&author);
                }
            }
            Event::Description(description) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.description = description;
                    topic.touch(&author);
                }
            }
            Event::Status(status) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.status = status.to_string();
                    topic.touch(&author);
                }
            }
            Event::Priority(priority) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.priority = priority.to_string();
                    topic.touch(&author);
                }
            }
            Event::Assigned(to) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.assigned_to = to;
                    topic.touch(&author);
                }
            }
            Event::Comment(draft) => self.collab.comment = draft,
            Event::User(name) => {
                self.collab.author = name.clone();
                if let (Some(file), false) = (user_file(), name.trim().is_empty()) {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(file, name.trim());
                }
            }
            Event::Due(due) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.due_date = due;
                    topic.touch(&author);
                }
            }
            Event::Labels(labels) => {
                self.collab.labels_text = labels.clone();
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.labels = labels.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                    topic.touch(&author);
                }
            }
            Event::KindOf(kind) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.kind = kind.to_string();
                    topic.touch(&author);
                }
            }
            Event::AssignTo(person) => return self.collab_handle(Event::Assigned(person.1)),
            Event::Decide(k, decision) => {
                if let Some(clash) = self.collab.clashes.get_mut(k) {
                    clash.decision = decision;
                }
            }
            Event::ClashFor(k, person) => {
                if let Some(clash) = self.collab.clashes.get_mut(k) {
                    // picked again, the same person lets it go
                    clash.assigned = if clash.assigned == person.1 { String::new() } else { person.1 };
                }
            }
            Event::ClashNote(k, note) => {
                if let Some(clash) = self.collab.clashes.get_mut(k) {
                    clash.note = note;
                }
            }
            Event::GroupFor(g, person) => {
                // picked again, the same person lets the whole group go
                let same = self.collab.clashes.iter().filter(|c| c.group == g).all(|c| c.assigned == person.1);
                for clash in self.collab.clashes.iter_mut().filter(|c| c.group == g) {
                    clash.assigned = if same { String::new() } else { person.1.clone() };
                }
            }
            Event::GroupNote(g, note) => {
                for clash in self.collab.clashes.iter_mut().filter(|c| c.group == g) {
                    clash.note = note.clone();
                }
            }
            Event::ShowAccepted(on) => self.collab.show_accepted = on,
            // a clash picked: the box around where it clashes, not around its two whole elements
            Event::SectionAround => match self.collab.clash.and_then(|k| self.collab.clashes.get(k).cloned()) {
                Some(row) => {
                    self.collab_look_at_clash(&row);
                }
                _ => return self.update(Message::SectionToSelection),
            },
            Event::CompareOld(c) => self.collab.compare_pair.0 = c.0,
            Event::CompareNew(c) => self.collab.compare_pair.1 = c.0,
            Event::Compare => {
                let (old, new) = self.collab.compare_pair;
                let Some(model) = self.model.clone() else { return Task::none() };
                if self.models.len() < 2 || old == new || old >= self.models.len() || new >= self.models.len() {
                    self.collab_note(Tone::Warning, l.text("Open twee versies van een model (Toevoegen) en kies welke oud en welke nieuw is.", "Open two versions of a model (Add) and choose which is old and which is new."));
                    return Task::none();
                }
                let mut found = compare_models(&model, old as u32, new as u32);
                let name = |k: usize| self.models[k].model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                (found.old, found.new) = (name(old), name(new));
                self.collab.comparison = Some(found);
                self.collab.tab = Tab::Compare;
            }
            Event::ComparePick(list, k) => {
                let id = self.collab.comparison.as_ref().and_then(|c| match list {
                    0 => c.added.get(k).map(|x| x.0),
                    1 => c.removed.get(k).map(|x| x.0),
                    _ => c.changed.get(k).map(|x| x.0),
                });
                if let Some(id) = id {
                    self.collab_go_to([id]);
                }
            }
            Event::ExportIssues => return self.collab_handle(Event::Export(Report::IssuesHtml)),
            Event::Isolate(on) => {
                self.collab.isolate = on;
                // what is selected alone, or everything again
                self.show_all_elements();
                if on {
                    self.isolate_selection();
                    if self.collab.tab == Tab::Checks { self.collab_frame_selection(); }
                } else if self.collab.tab == Tab::Checks && self.has_selection() {
                    let full = self.fitted(self.camera);
                    self.anim = Some((self.camera, full, Instant::now()));
                }
            }
            Event::Step(by) if self.collab.grouping != Grouping::Off && self.collab.clash.is_none() => {
                // through the groups: the one after (or before) the one open
                let groups: Vec<usize> = self.collab_groups().iter().map(|g| self.collab.clashes[g[0]].group).collect();
                if !groups.is_empty() {
                    let at = self.collab.open_group.and_then(|g| groups.iter().position(|x| *x == g));
                    let next = at.map_or(0, |k| (k as i32 + by).rem_euclid(groups.len() as i32) as usize);
                    self.collab.open_group = None;
                    return self.collab_handle(Event::PickGroup(groups[next]));
                }
            }
            Event::Step(by) => {
                let count = self.collab.clashes.len() as i32;
                if count > 0 {
                    let next = self.collab.clash.map_or(0, |k| (k as i32 + by).rem_euclid(count));
                    return self.collab_handle(Event::PickClash(next as usize));
                }
            }
            Event::Search(search) => self.collab.search = search,
            Event::ShowClosed(on) => self.collab.show_closed = on,
            Event::FilterStatus(status) => self.collab.status_filter = status,
            Event::FilterAssignee(who) => self.collab.assignee_filter = who,
            Event::OnlyFailed(on) => self.collab.only_failed = on,
            Event::AddComment => {
                let (author, draft) = (self.collab.author.clone(), std::mem::take(&mut self.collab.comment));
                if draft.trim().is_empty() {
                    return Task::none();
                }
                if let Some(topic) = self.collab_topic_mut() {
                    let at = topic.viewpoints.first().map(|v| v.guid.clone());
                    topic.comment(draft.trim(), &author, at);
                }
            }
            Event::ClearMarkup => self.collab_clear_markup(),
            Event::RemoveTopic => {
                if let Some(guid) = self.collab.topic.take() {
                    self.collab.share_removed.push(guid.clone());
                    if self.collab.server.ready() {
                        self.collab.server_removed.push(guid.clone());
                    }
                    self.collab.ticked.remove(&guid);
                    self.collab.issues.topics.retain(|t| t.guid != guid);
                    self.collab.issues_changed = true;
                    self.collab_clear_markup();
                }
            }
            Event::RuleSet(k) => {
                if k < self.collab.rule_sets.len() {
                    if k != self.collab.rule_set { self.collab.discard_checks(); }
                    self.collab.rule_set = k;
                    self.collab.classify.picked = 0;
                    self.classes_changed();
                }
            }
            Event::ModelChecks(on) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.model_checks = on;
                }
            }
            Event::Ils(on) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.ils = on;
                }
            }
            Event::Rooms(on) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.rooms.on = on;
                }
            }
            Event::RoomAmount(k, typed) => {
                if let (Some(rules), Ok(v)) = (self.collab.rules_mut(), typed.trim().replace(',', ".").parse::<f32>()) {
                    if v.is_finite() && (0.0..=100000.0).contains(&v) {
                        let r = &mut rules.rooms;
                        *[&mut r.room_height, &mut r.door_width, &mut r.door_height, &mut r.escape_distance, &mut r.threshold, &mut r.ramp_run, &mut r.turning_circle, &mut r.door_space, &mut r.compartment_area][k.min(8)] = v;
                    }
                }
            }
            Event::RemoveIds(k) => {
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.ids.len()) {
                    rules.ids.remove(k);
                }
            }
            Event::ShowCheckSettings(show) => self.collab.show_check_settings = show,
            Event::Check => {
                self.collab.tab = Tab::Checks;
                if self.collab.running { return Task::none(); }
                let Some(rules) = self.collab.rules().cloned() else { return Task::none() };
                let files: Vec<(usize, String, PathBuf)> = self
                    .models
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.model.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("ifc")))
                    .map(|(k, e)| (k, e.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.model.path.clone()))
                    .collect();
                self.collab.discard_checks();
                if self.model.is_none() {
                    self.collab_note(Tone::Warning, l.text("Open een model om het te controleren.", "Open a model to check it."));
                    return Task::none();
                }
                if rules.ids.is_empty() && rules.own_ids().is_none() && !rules.model_checks && !rules.ils && !rules.rooms.on {
                    self.collab_note(Tone::Warning, l.text(
                        "Kies een controle, laad een IDS of vul bij een eigen regel de IFC-klasse en eigenschap in.",
                        "Select a check, load an IDS or enter an IFC class and property for a custom rule.",
                    ));
                    return Task::none();
                }
                // a model that is no IFC file is checked as it is drawn: its rooms and the places
                // of its elements; the IDS and the checks of the file itself need the IFC
                if files.is_empty() && !rules.rooms.on && !rules.model_checks {
                    self.collab_note(Tone::Warning, l.text("Open een IFC-model voor deze controles: ze lezen het IFC-bestand zelf.", "Open an IFC model for these checks: they read the IFC file itself."));
                    return Task::none();
                }
                self.collab.cancel = Arc::new(AtomicBool::new(false));
                self.collab.run += 1;
                self.collab.running = true;
                self.collab_keep_checked();
                self.collab.checked.clear();
                self.collab.open_spec = None;
                self.collab.checking = true;
                self.collab.notice = None;
                let (run, cancel) = (self.collab.run, self.collab.cancel.clone());
                return job(move || {
                    Event::Checked(run, check_files(files, &rules, &cancel))
                });
            }
            Event::Checked(run, mut checked) => {
                if run == self.collab.run {
                    self.collab.running = false;
                    self.collab.checking = false;
                    // the checks that need the rooms' shapes, on the model as it is drawn
                    if let Some(rules) = self.collab.rules().cloned() {
                        self.prepare_check_results(&mut checked, &rules);
                    }
                    if checked.is_empty() {
                        self.collab_note(Tone::Warning, l.text("Geen controleerbare modellen. Open een IFC-bestand.", "No models to check. Open an IFC file."));
                    }
                    self.collab.show_check_settings = checked.is_empty();
                    self.collab.checked = checked;
                }
            }
            Event::Spec(open) => {
                self.collab.open_spec = open;
                self.collab.finding_group = None;
                self.collab.finding_page = 0;
            }
            Event::FindingGroup(key) => {
                self.collab.finding_group = key;
                self.collab.finding_page = 0;
            }
            Event::FindingPage(page) => self.collab.finding_page = page,
            Event::Finding(checked, express_id) => {
                let Some(model) = self.model.clone() else { return Task::none() };
                let which = self.collab.checked.get(checked).map_or(0, |c| c.model) as u32;
                match model.element_with_key(crate::model::ElementKey { model: which, source: u64::from(express_id) }) {
                    Some(id) if !model.element_ranges(id).is_empty() => {
                        let view = self.select_tab(0);
                        // Retire the automatic clash cut, preserving manually edited sections.
                        self.collab.clash = None;
                        self.collab.open_group = None;
                        if let Some(cut) = self.collab.clash_cut.take() {
                            if self.section == Some(cut) { self.section_on = false; }
                        }
                        self.collab.notice = None;
                        // a room's walk to its way out is drawn with it
                        self.collab.route_shown = self.collab.routes.contains_key(&id).then_some(id);
                        if self.collab.isolate {
                            self.collab_go_to([id]);
                        } else {
                            self.collab_select([id]);
                            self.collab_frame_finding(&model, id);
                        }
                        self.refresh_overlay();
                        return view;
                    }
                    _ => self.collab_note(Tone::Info, l.text("Dit element heeft geen geometrie in het model.", "This element has no geometry in the model.")),
                }
            }
            Event::IssuesFromChecks => {
                let author = self.collab.author.clone();
                let mut made = 0;
                for c in &self.collab.checked {
                    let Ok(report) = &c.report else { continue };
                    for spec in report.specifications.iter().filter(|s| s.status == ValidationStatus::Failed) {
                        let mut topic = Topic::new(&format!("{}: {}", c.name, spec.name), &author);
                        topic.kind = if spec.severity == Severity::Warning { "Remark".into() } else { "Issue".into() };
                        topic.priority = if spec.severity == Severity::Warning { "Low".into() } else { "Normal".into() };
                        topic.labels = spec.identifier.iter().cloned().collect();
                        let failed: Vec<&bim_validator_core::Finding> = spec.findings.iter().filter(|f| f.status == ValidationStatus::Failed).collect();
                        let mut reasons = spec.reasons.clone();
                        reasons.extend(failed.iter().map(|f| f.explanation(l == Language::Dutch)));
                        reasons.dedup();
                        topic.description = format!("{} {}\n{}", spec.failed_count, l.text("elementen voldoen niet.", "elements fail."), reasons.into_iter().take(5).collect::<Vec<_>>().join("\n"));
                        let mut view = Viewpoint::new();
                        view.selection = failed.iter().filter_map(|f| f.global_id.clone()).take(2000).collect();
                        topic.viewpoints.push(view);
                        self.collab.issues.topics.push(topic);
                        made += 1;
                    }
                }
                self.collab.issues_changed |= made > 0;
                self.collab.tab = Tab::Issues;
                self.collab_note(Tone::Success, format!("{made} {}", l.text("issues gemaakt", "issues made")));
            }
            Event::Optimize => {
                return ask_file(|| rfd::AsyncFileDialog::new()
                    .add_filter("IFC", &["ifc"]).add_filter("IFCZIP", &["ifczip"])
                    .set_file_name("compact.ifc"), true, |path| Message::Collab(Event::OptimizeTo(path)));
            }
            Event::OptimizeTo(None) => {}
            Event::OptimizeTo(Some(path)) => {
                let Some(source) = self.optimizer_source() else {
                    self.collab_note(Tone::Error, l.text("Selecteer één IFC-bronmodel.", "Select one IFC source model."));
                    return Task::none();
                };
                self.collab_note(Tone::Info, l.text("IFC optimaliseren…", "Optimizing IFC…"));
                return job(move || Event::Optimized(optimizer::optimize(&source, &path).map(|(before, after)| (before, after, path))));
            }
            Event::Optimized(result) => match result {
                Ok((before, after, path)) => self.collab_note(Tone::Success, format!("IFC · {before} → {after} bytes · {}", path.display())),
                Err(e) => self.collab_note(Tone::Error, e),
            },
            Event::Export(kind) => {
                let (name, extension) = kind.destination();
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter(extension, &[extension]).set_file_name(format!("{name}.{extension}")), true, move |path| Message::Collab(Event::ExportTo(kind, path)));
            }
            Event::ExportTo(kind, Some(path)) => {
                let body: Vec<u8> = match kind {
                    // the pictures are taken first, one frame each; the file is written then
                    Report::Pdf => return self.report_begin(path, crate::reports::Scope::All),
                    Report::IssuesPdf => return self.report_begin(path, crate::reports::Scope::Issues),
                    Report::Xlsx => match crate::export::xlsx::workbook(&self.report_sheets(l).iter().collect::<Vec<_>>()) {
                        Ok(bytes) => bytes,
                        Err(e) => {
                            self.collab_note(Tone::Error, e.to_string());
                            return Task::none();
                        }
                    },
                    _ => self.collab_text_report(kind, l).into_bytes(),
                };
                match std::fs::write(&path, body) {
                    Ok(()) => self.collab_note(Tone::Success, format!("{} {}", l.text("Opgeslagen:", "Saved:"), path.display())),
                    Err(e) => self.collab_note(Tone::Error, e.to_string()),
                }
            }
            Event::ClashLimit(typed) => {
                if let Some(most) = typed.trim().parse::<usize>().ok().filter(|n| CLASH_LIMITS.contains(n)) {
                    if let Some(rules) = self.collab.rules_mut() {
                        rules.clash_limit = most;
                    }
                    self.collab.clash_limit.0 = most;
                }
                self.collab.clash_limit.1 = typed;
            }
            Event::ClashOn(k, on) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.on = on;
                }
            }
            Event::ClashStoreys(k, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.storeys = typed;
                }
            }
            Event::ClashProperty(k, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.property = typed.trim().to_string();
                }
            }
            Event::ClashValue(k, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.value = typed;
                }
            }
            Event::ClashSightNames(k, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.sight_names = typed;
                }
            }
            Event::ClashFrameWalls(k, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.frame_walls = typed;
                }
            }
            Event::ClashBothSides(k, on) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.both_sides = on;
                }
            }
            Event::ClashSightShare(k, typed) => {
                if let (Some(rule), Ok(pct)) = (self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)), typed.trim().trim_end_matches('%').replace(',', ".").parse::<f32>()) {
                    if (0.0..=100.0).contains(&pct) {
                        rule.sight_blocked_pct = pct;
                    }
                }
            }
            Event::ClashPairs(k, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.pair_tolerances = typed;
                }
            }
            Event::ClashBetween(k, on) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.between_models = on;
                }
            }
            Event::ClashKindOf(k, kind) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.kind = kind;
                    // a must-rule counts, at least one; a measure test measures
                    match kind {
                        ClashKind::Must if rule.measure != Measure::Count => {
                            rule.measure = Measure::Count;
                            if rule.bound_min == 0.0 && rule.bound_max == 0.0 {
                                rule.bound_min = 1.0;
                            }
                        }
                        ClashKind::Measure if rule.measure == Measure::Count => rule.measure = Measure::Volume,
                        // a few millimetres is no room to work in
                        ClashKind::Free if rule.clearance_mm < 300.0 => rule.clearance_mm = 800.0,
                        _ => {}
                    }
                }
            }
            Event::ClashAmount(k, amount) => {
                if let (Some(rule), Ok(mm)) = (self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)), amount.trim().replace(',', ".").parse::<f32>()) {
                    if mm.is_finite() && (0.0..=10_000.0).contains(&mm) {
                        match rule.kind {
                            ClashKind::Hard => rule.tolerance_mm = mm,
                            ClashKind::Clearance | ClashKind::Above | ClashKind::Free => rule.clearance_mm = mm,
                            ClashKind::Sight => rule.sight_m = mm,
                            ClashKind::Frame => rule.frame_reach_mm = mm,
                            ClashKind::Measure | ClashKind::Must => {}
                        }
                    }
                }
            }
            Event::ClashMeasure(k, measure) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.measure = measure;
                }
            }
            Event::ClashBound(k, max, typed) => {
                // kept as typed; an amount that reads, and is not negative, is the bound
                if let Some(kept) = self.collab.bounds.get_mut(k) {
                    kept[max as usize] = typed.clone();
                }
                let amount = if typed.trim().is_empty() { Some(0.0) } else { typed.trim().replace(',', ".").parse::<f32>().ok() };
                if let (Some(rule), Some(amount)) = (self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)), amount.filter(|a| a.is_finite() && *a >= 0.0)) {
                    if max {
                        rule.bound_max = amount;
                    } else {
                        rule.bound_min = amount;
                    }
                }
            }
            Event::ClashExcept(k, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.except = typed;
                }
            }
            Event::ClashFoundBy(k, first, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    let side = if first { &mut rule.a } else { &mut rule.b };
                    side.found_by = typed;
                    let everything = l.text("alles", "everything");
                    if !rule.name.is_empty() {
                        rule.name = format!("{} × {}", rule.a.summary(everything), rule.b.summary(everything));
                    }
                }
            }
            Event::ClashSide(k, first, side) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    // what an earlier test found stays the source of the side
                    if first {
                        rule.a = Selector { found_by: std::mem::take(&mut rule.a.found_by), ..side.selector };
                    } else {
                        rule.b = Selector { found_by: std::mem::take(&mut rule.b.found_by), ..side.selector };
                    }
                }
                // the test is named after what it takes
                let everything = l.text("alles", "everything");
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    rule.name = if rule.within() && rule.a.is_all() {
                        l.text("Alle elementen onderling", "All elements with each other").to_string()
                    } else {
                        format!("{} × {}", rule.a.summary(everything), rule.b.summary(everything))
                    };
                }
            }
            Event::ClashSelection => {
                if self.collab.checking { return Task::none(); }
                let Some(model) = self.model.clone() else { return Task::none() };
                let ids: Vec<u64> = self.sel.items().iter().filter_map(|item| if let Pickable::Element(id) = item { Some(*id) } else { None }).collect();
                if ids.is_empty() {
                    self.collab_note(Tone::Warning, l.text("Selecteer eerst de elementen die je wilt clashen.", "Select the elements to clash first."));
                    return Task::none();
                }
                if let Some(short) = clash_shortage(&model, &self.collab.clash_kept) {
                    self.collab_note(Tone::Error, shortage_words(short, l));
                    return Task::none();
                }
                // as the first test of the rule set asks, against everything else
                let mut ids = ids;
                ids.sort_unstable();
                let like = self.collab.rules().and_then(|r| r.clashes.first().cloned()).unwrap_or_default();
                let rule = ClashRule {
                    name: format!("{} ({})", l.text("Selectie tegen de rest", "Selection against the rest"), ids.len()),
                    a: Selector { only: ids.clone(), ..Selector::default() },
                    b: Selector { except: ids, ..Selector::default() },
                    on: true,
                    ..like
                };
                let models: Vec<(String, std::ops::Range<usize>)> = self.models.iter().map(|e| (e.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.layers.clone())).collect();
                self.collab.tab = Tab::Clashes;
                self.collab_remember();
                self.collab.partial_run = true;
                self.collab.cancel = Arc::new(AtomicBool::new(false));
                self.collab.run += 1;
                self.collab.running = true;
                self.collab.clashing = true;
                self.collab.clashes.clear();
                self.collab.clash = None;
                self.collab.notice = None;
                let (run, cancel, most, kept) = (self.collab.run, self.collab.cancel.clone(), self.collab.most_clashes(), self.collab.clash_kept.clone());
                return job(move || Event::Clashed(run, std::panic::catch_unwind(|| run_clashes_kept(&model, &models, &[rule], &cancel, most, &kept)).unwrap_or_default()));
            }
            Event::AddClashRule => {
                let name = l.text("Alle elementen onderling", "All elements with each other").to_string();
                if let Some(rules) = self.collab.rules_mut() {
                    rules.clashes.push(ClashRule { name, ..ClashRule::default() });
                }
            }
            Event::RemoveClashRule(k) => {
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.clashes.len()) {
                    rules.clashes.remove(k);
                }
            }
            Event::Clash => {
                if self.collab.checking { return Task::none(); }
                let (Some(model), Some(rules)) = (self.model.clone(), self.collab.rules().cloned()) else {
                    self.collab_note(Tone::Warning, l.text("Open eerst een model.", "Open a model first."));
                    return Task::none();
                };
                self.collab.tab = Tab::Clashes;
                // the rule set's own tests, and those of its matrix of classes
                let mut tests = rules.clash_rules();
                tests.extend(self.class_clash_tests(&rules));
                if tests.is_empty() {
                    self.collab_note(Tone::Warning, l.text("De regelset heeft geen clashtest die aan staat.", "The rule set has no clash test switched on."));
                    return Task::none();
                }
                if let Some(short) = clash_shortage(&model, &self.collab.clash_kept) {
                    self.collab_note(Tone::Error, shortage_words(short, l));
                    return Task::none();
                }
                let models: Vec<(String, std::ops::Range<usize>)> = self.models.iter().map(|e| (e.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.layers.clone())).collect();
                self.collab_remember();
                self.collab.partial_run = false;
                self.collab.cancel = Arc::new(AtomicBool::new(false));
                self.collab.run += 1;
                self.collab.running = true;
                self.collab.clashing = true;
                self.collab.clashes.clear();
                self.collab.clash = None;
                self.collab.notice = None;
                let (run, cancel, most, kept) = (self.collab.run, self.collab.cancel.clone(), self.collab.most_clashes(), self.collab.clash_kept.clone());
                return job(move || Event::Clashed(run, std::panic::catch_unwind(|| run_clashes_kept(&model, &models, &tests, &cancel, most, &kept)).unwrap_or_default()));
            }
            Event::Clashed(run, mut rows) => {
                if run == self.collab.run {
                    self.collab.running = false;
                    self.collab.clashing = false;
                    let most = self.collab.most_clashes();
                    if rows.len() >= most {
                        self.collab_note(Tone::Warning, format!("{} {most} {}", l.text("Alleen de eerste", "Only the first"), l.text("clashes zijn bewaard: maak de test strenger of verhoog het maximum onder de tests.", "clashes are kept: make the test narrower or raise the maximum under the tests.")));
                    }
                    self.collab_take_clashes(&mut rows);
                    self.group_rows(&mut rows, self.collab.grouping);
                    self.collab.show_tests = rows.is_empty();
                    self.collab.clashes = rows;
                    self.collab.open_group = None;
                    if !self.collab.clashes.is_empty() && !self.collab.cancel.load(Ordering::Relaxed) {
                        return self.collab_handle(Event::PickClash(0));
                    }
                    self.refresh_overlay();
                }
            }
            Event::PickClash(k) => {
                let Some(row) = self.collab.clashes.get(k).cloned() else { return Task::none() };
                let view = self.select_tab(0);
                self.collab.clash = Some(k);
                self.collab.open_group = Some(row.group);
                self.collab_go_to([row.a, row.b]);
                self.collab_look_at_clash(&row);
                self.refresh_overlay();
                // once the view has turned to it: a picture for its tile in the list
                if self.collab.clash_tiles.contains_key(&row.key) {
                    return view;
                }
                let key = row.key.clone();
                #[cfg(not(target_arch = "wasm32"))]
                let wait = Task::perform(async { std::thread::sleep(std::time::Duration::from_millis(700)) }, |_| ());
                #[cfg(target_arch = "wasm32")]
                let wait = Task::done(());
                let tile = wait.then(|_| suite_app::app::window_picture()).map(move |shot| Message::Collab(Event::ClashTile(key.clone(), Arc::new(shot))));
                return Task::batch([view, tile]);
            }
            Event::ClashTile(key, shot) => {
                // only of the clash still looked at, the view at rest
                let current = self.collab.clash.and_then(|k| self.collab.clashes.get(k)).is_some_and(|c| c.key == key);
                if current && self.anim.is_none() {
                    if let Some(picture) = self.viewport_png(&shot).and_then(|png| image::load_from_memory(&png).ok()) {
                        let small = picture.thumbnail(480, 360).to_rgba8();
                        self.collab.clash_tiles.insert(key, iced::widget::image::Handle::from_rgba(small.width(), small.height(), small.into_raw()));
                    }
                }
            }
            Event::IssueFromClash(k) => {
                let Some(row) = self.collab.clashes.get(k).cloned() else { return Task::none() };
                if let Some(clash) = self.collab.clashes.get_mut(k) {
                    clash.decision = Decision::Rejected;
                }
                let topic = self.collab_clash_topic(&row, l);
                self.collab.topic = Some(topic.guid.clone());
                self.collab.clash_shots.push((topic.guid.clone(), vec![row]));
                self.collab.issues.topics.push(topic);
                self.collab.issues_changed = true;
                self.collab.tab = Tab::Issues;
                return self.collab_clash_shot_next();
            }
            Event::IssuesFromClashes => {
                // one issue for each group: the accepted clashes are left out
                let mut topics: Vec<Topic> = Vec::new();
                let mut shots: Vec<(String, Vec<ClashRow>)> = Vec::new();
                for group in self.collab_groups().into_iter().take(1000) {
                    let rows: Vec<&ClashRow> = group.iter().map(|&k| &self.collab.clashes[k]).filter(|c| c.decision != Decision::Accepted).collect();
                    let topic = match rows.as_slice() {
                        [] => continue,
                        [one] => self.collab_clash_topic(one, l),
                        more => self.collab_group_topic(more, l),
                    };
                    // a picture for each, as many as a report pictures
                    if shots.len() < crate::reports::PICTURED {
                        shots.push((topic.guid.clone(), rows.iter().map(|&r| r.clone()).collect()));
                    }
                    topics.push(topic);
                }
                self.collab.clash_shots.extend(shots);
                let made = topics.len();
                self.collab.issues.topics.extend(topics);
                self.collab.issues_changed |= made > 0;
                self.collab.tab = Tab::Issues;
                self.collab_note(Tone::Success, format!("{made} {}", l.text("issues gemaakt", "issues made")));
                return self.collab_clash_shot_next();
            }
            Event::Inform(e) => return self.inform_handle(e),
            Event::Views(e) => return self.rule_views_handle(e),
            Event::Classes(e) => return self.classify_handle(e),
            Event::Cloud(e) => return self.cloud_handle(e),
            Event::ReportShot(started, shot) => {
                if self.collab.report_job.as_ref().is_none_or(|job| job.started != started) {
                    return Task::none();
                }
                let picture = self.viewport_picture(&shot);
                if let Some(job) = self.collab.report_job.as_mut() {
                    if !job.todo.is_empty() {
                        match (job.todo.remove(0), picture) {
                            (Shot::Cover, picture) => job.cover = picture,
                            (Shot::Group(g), Some(p)) => {
                                job.pictures.insert(g, p);
                            }
                            (Shot::Issue(k), Some(p)) => {
                                job.issue_pictures.insert(k, p);
                            }
                            _ => {}
                        }
                    }
                }
                return self.report_next();
            }
            Event::ShowTests(on) => self.collab.show_tests = on,
            Event::ShowResolved(on) => self.collab.show_resolved = on,
            Event::AddInfoRule => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.info_rules.push(crate::collab::rules::InfoRule::default());
                }
            }
            Event::Bsdd(k) => {
                let Some(class) = self.collab.rules().and_then(|r| r.info_rules.get(k)).map(|r| r.class.clone()) else { return Task::none() };
                self.collab.running = true;
                return job(move || {
                    let found = crate::collab::bsdd::class_properties(&class);
                    Event::BsddGave(class, found)
                });
            }
            Event::BsddGave(class, found) => {
                self.collab.running = false;
                match found {
                    Err(e) => self.collab_note(Tone::Error, format!("bSDD: {e}")),
                    Ok(properties) => {
                        // a rule for each property the rule set has none for yet, switched off:
                        // the project ticks the ones it asks
                        let mut added = 0;
                        if let Some(rules) = self.collab.rules_mut() {
                            for p in properties {
                                let has = rules.info_rules.iter().any(|r| r.class.eq_ignore_ascii_case(&class) && r.property == p.code);
                                if !has {
                                    rules.info_rules.push(crate::collab::rules::InfoRule { name: format!("{} · {}", class.trim(), p.name), class: class.trim().to_string(), set: p.set, property: p.code, value: String::new(), on: false });
                                    added += 1;
                                }
                            }
                        }
                        self.collab_note(Tone::Success, format!("bSDD · {}: {added} {}", class.trim(), l.text("eigenschappen als regel toegevoegd (uit); vink aan wat je vraagt.", "properties added as rules (off); tick the ones you ask.")));
                    }
                }
            }
            Event::RemoveInfoRule(k) => {
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.info_rules.len()) {
                    rules.info_rules.remove(k);
                }
            }
            Event::InfoRuleOn(k, on) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.info_rules.get_mut(k)) {
                    rule.on = on;
                }
            }
            Event::InfoRuleField(k, field, typed) => {
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.info_rules.get_mut(k)) {
                    *[&mut rule.name, &mut rule.class, &mut rule.set, &mut rule.property, &mut rule.value][usize::from(field.min(4))] = typed;
                }
            }
            Event::AutoRerun(on) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.auto_rerun = on;
                }
            }
            Event::House(..) | Event::HouseLogoIs(_) | Event::HouseLogoOff => {
                self.collab.dialog_open = false;
                match event {
                    Event::House(0, typed) => self.collab.house.company = typed,
                    Event::House(_, typed) => self.collab.house.accent = typed,
                    Event::HouseLogoIs(Some(path)) => self.collab.house.logo = Some(path),
                    Event::HouseLogoOff => self.collab.house.logo = None,
                    _ => {}
                }
                crate::export::report::set_house(self.collab.house.clone());
                if let (Some(file), Ok(bytes)) = (house_file(), serde_json::to_vec_pretty(&self.collab.house)) {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(file, bytes);
                }
            }
            Event::HouseLogo => {
                self.collab.dialog_open = true;
                return Task::perform(async { rfd::AsyncFileDialog::new().add_filter("Logo", &["svg", "png", "jpg", "jpeg"]).pick_file().await.map(|f| f.path().to_path_buf()) }, |file| Message::Collab(Event::HouseLogoIs(file)));
            }
            Event::OnlyMine(on) => self.collab.only_mine = on,
            Event::Setup(open) => self.collab.setup_open = open,
            Event::Server(0, typed) => self.collab.server.base = typed,
            Event::Server(_, typed) => self.collab.server.token = typed,
            Event::ServerConnect => {
                let (base, token) = (self.collab.server.base.clone(), self.collab.server.token.clone());
                if base.trim().is_empty() {
                    return Task::none();
                }
                self.collab.running = true;
                return job(move || {
                    Event::ServerSaid(crate::collab::bcf_api::version(&base, &token).and_then(|version| {
                        let server = crate::collab::bcf_api::Server { base, token, version: version.clone(), ..Default::default() };
                        Ok((version, crate::collab::bcf_api::projects(&server)?))
                    }))
                });
            }
            Event::ServerSaid(said) => {
                self.collab.running = false;
                match said {
                    Ok((version, projects)) => {
                        self.collab.server.version = version;
                        if projects.is_empty() {
                            self.collab_note(Tone::Warning, l.text("De server heeft geen projecten voor dit token.", "The server has no projects for this token."));
                        }
                        self.collab.server_projects = projects;
                    }
                    Err(e) => self.collab_note(Tone::Error, format!("{}: {e}", l.text("BCF-server", "BCF server"))),
                }
            }
            Event::ServerProject(id, name) => {
                self.collab.server.project = id;
                self.collab.server.project_name = name;
                self.collab.server_projects.clear();
                self.collab.server_removed.clear();
                self.collab.server_seen.clear();
                if let (Some(file), Ok(bytes)) = (server_file(), serde_json::to_vec_pretty(&self.collab.server)) {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(file, bytes);
                }
                return self.collab_handle(Event::ServerSync);
            }
            Event::ServerSync => {
                if !self.collab.server.ready() || self.collab.running {
                    return Task::none();
                }
                self.collab.running = true;
                let (server, mut issues, removed, mut seen) = (self.collab.server.clone(), self.collab.issues.clone(), std::mem::take(&mut self.collab.server_removed), self.collab.server_seen.clone());
                return job(move || Event::ServerSynced(Box::new(crate::collab::bcf_api::sync(&server, &mut issues, &removed, &mut seen).map(|done| (issues, done, seen)))));
            }
            Event::ServerSynced(done) => {
                self.collab.running = false;
                match *done {
                    Ok((issues, done, seen)) => {
                        self.collab.server_seen = seen;
                        // what was written here while it ran stays: the next time brings it over
                        let mut issues = issues;
                        for mine in &self.collab.issues.topics {
                            match issues.topics.iter_mut().find(|t| t.guid == mine.guid) {
                                Some(theirs) if mine.modified_date > theirs.modified_date => *theirs = mine.clone(),
                                None => issues.topics.push(mine.clone()),
                                _ => {}
                            }
                        }
                        let before = std::mem::replace(&mut self.collab.issues, issues);
                        let from = if self.collab.server.project_name.is_empty() { self.collab.server.base.clone() } else { self.collab.server.project_name.clone() };
                        self.collab.overview = Some(Overview::of(&from, &before, &self.collab.issues));
                        if self.collab.topic.as_ref().is_some_and(|g| !self.collab.issues.topics.iter().any(|t| &t.guid == g)) {
                            self.collab.topic = None;
                        }
                        self.collab.issues_changed |= done.pulled > 0;
                        self.collab_note(Tone::Success, format!("{}: {} {} · {} {}", l.text("BCF-server", "BCF server"), done.pulled, l.text("opgehaald", "taken over"), done.pushed, l.text("weggeschreven", "written")));
                    }
                    Err(e) => self.collab_note(Tone::Error, format!("{}: {e}", l.text("BCF-server", "BCF server"))),
                }
            }
            Event::ServerOff => {
                self.collab.server = Default::default();
                self.collab.server_projects.clear();
                if let Some(file) = server_file() {
                    let _ = std::fs::remove_file(file);
                }
            }
            Event::ShareFolder => {
                self.collab.dialog_open = true;
                return Task::perform(async { rfd::AsyncFileDialog::new().pick_folder().await.map(|f| f.path().to_path_buf()) }, |folder| Message::Collab(Event::ShareFolderIs(folder)));
            }
            Event::ShareFolderIs(folder) => {
                self.collab.dialog_open = false;
                if let Some(folder) = folder {
                    if let Some(file) = share_file() {
                        let _ = std::fs::write(file, folder.display().to_string());
                    }
                    self.collab.share_folder = Some(folder);
                    self.collab.share_known.clear();
                    self.collab_sync(true);
                }
            }
            Event::Unshare => {
                self.collab.share_folder = None;
                if let Some(file) = share_file() {
                    let _ = std::fs::remove_file(file);
                }
            }
            Event::Sync => self.collab_sync(true),
            Event::DecidePicked(decision) => match (self.collab.clash, self.collab.open_group) {
                (Some(k), _) => {
                    let now = self.collab.clashes.get(k).map(|c| c.decision);
                    return self.collab_handle(Event::Decide(k, if now == Some(decision) { Decision::Open } else { decision }));
                }
                (None, Some(g)) => {
                    let all = self.collab.clashes.iter().filter(|c| c.group == g).all(|c| c.decision == decision);
                    return self.collab_handle(Event::DecideGroup(g, if all { Decision::Open } else { decision }));
                }
                _ => {}
            },
            Event::IssueFromPicked => match (self.collab.clash, self.collab.open_group) {
                (Some(k), _) => return self.collab_handle(Event::IssueFromClash(k)),
                (None, Some(g)) => return self.collab_handle(Event::IssueFromGroup(g)),
                _ => {}
            },
            Event::GroupProperty(typed) => {
                self.collab.group_property = typed;
                if self.collab.grouping == Grouping::Property {
                    let mut rows = std::mem::take(&mut self.collab.clashes);
                    self.group_rows(&mut rows, Grouping::Property);
                    self.collab.clashes = rows;
                    self.collab.clash = None;
                    self.collab.open_group = None;
                }
            }
            Event::GroupBy(choice) => {
                self.collab.grouping = choice.0;
                let mut rows = std::mem::take(&mut self.collab.clashes);
                self.group_rows(&mut rows, choice.0);
                self.collab.clashes = rows;
                self.collab.clash = None;
                self.collab.open_group = None;
                self.refresh_overlay();
            }
            Event::PickGroup(g) => {
                // a group opened shows its first clash: its two elements picked, the box around
                // where they clash and the view on it (all the group's elements framed showed
                // whole walls, behind the box of the clash looked at before)
                // the group stays what is picked (the keys decide on all of it)
                let opening = self.collab.open_group != Some(g);
                self.collab.open_group = opening.then_some(g);
                self.collab.clash = None;
                if let Some(row) = self.collab.clashes.iter().find(|c| c.group == g).filter(|_| opening).cloned() {
                    self.collab_go_to([row.a, row.b]);
                    self.collab_look_at_clash(&row);
                }
                self.refresh_overlay();
            }
            Event::DecideGroup(g, decision) => {
                for c in self.collab.clashes.iter_mut().filter(|c| c.group == g) {
                    c.decision = decision;
                }
            }
            Event::IssueFromGroup(g) => {
                let rows: Vec<ClashRow> = self.collab.clashes.iter().filter(|c| c.group == g).cloned().collect();
                if rows.is_empty() {
                    return Task::none();
                }
                let topic = self.collab_group_topic(&rows.iter().collect::<Vec<_>>(), l);
                for c in self.collab.clashes.iter_mut().filter(|c| c.group == g) {
                    c.decision = Decision::Rejected;
                }
                self.collab.topic = Some(topic.guid.clone());
                self.collab.issues.topics.push(topic);
                self.collab.issues_changed = true;
                self.collab.tab = Tab::Issues;
            }
            Event::MatrixCell(i, j) => {
                if let Some(rules) = self.collab.rules_mut() {
                    if let (Some(a), Some(b)) = (rules.disciplines.get(i).map(|d| d.name.clone()), rules.disciplines.get(j).map(|d| d.name.clone())) {
                        rules.toggle_matrix(&a, &b);
                    }
                }
            }
            Event::AddDiscipline => {
                if let Some(rules) = self.collab.rules_mut() {
                    // a name not taken yet
                    let base = l.text("Discipline", "Discipline");
                    let name = (1..).map(|n| format!("{base} {n}")).find(|n| !rules.disciplines.iter().any(|d| &d.name == n)).unwrap_or_default();
                    rules.disciplines.push(crate::collab::rules::Discipline { name, take: Selector::default() });
                }
            }
            Event::RemoveDiscipline(k) => {
                self.collab.matrix_column = None;
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.disciplines.len()) {
                    let gone = rules.disciplines.remove(k).name;
                    rules.matrix.retain(|pair| !pair.contains(&gone));
                    rules.matrix_columns.retain(|c| c.discipline != gone);
                }
            }
            Event::DisciplineName(k, name) => {
                if let Some(rules) = self.collab.rules_mut() {
                    // a name another discipline has would join their pairs
                    let taken = rules.disciplines.iter().enumerate().any(|(i, d)| i != k && d.name == name);
                    if let (false, Some(old)) = (taken, rules.disciplines.get(k).map(|d| d.name.clone())) {
                        for pair in &mut rules.matrix {
                            for side in pair.iter_mut().filter(|s| **s == old) {
                                *side = name.clone();
                            }
                        }
                        for column in rules.matrix_columns.iter_mut().filter(|c| c.discipline == old) {
                            column.discipline = name.clone();
                        }
                        rules.disciplines[k].name = name;
                    }
                }
            }
            Event::DisciplineSide(k, side) => {
                if let Some(d) = self.collab.rules_mut().and_then(|r| r.disciplines.get_mut(k)) {
                    d.take = side.selector;
                }
            }
            Event::MatrixAmount(amount) => {
                if let (Some(rules), Ok(mm)) = (self.collab.rules_mut(), amount.trim().replace(',', ".").parse::<f32>()) {
                    if mm.is_finite() && (0.0..=10_000.0).contains(&mm) {
                        rules.matrix_tolerance_mm = mm;
                    }
                }
            }
            Event::MatrixColumnPick(k) => {
                self.collab.matrix_column = k;
                let width = k.and_then(|k| self.collab.rules().and_then(|r| r.matrix_layout().into_iter().find(|(o, _)| *o == k))).map_or(0.0, |(_, w)| w);
                self.collab.matrix_column_width = if k.is_some() { width.to_string() } else { String::new() };
            }
            Event::MatrixColumnMove(by) => {
                if let Some(k) = self.collab.matrix_column {
                    if let Some(rules) = self.collab.rules_mut() {
                        rules.move_matrix_column(k, by);
                    }
                }
            }
            Event::MatrixColumnDrop(k, by) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.move_matrix_column(k, by);
                }
            }
            Event::MatrixColumnSize(k, width) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.set_matrix_width(k, width.round());
                }
                // the field of the column picked says it with it
                if self.collab.matrix_column == Some(k) {
                    return self.collab_handle(Event::MatrixColumnPick(Some(k)));
                }
            }
            Event::ModelsHeight(height) => self.collab.models_height = height.filter(|h| h.is_finite()).map(|h| h.max(super::grip::LEAST_HEIGHT)),
            Event::MatrixColumnWidth(typed) => {
                self.collab.matrix_column_width = typed.clone();
                if let (Some(k), Ok(width)) = (self.collab.matrix_column, typed.trim().replace(',', ".").parse::<f32>()) {
                    if let Some(rules) = self.collab.rules_mut() {
                        rules.set_matrix_width(k, width);
                    }
                }
            }
            Event::MatrixBetween(on) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.matrix_between_models = on;
                }
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod check_tests {
    use super::*;
    use crate::app::collab::tests::two_blocks;

    fn project() -> App {
        let mut app = App::default();
        app.set_model(Arc::new(two_blocks()));
        app.collab.refresh();
        app
    }

    #[test]
    fn a_late_clash_run_cannot_attach_to_a_replacement_model() {
        let mut app = project();
        let _ = app.collab_update(Event::Clash);
        let run = app.collab.run;
        assert!(app.collab.clashing);
        app.set_model(Arc::new(two_blocks()));
        assert_ne!(app.collab.run, run);
        assert!(app.collab.cancel.load(Ordering::Relaxed));
        assert!(!app.collab.running && !app.collab.clashing);
    }

    #[test]
    fn checks_start_with_a_custom_rule_alone() {
        let mut app = project();
        assert_eq!(app.collab.tab, Tab::Checks);
        for event in [Event::ModelChecks(false), Event::AddInfoRule, Event::Check] {
            let _ = app.collab_update(event);
        }
        assert!(!app.collab.running && app.collab.notice.is_some());
        let _ = app.collab_update(Event::InfoRuleField(0, 3, "FireRating".into()));
        let _ = app.collab_update(Event::Check);
        assert!(app.collab.checking && app.collab.notice.is_none());
        let run = app.collab.run;
        let _ = app.collab_update(Event::Check);
        assert_eq!(app.collab.run, run);
        let _ = app.collab_update(Event::Cancel);
        assert!(app.collab.cancel.load(Ordering::Relaxed));
        assert!(!app.collab.running && !app.collab.checking);
        let _ = app.collab_update(Event::Checked(run, vec![Checked {
            model: 0, name: "old.ifc".into(), report: Err("cancelled".into()),
        }]));
        assert!(app.collab.checked.is_empty());
    }

    #[test]
    fn findings_release_only_automatic_clipping_and_frame_isolated_elements() {
        let mut app = project();
        let cut = crate::section::SectionBox::around(&app.model.as_ref().unwrap().bounds);
        app.section = Some(cut);
        app.section_on = true;
        app.collab.clash_cut = Some(cut);
        let _ = app.collab_update(Event::Finding(0, 2));
        assert!(!app.section_on);
        let full = app.anim.unwrap().1.distance;
        let _ = app.collab_update(Event::Isolate(true));
        assert!(app.anim.unwrap().1.distance < full);
        let _ = app.collab_update(Event::Isolate(false));
        assert_eq!(app.anim.unwrap().1.distance, full);
        app.collab.clash_cut = Some(cut);
        app.section.as_mut().unwrap().max.x += 1.;
        app.section_on = true;
        let _ = app.collab_update(Event::Finding(0, 1));
        assert!(app.section_on);
    }

    #[test]
    fn file_errors_keep_geometry_checks_but_never_give_a_quality_score() {
        let mut app = project();
        let _ = app.collab_update(Event::Check);
        let run = app.collab.run;
        let _ = app.collab_update(Event::Checked(run, vec![Checked {
            model: 0, name: "house.ifc".into(), report: Err("Invalid entity #22".into()),
        }]));
        let report = app.collab.checked[0].report.as_ref().unwrap();
        assert_eq!(report.status, ValidationStatus::NotCheckable);
        assert_eq!(report.specifications[0].reasons, ["Invalid entity #22"]);
        assert!(report.specifications.iter().any(|s| s.identifier.as_deref() == Some("GEO-LOOSE")));
        assert!(quality_score(report.specifications.iter()).is_none());
    }

    #[test]
    fn cancelling_a_pdf_drops_the_job_and_restores_the_view() {
        let mut app = project();
        let original = app.camera;
        let _ = app.collab_update(Event::ExportTo(Report::Pdf, Some("cancelled.pdf".into())));
        assert!(app.collab.report_job.is_some());
        app.camera.distance *= 2.0;
        let _ = app.collab_update(Event::Cancel);
        assert!(app.collab.report_job.is_none() && !app.collab.running);
        assert_eq!(app.camera.distance, original.distance);
    }

    #[test]
    fn failed_files_are_reported_instead_of_skipped() {
        let mut app = project();
        let _ = app.collab_update(Event::ModelChecks(false));
        let rules = app.collab.rules().unwrap().clone();
        let mut files = vec![Checked { model: 0, name: "broken.ifc".into(), report: Err("unexpected record".into()) }];
        app.prepare_check_results(&mut files, &rules);
        app.collab.checked = files;
        for kind in [Report::Csv, Report::Json, Report::Html] {
            let text = app.collab_text_report(kind, Language::Dutch);
            assert!(text.contains("broken.ifc") && text.contains("unexpected record"));
        }
    }

    #[test]
    fn results_belong_to_the_checked_models_and_rules() {
        let mut app = project();
        let _ = app.collab_update(Event::Check);
        let run = app.collab.run;
        let _ = app.collab_update(Event::Checked(run, vec![]));
        assert!(!app.collab.checked.is_empty());
        assert!(!app.collab.show_check_settings && !app.collab.checking);
        let _ = app.collab_update(Event::ShowCheckSettings(true));
        assert!(!app.collab.checked.is_empty());
        let _ = app.collab_update(Event::Ils(true));
        assert!(app.collab.checked.is_empty());
        let _ = app.collab_update(Event::Check);
        let run = app.collab.run;
        app.set_model(Arc::new(two_blocks()));
        let _ = app.collab_update(Event::Checked(run, vec![]));
        assert!(!app.collab.running && app.collab.checked.is_empty());
    }
}
