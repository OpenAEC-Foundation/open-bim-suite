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
        self.collab.bring_built_in();
        // a file dialog answered: its notice goes
        if matches!(event, Event::Opened(..) | Event::SaveSelectionTo(_) | Event::SaveIssuesTo(_) | Event::SendTo(_) | Event::SaveRulesTo(_) | Event::ExportTo(..) | Event::OptimizeTo(_)) && self.collab.dialog_open {
            self.collab.dialog_open = false;
            self.collab.notice = None;
        }
        // a report format chosen: its list closes
        if matches!(event, Event::Export(_)) {
            self.collab.export_open = false;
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

    /// The advanced clash settings begin on the rule set they change: its only test open, its
    /// matrix shown when it has one.
    fn show_clash_set(&mut self) {
        let set = self.collab.rule_sets.get(self.collab.clash_edit);
        let matrix = set.is_some_and(|r| !r.matrix.is_empty());
        let mut tests = set.into_iter().flat_map(|r| r.clashes.iter().enumerate()).filter(|(_, r)| is_clash(r)).map(|(k, _)| k);
        let one = tests.next().filter(|_| tests.next().is_none());
        self.collab.clash_rule_open = one;
        self.collab.clash_rule_more = false;
        self.collab.clash_matrix_open = matrix;
    }

    fn collab_dispatch(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        if matches!(&event, Event::ModelChecks(_) | Event::Ils(_) | Event::Rooms(_)
            | Event::RoomAmount(..) | Event::AddInfoRule
            | Event::RemoveInfoRule(_) | Event::InfoRuleOn(..) | Event::InfoRuleField(..)
            | Event::InfoClass(..) | Event::InfoProperty(..) | Event::InfoCondition(..))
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
                if self.collab.clashing {
                    // what was found before went when it began: nothing to show
                    self.collab.clashing = false;
                    self.collab.clash_ran = None;
                    self.collab_note(Tone::Info, l.text("Zoeken gestopt.", "Search stopped."));
                }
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
                        // the file is a check of its own in the list, under its name and ticked;
                        // checking with it waits for the button
                        let was = self.collab.loaded_ids.iter().copied().find(|&k| self.collab.rule_sets.get(k).is_some_and(|r| r.ids.contains(&path)));
                        let duplicate = was.is_some();
                        let mut ticked = self.collab.check_set_places();
                        let place = was.unwrap_or_else(|| {
                            self.collab.rule_sets.push(RuleSet {
                                name: name.clone(),
                                description: format!("{title} · {count} {}", l.text("specificaties", "specifications")),
                                ids: vec![path],
                                model_checks: false,
                                ..RuleSet::default()
                            });
                            self.collab.loaded_ids.push(self.collab.rule_sets.len() - 1);
                            self.collab.rule_sets.len() - 1
                        });
                        if !ticked.contains(&place) {
                            ticked.push(place);
                            ticked.sort_unstable();
                        }
                        (self.collab.check_sets, self.collab.check_sets_ticked) = (ticked, true);
                        let action = if duplicate { l.text("IDS al geladen", "IDS already loaded") } else { l.text("IDS geladen", "IDS loaded") };
                        self.collab_note(Tone::Info, format!("{action} · {title} · {count} {}", l.text("specificaties", "specifications")));
                    }
                }
            }
            Event::Opened(File::Rules, Some(path)) => match RuleSet::read(&path) {
                Ok(set) if self.collab.show_clash_advanced => {
                    // opened from the clash settings: there it is shown, to change, and ticked
                    self.collab.rule_sets.push(set);
                    let k = self.collab.rule_sets.len() - 1;
                    (self.collab.clash_edit, self.collab.rule_set) = (k, k);
                    self.collab.clash_sets.push(k);
                    self.collab.classify.picked = 0;
                    self.classes_changed();
                }
                Ok(set) => {
                    self.collab.discard_checks();
                    self.collab.rule_sets.push(set);
                    self.collab.tab = Tab::Checks;
                    self.collab.rule_set = self.collab.rule_sets.len() - 1;
                    // among the checks ticked by hand it counts too
                    if self.collab.check_sets_ticked {
                        self.collab.check_sets.push(self.collab.rule_set);
                    }
                    if self.collab.clash_sets_ticked {
                        self.collab.clash_sets.push(self.collab.rule_set);
                    }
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
            // the issue picked, alone in a file: the project's own file stays as it was
            Event::SaveSelection => {
                let name = self.collab.topic.as_ref().and_then(|g| self.collab.issues.topics.iter().find(|t| &t.guid == g)).map(|t| t.title.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>()).unwrap_or_default();
                let name = format!("issue-{name}.bcf");
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("BCF", &["bcf", "bcfzip"]).set_file_name(name.clone()), true, |path| Message::Collab(Event::SaveSelectionTo(path)));
            }
            Event::SaveSelectionTo(Some(path)) => {
                let picked = self.collab.topic.clone();
                let out = self.collab.issues.only(|t| picked.as_deref() == Some(t.guid.as_str()));
                if out.topics.is_empty() {
                    self.collab_note(Tone::Error, l.text("Kies eerst een issue in de lijst.", "Pick an issue in the list first."));
                } else {
                    match out.write_as(self.collab.bcf3).and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string())) {
                        Ok(()) => self.collab_note(Tone::Success, format!("{} {}", l.text("Opgeslagen:", "Saved:"), path.display())),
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
                let open_only = self.collab.send_open;
                let out = self.collab.issues.only(|t| !open_only || !closed(&t.status));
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
                // (no signs a file name cannot have)
                let name: String = self.collab.rules_to_save().map(|r| r.name.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) { '-' } else { c }).collect()).unwrap_or_default();
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("Rule set", &["json"]).set_file_name(format!("{name}.rules.json")), true, |path| Message::Collab(Event::SaveRulesTo(path)));
            }
            Event::SaveRulesTo(Some(path)) => {
                // the decisions on the clashes as they are now go with the file
                self.collab_remember();
                if let Some(Err(e)) = self.collab.rules_to_save().map(|r| r.write(&path)) {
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
                    return iced::window::latest().and_then(iced::window::screenshot).map(|shot| Message::Collab(Event::Shot(Arc::new(shot))));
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
            // a clash picked: the box around its two whole elements, the camera on the clash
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
            Event::Isolate(on) => return self.collab_handle(Event::OnClick(if on { OnClick::Isolate } else { OnClick::default() })),
            Event::OnClick(choice) => {
                let was_alone = self.collab.isolate;
                self.collab.on_click = choice;
                self.collab.isolate = choice == OnClick::Isolate;
                // the automatic box of a finding goes with any other choice, unless moved by hand
                if choice != OnClick::Box && self.collab.clash.is_none() {
                    if let Some(cut) = self.collab.clash_cut.take() {
                        if self.section == Some(cut) { self.section_on = false; }
                    }
                }
                if was_alone {
                    self.show_all_elements();
                }
                // the finding picked shows at once as the new choice asks
                let picked = match self.sel.items() { [Pickable::Element(id)] => Some(*id), _ => None };
                match (self.model.clone(), picked) {
                    (Some(model), Some(id)) if self.collab.tab == Tab::Checks && self.collab.clash.is_none() => self.collab_show_finding(&model, id),
                    _ if self.collab.isolate => self.isolate_selection(),
                    _ => {}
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
                    self.collab.issues.topics.retain(|t| t.guid != guid);
                    self.collab.issues_changed = true;
                    self.collab_clear_markup();
                }
            }
            Event::RuleSet(k) => {
                if k < self.collab.rule_sets.len() {
                    if self.collab.show_clash_advanced {
                        // the one to change there; what is ticked stays as it is
                        self.collab.clash_edit = k;
                    } else {
                        if k != self.collab.rule_set { self.collab.discard_checks(); }
                        self.collab.clash_sets_ticked = false;
                    }
                    self.collab.rule_set = k;
                    self.collab.classify.picked = 0;
                    self.classes_changed();
                }
            }
            // (in the advanced checks: of the rule set they change)
            Event::ModelChecks(on) => {
                let set = if self.collab.show_advanced { Some(self.collab.custom_mut()) } else { self.collab.rules_mut() };
                if let Some(rules) = set {
                    rules.model_checks = on;
                }
            }
            Event::Ils(on) => {
                let set = if self.collab.show_advanced { Some(self.collab.custom_mut()) } else { self.collab.rules_mut() };
                if let Some(rules) = set {
                    rules.ils = on;
                }
            }
            Event::Rooms(on) => {
                self.collab.custom_mut().rooms.on = on;
            }
            Event::RoomAmount(k, typed) => {
                if let (Some(rules), Ok(v)) = (Some(self.collab.custom_mut()), typed.trim().replace(',', ".").parse::<f32>()) {
                    if v.is_finite() && (0.0..=100000.0).contains(&v) {
                        let r = &mut rules.rooms;
                        *[&mut r.room_height, &mut r.door_width, &mut r.door_height, &mut r.escape_distance, &mut r.threshold, &mut r.ramp_run, &mut r.turning_circle, &mut r.door_space, &mut r.compartment_area][k.min(8)] = v;
                    }
                }
            }
            Event::RemoveIds(k) => {
                // emptied, it is no longer in the list (the places of the others stay)
                self.collab.loaded_ids.retain(|&i| i != k);
                self.collab.check_sets.retain(|&i| i != k);
                if let Some(set) = self.collab.rule_sets.get_mut(k) {
                    set.ids.clear();
                }
            }
            Event::ShowCheckSettings(show) => self.collab.show_check_settings = show,
            Event::Check => {
                self.collab.tab = Tab::Checks;
                if self.collab.running { return Task::none(); }
                let Some(rules) = self.collab.check_rules() else {
                    self.collab_note(Tone::Warning, l.text("Vink minstens één controle aan.", "Tick at least one check."));
                    return Task::none();
                };
                self.collab.check_sets_open = false;
                let files: Vec<(usize, String, PathBuf)> = self
                    .models
                    .iter()
                    .enumerate()
                    .filter(|&(k, e)| self.checks_model(k) && e.model.path.extension().is_some_and(|x| x.eq_ignore_ascii_case("ifc")))
                    .map(|(k, e)| (k, e.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.model.path.clone()))
                    .collect();
                if !self.models.is_empty() && !(0..self.models.len()).any(|k| self.checks_model(k)) {
                    self.collab_note(Tone::Warning, l.text("Vink minstens één model aan om te controleren.", "Tick at least one model to check."));
                    return Task::none();
                }
                self.collab.discard_checks();
                if self.model.is_none() {
                    self.collab_note(Tone::Warning, l.text("Open een model om het te controleren.", "Open a model to check it."));
                    return Task::none();
                }
                let tests = self.collab.element_tests();
                if rules.ids.is_empty() && rules.own_ids().is_none() && !rules.model_checks && !rules.ils && !rules.rooms.on && tests.is_empty() {
                    self.collab_note(Tone::Warning, l.text(
                        "Kies een controle, laad een IDS of vul bij een eigen regel de IFC-klasse en eigenschap in.",
                        "Select a check, load an IDS or enter an IFC class and property for a custom rule.",
                    ));
                    return Task::none();
                }
                // a model that is no IFC file is checked as it is drawn: its rooms and the places
                // of its elements; the IDS and the checks of the file itself need the IFC
                if files.is_empty() && !rules.rooms.on && !rules.model_checks && tests.is_empty() {
                    self.collab_note(Tone::Warning, l.text("Open een IFC-model voor deze controles: ze lezen het IFC-bestand zelf.", "Open an IFC model for these checks: they read the IFC file itself."));
                    return Task::none();
                }
                self.collab.cancel = Arc::new(AtomicBool::new(false));
                self.collab.run += 1;
                self.collab.running = true;
                self.collab_keep_checked();
                self.collab.checked.clear();
                self.collab.checked_sets = self.collab.check_set_places();
                self.collab.open_spec = None;
                self.collab.checking = true;
                self.collab.notice = None;
                let (run, cancel) = (self.collab.run, self.collab.cancel.clone());
                let Some((base, rooms)) = self.collab.check_plan() else { return Task::none() };
                let drawn = self.element_checks(tests);
                return job(move || {
                    // what has no measures once; then each set's room checks of the file (doors,
                    // thresholds, ramps) with its own measures, their findings named after it
                    let asks = !base.ids.is_empty() || base.own_ids().is_some() || base.model_checks || base.ils;
                    let mut checked = if asks { check_files(files.clone(), &base, &cancel) } else { Vec::new() };
                    for set in &rooms {
                        let more = check_files(files.clone(), set, &cancel);
                        if checked.is_empty() {
                            checked = more.into_iter().map(|c| named_rooms(c, &set.name, 0)).collect();
                            continue;
                        }
                        for (into, from) in checked.iter_mut().zip(more) {
                            if let (Ok(into), Ok(from)) = (&mut into.report, from.report) {
                                let into = Arc::make_mut(into);
                                let start = into.specifications.len();
                                into.specifications.extend(from.specifications.iter().cloned());
                                name_rooms(&mut into.specifications[start..], &set.name);
                            }
                        }
                    }
                    drawn.add_to(&mut checked, &cancel);
                    Event::Checked(run, checked)
                });
            }
            Event::Checked(run, mut checked) => {
                if run == self.collab.run {
                    self.collab.running = false;
                    self.collab.checking = false;
                    // the checks that need the rooms' shapes, on the model as it is drawn: the first
                    // set's with the places of the elements, then each other set's, each named
                    // (by the ticks the check began with, which may have changed since)
                    let ticked = (std::mem::replace(&mut self.collab.check_sets, self.collab.checked_sets.clone()), std::mem::replace(&mut self.collab.check_sets_ticked, true));
                    let plan = self.collab.check_plan();
                    (self.collab.check_sets, self.collab.check_sets_ticked) = ticked;
                    if let Some((base, rooms)) = plan {
                        let mut first = base.clone();
                        if let Some(set) = rooms.first() {
                            first.rooms = set.rooms.clone();
                        }
                        let before = spec_counts(&checked);
                        self.prepare_check_results(&mut checked, &first);
                        if let Some(set) = rooms.first() {
                            name_new_rooms(&mut checked, &before, &set.name);
                        }
                        for set in rooms.iter().skip(1) {
                            let before = spec_counts(&checked);
                            self.room_shape_checks(&mut checked, &set.rooms);
                            name_new_rooms(&mut checked, &before, &set.name);
                        }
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
                        self.collab_show_finding(&model, id);
                        self.refresh_overlay();
                        return view;
                    }
                    _ => self.collab_note(Tone::Info, l.text("Dit element heeft geen geometrie in het model.", "This element has no geometry in the model.")),
                }
            }
            Event::IssuesFromChecks => {
                let author = self.collab.author.clone();
                let (mut made, mut there) = (0, 0);
                // the issues from before this press: one still open of the same rule on the same
                // elements is not made again
                let before = self.collab.issues.topics.len();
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
                        let same = |t: &Topic| t.title == topic.title && !closed(&t.status) && t.viewpoints.first().is_some_and(|v| v.selection == view.selection);
                        if self.collab.issues.topics[..before].iter().any(same) {
                            there += 1;
                            continue;
                        }
                        topic.viewpoints.push(view);
                        self.collab.issues.topics.push(topic);
                        made += 1;
                    }
                }
                // nothing new: said here, and the checks stay in view
                if made == 0 && there > 0 {
                    self.collab_note(Tone::Info, format!("{} ({there})", l.text("Deze issues zijn al gemaakt. Je vindt ze in de Collaborator.", "These issues were already made. You find them in the Collaborator.")));
                    return Task::none();
                }
                self.collab.issues_changed |= made > 0;
                self.collab.tab = Tab::Issues;
                let mut said = format!("{made} {}", l.text("issues gemaakt", "issues made"));
                if there > 0 {
                    said += &format!(" · {there} {}", l.text("bestonden al", "were there already"));
                }
                self.collab_note(Tone::Success, said);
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
                let (name, extension) = (self.report_file_name(kind, l), kind.destination().1);
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter(extension, &[extension]).set_file_name(name.clone()), true, move |path| Message::Collab(Event::ExportTo(kind, path)));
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
                        _ => {}
                    }
                }
            }
            Event::ClashAmount(k, amount) => {
                if let (Some(rule), Ok(mm)) = (self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)), amount.trim().replace(',', ".").parse::<f32>()) {
                    if mm.is_finite() && (0.0..=10_000.0).contains(&mm) {
                        match rule.kind {
                            ClashKind::Hard => rule.tolerance_mm = mm,
                            ClashKind::Clearance | ClashKind::Above => rule.clearance_mm = mm,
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
                let rename = self.collab.rules().and_then(|r| r.clashes.get(k)).is_some_and(|r| self.collab.nobody_named(r));
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    let side = if first { &mut rule.a } else { &mut rule.b };
                    side.found_by = typed;
                    if rename {
                        rule.name = auto_name(rule, l);
                    }
                }
            }
            Event::ClashName(k, typed) => {
                // the tests that take what this one found keep taking it
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.clashes.len()) {
                    let old = std::mem::replace(&mut rules.clashes[k].name, typed.clone());
                    for rule in rules.clashes.iter_mut().skip(k + 1).filter(|_| !old.trim().is_empty()) {
                        for side in [&mut rule.a, &mut rule.b] {
                            if side.found_by == old {
                                side.found_by = typed.clone();
                            }
                        }
                    }
                }
            }
            Event::ClashSide(k, first, side) => {
                let rename = self.collab.rules().and_then(|r| r.clashes.get(k)).is_some_and(|r| self.collab.nobody_named(r));
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)) {
                    // what an earlier test found stays the source of the side
                    if first {
                        rule.a = Selector { found_by: std::mem::take(&mut rule.a.found_by), ..side.selector };
                    } else {
                        rule.b = Selector { found_by: std::mem::take(&mut rule.b.found_by), ..side.selector };
                    }
                }
                // the test is named after what it takes, unless someone gave it a name
                if let Some(rule) = self.collab.rules_mut().and_then(|r| r.clashes.get_mut(k)).filter(|_| rename) {
                    rule.name = auto_name(rule, l);
                }
            }
            Event::ClashSelection => {
                if self.collab.checking || self.model.is_none() { return Task::none(); }
                let ids: Vec<u64> = self.sel.items().iter().filter_map(|item| if let Pickable::Element(id) = item { Some(*id) } else { None }).collect();
                if ids.is_empty() {
                    self.collab_note(Tone::Warning, l.text("Selecteer eerst de elementen die je wilt clashen.", "Select the elements to clash first."));
                    return Task::none();
                }
                // as the first test ticked asks, against everything else
                let mut ids = ids;
                ids.sort_unstable();
                let places = self.collab.clash_set_places();
                let first = |on: bool| places.iter().find_map(|&k| self.collab.rule_sets[k].clashes.iter().find(|r| is_clash(r) && (r.on || !on)).map(|r| (k, r.clone())));
                let (set, like) = first(true).or_else(|| first(false)).unwrap_or((self.collab.rule_set, ClashRule::default()));
                let rule = ClashRule {
                    name: format!("{} ({})", l.text("Selectie tegen de rest", "Selection against the rest"), ids.len()),
                    a: Selector { only: ids.clone(), ..Selector::default() },
                    b: Selector { except: ids, ..Selector::default() },
                    on: true,
                    ..like
                };
                self.collab_remember();
                self.collab.partial_run = true;
                // (the clashes of a few elements compare with no run before)
                self.collab.compared = false;
                self.collab.resolved.clear();
                self.collab.clashed_sets = if places.is_empty() { vec![set] } else { places };
                self.collab.clash_tests = vec![(rule.name.clone(), set, rule.name.clone())];
                self.collab.clash_ran = Some(self.clash_asked());
                self.note_clash_left();
                return self.clash_job(vec![rule]);
            }
            Event::AddClashRule => {
                let name = l.text("Alle elementen onderling", "All elements with each other").to_string();
                let mut added = None;
                if let Some(rules) = self.collab.rules_mut() {
                    rules.clashes.push(ClashRule { name, ..ClashRule::default() });
                    added = Some(rules.clashes.len() - 1);
                }
                // open, to say what it looks for
                (self.collab.clash_rule_open, self.collab.clash_rule_more) = (added, false);
            }
            Event::RemoveClashRule(k) => {
                if let Some(rules) = self.collab.rules_mut().filter(|r| k < r.clashes.len()) {
                    rules.clashes.remove(k);
                    (self.collab.clash_rule_open, self.collab.clash_rule_more) = (None, false);
                }
            }
            Event::RemoveAllClashRules => {
                // those the panel shows here; the tests that are checks stay
                if let Some(rules) = self.collab.rules_mut() {
                    rules.clashes.retain(|r| !is_clash(r));
                }
                (self.collab.clash_rule_open, self.collab.clash_rule_more) = (None, false);
            }
            Event::ClashRuleOpen(k) => (self.collab.clash_rule_open, self.collab.clash_rule_more) = (k, false),
            Event::ClashRuleMore(on) => self.collab.clash_rule_more = on,
            Event::ClashMatrixOpen(on) => self.collab.clash_matrix_open = on,
            Event::Clash => {
                if self.collab.checking { return Task::none(); }
                if self.model.is_none() {
                    self.collab_note(Tone::Warning, l.text("Open eerst een model.", "Open a model first."));
                    return Task::none();
                }
                self.collab.tab = Tab::Clashes;
                let asked = self.clash_asked();
                if asked.tests.is_empty() && asked.pairs.is_empty() {
                    self.collab_note(Tone::Warning, l.text("Vink minstens één clashtest aan.", "Tick at least one clash test."));
                    return Task::none();
                }
                if asked.models.is_empty() {
                    self.collab_note(Tone::Warning, l.text("Vink minstens één model aan.", "Tick at least one model."));
                    return Task::none();
                }
                // the clashes as they are now are remembered as the tests they were found by
                self.collab_remember();
                self.collab.partial_run = false;
                let tests = self.clash_plan(false);
                return self.clash_job(tests);
            }
            Event::Clashed(run, mut rows) => {
                if run == self.collab.run {
                    self.collab.running = false;
                    self.collab.clashing = false;
                    if self.collab.clash_told.lock().unwrap_or_else(|e| e.into_inner()).values().any(|t| !t.whole) {
                        self.collab_note(Tone::Warning, format!("{} {MOST_CLASHES} {}", l.text("Alleen de eerste", "Only the first"), l.text("clashes per test zijn bewaard: maak de test strenger.", "clashes of a test are kept: make it narrower.")));
                    }
                    self.collab_take_clashes(&mut rows);
                    self.group_rows(&mut rows, self.collab.grouping);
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
                self.clash_list_open(row.group, Some(k));
                self.collab_pick_pair(&row);
                self.collab_look_at_clash(&row);
                self.refresh_overlay();
                return Task::batch([view, super::clash_view::show_picked()]);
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
            Event::ShowClashAdvanced(true) => {
                // one's own set, as in the advanced checks: there to add tests to; what is ticked
                // stays ticked
                let (checks, clashes) = (self.collab.check_set_places(), self.collab.clash_set_places());
                self.collab.clash_before = Some(crate::app::kinds::validator::collab::ClashBefore {
                    rule_sets: self.collab.rule_sets.clone(),
                    rule_set: self.collab.rule_set,
                    check_sets: (self.collab.check_sets.clone(), self.collab.check_sets_ticked),
                    clash_sets: (self.collab.clash_sets.clone(), self.collab.clash_sets_ticked),
                });
                (self.collab.check_sets, self.collab.check_sets_ticked) = (checks, true);
                (self.collab.clash_sets, self.collab.clash_sets_ticked) = (clashes, true);
                self.collab.clash_edit = self.collab.custom();
                self.collab.clash_sets_open = false;
                self.collab.show_clash_advanced = true;
                self.show_clash_set();
            }
            Event::EditClashSet(k) => {
                if k < self.collab.rule_sets.len() {
                    let task = self.collab_handle(Event::ShowClashAdvanced(true));
                    self.collab.clash_edit = k;
                    self.show_clash_set();
                    return task;
                }
            }
            Event::ShowClashAdvanced(false) => {
                self.collab.show_clash_advanced = false;
                let Some(before) = self.collab.clash_before.take() else { return Task::none() };
                // a rule set whose tests were changed is ticked, as one's own checks are
                let tests = |r: &RuleSet| (r.clashes.clone(), r.disciplines.clone(), r.matrix.clone(), r.matrix_tolerance_mm, r.matrix_between_models);
                for (k, set) in self.collab.rule_sets.iter().enumerate() {
                    if asks_clashes(set) && !self.collab.clash_sets.contains(&k) && before.rule_sets.get(k).map(tests) != Some(tests(set)) {
                        self.collab.clash_sets.push(k);
                    }
                }
                self.collab.clash_sets.sort_unstable();
                // nothing else ticked than before: it follows the rule set in use as it did
                if self.collab.rule_set == before.rule_set {
                    (self.collab.check_sets, self.collab.check_sets_ticked) = before.check_sets;
                    if !before.clash_sets.1 && self.collab.clash_sets == [before.rule_set] {
                        (self.collab.clash_sets, self.collab.clash_sets_ticked) = before.clash_sets;
                    }
                }
            }
            Event::DropClashAdvanced => {
                self.collab.show_clash_advanced = false;
                let Some(before) = self.collab.clash_before.take() else { return Task::none() };
                // (what a run found meanwhile is not a setting: it stays)
                let now = std::mem::replace(&mut self.collab.rule_sets, before.rule_sets);
                for (set, was) in self.collab.rule_sets.iter_mut().zip(now) {
                    (set.clash_memory, set.clash_runs) = (was.clash_memory, was.clash_runs);
                }
                let count = self.collab.rule_sets.len();
                self.collab.custom_set = self.collab.custom_set.filter(|&k| k < count);
                self.collab.rule_set = before.rule_set;
                (self.collab.check_sets, self.collab.check_sets_ticked) = before.check_sets;
                (self.collab.clash_sets, self.collab.clash_sets_ticked) = before.clash_sets;
                self.classes_changed();
            }
            Event::ClashSet(k, on) => {
                let mut ticked = self.collab.clash_set_places();
                ticked.retain(|&t| t != k);
                if on {
                    ticked.push(k);
                    ticked.sort_unstable();
                    // ticked with none of its tests on, it would look for nothing
                    if let Some(set) = self.collab.rule_sets.get_mut(k) {
                        if !set.clash_rules().iter().any(is_clash) && !set.class_matrix.iter().any(|p| p.on) {
                            set.clashes.iter_mut().filter(|r| is_clash(r)).for_each(|r| r.on = true);
                            set.class_matrix.iter_mut().for_each(|p| p.on = true);
                        }
                    }
                }
                self.collab.clash_sets = ticked;
                self.collab.clash_sets_ticked = true;
            }
            Event::ClashSetsOpen(on) => self.collab.clash_sets_open = on,
            Event::ClashTestOn(set, n, on) => {
                if let Some(set) = self.collab.rule_sets.get_mut(set) {
                    let own = set.clashes.len();
                    if let Some(rule) = set.clashes.get_mut(n) {
                        rule.on = on;
                    } else if let Some(pair) = set.class_matrix.get_mut(n - own) {
                        pair.on = on;
                    }
                }
            }
            Event::ClashModel(k, on) => {
                let Some(path) = self.models.get(k).map(|e| e.model.path.clone()) else { return Task::none() };
                if on {
                    self.collab.unclashed_models.remove(&path);
                } else {
                    self.collab.unclashed_models.insert(path);
                }
                // its clashes go with it, out of the counts, the reports and the issues too, and
                // come back with it
                let mut all = std::mem::take(&mut self.collab.clashes);
                all.append(&mut self.collab.clashes_aside);
                let left = self.clash_left_ids();
                let (aside, mut shown): (Vec<ClashRow>, Vec<ClashRow>) = all.into_iter().partition(|c| left.contains(&c.a) || left.contains(&c.b));
                self.group_rows(&mut shown, self.collab.grouping);
                (self.collab.clashes, self.collab.clashes_aside) = (shown, aside);
                (self.collab.clash, self.collab.open_group) = (None, None);
                (self.collab.clash_page, self.collab.clash_group_page) = (0, 0);
                self.refresh_overlay();
            }
            Event::OpenTest(test) => {
                self.collab.open_test = test;
                (self.collab.clash, self.collab.open_group) = (None, None);
                (self.collab.clash_page, self.collab.clash_group_page) = (0, 0);
                self.refresh_overlay();
            }
            Event::ResultsClashSet(k, on) => {
                if on {
                    self.collab.folded_clash_sets.remove(&k);
                } else {
                    self.collab.folded_clash_sets.insert(k);
                }
            }
            Event::ClashPage(k) => self.collab.clash_page = k,
            Event::ClashGroupPage(k) => self.collab.clash_group_page = k,
            Event::ShowRuns(on) => self.collab.show_runs = on,
            Event::ShowAdvanced(on) => {
                // the pop-up changes one's own set; closed, that set counts among the checks
                // when it asks anything
                self.collab.show_advanced = on;
                self.collab.check_sets_open = false;
                self.collab.info_pick = None;
                if on {
                    self.collab.custom_before = Some((self.collab.custom_rules().cloned(), self.collab.check_sets.clone(), self.collab.check_sets_ticked));
                    self.collab.custom();
                } else {
                    self.collab.custom_before = None;
                    self.collab.tick_custom();
                }
            }
            Event::DropAdvanced => {
                self.collab.show_advanced = false;
                self.collab.info_pick = None;
                if let Some((set, sets, ticked)) = self.collab.custom_before.take() {
                    match set {
                        Some(set) => *self.collab.custom_mut() = set,
                        // it was not there yet: empty again
                        None => {
                            let own = self.collab.custom_mut();
                            *own = RuleSet { name: std::mem::take(&mut own.name), description: std::mem::take(&mut own.description), model_checks: false, ..RuleSet::default() };
                        }
                    }
                    (self.collab.check_sets, self.collab.check_sets_ticked) = (sets, ticked);
                }
            }
            Event::CheckSet(k, on) => {
                // the first tick starts from what was checked: the rule set in use
                let mut ticked = self.collab.check_set_places();
                ticked.retain(|&t| t != k);
                if on {
                    ticked.push(k);
                    ticked.sort_unstable();
                }
                self.collab.check_sets = ticked;
                self.collab.check_sets_ticked = true;
            }
            Event::CheckSetsOpen(on) => self.collab.check_sets_open = on,
            Event::CheckModel(k, on) => {
                let Some(path) = self.models.get(k).map(|e| e.model.path.clone()) else { return Task::none() };
                if on {
                    self.collab.unchecked_models.remove(&path);
                } else {
                    self.collab.unchecked_models.insert(path);
                }
                // its results go with it, out of the counts, the reports and the issues too, and
                // come back with it
                let mut all = std::mem::take(&mut self.collab.checked);
                all.append(&mut self.collab.checked_aside);
                all.sort_by_key(|c| c.model);
                let (shown, aside): (Vec<_>, Vec<_>) = all.into_iter().partition(|c| self.checks_model(c.model));
                (self.collab.checked, self.collab.checked_aside) = (shown, aside);
                // the rule open was named by its place in that list
                self.collab.open_spec = None;
                self.collab.finding_group = None;
                self.collab.finding_page = 0;
            }
            Event::ResultsModel(k, on) => {
                if on {
                    self.collab.folded_results.remove(&k);
                } else {
                    self.collab.folded_results.insert(k);
                }
            }
            Event::RemoveAllInfoRules => {
                self.collab.info_pick = None;
                self.collab.custom_mut().info_rules.clear();
            }
            Event::ExportOpen(on) => self.collab.export_open = on,
            Event::ResultsFull(on) => self.collab.results_full = on,
            Event::ShowResolved(on) => self.collab.show_resolved = on,
            Event::AddInfoRule => {
                if let Some(rules) = Some(self.collab.custom_mut()) {
                    rules.info_rules.push(crate::collab::rules::InfoRule::default());
                }
            }
            Event::Bsdd(k) => {
                let Some(class) = self.collab.custom_rules().and_then(|r| r.info_rules.get(k)).map(|r| r.class.clone()) else { return Task::none() };
                self.collab.running = true;
                let dutch = l == Language::Dutch;
                return job(move || {
                    let found = crate::collab::bsdd::class_properties(&class, dutch);
                    Event::BsddGave(class, found)
                });
            }
            Event::BsddGave(class, found) => {
                self.collab.running = false;
                match found {
                    Err(e) => self.collab_note(Tone::Error, e.clone()),
                    Ok(properties) => {
                        // kept for the property picker too
                        self.collab.bsdd_properties.insert(class.trim().to_ascii_lowercase(), Ok(properties.clone()));
                        // a rule for each property the rule set has none for yet, switched off:
                        // the project ticks the ones it asks
                        let mut added = 0;
                        if let Some(rules) = Some(self.collab.custom_mut()) {
                            for p in properties {
                                let has = rules.info_rules.iter().any(|r| r.class.eq_ignore_ascii_case(&class) && r.property == p.code);
                                if !has {
                                    rules.info_rules.push(crate::collab::rules::InfoRule { name: format!("{} · {}", class.trim(), p.name), class: class.trim().to_string(), set: p.set, property: p.code, value: String::new(), on: false, ..Default::default() });
                                    added += 1;
                                }
                            }
                        }
                        self.collab_note(Tone::Success, format!("bSDD · {}: {added} {}", class.trim(), l.text("eigenschappen als regel toegevoegd (uit); vink aan wat je vraagt.", "properties added as rules (off); tick the ones you ask.")));
                    }
                }
            }
            Event::InfoPick(pick) => {
                // one picker open at a time; its search starts empty and has the keys
                self.collab.info_pick = pick;
                self.collab.info_search.clear();
                let Some((k, n)) = pick else { return Task::none() };
                let mut tasks = vec![iced::widget::operation::focus(super::view::INFO_SEARCH)];
                if n == 1 {
                    // the classes of the open model with how many of each, counted once here
                    let mut counts = std::collections::BTreeMap::<String, usize>::new();
                    for props in self.model.iter().flat_map(|m| m.props.values()) {
                        if let Some(class) = field(props, "IfcType") {
                            *counts.entry(class.to_string()).or_default() += 1;
                        }
                    }
                    self.collab.info_classes = counts.into_iter().collect();
                    // bSDD only when asked for in the list (it limits how often it answers)
                    self.collab.info_bsdd = false;
                } else if n == 2 || n == 3 {
                    // the set and property pickers are bSDD's lists: asked when one opens
                    if let Some(class) = self.collab.custom_rules().and_then(|r| r.info_rules.get(k)).map(|r| r.class.clone()) {
                        tasks.extend(ask_properties(&mut self.collab, &class, true));
                    }
                }
                return Task::batch(tasks);
            }
            Event::InfoBsdd => {
                self.collab.info_bsdd = true;
                // the dictionary's classes are asked once; again only when that failed
                if !matches!(self.collab.bsdd_classes, Some(Ok(_))) && self.collab.bsdd_asking.insert(String::new()) {
                    let dutch = l == Language::Dutch;
                    return job(move || Event::BsddClasses(crate::collab::bsdd::classes(dutch)));
                }
            }
            Event::InfoSearch(typed) => self.collab.info_search = typed,
            Event::InfoClass(k, typed) => {
                let class = typed.trim().to_string();
                if class.is_empty() {
                    return Task::none();
                }
                self.collab.info_pick = None;
                self.collab.info_search.clear();
                if let Some(rule) = Some(self.collab.custom_mut()).and_then(|r| r.info_rules.get_mut(k)) {
                    rule.class = class;
                }
            }
            Event::InfoProperty(k, p) => {
                self.collab.info_pick = None;
                self.collab.info_search.clear();
                if let Some(rule) = Some(self.collab.custom_mut()).and_then(|r| r.info_rules.get_mut(k)).filter(|_| !p.code.trim().is_empty()) {
                    // a property typed has no set: the rule keeps its own
                    if !p.set.is_empty() {
                        rule.set = p.set;
                    }
                    if rule.name.trim().is_empty() && !p.name.is_empty() {
                        rule.name = format!("{} · {}", rule.class.trim(), p.name);
                    }
                    rule.property = p.code.trim().to_string();
                }
            }
            Event::InfoCondition(k, condition) => {
                self.collab.info_pick = None;
                if let Some(rule) = Some(self.collab.custom_mut()).and_then(|r| r.info_rules.get_mut(k)) {
                    rule.condition = condition;
                }
            }
            Event::BsddClasses(found) => {
                self.collab.bsdd_asking.remove("");
                if let Err(e) = &found {
                    self.collab_note(Tone::Error, e.clone());
                }
                self.collab.bsdd_classes = Some(found);
            }
            Event::BsddProperties(key, found) => {
                self.collab.bsdd_asking.remove(&key);
                // not fatal: the property can still be typed
                if let Err(e) = &found {
                    self.collab_note(Tone::Warning, e.clone());
                }
                self.collab.bsdd_properties.insert(key, found);
            }
            Event::RemoveInfoRule(k) => {
                // the places of the rules shift: no picker stays open on another
                self.collab.info_pick = None;
                if let Some(rules) = Some(self.collab.custom_mut()).filter(|r| k < r.info_rules.len()) {
                    rules.info_rules.remove(k);
                }
            }
            Event::InfoRuleOn(k, on) => {
                if let Some(rule) = Some(self.collab.custom_mut()).and_then(|r| r.info_rules.get_mut(k)) {
                    rule.on = on;
                }
            }
            Event::InfoRuleField(k, field, typed) => {
                // a property set picked: its list closes, and a property that is not in that set
                // (as bSDD has the class) goes, to be picked again from the set
                let known = self.collab.custom_rules().and_then(|r| r.info_rules.get(k)).and_then(|r| self.collab.bsdd_properties.get(&r.class.trim().to_ascii_lowercase())).and_then(|f| f.as_ref().ok()).cloned();
                if let Some(rule) = Some(self.collab.custom_mut()).and_then(|r| r.info_rules.get_mut(k)) {
                    *[&mut rule.name, &mut rule.class, &mut rule.set, &mut rule.property, &mut rule.value, &mut rule.upto][usize::from(field.min(5))] = typed;
                    if field == 2 {
                        let fits = known.as_ref().is_none_or(|list| list.iter().any(|p| p.set.eq_ignore_ascii_case(&rule.set) && p.code == rule.property));
                        if !fits {
                            rule.property.clear();
                        }
                    }
                }
                if field == 2 {
                    self.collab.info_pick = None;
                    self.collab.discard_checks();
                }
            }
            Event::AutoRerun(on) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.auto_rerun = on;
                }
                // the rule sets run together, so one answer for all that are ticked
                for k in self.collab.clash_set_places() {
                    self.collab.rule_sets[k].auto_rerun = on;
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
                if opening {
                    self.clash_list_open(g, None);
                }
                if let Some(row) = self.collab.clashes.iter().find(|c| c.group == g).filter(|_| opening).cloned() {
                    self.collab_pick_pair(&row);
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
                // the next of the usual ones that is not there yet: structure, services,
                // architecture; after those one with a name not taken yet
                let usual = self.collab.sides.iter().filter(|s| !s.selector.is_all() && !s.label.contains(": ")).cloned().collect::<Vec<_>>();
                if let Some(rules) = self.collab.rules_mut() {
                    let free = |name: &str| !rules.disciplines.iter().any(|d| d.name == name);
                    let next = usual.into_iter().find(|s| free(&s.label)).map_or_else(
                        || {
                            let base = l.text("Discipline", "Discipline");
                            let name = (1..).map(|n| format!("{base} {n}")).find(|n| free(n)).unwrap_or_default();
                            crate::collab::rules::Discipline { name, take: Selector::default() }
                        },
                        |s| crate::collab::rules::Discipline { name: s.label, take: s.selector },
                    );
                    rules.disciplines.push(next);
                }
            }
            Event::RemoveDiscipline(k) => {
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
                // a discipline nobody named is called after its elements
                let called = |s: &Side| s.label.split_once(": ").map_or(s.label.as_str(), |(_, name)| name).to_string();
                let Some(d) = self.collab.rules().and_then(|r| r.disciplines.get(k)) else { return Task::none() };
                let numbered = d.name.strip_prefix(l.text("Discipline ", "Discipline ")).is_some_and(|n| n.parse::<u32>().is_ok());
                let unnamed = d.name.trim().is_empty() || numbered || self.collab.sides.iter().any(|s| s.selector == d.take && called(s) == d.name);
                let name = called(&side);
                let whole = side.selector.is_all();
                if let Some(d) = self.collab.rules_mut().and_then(|r| r.disciplines.get_mut(k)) {
                    d.take = side.selector;
                }
                if unnamed && !whole {
                    return self.collab_handle(Event::DisciplineName(k, name));
                }
            }
            Event::MatrixAmount(amount) => {
                if let (Some(rules), Ok(mm)) = (self.collab.rules_mut(), amount.trim().replace(',', ".").parse::<f32>()) {
                    if mm.is_finite() && (0.0..=10_000.0).contains(&mm) {
                        rules.matrix_tolerance_mm = mm;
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

/// Asks bSDD for the properties of `class` unless they are known (`again`: known to be there),
/// or being asked.
/// Names the room checks among `specs` after the rule set they come from ("Escape and fire ·
/// Door width"), so the same check with other measures reads apart.
fn name_rooms(specs: &mut [SpecificationResult], set: &str) {
    for spec in specs.iter_mut().filter(|s| s.source == bim_validator_core::RuleSource::Rooms) {
        spec.name = format!("{set} · {}", spec.name);
    }
}

/// A file's report with its room checks named after their set, from rule `start` on.
fn named_rooms(mut checked: Checked, set: &str, start: usize) -> Checked {
    if let Ok(report) = &mut checked.report {
        let report = Arc::make_mut(report);
        let start = start.min(report.specifications.len());
        name_rooms(&mut report.specifications[start..], set);
    }
    checked
}

/// How many rules each model's report holds, by the model's place.
fn spec_counts(checked: &[Checked]) -> HashMap<usize, usize> {
    checked.iter().map(|c| (c.model, c.report.as_ref().map_or(0, |r| r.specifications.len()))).collect()
}

/// Names the room checks a step added (after the counts `before`) after their set.
fn name_new_rooms(checked: &mut [Checked], before: &HashMap<usize, usize>, set: &str) {
    for c in checked.iter_mut() {
        let start = before.get(&c.model).copied().unwrap_or(0);
        if let Ok(report) = &mut c.report {
            let report = Arc::make_mut(report);
            let start = start.min(report.specifications.len());
            name_rooms(&mut report.specifications[start..], set);
        }
    }
}

fn ask_properties(state: &mut super::State, class: &str, again: bool) -> Option<Task<Message>> {
    let key = class.trim().to_ascii_lowercase();
    let known = state.bsdd_properties.get(&key).is_some_and(|found| found.is_ok() || !again);
    if key.is_empty() || known || !state.bsdd_asking.insert(key.clone()) {
        return None;
    }
    let class = class.trim().to_string();
    let dutch = state.language == Language::Dutch;
    Some(job(move || {
        let found = crate::collab::bsdd::class_properties(&class, dutch);
        Event::BsddProperties(key, found)
    }))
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
    fn a_model_left_out_takes_its_results_along_and_brings_them_back() {
        let mut app = project();
        // alone it is always checked
        let _ = app.collab_update(Event::CheckModel(0, false));
        assert!(app.checks_model(0));
        let mut steel = two_blocks();
        steel.path = "steel.ifc".into();
        app.models.push(crate::app::ModelEntry::new(Arc::new(steel), 1));
        assert!(!app.checks_model(0) && app.checks_model(1));
        let _ = app.collab_update(Event::CheckModel(0, true));
        app.collab.checked = (0..2).map(|model| Checked { model, name: format!("{model}.ifc"), report: Err("x".into()) }).collect();
        let places = |app: &App| app.collab.checked.iter().map(|c| c.model).collect::<Vec<_>>();
        let _ = app.collab_update(Event::CheckModel(0, false));
        assert_eq!(places(&app), [1]);
        let _ = app.collab_update(Event::CheckModel(0, true));
        assert_eq!(places(&app), [0, 1]);
    }

    #[test]
    fn own_checks_are_kept_or_dropped_and_every_tick_comes_off() {
        let mut app = project();
        // closed with the cross: nothing kept, nothing ticked
        for event in [Event::ShowAdvanced(true), Event::Rooms(true), Event::DropAdvanced] {
            let _ = app.collab_update(event);
        }
        assert!(!app.collab.show_advanced && !app.collab.custom_rules().unwrap().rooms.on);
        assert_eq!(app.collab.check_set_places(), [0]);
        // kept: ticked with the others, and it can be unticked, as can the last one
        for event in [Event::ShowAdvanced(true), Event::Rooms(true), Event::ShowAdvanced(false)] {
            let _ = app.collab_update(event);
        }
        let own = app.collab.custom_set.unwrap();
        assert_eq!(app.collab.check_set_places(), [0, own]);
        let _ = app.collab_update(Event::CheckSet(own, false));
        assert_eq!(app.collab.check_set_places(), [0]);
        let _ = app.collab_update(Event::CheckSet(0, false));
        assert!(app.collab.check_set_places().is_empty());
    }

    #[test]
    fn issues_of_the_same_findings_are_made_once() {
        let mut app = project();
        let mut report = partial_report("no file", "IFC4", Language::English);
        report.specifications[0].status = ValidationStatus::Failed;
        app.collab.checked = vec![Checked { model: 0, name: "house.ifc".into(), report: Ok(Arc::new(report)) }];
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!((app.collab.issues.topics.len(), app.collab.tab), (1, Tab::Issues));
        // again: none made, and the checks stay in view
        app.collab.tab = Tab::Checks;
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!((app.collab.issues.topics.len(), app.collab.tab), (1, Tab::Checks));
        // the first one closed while the rule still fails: a new one
        app.collab.issues.topics[0].status = "Closed".into();
        let _ = app.collab_update(Event::IssuesFromChecks);
        assert_eq!(app.collab.issues.topics.len(), 2);
    }

    #[test]
    fn a_finding_gets_a_box_with_room_around_it_and_the_camera_on_that_box() {
        let mut app = project();
        let full = app.fitted(app.camera).distance;
        let _ = app.collab_update(Event::Finding(0, 2));
        let cut = app.collab.clash_cut.expect("the finding's own box");
        assert!(app.section_on && app.section == Some(cut));
        let element = app.selection_bounds().unwrap();
        // room around the element on every side, not just the element
        assert!(cut.contains(Vec3::from_array(element.min) - Vec3::splat(0.4)));
        assert!(cut.contains(Vec3::from_array(element.max) + Vec3::splat(0.4)));
        let close = app.anim.unwrap().1.distance;
        assert!(close < full);
        // isolated or not, the box stays in frame
        let _ = app.collab_update(Event::Isolate(true));
        assert_eq!(app.anim.unwrap().1.distance, close);
        let _ = app.collab_update(Event::Isolate(false));
        assert_eq!(app.anim.unwrap().1.distance, close);
        // only zooming in: the box gone, and the next finding closes on it without one
        let _ = app.collab_update(Event::OnClick(OnClick::Zoom));
        assert!(!app.section_on && app.collab.clash_cut.is_none());
        let _ = app.collab_update(Event::Finding(0, 2));
        assert!(!app.section_on);
        assert_eq!(app.anim.unwrap().1.distance, close);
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

    #[test]
    fn an_own_rules_class_and_property_are_picked_from_lists() {
        use crate::collab::bsdd::{Class, Property};
        let mut app = project();
        for event in [Event::ShowAdvanced(true), Event::AddInfoRule, Event::InfoPick(Some((0, 1)))] {
            let _ = app.collab_update(event);
        }
        // the model's classes counted; bSDD only when asked for, then once
        assert_eq!(app.collab.info_pick, Some((0, 1)));
        assert_eq!(app.collab.info_classes, [("IfcPipeSegment".to_string(), 1), ("IfcWall".to_string(), 1)]);
        assert!(app.collab.bsdd_asking.is_empty());
        let _ = app.collab_update(Event::InfoBsdd);
        assert!(app.collab.info_bsdd && app.collab.bsdd_asking.contains(""));
        let _ = app.collab_update(Event::BsddClasses(Ok(vec![Class { code: "IfcWall".into(), name: "Wall".into() }])));
        assert!(app.collab.bsdd_asking.is_empty() && matches!(app.collab.bsdd_classes, Some(Ok(_))));
        let _ = app.collab_update(Event::InfoSearch("pipe".into()));
        let _ = app.collab_update(Event::InfoClass(0, " IfcPipeSegment ".into()));
        assert_eq!(app.collab.info_pick, None);
        // a class picked asks nothing: its set and property pickers ask when they open
        assert!(app.collab.info_search.is_empty() && app.collab.bsdd_asking.is_empty());
        let rule = || app.collab.custom_rules().unwrap().info_rules[0].clone();
        assert_eq!(rule().class, "IfcPipeSegment");
        let p = Property { set: "Pset_PipeSegmentTypeCommon".into(), code: "NominalDiameter".into(), name: "Nominal Diameter".into() };
        let _ = app.collab_update(Event::BsddProperties("ifcpipesegment".into(), Ok(vec![p.clone()])));
        let _ = app.collab_update(Event::InfoPick(Some((0, 3))));
        // known already: not asked again
        assert!(app.collab.bsdd_asking.is_empty());
        let _ = app.collab_update(Event::InfoProperty(0, p));
        let rule = app.collab.custom_rules().unwrap().info_rules[0].clone();
        assert_eq!((rule.set.as_str(), rule.property.as_str(), rule.name.as_str()), ("Pset_PipeSegmentTypeCommon", "NominalDiameter", "IfcPipeSegment · Nominal Diameter"));
        // a property typed keeps the rule's set
        let _ = app.collab_update(Event::InfoProperty(0, Property { set: String::new(), code: "Diameter".into(), name: String::new() }));
        let rule = app.collab.custom_rules().unwrap().info_rules[0].clone();
        assert_eq!((rule.set.as_str(), rule.property.as_str()), ("Pset_PipeSegmentTypeCommon", "Diameter"));
        let _ = app.collab_update(Event::InfoPick(Some((0, 1))));
        let _ = app.collab_update(Event::RemoveInfoRule(0));
        assert_eq!(app.collab.info_pick, None);
    }
}
