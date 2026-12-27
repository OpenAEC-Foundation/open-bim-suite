//! The clashes: a run, the list and its groups, what is decided of them, the issues made of them.

use super::*;

#[easy_ext::ext(ClashesEventsExt)]
pub(super) impl App {
    fn on_clashes(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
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
            Event::ClashComment(on, typed) => self.collab.clash_comment = Some((on, typed)),
            Event::AddClashComment(on) => {
                let typed = self.collab.clash_comment.take_if(|(at, _)| *at == on).map(|(_, text)| text).unwrap_or_default();
                if typed.trim().is_empty() {
                    return Task::none();
                }
                // of a group each clash has it: it stays with them when they are grouped otherwise
                let said = crate::collab::rules::ClashComment { id: bim_bcf::issues::new_guid(), author: self.collab.author.clone(), date: bim_bcf::issues::now(), text: typed.trim().to_string() };
                for (k, clash) in self.collab.clashes.iter_mut().enumerate() {
                    if match on { ClashPart::One(at) => k == at, ClashPart::Group(g) => clash.group == g } {
                        clash.comments.push(said.clone());
                    }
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
            Event::ClashSelection => {
                if self.collab.checking || self.model.is_none() { return Task::none(); }
                let ids: Vec<u64> = self.sel.items().iter().filter_map(|item| if let Pickable::Element(id) = item { Some(*id) } else { None }).collect();
                if ids.is_empty() {
                    self.collab_note(Tone::Warning, l.text("Selecteer eerst de elementen die je wilt clashen.", "Select the elements to clash first."));
                    return Task::none();
                }
                if let Some(short) = self.model.as_ref().and_then(|model| clash_shortage(model, &self.collab.clash_kept)) {
                    self.collab_note(Tone::Error, shortage_words(short, l));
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
                if let Some(short) = self.model.as_ref().and_then(|model| clash_shortage(model, &self.collab.clash_kept)) {
                    self.collab_note(Tone::Error, shortage_words(short, l));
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
                        let most = self.collab.most_clashes();
                        self.collab_note(Tone::Warning, format!("{} {most} {}", l.text("Alleen de eerste", "Only the first"), l.text("clashes per test zijn bewaard: maak de test strenger of verhoog het maximum onder de tests.", "clashes of a test are kept: make it narrower or raise the maximum under the tests.")));
                    }
                    self.collab_take_clashes(&mut rows);
                    self.group_rows(&mut rows, self.collab.grouping);
                    self.collab.clashes = rows;
                    self.collab.clash_comment = None;
                    self.collab.open_group = None;
                    if !self.collab.cancel.load(Ordering::Relaxed) {
                        self.collab_daily(false, true);
                    }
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
                let mut there = 0;
                for group in self.collab_groups().into_iter().take(1000) {
                    let rows: Vec<&ClashRow> = group.iter().map(|&k| &self.collab.clashes[k]).filter(|c| c.decision != Decision::Accepted).collect();
                    let mut topic = match rows.as_slice() {
                        [] => continue,
                        [one] => self.collab_clash_topic(one, l),
                        more => self.collab_group_topic(more, l),
                    };
                    // its identifier is made of its clashes (each its test and its two elements,
                    // by the keys they keep between versions): the same clashes made into
                    // issues again are the issue that is there, unless that one was closed
                    let mut keys: Vec<(&str, String)> = rows.iter().map(|r| (r.rule.as_str(), if r.key.is_empty() { self.collab_clash_key(r) } else { r.key.clone() })).collect();
                    keys.sort_unstable();
                    let mut round = 0u32;
                    let guid = loop {
                        let key = serde_json::to_vec(&("clashes", &keys, round)).unwrap_or_default();
                        let guid = bim_bcf::issues::check_guid(&key);
                        match self.collab.issues.topics.iter().find(|t| t.guid == guid) {
                            Some(t) if closed(&t.status) => round += 1,
                            Some(_) => break None,
                            None => break Some(guid),
                        }
                    };
                    let Some(guid) = guid else {
                        there += 1;
                        continue;
                    };
                    // (two clashes of one test on the same pair in this press are two issues)
                    if !topics.iter().any(|t| t.guid == guid) {
                        topic.guid = guid;
                    }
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
                let mut said = format!("{made} {}", l.text("issues gemaakt", "issues made"));
                if there > 0 {
                    said += &format!(" · {there} {}", l.text("bestonden al", "were there already"));
                }
                self.collab_note(Tone::Success, said);
                return self.collab_clash_shot_next();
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
                (self.collab.clash, self.collab.open_group, self.collab.clash_comment) = (None, None, None);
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
            Event::ShowResolved(on) => self.collab.show_resolved = on,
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
                    self.collab.clash_comment = None;
                }
            }
            Event::GroupBy(choice) => {
                self.collab.grouping = choice.0;
                let mut rows = std::mem::take(&mut self.collab.clashes);
                self.group_rows(&mut rows, choice.0);
                self.collab.clashes = rows;
                self.collab.clash = None;
                self.collab.open_group = None;
                self.collab.clash_comment = None;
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
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
    }
}
