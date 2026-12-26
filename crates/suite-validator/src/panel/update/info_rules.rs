//! One's own information rules, with the pickers of their class and property and what bSDD gives for those.

use super::*;

#[easy_ext::ext(InfoRulesEventsExt)]
pub(super) impl App {
    fn on_info_rules(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
            Event::RemoveAllInfoRules => {
                self.collab.info_pick = None;
                self.collab.custom_mut().info_rules.clear();
            }
            Event::AddInfoRule => {
                if let Some(rules) = Some(self.collab.custom_mut()) {
                    rules.info_rules.push(crate::collab::rules::InfoRule::default());
                }
            }
            Event::Bsdd(k) => {
                let Some((class, set)) = self.collab.custom_rules().and_then(|r| r.info_rules.get(k)).map(|r| (r.class.clone(), r.set.trim().to_string())) else { return Task::none() };
                self.collab.running = true;
                let dutch = l == Language::Dutch;
                return job(move || {
                    let found = crate::collab::bsdd::class_properties(&class, dutch);
                    Event::BsddGave(class, set, found)
                });
            }
            Event::BsddGave(class, set, found) => {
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
                            // with a property set typed only its properties: a class has hundreds
                            for p in properties.into_iter().filter(|p| set.is_empty() || p.set.eq_ignore_ascii_case(&set)) {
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
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
    }
}

/// Asks bSDD for the properties of `class` unless they are known (`again`: known to be there),
/// or being asked.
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
