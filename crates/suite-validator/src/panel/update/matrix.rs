//! The disciplines and the matrix of those tested against each other.

use super::*;

#[easy_ext::ext(MatrixEventsExt)]
pub(super) impl App {
    fn on_matrix(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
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
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
    }
}
