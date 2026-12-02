mod panels;
mod ribbon;
mod status;
mod viewport;

use super::*;
use super::column;

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let p = self.theme.palette();
        let body = row![]
            .push(self.show_layers.then(|| self.layers_panel(p)))
            .push(self.workspace_view(p, standalone_language()))
            .push(self.show_properties.then(|| self.properties_panel(p)))
            .height(Fill);
        column![self.ribbon(p), body, self.status_bar(p)].into()
    }
}
