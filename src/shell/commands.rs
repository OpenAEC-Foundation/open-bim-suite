//! Every command of the suite with its default shortcut, one function per group of the ribbon in
//! the modules below this one.

use crate::app::ext::*;
use super::*;

mod analysis;
mod annotate;
mod cloud;
mod docs;
mod file;
mod modeller;
mod pages;
mod products;
mod project;
mod selection;
mod services;
mod site;
mod sketch;
mod validator;
mod view;

impl Studio {
    /// Every command of the viewer with its default shortcut: the ribbon, the title bar, the
    /// Bestand page and the keyboard all use this list.
    pub(super) fn default_commands(&self) -> Vec<Command<Msg>> {
        let mut list = Vec::new();
        self.file_commands(&mut list);
        self.view_commands(&mut list);
        self.camera_commands(&mut list);
        self.section_commands(&mut list);
        self.selection_commands(&mut list);
        self.section_range_commands(&mut list);
        self.docs_commands(&mut list);
        self.page_commands(&mut list);
        self.site_commands(&mut list);
        self.document_commands(&mut list);
        self.model_view_commands(&mut list);
        self.connect_commands(&mut list);
        self.rebar_commands(&mut list);
        self.join_commands(&mut list);
        #[cfg(target_arch = "wasm32")]
        self.render_page_commands(&mut list);
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        self.clash_commands(&mut list);
        self.roof_commands(&mut list);
        self.sketch_commands(&mut list);
        self.free_commands(&mut list);
        self.change_commands(&mut list);
        self.project_commands(&mut list);
        self.annotate_commands(&mut list);
        self.tool_commands(&mut list);
        self.service_commands(&mut list);
        self.linear_commands(&mut list);
        self.measure_commands(&mut list);
        self.product_commands(&mut list);
        self.cloud_commands(&mut list);
        self.analysis_commands(&mut list);
        self.field_commands(&mut list);
        self.cloud_color_commands(&mut list);
        self.validator_commands(&mut list);
        #[cfg(not(target_arch = "wasm32"))]
        self.plugin_commands(&mut list);
        list
    }

    /// The commands with the user's own shortcuts.
    pub(super) fn commands(&self) -> Vec<Command<Msg>> {
        let mut commands = self.default_commands();
        if self.product() == Product::Viewer {
            for command in &mut commands {
                if let Msg::App(message) = &command.message {
                    command.enabled &= message.allowed_in_viewer();
                }
            }
        }
        // in the Modeller the tooltip of a command names the letters that give it (WA, MV, ...)
        self.with_own_keys(&mut commands);
        commands
    }

    pub(super) fn command(&self, id: &str) -> Command<Msg> {
        let mut kept = self.commands_kept.lock().unwrap_or_else(|e| e.into_inner());
        if kept.is_none() {
            // (made with the lock let go: the list asks for nothing of it)
            drop(kept);
            let _timing = crate::frame_log::canvas("Commands");
            let made = self.commands();
            kept = self.commands_kept.lock().unwrap_or_else(|e| e.into_inner());
            *kept = Some(std::sync::Arc::new(made));
        }
        kept.as_ref().and_then(|all| all.iter().find(|c| c.id == id)).cloned().unwrap_or_else(|| panic!("command {id}"))
    }

    /// The commands of the view being built, made once for it.
    pub(super) fn commands_of_view(&self) -> std::sync::Arc<Vec<Command<Msg>>> {
        let _ = self.command("file.open");
        self.commands_kept.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
    }
}
