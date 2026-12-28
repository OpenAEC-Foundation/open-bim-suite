use crate::ext::validator::*;
use super::*;

/// The findings of a report as CSV.
fn report_csv(checked: &[Checked]) -> String {
    fn cell(value: &str) -> String {
        let mut value = value.to_string();
        // a spreadsheet takes these as the start of a formula
        if value.trim_start().starts_with(['=', '+', '-', '@']) {
            value.insert(0, '\'');
        }
        format!("\"{}\"", value.replace('"', "\"\""))
    }
    let mut out = "model,specification,code,severity,status,express_id,global_id,entity_type,name,storey,reason,field,expected,actual\r\n".to_string();
    for c in checked {
        let Ok(report) = &c.report else { continue };
        for spec in &report.specifications {
            let head = format!("{},{},{},{}", cell(&c.name), cell(&spec.name), cell(spec.identifier.as_deref().unwrap_or("")), if spec.severity == Severity::Warning { "warning" } else { "error" });
            if spec.findings.is_empty() {
                out.push_str(&format!("{head},{},,,,,,{},,,\r\n", status_key(spec.status), cell(&spec.reasons.join("; "))));
            }
            for f in &spec.findings {
                out.push_str(&format!(
                    "{head},{},{},{},{},{},{},{},{},{},{}\r\n",
                    status_key(f.status),
                    f.express_id,
                    cell(f.global_id.as_deref().unwrap_or("")),
                    cell(&f.entity_type),
                    cell(f.name.as_deref().unwrap_or("")),
                    cell(f.storey.as_deref().unwrap_or("")),
                    cell(&f.reason),
                    cell(f.comparison.as_ref().map_or("", |v| v.field.as_str())),
                    cell(f.comparison.as_ref().map_or("", |v| v.expected.as_str())),
                    cell(f.comparison.as_ref().and_then(|v| v.actual.as_deref()).unwrap_or(""))
                ));
            }
        }
    }
    out
}

/// The issues as one HTML page: each with its picture, what it says and its comments.
fn issues_html(issues: &Issues, l: Language) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = format!(
        "<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><title>{}</title><style>body{{font:14px system-ui,sans-serif;margin:24px;color:#222}}h1{{font-size:22px}}article{{border:1px solid #ccc;border-radius:6px;padding:12px 16px;margin:0 0 16px;page-break-inside:avoid}}h2{{font-size:16px;margin:0 0 6px}}.meta{{color:#666;font-size:12px}}img{{max-width:100%;border:1px solid #ddd;margin:8px 0}}.c{{border-left:3px solid #ddd;padding-left:8px;margin:6px 0}}</style>",
        if l == Language::Dutch { "nl" } else { "en" },
        l.text("Issues", "Issues")
    );
    out += &format!("<h1>{} ({})</h1>", l.text("Issues", "Issues"), issues.topics.len());
    for (k, t) in issues.topics.iter().enumerate() {
        out += &format!("<article><h2>{}. {}</h2>", k + 1, esc(&t.title));
        let mut meta = vec![format!("{}: {}", l.text("Status", "Status"), esc(&t.status)), format!("{}: {}", l.text("Soort", "Type"), esc(&t.kind))];
        for (label, value) in [(l.text("Prioriteit", "Priority"), &t.priority), (l.text("Toegewezen aan", "Assigned to"), &t.assigned_to), (l.text("Uiterlijk", "Due"), &t.due_date)] {
            if !value.is_empty() {
                meta.push(format!("{label}: {}", esc(value)));
            }
        }
        if !t.labels.is_empty() {
            meta.push(format!("{}: {}", l.text("Labels", "Labels"), esc(&t.labels.join(", "))));
        }
        meta.push(format!("{} {} · {}", l.text("Gemaakt door", "Made by"), esc(&t.creation_author), esc(t.creation_date.get(..10).unwrap_or(&t.creation_date))));
        out += &format!("<div class=\"meta\">{}</div>", meta.join(" · "));
        if let Some((name, bytes)) = t.viewpoints.first().and_then(|v| v.snapshot.as_ref()) {
            let mime = if name.to_ascii_lowercase().ends_with(".jpg") || name.to_ascii_lowercase().ends_with(".jpeg") { "image/jpeg" } else { "image/png" };
            out += &format!("<img alt=\"\" src=\"data:{mime};base64,{}\">", crate::ui::host_io::base64(bytes));
        }
        if !t.description.is_empty() {
            out += &format!("<p>{}</p>", esc(&t.description).replace('\n', "<br>"));
        }
        for c in &t.comments {
            out += &format!("<div class=\"c\"><div class=\"meta\">{} · {}</div>{}</div>", esc(&c.author), esc(c.date.get(..10).unwrap_or(&c.date)), esc(&c.text));
        }
        out += "</article>";
    }
    out + "</html>\n"
}

#[easy_ext::ext(ReportJobsExt)]
pub impl App {
    /// The viewport out of a picture of the window, as a JPEG at most 1600 pixels wide.
    fn viewport_picture(&self, shot: &iced::window::Screenshot) -> Option<crate::export::report::Jpeg> {
        let s = shot.scale_factor;
        let (w, h) = (shot.size.width, shot.size.height);
        if w == 0 || h == 0 {
            return None;
        }
        let x = ((self.viewport_origin.0 * s).round().max(0.0) as u32).min(w - 1);
        let y = ((self.viewport_origin.1 * s).round().max(0.0) as u32).min(h - 1);
        let (cw, ch) = (((self.viewport_size.0 * s).round() as u32).clamp(1, w - x), ((self.viewport_size.1 * s).round() as u32).clamp(1, h - y));
        let mut rgb = Vec::with_capacity((cw * ch * 3) as usize);
        for row in y..y + ch {
            let from = ((row * w + x) * 4) as usize;
            for px in shot.rgba.get(from..from + (cw * 4) as usize).unwrap_or(&[]).chunks_exact(4) {
                rgb.extend_from_slice(&px[..3]);
            }
        }
        if rgb.len() != (cw * ch * 3) as usize {
            return None;
        }
        crate::reports::jpeg(cw, ch, rgb, 1600)
    }

    /// Begins a PDF report: with the checks and clashes, the pictures are taken first (the view
    /// as it is for the cover, then each group of clashes shown); the issues alone have theirs.
    fn report_begin(&mut self, path: PathBuf, scope: crate::reports::Scope) -> Task<Message> {
        let mut todo: Vec<Shot> = Vec::new();
        if self.model.is_some() {
            if scope == crate::reports::Scope::All {
                todo.push(Shot::Cover);
                todo.extend(self.report_pictured().into_iter().map(Shot::Group));
            }
            // the issues without a picture of their own: one from their viewpoint
            let bare = self.collab.issues.topics.iter().enumerate().filter(|(_, t)| t.viewpoints.first().is_some_and(|v| v.snapshot.is_none())).map(|(k, _)| Shot::Issue(k));
            todo.extend(bare.take(crate::reports::PICTURED));
        }
        self.collab.report_job = Some(ReportJob {
            path,
            scope,
            section: self.section,
            section_on: self.section_on,
            todo,
            pictures: HashMap::new(),
            issue_pictures: HashMap::new(),
            cover: None,
            camera: self.camera,
            selection: self.sel.items().to_vec(),
            hidden: self.hidden.clone(),
            plane: self.plane,
            measured: self.measure.results.clone(),
            open_group: self.collab.open_group,
            clash: self.collab.clash,
            started: Instant::now(),
        });
        self.collab.running = true;
        self.report_next()
    }

    /// The next picture of the report, or, when they are all taken, the report written.
    fn report_next(&mut self) -> Task<Message> {
        let Some(job) = self.collab.report_job.as_ref() else { return Task::none() };
        let Some(&target) = job.todo.first() else {
            self.report_finish();
            return Task::none();
        };
        let started = job.started;
        match target {
            // the cover: the view as it was, nothing selected
            Shot::Cover => {
                self.collab.clash_shown = None;
                self.camera = job.camera;
                self.anim = None;
                self.collab.open_group = None;
                self.collab.clash = None;
                self.sel.clear();
                self.selection_changed();
            }
            // a group: its elements selected and framed
            Shot::Group(g) => {
                self.collab.open_group = Some(g);
                self.collab.clash = None;
                self.sel.clear();
                self.selection_changed();
                self.collab_show_clashes(g);
            }
            // an issue: its viewpoint
            Shot::Issue(k) => {
                self.collab.clash_shown = None;
                let view = self.collab.issues.topics.get(k).and_then(|t| t.viewpoints.first().cloned());
                self.collab.open_group = None;
                self.collab.clash = None;
                if let Some(view) = view {
                    self.collab_show_viewpoint(&view);
                }
                self.finish_animation();
            }
        }
        self.refresh_overlay();
        // a few frames for the window to draw the view as it is now, then the picture
        #[cfg(not(target_arch = "wasm32"))]
        let wait = Task::perform(async { std::thread::sleep(std::time::Duration::from_millis(60)) }, |_| ());
        #[cfg(target_arch = "wasm32")]
        let wait = Task::done(());
        wait.then(|_| suite_app::app::window_picture()).map(move |shot| Message::Collab(Event::ReportShot(started, Arc::new(shot))))
    }

    /// The viewport out of a picture of the window, as PNG.
    fn viewport_png(&self, shot: &iced::window::Screenshot) -> Option<Vec<u8>> {
        let s = shot.scale_factor;
        let (w, h) = (shot.size.width, shot.size.height);
        if w == 0 || h == 0 {
            return None;
        }
        let x = ((self.viewport_origin.0 * s).round().max(0.0) as u32).min(w.saturating_sub(1));
        let y = ((self.viewport_origin.1 * s).round().max(0.0) as u32).min(h.saturating_sub(1));
        let (cw, ch) = (((self.viewport_size.0 * s).round() as u32).clamp(1, w - x), ((self.viewport_size.1 * s).round() as u32).clamp(1, h - y));
        let mut rgba = Vec::with_capacity((cw * ch * 4) as usize);
        for row in y..y + ch {
            let from = ((row * w + x) * 4) as usize;
            rgba.extend_from_slice(shot.rgba.get(from..from + (cw * 4) as usize).unwrap_or(&[]));
        }
        if rgba.len() != (cw * ch * 4) as usize {
            return None;
        }
        rgba.chunks_exact_mut(4).for_each(|px| px[3] = 255);
        crate::ui::host_io::encode_png(cw, ch, &rgba).ok()
    }

    /// The next picture of an issue made of clashes: its clashes shown as a report shows them,
    /// then the picture. When all are taken the view comes back as it was.
    fn collab_clash_shot_next(&mut self) -> Task<Message> {
        if self.model.is_none() || self.collab.report_job.is_some() {
            self.collab.clash_shots.clear();
        }
        let Some((_, rows)) = self.collab.clash_shots.first().cloned() else {
            if let Some(back) = self.collab.clash_shot_back.take() {
                self.collab.clash_shown = None;
                self.camera = back.camera;
                self.anim = None;
                self.section = back.section;
                self.section_on = back.section_on;
                self.sel.clear();
                self.sel.extend(back.selection);
                self.selection_changed();
                self.update_units();
                self.refresh_overlay();
            }
            return Task::none();
        };
        if self.collab.clash_shot_back.is_none() {
            self.finish_animation();
            self.collab.clash_shot_back = Some(ShotBack { camera: self.camera, selection: self.sel.items().to_vec(), section: self.section, section_on: self.section_on });
        }
        // nothing selected: the clashing elements in their own colours; one clash in section
        self.sel.clear();
        self.selection_changed();
        let cut = match rows.as_slice() {
            [one] => self.collab_clash_cut(one),
            _ => None,
        };
        let restore = self.collab.clash_shot_back.as_ref().map(|b| (b.section, b.section_on));
        match (cut, restore) {
            (Some((cut, yaw, pitch)), _) => {
                self.section = Some(cut);
                self.section_on = true;
                (self.camera.yaw, self.camera.pitch) = (yaw, pitch);
            }
            (None, Some((section, on))) => {
                self.section = section;
                self.section_on = on;
            }
            (None, None) => {}
        }
        self.collab_show_rows(rows);
        self.refresh_overlay();
        #[cfg(not(target_arch = "wasm32"))]
        let wait = Task::perform(async { std::thread::sleep(std::time::Duration::from_millis(60)) }, |_| ());
        #[cfg(target_arch = "wasm32")]
        let wait = Task::done(());
        wait.then(|_| suite_app::app::window_picture()).map(|shot| Message::Collab(Event::ClashShot(Arc::new(shot))))
    }

    /// Restore the scene on completion, cancellation or model replacement.
    fn report_restore(&mut self) -> Option<ReportJob> {
        let job = self.collab.report_job.take()?;
        self.section = job.section;
        self.section_on = job.section_on;
        self.collab.running = false;
        self.collab.clash_shown = None;
        self.camera = job.camera;
        self.anim = None;
        self.collab.open_group = job.open_group;
        self.collab.clash = job.clash;
        self.hidden = job.hidden.clone();
        self.plane = job.plane;
        self.measure.results = job.measured.clone();
        self.update_units();
        self.sel.clear();
        self.sel.extend(job.selection.iter().copied());
        self.selection_changed();
        self.refresh_overlay();
        Some(job)
    }

    fn report_finish(&mut self) {
        let Some(job) = self.report_restore() else { return };
        let l = self.collab.language;
        let taken = job.pictures.len() + job.issue_pictures.len() + usize::from(job.cover.is_some());
        let cover = self.report_cover(job.scope, l, job.cover);
        let blocks = self.report_blocks(job.scope, l, &job.pictures, &job.issue_pictures);
        let title = self.report_title(job.scope, l);
        let date = self.report_date();
        let pdf = crate::export::report::report_pdf(&self.report_house(), &cover, &title, &date, &blocks);
        match std::fs::write(&job.path, pdf) {
            Ok(()) => self.collab_note(
                Tone::Success,
                format!("{} {} · {} {} · {:.1} s", l.text("Opgeslagen:", "Saved:"), job.path.display(), taken, l.text("beelden", "pictures"), job.started.elapsed().as_secs_f32()),
            ),
            Err(e) => self.collab_note(Tone::Error, e.to_string()),
        }
    }

    /// Keeps the reports of the check shown as those of the check before, ahead of a new one.
    fn collab_keep_checked(&mut self) {
        let kept: Vec<_> = self.collab.checked.iter().filter_map(|c| Some((c.name.clone(), c.report.as_ref().ok()?.clone()))).collect();
        if !kept.is_empty() {
            self.collab.checked_before = kept;
        }
    }

    /// Takes the reports of an earlier check from the JSON file a check wrote (`--check x.json`).
    fn collab_load_before(&mut self, path: &std::path::Path) -> Result<(), String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let list: Vec<serde_json::Value> = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", path.display()))?;
        self.collab.checked_before = list
            .into_iter()
            .filter_map(|v| Some((v.get("model")?.as_str()?.to_string(), Arc::new(serde_json::from_value::<bim_validator_core::ValidationReport>(v.get("report")?.clone()).ok()?))))
            .collect();
        Ok(())
    }

    /// Whether the shared folder keeps a summary of each day, and the last one there is.
    fn collab_daily_look(&mut self) {
        let folder = self.collab.share_folder.as_deref();
        self.collab.daily = folder.is_some_and(crate::collab::daily::wanted);
        self.collab.daily_last = folder.and_then(crate::collab::daily::last);
    }

    /// The last summary as the address of a new mail: to nobody, for the person to fill in and send.
    /// Its subject is the first line and the name of the folder.
    fn collab_daily_mail(&self) -> Option<String> {
        let l = self.collab.language;
        let (day, text) = self.collab.daily_last.as_ref()?;
        let title = text.lines().next().unwrap_or(day);
        let folder = self.collab.share_folder.as_ref().and_then(|f| f.file_name()).map(|n| format!(" · {}", n.to_string_lossy())).unwrap_or_default();
        let rest = format!("{} summaries/{day}.txt", l.text("De hele samenvatting staat in de projectmap:", "The whole summary is in the project folder:"));
        Some(suite_app::app::common::visit::mail_of(&format!("{title}{folder}"), text, &rest))
    }

    /// Takes what just ran, the checks or the clash tests, into today's summary in the shared
    /// folder, when the project keeps one.
    fn collab_daily(&mut self, checks: bool, clashes: bool) {
        use crate::collab::daily;
        // (the folder says whether: another may have asked for it since the last sync)
        let Some(folder) = self.collab.share_folder.clone().filter(|f| daily::wanted(f)) else { return };
        let mut ran = daily::Day::default();
        for c in self.collab.checked.iter().filter(|_| checks) {
            if let Ok(report) = &c.report {
                ran.take_report(&c.name, report);
            }
        }
        // (a run of a selection says nothing of the whole)
        if clashes && !self.collab.partial_run {
            ran.clashes = Some(self.collab.clashes.iter().filter(|c| c.decision != Decision::Accepted).map(|c| c.key.clone()).collect());
        }
        if ran.reports.is_empty() && ran.clashes.is_none() {
            return;
        }
        let l = self.collab.language;
        if let Err(e) = daily::take(&folder, &self.report_date(), ran, l) {
            self.collab_note(Tone::Error, format!("{}: {e}", l.text("Delen lukt niet", "Sharing failed")));
        }
        self.collab_daily_look();
    }

    /// What passed and failed in the last check and what changed since the check before, and the
    /// clashes of the last run; as plain text.
    fn collab_check_summary(&self, l: Language) -> String {
        fn named(list: &[(String, Arc<bim_validator_core::ValidationReport>)]) -> Vec<(String, &bim_validator_core::ValidationReport)> {
            list.iter().map(|(n, r)| (n.clone(), r.as_ref())).collect()
        }
        let now: Vec<_> = self.collab.checked.iter().filter_map(|c| Some((c.name.clone(), c.report.as_ref().ok()?.clone()))).collect();
        let summary = bim_validator_core::summarize(&named(&self.collab.checked_before), &named(&now));
        let language = if l == Language::Dutch { bim_validator_core::ReportLanguage::Dutch } else { bim_validator_core::ReportLanguage::English };
        let mut out = bim_validator_core::summary_text(&summary, &self.report_date(), language);
        if !self.collab.clashes.is_empty() {
            let open = self.collab.clashes.iter().filter(|c| c.decision != Decision::Accepted).count();
            out.push_str(&format!("\nClashes: {open} {}", l.text("open", "open")));
            if self.collab.compared {
                let new = self.collab.clashes.iter().filter(|c| c.fresh).count();
                out.push_str(&format!(" · {new} {} · {} {}", l.text("nieuw", "new"), self.collab.resolved.len(), l.text("opgelost", "solved")));
            }
            out.push('\n');
        }
        out
    }

    /// A report as text: the checks as HTML, CSV or JSON, the issues as HTML, the clashes as CSV.
    fn collab_text_report(&self, kind: Report, l: Language) -> String {
        let reports = || self.collab.checked.iter().filter_map(|c| Some((c.name.as_str(), c.report.as_ref().ok()?)));
        match kind {
            Report::Csv => report_csv(&self.collab.checked),
            Report::Summary => self.collab_check_summary(l),
            Report::Json => serde_json::to_string_pretty(&reports().map(|(name, r)| serde_json::json!({"model": name, "report": **r})).collect::<Vec<_>>()).unwrap_or_default(),
            Report::Html => {
                let language = if l == Language::Dutch { bim_validator_core::ReportLanguage::Dutch } else { bim_validator_core::ReportLanguage::English };
                bim_validator_core::reports_html(reports().map(|(name, report)| (name, report.as_ref())), language)
            }
            Report::IssuesHtml => issues_html(&self.collab.issues, l),
            Report::ClashesCsv => {
                let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
                let mut out = "rule,group,kind,distance_mm,decision,a,b,a_global_id,b_global_id,x,y,z
".to_string();
                for c in &self.collab.clashes {
                    let kind = match c.kind {
                        _ if c.copy => "double",
                        Kind::Crossing => "crossing",
                        Kind::Inside => "inside",
                        Kind::Near => "clearance",
                        Kind::Above => "above",
                        Kind::Blocked => "no room",
                        Kind::Measured(_) => "measure",
                        Kind::Counted(_) => "must",
                        Kind::Hidden => "out of sight",
                        Kind::Unframed => "steel missing",
                    };
                    let at = self.collab_to_world(Vec3::from_array(c.at));
                    let guid = |id| self.collab_guid_of(id).unwrap_or_default();
                    out.push_str(&format!("{},{},{kind},{:.0},{},{},{},{},{},{:.3},{:.3},{:.3}
", quote(&c.rule), c.group + 1, match c.kind { Kind::Unframed => 0.0, Kind::Measured(_) | Kind::Counted(_) => c.distance, _ => c.distance * 1000.0 }, c.decision.key(), quote(&c.a_name), quote(&c.b_name), guid(c.a), guid(c.b), at[0], at[1], at[2]));
                }
                out
            }
            Report::OwnIds => self.collab.custom_rules().and_then(|r| r.own_ids()).unwrap_or_default(),
            Report::Pdf | Report::Xlsx | Report::IssuesPdf => String::new(),
        }
    }
}
