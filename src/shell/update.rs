use crate::app::ext::*;
use super::*;

mod page;
mod frame;
mod keys;
mod window;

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
        // Camera motion, and a window that is moved, leave the command set intact. Invalidate on any
        // other input and whenever navigation changes the projection.
        use crate::viewport::Navigate;
        let moving = matches!(&message, Msg::App(m) | Msg::Project(_, m) if matches!(m,
            Message::Tick | Message::NavigateSheet { .. } | Message::Navigate(Navigate::Orbit { .. } | Navigate::Pan { .. } | Navigate::Zoom { .. } | Navigate::Look { .. })
        )) || matches!(message, Msg::Window(_, iced::window::Event::Moved(_)));
        self.tell_keys();
        // what is typed for an element or a view is used before a key or the shell does something
        // else (the messages of the app see to it themselves; Escape drops it)
        let waits = match (self.app.modeller.typing_waits, self.app.view_typing_waits) {
            (true, _) => Some(Message::ElementFieldDone),
            (_, true) => Some(Message::ViewFieldDone),
            _ => None,
        };
        if let Some(done) = waits.filter(|_| self.app.annotates && leaves_field(&message)) {
            let used = self.update(Msg::App(done));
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
            self.app.collab.beside_seen = self.product() == Product::Validator && self.prefs.right && !self.compact();
            self.app.collab.below_seen = self.product() == Product::Validator && !self.compact();
            self.tell_windows();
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
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if matches!(message, Msg::App(Message::Collab(crate::app::collab::Event::Beside(Some(_))))) && !self.prefs.right {
            // it shows in the right pane, which was hidden
            self.prefs.right = true;
            self.save_prefs();
        }
        // a part dragged to the right half shows in the right pane too
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        let beside = self.app.collab.beside;
        let task = self.handle(message);
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if self.product() == Product::Validator && self.app.collab.beside.is_some() && self.app.collab.beside != beside && !self.prefs.right {
            self.prefs.right = true;
            self.save_prefs();
        }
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
            // so is the search of texts
            None if self.app.find_text.is_some() => self.dialog = Some(Dialog::FindText),
            Some(Dialog::FindText) if self.app.find_text.is_none() => self.dialog = None,
            _ => {}
        }
        let docs = self.docs_follow_product();
        let ifcx = self.ifcx_follow_product();
        self.follow_sketch_tab();
        self.keep_dev_session();
        let apart = self.apart_follow();
        Task::batch([task, docs, ifcx, apart])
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
            Msg::App(message) => return self.on_app(message),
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
            Msg::Product(product) => return self.on_product(product),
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
            Msg::Backstage(open) => return self.on_backstage(open),
            Msg::RecentSchemas(found) => {
                let word = self.l().text("IFCX-schema", "IFCX schema");
                self.recent_schemas = found.into_iter().map(|(file, release)| (file, format!("{word} {release}"))).collect();
            }
            Msg::OpenRecent(path) => return self.update(Msg::App(Message::Open(path))),
            Msg::Dialog(dialog) => return self.on_dialog(dialog),
            Msg::SettingsPage(page) => {
                self.settings_page = page;
                #[cfg(not(target_arch = "wasm32"))]
                self.read_agents();
                #[cfg(not(target_arch = "wasm32"))]
                self.read_plugins();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Msg::Agents(message) => return self.agents_message(message),
            #[cfg(not(target_arch = "wasm32"))]
            Msg::Plugins(message) => return self.plugins_message(message),
            Msg::Shortcuts(message) => return self.shortcuts_message(message),
            #[cfg(target_arch = "wasm32")]
            Msg::HostLook((language, theme)) => self.set_look(theme, language),
            #[cfg(target_arch = "wasm32")]
            Msg::HostKept(text) => {
                let task = self.take_kept(text.as_deref(), crate::web::named_product().is_some());
                // what the environment asks for goes before what was kept
                let (language, theme) = crate::host::preferences(None);
                self.set_look(theme, language);
                return task;
            }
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
            Msg::RibbonTabMove(from, to) => return self.on_ribbon_tab_move(from, to),
            Msg::Discipline(which, on) => return self.on_discipline(which, on),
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
            Msg::ViewLooks => return self.on_view_looks(),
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
                    Side::Right => self.right_width(),
                };
                self.drag = Some((side, None, width));
            }
            Msg::SplitterMove(at) => return self.on_splitter_move(at),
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
            Msg::Key(press) => return self.on_key(press),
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
            Msg::TitlePress => return self.on_title_press(),
            Msg::Minimize => return iced::window::oldest().and_then(|id| iced::window::minimize(id, true)),
            Msg::Maximize => {
                self.maximized = !self.maximized;
                return iced::window::oldest().and_then(iced::window::toggle_maximize);
            }
            Msg::ResizeEdge(direction) => return iced::window::oldest().and_then(move |id| iced::window::drag_resize(id, direction)),
            Msg::Window(id, said) => return self.window_said(id, said),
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
            Msg::CloseWindow => return self.on_close_window(),
            Msg::CloseAnyway(None) => {
                self.keep_windows();
                #[cfg(not(target_arch = "wasm32"))]
                self.clear_recovery();
                return iced::exit();
            }
            #[cfg(not(target_arch = "wasm32"))]
            Msg::Autosave => {
                self.warn_of_little_memory(suite_domain::memory::available_bytes());
                self.autosave();
            }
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
            Msg::Feedback(step) => return self.on_feedback(step),
            Msg::PlannerReload => return self.on_planner_reload(),
            Msg::PageAsked(asked) => return self.on_page_asked(asked),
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
                    return iced::window::oldest().and_then(|id| iced::window::run(id, |_| crate::planner_frame::release_keyboard())).map(Msg::PlannerDone);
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
        // (which window it is decides what it means: see `apart`)
        let windows = iced::event::listen_with(super::apart::said);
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
        #[cfg(target_arch = "wasm32")]
        let look = Subscription::run(crate::host::looks).map(Msg::HostLook);
        #[cfg(not(target_arch = "wasm32"))]
        let look = Subscription::none();
        // (a page that brings its own interface has no use for the preferences of this one)
        #[cfg(target_arch = "wasm32")]
        let kept = if self.embedded { Subscription::none() } else { Subscription::run(crate::host::kept).map(Msg::HostKept) };
        #[cfg(not(target_arch = "wasm32"))]
        let kept = Subscription::none();
        Subscription::batch([
            asked,
            look,
            kept,
            self.app.subscription().map(Msg::App),
            planner,
            windows,
            open.map(Msg::App),
            drag,
            openaec_ui::keyboard::presses().map(Msg::KeyDown),
            // while a letter waits for its pair, the time is looked at every frame
            if self.keys.pending().is_some() || !self.movement_keys.is_empty() { iced::window::frames().map(|_| Msg::KeyWindow) } else { Subscription::none() },
            openaec_ui::keyboard::navigation().map(Msg::Navigate),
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
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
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
