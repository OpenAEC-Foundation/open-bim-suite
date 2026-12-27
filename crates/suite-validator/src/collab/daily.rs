//! The summary of each day in the shared folder: what passed, what failed and what changed since
//! the last run of an earlier day, for everyone who can reach the folder. Nothing is sent.
//!
//! The folder `summaries` holds per day the summary as text (`2026-11-14.txt`) and what it was
//! made of (`2026-11-14.json`), for the days after it to compare with. Every run of a day writes
//! that day's anew: of a model checked twice, or by two people, the last check stands. Whether the
//! project wants it is in `daily.json`, so it holds for everyone.

use super::share::put;
use bim_validator_core::{summarize, summary_text, ReportLanguage, ValidationReport};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// How many earlier days are looked through for the last check of a model.
const LOOK_BACK: usize = 60;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Wanted {
    on: bool,
}

/// What the runs of a day gave: per model its last check, and the clashes of the last run that
/// are not accepted, by their lasting keys (none: there was no run).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Day {
    pub reports: BTreeMap<String, ValidationReport>,
    pub clashes: Option<BTreeSet<String>>,
}

impl Day {
    /// The checks without their findings: the summary counts them, and a finding for each element
    /// would make the file as large as the model.
    pub fn take_report(&mut self, model: &str, report: &ValidationReport) {
        let specifications = report.specifications.iter().map(|s| bim_validator_core::SpecificationResult { findings: Vec::new(), name: s.name.clone(), identifier: s.identifier.clone(), status: s.status, applicable_count: s.applicable_count, passed_count: s.passed_count, failed_count: s.failed_count, reasons: Vec::new(), source: s.source, severity: s.severity }).collect();
        self.reports.insert(model.to_string(), ValidationReport { schema: report.schema.clone(), ids_title: report.ids_title.clone(), status: report.status, specifications, model: None });
    }
}

fn dir(folder: &Path) -> PathBuf {
    folder.join("summaries")
}

/// Whether the project shared through `folder` keeps a summary of each day.
pub fn wanted(folder: &Path) -> bool {
    std::fs::read(dir(folder).join("daily.json")).ok().and_then(|bytes| serde_json::from_slice::<Wanted>(&bytes).ok()).is_some_and(|w| w.on)
}

pub fn want(folder: &Path, on: bool) -> Result<(), String> {
    let dir = dir(folder);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    put(&dir.join("daily.json"), &serde_json::to_vec(&Wanted { on }).map_err(|e| e.to_string())?)
}

/// The days that have a file of this kind, the last first.
fn days(folder: &Path, extension: &str) -> Vec<String> {
    let mut days: Vec<String> = std::fs::read_dir(dir(folder))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == extension))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()))
        .filter(|day| day.len() == 10 && day.bytes().enumerate().all(|(k, b)| if k == 4 || k == 7 { b == b'-' } else { b.is_ascii_digit() }))
        .collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    days
}

fn read(folder: &Path, day: &str) -> Option<Day> {
    std::fs::read(dir(folder).join(format!("{day}.json"))).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

/// The last summary there is: its day and its text.
pub fn last(folder: &Path) -> Option<(String, String)> {
    let day = days(folder, "txt").into_iter().next()?;
    let text = std::fs::read_to_string(dir(folder).join(format!("{day}.txt"))).ok()?;
    Some((day, text))
}

fn named(of: &Day) -> Vec<(String, &ValidationReport)> {
    of.reports.iter().map(|(name, report)| (name.clone(), report)).collect()
}

/// Takes a run into the summary of `day` and writes that anew, set against the days before.
pub fn take(folder: &Path, day: &str, ran: Day, l: openaec_ui::Language) -> Result<(), String> {
    let mut now = read(folder, day).unwrap_or_default();
    now.reports.extend(ran.reports);
    if ran.clashes.is_some() {
        now.clashes = ran.clashes;
    }
    // the last earlier day; from the days before that only what it does not have: the last check
    // of a model that was not checked on it, and the last clash run
    let mut before = Day::default();
    let mut against: Option<String> = None;
    for earlier in days(folder, "json").into_iter().filter(|d| d.as_str() < day).take(LOOK_BACK) {
        let Some(old) = read(folder, &earlier) else { continue };
        let first = against.is_none();
        against.get_or_insert(earlier);
        for (model, report) in old.reports {
            if first || now.reports.contains_key(&model) {
                before.reports.entry(model).or_insert(report);
            }
        }
        if before.clashes.is_none() {
            before.clashes = old.clashes;
        }
        if before.clashes.is_some() && now.reports.keys().all(|model| before.reports.contains_key(model)) {
            break;
        }
    }
    // a day of clash runs alone says nothing of the checks
    if now.reports.is_empty() {
        before.reports.clear();
    }
    let language = if l == openaec_ui::Language::Dutch { ReportLanguage::Dutch } else { ReportLanguage::English };
    let mut text = summary_text(&summarize(&named(&before), &named(&now)), day, language);
    if let Some(open) = &now.clashes {
        text += &format!("\nClashes: {} {}", open.len(), l.text("open", "open"));
        if let Some(was) = &before.clashes {
            text += &format!(" · {} {} · {} {}", open.difference(was).count(), l.text("nieuw", "new"), was.difference(open).count(), l.text("opgelost", "solved"));
        }
        text.push('\n');
    }
    if let Some(day) = against {
        text += &format!("\n{} {day}\n", l.text("Vorige dag met een controle:", "Last earlier day with a check:"));
    }
    let dir = dir(folder);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    put(&dir.join(format!("{day}.json")), &serde_json::to_vec(&now).map_err(|e| e.to_string())?)?;
    put(&dir.join(format!("{day}.txt")), text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_validator_core::{RuleSource, Severity, SpecificationResult, ValidationStatus as S};
    use openaec_ui::Language;

    fn ran(models: &[(&str, &[(&str, usize)])], clashes: Option<&[&str]>) -> Day {
        let mut day = Day { clashes: clashes.map(|keys| keys.iter().map(|k| k.to_string()).collect()), ..Day::default() };
        for (model, rules) in models {
            let specifications = rules.iter().map(|(name, failed)| SpecificationResult { name: name.to_string(), identifier: None, status: if *failed == 0 { S::Passed } else { S::Failed }, applicable_count: 10, passed_count: 10 - failed, failed_count: *failed, findings: Vec::new(), reasons: Vec::new(), source: RuleSource::ModelChecks, severity: Severity::Error }).collect();
            day.take_report(model, &ValidationReport { schema: "IFC4".into(), ids_title: String::new(), status: S::Passed, specifications, model: None });
        }
        day
    }

    #[test]
    fn each_day_has_one_summary_of_its_last_checks_against_the_day_before() {
        let folder = std::env::temp_dir().join(format!("o3v-daily-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        assert!(!wanted(&folder));
        want(&folder, true).unwrap();
        assert!(wanted(&folder) && last(&folder).is_none());
        let text = |day: &str| std::fs::read_to_string(folder.join("summaries").join(format!("{day}.txt"))).unwrap();
        // Monday: two models, by two people
        take(&folder, "2026-11-09", ran(&[("house.ifc", &[("Units", 3), ("Names", 0)])], None), Language::English).unwrap();
        take(&folder, "2026-11-09", ran(&[("pipes.ifc", &[("Units", 2)])], Some(&["a|b", "a|c"])), Language::English).unwrap();
        let monday = text("2026-11-09");
        assert!(monday.contains("house.ifc: 2 rules") && monday.contains("pipes.ifc: 1 rules") && monday.contains("Clashes: 2 open\n") && !monday.contains("Last earlier day"), "{monday}");
        // Tuesday: only the house, twice: the last check stands
        take(&folder, "2026-11-10", ran(&[("house.ifc", &[("Units", 3), ("Names", 1)])], None), Language::English).unwrap();
        take(&folder, "2026-11-10", ran(&[("house.ifc", &[("Units", 0), ("Names", 1)])], None), Language::English).unwrap();
        let tuesday = text("2026-11-10");
        assert!(tuesday.contains("Solved since the last run (1): Units") && tuesday.contains("Failing since the last run (1): Names") && tuesday.contains("pipes.ifc: not in this run."), "{tuesday}");
        // Thursday: the pipes are set against Monday, the last day they were checked, and so are the clashes
        take(&folder, "2026-11-12", ran(&[("pipes.ifc", &[("Units", 1)])], Some(&["a|c", "x|y"])), Language::English).unwrap();
        let thursday = text("2026-11-12");
        assert!(thursday.contains("Still failing (1): Units Units (2 -> 1)") && thursday.contains("Clashes: 2 open · 1 new · 1 solved"), "{thursday}");
        assert!(thursday.contains("check: 2026-11-10") && !thursday.contains("No run before"), "{thursday}");
        assert_eq!(last(&folder).unwrap(), ("2026-11-12".to_string(), thursday));
        want(&folder, false).unwrap();
        assert!(!wanted(&folder));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
