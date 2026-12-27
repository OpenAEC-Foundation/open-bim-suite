//! The commands on the project's views and sheets.

use super::*;

impl Studio {
    /// The project's levels, grids, views, sheets and library.
    pub(super) fn project_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        // the project's levels, views, sheets and library
        use crate::document::PlanKind;
        let plan = |id: &'static str, label: &'static str, kind: PlanKind| {
            Command::new(id, label, go(Message::PickLevelFor((app.views_picker != Some(kind)).then_some(kind)))).icon(small("drawing.plan"), large("drawing.plan")).mode(app.views_picker == Some(kind)).enabled(loaded)
        };
        for view in crate::app::IfcView::ALL {
            list.push(
                Command::new(view.command(), view.label(l), go(Message::IfcView(view)))
                    .icon(small("panel.model-tree"), large("panel.model-tree"))
                    .mode(app.ifc.shown && app.ifc.view == view)
                    .enabled(loaded),
            );
        }
        list.push(Command::new("project.level", l.text("Bouwlaagpeil", "Level datum"), go(Message::NewLevel(l.text("Niveau", "Level")))).icon(small("modeller.level"), large("modeller.level")).enabled(loaded));
        // every grid line of the modelled project picked at once, and the picked ones pinned
        // (locked) or released: a locked grid line keeps its place, its length and its name
        let grids_in_project = !app.modeller.model.grids().is_empty();
        let all_locked = app.picked_grids_locked();
        list.push(
            Command::new("grid.select-all", l.text("Alle stramienen", "All grid lines"), go(Message::GridSelectAll))
                .icon(small("view.grid"), large("view.grid"))
                .shortcut(Shortcut::ctrl('a'))
                .enabled(grids_in_project),
        );
        list.push(
            Command::new("grid.lock", if all_locked { l.text("Ontgrendelen", "Unlock") } else { l.text("Vergrendelen", "Lock") }, go(Message::GridLock))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .toggle(all_locked)
                .enabled(!app.picked_modelled_grids().is_empty()),
        );
        // a grid line of the modelled project: two clicks on the work plane
        list.push(Command::new("project.grid", l.text("Stramienas", "Grid axis"), go(Message::GridTool)).icon(small("modeller.axis"), large("modeller.axis")).mode(app.modeller.grid_tool).enabled(app.modeller.shown.is_some()));
        list.push(
            Command::new("project.zero-cube", l.text("Nulpuntkubus", "Zero-point cube"), go(Message::ZeroCube))
                .icon(small("object.add"), large("object.add"))
                .detail(l.text("Een kubus van 1 m met zijn hoek op het nulpunt, die meegaat in elk bestand dat je uitwisselt.", "A cube of 1 m with its corner on the zero point, which goes along in every file you exchange."))
                .enabled(app.modeller.shown.is_some()),
        );
        list.push(plan("project.floor-plan", l.text("Plattegrond", "Floor plan"), PlanKind::Floor));
        list.push(plan("project.structural-plan", l.text("Constructieplan", "Structural plan"), PlanKind::Structural));
        list.push(plan("project.pile-plan", l.text("Palenplan", "Pile plan"), PlanKind::StructuralUp).detail(l.text("De constructie van onderaf gezien, getekend als van boven: palen en funderingsbalken.", "The structure seen from below, drawn as from above: piles and foundation beams.")));
        list.push(plan("project.ceiling-plan", l.text("Plafondplan", "Ceiling plan"), PlanKind::Ceiling));
        list.push(Command::new("project.sheet", l.text("Tekenblad", "Sheet"), go(Message::NewSheet(l.text("Tekenblad", "Sheet")))).icon(small("drawing.sheet-new"), large("drawing.sheet-new")).enabled(loaded));
        let sheets = !app.document.sheets().is_empty();
        list.push(
            Command::new("project.booklet", l.text("Boekje", "Booklet"), go(Message::ShowBooklet))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Alle tekenbladen onder elkaar in één tab, met hun titelblokken om in te vullen.", "Every sheet one under the other in one tab, with their title blocks to fill in."))
                .enabled(sheets),
        );
        list.push(
            Command::new("sheets.export", l.text("Bladen exporteren…", "Export sheets…"), Msg::Dialog(Some(Dialog::SheetsExport)))
                .icon(small("file.save-as"), large("file.save-as"))
                .detail(l.text("Meerdere sheets tegelijk: als één PDF om te printen, of een PDF, DWG, DXF of SVG per sheet.", "Several sheets at once: as one PDF to print, or a PDF, DWG, DXF or SVG per sheet."))
                .dialog()
                .enabled(!app.exportable_sheets().is_empty()),
        );
        list.push(
            Command::new("project.booklet-pdf", l.text("Boekje als PDF", "Booklet as PDF"), go(Message::ExportBooklet))
                .icon(small("file.save-as"), large("file.save-as"))
                .detail(l.text("Alle tekenbladen als één PDF, een pagina per blad.", "Every sheet as one PDF, a page per sheet."))
                .dialog()
                .enabled(sheets),
        );
        list.push(
            Command::new("project.library", l.text("Bibliotheek", "Library"), go(Message::ExplorerTab(crate::app::ExplorerTab::Library)))
                .icon(small("construction.library"), large("construction.library"))
                .mode(app.explorer_tab == crate::app::ExplorerTab::Library),
        );
    }
}
