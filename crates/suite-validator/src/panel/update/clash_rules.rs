//! The clash tests: which rule sets run, and what each test asks.

use super::*;

#[easy_ext::ext(ClashRulesEventsExt)]
pub(super) impl App {
    fn on_clash_rules(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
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
            Event::AutoRerun(on) => {
                if let Some(rules) = self.collab.rules_mut() {
                    rules.auto_rerun = on;
                }
                // the rule sets run together, so one answer for all that are ticked
                for k in self.collab.clash_set_places() {
                    self.collab.rule_sets[k].auto_rerun = on;
                }
            }
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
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
}
