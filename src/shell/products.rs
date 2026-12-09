use crate::app::ext::*;
use super::*;

/// The own shortcuts in `path`; one kept under the id a command had before it moved to another
/// tab goes to its id now.
fn read_keymap(path: &std::path::Path) -> Keymap {
    let moved = std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<std::collections::BTreeMap<String, Option<String>>>(&bytes).ok())
        .map(|map| map.into_iter().map(|(id, shortcut)| (crate::product::current_command_id(&id).to_string(), shortcut)).collect::<std::collections::BTreeMap<_, _>>())
        .and_then(|map| serde_json::to_string(&map).ok())
        .and_then(|json| Keymap::from_json(&json).ok());
    moved.unwrap_or_else(|| Keymap::load(path))
}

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
            for app in std::iter::once(&mut self.app).chain(self.parked.iter_mut().map(|(_, a)| a)) {
                app.modeller.rebar_edit = None;
                if app.modeller.tool.is_some() {
                    let _ = app.update(Message::ModelTool(None));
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

    /// The tabs of the ribbon: the product's, and while a sketch is open in the Modeller the
    /// Sketch tab after them.
    pub(super) fn ribbon_pages(&self) -> Vec<RibbonPage> {
        let mut pages = self.product().pages().to_vec();
        if self.product() == Product::Modeller && self.app.modeller.sketch.is_some() {
            pages.push(RibbonPage::Sketch);
        }
        pages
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

    /// Puts the extensions that are switched on on the switch; a product shown that is switched
    /// off makes way for the first that is on.
    pub(super) fn apply_extensions(&mut self) {
        let shown = self.product();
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
        self.prefs = Prefs::load(&prefs);
        self.apply_extensions();
        (self.app.grid_heads_hidden, self.app.grid_dims, self.app.levels_3d, self.app.ambient) = (self.prefs.grid_heads_hidden, self.prefs.grid_dims, self.prefs.levels_3d, self.prefs.ambient);
        self.app.front_cut = self.prefs.front_cut;
        self.app.mouse_buttons = self.prefs.mouse_buttons;
        self.app.key_navigation = self.prefs.key_navigation;
        self.prefs_path = Some(prefs);
        let keymap = dir.join("shortcuts.json");
        self.keymap = read_keymap(&keymap);
        self.keymap_path = Some(keymap);
        // groups switched off under the id of a command that has moved to another tab
        for key in &mut self.prefs.ribbon_hidden {
            *key = crate::product::current_command_id(key).to_string();
        }
        self.prefs.ribbon_hidden.dedup();
        // the work a crashed run left, offered
        #[cfg(not(target_arch = "wasm32"))]
        self.offer_recovery();
        self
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
        match self.product() {
            Product::Planner => Some(PLANNER_URL.to_string()),
            Product::Geotechnics => Some(geotechnics_url()),
            Product::Calc => Some(calc_url()),
            Product::Platform => platform_url(),
            _ => None,
        }
    }

    /// Whether the page in the web frame is the whole interface of the product shown: the
    /// platform's, which has its own tools, so the app shows no ribbon over it.
    pub fn page_is_interface(&self) -> bool {
        // the Planner and Geotechniek Studio bring their own ribbon too: the app keeps its tabs
        // only, so the page has the room and stays where it is. A frame that could not be made
        // gets the ribbon back, for Refresh.
        self.frame_url().is_some() && self.planner_failed.is_none() && matches!(self.product(), Product::Platform | Product::Planner | Product::Geotechnics | Product::Calc)
    }

    /// How far the Planner's web frame stays from the window's left, top, right and bottom, in
    /// the window's own units: what [`Studio::planner_area`] is laid by. The frame is laid from
    /// these and the window's size as the system gives it at that moment, which the size the
    /// window last told the shell may not be (a window just opened, or moved to another display).
    pub fn planner_insets(&self) -> Option<[f32; 4]> {
        use openaec_ui::design::shell::{RIBBON, RIBBON_TABS, STATUSBAR, TITLEBAR};
        if self.frame_url().is_none() || self.backstage || self.dialog.is_some() || self.product_menu || !self.window_open || self.planner_failed.is_some() {
            return None;
        }
        let folded = (self.compact() && self.ribbon_folded) || self.page_is_interface();
        let (mut top, mut bottom) = (TITLEBAR + RIBBON_TABS + if folded { 0.0 } else { RIBBON }, STATUSBAR);
        // a page that is the whole interface keeps its place: making room for a tip would move
        // the page's own ribbon up and down under the pointer
        if let Some(at) = self.planner_pointer.filter(|_| !self.page_is_interface()) {
            if at.y >= if folded { TITLEBAR } else { TITLEBAR + RIBBON_TABS } && at.y < top {
                top += if folded { PLANNER_TIP } else { PLANNER_RIBBON_TIP };
            }
            if at.y >= self.height - STATUSBAR {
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
        if self.frame_url().is_none() {
            // the pointer is followed on the Planner only: what it was says nothing on return
            self.planner_pointer = None;
        }
        // a frame that shows is laid again after every message: the window may have changed
        // without telling (the frame itself skips what it already is)
        let area = self.planner_insets();
        if answer || (area.is_none() && self.planner_shown.is_none()) {
            return task;
        }
        self.planner_shown = area;
        #[cfg(all(feature = "planner", windows))]
        {
            let url = self.frame_url().unwrap_or_default();
            return Task::batch([task, iced::window::latest().and_then(move |id| { let url = url.clone(); iced::window::run(id, move |window| crate::planner_frame::place(&window, area, &url)) }).map(Msg::PlannerFrame)]);
        }
        #[cfg(not(all(feature = "planner", windows)))]
        task
    }

    /// The size of the 3D view in a window of `width` x `height`, with the panels as they are.
    pub fn viewport_in(&self, width: f32, height: f32) -> (f32, f32) {
        use openaec_ui::design::shell::{DOCUMENT_TABS, RIBBON, RIBBON_TABS, STATUSBAR, TITLEBAR};
        let panels = [(self.prefs.left, self.left_width()), (self.prefs.right, self.prefs.right_width)];
        let side: f32 = panels.iter().filter(|(shown, _)| *shown).map(|(_, w)| w + 4.0).sum();
        let bars = TITLEBAR + RIBBON_TABS + RIBBON + DOCUMENT_TABS + STATUSBAR;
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
    pub(super) fn layout_size(&self) -> iced::Size {
        // a window folded to the taskbar is laid out at the size it opens at
        if self.width < 640.0 || self.height < 400.0 {
            return iced::Size::new(1280.0, 800.0);
        }
        iced::Size::new(self.width, self.height)
    }
}

/// Opens `url` in the browser: a new tab on the web, the default browser on the desktop.
/// The page of the BIM platform, when the environment names one in `O3V_PLATFORM_URL`: the
/// platform tab then shows that page in the web frame, as the web shows it, and not the app's own
/// drawing of it. A trial: the page is the one in `web/platform`, served by its own server.
pub(crate) fn platform_url() -> Option<String> {
    std::env::var("O3V_PLATFORM_URL").ok().filter(|url| !url.trim().is_empty())
}

/// The page Geotechniek Studio shows in its web frame: the one the environment names in
/// `O3V_GEOTECHNICS_URL`, else the web version of Open Geotechniek Studio as it runs on this
/// computer (`npm run dev` in its `apps/desktop`). It has no address on the web yet.
pub(crate) fn geotechnics_url() -> String {
    std::env::var("O3V_GEOTECHNICS_URL").ok().filter(|url| !url.trim().is_empty()).unwrap_or_else(|| GEOTECHNICS_URL.to_string())
}

/// The folder of Open Geotechniek Studio's web version in its repository on this computer: the one
/// `O3V_GEOTECHNICS_REPO` names (the repository or its `apps/desktop`), else a folder
/// `open-geotechniek-studio` beside the repository this program was built in or runs from.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn geotechnics_folder() -> Option<std::path::PathBuf> {
    let app = |root: &std::path::Path| [root.to_path_buf(), root.join("apps").join("desktop")].into_iter().find(|f| f.join("package.json").is_file() && f.join("vite.config.ts").is_file());
    if let Some(named) = std::env::var_os("O3V_GEOTECHNICS_REPO").filter(|v| !v.is_empty()) {
        return app(std::path::Path::new(&named));
    }
    let starts = [std::env::current_exe().ok(), std::env::current_dir().ok(), Some(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")))];
    starts.into_iter().flatten().flat_map(|start| start.ancestors().map(|a| a.join("open-geotechniek-studio")).collect::<Vec<_>>()).find_map(|root| app(&root))
}

/// Whether something answers where the local web version of Geotechniek Studio runs.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn geotechnics_answers() -> bool {
    std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], 3020)), std::time::Duration::from_millis(300)).is_ok()
}

/// Starts the web version of Open Geotechniek Studio from its repository on this computer, when
/// the page is the local one and nothing answers there yet, and waits until it does (it takes a
/// few seconds). `Ok(true)`: it was started and now answers, so the frame loads its page again.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn start_geotechnics() -> Result<bool, String> {
    if geotechnics_url() != GEOTECHNICS_URL || geotechnics_answers() {
        return Ok(false);
    }
    let folder = geotechnics_folder().ok_or("Open Geotechniek Studio does not run on this computer and its repository was not found (set O3V_GEOTECHNICS_REPO to its folder)")?;
    let mut command = std::process::Command::new(if cfg!(windows) { "cmd" } else { "npm" });
    if cfg!(windows) {
        command.args(["/C", "npm", "run", "dev"]);
    } else {
        command.args(["run", "dev"]);
    }
    command.current_dir(&folder).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // no console window of its own
        command.creation_flags(0x0800_0000);
    }
    command.spawn().map_err(|e| format!("could not start Open Geotechniek Studio in {}: {e}", folder.display()))?;
    for _ in 0..120 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        if geotechnics_answers() {
            return Ok(true);
        }
    }
    Err(format!("Open Geotechniek Studio was started in {} but does not answer on port 3020", folder.display()))
}

/// Where the web version of Open Geotechniek Studio runs on this computer.
pub(crate) const GEOTECHNICS_URL: &str = "http://localhost:3020/";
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
