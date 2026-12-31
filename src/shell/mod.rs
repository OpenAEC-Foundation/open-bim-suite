//! The window shell after the OpenAEC Blueprint standard application (`src/bin/blueprint.rs` in
//! OpenAEC-Blueprint 2026.44.1), built from library 0.4 (`openaec_ui::design`): title bar with
//! quick actions and the update notice, ribbon with Bestand, document tabs, explorer and
//! properties with splitters, status bar, settings with themes and own shortcuts, and one command
//! list for buttons, menus and shortcuts. The viewer (`App`) fills the workspace and the panels.

#[cfg(not(target_arch = "wasm32"))]
mod agents;
mod apart;
mod commands;
mod design_studio;
mod feedback;
mod keymap;
#[cfg(not(target_arch = "wasm32"))]
mod plugins;
mod prefs;
mod products;
mod projects;
#[cfg(not(target_arch = "wasm32"))]
mod recovery;
mod reorder;
mod ribbon_data;
#[cfg(test)]
mod tests;
mod ui_control;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use ui_control::{every_button, Button};
mod update;
pub(crate) mod view;

use crate::app::ext::*;
use feedback::*;
use prefs::*;
pub(crate) use products::*;
use ribbon_data::*;

use crate::app::{App, DocTab, Message, Status};
use crate::b2::{large, small};
use crate::measure::Tool;
use crate::product::{Edition, Product, RibbonPage, PLANNED};
use crate::theme::{Palette, ThemeKind};
use crate::viewport::camera::ViewPreset;
use crate::app::walk::KeyNavigation;
use crate::viewport::{MouseAction, MouseButtons};
use crate::viewport::render::RenderMode;
use openaec_ui::design::chrome::{self as ch, WindowActions, WindowIcons};
use openaec_ui::design::command::{self as cm, Command, Shortcut, ShortcutKey};
use keymap::{KeyCache, Keymap, ShortcutsMsg};
use openaec_ui::design::tiles as t;
use openaec_ui::design::update::{self as upd, Available};
use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D, DocumentTab};
use openaec_ui::design::{focus, Look, StatusbarSetting, TextSize, ThemeId, WorkspaceSetting};
use openaec_ui::iced::widget::{container, mouse_area, row, Space};
use openaec_ui::iced::{self, Element, Length, Point, Subscription, Task};
use openaec_ui::keyboard::{KeyPress, Navigation};
use openaec_ui::{fonts, Language};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use web_time::{Duration, Instant};

/// Version: OpenAEC calendar versioning (year.ISO week.patch), and the count of local builds.
pub const VERSION: &str = env!("O3V_BUILD_VERSION");
/// The version the window shows: [`VERSION`], with the branch it was built from when that is not
/// main. The number alone means: built from main.
pub const SHOWN_VERSION: &str = env!("O3V_SHOWN_VERSION");
const PANEL_MIN: f32 = 190.0;
const PANEL_MAX: f32 = 520.0;
const RECENT: usize = 8;
/// At or below this width (a phone, or a narrow browser window) the layout is compact: the ribbon
/// scrolls sideways and folds away, and a side panel takes the place of the 3D view.
const COMPACT_WIDTH: f32 = 720.0;

/// From this width on the message, the version, the snaps and the angles of the Modeller fit on
/// one line of the status bar.
const STATUS_ONE_LINE: f32 = 1800.0;

/// The viewport palette for a theme: the 3D background and grid of the nearest viewport theme.
pub(crate) fn viewport_kind(theme: ThemeId) -> ThemeKind {
    match theme {
        ThemeId::Light | ThemeId::HighContrastLight => ThemeKind::Light,
        ThemeId::Dark | ThemeId::HighContrastDark => ThemeKind::Night,
        ThemeId::Blueprint => ThemeKind::Blueprint,
    }
}

/// The palette the viewer draws its panels and workspace with: the 0.4 tokens of the theme, and
/// the 3D colours of its viewport theme.
pub fn palette(look: Look) -> Palette {
    let c = look.color;
    let kind = viewport_kind(look.theme).palette();
    Palette {
        bg: c.panel,
        surface: c.raised,
        docbar: c.docbar,
        border: c.border,
        text: c.text,
        text_secondary: c.text_secondary,
        text_muted: c.text_secondary,
        accent: c.accent,
        accent_hover: c.accent_hover,
        // (the text on the accent, not text in it: a primary button's)
        accent_text: c.text_on_accent,
        hover: c.hover,
        active: c.selected,
        group_label: c.text_secondary,
        status_bg: c.statusbar,
        status_text: c.statusbar_text,
        look,
        ..kind
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Settings,
    /// A file of this format (such as Revit) opens only in the desktop app: where to get it.
    DesktopOnly(&'static str),
    /// The form to send feedback on the app.
    Feedback,
    /// The card of the Pointcloud product: what the cloud's file holds and how its jobs are done.
    Cloud,
    /// A series of sheets exported at once: which, and as what.
    SheetsExport,
    /// Elements get their numbers by a rule; open as long as the app has a numbering open.
    Numbering,
    /// The texts on the drawings searched and replaced; open as long as the app has a search open.
    FindText,
    /// Work not saved would be lost: by closing the window (None) or project tab `i`.
    Unsaved(Option<usize>),
    /// Copies of work not saved that a run left (it crashed): recover them, or throw them away.
    Recover,
}

/// What a screenshot shows: the workspace, the Bestand page or a page of the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Workspace,
    File,
    Settings,
    Shortcuts,
    Ribbon,
    Extensions,
    Feedback,
    /// The card of the Pointcloud product.
    Cloud,
}

impl Page {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "workspace" => Page::Workspace,
            "file" => Page::File,
            "settings" => Page::Settings,
            "shortcuts" => Page::Shortcuts,
            "feedback" => Page::Feedback,
            "cloud" => Page::Cloud,
            "ribbon" => Page::Ribbon,
            "extensions" => Page::Extensions,
            _ => return None,
        })
    }
}

/// A theme by its Blueprint key (`light`, `dark`, `blueprint`, `high-contrast-dark`,
/// `high-contrast-light`) or by the name of an earlier viewer theme.
pub fn theme_from_arg(s: &str) -> Option<ThemeId> {
    ThemeId::from_key(s).or(match s.to_ascii_lowercase().as_str() {
        "night" | "forge" => Some(ThemeId::Dark),
        "light" => Some(ThemeId::Light),
        "blueprint" => Some(ThemeId::Blueprint),
        _ => None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Ribbon,
    Shortcuts,
    /// The extension manager: the integrated tools, each switched on or off.
    Extensions,
    /// Whether an AI agent may use the app, and which folders.
    #[cfg(not(target_arch = "wasm32"))]
    Agents,
    /// The plug-ins: installed, switched on and off, removed.
    #[cfg(not(target_arch = "wasm32"))]
    Plugins,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Opens the tools of a ribbon group folded into one button, or closes them (`None`).
    RibbonFold(Option<&'static str>),
    /// A tool chosen from a folded ribbon group: its tools close, then it runs.
    RibbonRun(Box<Msg>),
    /// While a letter waits for its pair: the time to look at.
    KeyWindow,
    /// The window's size changed (layout units).
    Sized(iced::Size),
    /// The window's size, asked for before a remote command on the window runs.
    #[cfg(not(target_arch = "wasm32"))]
    SizedFor(iced::Size, crate::remote::RemoteCall),
    /// The environment around the web app wants another language or theme.
    #[cfg(target_arch = "wasm32")]
    HostLook(crate::host::HostLook),
    /// The preferences as that environment keeps them (`None`: none yet).
    #[cfg(target_arch = "wasm32")]
    HostKept(Option<String>),
    /// A message for the project shown (from its view and subscriptions).
    App(Message),
    /// A message for project `id`, shown or not: what its tasks (a load, say) return.
    Project(u64, Message),
    /// The project tabs: show or close tab `i`.
    SelectProject(usize),
    CloseProject(usize),
    /// The switch at the top right: show this product.
    Product(Product),
    RibbonTab(usize),
    Backstage(bool),
    /// The release of the shared schema each of the recent files says it is written by.
    RecentSchemas(Vec<(PathBuf, String)>),
    OpenRecent(PathBuf),
    Dialog(Option<Dialog>),
    Feedback(FeedbackMsg),
    SettingsPage(SettingsPage),
    #[cfg(not(target_arch = "wasm32"))]
    Agents(agents::AgentsMsg),
    #[cfg(not(target_arch = "wasm32"))]
    Plugins(plugins::PluginsMsg),
    Shortcuts(ShortcutsMsg),
    Theme(ThemeId),
    Workspace(WorkspaceSetting),
    /// A ribbon group (by its first command) shown or not; and all of them shown again.
    RibbonGroup(&'static str, bool),
    RibbonReset,
    /// A group of the ribbon tab shown was dragged: which, and the one it is put before.
    RibbonMove(usize, usize),
    /// A tab of the ribbon was dragged, likewise.
    RibbonTabMove(usize, usize),
    /// A field of work on the Modeller's ribbon on or off (none: all of them on).
    Discipline(Option<Discipline>, bool),
    /// The extension manager: an integrated tool switched on or off.
    Extension(Product, bool),
    /// The extension of a country ("nl") switched on or off.
    CountryExtension(&'static str, bool),
    TextSize(TextSize),
    Statusbar(StatusbarSetting),
    Language(Language),
    Scale(f64),
    ToggleLeft,
    ToggleRight,
    /// What the view shows and how, in the pane at the right.
    ViewLooks,
    SplitterPress(Side),
    SplitterMove(Point),
    SplitterRelease,
    ShowModel3d,
    SelectTab(usize),
    CloseTab(usize),
    Key(KeyPress),
    /// Physical presses can be held, unlike an individual shortcut sent by automation.
    KeyDown(KeyPress),
    Navigate(Navigation),
    TitlePress,
    /// The window's width (logical pixels), for the compact layout.
    Resized(f32),
    Minimize,
    Maximize,
    /// A press on an edge or corner of the window: the system resizes it from there.
    ResizeEdge(iced::window::Direction),
    /// What a window says of itself: opened, moved, another size, or asked to close.
    Window(iced::window::Id, iced::window::Event),
    /// The window opened: its native handle is asked for.
    WindowOpened(iced::window::Id),
    /// The window's native id (its `HWND` on Windows).
    NativeWindow(u64),
    CloseWindow,
    /// Closes the window (None) or project tab `i` without saving what was not saved.
    CloseAnyway(Option<usize>),
    /// Saves the project shown from the dialog about work not saved, which closes; the window
    /// stays, to be closed again once it is saved.
    SaveAndStay,
    /// The minute is up: a copy of the work not saved is written (see `recovery`).
    Autosave,
    /// The copies a crashed run left: recovered (true) or thrown away.
    Recover(bool),
    Update,
    /// The menu of the product switch opened or closed: a web frame would cover it.
    ProductMenu(bool),
    /// The list of tools of the product switch opened or closed.
    ToolMenu(bool),
    /// The Planner's web frame loads its page again.
    PlannerReload,
    /// What starting Geotechniek Studio's web version on this computer gave: started (the frame
    /// loads its page again), already there, or why not.
    ToolStarted(Result<bool, String>),
    /// What a page in a web frame asked of the app (JSON).
    PageAsked(String),
    /// Open a linked design editor for the current model.
    DesignStudio(&'static str),
    ServiceRun(bim_core::Service),
    OpenRuns,
    DesignReturn(design_studio::Return),
    /// The tool shown beside the product, in the right half of the workspace (`None`: none).
    Beside(Option<Product>),
    /// The page of the Planner's web frame opens in the system's browser.
    PlannerBrowser,
    /// What laying or hiding the Planner's web frame gave: an error when it could not be made.
    PlannerFrame(Result<(), String>),
    /// What reloading the frame's page, or taking the keyboard back from it, gave.
    PlannerDone(Result<(), String>),
    /// Where the pointer is over the app's own drawing while the Planner shows (`None`: over the
    /// web frame or outside the window).
    PlannerPointer(Option<iced::Point>),
    /// A press on the app's own drawing while the Planner shows: the keyboard comes back to it.
    PlannerPress,
    /// The window changed while the Planner shows: its frame is laid again.
    PlannerWindow,
    /// Opens the desktop app's download page (from [`Dialog::DesktopOnly`]).
    DownloadDesktop,
}

pub struct Studio {
    /// The project shown.
    pub app: App,
    /// The commands as they stand while one view is built: a view asks for them a dozen times,
    /// and making the whole list each time took a good part of every frame.
    commands_kept: std::sync::Mutex<Option<std::sync::Arc<Vec<Command<Msg>>>>>,
    /// Goes up with everything but a view that moves: the side panels are made again when it
    /// did, and stay as they are while the camera turns, pans or zooms.
    panels_made: u64,
    /// The view is made to be read (its controls and texts listed), not to be shown.
    reading: std::cell::Cell<bool>,
    /// The Modeller's letters typed so far (one waiting for its pair).
    pub(crate) keys: crate::app::modeller::keys::KeySequence,
    movement_keys: Vec<(char, KeyPress, Instant)>,
    /// Its id, the other open projects with theirs, and the order of the project tabs.
    project: u64,
    parked: Vec<(u64, App)>,
    tabs: Vec<u64>,
    next_project: u64,
    prefs: Prefs,
    /// Where the preferences and own shortcuts are kept; `None` on the web and in tests.
    prefs_path: Option<PathBuf>,
    /// On the web: the environment around the app keeps the preferences, and said what it had.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    host_keeps: bool,
    /// Where the copies against a crash go, when not beside the preferences (tests).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    recovery_dir_set: Option<PathBuf>,
    #[cfg(not(target_arch = "wasm32"))]
    recovery_worker: Option<recovery::Worker>,
    /// The copies a crashed run left, offered at the start.
    recovered: Vec<PathBuf>,
    keymap_path: Option<PathBuf>,
    keymap: Keymap,
    /// What a key press needs of the keys, made when it is first asked for.
    key_cache: std::sync::OnceLock<KeyCache>,
    shortcuts: keymap::Editor,
    backstage: bool,
    /// What the file page says of the recent files: the release of the shared schema of each.
    recent_schemas: std::collections::HashMap<PathBuf, String>,
    dialog: Option<Dialog>,
    /// What the feedback form holds while it is open.
    feedback: Feedback,
    settings_page: SettingsPage,
    /// What the user chose about AI agents, as it was read last.
    #[cfg(not(target_arch = "wasm32"))]
    agents: crate::remote::choice::Choice,
    /// The sentence that connects an assistant, as the settings show it.
    #[cfg(not(target_arch = "wasm32"))]
    agents_sentence: String,
    #[cfg(not(target_arch = "wasm32"))]
    plugins: plugins::Plugins,
    /// What is handled now was pressed by an assistant or another program, not by the person at
    /// the window.
    #[cfg(not(target_arch = "wasm32"))]
    pressed_from_outside: bool,
    update: Option<Available>,
    maximized: bool,
    last_title_press: Option<Instant>,
    /// When W was typed last where it walks: a T right after it makes the pair WT.
    walked: Option<Instant>,
    /// The splitter being dragged, with the cursor and panel width where it started.
    drag: Option<(Side, Option<f32>, f32)>,
    /// The window's width in layout units: iced reports it already divided by the interface size.
    width: f32,
    /// Its height, likewise: with the width, the size a remote client's clicks are laid out at.
    height: f32,
    /// Whether the window has told its size (it does when it changes, not always when it opens).
    sized: bool,
    /// The window is open, and where the Planner's web frame was last laid in it (`None`: hidden).
    window_open: bool,
    /// The main window and where it stands on the screens; whether the app can open another, the
    /// one a part of the Validator's panel has, and the icon for its title bar.
    main_window: Option<iced::window::Id>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    main_at: Point,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    windows: bool,
    apart_window: Option<iced::window::Id>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    window_icon: Option<iced::window::Icon>,
    /// Whether it was said that little memory is left.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    memory_watch: suite_domain::memory::Watch,
    #[cfg(windows)]
    native_window: Option<u64>,
    planner_shown: Option<[f32; 4]>,
    /// Active editor processes keyed by project and discipline.
    studio_links: Vec<(u64, &'static str)>,
    /// The tool beside the product, and where its frame was last laid.
    beside: Option<Product>,
    beside_shown: Option<[f32; 4]>,
    /// Why the web frame could not be made (no web view runtime), until Refresh tries again.
    planner_failed: Option<String>,
    /// The window shows the view alone, with no title bar, ribbon, panes or status bar: the app is
    /// embedded in a web page that brings its own interface and steers it (`platform::web`).
    pub(crate) embedded: bool,
    /// Where the pointer is over the app's own drawing while the Planner shows.
    planner_pointer: Option<iced::Point>,
    /// The menu of the product switch is open: the web frame hides, so the menu shows.
    product_menu: bool,
    /// The list of tools is open.
    tool_menu: bool,
    /// In the compact layout: the side panel shown instead of the 3D view, and the folded ribbon.
    compact_panel: Option<Side>,
    ribbon_folded: bool,
    /// The ribbon group folded into one button (a window too narrow for it) whose tools are open,
    /// by its first command.
    ribbon_open: Option<&'static str>,
    /// What this build is (its name, its installer id), and the products it offers, in the order of
    /// the switch; the switch shows with two or more.
    edition: Edition,
    products: Vec<Product>,
    beside_products: std::sync::OnceLock<Vec<Product>>,
    /// The ribbon's tab shown, of the product's [`Product::pages`].
    ribbon_tab: usize,
    /// The tab that was shown when the sketch tab opened, to go back to when the sketch closes.
    ribbon_before_sketch: Option<usize>,
    /// A dev build started by `scripts/dev.ps1`: the open projects kept for its next start.
    dev: Option<DevSession>,
}

/// The open projects of a dev build, kept for its next start: `scripts/dev.ps1` restarts the viewer
/// after every change to its source, and the new build opens the same files, each in its tab, and
/// shows the same tab. The file (`O3V_DEV_SESSION`) holds a line `tab N`, then a file per tab.
pub struct DevSession {
    path: PathBuf,
    /// What the file holds now.
    written: String,
    /// The files still to open at the start, each in a tab of its own, and the tab to show then.
    to_open: Vec<PathBuf>,
    tab: Option<usize>,
    /// The file each project opened.
    opened: Vec<(u64, PathBuf)>,
    /// What the window title adds, such as the branch (`O3V_DEV_LABEL`).
    label: Option<String>,
}

impl DevSession {
    /// The files and the tab shown in a session file.
    fn parse(text: &str) -> (Vec<PathBuf>, usize) {
        let (mut files, mut tab) = (Vec::new(), 0);
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            match line.strip_prefix("tab ") {
                Some(n) => tab = n.parse().unwrap_or(0),
                None => files.push(PathBuf::from(line)),
            }
        }
        (files, tab)
    }
}

impl Studio {
    /// The time is `now`: a letter that waited too long for its pair does what it does alone.
    pub(crate) fn expire_keys(&mut self, now: Instant) {
        if let Some(step) = self.keys.expire_step(now) {
            if self.app.modeller.sketch.is_some() { return; }
            let _ = self.key_step(step);
        }
    }

    /// What a letter typed in the Modeller came to: its command, or, when the Modeller has no use
    /// for the letter, the app's own shortcut on it (F fits, H hides).
    fn key_step(&mut self, step: crate::app::modeller::keys::Step) -> Task<Msg> {
        use crate::app::modeller::keys::Step;
        match step {
            Step::Key(key) => {
                let l = self.l();
                self.update(Msg::App(Message::ModelKey(key, l)))
            }
            Step::Command(id) => self.run_key(id),
            Step::Letter(c) => match self.find_key(&iced::keyboard::Key::Character(c.to_string().into()), iced::keyboard::Modifiers::empty()) {
                Some(message) => self.update(message),
                None => Task::none(),
            },
        }
    }

    pub fn new(mut app: App) -> Self {
        crate::app::wiring::install();
        app.set_viewer_mode(Prefs::default().product.only_looks());
        Self {
            keys: Default::default(),
            movement_keys: Vec::new(),
            app,
            commands_kept: std::sync::Mutex::new(None),
            panels_made: 0,
            reading: std::cell::Cell::new(false),
            project: 0,
            parked: Vec::new(),
            tabs: vec![0],
            next_project: 1,
            prefs: Prefs::default(),
            prefs_path: None,
            host_keeps: false,
            recovery_dir_set: None,
            #[cfg(not(target_arch = "wasm32"))]
            recovery_worker: None,
            recovered: Vec::new(),
            keymap_path: None,
            keymap: Keymap::default(),
            key_cache: Default::default(),
            shortcuts: Default::default(),
            backstage: false,
            recent_schemas: Default::default(),
            dialog: None,
            feedback: Feedback::default(),
            settings_page: SettingsPage::General,
            #[cfg(not(target_arch = "wasm32"))]
            agents: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            agents_sentence: String::new(),
            #[cfg(not(target_arch = "wasm32"))]
            plugins: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            pressed_from_outside: false,
            update: None,
            maximized: false,
            last_title_press: None,
            walked: None,
            drag: None,
            width: 1280.0,
            height: 800.0,
            sized: false,
            window_open: false,
            main_window: None,
            main_at: Point::ORIGIN,
            windows: false,
            apart_window: None,
            window_icon: None,
            memory_watch: Default::default(),
            #[cfg(windows)]
            native_window: None,
            planner_shown: None,
            studio_links: Vec::new(),
            beside: None,
            beside_shown: None,
            planner_failed: None,
            embedded: false,
            planner_pointer: None,
            product_menu: false,
            tool_menu: false,
            compact_panel: None,
            ribbon_folded: false,
            ribbon_open: None,
            edition: Edition::Studio,
            products: Edition::Studio.products(),
            beside_products: Default::default(),
            ribbon_tab: 0,
            ribbon_before_sketch: None,
            dev: None,
        }
    }

    /// A dev build: keeps its open projects in `path` and, without a file of its own to open,
    /// opens the ones kept there by the build before.
    pub fn with_dev_session(mut self, path: PathBuf, label: Option<String>) -> Self {
        // Use the same UI language across dev restarts, even with older preferences.
        // An explicit --language is applied afterwards for translation checks.
        self.prefs.language = Language::English;
        let mut dev = DevSession { path, written: String::new(), to_open: Vec::new(), tab: None, opened: Vec::new(), label };
        if self.app.pending_open.is_none() {
            if let Ok(text) = std::fs::read_to_string(&dev.path) {
                let (mut files, tab) = DevSession::parse(&text);
                files.retain(|f| f.exists());
                if !files.is_empty() {
                    self.app.pending_open = Some(files.remove(0));
                    dev.to_open = files;
                    dev.tab = Some(tab);
                    dev.written = text;
                }
            }
        }
        self.dev = Some(dev);
        self
    }

    /// Project `id`: the one shown or a parked one.
    fn project_app(&self, id: u64) -> &App {
        if id == self.project {
            return &self.app;
        }
        self.parked.iter().find(|(p, _)| *p == id).map_or(&self.app, |(_, a)| a)
    }

    /// Writes the open projects of a dev build to its session file when they changed, once the
    /// files of the start are all open.
    fn keep_dev_session(&mut self) {
        let Some(dev) = &self.dev else { return };
        if !dev.to_open.is_empty() || self.app.pending_open.is_some() {
            return;
        }
        let open: Vec<(u64, &PathBuf)> = self
            .tabs
            .iter()
            .filter(|&&id| self.project_app(id).busy())
            .filter_map(|&id| dev.opened.iter().find(|(p, _)| *p == id).map(|(_, f)| (id, f)))
            .collect();
        let tab = open.iter().position(|(id, _)| *id == self.project).unwrap_or(0);
        let mut text = format!("tab {tab}\n");
        for (_, f) in &open {
            text += &format!("{}\n", std::path::absolute(f).unwrap_or_else(|_| f.to_path_buf()).display());
        }
        if text != dev.written {
            let path = dev.path.clone();
            if let Err(e) = std::fs::write(&path, &text) {
                eprintln!("dev session {}: {e}", path.display());
            }
            if let Some(dev) = &mut self.dev {
                dev.written = text;
            }
        }
    }

    /// A phone or a narrow window: see [`COMPACT_WIDTH`].
    fn compact(&self) -> bool {
        self.width <= COMPACT_WIDTH
    }

    /// The height of the status bar in a window of `width`: the Modeller's snaps and angles take
    /// a line of their own where they would push the message and the version off the first.
    pub(crate) fn status_height(&self, width: f32) -> f32 {
        let line = openaec_ui::design::shell::STATUSBAR;
        if self.product() == Product::Modeller && width > COMPACT_WIDTH && width < STATUS_ONE_LINE { 2.0 * line } else { line }
    }

    /// Whether the side panel shows: from the preferences, or in the compact layout the one panel
    /// that takes the place of the 3D view.
    fn panel_shown(&self, side: Side) -> bool {
        match (self.compact(), side) {
            (true, side) => self.compact_panel == Some(side),
            (false, Side::Left) => self.prefs.left,
            (false, Side::Right) => self.prefs.right,
        }
    }

    fn look(&self) -> Look {
        Look::new(self.prefs.theme(), self.prefs.workspace(), self.prefs.statusbar()).with_text_size(self.prefs.text_size())
    }

    /// The width of the left panel: the lists of the Validator, Take-off and the Collaborator need
    /// more than the explorer's tree.
    fn left_width(&self) -> f32 {
        if self.product().of_the_validator() { self.prefs.left_width.max(340.0) } else { self.prefs.left_width }
    }

    /// The width of the right panel: a part of the Validator's panel shown in it needs as much
    /// there as in the left one.
    fn right_width(&self) -> f32 {
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if self.product() == Product::Validator && self.app.collab.beside.is_some() {
            return self.prefs.right_width.max(340.0);
        }
        self.prefs.right_width
    }

    fn l(&self) -> Language {
        self.prefs.language
    }

    fn save_prefs(&self) {
        if let Some(path) = &self.prefs_path {
            if let Err(e) = self.prefs.save(path) {
                eprintln!("preferences: {e}");
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(text) = self.to_keep() {
            crate::host::keep(text);
        }
    }

    /// Puts a file at the top of the recent files.
    pub fn remember(&mut self, path: PathBuf) {
        self.prefs.recent.retain(|p| p != &path);
        self.prefs.recent.insert(0, path);
        self.prefs.recent.truncate(RECENT);
        self.save_prefs();
    }
}

/// Starts the viewer in its window: the shell around `studio`, with the shared fonts and no
/// system title bar (the shell draws its own).
/// `antialiasing`: smooth the overlay's shapes (the view cube, measurements, gizmos) with MSAA.
pub fn run(studio: Studio, icon: Option<iced::window::Icon>, antialiasing: bool) -> iced::Result {
    fonts::install_fallback();
    // the installer reports updates; the app only shows them, and not in managed mode
    #[cfg(not(target_arch = "wasm32"))]
    let studio = Studio { update: if crate::managed::managed() { None } else { upd::check_installed(studio.edition.app_id(), VERSION) }, ..studio };
    // a window to capture with no file to wait for: captured after a moment
    let first = if studio.app.pending_open.is_none() { studio.app.shot_after_delay().map(Msg::App) } else { Task::none() };
    let window = iced::window::Settings {
        size: iced::Size::new(1280.0, 800.0),
        min_size: Some(iced::Size::new(960.0, 600.0)),
        decorations: false,
        // A dedicated MCP instance can exercise the GUI without taking focus.
        visible: std::env::var_os("O3V_MCP_BACKGROUND").is_none(),
        exit_on_close_request: false,
        icon,
        ..Default::default()
    };
    let settings = iced::Settings {
        fonts: [crate::INTER_REGULAR, crate::INTER_SEMIBOLD].into_iter().chain(fonts::FILES.iter().copied()).map(std::borrow::Cow::Borrowed).collect(),
        default_font: fonts::BODY,
        antialiasing,
        ..Default::default()
    };
    // a page has one window; on the desktop a part of the Validator can have a second one, so
    // there the app opens its main window itself
    #[cfg(target_arch = "wasm32")]
    {
        let initial = std::sync::Mutex::new(Some((studio, first)));
        iced::application(move || initial.lock().unwrap_or_else(|e| e.into_inner()).take().expect("the application boots once"), Studio::update_with_frame, Studio::view)
            .title(Studio::title)
            .subscription(Studio::subscription)
            .theme(|s: &Studio| s.prefs.theme().iced())
            .scale_factor(|s: &Studio| s.prefs.scale() as f32)
            .settings(settings)
            .window(window)
            .run()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let studio = Studio { windows: true, window_icon: window.icon.clone(), ..studio };
        let initial = std::sync::Mutex::new(Some((studio, first, window)));
        let boot = move || {
            let (mut studio, first, window) = initial.lock().unwrap_or_else(|e| e.into_inner()).take().expect("the application boots once");
            let (id, opened) = iced::window::open(window);
            studio.main_window = Some(id);
            (studio, opened.then(|_| Task::none()).chain(first))
        };
        iced::daemon(boot, Studio::update_with_frame, Studio::view_in)
            .title(Studio::title_in)
            .subscription(Studio::subscription)
            .theme(|s: &Studio, _: iced::window::Id| s.prefs.theme().iced())
            .scale_factor(|s: &Studio, _: iced::window::Id| s.prefs.scale() as f32)
            .settings(settings)
            .run()
    }
}
