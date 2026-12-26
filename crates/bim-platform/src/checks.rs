//! The checks of the Validator on a model of a project, run on the server. The suite itself does
//! them, in a process of its own without a window: a model that takes too much of it takes that
//! process down and not the platform, and what the checks say is what they say in the suite.
//!
//! What came out of a check is kept in `.platform/<project>/checks/<id>/`: `check.json`,
//! `report.json` and `issues.bcfzip`.

use crate::http::{extension, Place, Refused};
use crate::store::{moment, replace, twin, Done, Store};
use serde_json::{json, Value};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// The most checks at a time.
const AT_ONCE: usize = 2;
/// The time a check may take.
const LONGEST: Duration = Duration::from_secs(15 * 60);
/// The checks kept of a project.
const MOST_KEPT: usize = 50;
/// The findings given of one rule; the report has them all.
const MOST_FINDINGS: usize = 200;

/// Runs the checks: takes the folder to work in and what is asked, gives what the suite says.
pub type Run = dyn Fn(&Path, &Value) -> Result<Value, String> + Send + Sync;

/// The program that does the checks, beside this one: a program of the suite, or the one that
/// `OPEN_BIM_PLATFORM_CHECKER` names.
pub fn checker_beside_program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("OPEN_BIM_PLATFORM_CHECKER").filter(|v| !v.is_empty()) {
        return Some(named.into());
    }
    let folder = std::env::current_exe().ok()?.parent()?.to_path_buf();
    ["open-3d-viewer", "open-bim-suite", "open-bim-validator"].into_iter().map(|name| folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))).find(|p| p.is_file())
}

/// Lets a program of the suite do the checks.
pub fn by_program(program: PathBuf) -> Arc<Run> {
    Arc::new(move |folder: &Path, asked: &Value| -> Result<Value, String> {
        let failed = |e: io::Error| format!("the checks did not start: {e}");
        let said = folder.join("said.txt");
        let mut command = Command::new(&program);
        command.arg("--headless-json=validate_ifc").stdin(Stdio::piped()).stdout(fs::File::create(&said).map_err(failed)?).stderr(Stdio::null());
        // held to the folder of this check, as in the SuperCloud
        command.env("OPENAEC_BEHEERD", "1").env("OPENAEC_MAP", folder).current_dir(folder);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW and BELOW_NORMAL_PRIORITY_CLASS
            command.creation_flags(0x0800_0000 | 0x0000_4000);
        }
        let mut child = command.spawn().map_err(failed)?;
        let told = child.stdin.take().map_or(Ok(()), |mut to| to.write_all(asked.to_string().as_bytes()));
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if start.elapsed() < LONGEST => std::thread::sleep(Duration::from_millis(100)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("the checks took longer than {} minutes", LONGEST.as_secs() / 60));
                }
            }
        }
        let text = fs::read_to_string(&said).unwrap_or_default();
        let _ = fs::remove_file(&said);
        // (its answer is one line; another program that is taken for the suite says something else)
        let answer = text.lines().rev().find_map(|l| serde_json::from_str::<Value>(l).ok()).filter(Value::is_object);
        answer.ok_or_else(|| told.err().map_or("the suite gave no answer".into(), |e| format!("the suite took no question: {e}")))
    })
}

pub struct Checks {
    run: Option<Arc<Run>>,
    busy: Arc<AtomicUsize>,
}

/// A name of a check is one that was made here.
fn is_id(id: &str) -> bool {
    uuid::Uuid::parse_str(id).is_ok_and(|u| u.to_string() == id)
}

impl Checks {
    pub fn new(run: Option<Arc<Run>>) -> Self {
        Self { run, busy: Arc::default() }
    }

    fn folder(store: &Store, project: &str) -> PathBuf {
        store.own(project).join("checks")
    }

    /// Starts the checks on a model and gives the check as it stands; it goes on by itself.
    pub fn start(&self, store: &Arc<Store>, project: &str, asked: &Value, by: &str) -> Done<Value> {
        let model = asked["model"].as_str().ok_or(Refused::new(422, "model is the path of a model, as the project file has it"))?;
        let rules = match &asked["rules"] {
            Value::Null => None,
            Value::String(name) => Some(name.clone()),
            _ => return Err(Refused::new(422, "rules is the name of a rule set")),
        };
        if let Some(other) = asked.as_object().and_then(|o| o.keys().find(|k| !["model", "rules"].contains(&k.as_str()))) {
            return Err(Refused::new(422, format!("a check takes model and rules, not {other}")));
        }
        let parts: Vec<&str> = model.split('/').collect();
        let target = match parts[..] {
            [of, name] if of == project && !name.starts_with('.') => store.target(&parts)?,
            _ => return Err(Refused::new(422, "the model is not in the folder of this project")),
        };
        let file = store.projects.join(project).join(parts[1]);
        if !["ifc", "ifczip"].contains(&extension(&file).as_str()) {
            return Err(Refused::new(422, "the checks read IFC files (.ifc and .ifczip)"));
        }
        let run = self.run.clone().ok_or(Refused::new(501, "there is no Open BIM Suite beside the platform to do the checks"))?;
        let place = Place::take(&self.busy, AT_ONCE).ok_or(Refused::new(503, format!("{AT_ONCE} checks are running already")))?;

        let id = uuid::Uuid::new_v4().to_string();
        let folder = Self::folder(store, project).join(&id);
        // the model as it is now, whoever saves another meanwhile; under the name it has
        let now = {
            let _held = store.hold();
            let now = store.version(&target).ok_or(Refused::new(404, "the model is not in the folder"))?;
            fs::create_dir_all(folder.join("model"))?;
            twin(&file, &folder.join("model").join(parts[1]))?;
            now
        };
        let check = json!({ "id": id, "model": model, "version": now["version"], "rules": rules, "at": moment(SystemTime::now()), "by": by, "state": "running" });
        replace(&folder.join("check.json"), check.to_string().as_bytes())?;
        Self::thin(store, project);

        let (store, project, name, by, begun) = (store.clone(), project.to_string(), parts[1].to_string(), by.to_string(), check.clone());
        std::thread::Builder::new().name("platform check".into()).spawn(move || {
            let _place = place;
            let given = folder.join("model").join(&name);
            let (report, issues) = (folder.join("report.json"), folder.join("issues.bcfzip"));
            let mut question = json!({ "path": given, "reports": [report], "issues": issues, "language": "en" });
            if let Some(rules) = begun["rules"].as_str() {
                question["rules"] = json!(rules);
            }
            let done = run(&folder, &question).and_then(|said| outcome(&said, &report));
            let mut check = begun;
            match done {
                Ok(Value::Object(more)) => {
                    check["state"] = json!("done");
                    check.as_object_mut().into_iter().for_each(|c| c.extend(more.clone()));
                }
                Ok(_) => check["state"] = json!("failed"),
                Err(why) => {
                    check["state"] = json!("failed");
                    check["error"] = json!(without_folder(&why, &folder));
                }
            }
            let _ = fs::remove_dir_all(folder.join("model"));
            if let Err(e) = replace(&folder.join("check.json"), check.to_string().as_bytes()) {
                eprintln!("the platform cannot keep a check: {e}");
            }
            let short = match check["failed"].as_u64() {
                Some(n) => format!("{n} of {} rules failed", check["total"]),
                None => "the checks could not be done".into(),
            };
            let _held = store.hold();
            store.log(&project, Some(&by), "checked", begun_path(&check), check["version"].as_u64(), vec![short]);
        })?;
        Ok(check)
    }

    /// Lets the oldest checks of a project go.
    fn thin(store: &Store, project: &str) {
        for old in Self::all(store, project).into_iter().skip(MOST_KEPT) {
            if let Some(id) = old["id"].as_str().filter(|id| is_id(id) && old["state"] != "running") {
                let _ = fs::remove_dir_all(Self::folder(store, project).join(id));
            }
        }
    }

    /// The checks of a project without their results, the newest first.
    pub fn all(store: &Store, project: &str) -> Vec<Value> {
        let ids = fs::read_dir(Self::folder(store, project)).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok());
        let mut all: Vec<Value> = ids.filter_map(|id| Self::one(store, project, &id).ok()).collect();
        for check in &mut all {
            check.as_object_mut().and_then(|c| c.remove("results"));
        }
        all.sort_by(|a, b| b["at"].as_str().cmp(&a["at"].as_str()));
        all
    }

    /// A check with what came out of it.
    pub fn one(store: &Store, project: &str, id: &str) -> Done<Value> {
        let none = || Refused::new(404, "no such check");
        if !is_id(id) {
            return Err(none());
        }
        let file = Self::folder(store, project).join(id).join("check.json");
        let mut check: Value = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).filter(Value::is_object).ok_or_else(none)?;
        // the platform was stopped while it ran
        let begun = fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok());
        if check["state"] == "running" && begun.is_some_and(|t| t > LONGEST + Duration::from_secs(60)) {
            check["state"] = json!("failed");
            check["error"] = json!("the platform was stopped before the checks were done");
        }
        Ok(check)
    }

    /// The report or the issues of a check, as a file.
    pub fn file(store: &Store, project: &str, id: &str, name: &str) -> Option<PathBuf> {
        let file = Self::folder(store, project).join(id).join(name);
        Some(file).filter(|f| is_id(id) && f.is_file())
    }
}

fn begun_path(check: &Value) -> &str {
    check["model"].as_str().unwrap_or_default()
}

/// What went wrong, without where the projects are on this computer.
fn without_folder(why: &str, folder: &Path) -> String {
    let mut said = why.to_string();
    let real = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    for at in [real.join("model"), folder.join("model"), real, folder.to_path_buf()] {
        let at = at.display().to_string();
        for form in [at.replace('\\', "\\\\"), at] {
            for end in ["\\\\", "\\", "/", ""] {
                said = said.replace(&format!("{form}{end}"), "");
            }
        }
    }
    said
}

/// What the page shows of a check, out of the answer of the suite (`validate_ifc`) and the report
/// in JSON it wrote.
pub fn outcome(said: &Value, report: &Path) -> Result<Value, String> {
    if let Some(why) = said["error"].as_str() {
        return Err(why.into());
    }
    let unread = |_| "the report of the checks cannot be read".to_string();
    let report: Value = serde_json::from_slice(&fs::read(report).map_err(|_| "the checks gave no report".to_string())?).map_err(unread)?;
    let rules = report.as_array().into_iter().flatten().flat_map(|m| m["report"]["specifications"].as_array().into_iter().flatten());
    let results: Vec<Value> = rules
        .map(|r| {
            let findings = r["findings"].as_array().map(Vec::as_slice).unwrap_or_default();
            // (a report also holds the elements a rule could not be tried on)
            let shown = findings.iter().filter(|f| f["status"] != "passed");
            let given: Vec<Value> = shown.clone().take(MOST_FINDINGS).map(|f| json!({ "global_id": f["global_id"], "entity": f["entity_type"], "name": f["name"], "storey": f["storey"], "reason": f["reason"] })).collect();
            json!({
                "name": r["name"], "code": r["identifier"], "status": r["status"], "severity": r["severity"],
                "applicable": r["applicable_count"], "passed": r["passed_count"], "failed": r["failed_count"], "reasons": r["reasons"],
                "more": shown.count() - given.len(), "findings": given,
            })
        })
        .collect();
    let counts = ["total", "passed", "failed", "errors", "warnings", "not_checkable"].map(|k| (k.to_string(), said[k].clone()));
    if counts.iter().any(|(_, n)| !n.is_u64()) {
        return Err("the suite gave no counts".into());
    }
    let mut out: serde_json::Map<String, Value> = counts.into_iter().collect();
    out.insert("results".into(), results.into());
    Ok(Value::Object(out))
}
