use crate::ext::validator::*;
use super::*;
use crate::app::kinds::validator::state::{IssueGrouping, IssueOrder};

#[easy_ext::ext(CommandsExt)]
pub impl App {
    /// Run the same background selection check as the Clashes pane.
    #[cfg(not(target_arch = "wasm32"))]
    fn collab_selection_run(&mut self) -> (Result<serde_json::Value, String>, Task<Message>) {
        if !self.sel.items().iter().any(|item| matches!(item, Pickable::Element(_))) {
            return (Err("Select at least one element".into()), Task::none());
        }
        let task = self.collab_handle(Event::ClashSelection);
        (Ok(serde_json::json!({ "started": true })), task)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn collab_clash_issue_remote(&mut self, a: &serde_json::Value) -> (Result<serde_json::Value, String>, Task<Message>) {
        use serde_json::json;
        self.collab.refresh();
        if a.get("action").and_then(|v| v.as_str()) == Some("issues") {
            let task = self.collab_handle(Event::IssuesFromClashes);
            return (Ok(json!({ "issues": self.collab.issues.topics.len(), "pictures": self.collab.clash_shots.len() })), task);
        }
        let Some(k) = a.get("index").and_then(|v| v.as_u64()).map(|k| k as usize).filter(|&k| k < self.collab.clashes.len()) else {
            return (Err("give the clash's index".into()), Task::none());
        };
        let task = self.collab_handle(Event::IssueFromClash(k));
        (Ok(json!({ "guid": self.collab.topic, "issues": self.collab.issues.topics.len(), "pictures": self.collab.clash_shots.len() })), task)
    }

    fn collab_pdf_remote(&mut self, a: &serde_json::Value) -> (Result<serde_json::Value, String>, Task<Message>) {
        let Some(path) = a.get("path").and_then(|v| v.as_str()).map(PathBuf::from) else { return (Err("give the path".into()), Task::none()) };
        if self.collab.running { return (Err("another operation is running".into()), Task::none()); }
        let kind = if a.get("kind").and_then(|v| v.as_str()) == Some("issues_pdf") { Report::IssuesPdf } else { Report::Pdf };
        self.collab.refresh();
        let task = self.collab_handle(Event::ExportTo(kind, Some(path.clone())));
        let pictures = self.collab.report_job.as_ref().map_or(0, |j| j.todo.len());
        (Ok(serde_json::json!({ "started": true, "path": path.display().to_string(), "pictures": pictures, "note": "the report is written when its pictures are taken; ask collab_state until report is false" })), task)
    }

    /// Checks the open IFC models without a window, for the command line: on the rule set named
    /// (else the one in use), with `ids` added to it, and writes the report to `out` (by its
    /// extension) and, when asked, an issue per failed rule to
    /// `issues` as BCF. Returns a line per model and the number of rules that failed.
    fn collab_check_to(&mut self, rules: Option<&str>, ids: Option<&std::path::Path>, out: &std::path::Path, issues: Option<&std::path::Path>) -> Result<(Vec<String>, usize), String> {
        self.collab_check_many(rules, &ids.into_iter().map(PathBuf::from).collect::<Vec<_>>(), &[out.to_path_buf()], issues, true)
    }

    fn collab_check_many(&mut self, rules: Option<&str>, ids: &[PathBuf], outputs: &[PathBuf], issues: Option<&std::path::Path>, overwrite: bool) -> Result<(Vec<String>, usize), String> {
        self.collab.refresh();
        if let Some(name) = rules {
            let asked = name.to_lowercase();
            let named = self.collab.rule_sets.iter().position(|r| r.name.to_lowercase().contains(&asked));
            // (Basic check was the same as Model quality and is gone: who still names it gets that)
            let basic = || "basic check".starts_with(asked.trim()).then(|| self.collab.rule_sets.iter().position(|r| r.model_checks)).flatten();
            let k = named.or_else(basic).ok_or_else(|| {
                format!("no rule set named {name}; there are: {}", self.collab.rule_sets.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join(", "))
            })?;
            let _ = self.collab_update(Event::RuleSet(k));
        }
        for path in ids {
            self.collab_now(None, Some(path), None)?;
        }
        self.collab_now(None, None, Some("check"))?;
        if self.collab.checked.is_empty() {
            return Err("nothing to check: the check reads IFC files (.ifc)".into());
        }
        let (mut lines, mut failed) = (Vec::new(), 0);
        for c in &self.collab.checked {
            match &c.report {
                Ok(report) => {
                    if let Some(error) = report.specifications.iter().find(|s| s.source == bim_validator_core::RuleSource::ModelChecks && s.identifier.as_deref() == Some(FILE_CHECK_ERROR)) {
                        return Err(format!("{}: {}", c.name, error.reasons.join(" ")));
                    }
                    let count = |status: ValidationStatus| report.specifications.iter().filter(|s| s.status == status).count();
                    failed += count(ValidationStatus::Failed);
                    lines.push(format!("{}: {} rules, {} passed, {} failed", c.name, report.specifications.len(), count(ValidationStatus::Passed), count(ValidationStatus::Failed)));
                }
                Err(e) => return Err(format!("{}: {e}", c.name)),
            }
        }
        let l = self.collab.language;
        let write = |path: &std::path::Path, bytes: Vec<u8>| {
            use std::io::Write;
            if overwrite {
                std::fs::write(path, bytes)
            } else {
                std::fs::File::create_new(path)?.write_all(&bytes)
            }
        };
        for out in outputs {
            let bytes = match crate::loaders::extension(&out).as_str() {
                "html" | "htm" => self.collab_text_report(Report::Html, l).into_bytes(),
                "json" => self.collab_text_report(Report::Json, l).into_bytes(),
                "txt" => self.collab_text_report(Report::Summary, l).into_bytes(),
                "csv" => self.collab_text_report(Report::Csv, l).into_bytes(),
                "xlsx" => crate::export::xlsx::workbook(&self.report_sheets(l).iter().collect::<Vec<_>>()).map_err(|e| e.to_string())?,
                "pdf" => {
                    let scope = crate::reports::Scope::All;
                    let blocks = self.report_blocks(scope, l, &HashMap::new(), &HashMap::new());
                    crate::export::report::report_pdf(&self.report_house(), &self.report_cover(scope, l, None), &self.report_title(scope, l), &self.report_date(), &blocks)
                }
                _ => return Err("the report is .html, .json, .csv, .xlsx or .pdf".into()),
            };
            write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))?;
        }
        if let Some(path) = issues {
            // (what each issue holds is the choice of the panel, or what the call set before this)
            let _ = self.collab_update(Event::IssuesFromChecks);
            super::update::write_issues(&self.collab.issues, self.collab.bcf3, path, false, overwrite)?;
            lines.push(format!("{} issues in {}", self.collab.issues.topics.len(), path.display()));
        }
        Ok((lines, failed))
    }

    fn collab_now(&mut self, bcf: Option<&std::path::Path>, ids: Option<&std::path::Path>, run: Option<&str>) -> Result<(), String> {
        let _ = self.collab_update(Event::Tab(Tab::Issues));
        if let Some(path) = bcf {
            let _ = self.collab_update(Event::Opened(File::Bcf, Some(path.to_path_buf())));
            if let Some((Tone::Error, e)) = &self.collab.notice {
                return Err(e.clone());
            }
            let first = self.collab.issues.topics.first().map(|t| t.guid.clone());
            let _ = self.collab_update(Event::Topic(first));
            self.finish_animation();
        }
        if let Some(path) = ids {
            let _ = self.collab_update(Event::Opened(File::Ids, Some(path.to_path_buf())));
            if let Some((Tone::Error, e)) = &self.collab.notice {
                return Err(e.clone());
            }
        }
        match run {
            Some("check") => {
                self.collab_keep_checked();
                // (with an IDS file given: that and the rule set, taken together)
                let rules = self.collab.check_rules().ok_or("no rule set")?;
                let cancel = AtomicBool::new(false);
                let files = self.models.iter().enumerate().filter(|(_, e)| checkable_ifc(&e.model.path));
                let files = files.map(|(model, e)| (model, e.model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), e.model.path.clone())).collect();
                let drawn = self.collab.element_tests();
                // a set of only checks on the elements as drawn asks nothing of the file itself
                let asks = drawn.is_empty() || !rules.ids.is_empty() || rules.own_ids().is_some() || rules.model_checks || rules.ils || rules.rooms.on;
                let mut checked: Vec<Checked> = if asks { check_files(files, &rules, &cancel) } else { Vec::new() };
                self.element_checks(drawn).add_to(&mut checked, &cancel);
                self.prepare_check_results(&mut checked, &rules);
                self.collab.show_check_settings = checked.is_empty();
                self.collab.checked_sets = self.collab.check_set_places();
                self.collab.checked = checked;
                let failed = self.collab.checked.first().and_then(|c| c.report.as_ref().ok()).and_then(|r| r.specifications.iter().position(|s| s.status == ValidationStatus::Failed));
                self.collab.open_spec = failed.map(|s| (0, s));
                self.collab.tab = Tab::Checks;
                self.collab_daily(true, false);
            }
            Some(what @ ("clash" | "clash-isolate")) => {
                self.collab.isolate = what == "clash-isolate";
                self.collab.on_click = if self.collab.isolate { OnClick::Isolate } else { OnClick::default() };
                let model = self.model.clone().ok_or("no model")?;
                let models = self.clash_models();
                if let Some(short) = clash_shortage(&model, &self.collab.clash_kept) {
                    return Err(shortage_words(short, Language::English));
                }
                let started = Instant::now();
                self.collab_remember();
                self.collab.partial_run = false;
                let tests = self.clash_plan(true);
                let mut told = HashMap::new();
                let mut rows = run_clashes_among(&model, &models, &self.clash_left_models(), &tests, &AtomicBool::new(false), self.collab.most_clashes(), &self.collab.clash_kept, &mut told);
                self.collab.clash_told = Arc::new(std::sync::Mutex::new(told));
                self.collab.clashes_aside.clear();
                self.collab.open_test = None;
                self.collab_take_clashes(&mut rows);
                // the clash picked in the run before is no longer there, nor its marker
                self.collab.clash = None;
                self.collab.open_group = None;
                self.collab.clashes = rows;
                let by = self.collab.grouping;
                let mut regrouped = std::mem::take(&mut self.collab.clashes);
                self.group_rows(&mut regrouped, by);
                self.collab.clashes = regrouped;
                eprintln!("{} clashes in {:.2} s", self.collab.clashes.len(), started.elapsed().as_secs_f32());
                self.collab.tab = Tab::Clashes;
                self.collab_daily(false, true);
                if !self.collab.clashes.is_empty() {
                    let _ = self.collab_update(Event::PickClash(0));
                    self.finish_animation();
                } else {
                    self.refresh_overlay();
                }
            }
            Some("issues") | None => {}
            Some(other) => return Err(format!("--collab issues|check|clash|clash-isolate, not {other}")),
        }
        Ok(())
    }

    /// A remote command of the Validator (`collab_…`): what a person does in its panel,
    /// answered at once; checks and clash tests run before the answer.
    fn collab_command(&mut self, cmd: &str, a: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        self.collab.refresh();
        self.collab_refresh_sides();
        self.inform_refresh();
        if cmd == "collab_server" {
            match a.get("action").and_then(|v| v.as_str()).unwrap_or("sync") {
                "set" => {
                    let text = |key: &str| a.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let mut server = crate::collab::bcf_api::Server { base: text("base"), token: text("token"), ..Default::default() };
                    server.version = crate::collab::bcf_api::version(&server.base, &server.token)?;
                    let projects = crate::collab::bcf_api::projects(&server)?;
                    let wanted = text("project");
                    let (id, name) = projects.iter().find(|(id, name)| wanted.is_empty() || *id == wanted || *name == wanted).cloned().ok_or("the server has no such project")?;
                    self.collab.server = server;
                    self.collab.server.project = id;
                    self.collab.server.project_name = name;
                }
                "off" => {
                    let _ = self.collab_handle(Event::ServerOff);
                }
                _ => {}
            }
            let mut synced = None;
            if self.collab.server.ready() {
                let removed = std::mem::take(&mut self.collab.server_removed);
                let mut seen = std::mem::take(&mut self.collab.server_seen);
                let ticked = self.collab.issues_ticked();
                let done = crate::collab::bcf_api::sync(&self.collab.server, &mut self.collab.issues, &removed, &mut seen, &ticked);
                self.collab.server_seen = seen;
                synced = Some(done?);
            }
            return Ok(serde_json::json!({ "project": self.collab.server.project_name, "version": self.collab.server.version, "issues": self.collab.issues.topics.len(), "pulled": synced.map(|s| s.pulled), "pushed": synced.map(|s| s.pushed) }));
        }
        if cmd == "collab_house" {
            // (what is wrong is said before anything is kept)
            if a.get("logo").and_then(|v| v.as_str()).is_some_and(|p| !std::path::Path::new(p).is_file()) {
                return Err("give an existing logo file".into());
            }
            if a.get("accent").and_then(|v| v.as_str()).is_some_and(|c| !crate::export::report::House { accent: c.into(), ..Default::default() }.accent_reads()) {
                return Err("accent: a colour as #RRGGBB, or empty for that of the project".into());
            }
            if let Some(v) = a.get("company").and_then(|v| v.as_str()) {
                let _ = self.collab_handle(Event::House(0, v.to_string()));
            }
            if let Some(v) = a.get("accent").and_then(|v| v.as_str()) {
                let _ = self.collab_handle(Event::House(1, v.to_string()));
            }
            match a.get("logo") {
                Some(serde_json::Value::Null) => {
                    let _ = self.collab_handle(Event::HouseLogoOff);
                }
                Some(v) => {
                    let path = v.as_str().map(PathBuf::from).filter(|p| p.is_file()).ok_or("give an existing logo file")?;
                    let _ = self.collab_handle(Event::HouseLogoIs(Some(path)));
                }
                None => {}
            }
            return Ok(serde_json::json!({ "company": self.collab.house.company, "accent": self.collab.house.accent, "logo": self.collab.house.logo.as_ref().map(|p| p.display().to_string()) }));
        }
        if cmd == "collab_share" {
            match a.get("action").and_then(|v| v.as_str()).unwrap_or("sync") {
                "set" => {
                    let folder = a.get("folder").and_then(|v| v.as_str()).map(PathBuf::from).filter(|p| p.is_dir()).ok_or("give an existing folder")?;
                    let _ = self.collab_handle(Event::ShareFolderIs(Some(folder)));
                }
                "off" => {
                    let _ = self.collab_handle(Event::Unshare);
                }
                _ => self.collab_sync(true),
            }
            if let Some(on) = a.get("daily").and_then(|v| v.as_bool()) {
                if self.collab.share_folder.is_none() {
                    return Err("the project is not shared through a folder".into());
                }
                let _ = self.collab_handle(Event::Daily(on));
            }
            return Ok(serde_json::json!({ "daily": self.collab.daily, "summary": self.collab.daily_last.as_ref().map(|(day, text)| serde_json::json!({ "day": day, "text": text })), "folder": self.collab.share_folder.as_ref().map(|p| p.display().to_string()), "issues": self.collab.issues.topics.len(), "notice": self.collab.notice.as_ref().map(|(_, m)| m.clone()) }));
        }
        if cmd == "collab_cloud" {
            return self.cloud_command(a);
        }
        if cmd == "collab_views" {
            return self.rule_views_command(a);
        }
        if cmd == "collab_classification" {
            return self.classify_command(a);
        }
        if matches!(cmd, "collab_colours" | "collab_sets" | "collab_takeoff") {
            return self.inform_command(cmd, a);
        }
        let text = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let action = text("action").unwrap_or_default();
        let topic_json = |t: &Topic, full: bool| {
            let mut v = json!({
                "guid": t.guid, "title": t.title, "type": t.kind, "status": t.status, "priority": t.priority,
                "assigned_to": t.assigned_to, "due_date": t.due_date, "labels": t.labels, "author": t.creation_author,
                "created": t.creation_date, "comments": t.comments.len(), "viewpoints": t.viewpoints.len(),
                "snapshot": t.viewpoints.first().is_some_and(|v| v.snapshot.is_some()), "elements": t.elements().len(),
            });
            if full {
                v["description"] = json!(t.description);
                v["comments"] = json!(t.comments.iter().map(|c| json!({ "author": c.author, "date": c.date, "text": c.text })).collect::<Vec<_>>());
                v["element_guids"] = json!(t.elements());
            }
            v
        };
        let guid_of = |app: &App| -> Result<String, String> {
            let by_place = a.get("index").and_then(|v| v.as_u64()).and_then(|k| app.collab.issues.topics.get(k as usize)).map(|t| t.guid.clone());
            let guid = text("guid").or(by_place).or_else(|| app.collab.topic.clone()).ok_or("give the issue's guid or its index in the list")?;
            app.collab.issues.topics.iter().any(|t| t.guid == guid).then_some(guid.clone()).ok_or(format!("no issue {guid}"))
        };
        let answer = match cmd {
            "collab_state" => {
                let rules = self.collab.rules();
                Ok(json!({
                    "user": self.collab.author,
                    "tab": format!("{:?}", self.collab.tab),
                    "rule_set": rules.map(|r| r.name.clone()),
                    "rule_sets": self.collab.rule_sets.iter().map(|r| r.name.clone()).collect::<Vec<_>>(),
                    "issues": self.collab.issues.topics.len(), "open_issues": self.collab.open_issues(), "report": self.collab.report_job.is_some(),
                    "issues_file": self.collab.issues_path.as_ref().map(|p| p.display().to_string()), "issues_changed": self.collab.issues_changed,
                    "shown_issue": self.collab.topic,
                    "checked_models": self.collab.checked.len(), "clashes": self.collab.clashes.len(), "picked_clash": self.collab.clash,
                    "isolate": self.collab.isolate, "team": self.collab.team.iter().map(|c| c.1.clone()).collect::<Vec<_>>(),
                    "models": self.models.iter().map(|e| e.model.path.file_name().map(|n| n.to_string_lossy().into_owned())).collect::<Vec<_>>(),
                    "notice": self.collab.notice.as_ref().map(|(_, m)| m.clone()),
                }))
            }
            "collab_issue" => match action.as_str() {
                "list" | "" => {
                    // in an order or under headings: as the panel then lists them
                    if text("sort").is_some() || text("group").is_some() {
                        if let Some(key) = text("sort") {
                            self.collab.issue_order = IssueOrder::parse(&key).ok_or(format!("collab_issue: cannot sort by {key} (none, title, status, priority, assigned_to, due_date, changed)"))?;
                        }
                        if let Some(key) = text("group") {
                            self.collab.issue_grouping = IssueGrouping::parse(&key).ok_or(format!("collab_issue: cannot group by {key} (none, status, priority, type, assigned_to, label)"))?;
                        }
                        let status = text("status").map(|s| s.to_lowercase());
                        let rows = self.collab.issues_listed().into_iter().filter(|t| status.as_deref().is_none_or(|s| t.status.to_lowercase() == s));
                        return Ok(json!({ "issues": rows.map(|t| { let mut v = topic_json(t, false); v["group"] = json!(self.collab.issue_heading(t)); v }).collect::<Vec<_>>() }));
                    }
                    let status = text("status").map(|s| s.to_lowercase());
                    Ok(json!({ "issues": self.collab.issues.topics.iter().filter(|t| status.as_deref().is_none_or(|s| t.status.to_lowercase() == s)).map(|t| topic_json(t, false)).collect::<Vec<_>>() }))
                }
                "get" => {
                    let guid = guid_of(self)?;
                    Ok(topic_json(self.collab.issues.topics.iter().find(|t| t.guid == guid).ok_or("gone")?, true))
                }
                "new" => {
                    let _ = self.collab_handle(Event::NewIssue);
                    let guid = self.collab.topic.clone().ok_or("no issue made")?;
                    self.collab_edit_topic(&guid, a);
                    Ok(json!({ "guid": guid, "note": "the picture of the view is taken by the window; from here use screenshot to see it" }))
                }
                "update" => {
                    let guid = guid_of(self)?;
                    self.collab_edit_topic(&guid, a);
                    Ok(topic_json(self.collab.issues.topics.iter().find(|t| t.guid == guid).ok_or("gone")?, false))
                }
                "comment" => {
                    let guid = guid_of(self)?;
                    self.collab.topic = Some(guid.clone());
                    let _ = self.collab_handle(Event::Comment(text("text").ok_or("give the comment's text")?));
                    let _ = self.collab_handle(Event::AddComment);
                    Ok(json!({ "guid": guid, "comments": self.collab.issues.topics.iter().find(|t| t.guid == guid).map_or(0, |t| t.comments.len()) }))
                }
                "show" => {
                    let guid = guid_of(self)?;
                    let k = a.get("viewpoint").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    self.collab.topic = Some(guid.clone());
                    self.collab.tab = Tab::Issues;
                    let _ = self.collab_handle(Event::Viewpoint(guid.clone(), k));
                    Ok(json!({ "guid": guid, "selected": self.sel.len(), "notice": self.collab.notice.as_ref().map(|(_, m)| m.clone()) }))
                }
                "remove" => {
                    let guid = guid_of(self)?;
                    self.collab.topic = Some(guid.clone());
                    let _ = self.collab_handle(Event::RemoveTopic);
                    Ok(json!({ "removed": guid, "issues": self.collab.issues.topics.len() }))
                }
                other => Err(format!("collab_issue: unknown action {other} (list, get, new, update, comment, show, remove)")),
            },
            "collab_bcf" => {
                let path = text("path").map(PathBuf::from).ok_or("give the .bcfzip path")?;
                // the issues named, alone in the file, in place of what is ticked in the panel
                let named: Option<Vec<String>> = a.get("guids").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|g| g.as_str().map(str::to_string)).collect());
                if let Some(gone) = named.iter().flatten().find(|g| !self.collab.issues.topics.iter().any(|t| &t.guid == *g)) {
                    return Err(format!("no issue {gone}"));
                }
                if named.as_ref().is_some_and(|n| n.is_empty()) {
                    return Err("give the guids of the issues, or leave guids out for all".into());
                }
                match action.as_str() {
                    "open" => {
                        let _ = self.collab_handle(Event::Opened(File::Bcf, Some(path)));
                        match &self.collab.notice {
                            Some((Tone::Error, e)) => Err(e.clone()),
                            _ => Ok(json!({ "issues": self.collab.issues.topics.len(), "version": self.collab.issues.version, "exchange": self.collab.exchanges.first(), "warning": self.collab.notice.as_ref().filter(|(tone, _)| *tone == Tone::Warning).map(|(_, said)| said) })),
                        }
                    }
                    "save" => {
                        if let Some(version) = text("version") {
                            self.collab.bcf3 = version.starts_with('3');
                        }
                        let count = named.as_ref().map_or(self.collab.issues.topics.len(), |n| n.len());
                        match named {
                            Some(named) => {
                                let ticked = std::mem::replace(&mut self.collab.ticked, named.into_iter().collect());
                                let _ = self.collab_handle(Event::SaveSelectionTo(Some(path.clone())));
                                self.collab.ticked = ticked;
                            }
                            None => {
                                let _ = self.collab_handle(Event::SaveIssuesTo(Some(path.clone())));
                            }
                        }
                        match &self.collab.notice {
                            Some((Tone::Error, e)) => Err(e.clone()),
                            _ => Ok(json!({ "saved": path.display().to_string(), "issues": count })),
                        }
                    }
                    "send" => {
                        if let Some(party) = text("party") {
                            self.collab.party = party;
                        }
                        if let Some(open) = a.get("open_only").and_then(|v| v.as_bool()) {
                            self.collab.send_open = open;
                        }
                        if let Some(version) = text("version") {
                            self.collab.bcf3 = version.starts_with('3');
                        }
                        let ticked = std::mem::replace(&mut self.collab.ticked, named.unwrap_or_default().into_iter().collect());
                        let _ = self.collab_handle(Event::SendTo(Some(path.clone())));
                        self.collab.ticked = ticked;
                        match &self.collab.notice {
                            Some((Tone::Error, e)) => Err(e.clone()),
                            _ => Ok(json!({ "sent": path.display().to_string(), "exchanges": self.collab.exchanges })),
                        }
                    }
                    other => Err(format!("collab_bcf: unknown action {other} (open, save, send)")),
                }
            }
            "collab_rules" => match action.as_str() {
                "list" | "" => Ok(json!({
                    "current": self.collab.rule_set,
                    "rule_sets": self.collab.rule_sets.iter().map(|r| json!({
                        "name": r.name, "description": r.description, "model_checks": r.model_checks, "ils": r.ils,
                        "ids": r.ids.iter().map(|p| crate::collab::rules::ids_name(p)).collect::<Vec<_>>(),
                        "clash_tests": r.clashes.iter().map(|c| { let mut test = serde_json::to_value(c).unwrap_or_else(|_| json!({})); test["kind"] = json!(format!("{:?}", c.kind)); test }).collect::<Vec<_>>(),
                        "matrix_columns": r.matrix_layout().iter().map(|(k, width)| json!({ "discipline": r.disciplines[*k].name, "width": width })).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>(),
                })),
                "select" => {
                    let k = match a.get("rule_set") {
                        Some(serde_json::Value::Number(n)) => n.as_u64().map(|n| n as usize),
                        Some(serde_json::Value::String(s)) => self.collab.rule_sets.iter().position(|r| r.name.to_lowercase().contains(&s.to_lowercase())),
                        _ => None,
                    }
                    .ok_or("give rule_set: its index or name")?;
                    let _ = self.collab_handle(Event::RuleSet(k));
                    Ok(json!({ "current": self.collab.rule_set, "name": self.collab.rules().map(|r| r.name.clone()) }))
                }
                "open" => {
                    let _ = self.collab_handle(Event::Opened(File::Rules, Some(text("path").map(PathBuf::from).ok_or("give the path")?)));
                    Ok(json!({ "current": self.collab.rule_set, "name": self.collab.rules().map(|r| r.name.clone()), "notice": self.collab.notice.as_ref().map(|(_, m)| m.clone()) }))
                }
                "save" => {
                    let _ = self.collab_handle(Event::SaveRulesTo(Some(text("path").map(PathBuf::from).ok_or("give the path")?)));
                    Ok(json!({ "notice": self.collab.notice.as_ref().map(|(_, m)| m.clone()) }))
                }
                "load_ids" => {
                    let _ = self.collab_handle(Event::Opened(File::Ids, Some(text("path").map(PathBuf::from).ok_or("give the .ids path")?)));
                    if let Some((Tone::Error, e)) = &self.collab.notice { return Err(e.clone()); }
                    Ok(json!({ "ids": self.collab.check_rules().map(|r| r.ids.iter().map(|p| crate::collab::rules::ids_name(p)).collect::<Vec<_>>()) }))
                }
                "set" => {
                    if let Some(on) = a.get("model_checks").and_then(|v| v.as_bool()) {
                        let _ = self.collab_handle(Event::ModelChecks(on));
                    }
                    if let Some(on) = a.get("ils").and_then(|v| v.as_bool()) {
                        let _ = self.collab_handle(Event::Ils(on));
                    }
                    if let Some(on) = a.get("rooms").and_then(|v| v.as_bool()) {
                        let _ = self.collab_handle(Event::Rooms(on));
                    }
                    if let Some(most) = a.get("clash_limit").and_then(|v| v.as_u64()) {
                        if !usize::try_from(most).is_ok_and(|n| CLASH_LIMITS.contains(&n)) {
                            return Err(format!("clash_limit: {} to {}", CLASH_LIMITS.start(), CLASH_LIMITS.end()));
                        }
                        let _ = self.collab_handle(Event::ClashLimit(most.to_string()));
                    }
                    if let Some(name) = text("user") {
                        let _ = self.collab_handle(Event::User(name));
                    }
                    Ok(json!({ "user": self.collab.author, "model_checks": self.collab.rules().map(|r| r.model_checks), "ils": self.collab.rules().map(|r| r.ils), "clash_limit": self.collab.most_clashes() }))
                }
                other => Err(format!("collab_rules: unknown action {other} (list, select, open, save, load_ids, set)")),
            },
            "collab_check" => {
                self.collab_now(None, None, Some("check"))?;
                if let Some(class) = text("class") {
                    let _ = self.classify_handle(crate::classify::Event::Filter(class));
                }
                // how many findings are on an element of the class asked
                let filter = self.class_filter();
                let held = |model: usize, s: &SpecificationResult| filter.as_ref().map(|ids| s.findings.iter().filter(|f| f.status != ValidationStatus::Passed && self.finding_element(model, f.express_id).is_some_and(|id| ids.contains(&id))).count());
                Ok(json!({ "models": self.collab.checked.iter().map(|c| match &c.report {
                    Ok(r) => json!({
                        "model": c.name, "status": status_key(r.status),
                        "rules": r.specifications.iter().map(|s| json!({ "code": s.identifier, "name": s.name, "status": status_key(s.status), "warning": s.severity == Severity::Warning, "passed": s.passed_count, "applicable": s.applicable_count, "in_class": held(c.model, s) })).collect::<Vec<_>>(),
                    }),
                    Err(e) => json!({ "model": c.name, "error": e }),
                }).collect::<Vec<_>>() }))
            }
            "collab_clashes" => match action.as_str() {
                "run" | "" => {
                    let started = Instant::now();
                    self.collab_now(None, None, Some("clash"))?;
                    let mut by_rule = std::collections::BTreeMap::<&str, usize>::new();
                    for c in &self.collab.clashes {
                        *by_rule.entry(c.rule.as_str()).or_default() += 1;
                    }
                    // at the most kept, the tests after it did not run
                    Ok(json!({ "clashes": self.collab.clashes.len(), "groups": self.collab.clashes.last().map_or(0, |c| c.group + 1), "compared": self.collab.compared, "new": self.collab.clashes.iter().filter(|c| c.fresh).count(), "solved": self.collab.resolved.len(), "runs": self.collab.clash_history().len(), "by_rule": by_rule, "capped": self.collab.clash_told.lock().unwrap_or_else(|e| e.into_inner()).values().any(|t| !t.whole), "limit": self.collab.most_clashes(), "elements_reduced": self.elements_reduced(), "seconds": started.elapsed().as_secs_f32() }))
                }
                "list" => {
                    let offset = a.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                    let limit = a.get("limit").and_then(|v| v.as_u64()).unwrap_or(50).min(500) as usize;
                    if let Some(class) = text("class") {
                        let _ = self.classify_handle(crate::classify::Event::Filter(class));
                    }
                    let filter = self.class_filter();
                    let listed: Vec<(usize, &ClashRow)> = self.collab.clashes.iter().enumerate().filter(|(_, c)| filter.as_ref().is_none_or(|ids| ids.contains(&c.a) || ids.contains(&c.b))).collect();
                    Ok(json!({ "total": listed.len(), "clashes": listed.into_iter().skip(offset).take(limit).map(|(k, c)| json!({
                        "index": k, "rule": c.rule, "a": c.a, "b": c.b, "a_name": c.a_name, "b_name": c.b_name,
                        "kind": format!("{:?}", c.kind), "distance_mm": (c.distance * 1000.0).round(), "nearest": c.nearest, "decision": c.decision.key(),
                        "group_value": (self.collab.grouping == Grouping::Property).then(|| self.clash_group_value(c.a)),
                        "assigned_to": c.assigned, "remark": c.note,
                        "comments": c.comments.iter().map(|x| json!({ "author": x.author, "date": x.date, "text": x.text })).collect::<Vec<_>>(),
                        "group": c.group, "double": c.copy, "new": c.fresh, "reach": c.reach.key(),
                        "missing": (c.kind == Kind::Unframed).then(|| crate::collab::frame::words(c.distance as u8, false)),
                        "value": match c.kind { Kind::Measured(m) | Kind::Counted(m) => Some(format!("{} {}", crate::collab::measure::measure_name(m, false), crate::collab::measure::value_text(m, c.distance))), _ => None },
                    })).collect::<Vec<_>>() }))
                }
                "group" => {
                    let by = match text("by").as_deref().unwrap_or("element") {
                        "off" | "none" => Grouping::Off,
                        "element" => Grouping::Element,
                        "place" => Grouping::Place,
                        "property" => Grouping::Property,
                        other => return Err(format!("group by off, element, place or property, not {other}")),
                    };
                    if let Some(property) = text("property") {
                        let _ = self.collab_handle(Event::GroupProperty(property));
                    }
                    let _ = self.collab_handle(Event::GroupBy(GroupChoice(by, String::new())));
                    Ok(json!({ "groups": self.collab.clashes.last().map_or(0, |c| c.group + 1), "clashes": self.collab.clashes.len() }))
                }
                "open_group" => {
                    let g = a.get("group").and_then(|v| v.as_u64()).ok_or("give the group")? as usize;
                    let _ = self.collab_handle(Event::PickGroup(g));
                    Ok(json!({ "open": self.collab.open_group, "selected": self.sel.len() }))
                }
                "pick" => {
                    let k = a.get("index").and_then(|v| v.as_u64()).ok_or("give the clash's index")? as usize;
                    let _ = self.collab_handle(Event::PickClash(k));
                    Ok(json!({ "picked": self.collab.clash, "selected": self.sel.len() }))
                }
                "section" => {
                    let k = a.get("index").and_then(|v| v.as_u64()).ok_or("give the clash's index")? as usize;
                    let _ = self.collab_handle(Event::PickClash(k));
                    let _ = self.collab_handle(Event::SectionAround);
                    Ok(json!({ "picked": self.collab.clash, "section": self.section.map(|s| json!({ "min": s.min.to_array(), "max": s.max.to_array() })) }))
                }
                "decide" => {
                    let k = a.get("index").and_then(|v| v.as_u64()).ok_or("give the clash's index")? as usize;
                    let d = text("decision").as_deref().and_then(Decision::parse).ok_or("decision: open, accepted or rejected")?;
                    let _ = self.collab_handle(Event::Decide(k, d));
                    Ok(json!({ "index": k, "decision": self.collab.clashes.get(k).map(|c| c.decision.key()) }))
                }
                "comment" => {
                    let place = |key: &str| a.get(key).and_then(|v| v.as_u64()).map(|n| n as usize);
                    let on = match (place("index"), place("group")) {
                        (Some(k), _) if k < self.collab.clashes.len() => ClashPart::One(k),
                        (None, Some(g)) if self.collab.clashes.iter().any(|c| c.group == g) => ClashPart::Group(g),
                        _ => return Err("give the clash's index or its group".into()),
                    };
                    let said = text("text").filter(|t| !t.trim().is_empty()).ok_or("give the comment's text")?;
                    let _ = self.collab_handle(Event::ClashComment(on, said));
                    let _ = self.collab_handle(Event::AddClashComment(on));
                    Ok(json!({ "clashes": match on { ClashPart::One(_) => 1, ClashPart::Group(g) => self.collab.clashes.iter().filter(|c| c.group == g).count() } }))
                }
                "issue" => {
                    let k = a.get("index").and_then(|v| v.as_u64()).ok_or("give the clash's index")? as usize;
                    let _ = self.collab_handle(Event::IssueFromClash(k));
                    Ok(json!({ "guid": self.collab.topic, "issues": self.collab.issues.topics.len() }))
                }
                "issues" => {
                    let _ = self.collab_handle(Event::IssuesFromClashes);
                    Ok(json!({ "issues": self.collab.issues.topics.len() }))
                }
                other => Err(format!("collab_clashes: unknown action {other} (run, list, group, open_group, pick, section, decide, comment, issue, issues)")),
            },
            "collab_compare" => {
                let pick = |k: &str| a.get(k).and_then(|v| v.as_u64()).map(|n| n as usize);
                if let (Some(old), Some(new)) = (pick("old"), pick("new")) {
                    self.collab.compare_pair = (old, new);
                }
                let _ = self.collab_handle(Event::Compare);
                match &self.collab.comparison {
                    Some(c) if self.collab.tab == Tab::Compare => Ok(json!({
                        "old": c.old, "new": c.new, "old_elements": c.counts.0, "new_elements": c.counts.1, "added": c.added.len(), "removed": c.removed.len(), "changed": c.changed.len(),
                        "changed_first": c.changed.iter().take(20).map(|x| json!({ "element": x.0, "name": x.1, "what": x.2 })).collect::<Vec<_>>(),
                    })),
                    _ => Err(self.collab.notice.as_ref().map_or("nothing to compare".to_string(), |(_, m)| m.clone())),
                }
            }
            "collab_export" => {
                if self.collab.running { return Err("another operation is running".into()); }
                let path = text("path").map(PathBuf::from).ok_or("give the path")?;
                let kind = match text("kind").as_deref().unwrap_or("issues") {
                    "html" | "report" => Report::Html,
                    "csv" => Report::Csv,
                    "json" => Report::Json,
                    "summary" => Report::Summary,
                    "clashes" => Report::ClashesCsv,
                    "pdf" => Report::Pdf,
                    "xlsx" | "excel" => Report::Xlsx,
                    _ => Report::IssuesHtml,
                };
                if matches!(kind, Report::Html | Report::Csv | Report::Json) && self.collab.checked.is_empty() {
                    return Err("run a model check before exporting".into());
                }
                let _ = self.collab_handle(Event::ExportTo(kind, Some(path.clone())));
                match &self.collab.notice {
                    Some((Tone::Error, e)) => Err(e.clone()),
                    _ => Ok(json!({ "saved": path.display().to_string() })),
                }
            }
            other => Err(format!("unknown command {other}")),
        };
        self.collab.refresh();
        answer
    }

    /// Sets the fields of an issue that a remote command names.
    fn collab_edit_topic(&mut self, guid: &str, a: &serde_json::Value) {
        self.collab.topic = Some(guid.to_string());
        let text = |k: &str| a.get(k).and_then(|v| v.as_str()).map(str::to_string);
        if let Some(t) = text("title") {
            let _ = self.collab_handle(Event::Title(t));
        }
        if let Some(t) = text("description") {
            let _ = self.collab_handle(Event::Description(t));
        }
        if let Some(s) = text("status").and_then(|s| STATUSES.iter().find(|x| x.eq_ignore_ascii_case(&s)).copied()) {
            let _ = self.collab_handle(Event::Status(s));
        }
        if let Some(s) = text("priority").and_then(|s| PRIORITIES.iter().find(|x| x.eq_ignore_ascii_case(&s)).copied()) {
            let _ = self.collab_handle(Event::Priority(s));
        }
        if let Some(s) = text("type").and_then(|s| KINDS.iter().find(|x| x.eq_ignore_ascii_case(&s)).copied()) {
            let _ = self.collab_handle(Event::KindOf(s));
        }
        if let Some(t) = text("assigned_to") {
            let _ = self.collab_handle(Event::Assigned(t));
        }
        if let Some(t) = text("due_date") {
            let _ = self.collab_handle(Event::Due(t));
        }
        if let Some(list) = a.get("labels") {
            let joined = match list {
                serde_json::Value::Array(l) => l.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(","),
                other => other.as_str().unwrap_or_default().to_string(),
            };
            let _ = self.collab_handle(Event::Labels(joined));
        }
    }
}
