//! Which issues the list shows, in what order and under what headings, and which of them are
//! ticked to be saved or sent together.

use super::*;
use crate::app::kinds::validator::state::{IssueGrouping, IssueOrder};

/// The ways to order the issues, as the list to choose from says them.
pub(crate) fn issue_orders(l: Language) -> Vec<Choice> {
    IssueOrder::ALL
        .iter()
        .enumerate()
        .map(|(k, order)| {
            let name = match order {
                IssueOrder::AsKept => l.text("Volgorde van het bestand", "Order of the file"),
                IssueOrder::Title => l.text("Titel", "Title"),
                IssueOrder::Status => l.text("Status", "Status"),
                IssueOrder::Priority => l.text("Prioriteit, hoogste eerst", "Priority, highest first"),
                IssueOrder::Assigned => l.text("Toegewezen aan", "Assigned to"),
                IssueOrder::Due => l.text("Uiterste datum, eerste eerst", "Due date, first first"),
                IssueOrder::Changed => l.text("Laatst gewijzigd eerst", "Last changed first"),
            };
            Choice(k, name.to_string())
        })
        .collect()
}

/// The ways to group the issues, as the list to choose from says them.
pub(crate) fn issue_groupings(l: Language) -> Vec<Choice> {
    IssueGrouping::ALL
        .iter()
        .enumerate()
        .map(|(k, by)| {
            let name = match by {
                IssueGrouping::Off => l.text("Niet groeperen", "No groups"),
                IssueGrouping::Status => l.text("Status", "Status"),
                IssueGrouping::Priority => l.text("Prioriteit", "Priority"),
                IssueGrouping::Kind => l.text("Soort", "Type"),
                IssueGrouping::Assigned => l.text("Toegewezen aan", "Assigned to"),
                IssueGrouping::Label => l.text("Label", "Label"),
            };
            Choice(k, name.to_string())
        })
        .collect()
}

/// The place of a status or priority among those BCF names, in the words of the interface so
/// that `Active` stands with `Open`; one of another party's own comes after them.
fn rank(names: &[&str], label: fn(&str, Language) -> String, value: &str) -> usize {
    names.iter().position(|n| label(n, Language::English) == label(value, Language::English)).unwrap_or(names.len())
}

fn urgency(priority: &str) -> usize {
    // the highest first; none, and those of another party's own, last
    match rank(&PRIORITIES, priority_label, priority) {
        k if k < PRIORITIES.len() => PRIORITIES.len() - 1 - k,
        k => k,
    }
}

#[easy_ext::ext(IssueListExt)]
pub impl State {
    /// Whether the list shows this issue: it holds what is searched for, and has the status and
    /// the person the list is narrowed to.
    fn issue_shows(&self, t: &Topic) -> bool {
        let l = self.language;
        let needle = self.search.trim().to_lowercase();
        let said = [&t.title, &t.description, &t.assigned_to, &t.kind].iter().any(|s| s.to_lowercase().contains(&needle)) || t.labels.iter().any(|s| s.to_lowercase().contains(&needle));
        let me = self.author.trim().to_lowercase();
        let mine = !self.only_mine || (!me.is_empty() && t.assigned_to.to_lowercase().contains(&me));
        let status = self.status_filter.is_empty() || status_label(&t.status, l) == status_label(&self.status_filter, l);
        let whose = self.assignee_filter.is_empty() || t.assigned_to == self.assignee_filter;
        (needle.is_empty() || said) && (self.show_closed || !closed(&t.status)) && mine && status && whose
    }

    /// The heading the issue stands under in the list.
    fn issue_heading(&self, t: &Topic) -> String {
        let l = self.language;
        let or = |value: String, none: &str| if value.trim().is_empty() { none.to_string() } else { value };
        match self.issue_grouping {
            IssueGrouping::Off => String::new(),
            IssueGrouping::Status => or(status_label(&t.status, l), l.text("Zonder status", "No status")),
            IssueGrouping::Priority => or(priority_label(&t.priority, l), l.text("Zonder prioriteit", "No priority")),
            IssueGrouping::Kind => or(kind_label(&t.kind, l), l.text("Zonder soort", "No type")),
            IssueGrouping::Assigned => or(t.assigned_to.trim().to_string(), l.text("Niet toegewezen", "Not assigned")),
            // an issue stands in the list once: under the first of its labels
            IssueGrouping::Label => or(t.labels.first().cloned().unwrap_or_default(), l.text("Zonder label", "No label")),
        }
    }

    /// The issues the list shows, in the order chosen, those of a group after each other.
    fn issues_listed(&self) -> Vec<&Topic> {
        let mut shown: Vec<&Topic> = self.issues.topics.iter().filter(|t| self.issue_shows(t)).collect();
        // an empty name or date comes after the ones that say something
        let words = |s: &str| (s.trim().is_empty(), s.trim().to_lowercase());
        match self.issue_order {
            IssueOrder::AsKept => {}
            IssueOrder::Title => shown.sort_by_key(|t| words(&t.title)),
            IssueOrder::Status => shown.sort_by_key(|t| rank(&STATUSES, status_label, &t.status)),
            IssueOrder::Priority => shown.sort_by_key(|t| urgency(&t.priority)),
            IssueOrder::Assigned => shown.sort_by_key(|t| words(&t.assigned_to)),
            IssueOrder::Due => shown.sort_by_key(|t| words(&t.due_date)),
            IssueOrder::Changed => shown.sort_by_key(|t| std::cmp::Reverse(bim_bcf::issues::moment(t.stamp()))),
        }
        // the sorts keep the order of what is equal, so within a group the order chosen stands
        match self.issue_grouping {
            IssueGrouping::Off => {}
            IssueGrouping::Status => shown.sort_by_key(|t| (rank(&STATUSES, status_label, &t.status), words(&self.issue_heading(t)))),
            IssueGrouping::Priority => shown.sort_by_key(|t| (urgency(&t.priority), words(&self.issue_heading(t)))),
            IssueGrouping::Kind => shown.sort_by_key(|t| (t.kind.trim().is_empty(), words(&self.issue_heading(t)))),
            IssueGrouping::Assigned => shown.sort_by_key(|t| words(&t.assigned_to)),
            IssueGrouping::Label => shown.sort_by_key(|t| words(t.labels.first().map_or("", String::as_str))),
        }
        shown
    }

    /// The issues ticked in the list that are still there, by their guids.
    fn issues_ticked(&self) -> Vec<String> {
        self.issues.topics.iter().filter(|t| self.ticked.contains(&t.guid)).map(|t| t.guid.clone()).collect()
    }

    /// The issues to save on their own: those ticked, else the one picked.
    fn issues_chosen(&self) -> Vec<String> {
        let ticked = self.issues_ticked();
        if !ticked.is_empty() {
            return ticked;
        }
        self.topic.iter().filter(|g| self.issues.topics.iter().any(|t| &t.guid == *g)).cloned().collect()
    }
}
