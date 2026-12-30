//! Products, ribbon and dialogs: what the longer messages of [`Studio::update`] do.

use super::*;

impl Studio {
    pub(super) fn on_product(&mut self, product: Product) -> Task<Msg> {
        // a choice closes the menu of the switch
        self.product_menu = false;
        self.tool_menu = false;
        self.set_product(product);
        // Geotechniek Studio's page is its web version on this computer: it is started
        // from its repository when it does not run yet
        if self.product() == product {
            return Self::start(product);
        }
        Task::none()
    }

    pub(super) fn on_backstage(&mut self, open: bool) -> Task<Msg> {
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
        Task::none()
    }

    pub(super) fn on_dialog(&mut self, dialog: Option<Dialog>) -> Task<Msg> {
        let opening = dialog.is_some() && self.dialog.is_none();
        if dialog.is_none() && self.dialog == Some(Dialog::Numbering) {
            self.app.modeller.numbering = None;
        }
        if dialog.is_none() && self.dialog == Some(Dialog::FindText) {
            self.app.find_text = None;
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
        // feedback says what window it is written in, asked anew: it may have moved to another display
        let read = match self.main_window {
            Some(id) if dialog == Some(Dialog::Feedback) => Task::batch([read, Screen::ask(id).map(|s| Msg::Feedback(FeedbackMsg::Screen(s)))]),
            _ => read,
        };
        if dialog.is_none() {
            self.shortcuts = Default::default();
        } else {
            self.backstage = false;
        }
        if opening {
            return Task::batch([read, openaec_ui::keyboard::navigate(Navigation::Next)]);
        }
        read
    }

    pub(super) fn on_ribbon_tab_move(&mut self, from: usize, to: usize) -> Task<Msg> {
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
        Task::none()
    }

    pub(super) fn on_discipline(&mut self, which: Option<Discipline>, on: bool) -> Task<Msg> {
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
        Task::none()
    }

    /// the pane at the right with nothing picked: what the view itself shows and how
    pub(super) fn on_view_looks(&mut self) -> Task<Msg> {
        if self.compact() {
            self.compact_panel = Some(Side::Right);
        } else if !self.prefs.right {
            self.prefs.right = true;
            self.save_prefs();
        }
        let dropped = self.update(Msg::App(Message::DropSelection));
        let show = iced::advanced::widget::operate(crate::app::drawings::view_looks::ToLooks::default());
        Task::batch([dropped, show])
    }

    pub(super) fn on_splitter_move(&mut self, at: Point) -> Task<Msg> {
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
        Task::none()
    }
}
