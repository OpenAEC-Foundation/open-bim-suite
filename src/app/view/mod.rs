mod composed;
pub use composed::ComposedExt;
mod panels;
pub use panels::PanelsExt;
mod ribbon;
pub use ribbon::RibbonExt;
mod status;
pub use status::StatusExt;
mod refusal;
use refusal::refusal_text;
mod viewport;
pub use viewport::ViewportExt;

use super::*;
use super::column;
use crate::app::ext::*;

#[easy_ext::ext(ViewExt)]
pub impl App {
    fn view(&self) -> Element<'_, Message> {
        let p = self.theme.palette();
        let body = row![]
            .push(self.show_layers.then(|| self.layers_panel(p)))
            .push(self.workspace_view(p, standalone_language()))
            .push(self.show_properties.then(|| self.properties_panel(p)))
            .height(Fill);
        column![self.ribbon(p), body, self.status_bar(p)].into()
    }
}
