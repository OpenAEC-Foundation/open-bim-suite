use crate::ext::validator::*;
use super::*;

mod files;
mod issues;
mod checks;
mod info_rules;
mod clashes;
mod clash_rules;
mod matrix;
mod server;

use files::FilesEventsExt;
use issues::IssuesEventsExt;
use checks::ChecksEventsExt;
use info_rules::InfoRulesEventsExt;
use clashes::ClashesEventsExt;
use clash_rules::ClashRulesEventsExt;
use matrix::MatrixEventsExt;
use server::ServerEventsExt;

/// Writes the issues to `path`: a BCF archive, or by its name an IFCX file. An IFCX file that is
/// there (that of the model) keeps all it holds but its issues; with `beside` those stay too, and
/// only the issues given are taken in with them. Without `replace` nothing that is there is written
/// to.
pub fn write_issues(issues: &Issues, three: bool, path: &std::path::Path, beside: bool, replace: bool) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", path.display());
    let bytes = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ifcx")) {
        let there = if path.is_file() { Some(std::fs::read_to_string(path).map_err(said)?) } else { None };
        let mut all = match &there {
            Some(text) if beside => Issues::read_ifcx(text)?,
            _ => Issues::default(),
        };
        let issues = if all.topics.is_empty() {
            issues
        } else {
            all.merge(issues.clone());
            &all
        };
        issues.write_ifcx(there.as_deref(), &[bim_library::schema::import()])?.into_bytes()
    } else {
        issues.write_as(three)?
    };
    crate::export::write_file(path, replace, |out| out.write_all(&bytes)).map_err(said)
}

#[easy_ext::ext(ValidatorUpdateExt)]
pub impl App {
    fn collab_update(&mut self, event: Event) -> Task<Message> {
        if let Event::Package(action) = event {
            return self.package_action(action);
        }
        let looked = matches!(event, Event::Tab(Tab::Issues | Tab::Clashes) | Event::Beside(Some(Tab::Issues | Tab::Clashes)) | Event::Below(Some(Tab::Issues | Tab::Clashes)));
        let (was, chosen) = (self.collab.tab, matches!(event, Event::Tab(_)));
        // where the parts show is what is asked for: nothing changes places after it
        let laid = matches!(event, Event::Beside(_) | Event::Below(_) | Event::Apart(_) | Event::PartTo(..) | Event::PartDropped(..) | Event::LayoutPick(_));
        let dragged = matches!(event, Event::ModelsHeight(Some(_)) | Event::BesideHeight(Some(_)) | Event::BelowHeight(Some(_)));
        self.collab.refresh();
        if let Event::ClashAmount(k, typed) = &event {
            if let Some(kept) = self.collab.amounts.get_mut(*k) {
                *kept = typed.clone();
            }
        }
        if let Event::ClashSightShare(k, typed) = &event {
            if let Some(kept) = self.collab.sight_shares.get_mut(*k) {
                *kept = typed.clone();
            }
        }
        if let Event::RoomAmount(k, typed) = &event {
            if let Some(kept) = self.collab.room_amounts.get_mut(*k) {
                *kept = typed.clone();
            }
        }
        if let Event::MatrixAmount(typed) = &event {
            self.collab.matrix_amount = typed.clone();
        }
        let task = self.collab_handle(event);
        // the part that shows beside the panel or under the 3D view: chosen for the panel the two
        // change places; gone to by itself (the clashes a run found) it is in view already, and
        // the panel stays
        let went = !laid && self.collab.tab != was;
        if went && self.collab.apart_shown() == Some(self.collab.tab) {
            // likewise for the part in a window of its own: chosen, it comes back into the panel
            if !chosen {
                self.collab.tab = was;
            } else if crate::app::kinds::validator::layout::PARTS.contains(&self.collab.tab) {
                self.collab.apart = None;
            }
        } else if went && self.collab.beside == Some(self.collab.tab) {
            if chosen {
                // (the issues are chosen in the Collaborator: what the Validator shows stays)
                if crate::app::kinds::validator::layout::PARTS.contains(&self.collab.tab) {
                    self.collab.beside = super::view::BESIDE.contains(&was).then_some(was);
                }
            } else if self.collab.beside_seen {
                self.collab.tab = was;
            }
        } else if went && self.collab.below == Some(self.collab.tab) {
            if chosen {
                if crate::app::kinds::validator::layout::PARTS.contains(&self.collab.tab) {
                    self.collab.below = super::view::BESIDE.contains(&was).then_some(was);
                }
            } else if self.collab.below_seen {
                self.collab.tab = was;
            }
        }
        // (kept when an edge is let go, not at every step of the drag)
        if !dragged {
            self.collab.keep_layout();
        }
        self.collab.refresh();
        self.collab_refresh_sides();
        self.inform_refresh();
        // a project shared through a folder: what changed here goes to it, and what the others
        // wrote comes in when the issues or the clashes are looked at
        if self.collab.share_folder.is_some() && !self.collab.running && (self.collab_share_mark() != self.collab.share_seen || looked) {
            self.collab_sync(false);
        }
        task
    }

    fn collab_handle(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        self.collab.bring_built_in();
        // a file dialog answered: its notice goes
        if matches!(event, Event::Opened(..) | Event::SaveSelectionTo(_) | Event::SaveIssuesTo(_) | Event::SendTo(_) | Event::SaveRulesTo(_) | Event::ExportTo(..) | Event::OptimizeTo(_)) && self.collab.dialog_open {
            self.collab.dialog_open = false;
            self.collab.notice = None;
        }
        // a report format chosen: its list closes
        if matches!(event, Event::Export(_)) {
            self.collab.export_open = false;
        }
        if self.collab.running && matches!(event, Event::Export(_) | Event::ExportTo(_, Some(_))) {
            self.collab_note(Tone::Info, l.text("Wacht tot de lopende taak klaar is.", "Wait for the current task to finish."));
            return Task::none();
        }
        if matches!(event, Event::Export(Report::Html) | Event::ExportTo(Report::Html, Some(_))) && self.collab.checked.is_empty() {
            self.collab.tab = Tab::Checks;
            self.collab_note(Tone::Info, l.text("Controleer het model voordat je een rapport opslaat.", "Check the model before saving a report."));
            return Task::none();
        }
        let asks = matches!(event, Event::Open(_) | Event::SaveSelection | Event::SaveIssues | Event::Send | Event::SaveRules | Event::Export(_) | Event::Optimize);
        let task = self.collab_dispatch(event);
        // a file dialog asked for: say it is coming until it answers
        if asks {
            self.collab.dialog_open = true;
            self.collab_note(Tone::Info, l.text("Het bestandsvenster wordt geopend; de eerste keer kan dat even duren.", "The file dialog is opening; the first time it can take a moment."));
        }
        task
    }

    fn prepare_check_results(&mut self, checked: &mut Vec<Checked>, rules: &RuleSet) {
        for file in checked.iter_mut() {
            if let Err(error) = &file.report {
                let schema = self.models.get(file.model).map_or("", |entry| &entry.model.format);
                file.report = Ok(Arc::new(partial_report(error, schema, self.collab.language)));
            }
        }
        self.collab.routes = self.shape_checks(checked, rules);
        self.collab.route_shown = None;
        self.collab.finding_page = 0;
        self.collab.finding_group = None;
    }

    fn collab_dispatch(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        if matches!(&event, Event::ModelChecks(_) | Event::Ils(_) | Event::Rooms(_)
            | Event::RoomAmount(..) | Event::AddInfoRule
            | Event::RemoveInfoRule(_) | Event::InfoRuleOn(..) | Event::InfoRuleField(..)
            | Event::InfoClass(..) | Event::InfoProperty(..) | Event::InfoCondition(..))
        {
            self.collab.discard_checks();
        }
        match event {
            Event::Package(action) => return self.package_action(action),
            Event::Tab(tab) => {
                self.collab.tab = tab;
                if tab == Tab::Packages { self.refresh_package_index(); }
            }
            Event::Dismiss => self.collab.notice = None,
            Event::Cancel => {
                if self.collab.report_job.is_some() {
                    self.report_restore();
                    self.collab_note(Tone::Info, l.text("Rapport gestopt.", "Report stopped."));
                    return Task::none();
                }
                if self.collab.checking {
                    self.collab.discard_checks();
                    self.collab_note(Tone::Info, l.text("Controle gestopt.", "Check stopped."));
                    return Task::none();
                }
                if self.collab.clashing {
                    // what was found before went when it began: nothing to show
                    self.collab.clashing = false;
                    self.collab.clash_ran = None;
                    self.collab_note(Tone::Info, l.text("Zoeken gestopt.", "Search stopped."));
                }
                self.collab.cancel.store(true, Ordering::Relaxed);
                self.collab.run += 1;
                self.collab.running = false;
            }
            Event::CompareOld(c) => self.collab.compare_pair.0 = c.0,
            Event::CompareNew(c) => self.collab.compare_pair.1 = c.0,
            Event::Compare => {
                let (old, new) = self.collab.compare_pair;
                let Some(model) = self.model.clone() else { return Task::none() };
                if self.models.len() < 2 || old == new || old >= self.models.len() || new >= self.models.len() {
                    self.collab_note(Tone::Warning, l.text("Open twee versies van een model (Toevoegen) en kies welke oud en welke nieuw is.", "Open two versions of a model (Add) and choose which is old and which is new."));
                    return Task::none();
                }
                let mut found = compare_models(&model, old as u32, new as u32);
                let name = |k: usize| self.models[k].model.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                (found.old, found.new) = (name(old), name(new));
                self.collab.comparison = Some(found);
                self.collab.tab = Tab::Compare;
            }
            Event::ComparePick(list, k) => {
                let id = self.collab.comparison.as_ref().and_then(|c| match list {
                    0 => c.added.get(k).map(|x| x.0),
                    1 => c.removed.get(k).map(|x| x.0),
                    _ => c.changed.get(k).map(|x| x.0),
                });
                if let Some(id) = id {
                    self.collab_go_to([id]);
                }
            }
            Event::Isolate(on) => return self.collab_handle(Event::OnClick(if on { OnClick::Isolate } else { OnClick::default() })),
            Event::OnClick(choice) => {
                let was_alone = self.collab.isolate;
                self.collab.on_click = choice;
                self.collab.isolate = choice == OnClick::Isolate;
                // the automatic box of a finding goes with any other choice, unless moved by hand
                if choice != OnClick::Box && self.collab.clash.is_none() {
                    if let Some(cut) = self.collab.clash_cut.take() {
                        if self.section == Some(cut) { self.section_on = false; }
                    }
                }
                if was_alone {
                    self.show_all_elements();
                }
                // the finding picked shows at once as the new choice asks
                let picked = match self.sel.items() { [Pickable::Element(id)] => Some(*id), _ => None };
                match (self.model.clone(), picked) {
                    (Some(model), Some(id)) if self.collab.tab == Tab::Checks && self.collab.clash.is_none() => self.collab_show_finding(&model, id),
                    _ if self.collab.isolate => self.isolate_selection(),
                    _ => {}
                }
            }
            Event::Inform(e) => return self.inform_handle(e),
            Event::Views(e) => return self.rule_views_handle(e),
            Event::Classes(e) => return self.classify_handle(e),
            Event::Cloud(e) => return self.cloud_handle(e),
            Event::ModelsHeight(height) => self.collab.models_height = height.filter(|h| h.is_finite()).map(|h| h.max(super::grip::LEAST_HEIGHT)),
            Event::BesideHeight(height) => self.collab.beside_height = height.filter(|h| h.is_finite()).map(|h| h.max(super::grip::LEAST_BESIDE)),
            Event::BelowHeight(height) => self.collab.below_height = height.filter(|h| h.is_finite()).map(|h| h.max(super::grip::LEAST_BELOW)),
            Event::Beside(..) | Event::Below(..) | Event::Apart(..) | Event::PartTo(..) | Event::PartDropped(..) | Event::LayoutKept | Event::LayoutReset
                | Event::LayoutTyped(..) | Event::LayoutSave | Event::LayoutPick(..) | Event::LayoutDelete(..) => {
                self.collab.layout_event(&event);
            }
            Event::Open(..) | Event::Opened(..) | Event::SaveIssues | Event::SaveIssuesTo(..) | Event::SaveSelection
                | Event::SaveSelectionTo(..) | Event::Bcf3(..) | Event::Party(..) | Event::SendOpen(..) | Event::Send
                | Event::SendTo(..) | Event::SaveRules | Event::SaveRulesTo(..) | Event::ExportIssues
                | Event::Export(..) | Event::ExportTo(..) | Event::ExportOpen(..) | Event::Optimize
                | Event::OptimizeTo(..) | Event::Optimized(..) | Event::ReportShot(..) | Event::House(..)
                | Event::HouseLogo | Event::HouseLogoIs(..) | Event::HouseLogoOff => return self.on_files(event),
            Event::TickIssue(..) | Event::TickShown(..) | Event::OrderIssues(..) | Event::GroupIssues(..)
                | Event::IssuesPer(..) | Event::ChangesClose | Event::Topic(..) | Event::Viewpoint(..)
                | Event::NewIssue | Event::ClashShot(..) | Event::Shot(..) | Event::Title(..) | Event::Description(..)
                | Event::Status(..) | Event::Priority(..) | Event::Assigned(..) | Event::Comment(..) | Event::User(..)
                | Event::Due(..) | Event::Labels(..) | Event::KindOf(..) | Event::AssignTo(..) | Event::Search(..)
                | Event::ShowClosed(..) | Event::FilterStatus(..) | Event::FilterAssignee(..) | Event::AddComment
                | Event::ClearMarkup | Event::RemoveTopic | Event::OnlyMine(..) => return self.on_issues(event),
            Event::OnlyFailed(..) | Event::RuleSet(..) | Event::ModelChecks(..) | Event::Ils(..) | Event::Rooms(..)
                | Event::RoomAmount(..) | Event::RemoveIds(..) | Event::ShowCheckSettings(..) | Event::Check
                | Event::Checked(..) | Event::Spec(..) | Event::FindingGroup(..) | Event::FindingPage(..)
                | Event::Finding(..) | Event::IssuesFromChecks | Event::ShowAdvanced(..) | Event::DropAdvanced
                | Event::CheckSet(..) | Event::CheckSetsOpen(..) | Event::CheckModel(..) | Event::ResultsModel(..)
                | Event::ResultsFull(..) => return self.on_checks(event),
            Event::RemoveAllInfoRules | Event::AddInfoRule | Event::Bsdd(..) | Event::BsddGave(..)
                | Event::InfoPick(..) | Event::InfoBsdd | Event::InfoSearch(..) | Event::InfoClass(..)
                | Event::InfoProperty(..) | Event::InfoCondition(..) | Event::BsddClasses(..)
                | Event::BsddProperties(..) | Event::RemoveInfoRule(..) | Event::InfoRuleOn(..)
                | Event::InfoRuleField(..) => return self.on_info_rules(event),
            Event::Decide(..) | Event::ClashFor(..) | Event::ClashNote(..) | Event::GroupFor(..)
                | Event::GroupNote(..) | Event::ClashComment(..) | Event::AddClashComment(..) | Event::ShowAccepted(..) | Event::SectionAround | Event::Step(..)
                | Event::ClashSelection | Event::Clash | Event::Clashed(..) | Event::PickClash(..)
                | Event::IssueFromClash(..) | Event::IssuesFromClashes | Event::ClashModel(..) | Event::OpenTest(..)
                | Event::ResultsClashSet(..) | Event::ClashPage(..) | Event::ClashGroupPage(..) | Event::ShowRuns(..)
                | Event::ShowResolved(..) | Event::DecidePicked(..) | Event::IssueFromPicked
                | Event::GroupProperty(..) | Event::GroupBy(..) | Event::PickGroup(..) | Event::DecideGroup(..)
                | Event::IssueFromGroup(..) => return self.on_clashes(event),
            Event::ClashLimit(..) | Event::ClashOn(..) | Event::ClashStoreys(..) | Event::ClashProperty(..)
                | Event::ClashValue(..) | Event::ClashSightNames(..) | Event::ClashFrameWalls(..)
                | Event::ClashBothSides(..) | Event::ClashSightShare(..) | Event::ClashPairs(..)
                | Event::ClashBetween(..) | Event::ClashKindOf(..) | Event::ClashAmount(..) | Event::ClashMeasure(..)
                | Event::ClashBound(..) | Event::ClashExcept(..) | Event::ClashFoundBy(..) | Event::ClashName(..)
                | Event::ClashSide(..) | Event::AddClashRule | Event::RemoveClashRule(..) | Event::RemoveAllClashRules
                | Event::ClashRuleOpen(..) | Event::ClashRuleMore(..) | Event::ClashMatrixOpen(..)
                | Event::ShowClashAdvanced(..) | Event::EditClashSet(..) | Event::DropClashAdvanced
                | Event::ClashSet(..) | Event::ClashSetsOpen(..) | Event::ClashTestOn(..) | Event::AutoRerun(..) => return self.on_clash_rules(event),
            Event::MatrixCell(..) | Event::AddDiscipline | Event::RemoveDiscipline(..) | Event::DisciplineName(..)
                | Event::DisciplineSide(..) | Event::MatrixAmount(..) | Event::MatrixColumnPick(..)
                | Event::MatrixColumnMove(..) | Event::MatrixColumnDrop(..) | Event::MatrixColumnSize(..)
                | Event::MatrixColumnWidth(..) | Event::MatrixBetween(..) => return self.on_matrix(event),
            Event::Setup(..) | Event::Server(..) | Event::ServerConnect | Event::ServerSaid(..)
                | Event::ServerProject(..) | Event::ServerSync | Event::ServerSynced(..) | Event::ServerOff
                | Event::ShareFolder | Event::ShareFolderIs(..) | Event::Unshare | Event::Sync
                | Event::Daily(..) | Event::DailyOpen(..) | Event::DailyCopy | Event::DailyMail => return self.on_server(event),
        }
        Task::none()
    }
}
