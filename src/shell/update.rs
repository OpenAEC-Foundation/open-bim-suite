use crate::app::ext::*;
use super::*;

/// What an event of the window means for the splitter that is being pulled.
pub(super) fn splitter_pulled(event: &iced::Event) -> Option<Msg> {
    match event {
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Msg::SplitterMove(*position)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Msg::SplitterRelease),
        _ => None,
    }
}

/// Whether a message of the shell means that the field being typed in is done with.
fn leaves_field(message: &Msg) -> bool {
    use iced::keyboard::{key::Named, Key};
    match message {
        Msg::Key(press) => !matches!(press.key, Key::Named(Named::Escape | Named::Shift | Named::Control | Named::Alt | Named::AltGraph | Named::Super | Named::CapsLock | Named::NumLock)),
        Msg::Navigate(_) | Msg::CloseWindow | Msg::CloseProject(_) | Msg::SelectProject(_) | Msg::Product(_) | Msg::RibbonTab(_) | Msg::RibbonRun(_) | Msg::Backstage(_) | Msg::Dialog(_) => true,
        _ => false,
    }
}

impl Studio {
    pub fn update(&mut self, message: Msg) -> Task<Msg> {
        // Camera motion leaves the command set intact. Invalidate on any
        // other input and whenever navigation changes the projection.
        use crate::viewport::Navigate;
        let moving = matches!(&message, Msg::App(m) | Msg::Project(_, m) if matches!(m,
            Message::Tick | Message::NavigateSheet { .. } | Message::Navigate(Navigate::Orbit { .. } | Navigate::Pan { .. } | Navigate::Zoom { .. } | Navigate::Look { .. })
        ));
        self.tell_keys();
        // what is typed for an element is used before a key or the shell does something else
        // (the messages of the app see to it themselves; Escape drops it)
        if self.app.modeller.typing_waits && leaves_field(&message) {
            let used = self.update(Msg::App(Message::ElementFieldDone));
            // Tab goes on to the next field, and does not edit the element
            return Task::batch([used, match message {
                Msg::Navigate(step) => openaec_ui::keyboard::navigate(step),
                message => self.update(message),
            }]);
        }
        let ortho = self.app.camera.ortho;
        // (a frame of a file that loads or is saved moves its progress, no camera)
        let still = matches!(self.app.status, Status::Loading { .. } | Status::Saving { .. });
        if !moving || still {
            self.panels_made = self.panels_made.wrapping_add(1);
        }
        if !moving {
            self.app.sheet_kept.forget();
            *self.commands_kept.get_mut().unwrap_or_else(|e| e.into_inner()) = None;
        }
        // the Viewer only looks at a view: its bar has no tools to dimension, write or cut
        self.app.set_viewer_mode(self.product().only_looks());
        self.app.fm.lang = self.l();
        crate::app::set_ui_language(self.l());
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            self.app.collab.language = self.l();
            self.app.collab.refresh();
            self.app.collab_refresh_sides();
        }
        // the app knows whether the Modeller is shown: there an opened file's walls have grips
        self.app.modeller.in_modeller = self.product() == Product::Modeller;
        self.app.modeller.netherlands = self.country_on("nl");
        // a document picked at an element of the model opens in Docs, the product
        if matches!(message, Msg::App(Message::Docs(crate::app::DocsMessage::Show(_)))) {
            self.set_product(Product::Docs);
        }
        // the type of the selection opened for editing: its editors are the Library's
        if matches!(message, Msg::App(Message::TypeSelect(crate::app::kinds::modeller::type_select::TypeSelectMessage::Edit))) && self.app.type_edit_opens() {
            self.set_product(Product::Library);
        }
        // issues made of checks or clashes are worked through in the Collaborator: it opens on them
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        let making_issues = matches!(message, Msg::App(Message::Collab(crate::app::collab::Event::IssuesFromChecks | crate::app::collab::Event::IssuesFromClashes)));
        let task = self.handle(message);
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if making_issues && self.app.collab.tab == crate::app::kinds::validator::state::Tab::Issues {
            self.set_product(Product::Collaborator);
        }
        if moving && self.app.camera.ortho != ortho {
            self.panels_made = self.panels_made.wrapping_add(1);
            *self.commands_kept.get_mut().unwrap_or_else(|e| e.into_inner()) = None;
        }
        // embedded in a page: the view takes the theme the page gave it (`set_display`), not kept
        if self.embedded {
            let theme = match self.app.theme {
                ThemeKind::Night => ThemeId::Dark,
                ThemeKind::Blueprint => ThemeId::Blueprint,
                _ => ThemeId::Light,
            };
            if viewport_kind(self.prefs.theme()) != viewport_kind(theme) {
                self.prefs.theme = theme.key().into();
            }
        }
        self.app.modeller.in_modeller = self.product() == Product::Modeller;
        self.app.modeller.netherlands = self.country_on("nl");
        // the numbering is a window of its own, there as long as one is open
        let numbering = self.app.modeller.in_modeller && self.app.modeller.numbering.is_some();
        match self.dialog {
            None if numbering => self.dialog = Some(Dialog::Numbering),
            Some(Dialog::Numbering) if !numbering => self.dialog = None,
            _ => {}
        }
        let docs = self.docs_follow_product();
        let ifcx = self.ifcx_follow_product();
        self.follow_sketch_tab();
        self.keep_dev_session();
        Task::batch([task, docs, ifcx])
    }

    fn handle(&mut self, message: Msg) -> Task<Msg> {
        // the window works on the project as it is; what goes to the app, the app sees to
        let to_app = match &message {
            Msg::App(Message::Remote(call)) => !call.cmd.starts_with("ui_"),
            Msg::App(_) | Msg::Project(..) => true,
            _ => false,
        };
        if !to_app {
            self.app.show_waiting();
        }
        match message {
            // the window driven as a person drives it: its controls, a click, typing
            #[cfg(not(target_arch = "wasm32"))]
            Msg::App(Message::Remote(call)) if call.cmd.starts_with("ui_") => return self.ui_command(call),
            Msg::App(message) if self.product() == Product::Viewer && !message.allowed_in_viewer() => return Task::none(),
            Msg::App(Message::WalkKey { key, down: false, .. }) if self.movement_keys.iter().any(|(c, _, _)| *c == key) => {
                // A short chord, including overlapping W then A, is typed in press order.
                return self.flush_taps();
            }
            Msg::App(message) => {
                #[cfg(windows)]
                if matches!(&message, Message::Remote(call) if call.cmd == "screenshot")
                    || (matches!(message, Message::Tick) && crate::frame_log::spin())
                {
                    if let Some(raw) = self.native_window.filter(|_| std::env::var_os("O3V_MCP_BACKGROUND").is_some()) {
                        // A hidden surface has no compositor clock. A screenshot starts a
                        // bounded sample when the frame profiler is explicitly enabled.
                        thread_local! { static SAMPLE: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) }; }
                        if !matches!(message, Message::Tick) {
                            SAMPLE.set(Some(std::time::Instant::now()));
                            crate::dpi_drag::paint_background_frame(raw);
                        } else if SAMPLE.get().is_some_and(|start| start.elapsed().as_secs() < 7) {
                            crate::dpi_drag::paint_background_frame(raw);
                        }
                    }
                }
                if matches!(message, Message::WalkStop) { self.movement_keys.clear(); }
                // exporting the sheets picked closes their dialog; the save dialog follows
                if matches!(message, Message::SheetExport(crate::app::sheet_export::Event::Go)) {
                    self.dialog = None;
                }
                let thin = self.app.thin_lines ^ matches!(message, Message::ToggleThinLines);
                if thin != self.prefs.thin_lines {
                    self.prefs.thin_lines = thin;
                    self.save_prefs();
                }
                // how the 3D view draws its grids and levels is kept between sessions
                let kept = (self.app.grid_heads_hidden, self.app.grid_dims, self.app.levels_3d, self.app.ambient, self.app.front_cut);
                if kept != (self.prefs.grid_heads_hidden, self.prefs.grid_dims, self.prefs.levels_3d, self.prefs.ambient, self.prefs.front_cut) {
                    (self.prefs.grid_heads_hidden, self.prefs.grid_dims, self.prefs.levels_3d, self.prefs.ambient, self.prefs.front_cut) = kept;
                    self.save_prefs();
                }
                if self.app.sun != self.prefs.sun {
                    self.prefs.sun = self.app.sun;
                    self.save_prefs();
                }
                // the snaps and the angles; all snaps off (F3) is for now, not for the next time
                let snaps = self.app.modeller.snaps_saved.unwrap_or(self.app.modeller.snaps);
                if (snaps, self.app.modeller.angles) != (self.prefs.snaps, self.prefs.angles) {
                    (self.prefs.snaps, self.prefs.angles) = (snaps, self.app.modeller.angles);
                    self.save_prefs();
                }
                // and which parts of the gizmo show
                if self.app.gizmo_parts != self.prefs.gizmo {
                    self.prefs.gizmo = self.app.gizmo_parts;
                    self.save_prefs();
                }
                // and what the mouse buttons do
                if self.app.mouse_buttons != self.prefs.mouse_buttons || self.app.key_navigation != self.prefs.key_navigation {
                    self.prefs.mouse_buttons = self.app.mouse_buttons;
                    self.prefs.key_navigation = self.app.key_navigation;
                    self.save_prefs();
                }
                // Commands with feedback in the explorer also work when it was hidden.
                let show_explorer = matches!(message, Message::NewLevel(_) | Message::PickLevelFor(Some(_)) | Message::ExplorerTab(_));
                #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
                let show_explorer = show_explorer || (self.product().of_the_validator() && matches!(
                    message,
                    Message::Collab(crate::app::collab::Event::Check | crate::app::collab::Event::Clash
                        | crate::app::collab::Event::Opened(..) | crate::app::collab::Event::Export(_))
                ));
                if show_explorer && !self.prefs.left {
                    self.prefs.left = true;
                    self.save_prefs();
                }
                // joins made automatically are named in the interface language
                self.app.modeller.join_word = self.l().text("Verbinding", "Connection");
                self.app.modeller.fitting_words = [self.l().text("Bocht", "Bend"), self.l().text("T-stuk", "Tee"), self.l().text("Verloop", "Transition"), self.l().text("Eindkap", "Cap")];
                self.app.modeller.cross_word = self.l().text("Kruisstuk", "Cross");
                self.app.modeller.space_word = self.l().text("Ruimte", "Space");
                self.app.modeller.top_word = self.l().text("b.k.", "top");
                self.app.modeller.pile_words = [
                    self.l().text("Palenstaat", "Pile schedule"),
                    self.l().text("Peil", "Level"),
                    self.l().text("Nr.", "No."),
                    "X (mm)",
                    "Y (mm)",
                    self.l().text("Paal", "Pile"),
                    self.l().text("Sterkteklasse", "Grade"),
                    self.l().text("Afhakhoogte", "Cut-off level"),
                    self.l().text("Paalpunt", "Pile tip"),
                    self.l().text("Lengte (mm)", "Length (mm)"),
                ];
                self.app.modeller.bar_words = [
                    self.l().text("Buigstaat", "Bar schedule"),
                    self.l().text("Element", "Element"),
                    self.l().text("Merk", "Mark"),
                    self.l().text("Staaf", "Bar"),
                    "Ø (mm)",
                    self.l().text("Aantal", "Number"),
                    self.l().text("Vorm", "Shape"),
                    "a (mm)",
                    "b (mm)",
                    self.l().text("Lengte (mm)", "Length (mm)"),
                    self.l().text("Gewicht (kg)", "Weight (kg)"),
                    self.l().text("boven", "top"),
                    self.l().text("onder", "bottom"),
                    self.l().text("beugel", "stirrup"),
                    self.l().text("ondernet", "bottom net"),
                    self.l().text("bovennet", "top net"),
                    self.l().text("recht", "straight"),
                    self.l().text("bijleg", "extra"),
                    self.l().text("haarspeld", "hairpin"),
                    self.l().text("stek", "starter"),
                    self.l().text("liggend", "lying"),
                    self.l().text("staand", "upright"),
                ];
                self.app.modeller.plank_words = [
                    self.l().text("Elementenstaat prefab", "Precast schedule"),
                    self.l().text("Peil", "Level"),
                    self.l().text("Merk", "Mark"),
                    self.l().text("Type", "Type"),
                    self.l().text("Lengte (mm)", "Length (mm)"),
                    self.l().text("Breedte (mm)", "Width (mm)"),
                    self.l().text("Dikte (mm)", "Thickness (mm)"),
                    self.l().text("Aantal", "Number"),
                ];
                self.app.modeller.snap_words = crate::app::modeller::snaps::Snap::ALL.map(|s| s.label(self.l()));
                // a project dropped on the window opens as a project does, in a tab of its own
                // beside a model; another file dropped is added to the model shown
                #[cfg(not(target_arch = "wasm32"))]
                let message = match message {
                    Message::Dropped(path) if crate::app::project_file::Project::peek(&path).is_some() => Message::Open(path),
                    message => message,
                };
                let opened = match &message {
                    Message::Open(path) | Message::Dropped(path) => Some(path.clone()),
                    _ => None,
                };
                if opened.is_some() || matches!(message, Message::NewModel(_) | Message::OpenDialog | Message::Save | Message::SaveDialog | Message::SaveProjectDialog | Message::SaveIfcDialog(_) | Message::BlenderRender) {
                    self.backstage = false;
                }
                if let Some(path) = opened {
                    self.remember(path);
                }
                // a format only the desktop app opens: say where to get it, with a working link,
                // which the status bar has no room for on a phone
                let desktop_only = match &message {
                    Message::Loaded(Err(e)) => crate::loaders::desktop_only_error(e),
                    _ => None,
                };
                // another file beside a model (or one loading) opens in a tab of its own, and
                // loads at the same time
                // and so does one in place of work not saved: that stays in its own tab
                if matches!(message, Message::Open(_) | Message::Picked(Some(_)) | Message::NewModel(_)) && (self.app.busy() || self.app.unsaved()) {
                    self.new_project();
                }
                // what the project's tasks return goes back to it, even when another is shown
                let id = self.project;
                let started = self.dev_opens(id, &message);
                let task = self.app.update(message).map(move |m| Msg::Project(id, m));
                // a model changed and the rule set asks for it: the clash tests run again
                #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
                let task = if self.app.collab.rerun_due() { Task::batch([task, Task::done(Msg::Project(id, Message::Collab(crate::app::collab::Event::Clash)))]) } else { task };
                if started {
                    if let Some(&shown) = self.dev.as_mut().and_then(|d| d.tab.take()).and_then(|t| self.tabs.get(t)) {
                        self.show_project(shown);
                    }
                }
                if let Some(format) = desktop_only {
                    return Task::batch([task, self.update(Msg::Dialog(Some(Dialog::DesktopOnly(format))))]);
                }
                return task;
            }
            Msg::Project(id, message) if id == self.project => return self.update(Msg::App(message)),
            Msg::Project(id, message) => {
                // a project in the background; a closed one is gone
                if let Some((_, app)) = self.parked.iter_mut().find(|(p, _)| *p == id) {
                    return app.update(message).map(move |m| Msg::Project(id, m));
                }
            }
            Msg::SelectProject(i) => {
                if let Some(&id) = self.tabs.get(i) {
                    self.show_project(id);
                }
            }
            Msg::CloseProject(i) => self.close_project(i),
            Msg::Product(product) => {
                // a choice closes the menu of the switch
                self.product_menu = false;
                self.tool_menu = false;
                self.set_product(product);
                // Geotechniek Studio's page is its web version on this computer: it is started
                // from its repository when it does not run yet
                if self.product() == product {
                    return Self::start(product);
                }
            }
            Msg::ServiceRun(service) => {
                if self.product()==Product::Modeller && !self.app.refuse_view_only() && self.app.annotates {
                    let l=self.l();
                    self.app.start_service_run(service,l);
                }
                return Task::none();
            }
            Msg::OpenRuns => {
                let l=self.l();
                self.app.select_open_runs(l);
                return Task::none();
            }
            Msg::DesignStudio(editor) => return self.launch_design_studio(editor),
            Msg::DesignReturn(event) => return self.return_design(event),
            Msg::Beside(tool) => {
                self.product_menu = false;
                self.beside = tool;
                if let Some(tool) = self.beside() {
                    return Self::start(tool);
                }
            }
            // choosing a ribbon tab closes Bestand; in the compact layout choosing the tab shown
            // folds the ribbon away and back
            Msg::RibbonTab(tab) => {
                let same = tab == self.ribbon_tab;
                self.ribbon_folded = self.compact() && !self.backstage && same && !self.ribbon_folded;
                self.ribbon_tab = tab;
                self.backstage = false;
            }
            Msg::Backstage(open) => {
                self.backstage = open;
                // (beside the interface: a file may lie on a slow drive)
                #[cfg(not(target_arch = "wasm32"))]
                if open && !self.prefs.recent.is_empty() {
                    let (files, (tx, rx)) = (self.prefs.recent.clone(), iced::futures::channel::oneshot::channel());
                    std::thread::spawn(move || {
                        let _ = tx.send(files.into_iter().filter_map(|file| bim_library::schema::release_of_file(&file).map(|release| (file, release))).collect());
                    });
                    return Task::perform(async move { rx.await.unwrap_or_default() }, Msg::RecentSchemas);
                }
            }
            Msg::RecentSchemas(found) => {
                let word = self.l().text("IFCX-schema", "IFCX schema");
                self.recent_schemas = found.into_iter().map(|(file, release)| (file, format!("{word} {release}"))).collect();
            }
            Msg::OpenRecent(path) => return self.update(Msg::App(Message::Open(path))),
            Msg::Dialog(dialog) => {
                let opening = dialog.is_some() && self.dialog.is_none();
                if dialog.is_none() && self.dialog == Some(Dialog::Numbering) {
                    self.app.modeller.numbering = None;
                }
                self.dialog = dialog;
                // the card of a cloud reads what its file holds when it opens
                #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
                let read = match dialog {
                    Some(Dialog::Cloud) => self.update(Msg::App(Message::Pointcloud(crate::app::pointcloud::Event::Inspect))),
                    _ => Task::none(),
                };
                #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
                let read: Task<Msg> = Task::none();
                if dialog.is_none() {
                    self.shortcuts = Default::default();
                } else {
                    self.backstage = false;
                }
                if opening {
                    return Task::batch([read, openaec_ui::keyboard::navigate(Navigation::Next)]);
                }
                return read;
            }
            Msg::SettingsPage(page) => {
                self.settings_page = page;
                #[cfg(not(target_arch = "wasm32"))]
                self.read_agents();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Msg::Agents(message) => return self.agents_message(message),
            Msg::Shortcuts(message) => return self.shortcuts_message(message),
            Msg::Theme(theme) => {
                self.prefs.theme = theme.key().into();
                self.save_prefs();
            }
            Msg::Workspace(setting) => {
                self.prefs.workspace = setting.to_string();
                self.save_prefs();
            }
            Msg::TextSize(size) => {
                self.prefs.text_size = match size {
                    TextSize::Compact => "compact",
                    TextSize::Standard => "standard",
                    TextSize::Large => "large",
                }
                .into();
                self.save_prefs();
            }
            Msg::RibbonGroup(key, shown) => {
                self.prefs.ribbon_hidden.retain(|k| k != key);
                if !shown {
                    self.prefs.ribbon_hidden.push(key.to_string());
                }
                self.save_prefs();
            }
            Msg::RibbonReset => {
                self.prefs.ribbon_hidden.clear();
                // (the tabs and groups dragged go back to their places too)
                let page = self.ribbon_page();
                self.prefs.ribbon_order.clear();
                self.show_ribbon_page(page);
                self.save_prefs();
            }
            Msg::RibbonMove(from, to) => {
                let page = self.ribbon_page();
                let key = |g: &(&'static str, Vec<RibbonPart>)| group_key(g).to_string();
                let all: Vec<String> = self.ribbon_groups_ordered(page).iter().map(key).collect();
                let shown: Vec<String> = self.ribbon_groups_shown().iter().map(key).collect();
                self.prefs.ribbon_order.insert(format!("{page:?}"), reordered(&all, &shown, from, to));
                self.save_prefs();
            }
            Msg::RibbonTabMove(from, to) => {
                let page = self.ribbon_page();
                let key = |p: &RibbonPage| format!("{p:?}");
                let product = self.product();
                let name = format!("tabs:{}", product.key());
                let all: Vec<String> = in_order(product.pages().to_vec(), key, self.prefs.ribbon_order.get(&name).map_or(&[], |o| &o[..])).iter().map(key).collect();
                let shown: Vec<String> = self.ribbon_pages().iter().map(key).collect();
                // (the tab of an open sketch comes and goes: it has no place of its own)
                if shown.get(from).is_some_and(|k| all.contains(k)) {
                    self.prefs.ribbon_order.insert(name, reordered(&all, &shown, from, to));
                    self.show_ribbon_page(page);
                    self.save_prefs();
                }
            }
            Msg::Discipline(which, on) => {
                let page = self.ribbon_page();
                let off = &mut self.prefs.disciplines_off;
                match which {
                    Some(d) => {
                        off.retain(|k| k != d.key());
                        if !on {
                            off.push(d.key().to_string());
                        }
                    }
                    None => off.clear(),
                }
                // the last one off leaves no ribbon: then all are on again
                if Discipline::ALL.iter().all(|d| off.iter().any(|k| k == d.key())) {
                    off.clear();
                }
                self.show_ribbon_page(page);
                self.save_prefs();
            }
            Msg::CountryExtension(country, on) => {
                let key = format!("country.{country}");
                self.prefs.extensions_off.retain(|k| *k != key);
                if !on {
                    self.prefs.extensions_off.push(key);
                }
                self.save_prefs();
            }
            Msg::Extension(product, on) => {
                self.prefs.extensions_off.retain(|key| key != product.key());
                // the Viewer is the suite itself: it stays
                if !on && product != Product::Viewer {
                    self.prefs.extensions_off.push(product.key().to_string());
                }
                self.apply_extensions();
                self.save_prefs();
            }
            Msg::Statusbar(setting) => {
                self.prefs.statusbar = setting.to_string();
                self.save_prefs();
            }
            Msg::Language(language) => {
                self.prefs.language = language;
                self.save_prefs();
            }
            Msg::Scale(scale) => {
                // the window keeps its size, and iced reports no resize: the width in layout units
                // grows as the interface shrinks
                let old = self.prefs.scale();
                self.prefs.scale = scale;
                self.width *= (old / self.prefs.scale()) as f32;
                self.save_prefs();
            }
            // the compact layout shows one panel at a time and leaves the preferences as they are
            Msg::ToggleLeft | Msg::ToggleRight if self.compact() => {
                let side = if matches!(message, Msg::ToggleLeft) { Side::Left } else { Side::Right };
                self.compact_panel = (self.compact_panel != Some(side)).then_some(side);
            }
            Msg::ToggleLeft => {
                self.prefs.left = !self.prefs.left;
                self.save_prefs();
            }
            // the pane at the right with nothing picked: what the view itself shows and how
            Msg::ViewLooks => {
                if self.compact() {
                    self.compact_panel = Some(Side::Right);
                } else if !self.prefs.right {
                    self.prefs.right = true;
                    self.save_prefs();
                }
                let dropped = self.update(Msg::App(Message::DropSelection));
                let show = iced::advanced::widget::operate(crate::app::drawings::view_looks::ToLooks::default());
                return Task::batch([dropped, show]);
            }
            Msg::ToggleRight => {
                self.prefs.right = !self.prefs.right;
                self.save_prefs();
            }
            Msg::RibbonFold(group) => self.ribbon_open = group,
            Msg::RibbonRun(msg) => {
                self.ribbon_open = None;
                return self.update(*msg);
            }
            Msg::Resized(width) => self.width = width,
            Msg::Sized(size) => {
                // a window folded to the taskbar can say it is nothing wide or high: the size it
                // had stays, for the ribbon and for what reads the window from outside
                if size.width > 0.0 && size.height > 0.0 {
                    self.width = size.width;
                    self.height = size.height;
                }
                self.sized = true;
            }
            #[cfg(not(target_arch = "wasm32"))]
            Msg::SizedFor(size, call) => {
                let _ = self.update(Msg::Sized(size));
                return self.ui_command(call);
            }
            Msg::SplitterPress(side) => {
                let width = match side {
                    Side::Left => self.prefs.left_width,
                    Side::Right => self.prefs.right_width,
                };
                self.drag = Some((side, None, width));
            }
            Msg::SplitterMove(at) => {
                if let Some((side, start, width)) = &mut self.drag {
                    let from = *start.get_or_insert(at.x);
                    let new = match side {
                        Side::Left => *width + (at.x - from),
                        Side::Right => *width - (at.x - from),
                    }
                    .clamp(PANEL_MIN, PANEL_MAX);
                    match side {
                        Side::Left => self.prefs.left_width = new,
                        Side::Right => self.prefs.right_width = new,
                    }
                }
            }
            Msg::SplitterRelease => {
                if self.drag.take().is_some() {
                    self.save_prefs();
                }
            }
            // document tabs: the 3D view, the open schedules, then the open sheets
            Msg::ShowModel3d => {
                // the Modeller has the 3D view itself: who models stays there, with its tools
                if !matches!(self.product(), Product::Viewer | Product::Modeller) && self.products.contains(&Product::Viewer) {
                    self.set_product(Product::Viewer);
                }
                self.backstage = false;
                self.compact_panel = None;
                return self.app.update(Message::SelectTab(0)).map(Msg::App);
            }
            Msg::SelectTab(i) => return self.update(Msg::App(Message::SelectTab(i))),
            // the 3D view (tab 0) stays open
            Msg::CloseTab(i) => return self.update(Msg::App(Message::CloseTab(i))),
            Msg::Key(press) if self.shortcuts.recording() => return self.update(Msg::Shortcuts(ShortcutsMsg::Key(press))),
            Msg::KeyDown(press) if self.shortcuts.recording() => return self.update(Msg::Shortcuts(ShortcutsMsg::Key(press))),
            Msg::KeyDown(press) => return self.physical_key(press, Instant::now()),
            Msg::KeyWindow => {
                let now = Instant::now();
                self.start_movement(now);
                self.expire_keys(now);
            }
            Msg::Key(press) => {
                use iced::keyboard::{key::Named, Key};
                if press.key == Key::Named(Named::Escape) {
                    if let Some(first) = self.keys.pending() {
                        self.keys.clear();
                        // These commands have already started while their second
                        // letter is still possible. One Escape must cancel them.
                        let trim = first == 't' && self.app.modeller.sketch.is_some();
                        let grab = self.keys.is_alone(first, crate::app::modeller::keys::ModelKey::Grab) && (self.app.modeller.grab.is_some() || self.app.edit_follows_cursor()
                            || self.app.modeller.grid_edit.as_ref().is_some_and(|e| e.moving.is_some()));
                        if !trim && !grab { return Task::none(); }
                    }
                    if self.dialog.is_some() {
                        return self.update(Msg::Dialog(None));
                    }
                    if self.backstage {
                        self.backstage = false;
                        return Task::none();
                    }
                    return self.update(Msg::App(Message::Escape));
                }
                // in the Modeller the functions that are no command of the ribbon and have a named key
                // (F3 the snaps of objects, F8 Ortho, F10 Polar tracking, PageUp and PageDown the
                // levels); the space bar runs the last command again once none is running
                if self.dialog.is_none() && !self.backstage && self.product() == Product::Modeller && !press.modifiers.control() && !press.modifiers.alt() {
                    match &press.key {
                        Key::Named(Named::Space) if self.app.modeller.edit.is_none() && self.app.modeller.sketch.is_none() => {
                            self.keys.clear();
                            return self.update(Msg::App(Message::RepeatCommand));
                        }
                        _ => {}
                    }
                }
                if self.dialog.is_none() && !self.backstage && self.product() == Product::Modeller && matches!(press.key, Key::Named(_)) {
                    let busy = self.app.modeller.edit.is_some() || self.app.modeller.sketch.is_some() || self.app.modeller.grab.is_some() || self.app.moving_imported();
                    // (the level worked on stays while something is being edited)
                    if let Some(id) = self.own_key(&press).filter(|id| !busy || !id.starts_with("key.level")) {
                        return self.run_key(id);
                    }
                }
                // W, A, S and D walk through the model in the 3D view, Q and E go down and up,
                // running with Shift (`app::walk`): outside the Modeller whenever the 3D view
                // shows, and in the Modeller, whose letters are its tools, while the right button
                // looks around
                if self.dialog.is_none() && !self.backstage && !press.modifiers.control() && !press.modifiers.alt() {
                    if let Key::Character(c) = &press.key {
                        let walks = self.app.can_walk() && self.app.key_navigation != KeyNavigation::Off && (self.app.looking() || !matches!(self.product(), Product::Modeller | Product::Docs | Product::Library | Product::Planner | Product::Geotechnics | Product::Calc | Product::Fem | Product::CalcSheet | Product::Energy | Product::PilePlan | Product::Pdf));
                        if let Some(walk) = c.chars().next().filter(|_| walks).and_then(|c| Message::walk(c, true, press.modifiers.shift())) {
                            self.keys.clear();
                            return self.update(Msg::App(walk));
                        }
                    }
                }
                // in edit mode G, X, Y, Z and A are its own keys
                // while elements are grabbed (G), X, Y and Z hold the move and digits type its distance
                let grabbing = self.app.modeller.grab.is_some() || self.app.moving_imported();
                if self.dialog.is_none() && grabbing && !press.modifiers.control() && !press.modifiers.alt() {
                    // the second letter of a pair right after the G that grabbed (GR, the grid tool): what
                    // was grabbed goes back where it was
                    if let Key::Character(c) = &press.key {
                        if let Some(c) = c.chars().next().filter(|c| self.keys.completes(*c)) {
                            if let [step] = self.keys.steps(c, Instant::now())[..] {
                                if self.app.modeller.grab.is_some() {
                                    self.app.drop_grab();
                                }
                                return self.key_step(step);
                            }
                        }
                    }
                    if let Key::Character(c) = &press.key {
                        if let Some(c) = c.chars().next().filter(|c| "xyzXYZ".contains(*c) || crate::app::modeller::typed_move::DIGITS.contains(*c)) {
                            self.keys.clear();
                            return self.update(Msg::App(Message::EditKey(c)));
                        }
                    }
                }
                if self.dialog.is_none() && !press.modifiers.control() && !press.modifiers.alt()
                    && (self.app.profile_moving() || self.app.modeller.grid_edit.as_ref().is_some_and(|e| e.moving.is_some())) {
                    if let Key::Character(c) = &press.key {
                        self.keys.clear();
                        if let Some(c) = c.chars().next() { return self.update(Msg::App(Message::EditKey(c))); }
                    }
                }
                // and in a sketch its tools are two letters (LI, TR ...): the first waits in the sketch
                // for the second, and H alone is the slope of a roof's line
                let sketching = self.app.modeller.sketch.is_some();
                if self.dialog.is_none() && sketching && !press.modifiers.control() && !press.modifiers.alt() {
                    self.keys.clear();
                    if let Key::Character(c) = &press.key {
                        let waiting = self.app.modeller.sketch.as_ref().is_some_and(|s| s.pending.is_some());
                        if let Some(c) = c.chars().next().filter(|c| c.is_ascii_alphabetic() && (waiting || self.app.sketch_pairs().iter().any(|(p, _)| p.starts_with(c.to_ascii_lowercase())) || c.eq_ignore_ascii_case(&'h') || c.eq_ignore_ascii_case(&'g'))) {
                            return self.update(Msg::App(Message::EditKey(c)));
                        }
                    }
                }
                if self.dialog.is_none() && self.app.modeller.edit.is_some() && !press.modifiers.control() && !press.modifiers.alt() {
                    if let Key::Character(c) = &press.key {
                        // and while a point is grabbed, the digits of a typed distance
                        let grabbed = self.app.modeller.edit.as_ref().is_some_and(|e| e.grab.is_some());
                        let mesh = self.app.editing_mesh();
                        if (mesh || self.app.points_picked()) && !grabbed {
                            use crate::app::modeller::keys::ModelKey;
                            if c.eq_ignore_ascii_case("m") {
                                self.keys.clear();
                                self.keys.steps('m', Instant::now());
                                return Task::none();
                            }
                            if c.eq_ignore_ascii_case("v") && self.keys.pending() == Some('m')
                                && self.keys.press('v', Instant::now()).contains(&ModelKey::Move) {
                                return self.update(Msg::App(Message::ModelKey(ModelKey::Move, self.l())));
                            }
                            self.keys.clear();
                        }
                        if let Some(c) = c.chars().next().filter(|c| (mesh && "123".contains(*c)) || "gxyzaGXYZA".contains(*c) || (grabbed && crate::app::modeller::typed_move::DIGITS.contains(*c))) {
                            return self.update(Msg::App(Message::EditKey(c)));
                        }
                    }
                }
                // in the Modeller a plain letter is a key of its own (see `app::modeller::keys`),
                // and PageUp / PageDown step through the levels
                // (not in edit mode, whose own keys came before; its other letters stay the app's)
                if self.dialog.is_none() && !self.backstage && self.product() == Product::Modeller && self.app.modeller.edit.is_none() && !sketching && !grabbing && !press.modifiers.control() && !press.modifiers.alt() {
                    use crate::app::modeller::keys::Step;
                    // while a tool draws, digits type the length of what it draws
                    if let Key::Character(c) = &press.key {
                        if let Some(c) = c.chars().next().filter(|c| !c.is_ascii_alphabetic() && self.app.tool_drawing()) {
                            if !press.modifiers.shift() || "*+()<".contains(c) {
                                return self.update(Msg::App(Message::ToolDigit(c)));
                            }
                        }
                    }
                    // X, Y and Z are the axis something is turned about
                    if let Key::Character(c) = &press.key {
                        if !press.modifiers.shift() && ["x", "y", "z"].contains(&c.to_ascii_lowercase().as_str()) && self.app.turns_in_3d() {
                            return self.update(Msg::App(Message::ToolAxis(c.chars().next().unwrap())));
                        }
                    }
                    // X and Y hold the line being drawn to an axis, as in the grab
                    if let Key::Character(c) = &press.key {
                        if !press.modifiers.shift() && (c.eq_ignore_ascii_case("x") || c.eq_ignore_ascii_case("y")) && self.app.tool_drawing() {
                            return self.update(Msg::App(Message::ToolAxis(c.chars().next().unwrap())));
                        }
                    }
                    // a letter with Shift has functions of its own (Shift+C takes the 3D cursor home,
                    // Shift+H shows everything again); without one it is the letter
                    if press.modifiers.shift() && matches!(press.key, Key::Character(_)) {
                        if let Some(id) = self.own_key(&press) {
                            return self.run_key(id);
                        }
                        if let Some(message) = self.find_key(&press.key, press.modifiers) {
                            return self.update(message);
                        }
                    }
                    let steps: Option<Vec<Step>> = match &press.key {
                        Key::Character(c) => c.chars().next().filter(|c| c.is_ascii_alphabetic()).map(|c| self.keys.steps(c, Instant::now())),
                        _ => None,
                    };
                    if let Some(steps) = steps {
                        let tasks: Vec<Task<Msg>> = steps.into_iter().map(|step| self.key_step(step)).collect();
                        return Task::batch(tasks);
                    }
                }
                // outside the Modeller two letters count when the user made a pair
                if self.dialog.is_none() && !self.backstage && self.product() != Product::Modeller && press.modifiers.is_empty() && self.has_app_pairs() {
                    if let Some(c) = matches!(&press.key, Key::Character(_)).then(|| match &press.key { Key::Character(c) => c.chars().next(), _ => None }).flatten().filter(char::is_ascii_alphabetic) {
                        let tasks: Vec<Task<Msg>> = self.keys.steps(c, Instant::now()).into_iter().map(|step| self.key_step(step)).collect();
                        return Task::batch(tasks);
                    }
                }
                if self.dialog.is_none() {
                    // the functions of the Modeller without a command, with Ctrl or Alt
                    if let Some(id) = Some(self.product()).filter(|p| *p == Product::Modeller && !self.backstage).and_then(|_| self.own_key(&press)).filter(|id| !id.starts_with("key.level")) {
                        return self.run_key(id);
                    }
                    if let Some(message) = self.find_key(&press.key, press.modifiers) {
                        return self.update(message);
                    }
                }
            }
            // Tab while a tool draws: from the distance typed on to the angle
            Msg::Navigate(openaec_ui::keyboard::Navigation::Next) if self.dialog.is_none() && !self.backstage && self.product() == Product::Modeller && self.app.tool_drawing() => {
                self.keys.clear();
                return self.update(Msg::App(Message::ToolTab));
            }
            Msg::Navigate(openaec_ui::keyboard::Navigation::Next)
                if cfg!(windows) && self.dialog.is_none() && !self.backstage && self.product()==Product::Modeller
                    && self.app.annotates && self.app.modeller.sketch.is_none() && self.app.modeller.edit.is_none()
                    && suite_modeller::studio_design::editor_for(&self.app).is_some() => {
                self.keys.clear();
                if let Some(editor) = suite_modeller::studio_design::editor_for(&self.app) {
                    return self.launch_design_studio(editor);
                }
                return Task::none();
            }
            // Tab on a selected modelled element opens its edit mode; else it moves
            // the focus
            Msg::Navigate(openaec_ui::keyboard::Navigation::Next) if self.dialog.is_none() && !self.backstage && self.app.wants_tab() => {
                self.keys.clear();
                return self.update(Msg::App(Message::EditProfile));
            }
            Msg::Navigate(step) => return openaec_ui::keyboard::navigate(step),
            Msg::TitlePress | Msg::ResizeEdge(_) | Msg::Maximize | Msg::Minimize
                if std::env::var_os("O3V_MCP_BACKGROUND").is_some() => return Task::none(),
            Msg::TitlePress => {
                let now = Instant::now();
                let double = self.last_title_press.is_some_and(|t| now.duration_since(t) < Duration::from_millis(400));
                self.last_title_press = Some(now);
                if double {
                    self.last_title_press = None;
                    return self.update(Msg::Maximize);
                }
                #[cfg(windows)]
                if let Some(maximized) = self.native_window.and_then(crate::dpi_drag::drag_caption) {
                    self.maximized = maximized;
                    return Task::none();
                }
                return iced::window::latest().and_then(iced::window::drag);
            }
            Msg::Minimize => return iced::window::latest().and_then(|id| iced::window::minimize(id, true)),
            Msg::Maximize => {
                self.maximized = !self.maximized;
                return iced::window::latest().and_then(iced::window::toggle_maximize);
            }
            Msg::ResizeEdge(direction) => return iced::window::latest().and_then(move |id| iced::window::drag_resize(id, direction)),
            Msg::WindowOpened(id) => {
                self.window_open = true;
                return iced::window::raw_id::<Msg>(id).map(Msg::NativeWindow);
            }
            Msg::NativeWindow(_raw) => {
                // between displays with a different scale the window keeps its size (`dpi_drag`)
                #[cfg(windows)]
                {
                    self.native_window = Some(_raw);
                    crate::dpi_drag::install(_raw);
                }
            }
            // the viewer changes no files, so closing needs no questions
            Msg::CloseWindow => {
                // work not saved is asked about first
                if !self.unsaved_projects().is_empty() {
                    self.dialog = Some(Dialog::Unsaved(None));
                    self.backstage = false;
                    return Task::none();
                }
                #[cfg(not(target_arch = "wasm32"))]
                self.clear_recovery();
                return iced::exit();
            }
            Msg::CloseAnyway(None) => {
                #[cfg(not(target_arch = "wasm32"))]
                self.clear_recovery();
                return iced::exit();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Msg::Autosave => self.autosave(),
            #[cfg(not(target_arch = "wasm32"))]
            Msg::Recover(recover) => return self.recover(recover),
            #[cfg(target_arch = "wasm32")]
            Msg::Autosave | Msg::Recover(_) => {}
            Msg::SaveAndStay => {
                self.dialog = None;
                return self.update(Msg::App(Message::Save));
            }
            Msg::CloseAnyway(Some(i)) => {
                self.dialog = None;
                self.close_project_now(i);
            }
            Msg::Update => {
                if let Some(available) = &self.update {
                    if let Err(e) = upd::open_installer(available) {
                        eprintln!("installer: {e}");
                    } else {
                        return iced::exit();
                    }
                }
            }
            Msg::Feedback(step) => {
                let form = &mut self.feedback;
                match step {
                    FeedbackMsg::Email(e) => form.email = e,
                    FeedbackMsg::Name(n) => form.name = n,
                    FeedbackMsg::Kind(k) => form.kind = k,
                    FeedbackMsg::Message(action) => form.message.perform(action),
                    FeedbackMsg::Mood(m) => form.mood = if form.mood == Some(m) { None } else { Some(m) },
                    // another one: who writes stays filled in
                    FeedbackMsg::Again => *form = Feedback { email: std::mem::take(&mut form.email), name: std::mem::take(&mut form.name), ..Feedback::default() },
                    FeedbackMsg::Done(result) => {
                        form.state = match result {
                            Ok(()) => FeedbackState::Sent,
                            Err(e) => FeedbackState::Failed(e),
                        }
                    }
                    FeedbackMsg::Send if form.ready() => {
                        form.state = FeedbackState::Sending;
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            let payload = form.payload();
                            let (tx, rx) = iced::futures::channel::oneshot::channel();
                            std::thread::spawn(move || {
                                let _ = tx.send(send_feedback(payload));
                            });
                            return Task::perform(async move { rx.await.unwrap_or_else(|_| Err("not sent".to_string())) }, |r| Msg::Feedback(FeedbackMsg::Done(r)));
                        }
                    }
                    FeedbackMsg::Send => {}
                }
            }
            Msg::PlannerReload => {
                // a frame that could not be made is tried again: `update_with_frame` lays it
                if self.planner_failed.take().is_some() {
                    self.planner_shown = None;
                    self.app.status = Status::Ready;
                    return Task::none();
                }
                #[cfg(all(feature = "planner", windows))]
                return iced::window::latest().and_then(|id| iced::window::run(id, |_| crate::planner_frame::reload())).map(Msg::PlannerDone);
            }
            Msg::PageAsked(asked) => {
                // a page of the house asks for another tool: beside it, or in its place
                let asked: serde_json::Value = serde_json::from_str(&asked).unwrap_or_default();
                if asked["o3v"] == "tool" {
                    if let Some(tool) = asked["tool"].as_str().and_then(Product::parse).filter(|p| self.products.contains(p) && Self::url_of(*p).is_some()) {
                        let beside = asked["beside"].as_bool().unwrap_or(false) && tool != self.product();
                        return self.update(if beside { Msg::Beside(Some(tool)) } else { Msg::Product(tool) });
                    }
                }
            }
            Msg::ToolStarted(Ok(true)) => return self.update(Msg::PlannerReload),
            Msg::ToolStarted(Ok(false)) => {}
            Msg::ToolStarted(Err(e)) => self.app.status = Status::Error(e),
            Msg::PlannerPointer(at) => self.planner_pointer = at,
            Msg::ProductMenu(open) => self.product_menu = open,
            Msg::ToolMenu(open) => (self.tool_menu, self.product_menu) = (open, open),
            Msg::PlannerWindow => {}
            Msg::PlannerPress => {
                #[cfg(all(feature = "planner", windows))]
                if self.planner_shown.is_some() {
                    return iced::window::latest().and_then(|id| iced::window::run(id, |_| crate::planner_frame::release_keyboard())).map(Msg::PlannerDone);
                }
            }
            Msg::PlannerBrowser => {
                // the page of the product shown: the Planner's, or Geotechniek Studio's
                if let Err(e) = open_url(&self.frame_url().unwrap_or_else(|| PLANNER_URL.to_string())) {
                    self.app.status = Status::Error(e);
                }
            }
            // a frame that could not be made: the page under it says the web view is missing, the
            // status bar says what the system gave
            Msg::PlannerFrame(Err(e)) => {
                self.app.status = Status::Error(format!("{}: {e}", self.l().text("Webframe", "Web frame")));
                self.planner_failed = Some(e);
            }
            Msg::PlannerDone(Err(e)) => self.app.status = Status::Error(e),
            Msg::PlannerFrame(Ok(())) | Msg::PlannerDone(Ok(())) => {}
            Msg::DownloadDesktop => {
                if let Err(e) = open_url(crate::loaders::DESKTOP_DOWNLOAD) {
                    self.app.status = Status::Error(e);
                }
                return self.update(Msg::Dialog(None));
            }
        }
        Task::none()
    }

    /// Starts the web version of a tool that runs from its repository on this computer, when it
    /// does not run yet; the frame loads its page once it answers.
    fn start(product: Product) -> Task<Msg> {
        #[cfg(all(not(target_arch = "wasm32"), not(test)))]
        if let Some(tool) = super::products::web_tool(product) {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(super::products::start_tool(tool));
            });
            return Task::perform(async move { rx.await.unwrap_or(Ok(false)) }, Msg::ToolStarted);
        }
        let _ = product;
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        // the command-line file, once: a subscription that yields Open and ends with it
        // a dev build's other files of the start, one after the other once the first loads
        let next = self.dev.as_ref().and_then(|d| d.to_open.first());
        let open = match (&self.app.pending_open, next) {
            (Some(path), _) => Subscription::run_with(path.clone(), |p: &PathBuf| iced::futures::stream::once(std::future::ready(Message::Open(p.clone())))),
            (None, Some(path)) => Subscription::run_with((path.clone(), "dev"), |(p, _): &(PathBuf, &str)| iced::futures::stream::once(std::future::ready(Message::Open(p.clone())))),
            (None, None) => Subscription::none(),
        };
        let drag = if self.drag.is_some() {
            iced::event::listen_with(|event, _, _| splitter_pulled(&event))
        } else {
            Subscription::none()
        };
        let resized = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Window(iced::window::Event::Opened { size, .. } | iced::window::Event::Resized(size)) => Some(Msg::Sized(size)),
            _ => None,
        });
        let opened = iced::event::listen_with(|event, _, id| match event {
            iced::Event::Window(iced::window::Event::Opened { .. }) => Some(Msg::WindowOpened(id)),
            _ => None,
        });
        // the Planner's web frame is a window of the system: the shell follows the pointer over
        // its own drawing to make room for a tip, and takes the keyboard back on a press
        #[cfg(all(feature = "planner", windows))]
        let asked = Subscription::run(crate::planner_frame::asked).map(Msg::PageAsked);
        #[cfg(not(all(feature = "planner", windows)))]
        let asked = Subscription::none();
        let planner = if self.frame_url().is_some() && self.planner_failed.is_none() {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => Some(Msg::PlannerPointer(Some(position))),
                iced::Event::Mouse(iced::mouse::Event::CursorLeft) => Some(Msg::PlannerPointer(None)),
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Msg::PlannerPress),
                // the window moved, changed size or went to another display: the frame follows
                iced::Event::Window(iced::window::Event::Moved(_) | iced::window::Event::Resized(_) | iced::window::Event::Rescaled(_) | iced::window::Event::Focused) => Some(Msg::PlannerWindow),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([
            asked,
            self.app.subscription().map(Msg::App),
            planner,
            resized,
            opened,
            open.map(Msg::App),
            drag,
            openaec_ui::keyboard::presses().map(Msg::KeyDown),
            // while a letter waits for its pair, the time is looked at every frame
            if self.keys.pending().is_some() || !self.movement_keys.is_empty() { iced::window::frames().map(|_| Msg::KeyWindow) } else { Subscription::none() },
            openaec_ui::keyboard::navigation().map(Msg::Navigate),
            iced::window::close_requests().map(|_| Msg::CloseWindow),
            // a copy of the work not saved, every minute
            autosave_ticks(),
        ])
    }

    fn movement_available(&self) -> bool {
        self.product() == Product::Modeller && self.app.can_walk() && self.app.key_navigation != KeyNavigation::Off
            && self.dialog.is_none() && !self.backstage && !self.shortcuts.recording()
    }

    fn flush_taps(&mut self) -> Task<Msg> {
        let keys = std::mem::take(&mut self.movement_keys);
        if !self.movement_available() { return Task::none(); }
        Task::batch(keys.into_iter().map(|(_, press, _)| self.update(Msg::Key(press))).collect::<Vec<_>>())
    }

    fn physical_key(&mut self, press: KeyPress, now: Instant) -> Task<Msg> {
        use iced::keyboard::{Key, key::Named};
        if let Key::Character(c) = &press.key {
            if let Some(key) = c.chars().next().map(|c| c.to_ascii_lowercase()).filter(|c| "wasd".contains(*c)) {
                if self.movement_available() && !press.modifiers.control() && !press.modifiers.alt() && !press.modifiers.logo() {
                    // (with Shift it is no letter of a shortcut: run at once, unless a function has that key)
                    let runs = press.modifiers.shift() && self.own_key(&press).is_none() && self.find_key(&press.key, press.modifiers).is_none();
                    if self.app.is_walking() || self.app.looking() || runs {
                        self.movement_keys.clear();
                        self.keys.clear();
                        return self.update(Msg::App(Message::WalkKey { key, down: true, fast: press.modifiers.shift() }));
                    }
                    if !self.movement_keys.iter().any(|(k, _, _)| *k == key) {
                        self.movement_keys.push((key, press, now));
                    }
                    return Task::none();
                }
            }
        }
        if press.key == Key::Named(Named::Escape) { self.movement_keys.clear(); }
        let taps = self.flush_taps();
        Task::batch([taps, self.update(Msg::Key(press))])
    }

    pub(super) fn start_movement(&mut self, now: Instant) {
        if self.movement_keys.is_empty() { return; }
        if !self.movement_available() {
            self.movement_keys.clear();
            return;
        }
        if now.duration_since(self.movement_keys[0].2) < Duration::from_millis(145) { return; }
        self.keys.clear();
        for (key, press, _) in std::mem::take(&mut self.movement_keys) {
            let _ = self.update(Msg::App(Message::WalkKey { key, down: true, fast: press.modifiers.shift() || self.app.modifiers.shift() }));
        }
    }

    pub fn title(&self) -> String {
        let title = match &self.app.model {
            Some(m) => format!("{} · {} {SHOWN_VERSION}", Self::shown_model_name(&m.file_name(), self.l()), self.edition.name()),
            None => format!("{} {SHOWN_VERSION}", self.edition.name()),
        };
        match self.dev.as_ref().and_then(|d| d.label.as_deref()) {
            Some(label) => format!("{title} · {label}"),
            None => title,
        }
    }

    pub(super) fn status_text(&self) -> String {
        let l = self.l();
        match &self.app.status {
            Status::Ready => l.text("Gereed", "Ready").into(),
            Status::Loading { file, since, .. } => format!("{} {file}… {:.0} s", l.text("Laden", "Loading"), since.elapsed().as_secs_f32()),
            Status::Saving { file, since } => format!("{} {file}… {:.0} s", l.text("Opslaan", "Saving"), since.elapsed().as_secs_f32()),
            Status::Loaded(s) => match self.app.model.as_ref().map(|m| m.file_name()).filter(|name| s.starts_with(name.as_str())) {
                Some(name) => s.replacen(&name, Self::shown_model_name(&name, l), 1),
                None => s.clone(),
            },
            // a variant's own file is looked at: said in the chosen language
            Status::Error(e) if *e == bim_core::options::OptionsRefusal::ViewOnly.reason() => format!("{}: {}", l.text("Fout", "Error"), suite_modeller::options::refusal_text(bim_core::options::OptionsRefusal::ViewOnly, l)),
            Status::Error(e) => match crate::loaders::desktop_only_error(e) {
                // a format only the desktop app opens: the short message in the chosen language
                // (the download link is in the dialog that opens with it)
                Some(format) => format!(
                    "{}: {}",
                    l.text("Fout", "Error"),
                    l.text("{format} vereist de desktop-app", "{format} needs the desktop app").replace("{format}", format)
                ),
                None => format!("{}: {e}", l.text("Fout", "Error")),
            },
        }
    }
}

/// The program that opens an address in the system's browser.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn url_opener() -> &'static str {
    match std::env::consts::OS {
        "windows" => "explorer",
        "macos" => "open",
        _ => "xdg-open",
    }
}

fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::open_url(url);
    #[cfg(not(target_arch = "wasm32"))]
    std::process::Command::new(url_opener()).arg(url).spawn().map(|_| ()).map_err(|e| format!("Open {url}: {e}"))
}

/// How often a copy of the work not saved is written.
const AUTOSAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// A tick every [`AUTOSAVE_EVERY`]: a thread sleeps it out and says so, so nothing waits on it.
#[cfg(not(target_arch = "wasm32"))]
fn autosave_ticks() -> Subscription<Msg> {
    fn ticks() -> impl iced::futures::Stream<Item = Msg> {
        iced::futures::stream::unfold((), |_| async {
            let (done, slept) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                std::thread::sleep(AUTOSAVE_EVERY);
                let _ = done.send(());
            });
            let _ = slept.await;
            Some((Msg::Autosave, ()))
        })
    }
    Subscription::run(ticks)
}

#[cfg(target_arch = "wasm32")]
fn autosave_ticks() -> Subscription<Msg> {
    Subscription::none()
}
