use crate::app::ext::*;
use super::*;

impl Studio {
    /// The product shown: the one chosen last, when this build offers it.
    pub fn product(&self) -> Product {
        if self.products.contains(&self.prefs.product) {
            self.prefs.product
        } else {
            self.products.first().copied().unwrap_or_default()
        }
    }

    /// Shows `product` (when this build offers it): its ribbon from its first tab, its panels and
    /// its start screen, over the same projects. A modelling tool that was on goes off outside the
    /// Modeller, in every project.
    pub fn set_product(&mut self, product: Product) {
        if !self.products.contains(&product) {
            return;
        }
        if product != self.product() {
            self.keys.clear();
            self.ribbon_tab = 0;
        }
        // GIS works from its tab of the right pane
        if product == Product::Gis && self.app.side_tab != crate::app::SideTab::Geo {
            self.app.side_tab = crate::app::SideTab::Gis;
        }
        if product != Product::Modeller {
            let left = self.product() == Product::Modeller;
            for app in std::iter::once(&mut self.app).chain(self.parked.iter_mut().map(|(_, a)| a)) {
                app.modeller.rebar_edit = None;
                if app.modeller.tool.is_some() {
                    let _ = app.update(Message::ModelTool(None));
                }
                // and whatever else waits for a click there: a move, a grid line, a trim
                if left {
                    for (k, _) in app.commands_on().into_iter().enumerate().filter(|(_, on)| *on) {
                        app.let_command_go(k);
                    }
                    app.leave_points();
                }
            }
        }
        // the Viewer only looks at a view: its bar has no tools to dimension, write or cut
        for app in std::iter::once(&mut self.app).chain(self.parked.iter_mut().map(|(_, a)| a)) {
            app.set_viewer_mode(product.only_looks());
            if product == Product::Modeller && app.modeller.sketch.is_none() {
                app.modeller.sketch = app.modeller.parked_sketch.take();
            }
        }
        // the Modeller's explorer opens on its project browser; elsewhere that tab is not there
        let (browser, model) = (crate::app::ExplorerTab::Project, crate::app::ExplorerTab::Model);
        if product == Product::Modeller && self.product() != product && self.app.explorer_tab == model {
            self.app.explorer_tab = browser;
        } else if product != Product::Modeller && self.app.explorer_tab == browser {
            self.app.explorer_tab = model;
        }
        if product != Product::Modeller { self.app.modeller.grid_name = None; }
        if product != Product::Modeller && self.app.measure.tool == Some(crate::measure::Tool::Dimension) {
            self.app.measure.toggle(crate::measure::Tool::Dimension);
        }
        // the Validator, Take-off and the Collaborator share one panel state: each opens on a tab
        // of its own, and the Validator on one of its own
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        {
            use crate::app::kinds::validator::state::Tab;
            // (the Validator on the part it was left on)
            let left = self.app.collab.layout_kept.tab;
            let tab = &mut self.app.collab.tab;
            match product {
                Product::Validator if matches!(*tab, Tab::Issues | Tab::Packages | Tab::Takeoff) => *tab = left,
                Product::Takeoff => *tab = Tab::Takeoff,
                Product::Collaborator if !matches!(*tab, Tab::Issues | Tab::Packages) => *tab = Tab::Issues,
                _ => {}
            }
        }
        self.prefs.product = product;
        self.app.modeller.in_modeller = product == Product::Modeller;
        self.backstage = false;
        self.ribbon_folded = false;
        self.save_prefs();
    }

    /// Docs is a product: its page is open while it is the product shown, and closed in the
    /// others. Opening it reads the project folder again.
    pub(super) fn docs_follow_product(&mut self) -> Task<Msg> {
        let docs = self.product() == Product::Docs;
        self.app.docs.in_product = docs;
        match (docs, self.app.docs.open) {
            (true, false) => self.app.update(Message::Docs(crate::app::DocsMessage::Open)).map(Msg::App),
            (false, true) => {
                let _ = self.app.update(Message::Docs(crate::app::DocsMessage::Close));
                Task::none()
            }
            _ => Task::none(),
        }
    }

    /// IFCX is a product: while it is the one shown, the project's IFCX fills the workspace in
    /// place of the views; another product gives them back. It opens once a model is there.
    pub(super) fn ifcx_follow_product(&mut self) -> Task<Msg> {
        let on = self.product() == Product::Ifcx;
        if on && !self.app.ifc.full && self.app.model.is_some() {
            // the first time it opens on the graph
            if !self.app.ifc.open {
                self.app.ifc.view = crate::app::IfcView::Graph;
            }
            self.app.ifc.full = true;
            return self.app.update(Message::OpenIfc).map(Msg::App);
        }
        if !on && self.app.ifc.full {
            self.app.ifc.full = false;
            self.app.ifc.shown = false;
        }
        Task::none()
    }

    /// The tabs of the ribbon: the product's, those of the plug-ins that are on, and while a
    /// sketch is open in the Modeller the Sketch tab after them.
    pub(super) fn ribbon_pages(&self) -> Vec<RibbonPage> {
        let product = self.product();
        let kept = self.prefs.ribbon_order.get(&format!("tabs:{}", product.key())).map_or(&[][..], |o| &o[..]);
        let mut pages = in_order(product.pages().to_vec(), |p| format!("{p:?}"), kept);
        if product == Product::Modeller {
            pages.retain(|p| *p != RibbonPage::Mep || self.discipline_on(Discipline::Mep));
        }
        #[cfg(not(target_arch = "wasm32"))]
        pages.extend(self.plugin_pages());
        if product == Product::Modeller {
            // (a free body is drawn on its own tab, which has the tools and Finish)
            if self.app.modeller.sketch.as_ref().is_some_and(|s| !s.body) {
                pages.push(RibbonPage::Sketch);
            }
        }
        pages
    }

    /// Whether the Modeller's ribbon shows what this field of work uses.
    pub(super) fn discipline_on(&self, discipline: Discipline) -> bool {
        !self.prefs.disciplines_off.iter().any(|k| k == discipline.key())
    }

    /// Selects ribbon tab `page` where it stands now, or the first when it is gone.
    pub(super) fn show_ribbon_page(&mut self, page: RibbonPage) {
        self.ribbon_tab = self.ribbon_pages().iter().position(|p| *p == page).unwrap_or(0);
    }

    /// The groups of a ribbon tab in the order they were dragged into.
    pub(super) fn ribbon_groups_ordered(&self, page: RibbonPage) -> Vec<(&'static str, Vec<RibbonPart>)> {
        let kept = self.prefs.ribbon_order.get(&format!("{page:?}")).map_or(&[][..], |o| &o[..]);
        in_order(self.ribbon_groups_of(page), |g| group_key(g).to_string(), kept)
    }

    /// The groups the ribbon shows: without those switched off, and on the Model tab those of the
    /// fields of work that are on.
    pub(super) fn ribbon_groups_shown(&self) -> Vec<(&'static str, Vec<RibbonPart>)> {
        let page = self.ribbon_page();
        self.ribbon_groups_ordered(page)
            .into_iter()
            .filter(|g| !self.prefs.ribbon_hidden.iter().any(|k| k == group_key(g)))
            .filter(|g| {
                let used = Discipline::of_group(group_key(g));
                page != RibbonPage::Model || used.is_empty() || used.iter().any(|d| self.discipline_on(*d))
            })
            .collect()
    }

    /// The ribbon tab shown.
    pub(super) fn ribbon_page(&self) -> RibbonPage {
        let pages = self.ribbon_pages();
        pages[self.ribbon_tab.min(pages.len() - 1)]
    }

    /// The Sketch tab is selected when a sketch opens, and the tab that was shown comes back when
    /// it closes (unless another tab was chosen meanwhile).
    pub(super) fn follow_sketch_tab(&mut self) {
        let pages = self.ribbon_pages();
        let sketching = pages.last() == Some(&RibbonPage::Sketch);
        match (sketching, self.ribbon_before_sketch) {
            (true, None) => {
                self.ribbon_before_sketch = Some(self.ribbon_tab);
                self.ribbon_tab = pages.len() - 1;
            }
            (false, Some(before)) => {
                self.ribbon_before_sketch = None;
                if self.ribbon_tab >= pages.len() {
                    self.ribbon_tab = before.min(pages.len() - 1);
                }
            }
            _ => {}
        }
    }

    /// A build of `edition`: the Studio, or one product alone.
    pub fn with_edition(mut self, edition: Edition) -> Self {
        self.edition = edition;
        self.apply_extensions();
        self
    }

    /// The integrated tools of this build: the extensions the manager lists.
    pub fn extensions(&self) -> Vec<Product> {
        self.edition.products()
    }

    /// Whether an extension is switched on. A build of one product has it on.
    pub fn extension_on(&self, product: Product) -> bool {
        matches!(self.edition, Edition::Only(_)) || product == Product::Viewer || !self.prefs.extensions_off.iter().any(|key| key == product.key())
    }

    /// Whether the extension of a country ("nl") is switched on.
    pub fn country_on(&self, country: &str) -> bool {
        !self.prefs.extensions_off.iter().any(|key| key.strip_prefix("country.") == Some(country))
    }

    /// Puts the extensions that are switched on on the switch; a product shown that is switched
    /// off makes way for the first that is on.
    pub(super) fn apply_extensions(&mut self) {
        let shown = self.product();
        self.beside_products.take();
        self.products = self.extensions().into_iter().filter(|p| self.extension_on(*p)).collect();
        if !self.products.contains(&shown) {
            if let Some(first) = self.products.first().copied() {
                self.set_product(first);
            }
        }
    }

    /// Reads the preferences and own shortcuts in `dir`, and keeps them there.
    pub fn with_settings_in(mut self, dir: PathBuf) -> Self {
        let prefs = dir.join("preferences.json");
        self.use_prefs(Prefs::load(&prefs));
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.plugins = super::plugins::Plugins::read(&dir, self.l());
        }
        self.prefs_path = Some(prefs);
        #[cfg(not(target_arch = "wasm32"))]
        self.read_agents();
        let keymap = dir.join("shortcuts.json");
        self.keymap = Keymap::load(&keymap);
        self.keymap_path = Some(keymap);
        self.keys_changed();
        // the work a crashed run left, offered
        #[cfg(not(target_arch = "wasm32"))]
        self.offer_recovery();
        self
    }

    /// Works by `prefs` from now on.
    fn use_prefs(&mut self, prefs: Prefs) {
        self.prefs = prefs;
        self.apply_extensions();
        self.app.zero_cube_new = self.prefs.zero_cube;
        (self.app.grid_heads_hidden, self.app.grid_dims, self.app.levels_3d, self.app.ambient) = (self.prefs.grid_heads_hidden, self.prefs.grid_dims, self.prefs.levels_3d, self.prefs.ambient);
        self.app.front_cut = self.prefs.front_cut;
        self.app.sun = self.prefs.sun;
        self.app.thin_lines = self.prefs.thin_lines;
        self.app.gizmo_parts = self.prefs.gizmo;
        self.app.modeller.snaps = self.prefs.snaps;
        self.app.modeller.angles = self.prefs.angles;
        self.app.mouse_buttons = self.prefs.mouse_buttons;
        self.app.key_navigation = self.prefs.key_navigation;
        // groups switched off under the id of a command that has moved to another tab
        for key in &mut self.prefs.ribbon_hidden {
            *key = crate::product::current_command_id(key).to_string();
        }
        self.prefs.ribbon_hidden.dedup();
    }

    /// The environment around the web app answered what it keeps of the preferences (`None`:
    /// nothing yet). From now on it is handed each change. `named`: the product shown was asked
    /// for in the page address, and stays.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn take_kept(&mut self, text: Option<&str>, named: bool) -> Task<Msg> {
        let mut task = Task::none();
        if let Some(text) = text {
            let (shown, scale) = (self.product(), self.prefs.scale());
            // (one the user went to meanwhile stays too)
            let named = named || shown != Prefs::default().product;
            self.use_prefs(Prefs::read(text.as_bytes()));
            // the window keeps its size, and iced reports no resize
            let grown = (scale / self.prefs.scale()) as f32;
            (self.width, self.height) = (self.width * grown, self.height * grown);
            let wanted = if named && self.products.contains(&shown) { shown } else { self.product() };
            // from the product that was shown to that one, as the switch does it
            self.prefs.product = shown;
            if wanted != shown {
                task = self.update(Msg::Product(wanted));
            }
        }
        self.host_keeps = true;
        task
    }

    /// The preferences as the environment gets them, once it said that it keeps them.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub(super) fn to_keep(&self) -> Option<String> {
        self.host_keeps.then(|| serde_json::to_string(&self.prefs).ok()).flatten()
    }

    /// Theme and language from the command line, kept until the user changes them; the
    /// preferences file is not written for them.
    pub fn set_look(&mut self, theme: Option<ThemeId>, language: Option<Language>) {
        if let Some(theme) = theme {
            self.prefs.theme = theme.key().into();
        }
        if let Some(language) = language {
            self.prefs.language = language;
        }
    }

    /// Shows a page over the workspace, for `--screenshot`.
    pub fn show(&mut self, page: Page) {
        self.backstage = page == Page::File;
        self.dialog = match page {
            Page::Settings | Page::Shortcuts | Page::Ribbon | Page::Extensions => Some(Dialog::Settings),
            Page::Feedback => Some(Dialog::Feedback),
            Page::Cloud => Some(Dialog::Cloud),
            _ => None,
        };
        // the card of a cloud shows what its file holds: read here, as no message runs
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        if page == Page::Cloud {
            self.app.cloud.details = self.app.cloud().map(|cloud| (cloud.file.clone(), crate::app::pointcloud::details(&cloud.file)));
        }
        self.settings_page = match page {
            Page::Shortcuts => SettingsPage::Shortcuts,
            Page::Ribbon => SettingsPage::Ribbon,
            Page::Extensions => SettingsPage::Extensions,
            _ => SettingsPage::General,
        };
    }

    /// Where the Planner's web frame lies in the window, in the window's own units (layout units
    /// times the interface size): the whole workspace, from under the ribbon to the status bar.
    /// `None` when it is hidden: another product, File, or a dialog, which the app draws itself
    /// and which a frame over the window would cover; and when the web view could not be made.
    ///
    /// The frame is a window of the system, over all the app draws. So it stays clear of the
    /// window's left and right edge, where a press resizes the window (the bottom edge is the
    /// status bar's), and it makes room for a tip that hangs into the workspace while the pointer
    /// is where such a tip opens: on the ribbon, whose buttons reach almost to its lower edge (or
    /// on the tabs when the ribbon is folded), and on the status bar, whose tips open above it.
    /// The tips of the title bar end above the workspace.
    pub fn planner_area(&self) -> Option<[f32; 4]> {
        let scale = self.prefs.scale() as f32;
        self.planner_insets().map(|[left, top, right, bottom]| [left, top, (self.width * scale - left - right).max(1.0), (self.height * scale - top - bottom).max(1.0)])
    }

    /// The page the product shown has in the web frame: the Planner its web version, the platform
    /// its page when one is named (see [`platform_url`]). `None` for a product the app draws itself.
    pub fn frame_url(&self) -> Option<String> {
        Self::url_of(self.product())
    }

    /// The page `product` has in a web frame, when it is a web tool with a page to show.
    pub fn url_of(product: Product) -> Option<String> {
        match product {
            Product::Planner => Some(PLANNER_URL.to_string()),
            Product::Calc => Some(calc_url()),
            Product::Platform => platform_url(),
            other => web_tool(other).and_then(tool_url),
        }
    }

    /// The tool shown beside the product, in the right half of the workspace, and its page.
    pub fn beside(&self) -> Option<Product> {
        self.beside.filter(|&p| p != self.product() && self.products.contains(&p))
    }

    pub fn beside_url(&self) -> Option<String> {
        self.beside().and_then(Self::url_of)
    }

    /// The tools that can stand beside the product: the web tools of this build that have a page.
    pub fn beside_choices(&self) -> Vec<Beside> {
        // URL discovery probes installation folders. Keep it off the redraw path.
        let available = self.beside_products.get_or_init(|| {
            self.products.iter().copied().filter(|&p| Self::url_of(p).is_some()).collect()
        });
        std::iter::once(Beside(None)).chain(available.iter().copied().filter(|&p| p != self.product()).map(|p| Beside(Some(p)))).collect()
    }

    /// Where the frame of the tool beside the product lies: the right half of the workspace.
    pub fn beside_area(&self) -> Option<[f32; 4]> {
        let scale = self.prefs.scale() as f32;
        self.beside_insets().map(|[left, top, right, bottom]| [left, top, (self.width * scale - left - right).max(1.0), (self.height * scale - top - bottom).max(1.0)])
    }

    pub fn beside_insets(&self) -> Option<[f32; 4]> {
        self.beside_url()?;
        let [_, top, right, bottom] = self.frame_base()?;
        Some([self.width * self.prefs.scale() as f32 / 2.0, top, right, bottom])
    }

    /// Whether the page in the web frame is the whole interface of the product shown: the
    /// platform's, which has its own tools, so the app shows no ribbon over it.
    pub fn page_is_interface(&self) -> bool {
        // the Planner and Geotechniek Studio bring their own ribbon too: the app keeps its tabs
        // only, so the page has the room and stays where it is. A frame that could not be made
        // gets the ribbon back, for Refresh.
        self.frame_url().is_some() && self.planner_failed.is_none() && matches!(self.product(), Product::Platform | Product::Planner | Product::Geotechnics | Product::Calc | Product::Fem | Product::CalcSheet | Product::Energy | Product::PilePlan | Product::Pdf)
    }

    /// How far the Planner's web frame stays from the window's left, top, right and bottom, in
    /// the window's own units: what [`Studio::planner_area`] is laid by. The frame is laid from
    /// these and the window's size as the system gives it at that moment, which the size the
    /// window last told the shell may not be (a window just opened, or moved to another display).
    pub fn planner_insets(&self) -> Option<[f32; 4]> {
        self.frame_url()?;
        let [left, top, right, bottom] = self.frame_base()?;
        // with a tool beside it the product's page has the left half
        let right = if self.beside_url().is_some() { self.width * self.prefs.scale() as f32 / 2.0 } else { right };
        Some([left, top, right, bottom])
    }

    /// The workspace a web frame can take, as insets from the window's edges: for the product's
    /// page, for the tool beside it, or for both, each a half.
    fn frame_base(&self) -> Option<[f32; 4]> {
        use openaec_ui::design::shell::{RIBBON, RIBBON_TABS, TITLEBAR};
        let status = self.status_height(self.width);
        if (self.frame_url().is_none() && self.beside_url().is_none()) || self.backstage || self.dialog.is_some() || self.product_menu || !self.window_open || self.planner_failed.is_some() {
            return None;
        }
        let folded = (self.compact() && self.ribbon_folded) || self.page_is_interface();
        let (mut top, mut bottom) = (TITLEBAR + RIBBON_TABS + if folded { 0.0 } else { RIBBON }, status);
        // a page that is the whole interface keeps its place: making room for a tip would move
        // the page's own ribbon up and down under the pointer
        if let Some(at) = self.planner_pointer.filter(|_| !self.page_is_interface() && self.beside_url().is_none()) {
            if at.y >= if folded { TITLEBAR } else { TITLEBAR + RIBBON_TABS } && at.y < top {
                top += if folded { PLANNER_TIP } else { PLANNER_RIBBON_TIP };
            }
            if at.y >= self.height - status {
                bottom += PLANNER_TIP;
            }
        }
        let edge = if self.maximized { 0.0 } else { crate::resize_frame::EDGE };
        let scale = self.prefs.scale() as f32;
        Some([edge * scale, top * scale, edge * scale, bottom * scale])
    }

    /// [`Studio::update`], and then the Planner's web frame laid where the window now has its
    /// workspace, when that changed: the frame follows the product, the window and the ribbon.
    pub fn update_with_frame(&mut self, message: Msg) -> Task<Msg> {
        // what laying the frame answers lays no frame again
        let answer = matches!(message, Msg::PlannerFrame(_) | Msg::PlannerDone(_));
        let named = if crate::frame_log::on() { format!("{message:?}") } else { String::new() };
        let task = crate::frame_log::time(crate::frame_log::Phase::Update, || named, || self.update(message));
        if self.frame_url().is_none() && self.beside_url().is_none() {
            // the pointer is followed while a frame shows only: what it was says nothing on return
            self.planner_pointer = None;
        }
        // a frame that shows is laid again after every message: the window may have changed
        // without telling (the frame itself skips what it already is)
        let area = self.planner_insets();
        let beside = self.beside_insets();
        if answer || (area.is_none() && self.planner_shown.is_none() && beside.is_none() && self.beside_shown.is_none()) {
            return task;
        }
        self.planner_shown = area;
        self.beside_shown = beside;
        #[cfg(all(feature = "planner", windows))]
        {
            let url = self.frame_url().unwrap_or_default();
            let other = self.beside_url().unwrap_or_default();
            // the pages follow the app's theme: dark when its workspace is
            let w = self.look().color.workspace;
            let dark = 0.299 * w.r + 0.587 * w.g + 0.114 * w.b < 0.5;
            let language = self.l().code();
            return Task::batch([
                task,
                iced::window::oldest()
                    .and_then(move |id| {
                        let (url, other) = (url.clone(), other.clone());
                        iced::window::run(id, move |window| crate::planner_frame::place(&window, 0, area, &url, dark, language).and(crate::planner_frame::place(&window, 1, beside, &other, dark, language)))
                    })
                    .map(Msg::PlannerFrame),
            ]);
        }
        #[cfg(not(all(feature = "planner", windows)))]
        task
    }

    /// The colours the window is drawn in.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn window_theme(&self) -> iced::Theme {
        self.prefs.theme().iced()
    }

    /// The size of the 3D view in a window of `width` x `height`, with the panels as they are.
    pub fn viewport_in(&self, width: f32, height: f32) -> (f32, f32) {
        use openaec_ui::design::shell::{DOCUMENT_TABS, RIBBON, RIBBON_TABS, TITLEBAR};
        let panels = [(self.prefs.left, self.left_width()), (self.prefs.right, self.right_width())];
        let side: f32 = panels.iter().filter(|(shown, _)| *shown).map(|(_, w)| w + 4.0).sum();
        let bars = TITLEBAR + RIBBON_TABS + RIBBON + DOCUMENT_TABS + self.status_height(width);
        ((width - side).max(1.0), (height - bars).max(1.0))
    }

    /// Renders the window without opening it (iced_test on an offscreen wgpu device) and writes
    /// a PNG to `out`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn snapshot(&self, size: iced::Size, out: &std::path::Path) -> Result<(), String> {
        let settings = iced::Settings {
            fonts: [crate::INTER_REGULAR, crate::INTER_SEMIBOLD].into_iter().chain(fonts::FILES.iter().copied()).map(std::borrow::Cow::Borrowed).collect(),
            default_font: fonts::BODY,
            antialiasing: true,
            ..Default::default()
        };
        let mut ui = iced_test::Simulator::with_size(settings, size, self.view());
        let snapshot = ui.snapshot(&self.prefs.theme().iced()).map_err(|e| e.to_string())?;
        // iced_test writes "<stem>-<renderer>.png" and keeps one that is there; rename it to OUT
        let stem = out.file_stem().unwrap_or_default().to_string_lossy();
        let written = out.with_file_name(format!("{stem}-wgpu.png"));
        let _ = std::fs::remove_file(&written);
        snapshot.matches_image(out).map_err(|e| e.to_string())?;
        if !written.exists() {
            let _ = std::fs::remove_file(out.with_file_name(format!("{stem}-tiny-skia.png")));
            return Err("no wgpu adapter for the headless renderer (tiny-skia cannot draw the 3D view)".into());
        }
        std::fs::rename(&written, out).map_err(|e| e.to_string())
    }

    /// The size the window is laid out at.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(super) fn layout_size(&self) -> iced::Size {
        // a window folded to the taskbar is laid out at the size it opens at
        if self.width < 640.0 || self.height < 400.0 {
            return iced::Size::new(1280.0, 800.0);
        }
        iced::Size::new(self.width, self.height)
    }
}

/// The page of the BIM platform (`web/platform`), which the platform tab shows in the web frame
/// instead of the app's own drawing of it: the one the environment names in `O3V_PLATFORM_URL`,
/// else the built page beside this program, served from here ([`own_platform`]). A development
/// build without either takes the page of its development server on this computer
/// ([`DEV_PLATFORM_URL`]), so the platform shows as it is being built.
pub(crate) fn platform_url() -> Option<String> {
    let named = std::env::var("O3V_PLATFORM_URL").ok().filter(|url| !url.trim().is_empty());
    named.or_else(own_platform).or_else(|| cfg!(all(debug_assertions, not(test))).then(|| DEV_PLATFORM_URL.to_string()))
}

/// The address of the page this program serves itself, from the first time it is asked for. Only
/// where there is a web frame to show it in.
fn own_platform() -> Option<String> {
    #[cfg(all(windows, feature = "planner", not(test)))]
    {
        static SERVED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        SERVED
            .get_or_init(|| {
                let (page, projects) = (bim_platform::page_beside_program()?, bim_platform::projects_folder()?);
                // (this program does the checks as well, in a process of its own)
                let checks = std::env::current_exe().ok().filter(|_| cfg!(feature = "validator")).map(bim_platform::by_program);
                let settings = bim_platform::Settings { checks, ..bim_platform::Settings::new(page, projects) };
                bim_platform::serve(settings).map_err(|e| eprintln!("the platform's page: {e}")).ok()
            })
            .clone()
    }
    #[cfg(not(all(windows, feature = "planner", not(test))))]
    None
}

/// Where the development server of `web/platform` serves the page of the BIM platform.
pub(crate) const DEV_PLATFORM_URL: &str = "http://localhost:5180/";

/// A tool of the same house that shows in a web frame and can run on this computer from its
/// repository: Open Geotechniek Studio, Open FEM Studio, Open CalcSheet Studio.
pub(crate) struct WebTool {
    // (said only where a tool is started, which a test does not do)
    #[cfg_attr(any(test, target_arch = "wasm32"), allow(dead_code))]
    pub name: &'static str,
    /// The environment variable that names its page, and the one that names its repository.
    env_url: &'static str,
    env_repo: &'static str,
    /// Its repository beside this one, by the names it may have, and its web version in it.
    folders: &'static [&'static str],
    app: &'static str,
    /// The port its web version is started on, on this computer.
    pub port: u16,
    /// Its web version on the web, where it has one.
    hosted: Option<&'static str>,
}

const GEOTECHNICS: WebTool = WebTool { name: "Open Geotechniek Studio", env_url: "O3V_GEOTECHNICS_URL", env_repo: "O3V_GEOTECHNICS_REPO", folders: &["open-geotechniek-studio"], app: "apps/desktop", port: 3020, hosted: Some("https://open-geotechniek-studio.open-aec.com/") };
const FEM: WebTool = WebTool { name: "Open FEM Studio", env_url: "O3V_FEM_URL", env_repo: "O3V_FEM_REPO", folders: &["open-fem-studio", "open-fem-studio-vloer"], app: "", port: 5183, hosted: None };
const CALCSHEET: WebTool = WebTool { name: "Open CalcSheet Studio", env_url: "O3V_CALCSHEET_URL", env_repo: "O3V_CALCSHEET_REPO", folders: &["Open-CalcSheet-Studio", "open-calcsheet-studio"], app: "packages/desktop", port: 5184, hosted: None };
const ENERGY: WebTool = WebTool { name: "Open Energy Studio", env_url: "O3V_ENERGY_URL", env_repo: "O3V_ENERGY_REPO", folders: &["open-energy-studio"], app: "", port: 5185, hosted: Some("https://open-energy-studio.open-aec.com/") };
const PILEPLAN: WebTool = WebTool { name: "Open Pile Plan Studio", env_url: "O3V_PILEPLAN_URL", env_repo: "O3V_PILEPLAN_REPO", folders: &["pile-plan-studio", "open-pile-plan-studio"], app: "apps/pile-plan-studio", port: 5187, hosted: Some("https://pile-plan-studio.open-aec.com/") };
/// Open PDF Studio shows its web version on the web (its repository is not started from here).
const PDF: WebTool = WebTool { name: "Open PDF Studio", env_url: "O3V_PDF_URL", env_repo: "O3V_PDF_REPO", folders: &[], app: "open-pdf-studio", port: 5186, hosted: Some("https://open-pdf-studio.open-aec.com/") };

/// The web tool a product is, when it is one that can run from its repository.
pub(crate) fn web_tool(product: Product) -> Option<&'static WebTool> {
    match product {
        Product::Geotechnics => Some(&GEOTECHNICS),
        Product::Fem => Some(&FEM),
        Product::CalcSheet => Some(&CALCSHEET),
        Product::Energy => Some(&ENERGY),
        Product::PilePlan => Some(&PILEPLAN),
        Product::Pdf => Some(&PDF),
        _ => None,
    }
}

/// The folder of the tool's web version in its repository on this computer: the one its
/// environment variable names (the repository or the folder of the web version in it), else its
/// repository beside the one this program was built in or runs from, with its packages installed.
pub(crate) fn tool_folder(tool: &WebTool) -> Option<std::path::PathBuf> {
    // (a repository whose packages were never installed cannot run: it is not counted)
    let app = |root: &std::path::Path| {
        [root.to_path_buf(), root.join(tool.app)]
            .into_iter()
            .find(|f| f.join("package.json").is_file() && (f.join("vite.config.ts").is_file() || f.join("vite.config.js").is_file()) && (f.join("node_modules").is_dir() || root.join("node_modules").is_dir()))
    };
    if let Some(named) = std::env::var_os(tool.env_repo).filter(|v| !v.is_empty()) {
        return app(std::path::Path::new(&named));
    }
    let starts = [std::env::current_exe().ok(), std::env::current_dir().ok(), Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")))];
    starts.into_iter().flatten().flat_map(|start| start.ancestors().flat_map(|a| tool.folders.iter().map(move |name| a.join(name))).collect::<Vec<_>>()).find_map(|root| app(&root))
}

/// The address of the tool's web version on this computer.
fn local_url(tool: &WebTool) -> String {
    format!("http://localhost:{}/", tool.port)
}

/// The page the tool shows: the one its environment variable names, else its web version on this
/// computer when its repository is here, else its web version on the web. `None`: nowhere.
pub(crate) fn tool_url(tool: &WebTool) -> Option<String> {
    std::env::var(tool.env_url).ok().filter(|url| !url.trim().is_empty()).or_else(|| tool_folder(tool).map(|_| local_url(tool))).or_else(|| tool.hosted.map(str::to_string))
}

/// Whether something answers where the tool's web version runs on this computer.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn tool_answers(tool: &WebTool) -> bool {
    std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], tool.port)), std::time::Duration::from_millis(300)).is_ok()
}

/// Starts the tool's web version from its repository on this computer, when its page is the
/// local one and nothing answers there yet, and waits until it does (it takes a few seconds).
/// `Ok(true)`: it was started and now answers, so the frame loads its page again.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub(crate) fn start_tool(tool: &WebTool) -> Result<bool, String> {
    if tool_url(tool).as_deref() != Some(local_url(tool).as_str()) || tool_answers(tool) {
        return Ok(false);
    }
    let folder = tool_folder(tool).ok_or_else(|| format!("{} does not run on this computer and its repository was not found (set {} to its folder)", tool.name, tool.env_repo))?;
    let port = tool.port.to_string();
    let mut command = std::process::Command::new(if cfg!(windows) { "cmd" } else { "npm" });
    if cfg!(windows) {
        command.args(["/C", "npm", "run", "dev", "--", "--port", &port, "--strictPort"]);
    } else {
        command.args(["run", "dev", "--", "--port", &port, "--strictPort"]);
    }
    command.current_dir(&folder).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window of its own
        command.creation_flags(0x0800_0000);
    }
    command.spawn().map_err(|e| format!("could not start {} in {}: {e}", tool.name, folder.display()))?;
    for _ in 0..120 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if tool_answers(tool) {
            return Ok(true);
        }
    }
    Err(format!("{} was started in {} but does not answer on port {}", tool.name, folder.display(), tool.port))
}

/// A choice of the list of the tool beside the product: a web tool, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Beside(pub Option<Product>);

impl std::fmt::Display for Beside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.map_or("–", Product::label))
    }
}

/// The page Calc Studio shows in its web frame: the one `O3V_CALC_URL` names, else its web version.
pub(crate) fn calc_url() -> String {
    std::env::var("O3V_CALC_URL").ok().filter(|url| !url.trim().is_empty()).unwrap_or_else(|| CALC_URL.to_string())
}

/// The web version of Open Calc Studio.
pub(crate) const CALC_URL: &str = "https://open-calc-studio.open-aec.com/";
/// The page the Planner shows in its web frame.
pub(crate) const PLANNER_URL: &str = "https://open-planner-studio.open-aec.com/";
/// The room the Planner's web frame makes for a tip of the app that hangs into the workspace:
/// a line of text, its padding and the gap to its control.
pub(super) const PLANNER_TIP: f32 = 32.0;
/// The same under the open ribbon: how far the tip of one of its large buttons hangs below it.
pub(super) const PLANNER_RIBBON_TIP: f32 = 16.0;
