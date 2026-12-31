use crate::app::ext::*;
use super::*;
use openaec_ui::iced::widget::column;

/// The view under its tabs, for who asks where it lies.
pub(crate) const WORKSPACE: iced::widget::Id = iced::widget::Id::new("workspace");

impl Studio {
    pub fn view(&self) -> Element<'_, Msg> {
        crate::frame_log::time(crate::frame_log::Phase::View, String::new, || self.view_now())
    }

    fn view_now(&self) -> Element<'_, Msg> {
        crate::app::set_ui_language(self.l());
        suite_app::pen::set_thin(self.app.thin_lines);
        let look = self.look();
        let l = self.l();
        let c = look.color;
        // embedded in a page that has its own interface: the view alone
        if self.embedded {
            let view: Element<'_, Msg> = if self.app.model.is_some() { self.app.workspace_view(palette(look), l).map(Msg::App) } else { Space::new().width(Length::Fill).height(Length::Fill).into() };
            return container(view).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(c.workspace.into()), ..Default::default() }).into();
        }
        // the ribbon's tabs are the product's
        let tabs: Vec<&str> = self.ribbon_pages().iter().map(|p| self.ribbon_label(*p)).collect();
        let (status_line, status_full) = self.status_line();
        let mut left = vec![status_line];
        let selected = self.app.sel.len() + self.app.structural.selected.len();
        if selected > 0 {
            left.push(format!("{selected} {}", l.text("geselecteerd", "selected")));
        }
        let compact = self.compact();
        // the platform's page brings its own tools: no ribbon of the app over it
        let folded = (compact && self.ribbon_folded) || self.page_is_interface();
        let ribbon: Element<'_, Msg> = if folded { Space::new().into() } else { self.kept(move || self.ribbon(look)) };
        // a phone has no room for the version, and the web app has no remote control
        let status: Element<'_, Msg> = if compact { w::status_bar(look, vec![one_line(&left.join(" · "), self.width)], Vec::new()) } else { {
            let bar = w::status_bar(look, left, vec![format!("{} {SHOWN_VERSION}", self.edition.name())]);
            // a message cut to one line says all of it when the pointer rests on it
            let bar = match status_full {
                Some(full) => iced::widget::tooltip(bar, iced::widget::container(iced::widget::text(full).size(look.text.label).font(fonts::BODY).color(look.color.text)).padding([4, 8]).max_width(560).style(move |_| w::panel_style(look)), iced::widget::tooltip::Position::Top).gap(4).into(),
                None => bar,
            };
            if self.status_height(self.width) > openaec_ui::design::shell::STATUSBAR {
                // (narrower still, the wheel brings the last ones into view)
                let hidden = iced::widget::scrollable::Direction::Horizontal(iced::widget::scrollable::Scrollbar::hidden());
                let snaps = container(iced::widget::scrollable(self.snap_switches(look)).direction(hidden)).width(Length::Fill).style(move |_| container::Style { background: Some(c.statusbar.into()), ..Default::default() });
                column![row![bar, self.mcp_lamp(look)], snaps].into()
            } else {
                row![bar, self.snap_switches(look), self.mcp_lamp(look)].into()
            }
        } };
        let screen = column![
            self.title_bar(look),
            self.ribbon_tab_row(look, &tabs, folded),
            // Bestand takes the place of the ribbon and the documents until it closes
            if self.backstage {
                self.backstage_view(look)
            } else if self.beside_url().is_some() && self.frame_url().is_none() {
                // a tool beside a product the app draws: the product has the left half, the
                // tool's frame lies over the right half
                let room = container(w::empty_state(look, large("project.folder"), self.beside().map_or("", Product::full_name), l.text("Deze tool opent hier in een webframe.", "This tool opens here in a web frame."), None)).width(Length::FillPortion(1)).height(Length::Fill);
                column![ribbon, row![container(self.document_area(look)).width(Length::FillPortion(1)).height(Length::Fill), room]].into()
            } else {
                column![ribbon, self.document_area(look)].into()
            },
            status,
        ]
        .height(Length::Fill);
        // the Validator's advanced checks and clash tests: a pop-up of the panel, over the whole window
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        let advanced = self.dialog.is_none() && self.product().of_the_validator() && (self.app.collab.show_advanced || self.app.collab.show_clash_advanced);
        #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
        let advanced = false;
        let mut layers = vec![focus::inert(container(screen).style(move |_| container::Style { background: Some(c.frame.into()), ..Default::default() }), self.dialog.is_some() || advanced)];
        if let Some(dialog) = self.dialog {
            layers.push(mouse_area(w::overlay(look, self.dialog_card(look, dialog))).into());
        }
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if advanced {
            let card = if self.app.collab.show_clash_advanced { self.app.clash_advanced(look, l, small("window.close")) } else { self.app.check_advanced(look, l, small("window.close")) };
            layers.push(mouse_area(w::overlay(look, card.map(Msg::App))).into());
        }
        // the window has no system frame (the shell draws the title bar), so its edges resize it here
        crate::resize_frame::resize_frame(iced::widget::Stack::with_children(layers), !self.maximized && cfg!(not(target_arch = "wasm32")), Msg::ResizeEdge)
    }

    /// The tabs of the ribbon, which can be dragged into another order, and at the right the fields
    /// of work the Modeller's ribbon is set for.
    fn ribbon_tab_row<'a>(&'a self, look: Look, names: &[&'a str], folded: bool) -> Element<'a, Msg> {
        let l = self.l();
        let c = look.color;
        let tabs = w::ribbon_tabs(look, l.text("Bestand", "File"), Some(Msg::Backstage(!self.backstage)), names, if folded { usize::MAX } else { self.ribbon_tab.min(names.len() - 1) }, Msg::RibbonTab);
        if self.compact() {
            return tabs;
        }
        let tabs = super::reorder::reorder(tabs, super::reorder::Items { count: names.len(), first: 1, step: 1 }, c.accent, Msg::RibbonTabMove);
        // (in a narrow window they are on the Ribbon page of the settings)
        if self.product() != Product::Modeller || self.width < 1000.0 {
            return tabs;
        }
        let checks = container(self.discipline_checks(look, true)).height(openaec_ui::design::tokens::shell::RIBBON_TABS).align_y(iced::Alignment::Center).padding([0, 10]).style(move |_| container::Style { background: Some(c.panel.into()), ..Default::default() });
        row![tabs, checks].into()
    }

    /// A check mark for every field of work, and one for all of them.
    fn discipline_checks(&self, look: Look, in_row: bool) -> Element<'_, Msg> {
        let l = self.l();
        let every = Discipline::ALL.iter().all(|d| self.discipline_on(*d));
        let mut checks: Vec<Element<'_, Msg>> = Discipline::ALL.iter().map(|&d| w::checkbox(look, d.label(l), self.discipline_on(d), Some(move |on| Msg::Discipline(Some(d), on)))).collect();
        checks.push(w::checkbox(look, l.text("Alles", "All"), every, Some(|on| Msg::Discipline(None, on))));
        if in_row { row(checks).spacing(12).align_y(iced::Alignment::Center).into() } else { column(checks).spacing(8).into() }
    }

    /// The snaps of the Modeller at the right of the status bar, each a switch: on in the accent
    /// colour. Nothing in the other products.
    fn snap_switches(&self, look: Look) -> Element<'_, Msg> {
        use crate::app::modeller::snaps::Snap;
        if self.product() != Product::Modeller {
            return Space::new().into();
        }
        let l = self.l();
        let c = look.color;
        let mut line = iced::widget::Row::new().spacing(2).align_y(iced::Alignment::Center);
        line = line.push(iced::widget::text("SNAP").size(look.text.label).font(fonts::MONO).color(c.statusbar_text));
        // F3: the snaps of objects, all at once
        {
            let on = self.app.modeller.snaps_saved.is_none();
            let master = status_switch(look, l.text("Alle (F3)", "All (F3)"), l.text("Alle snaps", "All snaps"), on, Message::SnapsMaster);
            line = line.push(w::with_tooltip(look, master, l.text("Zet de snaps van objecten (einden, midden, stramien, lijnen, kruisingen) allemaal uit of weer aan", "Puts the snaps of objects (ends, middles, grid, lines, crossings) all off, or back on"), Some("F3")));
        }
        for snap in Snap::ALL {
            let on = self.app.modeller.snaps.is(snap);
            let switch = status_switch(look, snap.label(l), snap.label(l), on, Message::SnapToggle(snap));
            let key = match snap {
                Snap::Ortho => Some("F8"),
                Snap::Polar => Some("F10"),
                _ => None,
            };
            line = line.push(w::with_tooltip(look, switch, snap.tip(l), key));
        }
        line = line.push(self.angle_controls(look));
        let cell = column![
            w::divider(look),
            container(line.spacing(6))
                .height(openaec_ui::design::tokens::shell::STATUSBAR - 1.0)
                .padding([0, 10])
                .align_y(iced::alignment::Vertical::Center)
                .style(move |_| container::Style { background: Some(c.statusbar.into()), ..Default::default() }),
        ]
        .width(Length::Shrink);
        cell.into()
    }

    /// The angle settings of drawing, after the snaps: the steps a line is held to (90, 45, 30,
    /// 15 or a typed one), whether they count from the x axis or from the last segment, and the
    /// switch that puts every snap off for the next click (F3).
    fn angle_controls(&self, look: Look) -> Element<'_, Msg> {
        use iced::widget::{text, text_input};
        let l = self.l();
        let c = look.color;
        let settings = self.app.modeller.angles;
        let mut line = iced::widget::Row::new().spacing(2).align_y(iced::Alignment::Center);
        line = line.push(text(l.text("HOEK", "ANGLE")).size(look.text.label).font(fonts::MONO).color(c.statusbar_text));
        for step in crate::app::modeller::snaps::AngleSettings::PRESETS {
            let on = settings.step == step && self.app.modeller.angle_text.is_none();
            let label = format!("{step}°");
            let button = status_switch(look, &label, &label, on, Message::AngleStep(step));
            line = line.push(w::with_tooltip(look, button, l.text("Hoekstap voor Ortho en Shift: de lijn blijft op veelvouden hiervan", "Angle step for Ortho and Shift: the line stays on multiples of it"), None));
        }
        let shown = self.app.modeller.angle_text.clone().unwrap_or_else(|| if crate::app::modeller::snaps::AngleSettings::PRESETS.contains(&settings.step) { String::new() } else { format!("{}", settings.step) });
        let field = text_input("°", &shown)
            .size(look.text.label)
            .padding([1, 4])
            .width(44)
            .on_input(|t| Msg::App(Message::AngleStepText(t)));
        let field = openaec_ui::design::a11y::node(field, openaec_ui::design::a11y::Node::new(openaec_ui::design::a11y::Role::TextField, l.text("Eigen hoekstap", "Own angle step")).value(shown.clone()));
        line = line.push(w::with_tooltip(look, field, l.text("Een eigen hoekstap in graden", "A step of your own, in degrees"), None));
        let from_label = if settings.from_last { l.text("t.o.v. laatste", "from last") } else { l.text("t.o.v. x-as", "from x axis") };
        let from = status_switch(look, from_label, from_label, settings.from_last, Message::AngleFromLast);
        line = line.push(w::with_tooltip(look, from, l.text("De hoeken tellen vanaf de x-as of vanaf het laatste lijnstuk", "Angles count from the x axis or from the last segment"), None));
        let off = self.app.modeller.snaps_off_once;
        let once = status_switch(look, l.text("Volgende klik vrij", "Next click free"), l.text("Volgende klik zonder snaps", "Next click without snaps"), off, Message::SnapsOffOnce);
        line = line.push(w::with_tooltip(look, once, l.text("Alle snaps uit voor de volgende klik; Shift houdt de lijn op de hoekstap, F8 zet Ortho aan of uit, F10 de polaire volgrichting", "Every snap off for the next click; Shift holds the line on the angle step, F8 switches Ortho on or off, F10 polar tracking"), Some("F4")));
        line.into()
    }

    /// The lamp at the right of the status bar: grey when remote control is off, amber when the
    /// MCP server can connect, green while it is connected.
    fn mcp_lamp(&self, look: Look) -> Element<'_, Msg> {
        use crate::remote::{link_status, LinkStatus};
        let l = self.l();
        let c = look.color;
        let status = if self.app.remote.enabled { link_status() } else { LinkStatus::Off };
        #[cfg(not(target_arch = "wasm32"))]
        let status = if self.agents.settings.allow { status } else { LinkStatus::Off };
        let (color, label, tip) = match status {
            LinkStatus::Connected => (iced::Color::from_rgb8(0x2e, 0xa0, 0x43), l.text("MCP verbonden", "MCP connected"), l.text("Een AI-agent is verbonden via suite-cli", "An AI agent is connected through suite-cli")),
            LinkStatus::Ready => (iced::Color::from_rgb8(0xd2, 0x99, 0x22), l.text("MCP beschikbaar", "MCP available"), l.text("Klaar voor een AI-agent via suite-cli", "Ready for an AI agent through suite-cli")),
            LinkStatus::Off => (c.statusbar_text, l.text("MCP uit", "MCP off"), l.text("AI-agents mogen deze app niet gebruiken: zie Instellingen, Verbinden met AI (of gestart met --no-remote of O3V_REMOTE=0)", "AI agents may not use this app: see Settings, Connect with AI (or started with --no-remote or O3V_REMOTE=0)")),
        };
        let dot = container(Space::new().width(8).height(8)).style(move |_| container::Style {
            background: Some(color.into()),
            border: iced::Border { radius: 4.0.into(), ..Default::default() },
            ..Default::default()
        });
        let line = row![dot, iced::widget::text(label).size(look.text.label).font(fonts::MONO).color(c.statusbar_text)].spacing(6).align_y(iced::Alignment::Center);
        let cell = column![
            w::divider(look),
            container(line)
                .height(openaec_ui::design::tokens::shell::STATUSBAR - 1.0)
                .padding([0, 10])
                .align_y(iced::alignment::Vertical::Center)
                .style(move |_| container::Style { background: Some(c.statusbar.into()), ..Default::default() }),
        ]
        .width(Length::Shrink);
        w::with_tooltip(look, cell.into(), tip, None)
    }

    /// The look of the title bar: black in every theme, with what stands on it as the dark theme
    /// (with high contrast: the dark one of those) draws it.
    pub(super) fn on_black(look: Look) -> Look {
        let dark = if look.high_contrast() { ThemeId::HighContrastDark } else { ThemeId::Dark };
        let mut black = Look::from(dark).with_text_size(look.text_size);
        black.color.frame = iced::Color::BLACK;
        black
    }

    fn title_bar(&self, look: Look) -> Element<'_, Msg> {
        let look = Self::on_black(look);
        let _timing = crate::frame_log::canvas("title_bar");
        // the Modeller changes the model, so taking a step back or forth is at hand there
        let modelling = self.product() == Product::Modeller;
        let ids: &[&str] = if self.product() == Product::Viewer { &["file.open"] } else if modelling { &["file.new", "file.open", "file.save", "edit.undo", "edit.redo"] } else { &["file.new", "file.open", "file.save"] };
        let mut quick = vec![cm::button(look, &self.command("view.3d"), K::Quiet, D::Compact)];
        quick.extend(ids.iter().map(|id| cm::icon_button(look, &self.command(id), 28.0)));
        let mut extra = Vec::new();
        if let Some(available) = &self.update {
            extra.push(container(upd::notice(look, available, Msg::Update)).padding([0, 8]).into());
        }
        if self.compact() {
            // the panels have no room beside the 3D view: these buttons swap them in and out
            extra.push(cm::icon_button(look, &self.command("view.left"), 28.0));
            extra.push(cm::icon_button(look, &self.command("view.right"), 28.0));
        }
        // the products, at the top right
        if self.products.len() > 1 {
            extra.push(self.product_switch(look));
        }
        // feedback on the app, from the desktop app (it sends it itself)
        #[cfg(not(target_arch = "wasm32"))]
        extra.push(w::button(look, self.l().text("Feedback", "Feedback"), K::Quiet, D::Compact, Some(small("ui.feedback")), Some(Msg::Dialog(Some(Dialog::Feedback)))));
        extra.push(cm::icon_button(look, &self.command("app.settings"), 28.0));
        let name = self.title();
        #[cfg(not(target_arch = "wasm32"))]
        {
            let window = WindowActions { drag: Msg::TitlePress, minimize: Msg::Minimize, maximize: Msg::Maximize, close: Msg::CloseWindow, maximized: self.maximized };
            let icons = WindowIcons { minimize: small("window.minimize"), maximize: small("window.maximize"), restore: small("window.restore"), close: small("window.close") };
            ch::title_bar_in(look, name, quick, extra, window, icons, self.l())
        }
        // in the browser the page is the window: no drag area and no window buttons
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (WindowActions::<Msg>::clone, WindowIcons::clone);
            let c = look.color;
            // a phone has no room for the file name next to the buttons (the status bar has it)
            let name: Element<'_, Msg> = if self.compact() { Space::new().width(Length::Fill).into() } else { container(w::body(look, name)).width(Length::Fill).center_x(Length::Fill).into() };
            container(row(quick).spacing(2).push(name).extend(extra).spacing(2).padding([0, 4]).align_y(iced::Alignment::Center))
                .height(32)
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(c.frame.into()), ..Default::default() })
                .into()
        }
    }

    /// The switch between the products of this build: one list to choose from, with the product
    /// shown on it. A row of a tab per product took too much of the title bar as products came.
    fn product_switch(&self, look: Look) -> Element<'_, Msg> {
        use openaec_ui::design::a11y::{self, Node, Role};
        let shown = self.product();
        // its menu opens over the workspace, where a web frame would cover it: the shell hears
        // when it opens and closes, and hides the frame meanwhile
        let list = self.tool_list(look, shown);
        // what the list is, said before it
        let name = iced::widget::text(self.l().text("Actieve tool", "Active tool")).size(look.text.label).color(look.color.text_secondary);
        // the tool beside it: a web tool in the right half of the workspace
        let choices = self.beside_choices();
        if choices.len() < 2 {
            return iced::widget::row![name, list].spacing(6).align_y(iced::Alignment::Center).into();
        }
        let beside = super::products::Beside(self.beside());
        let other = a11y::node(container(w::select_telling(look, choices, Some(beside), |b: super::products::Beside| Msg::Beside(b.0), D::Compact, Some((Msg::ProductMenu(true), Msg::ProductMenu(false))))).width(112), Node::new(Role::ComboBox, self.l().text("Ernaast", "Beside")));
        let beside_name = iced::widget::text(self.l().text("Ernaast", "Beside")).size(look.text.label).color(look.color.text_secondary);
        iced::widget::row![name, list, beside_name, other].spacing(6).align_y(iced::Alignment::Center).into()
    }

    /// The product shown, as a field that opens the list of tools: in sections, by who works
    /// with them or what for.
    fn tool_list(&self, look: Look, shown: Product) -> Element<'_, Msg> {
        use crate::product::Section;
        use openaec_ui::design::a11y::{self, Node, Role};
        let (l, c, open) = (self.l(), look.color, self.tool_menu);
        let small_text = look.text.body;
        let face = row![
            iced::widget::text(shown.label()).size(small_text).color(c.text).width(Length::Fill),
            iced::widget::text(if open { "▴" } else { "▾" }).size(small_text).color(c.text_secondary),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let field = iced::widget::button(face).width(132).padding([3, 8]).on_press(Msg::ToolMenu(!open)).style(move |_, status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
            iced::widget::button::Style {
                background: Some(c.field.into()),
                text_color: c.text,
                border: iced::Border { color: if open { c.focus } else if hovered { c.text } else { c.border_strong }, width: 1.0, radius: 4.0.into() },
                ..Default::default()
            }
        });
        let mut list = column![].spacing(1);
        for section in Section::ALL.into_iter().filter(|_| open) {
            let tools: Vec<Product> = self.products.iter().copied().filter(|p| p.section() == section).collect();
            if tools.is_empty() {
                continue;
            }
            list = list.push(container(w::mono_label(look, section.label(l))).padding(iced::Padding { top: 8.0, bottom: 2.0, left: 8.0, right: 8.0 }));
            for tool in tools {
                let row = iced::widget::button(iced::widget::text(tool.label()).size(small_text))
                    .width(Length::Fill)
                    .padding([4, 8])
                    .style(move |_, status| if tool == shown { palette(look).ribbon_button(true, status) } else { palette(look).row_button(status) })
                    .on_press(Msg::Product(tool));
                list = list.push(a11y::node(row, Node::new(Role::MenuItem, tool.label()).selected(tool == shown)));
            }
        }
        // as high as it is; it scrolls only when the window has no room for it
        let menu = container(iced::widget::scrollable(container(list).padding(iced::Padding { top: 0.0, bottom: 6.0, left: 4.0, right: 4.0 }))).width(210).max_height((self.height - 60.0).max(160.0)).style(move |_| container::Style {
            background: Some(c.raised.into()),
            border: iced::Border { color: c.border_strong, width: 1.0, radius: 6.0.into() },
            shadow: iced::Shadow { color: iced::Color { a: 0.18, ..iced::Color::BLACK }, offset: iced::Vector::new(0.0, 3.0), blur_radius: 10.0 },
            ..Default::default()
        });
        // (named round the list, with its choices, for who works the window without seeing it)
        let list = openaec_ui::widgets::popover(field.into(), menu.into(), open, Msg::ToolMenu(false));
        a11y::menu::attach(list, shown.label().to_string(), None, self.products.clone(), Some(shown), std::rc::Rc::new(Msg::Product))
    }

    /// The groups of the ribbon tab shown, each its label and its parts, before the user's
    /// choice of which to show.
    pub(super) fn ribbon_groups(&self) -> Vec<(&'static str, Vec<RibbonPart>)> {
        self.ribbon_groups_of(self.ribbon_page())
    }

    /// What a ribbon tab is called.
    fn ribbon_label(&self, page: RibbonPage) -> &'static str {
        #[cfg(not(target_arch = "wasm32"))]
        if let RibbonPage::Plugin(id) = page {
            return self.plugin_label(id);
        }
        page.label(self.l())
    }

    /// The groups of a ribbon tab: the tools of the extension it belongs to.
    pub(super) fn ribbon_groups_of(&self, page: RibbonPage) -> Vec<(&'static str, Vec<RibbonPart>)> {
        let l = self.l();
        // a group is its label and its parts: a large button, or a column of small ones
        let large = |id: &'static str| RibbonPart::Large(id);
        let smalls = |ids: &[&'static str]| RibbonPart::Smalls(ids.to_vec());
        // what a group has besides its main tools: one button with a list
        let other = |key: &'static str, ids: &[&'static str]| RibbonPart::Menu(RibbonMenu { key, label: l.text("Overig ▾", "Other ▾"), icon: "object.add", ids: ids.to_vec() });
        // joining elements is one tool for every kind of element: steel, walls, ducts and pipes. A
        // connection is one element, and what this lists are its kinds.
        let connection = || {
            let ids = vec![
                "model.connector", "model.connect-frame", "model.butt", "model.mitre", "model.butt-profile", "model.cut", "model.apart", "model.join-again", "model.end-plate", "model.fin-plate", "model.splice", "model.base-plate", "model.join-planes", "model.keep-flush", "model.walls-through",
                "model.walls-mitre",
            ];
            (l.text("Verbinding", "Connection"), vec![RibbonPart::Menu(RibbonMenu { key: "connection", label: l.text("Verbinding ▾", "Connection ▾"), icon: "grid.end-couple", ids })])
        };
        // One tab: the main command of a group large, the rest small in columns of three
        let tools: Vec<&str> = Tool::ALL.iter().map(|t| Self::tool_id(*t)).collect();
        let (first_tools, more_tools) = tools.split_at(3.min(tools.len()));
        // the Viewer's tools, also the View tab of the Modeller and the Validator
        let view_groups = || {
            let mut measure = vec![smalls(first_tools)];
            for column in more_tools.chunks(3) {
                measure.push(smalls(column));
            }
            measure.push(smalls(&["measure.clear", "measure.clear-saved"]));
            vec![
                (l.text("Weergave", "Display"), vec![smalls(&["view.solid", "view.rendered", "view.edges"]), smalls(&["view.wireframe", "view.hidden"]), smalls(&["view.shadows", "view.sun", "view.thin-lines"]), smalls(&["view.looks"])]),
                (l.text("Tonen", "Show"), vec![smalls(&["view.grid", "view.grid-lines", "view.grid-dims"]), smalls(&["view.levels-3d", "view.views-3d", "view.flip-up"]), smalls(&["view.gizmo"]), smalls(&["view.crop", "view.crop-region"])]),
                (l.text("Zichtbaar", "Visible"), vec![large("view.models")]),
                ("IFC", vec![large("view.ifc")]),
                (l.text("Camera", "Camera"), vec![large("view.3d"), large("view.tile"), large("camera.fit"), smalls(&["camera.iso", "camera.top", "camera.front"]), smalls(&["camera.right", "camera.perspective", "camera.ortho"])]),
                (l.text("Selectie", "Selection"), vec![smalls(&["object.hide", "object.isolate", "object.show-all"]), smalls(&["object.reveal-hidden", "object.unhide"]), smalls(&["selection.layer", "selection.instances", "selection.instances-view"]), smalls(&["frames.select", "frames.take-over"])]),
                // (the section that is drawn as a view first: two clicks in the plan or the model)
                (l.text("Doorsnede", "Section"), vec![large("annotate.section"), large("section.box"), large("section.plane"), smalls(&["section.flip", "section.selection", "section.fill"]), smalls(&["section.reset"])]),
                (l.text("Meten", "Measure"), measure),
                (l.text("Extra", "More"), vec![large("view.explode"), smalls(&["view.left", "view.right"])]),
            ]
        };
        // what is done with what is selected, at the right of a modelling tab: selecting, the
        // changes, the tools of two lines and the offset (on the plan shown), and grouping
        let modify = |grouping: bool| {
            let mut parts = vec![large("model.select"), large("model.edit"), smalls(&["model.move", "model.copy"]), smalls(&["model.rotate", "model.mirror"]), smalls(&["model.align", "edit.offset"]), smalls(&["edit.trim", "edit.extend"]), smalls(&["model.array", "model.array-radial"]), smalls(&["model.scale", "model.split", "model.match-type"])];
            if grouping {
                parts.push(smalls(&["model.group", "model.ungroup"]));
            }
            parts.push(large("model.delete"));
            (l.text("Wijzigen", "Modify"), parts)
        };
        let groups: Vec<(&'static str, Vec<RibbonPart>)> = match page {
            RibbonPage::Home => {
                let mut groups = vec![(l.text("Bestand", "File"), vec![large("file.new"), large("file.open"), smalls(&["file.open-folder", "file.add", "file.save-as"])])];
                #[cfg(target_arch = "wasm32")]
                if crate::host::renders() {
                    groups[0].1.push(large("file.render-blender"));
                }
                // a simulation file: its fields and time steps beside the file
                if self.app.shown_fields().is_some() {
                    groups.push((l.text("Velden", "Fields"), vec![smalls(&["field.next", "field.previous"]), smalls(&["field.step-next", "field.step-previous"])]));
                }
                // a model with sheets (a Revit model's): the series exported or printed at once
                if !self.app.exportable_sheets().is_empty() {
                    groups.push((l.text("Bladen", "Sheets"), vec![large("sheets.export")]));
                }
                groups.extend(view_groups());
                groups.push((l.text("Visualisatie", "Visualisation"), vec![smalls(&["file.render", "file.build-film"]), smalls(&["agents.show", "agents.play", "agents.film"])]));
                groups
            }
            RibbonPage::View => view_groups(),
            // what is built, in the order of the five base elements: planar (wall, slab), linear
            // (column, beam), system, point; then the openings in walls, the connection that joins
            // two selected elements, and changes. New, open and save are on the File page and in
            // the title bar, as in other BIM modellers.
            RibbonPage::Model => vec![
                (l.text("Vlak", "Planar"), vec![large("model.wall"), large("model.slab"), large("model.roof"), other("planar.more", &["model.ceiling", "model.ceiling-room", "model.ramp", "model.ramp-landings", "model.railing", "model.wall-sweep", "model.wall-reveal", "model.skirting"])]),
                // every other linear element is the same tool with another kind
                (l.text("Lijnvormig", "Linear"), vec![large("model.beam"), large("model.column"), other("linear.more", &["mep.duct", "mep.round-duct", "mep.pipe", "mep.cable-tray"])]),
                // a door and a window are one button, the Frame; the stair is an object too, and so
                // is all that stands at a point
                (
                    l.text("Objecten", "Objects"),
                    vec![
                        large("model.frame"),
                        large("model.stair"),
                        other("objects.more", &["model.point", "mep.appliance", "model.void", "model.recess", "model.cast-in", "studio.quick-frame", "studio.quick-stair", "stair.place", "stair.detail", "stair.export"]),
                    ],
                ),
                // the curtain wall and the building systems its generator makes too
                (
                    l.text("Bouwsysteem", "Building system"),
                    vec![
                        large("model.system"),
                        large("system.timber-frame"),
                        other(
                            "systems.more",
                            &[
                                "system.mass-timber", "system.steel-frame", "system.metal-stud", "system.masonry", "system.precast", "system.sandwich-panel", "system.cladding", "system.window-frame", "system.floor", "system.ceiling", "system.roof",
                                "model.curtain-line", "model.curtain-panel", "model.curtain-member",
                            ],
                        ),
                    ],
                ),
                // piles are linear elements; the zone they are driven in sets their levels
                (l.text("Fundering", "Foundation"), vec![large("model.pile"), other("foundation.more", &["model.zone", "model.assign-zone"])]),
                connection(),
                (l.text("Wapening", "Reinforcement"), vec![large("model.rebar"), large("model.rebar-area"), other("rebar.more", &["model.rebar-stirrups", "model.rebar-extra", "model.rebar-hairpins", "model.rebar-hairpin-area", "model.rebar-cover"])]),
                // what the building is set out on: its grid lines and its levels
                (l.text("Referenties", "Datums"), vec![large("project.grid"), large("project.level"), other("datums.more", &["grid.select-all", "grid.lock", "project.zero-cube", "project.trace"])]),
                (l.text("Nummering", "Numbering"), vec![large("model.number")]),
                modify(true),
            ],
            // drawing in 3D without choosing what it is: a face on the work plane, pushed up to a
            // body, and what is done with what was made
            RibbonPage::Free => vec![
                (l.text("Tekenen", "Draw"), ["free.line", "free.rectangle", "free.circle", "free.arc"].map(large).into()),
                (l.text("Vorm", "Shape"), vec![large("free.push"), large("sketch.finish"), large("sketch.cancel")]),
                (l.text("Groep", "Group"), vec![large("model.group"), large("model.ungroup")]),
                modify(false),
            ],
            // building services, by discipline as other BIM modellers have them: air, water and
            // power. Where two runs of one kind meet, their fitting (a bend, a tee) is a connection
            // made by itself, as a join between beams is.
            RibbonPage::Mep => vec![
                (l.text("Selecteren", "Select"), vec![large("model.select")]),
                (l.text("Ventilatie", "HVAC"), vec![large("mep.duct"), large("mep.round-duct"), smalls(&["mep.supply","mep.return","mep.exhaust"])]),
                (l.text("Leidingen", "Plumbing"), vec![large("mep.pipe"), smalls(&["mep.cold","mep.hot","mep.gas"]), smalls(&["mep.waste","mep.rain","mep.fire-water"])]),
                (l.text("Verwarming","Heating"), vec![smalls(&["mep.heat","mep.heat-return"])]),
                (l.text("Elektra", "Electrical"), vec![large("mep.cable-tray"), smalls(&["mep.power","mep.data"])]),
                (l.text("Toestellen", "Equipment"), vec![large("mep.appliance")]),
                (l.text("Netwerk","Network"), vec![smalls(&["mep.network","mep.open","mep.beside","mep.offset","mep.cap","mep.sleeve"])]),
                (l.text("Berekening","Calculation"), vec![smalls(&["mep.route","mep.colour-flow","mep.colour-speed","mep.colour-friction"]), smalls(&["mep.loss-routes","mep.loss-runs","mep.loss-report","mep.pieces","mep.check"])]),
                connection(),
                modify(true),
            ],
            // the project as its IFCX file has it: the ways to look at it, and saving it
            RibbonPage::Ifcx => vec![
                ("IFCX", crate::app::IfcView::ALL.iter().map(|v| large(v.command())).collect()),
                (l.text("Bestand", "File"), vec![large("file.save-as")]),
            ],
            // what the model is drawn on and in: its levels, its views and sheets, its types
            RibbonPage::Project => vec![
                (l.text("Niveaus", "Levels"), vec![large("project.level"), large("project.trace")]),
                (l.text("Stramien", "Grid"), vec![large("project.grid"), smalls(&["grid.select-all", "grid.lock", "project.zero-cube"])]),
                (l.text("Weergaven", "Views"), vec![large("project.floor-plan"), smalls(&["project.structural-plan", "project.pile-plan", "project.ceiling-plan"]), smalls(&["annotate.section", "project.isometric", "project.empty-view"]), smalls(&["annotate.camera", "project.dependent-view", "project.lap-table"])]),
                (l.text("Tekenbladen", "Sheets"), vec![large("project.sheet"), large("project.register"), smalls(&["project.booklet", "project.booklet-pdf", "sheets.export"])]),
                (l.text("Bibliotheek", "Library"), vec![large("project.library")]),
            ],
            // drawing in the floor plan, section or sheet shown, in the order of a drawing program's
            // first tab: selecting, the lines and shapes that are no model, what is written and
            // measured on the drawing, and changing what is selected
            RibbonPage::Draw => vec![
                (l.text("Selectie", "Selection"), vec![large("model.select"), smalls(&["edit.select-all", "edit.deselect", "edit.find-text"])]),
                (l.text("Klembord", "Clipboard"), vec![large("edit.paste"), smalls(&["edit.cut", "edit.copy"])]),
                (l.text("Tekenen", "Draw"), vec![smalls(&["draw.line", "draw.polyline", "draw.rectangle"]), smalls(&["draw.circle", "draw.arc", "draw.ellipse"]), smalls(&["draw.rectangle-on-side", "draw.circle-across", "draw.circle-through"]), smalls(&["draw.rectangle-from-middle", "draw.l-shape", "draw.spline-control"]), smalls(&["draw.spline", "draw.region"])]),
                (l.text("Tekens", "Signs"), vec![large("sign.leader"), smalls(&["sign.net", "sign.slab", "sign.level"]), smalls(&["sign.section", "sign.callout", "sign.bars"]), smalls(&["sign.pen", "sign.joint", "sign.repeat"]), smalls(&["sign.area", "draw.mask", "sign.cloud"]), smalls(&["sign.coordinate", "sign.slope"])]),
                (l.text("Annoteren", "Annotate"), vec![large("annotate.dimension"), smalls(&["sign.angle", "sign.radius", "sign.arc-length"]), smalls(&["annotate.standard-dimensions", "annotate.text", "annotate.level"]), smalls(&["annotate.label", "annotate.label-all"]), large("annotate.component"), large("annotate.image"), large("annotate.underlay"), large("schedule.own")]),
                (l.text("Wijzigen", "Modify"), vec![smalls(&["model.move", "model.copy", "model.rotate"]), smalls(&["model.mirror", "model.scale", "model.array"]), smalls(&["model.edit", "model.delete"])]),
                (l.text("Bewerken", "Edit"), vec![smalls(&["edit.trim", "edit.extend", "edit.offset"]), smalls(&["edit.fillet", "edit.chamfer", "edit.explode"]), smalls(&["edit.stretch", "edit.lengthen", "edit.join-lines"]), smalls(&["model.split", "edit.break", "edit.group-lines"])]),
            ],
            // the clouds of the project, how their points show and the meshes made of them
            RibbonPage::Analysis => vec![
                (l.text("Rekenmodellen", "Analysis models"), vec![large("file.open"), smalls(&["file.open-folder", "file.add", "file.save-as"])]),
                (l.text("Snedekrachten", "Internal forces"), vec![smalls(&["analysis.n", "analysis.vy", "analysis.vz"]), smalls(&["analysis.mx", "analysis.my", "analysis.mz"])]),
                (l.text("Resultaten", "Results"), vec![large("analysis.deformed"), large("analysis.reactions"), large("analysis.supports"), smalls(&["analysis.set-next", "analysis.set-previous"])]),
                (l.text("Belastingen", "Loads"), vec![large("analysis.loads"), smalls(&["analysis.case-next", "analysis.case-previous"])]),
                (l.text("Schaal", "Scale"), vec![smalls(&["analysis.larger", "analysis.smaller"])]),
                (l.text("Velden", "Fields"), vec![smalls(&["field.next", "field.previous"]), smalls(&["field.step-next", "field.step-previous"])]),
            ],
            // the four sources of library content
            RibbonPage::Library => vec![(l.text("Bibliotheek", "Library"), vec![large("library.general"), large("library.country"), large("library.company"), large("library.project")]), (l.text("Opruimen", "Clean up"), vec![large("library.purge")])],
            // the project folder, the picked document, and its link with the model
            RibbonPage::Docs => vec![
                (l.text("Projectmap", "Project folder"), vec![large("docs.folder"), smalls(&["docs.refresh", "docs.leave"])]),
                (l.text("Document", "Document"), vec![large("docs.open"), smalls(&["docs.open-outside", "docs.reveal"])]),
                (l.text("Model", "Model"), vec![large("docs.link"), large("docs.save")]),
            ],
            // the place is searched in the GIS tab of the right pane; what is fetched around it is here
            RibbonPage::Gis => vec![
                (l.text("Bestand", "File"), vec![large("file.open"), smalls(&["file.add", "file.save-as"])]),
                (l.text("Kaart", "Map"), vec![large("gis.map"), smalls(&["camera.top", "camera.ortho", "camera.perspective"])]),
                (l.text("Omgeving", "Surroundings"), vec![large("gis.surroundings")]),
                (l.text("Terrein", "Terrain"), vec![large("gis.terrain"), large("gis.points"), large("gis.rain")]),
            ],
            // roads, structures and rail: the pages are there, their tools are still to come
            RibbonPage::Infra | RibbonPage::Civil | RibbonPage::Rail => vec![(l.text("Bestand", "File"), vec![large("file.open"), smalls(&["file.add", "file.save-as"])])],
            // the page itself is the program; the ribbon only loads it again or opens it outside
            RibbonPage::Planner => vec![("Planner", vec![large("planner.reload"), large("planner.browser")])],
            RibbonPage::PdfStudio => vec![("PDF Studio", vec![large("pdf.reload"), large("pdf.browser")])],
            RibbonPage::EnergyStudio => vec![("Energy Studio", vec![large("energy.reload"), large("energy.browser")])],
            RibbonPage::PilePlanStudio => vec![("Pile Plan Studio", vec![large("pileplan.reload"), large("pileplan.browser")])],
            RibbonPage::FemStudio => vec![("FEM Studio", vec![large("fem.reload"), large("fem.browser")])],
            RibbonPage::CalcSheetStudio => vec![("CalcSheet Studio", vec![large("calcsheet.reload"), large("calcsheet.browser")])],
            RibbonPage::CalcStudio => vec![("Calc Studio", vec![large("calc.reload"), large("calc.browser")])],
            RibbonPage::GeoStudio => vec![("Geotechniek Studio", vec![large("geotechnics.reload"), large("geotechnics.browser")])],
            // FM: the models, the readings read in, and the model coloured by them
            // the open sketch: the tools to draw with and trim with, and how it ends
            RibbonPage::Sketch => {
                let mut edit = vec![large("sketch.trace"), large("sketch.trim"), large("sketch.copy")];
                if self.app.modeller.sketch.as_ref().is_some_and(|s| s.stair) {
                    edit.push(large("sketch.path"));
                }
                vec![
                    (l.text("Selecteren", "Select"), vec![large("sketch.pick")]),
                    (l.text("Tekenen", "Draw"), ["sketch.line", "sketch.rectangle", "sketch.circle", "sketch.arc", "sketch.ellipse", "sketch.spline"].map(large).into()),
                    (l.text("Wijzigen", "Modify"), edit),
                    (l.text("Schets", "Sketch"), vec![large("sketch.finish"), large("sketch.cancel")]),
                ]
            }
            // the platform: what looking at a project takes, on one tab
            RibbonPage::Platform => vec![
                (l.text("Bestand", "File"), vec![large("file.open"), smalls(&["file.add"])]),
                (l.text("Camera", "Camera"), vec![large("camera.fit"), smalls(&["camera.iso", "camera.top", "camera.front"])]),
                (l.text("Selectie", "Selection"), vec![smalls(&["object.hide", "object.isolate", "object.show-all"]), smalls(&["object.reveal-hidden", "object.unhide"])]),
                (l.text("Doorsnede", "Section"), vec![large("section.box"), smalls(&["section.plane", "section.reset"])]),
                (l.text("Meten", "Measure"), vec![smalls(first_tools), smalls(&["measure.clear"])]),
            ],
            RibbonPage::Fm => vec![
                (l.text("Bestand", "File"), vec![large("file.open"), smalls(&["file.add", "file.save-as"])]),
                (l.text("Meetwaarden", "Readings"), vec![large("fm.import"), large("fm.colour")]),
            ],
            // the ground under the project: what was investigated
            RibbonPage::Geo => vec![
                (l.text("Bestand", "File"), vec![large("file.open"), smalls(&["file.add", "file.save-as"])]),
                (l.text("Sonderingen", "Soundings"), vec![large("geo.fetch"), large("geo.open")]),
                (l.text("Boringen", "Borings"), vec![large("geo.borings"), large("geo.open-borings")]),
                (l.text("Ondergrond", "Ground"), vec![large("geo.model")]),
            ],
            RibbonPage::Cloud => vec![
                (l.text("Puntenwolken", "Point clouds"), vec![large("file.open"), smalls(&["file.open-folder", "file.add", "file.save-as"]), large("cloud.details")]),
                (l.text("Punten", "Points"), vec![smalls(&["cloud.points-smaller", "cloud.points-larger", "cloud.depth"])]),
                (l.text("Kleur", "Colour"), vec![smalls(&["cloud.color-stored", "cloud.color-elevation"]), smalls(&["cloud.color-intensity", "cloud.color-class"])]),
                (l.text("Doorsnede", "Section"), vec![large("section.box"), large("cloud.drawing-view"), large("cloud.drawing")]),
                (l.text("Punten kiezen", "Pick points"), vec![large("cloud.pick"), smalls(&["cloud.pick-all", "cloud.pick-none", "cloud.delete"]), smalls(&["cloud.thin"])]),
                (l.text("Mesh", "Mesh"), vec![large("cloud.mesh-terrain"), large("cloud.mesh-surface"), large("cloud.mesh-closed"), large("cloud.faces"), smalls(&["cloud.cancel"])]),
                (l.text("Exporteren", "Export"), vec![large("cloud.export-points"), large("cloud.export-mesh"), large("cloud.export-faces")]),
            ],
            // the project's models together, the checks and the clashes; its issues are on the BCF tab
            RibbonPage::Collaborate => vec![
                (l.text("Modellen", "Models"), vec![large("file.open"), smalls(&["file.open-folder", "file.add", "file.save-as"])]),
                (l.text("Controle", "Check"), vec![large("collaborate.check"), smalls(&["collaborate.ids", "collaborate.report", "collaborate.optimize"])]),
                (l.text("Clashes", "Clashes"), vec![large("collaborate.clash")]),
                (l.text("Regelset", "Rule set"), vec![smalls(&["collaborate.rules-open", "collaborate.rules-save"])]),
            ],
            // Take-off's models, and the rule set that keeps its take-offs
            RibbonPage::Takeoff => vec![
                (l.text("Modellen", "Models"), vec![large("file.open"), smalls(&["file.open-folder", "file.add", "file.save-as"])]),
                (l.text("Regelset", "Rule set"), vec![smalls(&["collaborate.rules-open", "collaborate.rules-save"])]),
            ],
            #[cfg(not(target_arch = "wasm32"))]
            RibbonPage::Plugin(id) => self.plugin_groups(id),
            #[cfg(target_arch = "wasm32")]
            RibbonPage::Plugin(_) => Vec::new(),
            // the project's BCF issues: what comes in, what goes out and the issues themselves
            RibbonPage::Bcf => vec![
                (l.text("Issues", "Issues"), vec![large("bcf.issue"), smalls(&["bcf.open", "bcf.save", "bcf.save-selection"])]),
                (l.text("Versie", "Version"), vec![smalls(&["bcf.v21", "bcf.v30"])]),
                (l.text("Versturen", "Send"), vec![large("bcf.send"), smalls(&["bcf.open-only"])]),
                (l.text("Rapport", "Report"), vec![smalls(&["bcf.report", "bcf.pdf"])]),
                (l.text("Server", "Server"), vec![large("bcf.server-sync"), smalls(&["bcf.server-setup", "bcf.server-connect", "bcf.server-off"])]),
            ],
        };
        let mut groups = groups;
        // a floor, roof or zone selected: the way into its sketch, among what is done with it
        if matches!(page, RibbonPage::Model | RibbonPage::Mep) && self.app.modeller.sketch.is_none() && self.app.has_sketch_selection() {
            if let Some((_, parts)) = groups.iter_mut().find(|g| is_modify(g)) {
                parts.insert(2, large("sketch.edit"));
            }
        }
        groups
    }

    fn ribbon(&self, look: Look) -> Element<'static, Msg> {
        let _timing = crate::frame_log::canvas("ribbon");
        // without the groups switched off in the settings
        let mut groups = self.ribbon_groups_shown();
        // drawn to fit the window: where the ribbon is wider, its groups show their small
        // buttons as icons only, from the last group back; narrower still, it scrolls sideways
        let commands = self.commands_of_view();
        let command = |id: &str| commands.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("command {id}"));
        let letters = |id: &str| command(id).label.trim_end_matches('…').chars().count() as f32;
        let part_width = |part: &RibbonPart, icons: bool| match part {
            RibbonPart::Large(id) => (letters(id) * 5.8).max(52.0),
            RibbonPart::Smalls(_) if icons => RIBBON_ICON + 4.0,
            RibbonPart::Smalls(ids) => ids.iter().map(|id| letters(id) * 6.4 + 21.0).fold(0.0, f32::max),
            RibbonPart::Menu(menu) => (menu.label.chars().count() as f32 * 5.8).max(52.0),
        };
        let group_width = |(label, parts): &(&'static str, Vec<RibbonPart>), icons: bool| {
            let buttons: f32 = parts.iter().map(|p| part_width(p, icons)).sum::<f32>() + 2.0 * parts.len().saturating_sub(1) as f32;
            buttons.max(label.chars().count() as f32 * 6.6) + 13.0
        };
        // a group folded into one button: as wide as a large button or its caption
        let folded_width = |label: &str| (label.chars().count() as f32 * 6.6).max(56.0) + 13.0;
        let mut icons = vec![false; groups.len()];
        let mut folded = vec![false; groups.len()];
        // while something is selected its changes are large buttons, where the window has room for
        // them beside the other groups (folded, if need be)
        let changes = groups.iter().position(is_modify);
        if let Some(k) = changes.filter(|_| !self.compact() && self.has_selection()) {
            let big = large_modify(&groups[k]);
            let others: f32 = groups.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, g)| folded_width(g.0).min(group_width(g, true))).sum();
            if others + group_width(&big, false) <= self.width {
                groups[k] = big;
            }
        }
        let groups = groups;
        // from the last group back, the changes last of all: they are what a selection is for
        let back: Vec<usize> = (0..groups.len()).rev().filter(|k| Some(*k) != changes).chain(changes).collect();
        let width = |icons: &[bool], folded: &[bool]| {
            groups.iter().zip(icons).zip(folded).map(|((g, i), f)| if *f { folded_width(g.0) } else { group_width(g, *i) }).sum::<f32>()
        };
        for &k in &back {
            if width(&icons, &folded) <= self.width {
                break;
            }
            icons[k] = groups[k].1.iter().any(|p| matches!(p, RibbonPart::Smalls(_)));
        }
        // narrower still: the groups fold into one button each, from the last group back; the
        // button opens the group's tools as a menu
        // (what is built with most, the walls and floors and the columns and beams, folds last)
        let core = |k: &usize| matches!(group_key(&groups[*k]), "model.wall" | "model.beam");
        for &k in back.iter().filter(|k| !core(k)).chain(back.iter().filter(|k| core(k))).filter(|k| Some(**k) != changes) {
            if width(&icons, &folded) <= self.width {
                break;
            }
            if folded_width(groups[k].0) < group_width(&groups[k], icons[k]) {
                folded[k] = true;
            }
        }
        let fits = width(&icons, &folded) <= self.width;
        let count = groups.len();
        let scrolls = self.compact() || !fits;
        // a button that opens the commands `ids` as a list under it
        let list_button = |key: &'static str, label: &'static str, icon: &'static str, ids: &[&'static str]| -> Element<'static, Msg> {
            let open = self.ribbon_open == Some(key);
            let on = open || ids.iter().any(|id| command(id).kind.is_on());
            let anchor = w::ribbon_large(look, icon, label, on, Some(Msg::RibbonFold((!open).then_some(key))));
            let items = ids
                .iter()
                .map(|id| {
                    let c = command(id);
                    ch::MenuItem::Action {
                        icon: c.icon,
                        // the tool's name, as on its own button: the explanation is cut off in a menu
                        label: c.label,
                        shortcut: c.shortcut_label(),
                        checked: c.kind.is_on(),
                        danger: c.danger,
                        on_press: c.on_press().map(|m| Msg::RibbonRun(Box::new(m))),
                    }
                })
                .collect();
            let menu = container(ch::menu(look, items, small("object.show"))).width(ch::MENU_WIDTH);
            openaec_ui::widgets::popover(anchor, menu.into(), open, Msg::RibbonFold(None))
        };
        let groups: Vec<Element<'_, Msg>> = groups
            .iter()
            .zip(icons.iter().zip(&folded))
            .map(|(group, (icons, folded))| {
                let (label, parts) = group;
                // the models: a button that opens them as a list, each shown or not; it stays open
                // to set several
                if group_key(group) == "view.models" {
                    let c = look.color;
                    let open = self.ribbon_open == Some("view.models") && self.app.models.len() > 1;
                    let mut rows = column![];
                    for (i, entry) in self.app.models.iter().enumerate().filter(|_| open) {
                        let (shown, set) = (entry.visible, move |on| Msg::App(Message::ModelVisible(i, on)));
                        let name = entry.model.path.file_name().map_or_else(|| "3D".to_string(), |n| n.to_string_lossy().into_owned());
                        rows = rows.push(container(w::checkbox(look, &name, shown, Some(set))).padding([4, 8]).width(Length::Fill));
                    }
                    let menu = container(iced::widget::scrollable(rows)).padding(4).width(320).max_height(420).style(move |_| container::Style {
                        background: Some(c.raised.into()),
                        border: iced::Border { color: c.border_strong, width: 1.0, radius: 6.0.into() },
                        shadow: iced::Shadow { color: iced::Color { a: 0.18, ..iced::Color::BLACK }, offset: iced::Vector::new(0.0, 3.0), blur_radius: 10.0 },
                        ..Default::default()
                    });
                    let anchor = cm::ribbon_large(look, command("view.models"));
                    use openaec_ui::design::a11y::{self, Node, Role};
                    let list = openaec_ui::widgets::popover(anchor, menu.into(), open, Msg::RibbonFold(None));
                    let enabled = self.app.models.len() > 1;
                    return w::ribbon_group(look, label, vec![a11y::node(list, Node::new(Role::Button, command("view.models").label).expanded(open).disabled(!enabled))]);
                }
                if *folded {
                    let key = group_key(group);
                    let ids: Vec<&'static str> = parts.iter().flat_map(RibbonPart::ids).collect();
                    let first = command(ids.first().copied().unwrap_or(key));
                    return w::ribbon_group(look, label, vec![list_button(key, label, first.icon_large.or(first.icon).unwrap_or_default(), &ids)]);
                }
                let parts = parts
                    .iter()
                    .map(|part| match part {
                        RibbonPart::Large(id) => cm::ribbon_large(look, command(id)),
                        RibbonPart::Menu(menu) => list_button(menu.key, menu.label, large(menu.icon), &menu.ids),
                        RibbonPart::Smalls(ids) if *icons => column(ids.iter().map(|id| cm::icon_button(look, command(id), RIBBON_ICON))).spacing(1).into(),
                        RibbonPart::Smalls(ids) => column(ids.iter().map(|id| cm::ribbon_small(look, command(id)))).spacing(2).into(),
                    })
                    .collect();
                w::ribbon_group(look, label, parts)
            })
            .collect();
        if scrolls {
            // narrower than the ribbon: it scrolls sideways (a finger drags it)
            use iced::widget::scrollable::{Direction, Scrollbar};
            let c = look.color;
            let id = iced::widget::Id::new("ribbon");
            let band = iced::widget::scrollable(row(groups).height(Length::Fill)).id(id.clone()).direction(Direction::Horizontal(Scrollbar::new().width(3).scroller_width(3))).width(Length::Fill);
            return container(crate::swipe::swipe(id, true, band))
                .height(openaec_ui::design::tokens::shell::RIBBON)
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(c.panel.into()), ..Default::default() })
                .into();
        }
        // a group is dragged to another place by any part of it
        super::reorder::reorder(w::ribbon(look, groups), super::reorder::Items { count, first: 0, step: 2 }, look.color.accent, Msg::RibbonMove)
    }

    /// Whether something the ribbon's changes work on is selected.
    pub(super) fn has_selection(&self) -> bool {
        !self.app.selected_modelled().is_empty() || self.app.drawn_picked().is_some() || !self.app.picked_modelled_grids().is_empty() || self.app.mark_to_transform().is_some() || self.app.picked_level_now().is_some()
    }

    fn tool_id(tool: Tool) -> &'static str {
        match tool {
            Tool::Dimension => "annotate.dimension",
            Tool::Distance => "measure.distance",
            Tool::Angle => "measure.angle",
            Tool::Area => "measure.area",
            Tool::Volume => "measure.volume",
            Tool::Polygon => "measure.polygon",
            Tool::Note => "measure.note",
            Tool::Arrow => "measure.arrow",
            Tool::Line => "measure.line",
            Tool::Cloud => "measure.cloud",
        }
    }

    /// Bestand: new, open, save as, settings, and the files opened last.
    pub(super) fn backstage_view(&self, look: Look) -> Element<'_, Msg> {
        let l = self.l();
        let c = look.color;
        let writable = self.product() != Product::Viewer;
        let loaded = writable && self.app.model.is_some();
        // what the environment around the web app does not allow is not offered
        let (stored, exported) = (loaded && crate::ui::host_io::may_save(), crate::ui::host_io::may_export());
        let mut nav = column![
            t::file_nav_row(look, small("file.new"), l.text("Nieuw", "New"), false, writable.then_some(Msg::App(Message::NewModel(l.text("Niveau 0", "Level 0"))))),
            t::file_nav_row(look, small("file.open"), l.text("Openen", "Open"), false, Some(Msg::App(Message::OpenDialog))),
            t::file_nav_row(look, small("file.open"), l.text("Map openen", "Open folder"), false, Some(Msg::App(Message::OpenFolderDialog))),
            t::file_nav_row(look, small("file.import"), l.text("Toevoegen", "Add"), false, Some(Msg::App(Message::AddDialog))),
            t::file_nav_row(look, small("file.save-as"), l.text("Opslaan", "Save"), false, stored.then_some(Msg::App(Message::Save))),
            t::file_nav_row(look, small("file.save-as"), if self.app.modeller.project_file.is_some() { l.text("Opslaan als Studio-IFCX", "Save as Studio IFCX") } else if self.app.models.len() > 1 { l.text("Opslaan als samengevoegd model", "Save as merged model") } else { l.text("Opslaan als", "Save as") }, false, stored.then_some(Msg::App(Message::SaveDialog))),
            t::file_nav_row(look, small("file.save-as"), if self.app.models.len() > 1 { l.text("Opslaan als federatief project", "Save as federated project") } else { l.text("Project opslaan", "Save project") }, false, stored.then_some(Msg::App(Message::SaveProjectDialog))),
            t::file_nav_row(look, small("file.save-as"), l.text("Exporteren als IFC 4x3", "Export IFC 4x3"), false, (loaded && exported).then_some(Msg::App(Message::SaveIfcDialog(crate::export::IfcSchema::Ifc4x3)))),
        ]
        .width(260);
        #[cfg(not(target_arch = "wasm32"))]
        if self.product() == Product::Modeller {
            nav = nav.push(t::file_nav_row(look, small("file.save-as"), l.text("Bron-IFCX met origineel maken", "Create source IFCX with original"), false, Some(Msg::App(Message::SourceArchive { extract: false }))))
                .push(t::file_nav_row(look, small("file.open"), l.text("Origineel uit bron-IFCX halen", "Extract original from source IFCX"), false, Some(Msg::App(Message::SourceArchive { extract: true }))));
        }
        // the Modeller's elements out to CAD, as exact solids
        if self.product() == Product::Modeller {
            nav = nav.push(t::file_nav_row(look, small("file.save-as"), l.text("Exporteren als STEP", "Export STEP"), false, (exported && !self.app.modeller.model.is_empty()).then_some(Msg::App(Message::ExportStep))));
            nav = nav.push(t::file_nav_row(look, small("file.save-as"), l.text("Rekenmodel exporteren", "Export the analysis model"), false, (exported && !self.app.modeller.model.is_empty()).then_some(Msg::App(Message::ExportAnalysis))));
            nav = nav.push(t::file_nav_row(look, small("file.save-as"), l.text("Energiemodel exporteren", "Export the energy model"), false, (exported && !self.app.modeller.model.is_empty()).then_some(Msg::App(Message::EnergyModel))));
        }
        nav = nav.push(t::file_nav_row(look, small("ui.settings"), l.text("Instellingen", "Settings"), false, Some(Msg::Dialog(Some(Dialog::Settings)))));
        #[cfg(target_arch = "wasm32")]
        if crate::host::renders() {
            nav = nav.push(t::file_nav_row(look, small("mesh.surface"), l.text("Renderen met Blender", "Render with Blender"), false, crate::host::can_render().then_some(Msg::App(Message::BlenderRender))));
        }
        let files: Vec<t::RecentFile<'_, Msg>> = self
            .prefs
            .recent
            .iter()
            .map(|path| t::RecentFile {
                icon: small("file.open"),
                name: path.file_name().and_then(|n| n.to_str()).unwrap_or(""),
                path: path.parent().and_then(|p| p.to_str()).unwrap_or(""),
                date: self.recent_schemas.get(path).map_or("", String::as_str),
                on_press: Some(Msg::OpenRecent(path.clone())),
            })
            .collect();
        let recent: Element<'_, Msg> = if files.is_empty() {
            w::secondary(look, l.text("Nog geen bestanden. Hier komen de laatst geopende modellen.", "No files yet. The models you open last appear here.")).into()
        } else {
            t::recent_files(look, files)
        };
        let about = t::info_card(
            look,
            self.edition.name(),
            vec![
                (l.text("Versie", "Version"), SHOWN_VERSION.to_string()),
                // the release of the shared schema every IFCX file is written by
                (l.text("IFCX-schema", "IFCX schema"), bim_library::schema::RELEASE.to_string()),
                (l.text("Licentie", "License"), "LGPL-3.0".to_string()),
                ("Blueprint", "OpenAEC UI 0.4".to_string()),
            ],
        );
        let page = column![w::heading(look, l.text("Recente bestanden", "Recent files"), 16.0), recent, Space::new().height(16), about].spacing(8).padding(24).max_width(720);
        let page = iced::widget::scrollable(page).width(Length::Fill);
        // a phone: the commands above the recent files
        let content: Element<'_, Msg> = if self.compact() {
            column![container(nav.width(Length::Fill)).style(move |_| w::panel_style(look)), page].into()
        } else {
            row![container(nav).height(Length::Fill).style(move |_| w::panel_style(look)), page].into()
        };
        container(content)
            .height(Length::Fill)
            .style(move |_| container::Style { background: Some(c.panel.into()), ..Default::default() })
            .into()
    }

    fn document_area(&self, look: Look) -> Element<'_, Msg> {
        let _timing = crate::frame_log::canvas("document_area");
        let l = self.l();
        // the Planner is a web page in a frame over the whole workspace: no panels, no tabs. This
        // lies under the frame, and shows while the page is not there (a dialog, no web view)
        // the platform's page lies in the same frame, when one is named
        if self.product() == Product::Platform && self.frame_url().is_some() {
            let explanation = l.text(
                "De pagina van het BIM-platform opent hier in een webframe. Blijft dit leeg, dan is de pagina niet bereikbaar of ontbreekt de webweergave van het systeem.",
                "The page of the BIM platform opens here in a web frame. If this stays empty, the page cannot be reached or the system's web view is missing.",
            );
            return container(w::empty_state(look, large("project.folder"), "Open BIM Platform", explanation, None))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        if self.product() == Product::Pdf {
            let explanation = l.text(
                "Open PDF Studio opent hier in een webframe: PDF-tekeningen openen, meten en van opmerkingen voorzien. Blijft dit leeg, dan ontbreekt de webweergave van het systeem of is er geen internet.",
                "Open PDF Studio opens here in a web frame: open PDF drawings, measure and mark them up. If this stays empty, the system's web view is missing or there is no internet.",
            );
            return container(w::empty_state(look, large("project.folder"), "Open PDF Studio", explanation, Some(cm::button(look, &self.command("pdf.browser"), K::Secondary, D::Regular))))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        if self.product() == Product::PilePlan {
            let explanation = l.text(
                "Open Pile Plan Studio opent hier in een webframe. Blijft dit leeg, dan ontbreekt de webweergave van het systeem of is de webversie niet bereikbaar.",
                "Open Pile Plan Studio opens here in a web frame. If this stays empty, the system's web view is missing or its web version cannot be reached.",
            );
            return container(w::empty_state(look, large("pile.columns"), "Open Pile Plan Studio", explanation, Some(cm::button(look, &self.command("pileplan.browser"), K::Secondary, D::Regular))))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        if self.product() == Product::Energy {
            let explanation = l.text(
                "Open Energy Studio opent hier in een webframe. Blijft dit leeg, dan ontbreekt de webweergave van het systeem of is de webversie niet bereikbaar.",
                "Open Energy Studio opens here in a web frame. If this stays empty, the system's web view is missing or its web version cannot be reached.",
            );
            return container(w::empty_state(look, large("theme.light"), "Open Energy Studio", explanation, Some(cm::button(look, &self.command("energy.browser"), K::Secondary, D::Regular))))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        if matches!(self.product(), Product::Fem | Product::CalcSheet) {
            let fem = self.product() == Product::Fem;
            let explanation = if fem {
                l.text(
                    "Open FEM Studio opent hier in een webframe als zijn repository op deze computer staat (de suite start dan de webversie) of als O3V_FEM_URL een adres noemt.",
                    "Open FEM Studio opens here in a web frame when its repository is on this computer (the suite then starts its web version) or when O3V_FEM_URL names an address.",
                )
            } else {
                l.text(
                    "Open CalcSheet Studio opent hier in een webframe als zijn repository op deze computer staat (de suite start dan de webversie) of als O3V_CALCSHEET_URL een adres noemt.",
                    "Open CalcSheet Studio opens here in a web frame when its repository is on this computer (the suite then starts its web version) or when O3V_CALCSHEET_URL names an address.",
                )
            };
            return container(w::empty_state(look, large("project.folder"), if fem { "Open FEM Studio" } else { "Open CalcSheet Studio" }, explanation, None))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        if self.product() == Product::Calc {
            let explanation = if self.planner_failed.is_some() {
                l.text(
                    "De webweergave van het systeem (WebView2 Runtime) ontbreekt of start niet. Open de begroting in de browser, of kies Vernieuwen om het opnieuw te proberen.",
                    "The system's web view runtime (WebView2 Runtime) is missing or does not start. Open the estimate in the browser, or choose Refresh to try again.",
                )
            } else {
                l.text(
                    "De webversie van Open Calc Studio opent hier in een webframe: de begroting van het project. Blijft dit leeg, dan ontbreekt de webweergave van het systeem of is er geen internet.",
                    "The web version of Open Calc Studio opens here in a web frame: the cost estimate of the project. If this stays empty, the system's web view is missing or there is no internet.",
                )
            };
            return container(w::empty_state(look, large("project.folder"), "Open Calc Studio", explanation, Some(cm::button(look, &self.command("calc.browser"), K::Secondary, D::Regular))))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        if self.product() == Product::Geotechnics {
            let explanation = if self.planner_failed.is_some() {
                l.text(
                    "De webweergave van het systeem (WebView2 Runtime) ontbreekt of start niet. Open Geotechniek Studio in de browser, of kies Vernieuwen om het opnieuw te proberen.",
                    "The system's web view runtime (WebView2 Runtime) is missing or does not start. Open Geotechniek Studio in the browser, or choose Refresh to try again.",
                )
            } else {
                l.text(
                    "Open Geotechniek Studio opent hier in een webframe: sonderingen, grondmodel en paalberekeningen, en de export van de ondergrond naar het BIM-platform. Blijft dit leeg, dan draait de webversie niet op het adres van deze suite.",
                    "Open Geotechniek Studio opens here in a web frame: CPTs, ground model and pile calculations, and the export of the subsurface to the BIM platform. If this stays empty, its web version does not run at the address this suite has for it.",
                )
            };
            return container(w::empty_state(look, large("pile.columns"), "Open Geotechniek Studio", explanation, Some(cm::button(look, &self.command("geotechnics.browser"), K::Secondary, D::Regular))))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        if self.product() == Product::Planner {
            let explanation = if self.planner_failed.is_some() {
                l.text(
                    "De webweergave van het systeem (WebView2 Runtime) ontbreekt of start niet. Open de planning in de browser, of kies Vernieuwen om het opnieuw te proberen.",
                    "The system's web view runtime (WebView2 Runtime) is missing or does not start. Open the planning in the browser, or choose Refresh to try again.",
                )
            } else {
                l.text(
                    "De webversie van Open Planner Studio opent hier in een webframe. Blijft dit leeg, dan ontbreekt de webweergave van het systeem of is er geen internet.",
                    "The web version of Open Planner Studio opens here in a web frame. If this stays empty, the system's web view is missing or there is no internet.",
                )
            };
            return container(w::empty_state(look, large("drawing.plan"), "Open Planner Studio", explanation, Some(cm::button(look, &self.command("planner.browser"), K::Secondary, D::Regular))))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
                .into();
        }
        let p = palette(look);
        let app = &self.app;
        let library = self.product() == Product::Library;
        let workspace: Element<'_, Msg> = if library {
            // Library: its page is the workspace, with or without a model
            app.libraries_page(p, l).map(Msg::App)
        } else if app.model.is_none() && !app.docs.shown && !matches!(app.status, Status::Loading { .. }) {
            // each product starts its own way: open a model, make one, or open the project's
            let open = |kind| cm::button(look, &self.command("file.open"), kind, D::Regular);
            let (icon, title, explanation, action): (_, _, _, Element<'_, Msg>) = match self.product() {
                Product::Viewer | Product::Docs | Product::Gis | Product::Library | Product::Ifcx | Product::Planner | Product::Geotechnics | Product::Calc | Product::Fem | Product::CalcSheet | Product::Energy | Product::PilePlan | Product::Pdf | Product::Fm | Product::Platform => (
                    "project.folder",
                    l.text("Geen model geopend", "No model open"),
                    formats_hint(l),
                    // open a model, or start an empty project to model in
                    row![open(K::Primary), cm::button(look, &self.command("file.new"), K::Secondary, D::Regular)].spacing(8).into(),
                ),
                Product::Modeller => (
                    "object.add",
                    l.text("Nog geen model", "No model yet"),
                    l.text("Begin een nieuw model, of open een IFCX-bestand om verder te modelleren.", "Start a new model, or open an IFCX file to model on."),
                    row![cm::button(look, &self.command("model.new"), K::Primary, D::Regular), open(K::Secondary)].spacing(8).into(),
                ),
                Product::Analysis => (
                    "measure.perimeter",
                    l.text("Geen rekenmodel geopend", "No analysis model open"),
                    l.text("Open een constructief rekenmodel om het te bekijken met zijn belastingen en rekenresultaten.", "Open a structural analysis model to look at it with its loads and results."),
                    open(K::Primary),
                ),
                Product::Pointcloud => (
                    "mesh.surface",
                    l.text("Geen puntenwolk geopend", "No point cloud open"),
                    l.text("Open een puntenwolk (LAS, LAZ, E57, PLY, PTS, PTX, PCD, XYZ) om hem te bekijken, te meten, door te snijden en er een mesh van te maken.", "Open a point cloud (LAS, LAZ, E57, PLY, PTS, PTX, PCD, XYZ) to look at it, measure it, cut it and make a mesh of it."),
                    open(K::Primary),
                ),
                Product::Validator => (
                    "team.add",
                    l.text("Geen modellen geopend", "No models open"),
                    l.text(
                        "Open de modellen van het project om ze samen te bekijken en te controleren.",
                        "Open the project's models to look at them together and check them.",
                    ),
                    open(K::Primary),
                ),
                Product::Takeoff => (
                    "measure.takeoff",
                    l.text("Geen modellen geopend", "No models open"),
                    l.text("Open de modellen van het project om er staten van te maken: de informatie en hoeveelheden van de elementen.", "Open the project's models to make take-offs of them: the elements' information and quantities."),
                    open(K::Primary),
                ),
                Product::Collaborator => (
                    "team.add",
                    l.text("Geen modellen geopend", "No models open"),
                    l.text("Open de modellen van het project om er met de andere partijen issues over af te spreken en werkpakketten van te maken.", "Open the project's models to agree on issues with the other parties and make work packages of them."),
                    open(K::Primary),
                ),
            };
            container(w::empty_state(look, large(icon), title, explanation, Some(action)))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style { background: Some(look.color.workspace.into()), ..Default::default() })
            .into()
        } else {
            app.workspace_view(p, l).map(Msg::App)
        };
        // document tabs once a view, schedule or sheet is open: the model (the 3D view, pinned),
        // the floor plans, the schedules and the sheets
        let model_name = Self::shown_model_name(app.model.as_ref().and_then(|m| m.path.file_name()).and_then(|n| n.to_str()).unwrap_or("3D"), l);
        let mut middle = column![].width(Length::Fill);
        // the open projects, as soon as one holds a model: its tab says which file this is
        if self.shows_project_tabs() {
            let tabs: Vec<DocumentTab<'_>> = self
                .tabs
                .iter()
                .map(|&id| if id == self.project { &self.app } else { self.parked.iter().find(|(p, _)| *p == id).map_or(&self.app, |(_, a)| a) })
                .map(|a| DocumentTab::new(Self::project_title(a, l), false))
                .collect();
            let active = self.tabs.iter().position(|&id| id == self.project).unwrap_or(0);
            middle = middle.push(w::document_tabs_in(look, &tabs, active, small("window.close"), Msg::SelectProject, Msg::CloseProject, Msg::SelectProject, l));
        }
        let doc_tabs = app.doc_tabs();
        // Docs opens without a model too; in its own product it then needs no tab
        // (the Library page is no view of the model: no tabs of views over it)
        if (app.model.is_some() || (app.docs.open && !app.docs.in_product)) && doc_tabs.len() > 1 && !library {
            let tabs: Vec<DocumentTab<'_>> = doc_tabs
                .iter()
                .map(|&t| match t {
                    DocTab::Model => DocumentTab::pinned(model_name),
                    DocTab::Booklet => DocumentTab::new(l.text("Boekje", "Booklet"), false),
                    _ => DocumentTab::new(app.tab_title(t), false),
                })
                .collect();
            middle = middle.push(w::document_tabs_in(look, &tabs, app.active_doc_tab(), small("window.close"), Msg::SelectTab, Msg::CloseTab, Msg::SelectTab, l));
        }
        let middle = middle.push(container(workspace).id(WORKSPACE));
        if self.compact() {
            // one panel at a time, the full width, in place of the 3D view
            let width = self.width;
            return match self.compact_panel {
                Some(Side::Left) => {
                    let hide = l.text("Verkenner verbergen", "Hide explorer");
                    let actions = vec![w::icon_button(look, small("panel.left"), 20.0, true, hide, Some(Msg::ToggleLeft))];
                    let (title, body) = self.left_panel(look);
                    w::panel(look, title, width, actions, body)
                }
                Some(Side::Right) => {
                    let hide = l.text("Eigenschappen verbergen", "Hide properties");
                    let actions = vec![w::icon_button(look, small("panel.right"), 20.0, true, hide, Some(Msg::ToggleRight))];
                    w::panel(look, l.text("Eigenschappen", "Properties"), width, actions, self.right_body(look))
                }
                None => middle.into(),
            };
        }
        // the Validator: another part of its panel in a pane under the 3D view, when one is asked for
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        let middle = {
            let below = (self.product() == Product::Validator).then(|| app.collab_below(look, l, self.height)).flatten();
            middle.push(below.map(|part| {
                let c = look.color;
                container(part.map(Msg::App))
                    .padding(iced::Padding { top: 0.0, right: 8.0, bottom: 4.0, left: 8.0 })
                    .width(Length::Fill)
                    .style(move |_| container::Style { background: Some(c.panel.into()), ..Default::default() })
            }))
        };
        let dragging = |side| self.drag.is_some_and(|(s, ..)| s == side);
        let mut body = row![].height(Length::Fill);
        if self.prefs.left {
            let hide = l.text("Verkenner verbergen", "Hide explorer");
            let actions = vec![w::with_tooltip(look, w::icon_button(look, small("panel.left"), 20.0, true, hide, Some(Msg::ToggleLeft)), hide, Some(self.command("view.left").shortcut_label().unwrap_or("")))];
            let (title, content) = self.left_panel(look);
            body = body
                .push(w::panel(look, title, self.left_width(), actions, content))
                .push(ch::splitter(look, dragging(Side::Left), Msg::SplitterPress(Side::Left)));
        }
        body = body.push(middle);
        if self.prefs.right {
            let hide = l.text("Eigenschappen verbergen", "Hide properties");
            let actions = vec![w::with_tooltip(look, w::icon_button(look, small("panel.right"), 20.0, true, hide, Some(Msg::ToggleRight)), hide, Some(self.command("view.right").shortcut_label().unwrap_or("")))];
            body = body
                .push(ch::splitter(look, dragging(Side::Right), Msg::SplitterPress(Side::Right)))
                .push(w::panel(look, l.text("Eigenschappen", "Properties"), self.right_width(), actions, self.right_body(look)));
        }
        body.into()
    }

    /// The left panel of the product shown, with its title: the explorer, or in the Validator
    /// the project's models, issues and checks.
    pub(super) fn left_panel(&self, look: Look) -> (&'static str, Element<'_, Msg>) {
        let _timing = crate::frame_log::canvas("left_panel");
        let l = self.l();
        match self.product() {
            Product::Validator => {
                #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
                let body = container(Self::pane(self.app.collab_body(look, l))).padding([4, 8]).width(Length::Fill).height(Length::Fill);
                #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
                let body = {
                    let models: Vec<&str> = self.app.models.iter().map(|m| m.model.path.file_name().and_then(|n| n.to_str()).unwrap_or("3D")).collect();
                    container(crate::product::collaboration_panel(look, l, models)).padding([4, 8]).width(Length::Fill).height(Length::Fill)
                };
                // no title: the panel says itself what it holds
                ("", body.into())
            }
            // Take-off and the Collaborator: the parts split off the Validator's panel, over its state
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            Product::Takeoff => ("", container(Self::pane(self.app.takeoff_body(look, l))).padding([4, 8]).width(Length::Fill).height(Length::Fill).into()),
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            Product::Collaborator => ("", container(Self::pane(self.app.collaborator_body(look, l))).padding([4, 8]).width(Length::Fill).height(Length::Fill).into()),
            // (a build without that panel does not offer them)
            #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
            Product::Takeoff | Product::Collaborator => (l.text("Verkenner", "Explorer"), Self::pane(self.app.explorer_body(palette(look), l))),
            // Docs: the folders of the project folder
            Product::Docs => (l.text("Projectmap", "Project folder"), Self::pane(self.app.docs_tree_pane(palette(look), l))),
            // FM: the installations, the sensors and their readings
            Product::Fm => ("Facility management", Self::pane(self.app.fm_pane(look, palette(look), l))),
            // Library: the sources of library content, and the countries
            Product::Library => (l.text("Bibliotheken", "Libraries"), Self::pane(self.app.libraries_pane(palette(look), l))),
            Product::Viewer | Product::Modeller | Product::Pointcloud | Product::Analysis | Product::Gis | Product::Ifcx | Product::Planner | Product::Geotechnics | Product::Calc | Product::Fem | Product::CalcSheet | Product::Energy | Product::PilePlan | Product::Pdf | Product::Platform => (l.text("Verkenner", "Explorer"), self.kept_pane(move || Self::pane(self.app.explorer_body(palette(look), l)))),
        }
    }

    /// The viewer's content of a side panel, clear of the panel's edges.
    /// The right panel's body: the properties; in the Modeller the model explorer above them, as in
    /// the reference modeller.
    fn right_body(&self, look: Look) -> Element<'_, Msg> {
        let _timing = crate::frame_log::canvas("right_panel");
        let (app, l) = (&self.app, self.l());
        let p = palette(look);
        // the GIS and Geo tabs belong to GIC
        let geo = self.product() == Product::Gis;
        let sketching = self.sketch_on_ribbon();
        // Library: the editor of the picked build-up, or the fields of what is picked of the
        // drawing standard
        if self.product() == Product::Library {
            return Self::pane(app.library_side(p, l));
        }
        // the Validator: another part of its panel above the properties, when one is asked for
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        if self.product() == Product::Validator {
            if let Some(beside) = app.collab_beside(look, l, self.height) {
                return column![
                    container(beside.map(Msg::App)).padding(iced::Padding { top: 4.0, right: 8.0, bottom: 0.0, left: 8.0 }),
                    container(Self::pane(app.properties_body_for(p, l, geo, sketching))).height(Length::Fill),
                ]
                .into();
            }
        }
        // Pointcloud: editing the points and the scanner stations above the properties
        #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
        if self.product() == Product::Pointcloud && app.cloud_file().is_some() {
            return column![
                container(iced::widget::scrollable(Self::pane(app.cloud_pane(look, l)))).height(Length::FillPortion(3)),
                iced::widget::rule::horizontal(1),
                container(Self::pane(app.properties_body_for(p, l, geo, sketching))).height(Length::FillPortion(2)),
            ]
            .into();
        }
        if self.product() != Product::Modeller || (app.active_doc_sheet.is_some() && !app.picked_on_sheet().is_empty()) {
            return self.kept_pane(move || Self::pane(app.properties_body_for(p, l, geo, sketching)));
        }
        self.kept_pane(move || column![
            container(w::mono_label(look, l.text("Modelverkenner", "Model explorer"))).padding([4, 8]),
            container(app.model_explorer(p, l).map(Msg::App)).padding([0, 4]).width(Length::Fill).height(Length::FillPortion(2)),
            iced::widget::rule::horizontal(1),
            container(Self::pane(app.properties_body_for(p, l, geo, sketching))).height(Length::FillPortion(3)),
        ]
        .into())
    }

    /// Whether the ribbon shows the tools of the open sketch, all of them: its own tab, and for a
    /// free body the tab that is drawn on. Where it does not, the right pane has them.
    fn sketch_on_ribbon(&self) -> bool {
        let page = self.ribbon_page();
        let body = self.app.modeller.sketch.as_ref().is_some_and(|s| s.body);
        (page == RibbonPage::Sketch || (body && page == RibbonPage::Free)) && !(self.compact() && self.ribbon_folded) && self.prefs.ribbon_hidden.is_empty()
    }

    /// What `make` makes, made again only when something other than the camera changed: a panel
    /// of a large model takes longer to make than the model takes to draw.
    fn kept<'a>(&self, make: impl Fn() -> Element<'static, Msg> + 'a) -> Element<'a, Msg> {
        // what is kept does not tell what its open menu holds, so for reading it is made anew
        if self.reading.get() {
            return make();
        }
        iced::widget::lazy(self.panels_made, move |_| make()).into()
    }

    /// As [`Self::kept`], for what fills a side panel: what is kept does not say that it fills its
    /// place, and a pane parted in shares would become as long as all it holds.
    fn kept_pane<'a>(&self, make: impl Fn() -> Element<'static, Msg> + 'a) -> Element<'a, Msg> {
        container(self.kept(make)).width(Length::Fill).height(Length::Fill).into()
    }

    pub(super) fn pane(content: Element<'_, Message>) -> Element<'_, Msg> {
        container(content.map(Msg::App)).padding([4, 8]).width(Length::Fill).height(Length::Fill).into()
    }

    fn dialog_card(&self, look: Look, dialog: Dialog) -> Element<'_, Msg> {
        let l = self.l();
        let close_icon = small("window.close");
        match dialog {
            Dialog::Settings => {
                let tab = |page, label| w::button(look, label, if self.settings_page == page { K::Secondary } else { K::Quiet }, D::Compact, None, Some(Msg::SettingsPage(page)));
                let tabs = row![tab(SettingsPage::General, l.text("Algemeen", "General")), tab(SettingsPage::Ribbon, l.text("Lint", "Ribbon")), tab(SettingsPage::Shortcuts, l.text("Sneltoetsen", "Shortcuts")), tab(SettingsPage::Extensions, l.text("Extensies", "Extensions"))].spacing(4);
                #[cfg(not(target_arch = "wasm32"))]
                let tabs = tabs.push(tab(SettingsPage::Agents, l.text("Verbinden met AI", "Connect with AI"))).push(tab(SettingsPage::Plugins, "Plug-ins"));
                // (in a language of long words they take a second line)
                let tabs = tabs.wrap();
                let scale = Scale::ALL.into_iter().find(|s| (s.0 - self.prefs.scale()).abs() < 0.01);
                let themes = options(&THEMES, l, self.prefs.theme());
                let workspaces = options(&WORKSPACES, l, self.prefs.workspace());
                let statusbars = options(&STATUSBARS, l, self.prefs.statusbar());
                let text_sizes = options(&TEXT_SIZES, l, self.prefs.text_size());
                let buttons = self.app.mouse_buttons;
                // every page scrolls in the same height, so the dialog keeps its size from tab to
                // tab; a low window makes it lower (the room over and under the body: title, tabs,
                // footer and margins)
                let body_height = SETTINGS_BODY_HEIGHT.min((self.height / self.prefs.scale() as f32 - 230.0).max(200.0));
                let body: Element<'_, Msg> = match self.settings_page {
                    SettingsPage::General => settings_scrolled(column![
                        w::mono_label(look, l.text("Weergave", "Appearance")),
                        w::property_row(look, l.text("Thema", "Theme"), w::select(look, themes.0, themes.1, |n| Msg::Theme(n.value), D::Regular)),
                        w::property_row(look, l.text("Werkruimte", "Workspace"), w::select(look, workspaces.0, workspaces.1, |n| Msg::Workspace(n.value), D::Regular)),
                        w::property_row(look, l.text("Statusbalk", "Status bar"), w::select(look, statusbars.0, statusbars.1, |n| Msg::Statusbar(n.value), D::Regular)),
                        w::property_row(look, l.text("Tekstgrootte", "Text size"), w::select(look, text_sizes.0, text_sizes.1, |n| Msg::TextSize(n.value), D::Regular)),
                        w::property_row(look, l.text("Interfacegrootte", "Interface size"), w::select(look, &Scale::ALL, scale, |s: Scale| Msg::Scale(s.0), D::Regular)),
                        w::mono_label(look, l.text("3D-weergave", "3D view")),
                        {
                            // which graphics card draws: the first thing to know when it is slow
                            #[cfg(not(target_arch = "wasm32"))]
                            let draws = crate::platform::gpu::drawing();
                            #[cfg(target_arch = "wasm32")]
                            let draws: Option<(String, Option<String>)> = None;
                            draws.map_or(column![], |(name, faster)| {
                                let row = column![w::property_row(look, l.text("Grafische kaart", "Graphics card"), w::body(look, name).into())].spacing(6);
                                match faster {
                                    Some(faster) => row.push(w::secondary(look, l.text("Deze computer heeft een snellere: {name}. Die wordt nu niet gebruikt.", "This computer has a faster one: {name}. It is not used now.").replace("{name}", &faster))),
                                    None => row,
                                }
                            })
                        },
                        w::checkbox(look, l.text("Omgevingsschaduw tonen", "Show ambient shadows"), self.app.ambient, Some(|_| Msg::App(Message::ToggleAmbient))),
                        w::checkbox(look, l.text("Zon met slagschaduw tonen", "Show the sun with its shadows"), self.app.sun.on, Some(|_| Msg::App(Message::ToggleSun))),
                        {
                            let (day, time) = crate::app::common::sun::said(self.app.sun, l);
                            let dated = w::slider_named(look, l.text("Datum van de zon", "Date of the sun"), 1.0..=365.0, f32::from(self.app.sun.day), |v| Msg::App(Message::SunDay(v as u16)), day);
                            // by the quarter of an hour
                            let timed = w::slider_named(look, l.text("Tijd van de zon", "Time of the sun"), 0.0..=95.0, f32::from(self.app.sun.minutes / 15), |v| Msg::App(Message::SunTime(v as u16 * 15)), time);
                            column![w::property_row(look, l.text("Datum van de zon", "Date of the sun"), dated), w::property_row(look, l.text("Tijd van de zon", "Time of the sun"), timed)].spacing(6)
                        },
                        w::checkbox(look, l.text("Model afsnijden bij inzoomen (parallelle weergave)", "Cut the model when zooming in (parallel view)"), self.app.front_cut, Some(|_| Msg::App(Message::ToggleFrontCut))),
                        w::checkbox(look, l.text("Stramienbollen achter het model verbergen", "Hide grid heads behind the model"), self.app.grid_heads_hidden, Some(|_| Msg::App(Message::ToggleGridHeadsHidden))),
                        w::checkbox(look, l.text("Maten tussen de stramienen tonen", "Show the dimensions between grid lines"), self.app.grid_dims, Some(|_| Msg::App(Message::ToggleGridDims))),
                        w::checkbox(look, l.text("Peilen met peilmaten tonen", "Show the levels with their marks"), self.app.levels_3d, Some(|_| Msg::App(Message::ToggleLevels3d))),
                        w::checkbox(look, l.text("Nieuw model met een kubus van 1 m op het nulpunt", "New model with a cube of 1 m on the zero point"), self.app.zero_cube_new, Some(|_| Msg::App(Message::ToggleZeroCubeNew))),
                        w::mono_label(look, "Gizmo"),
                        {
                            use crate::app::kinds::modeller::gizmo::GizmoSwitch;
                            let parts = self.app.gizmo_parts;
                            std::iter::once(GizmoSwitch::Shown).chain(GizmoSwitch::PARTS).fold(column![].spacing(6), |rows, switch| {
                                let on = (switch == GizmoSwitch::Shown || parts.shown).then_some(move |_| Msg::App(Message::ToggleGizmo(switch)));
                                rows.push(w::checkbox(look, switch.label(l), parts.has(switch), on))
                            })
                        },
                        w::mono_label(look, l.text("Muisknoppen", "Mouse buttons")),
                        mouse_button_row(look, l, l.text("Linkermuisknop slepen", "Left button drag"), buttons.left, move |a| MouseButtons { left: a, ..buttons }),
                        mouse_button_row(look, l, l.text("Wiel ingedrukt slepen", "Wheel pressed drag"), buttons.middle, move |a| MouseButtons { middle: a, ..buttons }),
                        mouse_button_row(look, l, l.text("Rechtermuisknop slepen", "Right button drag"), buttons.right, move |a| MouseButtons { right: a, ..buttons }),
                        w::secondary(look, l.text("Draaien gaat om het punt onder de muis. Een dubbelklik of het rechtermuismenu zet een vast draaipunt; dat blijft staan tot een dubbelklik in de lucht of het menu het opheft. Bij rondkijken blijft de muis op zijn plek, zoals in een game. Shift + links pant, Shift + wiel draait.", "Orbiting turns about the point under the cursor. A double click or the right-click menu sets a fixed pivot; it stays until a double click in empty space or the menu clears it. Looking around holds the cursor in place, as in a game. Shift + left pans, Shift + wheel orbits.")),
                        w::mono_label(look, l.text("Bewegen met toetsen", "Moving with keys")),
                        {
                            let (list, picked) = options(&KEY_NAVIGATION, l, self.app.key_navigation);
                            w::property_row(look, l.text("W A S D", "W A S D"), w::select(look, list, picked, |n: Named<KeyNavigation>| Msg::App(Message::KeyNavigation(n.value)), D::Regular))
                        },
                        w::secondary(look, l.text("W, A, S en D bewegen zolang je ze vasthoudt, Q en E gaan recht omlaag en omhoog, met Shift ga je sneller. Vliegen gaat waar je kijkt, ook omhoog en omlaag; lopen blijft horizontaal. Houd in de Modeller WASD ingedrukt om te bewegen. Tik kort voor een sneltoets. Gebruik Q en E met de rechtermuisknop.", "W, A, S and D move as long as you hold them, Q and E go straight down and up, Shift goes faster. Flying goes where you look, also up and down; walking stays level. In the Modeller hold WASD to move, tap for shortcuts. Use Q and E with the right mouse button.")),
                        w::mono_label(look, l.text("Taal", "Language")),
                        w::property_row(look, l.text("Taal", "Language"), w::select(look, &Language::ALL, Some(l), Msg::Language, D::Regular)),
                    ]
                    .spacing(6)
                    .into()),
                    // the groups of the ribbon tab shown: each on or off
                    SettingsPage::Ribbon => {
                        let hidden = &self.prefs.ribbon_hidden;
                        let groups = self.ribbon_groups();
                        let mut list = column![w::secondary(look, l.text("De groepen van het linttabblad dat nu open staat. Zet uit wat je niet gebruikt.", "The groups of the ribbon tab that is open now. Switch off what you do not use."))].spacing(8);
                        for group in &groups {
                            let key = group_key(group);
                            let shown = !hidden.iter().any(|k| k == key);
                            list = list.push(w::checkbox(look, group.0, shown, Some(move |on| Msg::RibbonGroup(key, on))));
                        }
                        if self.product() == Product::Modeller {
                            list = list.push(w::secondary(look, l.text("De vakgebieden waarvoor het lint van de Modeller is ingericht.", "The fields of work the Modeller's ribbon is set for."))).push(self.discipline_checks(look, false));
                        }
                        list = list.push(w::secondary(look, l.text("Sleep een tabblad of een groep van het lint om de volgorde te veranderen.", "Drag a tab or a group of the ribbon to change the order.")));
                        let changed = !hidden.is_empty() || !self.prefs.ribbon_order.is_empty();
                        settings_scrolled(list.push(w::button(look, l.text("Lint herstellen", "Reset the ribbon"), K::Secondary, D::Compact, None, changed.then_some(Msg::RibbonReset))).into())
                    }
                    // the extension manager: every integrated tool, on the switch or not
                    SettingsPage::Extensions => {
                        let mut list = column![w::secondary(look, l.text("Elk onderdeel van de suite is een extensie. Zet uit wat je niet gebruikt: het verdwijnt van de schakelaar bovenaan het venster en komt terug als je het weer aanzet.", "Every part of the suite is an extension. Switch off what you do not use: it leaves the switch at the top of the window and comes back when you switch it on again."))].spacing(8);
                        for product in self.extensions() {
                            // the Viewer is the suite itself
                            let toggle = (product != Product::Viewer && !matches!(self.edition, Edition::Only(_))).then_some(move |on| Msg::Extension(product, on));
                            let mut entry = column![w::checkbox(look, product.full_name(), self.extension_on(product), toggle), w::secondary(look, product.purpose(l))].spacing(2);
                            // nested under it: the tools that run on it, the groups of its own ribbon tabs
                            // (the View tab is the Viewer's and is listed there)
                            let mut tools = column![].spacing(2);
                            for page in product.pages().iter().filter(|page| **page != RibbonPage::View || product == Product::Viewer) {
                                for group in self.ribbon_groups_of(*page) {
                                    let key = group_key(&group);
                                    let shown = !self.prefs.ribbon_hidden.iter().any(|k| k == key);
                                    tools = tools.push(w::checkbox(look, group.0, shown, self.extension_on(product).then_some(move |on| Msg::RibbonGroup(key, on))));
                                }
                            }
                            entry = entry.push(container(tools).padding(iced::Padding { top: 2.0, right: 0.0, bottom: 4.0, left: 28.0 }));
                            list = list.push(entry);
                        }
                        // the rules of a country, for every product
                        list = list.push(
                            column![
                                w::checkbox(look, l.text("Nederland", "Netherlands"), self.country_on("nl"), Some(|on| Msg::CountryExtension("nl", on))),
                                w::secondary(look, l.text("De nationale bijlagen voor gewapend beton: de betondekking van vloeren en wanden naar milieuklasse, levensduur en betonsterkte.", "The national annexes for reinforced concrete: the concrete cover of slabs and walls by exposure class, design life and strength.")),
                            ]
                            .spacing(2),
                        );
                        iced::widget::scrollable(container(list.push(w::secondary(look, l.text("Onder elke extensie staan de tools die erop draaien. Een tool die uit staat, verdwijnt van het lint.", "Under each extension are the tools that run on it. A tool that is switched off leaves the ribbon."))).padding(iced::Padding { top: 0.0, right: 22.0, bottom: 0.0, left: 0.0 }))).height(iced::Length::Fill).into()
                    }
                    SettingsPage::Shortcuts => self.shortcuts_page(look),
                    #[cfg(not(target_arch = "wasm32"))]
                    SettingsPage::Agents => settings_scrolled(self.agents_page(look)),
                    #[cfg(not(target_arch = "wasm32"))]
                    SettingsPage::Plugins => settings_scrolled(self.plugins_page(look)),
                };
                w::dialog(
                    look,
                    l.text("Instellingen", "Settings"),
                    close_icon,
                    Some(Msg::Dialog(None)),
                    column![tabs, container(body).height(iced::Length::Fixed(body_height))].spacing(14).into(),
                    None,
                    vec![w::button(look, l.text("Sluiten", "Close"), K::Primary, D::Regular, None, Some(Msg::Dialog(None)))],
                    true,
                )
            }
            Dialog::Feedback => {
                let form = &self.feedback;
                let send = |m: FeedbackMsg| Msg::Feedback(m);
                if form.state == FeedbackState::Sent {
                    return w::dialog(
                        look,
                        l.text("Feedback verzenden", "Send feedback"),
                        close_icon,
                        Some(Msg::Dialog(None)),
                        column![w::heading(look, l.text("Bedankt!", "Thank you!"), 16.0), w::body(look, l.text("Je feedback is verzonden.", "Your feedback was sent."))].spacing(6).into(),
                        None,
                        vec![
                            w::button(look, l.text("Nog een verzenden", "Send another"), K::Quiet, D::Regular, None, Some(send(FeedbackMsg::Again))),
                            w::button(look, l.text("Sluiten", "Close"), K::Primary, D::Regular, None, Some(Msg::Dialog(None))),
                        ],
                        false,
                    );
                }
                let sending = form.state == FeedbackState::Sending;
                let wrong_email = (!form.email.trim().is_empty() && !form.email_ok()).then(|| l.text("Dit is geen e-mailadres.", "This is not an e-mail address."));
                let kinds = row(FEEDBACK_KINDS.iter().enumerate().map(|(k, kind)| w::radio(look, l.text(kind.1, kind.2), k, Some(form.kind), |k| send(FeedbackMsg::Kind(k))))).spacing(16);
                let moods = row(FEEDBACK_MOODS.iter().enumerate().map(|(m, mood)| {
                    w::button(look, l.text(mood.1, mood.2), if form.mood == Some(m) { K::Secondary } else { K::Quiet }, D::Compact, None, Some(send(FeedbackMsg::Mood(m))))
                }))
                .spacing(4);
                let c = look.color;
                let message = iced::widget::text_editor(&form.message)
                    .placeholder(l.text("Vertel wat je ervan vindt (minstens 10 tekens)", "Tell us what you think (at least 10 characters)"))
                    .on_action(|a| Msg::Feedback(FeedbackMsg::Message(a)))
                    .height(140)
                    .size(look.text.panel_heading)
                    .font(fonts::BODY)
                    .style(move |_, status| iced::widget::text_editor::Style {
                        background: c.raised.into(),
                        border: iced::Border { color: if matches!(status, iced::widget::text_editor::Status::Focused { .. }) { c.accent } else { c.border }, width: 1.0, radius: 4.0.into() },
                        placeholder: c.text_disabled,
                        value: c.text,
                        selection: iced::Color { a: 0.35, ..c.accent },
                    });
                let interface = self.prefs.scale();
                let count = form.wording().chars().count();
                // the line on the computer takes its part of what the service takes
                let most = FEEDBACK_LONGEST - (form.sent(interface).chars().count() - count);
                let mut body = column![
                    w::property_row(look, l.text("E-mail", "E-mail"), w::text_field(look, "naam@voorbeeld.nl", &form.email, Some(|e| Msg::Feedback(FeedbackMsg::Email(e))), D::Regular, wrong_email)),
                    w::property_row(look, l.text("Naam", "Name"), w::text_field(look, l.text("Je naam (hoeft niet)", "Your name (optional)"), &form.name, Some(|n| Msg::Feedback(FeedbackMsg::Name(n))), D::Regular, None)),
                    w::property_row(look, l.text("Soort", "Kind"), kinds.into()),
                    message,
                    w::secondary(look, format!("{count} / {most}")),
                    w::property_row(look, l.text("Hoe bevalt het?", "How is it going?"), moods.into()),
                    w::secondary(look, l.text(
                        "Verzonden worden: wat je hier invult en de versie van het programma. Niets van je model.",
                        "Sent are: what you fill in here and the version of the app. Nothing of your model.",
                    )),
                    w::checkbox(look, l.text("Stuur deze regel over je computer en het venster mee:", "Send this line on your computer and the window along:"), !form.without_system, Some(|on| Msg::Feedback(FeedbackMsg::System(on)))),
                    w::secondary(look, form.system(interface)),
                ]
                .spacing(10);
                if let FeedbackState::Failed(why) = &form.state {
                    body = body.push(w::body(look, format!("{} ({why})", l.text("Verzenden is niet gelukt.", "Sending failed."))).color(c.error));
                }
                w::dialog(
                    look,
                    l.text("Feedback verzenden", "Send feedback"),
                    close_icon,
                    Some(Msg::Dialog(None)),
                    body.into(),
                    None,
                    vec![
                        w::button(look, l.text("Annuleren", "Cancel"), K::Quiet, D::Regular, None, Some(Msg::Dialog(None))),
                        w::button(look, if sending { l.text("Bezig met verzenden…", "Sending…") } else { l.text("Verzenden", "Send") }, K::Primary, D::Regular, None, form.ready(interface).then(|| send(FeedbackMsg::Send))),
                    ],
                    true,
                )
            }
            Dialog::Numbering => w::dialog(
                look,
                l.text("Nummeren", "Number"),
                close_icon,
                Some(Msg::Dialog(None)),
                {
                    let height = (self.height / self.prefs.scale() as f32 - 230.0).clamp(200.0, 560.0);
                    self.app.numbering_card(viewport_kind(look.theme).palette(), l, height).map_or_else(|| Space::new().into(), |card| card.map(Msg::App))
                },
                None,
                Vec::new(),
                true,
            ),
            Dialog::FindText => {
                let send = |e| Msg::App(Message::ClipEdit(crate::app::drawings::clip_edit::ClipEdit::Find(e)));
                let found = self.app.texts_found() > 0;
                w::dialog(
                    look,
                    l.text("Zoeken en vervangen", "Find and replace"),
                    close_icon,
                    Some(Msg::Dialog(None)),
                    self.app.find_text_card(viewport_kind(look.theme).palette(), l).map_or_else(|| Space::new().into(), |card| card.map(Msg::App)),
                    None,
                    vec![
                        w::button(look, l.text("Sluiten", "Close"), K::Quiet, D::Regular, None, Some(Msg::Dialog(None))),
                        w::button(look, l.text("Alles vervangen", "Replace all"), K::Primary, D::Regular, None, found.then(|| send(crate::app::drawings::clip_edit::FindEvent::Replace))),
                    ],
                    true,
                )
            }
            Dialog::SheetsExport => {
                let can = !self.app.picked_sheets().is_empty() && !self.app.sheets_not_ready();
                w::dialog(
                    look,
                    l.text("Bladen exporteren", "Export sheets"),
                    close_icon,
                    Some(Msg::Dialog(None)),
                    self.app.sheet_export_card(look, l).map(Msg::App),
                    None,
                    vec![
                        w::button(look, l.text("Annuleren", "Cancel"), K::Quiet, D::Regular, None, Some(Msg::Dialog(None))),
                        w::button(look, l.text("Exporteren…", "Export…"), K::Primary, D::Regular, None, can.then_some(Msg::App(Message::SheetExport(crate::app::sheet_export::Event::Go)))),
                    ],
                    true,
                )
            }
            Dialog::Cloud => {
                #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
                let body: Element<'_, Msg> = self.app.cloud_card(look, l).map(Msg::App);
                #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
                let body: Element<'_, Msg> = w::body(look, desktop_only_text(l, "LAS")).into();
                w::dialog(
                    look,
                    l.text("Puntenwolk", "Point cloud"),
                    close_icon,
                    Some(Msg::Dialog(None)),
                    body,
                    None,
                    vec![w::button(look, l.text("Sluiten", "Close"), K::Primary, D::Regular, None, Some(Msg::Dialog(None)))],
                    true,
                )
            }
            Dialog::Unsaved(tab) => {
                // the tab closed, or every project with work not saved when the window closes
                let names = match tab {
                    Some(i) => {
                        let id = self.tabs.get(i).copied();
                        let app = if id == Some(self.project) { Some(&self.app) } else { self.parked.iter().find(|(p, _)| Some(*p) == id).map(|(_, a)| a) };
                        app.and_then(|a| a.model.as_ref()).map(|m| vec![m.file_name()]).unwrap_or_default()
                    }
                    None => self.unsaved_projects(),
                };
                // Save writes the project shown; another one is saved from its own tab
                let shown = match tab {
                    Some(i) => self.tabs.get(i) == Some(&self.project),
                    None => self.app.unsaved(),
                };
                let body = column![
                    w::body(look, l.text("Er zijn wijzigingen die nog niet zijn opgeslagen:", "There are changes that are not saved yet:")),
                    w::body(look, names.join(", ")),
                    w::secondary(look, l.text("Niet opslaan gooit ze weg.", "Don't save throws them away.")),
                ]
                .spacing(6);
                let mut buttons = vec![
                    w::button(look, l.text("Annuleren", "Cancel"), K::Quiet, D::Regular, None, Some(Msg::Dialog(None))),
                    w::button(look, l.text("Niet opslaan", "Don't save"), K::Secondary, D::Regular, None, Some(Msg::CloseAnyway(tab))),
                ];
                if shown {
                    buttons.push(w::button(look, l.text("Opslaan…", "Save…"), K::Primary, D::Regular, None, Some(Msg::SaveAndStay)));
                }
                w::dialog(look, l.text("Niet opgeslagen", "Not saved"), close_icon, Some(Msg::Dialog(None)), body.into(), None, buttons, false)
            }
            Dialog::Recover => {
                let names: Vec<String> = self.recovered.iter().map(|p| {
                    #[cfg(not(target_arch = "wasm32"))]
                    let name = super::recovery::name_of(p);
                    #[cfg(target_arch = "wasm32")]
                    let name = p.display().to_string();
                    name
                }).collect();
                let body = column![
                    w::body(look, l.text(
                        "De vorige keer sloot het programma af met werk dat niet was opgeslagen. Een kopie ervan is bewaard:",
                        "Last time the program closed with work that was not saved. A copy of it was kept:",
                    )),
                    w::body(look, names.join(", ")),
                    w::secondary(look, l.text("Herstellen zet het in je map Documenten en opent het.", "Recover puts it in your Documents folder and opens it.")),
                    w::secondary(look, l.text("Sluit je dit venster, dan blijft de kopie bewaard tot de volgende keer.", "Close this window and the copy is kept until next time.")),
                ]
                .spacing(6);
                w::dialog(
                    look,
                    l.text("Werk herstellen", "Recover work"),
                    close_icon,
                    // (closed without an answer: the copies stay, and are offered again next time)
                    Some(Msg::Dialog(None)),
                    body.into(),
                    None,
                    vec![
                        w::button(look, l.text("Weggooien", "Throw away"), K::Quiet, D::Regular, None, Some(Msg::Recover(false))),
                        w::button(look, l.text("Herstellen", "Recover"), K::Primary, D::Regular, None, Some(Msg::Recover(true))),
                    ],
                    false,
                )
            }
            Dialog::DesktopOnly(format) => w::dialog(
                look,
                l.text("Desktop-app nodig", "Desktop app needed"),
                close_icon,
                Some(Msg::Dialog(None)),
                w::body(look, desktop_only_text(l, format)).into(),
                None,
                vec![
                    w::button(look, l.text("Sluiten", "Close"), K::Quiet, D::Regular, None, Some(Msg::Dialog(None))),
                    w::button(look, l.text("Downloaden", "Download"), K::Primary, D::Regular, None, Some(Msg::DownloadDesktop)),
                ],
                false,
            ),
        }
    }
}

/// What the desktop-only dialog says about a `format` file.
pub(super) fn desktop_only_text(l: Language, format: &str) -> String {
    l.text(
        "{format}-bestanden openen alleen in de desktop-app; de browserversie kan ze niet lezen. De desktop-app is gratis, voor Windows, macOS en Linux: Downloaden opent de releasepagina op GitHub.",
        "{format} files open only in the desktop app; the browser version cannot read them. The desktop app is free, for Windows, macOS and Linux: Download opens the releases page on GitHub.",
    )
    .replace("{format}", format)
}

/// The start screen's hint: the featured formats this build opens, from the loader registry
/// (as the file dialog), and how many more it opens. Built once per language: the registry is
/// fixed before the app starts.
pub(super) fn formats_hint(l: Language) -> &'static str {
    static HINTS: std::sync::OnceLock<[String; LANGUAGES]> = std::sync::OnceLock::new();
    let hints = HINTS.get_or_init(|| {
        let (featured, others) = crate::loaders::featured_formats();
        Language::ALL.map(|l| hint_text(l, &featured, others))
    });
    &hints[l.index()]
}

/// The start screen's hint in language `l`: the `featured` format names, then how many `others`.
pub(super) fn hint_text(l: Language, featured: &[&str], others: usize) -> String {
    let or = l.text("of", "or");
    let mut items: Vec<String> = featured.iter().map(|s| s.to_string()).collect();
    match others {
        0 => {}
        1 => items.push(l.text("een ander formaat", "one other format").into()),
        n => items.push(l.text("een van {n} andere formaten", "one of {n} other formats").replace("{n}", &n.to_string())),
    }
    let list = match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} {or} {last}", rest.join(", ")),
    };
    format!("{}: {list}.", l.text("Open een bestand of sleep het hierheen", "Open a file or drop it here"))
}

impl Studio {
    /// The status message on one line, and the whole of it when it was cut short: the bar has
    /// the product and version at its right, and in the Modeller the snaps and the link lamp.
    pub(super) fn status_line(&self) -> (String, Option<String>) {
        let full = self.status_text();
        if self.compact() {
            return (full, None);
        }
        let right = (self.edition.name().chars().count() + 1 + SHOWN_VERSION.chars().count()) as f32 * 7.0;
        let snaps = if self.product() == Product::Modeller { 640.0 } else { 0.0 };
        let room = self.width - right - snaps - 150.0 - 32.0;
        let line = one_line(&full, room + 20.0);
        let cut = line != full;
        (line, cut.then_some(full))
    }
}

/// A switch in the status bar, such as a snap: on in the accent colour with a line round it.
/// `name` is what a screen reader and a command read.
fn status_switch(look: Look, label: &str, name: &str, on: bool, message: Message) -> Element<'static, Msg> {
    use iced::widget::{button, text};
    use openaec_ui::design::a11y::{self, Node, Role};
    let c = look.color;
    let control = button(text(label.to_string()).size(look.text.label).color(if on { c.accent } else { c.statusbar_text }))
        .padding([1, 6])
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered).then(|| c.frame.into()),
            border: iced::Border { radius: 3.0.into(), width: if on { 1.0 } else { 0.0 }, color: c.accent },
            ..Default::default()
        })
        .on_press(Msg::App(message));
    a11y::node(control, Node::new(Role::CheckBox, name).checked(on))
}

/// `text` cut to what fits on one line of the status bar `width` wide (logical pixels).
pub(super) fn one_line(text: &str, width: f32) -> String {
    // the status bar's 11 px text is about 6.5 px a character, between 10 px of padding each side
    let fits = ((width - 20.0) / 6.5).max(8.0) as usize;
    if text.chars().count() <= fits {
        return text.to_string();
    }
    text.chars().take(fits - 1).chain(std::iter::once('…')).collect()
}
