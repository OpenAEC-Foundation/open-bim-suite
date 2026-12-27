//! The model checks: which run, their settings, a run and what it found, the issues made of that.

use super::*;
use crate::app::kinds::validator::state::IssuesPer;

#[easy_ext::ext(ChecksEventsExt)]
pub(super) impl App {
    fn on_checks(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
            Event::OnlyFailed(on) => self.collab.only_failed = on,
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
                    .filter(|&(k, e)| self.checks_model(k) && checkable_ifc(&e.model.path))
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
                    if !self.collab.cancel.load(Ordering::Relaxed) {
                        self.collab_daily(true, false);
                    }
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
                      let all: Vec<&bim_validator_core::Finding> = spec.findings.iter().filter(|f| f.status == ValidationStatus::Failed).collect();
                      // the issues of this rule: one with all that fails, one for each element, or
                      // one for each storey; a rule that fails with no element named is one issue
                      let mut groups: Vec<(Option<String>, Vec<&bim_validator_core::Finding>)> = Vec::new();
                      match self.collab.issues_per {
                          IssuesPer::Finding if !all.is_empty() => {
                              groups.extend(all.iter().map(|f| (Some(f.name.clone().filter(|n| !n.trim().is_empty()).map_or_else(|| format!("{} #{}", f.entity_type, f.express_id), |n| format!("{n} ({})", f.entity_type))), vec![*f])));
                          }
                          IssuesPer::RuleStorey if !all.is_empty() => {
                              for f in &all {
                                  let storey = f.storey.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| l.text("geen bouwlaag", "no storey").to_string());
                                  match groups.iter_mut().find(|(s, _)| s.as_deref() == Some(storey.as_str())) {
                                      Some((_, list)) => list.push(f),
                                      None => groups.push((Some(storey), vec![*f])),
                                  }
                              }
                          }
                          _ => groups.push((None, all)),
                      }
                      for (of, failed) in groups {
                        let whole = of.is_none();
                        let title = match &of {
                            Some(of) => format!("{}: {} · {of}", c.name, spec.name),
                            None => format!("{}: {}", c.name, spec.name),
                        };
                        let mut topic = Topic::new(&title, &author);
                        topic.kind = if spec.severity == Severity::Warning { "Remark".into() } else { "Issue".into() };
                        topic.priority = if spec.severity == Severity::Warning { "Low".into() } else { "Normal".into() };
                        topic.labels = spec.identifier.iter().cloned().collect();
                        let mut reasons = spec.reasons.clone();
                        reasons.extend(failed.iter().map(|f| f.explanation(l == Language::Dutch)));
                        reasons.dedup();
                        let count = if whole { spec.failed_count } else { failed.len() };
                        topic.description = format!("{count} {}\n{}", l.text("elementen voldoen niet.", "elements fail."), reasons.into_iter().take(5).collect::<Vec<_>>().join("\n"));
                        let mut view = Viewpoint::new();
                        view.selection = failed.iter().filter_map(|f| f.global_id.clone()).take(2000).collect();
                        let same = |t: &Topic| t.title == topic.title && !closed(&t.status) && t.viewpoints.first().is_some_and(|v| v.selection == view.selection);
                        if self.collab.issues.topics[..before].iter().any(same) {
                            there += 1;
                            continue;
                        }
                        // its identifier is made of the rule and of what fails it, so the issue
                        // of the same failures is the same issue: after a check run again
                        // whatever it was called since, and when someone else makes it too. One
                        // closed while the rule still fails is followed by a next one
                        let mut failures: Vec<(Option<&str>, Option<u32>, &str, &str)> =
                            failed.iter().map(|f| (f.global_id.as_deref(), f.global_id.is_none().then_some(f.express_id), f.facet.as_str(), f.reason.as_str())).collect();
                        failures.sort_unstable();
                        let of_rule = whole.then_some((spec.failed_count, &spec.reasons));
                        let mut round = 0u32;
                        let guid = loop {
                            let key = serde_json::to_vec(&(&c.name, &spec.source, &spec.identifier, &spec.name, &spec.severity, &of_rule, &failures, round)).unwrap_or_default();
                            let guid = bim_bcf::issues::check_guid(&key);
                            match self.collab.issues.topics[..before].iter().find(|t| t.guid == guid) {
                                Some(t) if closed(&t.status) => round += 1,
                                Some(_) => break None,
                                None => break Some(guid),
                            }
                        };
                        let Some(guid) = guid else {
                            there += 1;
                            continue;
                        };
                        // (two rules of one name that fail alike in this press are two issues)
                        if !self.collab.issues.topics[before..].iter().any(|t| t.guid == guid) {
                            topic.guid = guid;
                        }
                        topic.viewpoints.push(view);
                        self.collab.issues.topics.push(topic);
                        made += 1;
                      }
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
            Event::ResultsFull(on) => self.collab.results_full = on,
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
    }
}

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
