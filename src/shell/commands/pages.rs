//! The commands of the products that are a page.

use super::*;

impl Studio {
    /// The products that are a page inside the window: loaded anew, or opened in the browser.
    pub(super) fn page_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        list.extend([
            Command::new("planner.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("planner.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
            Command::new("pdf.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("pdf.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
            Command::new("energy.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("energy.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
            Command::new("pileplan.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("pileplan.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
            Command::new("fem.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("fem.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
            Command::new("calcsheet.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("calcsheet.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
            Command::new("calc.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("calc.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
            Command::new("geotechnics.reload", l.text("Vernieuwen", "Refresh"), Msg::PlannerReload).icon(small("view.reset-camera"), large("view.reset-camera")),
            Command::new("geotechnics.browser", l.text("In browser openen", "Open in browser"), Msg::PlannerBrowser).icon(small("file.import"), large("file.import")),
        ]);
    }
}
