//! The files of the Validator: issues, IDS and rule sets opened and saved, a BCF file sent, the reports and the house they are in the style of.

use super::*;

#[easy_ext::ext(FilesEventsExt)]
pub(super) impl App {
    fn on_files(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
            Event::Open(kind) => {
                let (name, extensions): (&str, &[&str]) = match kind {
                    File::Bcf => ("BCF, IFCX", &["bcfzip", "bcf", "ifcx"]),
                    File::Ids => ("IDS", &["ids"]),
                    File::Rules => ("Rule set", &["json"]),
                };
                let (name, extensions) = (name.to_string(), extensions.iter().map(|e| e.to_string()).collect::<Vec<_>>());
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter(&name, &extensions), false, move |path| Message::Collab(Event::Opened(kind, path)));
            }
            Event::Opened(_, None) => {}
            Event::Opened(File::Bcf, Some(path)) => match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| Issues::read_any(&bytes)) {
                Ok(issues) => {
                    self.collab_clear_markup();
                    let before = self.collab.issues.clone();
                    let count = issues.topics.len();
                    let unread = issues.unread.clone();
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
                    // what of the file is damaged is named beside what did come in
                    if let (false, Some((tone, said))) = (unread.is_empty(), &mut self.collab.notice) {
                        *tone = Tone::Warning;
                        *said += &format!(" · {} {}", l.text("niet gelezen, beschadigd:", "not read, damaged:"), unread.iter().map(|u| u.to_string()).collect::<Vec<_>>().join("; "));
                    }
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
                    let dialog = rfd::AsyncFileDialog::new().add_filter("BCF", &["bcfzip"]).add_filter("IFCX", &["ifcx"]).set_file_name("issues.bcfzip");
                    match at.as_ref().and_then(|p| Some((p.parent()?, p.file_name()?))) {
                        Some((folder, name)) => dialog.set_directory(folder).set_file_name(name.to_string_lossy()),
                        None => dialog,
                    }
                };
                return ask_file(make, true, |path| Message::Collab(Event::SaveIssuesTo(path)));
            }
            // the issues ticked or the one picked, alone in a file: the project's own file stays as it was
            Event::SaveSelection => {
                let chosen = self.collab.issues_chosen();
                let title = self.collab.issues.topics.iter().find(|t| chosen.first() == Some(&t.guid)).map(|t| t.title.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect::<String>()).unwrap_or_default();
                let name = if chosen.len() > 1 { format!("issues-{}.bcf", chosen.len()) } else { format!("issue-{title}.bcf") };
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("BCF", &["bcf", "bcfzip"]).add_filter("IFCX", &["ifcx"]).set_file_name(name.clone()), true, |path| Message::Collab(Event::SaveSelectionTo(path)));
            }
            Event::SaveSelectionTo(Some(path)) => {
                let chosen = self.collab.issues_chosen();
                let out = self.collab.issues.only(|t| chosen.contains(&t.guid));
                if out.topics.is_empty() {
                    self.collab_note(Tone::Error, l.text("Vink eerst issues aan of kies er een in de lijst.", "Tick issues or pick one in the list first."));
                } else {
                    match write_issues(&out, self.collab.bcf3, &path, true, true) {
                        Ok(()) => self.collab_note(Tone::Success, format!("{} {} ({} issues)", l.text("Opgeslagen:", "Saved:"), path.display(), out.topics.len())),
                        Err(e) => self.collab_note(Tone::Error, e),
                    }
                }
            }
            Event::Bcf3(on) => self.collab.bcf3 = on,
            Event::Party(name) => self.collab.party = name,
            Event::SendOpen(on) => self.collab.send_open = on,
            Event::Send => {
                let party: String = self.collab.party.trim().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
                let name = format!("issues-{}{}.bcf", if party.is_empty() { String::new() } else { format!("{party}-") }, &bim_bcf::issues::now()[..10]);
                return ask_file(move || rfd::AsyncFileDialog::new().add_filter("BCF", &["bcf", "bcfzip"]).add_filter("IFCX", &["ifcx"]).set_file_name(name.clone()), true, |path| Message::Collab(Event::SendTo(path)));
            }
            Event::SendTo(Some(path)) => {
                // what was ticked goes as it was ticked, closed or not
                let (open_only, ticked) = (self.collab.send_open, self.collab.issues_ticked());
                let out = self.collab.issues.only(|t| if ticked.is_empty() { !open_only || !closed(&t.status) } else { ticked.contains(&t.guid) });
                match write_issues(&out, self.collab.bcf3, &path, true, true) {
                    Ok(()) => {
                        let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        self.collab_note(Tone::Success, format!("{} {} ({} issues)", l.text("Verstuurd als", "Sent as"), path.display(), out.topics.len()));
                        self.collab.exchanges.insert(0, Exchange { incoming: false, file, party: self.collab.party.trim().to_string(), date: bim_bcf::issues::now(), issues: out.topics.len(), added: 0, updated: 0 });
                    }
                    Err(e) => self.collab_note(Tone::Error, e),
                }
            }
            Event::SaveIssuesTo(Some(path)) => match write_issues(&self.collab.issues, self.collab.bcf3, &path, false, true) {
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
            Event::ExportIssues => return self.collab_handle(Event::Export(Report::IssuesHtml)),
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
            Event::ExportOpen(on) => self.collab.export_open = on,
            Event::House(..) | Event::HouseLogoIs(_) | Event::HouseLogoOff => {
                self.collab.dialog_open = false;
                match event {
                    Event::House(0, typed) => self.collab.house.company = typed,
                    Event::House(_, typed) => self.collab.house.accent = typed,
                    Event::HouseLogoIs(Some(path)) => self.collab.house.logo = Some(path),
                    Event::HouseLogoOff => self.collab.house.logo = None,
                    _ => {}
                }
                if let (Some(file), Ok(bytes)) = (house_file(), serde_json::to_vec_pretty(&self.collab.house)) {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(file, bytes);
                }
            }
            Event::HouseLogo => {
                self.collab.dialog_open = true;
                return Task::perform(async { rfd::AsyncFileDialog::new().add_filter("Logo", &["svg", "png", "jpg", "jpeg"]).pick_file().await.map(|f| f.path().to_path_buf()) }, |file| Message::Collab(Event::HouseLogoIs(file)));
            }
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
    }
}
