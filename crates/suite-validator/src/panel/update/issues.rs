//! The issues: the list, the issue shown and what is changed of it, its pictures.

use super::*;

#[easy_ext::ext(IssuesEventsExt)]
pub(super) impl App {
    fn on_issues(&mut self, event: Event) -> Task<Message> {
        let l = self.collab.language;
        match event {
            Event::TickIssue(guid, on) => {
                if on {
                    self.collab.ticked.insert(guid);
                } else {
                    self.collab.ticked.remove(&guid);
                }
            }
            Event::TickShown(true) => {
                let shown: Vec<String> = self.collab.issues_listed().into_iter().map(|t| t.guid.clone()).collect();
                self.collab.ticked.extend(shown);
            }
            // the hidden ones too, so that nothing goes along unseen
            Event::TickShown(false) => self.collab.ticked.clear(),
            Event::OrderIssues(order) => self.collab.issue_order = order,
            Event::GroupIssues(by) => self.collab.issue_grouping = by,
            Event::IssuesPer(per) => self.collab.issues_per = per,
            Event::ChangesClose => self.collab.overview = None,
            Event::Topic(guid) => {
                self.collab.topic = guid.clone();
                self.collab.labels_text = guid.as_ref().and_then(|g| self.collab.issues.topics.iter().find(|t| &t.guid == g)).map(|t| t.labels.join(", ")).unwrap_or_default();
                self.collab.comment.clear();
                let view = guid.and_then(|g| self.collab.issues.topics.iter().find(|t| t.guid == g)).and_then(|t| t.viewpoints.first().cloned());
                match view {
                    Some(view) => self.collab_show_viewpoint(&view),
                    // another issue, or none: the dimensions and colours of the one before go
                    None => {
                        self.collab_clear_markup();
                        self.colour_as_viewpoint(&[]);
                    }
                }
            }
            Event::Viewpoint(guid, k) => {
                let view = self.collab.issues.topics.iter().find(|t| t.guid == guid).and_then(|t| t.viewpoints.get(k).cloned());
                if let Some(view) = view {
                    self.collab_show_viewpoint(&view);
                }
            }
            Event::NewIssue => {
                let mut topic = Topic::new(l.text("Nieuw issue", "New issue"), &self.collab.author);
                topic.priority = "Normal".into();
                if self.model.is_some() {
                    topic.viewpoints.push(self.collab_viewpoint_now());
                    self.collab.shot_for = Some(topic.guid.clone());
                }
                self.collab.topic = Some(topic.guid.clone());
                self.collab.issues.topics.push(topic);
                self.collab.issues_changed = true;
                self.collab.tab = Tab::Issues;
                if self.collab.shot_for.is_some() {
                    return suite_app::app::window_picture().map(|shot| Message::Collab(Event::Shot(Arc::new(shot))));
                }
            }
            Event::ClashShot(shot) => {
                if self.collab.clash_shots.is_empty() {
                    return Task::none();
                }
                let (guid, rows) = self.collab.clash_shots.remove(0);
                let png = self.viewport_png(&shot);
                let mut now = self.collab_viewpoint_now();
                if let Some(cut) = self.section.filter(|_| self.section_on && rows.len() == 1) {
                    now.clipping_planes.clear();
                    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                        for (point, direction) in [(cut.min, -axis), (cut.max, axis)] {
                            now.clipping_planes.push(ClippingPlane { location: self.collab_to_world(point), direction: direction.as_dvec3().to_array() });
                        }
                    }
                }
                if let Some(view) = self.collab.issues.topics.iter_mut().find(|t| t.guid == guid).and_then(|t| t.viewpoints.first_mut()) {
                    // the viewpoint looks as the picture does
                    view.camera = now.camera;
                    view.clipping_planes = now.clipping_planes;
                    if let Some(png) = png {
                        view.snapshot = Some(("snapshot.png".into(), png));
                    }
                }
                return self.collab_clash_shot_next();
            }
            Event::Shot(shot) => {
                let Some(guid) = self.collab.shot_for.take() else { return Task::none() };
                if let Some(png) = self.viewport_png(&shot) {
                    if let Some(view) = self.collab.issues.topics.iter_mut().find(|t| t.guid == guid).and_then(|t| t.viewpoints.first_mut()) {
                        view.snapshot = Some(("snapshot.png".into(), png));
                    }
                }
            }
            Event::Title(title) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.title = title;
                    topic.touch(&author);
                }
            }
            Event::Description(description) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.description = description;
                    topic.touch(&author);
                }
            }
            Event::Status(status) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.status = status.to_string();
                    topic.touch(&author);
                }
            }
            Event::Priority(priority) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.priority = priority.to_string();
                    topic.touch(&author);
                }
            }
            Event::Assigned(to) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.assigned_to = to;
                    topic.touch(&author);
                }
            }
            Event::Comment(draft) => self.collab.comment = draft,
            Event::User(name) => {
                self.collab.author = name.clone();
                if let (Some(file), false) = (user_file(), name.trim().is_empty()) {
                    let _ = file.parent().map(std::fs::create_dir_all);
                    let _ = std::fs::write(file, name.trim());
                }
            }
            Event::Due(due) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.due_date = due;
                    topic.touch(&author);
                }
            }
            Event::Labels(labels) => {
                self.collab.labels_text = labels.clone();
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.labels = labels.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                    topic.touch(&author);
                }
            }
            Event::KindOf(kind) => {
                let author = self.collab.author.clone();
                if let Some(topic) = self.collab_topic_mut() {
                    topic.kind = kind.to_string();
                    topic.touch(&author);
                }
            }
            Event::AssignTo(person) => return self.collab_handle(Event::Assigned(person.1)),
            Event::Search(search) => self.collab.search = search,
            Event::ShowClosed(on) => self.collab.show_closed = on,
            Event::FilterStatus(status) => self.collab.status_filter = status,
            Event::FilterAssignee(who) => self.collab.assignee_filter = who,
            Event::AddComment => {
                let (author, draft) = (self.collab.author.clone(), std::mem::take(&mut self.collab.comment));
                if draft.trim().is_empty() {
                    return Task::none();
                }
                if let Some(topic) = self.collab_topic_mut() {
                    let at = topic.viewpoints.first().map(|v| v.guid.clone());
                    topic.comment(draft.trim(), &author, at);
                }
            }
            Event::ClearMarkup => self.collab_clear_markup(),
            Event::RemoveTopic => {
                if let Some(guid) = self.collab.topic.take() {
                    self.collab.share_removed.push(guid.clone());
                    if self.collab.server.ready() {
                        self.collab.server_removed.push(guid.clone());
                    }
                    self.collab.ticked.remove(&guid);
                    self.collab.issues.topics.retain(|t| t.guid != guid);
                    self.collab.issues_changed = true;
                    self.collab_clear_markup();
                }
            }
            Event::OnlyMine(on) => self.collab.only_mine = on,
            other => debug_assert!(false, "{other:?} is of another group"),
        }
        Task::none()
    }
}
