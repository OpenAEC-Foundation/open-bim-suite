//! Validation without a window or graphics adapter. Each request owns its
//! model and rules, independently of any interactive project.
use super::{loaders, App, Language};
use crate::app::collab::CommandsExt;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{path::PathBuf, sync::Arc};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    path: PathBuf,
    #[serde(default)]
    ids: Vec<PathBuf>,
    rules: Option<String>,
    #[serde(default)]
    reports: Vec<PathBuf>,
    issues: Option<PathBuf>,
    /// What each issue holds: rule (as left out), finding or rule-storey.
    issues_per: Option<String>,
    language: Option<String>,
}

pub(crate) fn execute(cmd: &str, args: Value) -> Result<Value, String> {
    let confine = |p: &PathBuf| crate::managed::confine(p);
    if cmd == "optimize_ifc" {
        let path = |key: &str| {
            crate::managed::confine(std::path::Path::new(
                args[key].as_str().ok_or_else(|| format!("missing {key}"))?,
            ))
        };
        let out = path("output")?;
        let (before, after) = crate::app::collab::optimizer::optimize(&path("path")?, &out)?;
        return Ok(json!({"output":out,"original_bytes":before,"optimized_bytes":after}));
    }
    if cmd != "validate_ifc" {
        return Err("unknown headless request".into());
    }
    let request: Request = serde_json::from_value(args).map_err(|e| e.to_string())?;
    let file = confine(&request.path)?;
    if !suite_validator::panel::checkable_ifc(&file) {
        return Err("Expected .ifc or .ifczip".into());
    }
    let ids = request
        .ids
        .iter()
        .map(confine)
        .collect::<Result<Vec<_>, _>>()?;
    let reports = request
        .reports
        .iter()
        .map(confine)
        .collect::<Result<Vec<_>, _>>()?;
    let issues = request.issues.as_ref().map(confine).transpose()?;
    for (i, p) in reports.iter().enumerate() {
        if !matches!(
            p.extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str(),
            "html" | "htm" | "json" | "csv" | "pdf" | "xlsx"
        ) || reports[..i].contains(p)
        {
            return Err(format!("invalid or repeated report path: {}", p.display()));
        }
    }
    if let Some(p) = &issues {
        if !p
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("bcf") || s.eq_ignore_ascii_case("bcfzip"))
        {
            return Err("Expected .bcf or .bcfzip".into());
        }
    }
    for p in reports.iter().chain(issues.iter()) {
        if p.symlink_metadata().is_ok() {
            return Err(format!("choose a new output file: {}", p.display()));
        }
    }
    let mut app = App::default();
    if let Some(code) = request.language {
        app.collab.language = Language::from_code(&code).ok_or("unknown language")?;
    }
    if let Some(per) = &request.issues_per {
        app.collab.issues_per = crate::app::kinds::validator::state::IssuesPer::parse(per).ok_or("issues_per is rule, finding or rule-storey")?;
    }
    app.set_model(Arc::new(loaders::load(&file)?));
    let (summary, failed) = app.collab_check_many(
        request.rules.as_deref(),
        &ids,
        &reports,
        issues.as_deref(),
        false,
    )?;
    let specs = app
        .collab
        .checked
        .iter()
        .filter_map(|c| c.report.as_ref().ok())
        .flat_map(|r| r.specifications.iter());
    let total = specs.clone().count();
    let warnings = specs
        .clone()
        .filter(|s| {
            s.status == bim_validator_core::ValidationStatus::Failed
                && s.severity == bim_validator_core::Severity::Warning
        })
        .count();
    let passed = specs
        .filter(|s| s.status == bim_validator_core::ValidationStatus::Passed)
        .count();
    Ok(
        json!({"path":file,"summary":summary,"total":total,"passed":passed,"failed":failed,
        "errors":failed-warnings,"warnings":warnings,"not_checkable":total-passed-failed,"reports":reports,"issues":issues}),
    )
}

pub(super) fn cli(args: &super::Args) -> Result<Value, String> {
    let file = args.file.as_ref().ok_or("expected an IFC file")?;
    if let Some(out) = &args.optimize {
        if !args.check.is_empty()
            || !args.ids.is_empty()
            || args.issues.is_some()
            || args.rules.is_some()
        {
            return Err("run optimization and validation separately".into());
        }
        execute("optimize_ifc", json!({"path":file,"output":out}))
    } else {
        execute(
            "validate_ifc",
            json!({"path":file,"ids":args.ids,"rules":args.rules,"language":args.language.map(|l|l.code()),"reports":args.check,"issues":args.issues,"issues_per":args.issues_per}),
        )
    }
}

pub(super) fn finish(result: Result<Value, String>) -> ! {
    let (value, status) = match result {
        Ok(v) => {
            let errors = v["errors"].as_u64().unwrap_or_default();
            (v, if errors > 0 { 1 } else { 0 })
        }
        Err(e) => (json!({"error":e}), 2),
    };
    println!("{value}");
    std::process::exit(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server of the BIM platform has the suite do its checks, and reads the answer and the
    /// report: what it reads must be what the suite writes.
    #[test]
    fn the_platform_reads_what_a_check_says() {
        let folder = std::env::temp_dir().join(format!("platform-check-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (report, issues) = (folder.join("report.json"), folder.join("issues.bcfzip"));
        let model = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("test-models/ifc-wall-opening.ifc");
        let said = execute("validate_ifc", json!({ "path": model, "reports": [report], "issues": issues, "language": "en" }));
        let out = said.and_then(|said| bim_platform::check_outcome(&said, &report));
        let packed = std::fs::read(&issues).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&folder);
        let out = out.unwrap();
        let results = out["results"].as_array().unwrap();
        assert_eq!(results.len() as u64, out["total"].as_u64().unwrap());
        assert!(!results.is_empty() && results.iter().all(|r| r["name"].is_string() && r["applicable"].is_u64() && ["passed", "failed", "not_checkable"].contains(&r["status"].as_str().unwrap()) && ["error", "warning"].contains(&r["severity"].as_str().unwrap())));
        assert_eq!(results.iter().filter(|r| r["status"] == "failed").count() as u64, out["failed"].as_u64().unwrap());
        assert!(results.iter().flat_map(|r| r["findings"].as_array().unwrap()).any(|f| f["entity"].is_string() && f["reason"].is_string()), "{out}");
        assert!(packed.starts_with(b"PK"));
    }
}
