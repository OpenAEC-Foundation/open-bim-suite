//! A short summary of a check run, set against the run before: what passed, what failed, and
//! which rules started or stopped failing since. The summary is made of two sets of reports;
//! where it goes, and how often, is for whoever runs the check.

use crate::html::ReportLanguage;
use crate::{Severity, SpecificationResult, ValidationReport, ValidationStatus as S};
use serde::Serialize;

/// A rule that fails, with how many elements fail it now and before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleChange {
    /// The rule's code, else its name.
    pub id: String,
    pub name: String,
    /// Elements failing it in the run before (0 when it was not there or passed).
    pub before: usize,
    /// Elements failing it now (0 when it passes or is gone).
    pub after: usize,
}

/// One model's summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelOutcome {
    pub model: String,
    pub rules: usize,
    pub passed: usize,
    /// Rules of normative severity that fail, and rules of practice that fail.
    pub failed: usize,
    pub warnings: usize,
    pub not_checkable: usize,
    /// Whether the run before had this model: without it the three lists below are empty.
    pub compared: bool,
    /// Failing now, not failing before.
    pub started: Vec<RuleChange>,
    /// Failing before, not failing now.
    pub solved: Vec<RuleChange>,
    /// Failing both times.
    pub still: Vec<RuleChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct Summary {
    pub models: Vec<ModelOutcome>,
    /// Models the run before had and this one has not.
    pub gone: Vec<String>,
}

fn key(s: &SpecificationResult) -> String {
    s.identifier.clone().filter(|i| !i.is_empty()).unwrap_or_else(|| s.name.clone())
}

fn failing(s: &SpecificationResult) -> bool {
    s.status == S::Failed
}

/// The summary of `now` (a report per model name) against `before`, the run before.
pub fn summarize(before: &[(String, &ValidationReport)], now: &[(String, &ValidationReport)]) -> Summary {
    let mut out = Summary::default();
    for (model, report) in now {
        let specs = &report.specifications;
        let count = |f: &dyn Fn(&SpecificationResult) -> bool| specs.iter().filter(|s| f(s)).count();
        let mut m = ModelOutcome {
            model: model.clone(),
            rules: specs.len(),
            passed: count(&|s| s.status == S::Passed),
            failed: count(&|s| failing(s) && s.severity == Severity::Error),
            warnings: count(&|s| failing(s) && s.severity == Severity::Warning),
            not_checkable: count(&|s| s.status == S::NotCheckable),
            compared: false,
            started: Vec::new(),
            solved: Vec::new(),
            still: Vec::new(),
        };
        if let Some((_, old)) = before.iter().find(|(name, _)| name == model) {
            m.compared = true;
            let change = |s: &SpecificationResult, before: usize, after: usize| RuleChange { id: key(s), name: s.name.clone(), before, after };
            for s in specs.iter().filter(|s| failing(s)) {
                match old.specifications.iter().find(|o| key(o) == key(s)).filter(|o| failing(o)) {
                    Some(o) => m.still.push(change(s, o.failed_count, s.failed_count)),
                    None => m.started.push(change(s, 0, s.failed_count)),
                }
            }
            for o in old.specifications.iter().filter(|o| failing(o)) {
                if !specs.iter().any(|s| key(s) == key(o) && failing(s)) {
                    m.solved.push(change(o, o.failed_count, 0));
                }
            }
        }
        out.models.push(m);
    }
    out.gone = before.iter().filter(|(name, _)| !now.iter().any(|(n, _)| n == name)).map(|(name, _)| name.clone()).collect();
    out
}

fn list(changes: &[RuleChange], with_counts: bool) -> String {
    changes
        .iter()
        .map(|c| match (with_counts, c.before == c.after) {
            (true, false) => format!("{} {} ({} -> {})", c.id, c.name, c.before, c.after),
            _ => format!("{} {}", c.id, c.name),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The summary as plain text, headed by `date`.
pub fn summary_text(summary: &Summary, date: &str, l: ReportLanguage) -> String {
    let t = |en: &'static str, nl: &'static str| if l == ReportLanguage::Dutch { nl } else { en };
    let mut out = format!("{} {date}\n", t("Check summary", "Samenvatting controle"));
    if summary.models.is_empty() {
        out.push_str(t("No model was checked.\n", "Er is geen model gecontroleerd.\n"));
    }
    for m in &summary.models {
        out.push_str(&format!(
            "\n{}: {} {}, {} {}, {} {}, {} {}, {} {}\n",
            m.model,
            m.rules,
            t("rules", "regels"),
            m.passed,
            t("passed", "geslaagd"),
            m.failed,
            t("failed", "afgekeurd"),
            m.warnings,
            t("warnings", "waarschuwingen"),
            m.not_checkable,
            t("not checkable", "niet controleerbaar")
        ));
        if !m.compared {
            out.push_str(&format!("  {}\n", t("No run before to compare with.", "Geen vorige run om mee te vergelijken.")));
            continue;
        }
        let line = |label: &str, changes: &[RuleChange], counts: bool| {
            if changes.is_empty() {
                String::new()
            } else {
                format!("  {label} ({}): {}\n", changes.len(), list(changes, counts))
            }
        };
        let started = line(t("Failing since the last run", "Nieuw afgekeurd sinds de vorige run"), &m.started, false);
        let solved = line(t("Solved since the last run", "Opgelost sinds de vorige run"), &m.solved, false);
        let still = line(t("Still failing", "Nog steeds afgekeurd"), &m.still, true);
        if started.is_empty() && solved.is_empty() && still.is_empty() {
            out.push_str(&format!("  {}\n", t("Nothing failed, now or in the run before.", "Niets afgekeurd, nu en in de vorige run.")));
        }
        out.push_str(&started);
        out.push_str(&solved);
        out.push_str(&still);
    }
    for g in &summary.gone {
        out.push_str(&format!("\n{g}: {}\n", t("not in this run.", "niet in deze run.")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RuleSource;

    fn spec(id: &str, name: &str, status: S, severity: Severity, failed: usize) -> SpecificationResult {
        SpecificationResult { name: name.into(), identifier: Some(id.into()), status, applicable_count: 10, passed_count: 10 - failed, failed_count: failed, findings: Vec::new(), reasons: Vec::new(), source: RuleSource::ModelChecks, severity }
    }

    fn report(specs: Vec<SpecificationResult>) -> ValidationReport {
        ValidationReport { schema: "IFC4".into(), ids_title: String::new(), status: S::Passed, specifications: specs, model: None }
    }

    fn yesterday() -> ValidationReport {
        report(vec![
            spec("A1", "GlobalIds", S::Failed, Severity::Error, 8),
            spec("A2", "Units", S::Failed, Severity::Error, 2),
            spec("A3", "Storeys", S::Passed, Severity::Error, 0),
            spec("A4", "Names", S::Failed, Severity::Warning, 3),
        ])
    }

    fn today() -> ValidationReport {
        report(vec![
            spec("A1", "GlobalIds", S::Failed, Severity::Error, 5),
            spec("A2", "Units", S::Passed, Severity::Error, 0),
            spec("A3", "Storeys", S::Failed, Severity::Error, 1),
            spec("A4", "Names", S::Failed, Severity::Warning, 3),
            spec("A5", "Materials", S::NotCheckable, Severity::Error, 0),
        ])
    }

    #[test]
    fn a_run_is_counted_and_set_against_the_run_before() {
        let (old, new) = (yesterday(), today());
        let s = summarize(&[("house.ifc".into(), &old)], &[("house.ifc".into(), &new)]);
        let m = &s.models[0];
        // five rules: one passes (Units), two fail as errors (GlobalIds, Storeys), one as a warning (Names), one cannot be checked
        assert_eq!((m.rules, m.passed, m.failed, m.warnings, m.not_checkable), (5, 1, 2, 1, 1));
        assert!(m.compared);
        // Storeys passed and fails now; Units failed and passes now; GlobalIds and Names fail both times
        assert_eq!(m.started.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["A3"]);
        assert_eq!(m.solved.iter().map(|c| (c.id.as_str(), c.before)).collect::<Vec<_>>(), [("A2", 2)]);
        assert_eq!(m.still.iter().map(|c| (c.id.as_str(), c.before, c.after)).collect::<Vec<_>>(), [("A1", 8, 5), ("A4", 3, 3)]);
        assert!(s.gone.is_empty());
    }

    #[test]
    fn a_model_without_a_run_before_is_counted_alone_and_one_that_went_is_named() {
        let (old, new) = (yesterday(), today());
        let s = summarize(&[("old.ifc".into(), &old)], &[("new.ifc".into(), &new)]);
        assert!(!s.models[0].compared && s.models[0].started.is_empty() && s.models[0].still.is_empty());
        assert_eq!(s.models[0].failed, 2);
        assert_eq!(s.gone, ["old.ifc"]);
        // no run before at all
        assert!(!summarize(&[], &[("new.ifc".into(), &new)]).models[0].compared);
    }

    #[test]
    fn the_summary_reads_in_both_languages() {
        let (old, new) = (yesterday(), today());
        let s = summarize(&[("house.ifc".into(), &old)], &[("house.ifc".into(), &new)]);
        let en = summary_text(&s, "2026-12-03", ReportLanguage::English);
        assert!(en.starts_with("Check summary 2026-12-03\n"), "{en}");
        assert!(en.contains("house.ifc: 5 rules, 1 passed, 2 failed, 1 warnings, 1 not checkable"), "{en}");
        assert!(en.contains("Failing since the last run (1): A3 Storeys"), "{en}");
        assert!(en.contains("Solved since the last run (1): A2 Units"), "{en}");
        assert!(en.contains("Still failing (2): A1 GlobalIds (8 -> 5); A4 Names"), "{en}");
        let nl = summary_text(&s, "2026-12-03", ReportLanguage::Dutch);
        assert!(nl.contains("5 regels, 1 geslaagd, 2 afgekeurd") && nl.contains("Opgelost sinds de vorige run (1)"), "{nl}");
    }
}
