//! The messages of the page that is open: what the longer messages of [`Studio::update`] do.

use super::*;

impl Studio {
    pub(super) fn on_app(&mut self, message: Message) -> Task<Msg> {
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
        let kept = (self.app.grid_heads_hidden, self.app.grid_dims, self.app.levels_3d, self.app.ambient, self.app.front_cut, self.app.zero_cube_new);
        if kept != (self.prefs.grid_heads_hidden, self.prefs.grid_dims, self.prefs.levels_3d, self.prefs.ambient, self.prefs.front_cut, self.prefs.zero_cube) {
            (self.prefs.grid_heads_hidden, self.prefs.grid_dims, self.prefs.levels_3d, self.prefs.ambient, self.prefs.front_cut, self.prefs.zero_cube) = kept;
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
        self.app.modeller.fitting_words = [self.l().text("Bocht", "Bend"), self.l().text("T-stuk", "Tee"), self.l().text("Verloop", "Transition"), self.l().text("Eindkap", "Cap"), self.l().text("Koppeling", "Coupling")];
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
        task
    }
}
