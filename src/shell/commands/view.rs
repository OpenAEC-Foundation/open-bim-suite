//! The commands on the view, the camera and measuring.

use super::*;

impl Studio {
    /// How the model shows: the way it is drawn, what is drawn beside it and the panels.
    pub(super) fn view_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let has_grids = self.app.model.as_ref().is_some_and(|m| !m.project.grids.is_empty());
        let key = |c: char| Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false };
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("view.solid", l.text("Volledig", "Solid"), go(Message::Mode(RenderMode::Solid)))
                .icon(small("mesh.surface"), large("mesh.surface"))
                .shortcut(key('4'))
                .mode(app.mode == RenderMode::Solid),
            Command::new("view.wireframe", l.text("Draadmodel", "Wireframe"), go(Message::Mode(RenderMode::Wireframe)))
                .icon(small("mesh.faces"), large("mesh.faces"))
                .shortcut(key('5'))
                .mode(app.mode == RenderMode::Wireframe),
            Command::new("view.edges", l.text("Randen", "Edges"), go(Message::Mode(RenderMode::SolidEdges)))
                .icon(small("mesh.closed"), large("mesh.closed"))
                .shortcut(key('6'))
                .mode(app.mode == RenderMode::SolidEdges),
            Command::new("view.hidden", l.text("Verborgen lijnen", "Hidden line"), go(Message::Mode(RenderMode::HiddenLine)))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .mode(app.mode == RenderMode::HiddenLine),
            Command::new("view.rendered", l.text("Gerenderd", "Rendered"), go(Message::Mode(RenderMode::Rendered)))
                .icon(small("theme.light"), large("theme.light"))
                .detail(l.text("Toont elk vlak met de textuur van zijn materiaal: metselwerk, hout, beton, metaal, dakpannen. Met lucht, zonlicht en schaduw.", "Shows every surface with the texture of its material: brickwork, timber, concrete, metal, roof tiles. With sky, sunlight and shadows."))
                .mode(app.mode == RenderMode::Rendered),
            Command::new("view.shadows", l.text("Schaduw", "Shadows"), go(Message::ToggleAmbient)).icon(small("theme.light"), large("theme.light")).toggle(app.ambient),
            Command::new("view.sun", l.text("Zon", "Sun"), go(Message::ToggleSun)).icon(small("theme.light"), large("theme.light")).toggle(app.sun.on),
            Command::new("view.grid", l.text("Raster", "Grid"), go(Message::ToggleGrid)).icon(small("view.grid"), large("view.grid")).shortcut(key('g')).toggle(app.grid),
            Command::new("view.grid-lines", l.text("Stramien", "Grid lines"), go(Message::ToggleGrids))
                .icon(small("measure.distance"), large("measure.distance"))
                .toggle(app.show_grids && has_grids)
                .enabled(has_grids),
            Command::new("view.grid-dims", l.text("Stramienmaten", "Grid dimensions"), go(Message::ToggleGridDims))
                .icon(small("measure.distance"), large("measure.distance"))
                .toggle(app.grid_dims && has_grids)
                .enabled(has_grids),
            Command::new("view.crop", l.text("Uitsnede", "Crop view"), go(Message::ToggleCropView))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Snijdt het aanzicht bij tot zijn kader: wat erbuiten valt wordt niet getekend. Nog een keer toont alles weer.", "Crops the view to its frame: what lies outside it is not drawn. Once more shows all of it again."))
                .toggle(app.shown_crop().is_some())
                .enabled(app.shown_view().is_some()),
            Command::new("view.crop-region", l.text("Kader tonen", "Show crop region"), go(Message::ToggleCropShown))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .detail(l.text("Toont het kader van de uitsnede in het aanzicht; sleep een greep op een zijde om het kader te verzetten.", "Shows the frame of the crop in the view; drag the grip on a side to move that side."))
                .toggle(app.crop_shown)
                .enabled(app.shown_view().is_some()),
            Command::new("view.levels-3d", l.text("Peilen in 3D", "Levels in 3D"), go(Message::ToggleLevels3d))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .toggle(app.levels_3d)
                .enabled(loaded),
            Command::new("view.thin-lines", l.text("Dunne lijnen", "Thin lines"), go(Message::ToggleThinLines))
                .icon(small("draw.line"), large("draw.line"))
                .detail(l.text("Toont alle lijnen van tekeningen dun op het scherm, hoe ver je ook inzoomt. Op papier en in een PDF houden ze hun eigen dikte.", "Shows every line of a drawing thin on screen, however far you zoom in. On paper and in a PDF they keep their own width."))
                .toggle(app.thin_lines),
            Command::new("view.gizmo", "Gizmo", go(Message::ToggleGizmo(crate::app::kinds::modeller::gizmo::GizmoSwitch::Shown)))
                .icon(small("modeller.axis"), large("modeller.axis"))
                .detail(l.text("De pijlen en ringen van een groep of een selectie tonen. De onderdelen gaan apart aan en uit in de instellingen en rechts bij een groep.", "Show the arrows and rings of a group or a selection. Its parts are switched in the settings and at the right with a group."))
                .toggle(app.gizmo_parts.shown),
            Command::new("view.3d", "3D", Msg::ShowModel3d).icon(small("view.isometric"), large("view.isometric")).detail(l.text("Open de 3D-weergave van het huidige project.", "Open the current project’s 3D view.")),
            Command::new("view.tile", l.text("Naast elkaar", "Side by side"), go(Message::TileViews(l)))
                .icon(small("view.tile"), large("view.tile"))
                .detail(l.text("Zet een tweede open weergave van dit model naast deze, zoals de plattegrond naast 3D (WT). Klik in een helft om daar te werken; nog een keer WT toont er weer één.", "Lays a second open view of this model beside this one, such as the floor plan beside 3D (WT). Click in a half to work there; WT again shows one."))
                .toggle(app.beside.is_some())
                .enabled(loaded && !self.compact()),
            Command::new("view.views-3d", l.text("Weergaven in 3D", "Views in 3D"), go(Message::ToggleViewsIn3d))
                .icon(small("view.saved"), large("view.saved"))
                .toggle(app.views_in_3d || !app.projected.is_empty())
                .enabled(loaded),
            Command::new("view.flip-up", l.text("Z-as omdraaien", "Flip up"), go(Message::ToggleFlipUp))
                .icon(small("transform.flip-vertical"), large("transform.flip-vertical"))
                .toggle(app.flip_up)
                .enabled(loaded),
            Command::new("view.left", l.text("Verkenner", "Explorer"), Msg::ToggleLeft).icon(small("panel.left"), large("panel.left")).shortcut(Shortcut::ctrl('1')).toggle(self.panel_shown(Side::Left)),
            Command::new("view.looks", l.text("Zichtbaarheid en opmaak", "Visibility and look"), Msg::ViewLooks)
                .icon(small("view.saved"), large("view.saved"))
                .detail(l.text("Toont rechts wat deze weergave laat zien, en hoe: per soort element de lijnen, de kleur en de arcering.", "Shows at the right what this view shows, and how: per kind of element its lines, colour and hatch."))
                .enabled(loaded),
            Command::new("view.right", l.text("Eigenschappen", "Properties"), Msg::ToggleRight)
                .icon(small("panel.right"), large("panel.right"))
                .shortcut(Shortcut::ctrl('2'))
                .toggle(self.panel_shown(Side::Right)),
        ]);
    }

    /// Where the camera stands.
    pub(super) fn camera_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let key = |c: char| Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false };
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("camera.fit", l.text("Passend", "Fit"), go(Message::Fit)).icon(small("view.fit"), large("view.fit")).shortcut(key('f')).enabled(loaded),
            Command::new("camera.iso", l.text("Iso", "Iso"), go(Message::Preset(ViewPreset::Iso))).icon(small("view.isometric"), large("view.isometric")).shortcut(key('0')),
            Command::new("camera.top", l.text("Boven", "Top"), go(Message::Preset(ViewPreset::Top))).icon(small("view.top"), large("view.top")).shortcut(key('1')),
            Command::new("camera.front", l.text("Voor", "Front"), go(Message::Preset(ViewPreset::Front))).icon(small("view.front"), large("view.front")).shortcut(key('2')),
            Command::new("camera.right", l.text("Rechts", "Right"), go(Message::Preset(ViewPreset::Right))).icon(small("view.right"), large("view.right")).shortcut(key('3')),
            Command::new("camera.perspective", l.text("Perspectief", "Perspective"), go(Message::Ortho(false)))
                .icon(small("view.orbit"), large("view.orbit"))
                .shortcut(key('p'))
                .mode(!app.camera.ortho),
            Command::new("camera.ortho", l.text("Orthografisch", "Orthographic"), go(Message::Ortho(true)))
                .icon(small("view.zoom-out"), large("view.zoom-out"))
                .shortcut(Shortcut { alt: true, ..key('o') })
                .mode(app.camera.ortho),
        ]);
    }

    /// The IFC structure, the models beside each other, the measurements cleared, the settings.
    pub(super) fn model_view_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("view.ifc", l.text("IFC-structuur", "IFC structure"), go(if app.ifc.shown && !app.ifc.full { Message::CloseIfc } else { Message::OpenIfc }))
                .icon(small("panel.model-tree"), large("panel.model-tree"))
                .toggle(app.ifc.shown)
                .enabled(loaded),
            // (its button opens the list of models, each shown or not)
            Command::new("view.models", l.text("Modellen", "Models"), Msg::RibbonFold(Some("view.models")))
                .icon(small("object.show"), large("object.show"))
                .enabled(app.models.len() > 1),
            Command::new("view.explode", l.text("Uit elkaar", "Explode"), go(Message::ToggleExplode))
                .icon(small("transform.explode"), large("transform.explode"))
                .toggle(app.explode_on)
                .enabled(loaded),
            Command::new("measure.clear-saved", l.text("Metingen wissen", "Clear measurements"), go(Message::ClearMeasurements))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .enabled(!app.measurements.is_empty()),
            Command::new("measure.clear", l.text("Alles wissen", "Clear all"), go(Message::MeasureClear))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .enabled(!app.measure.results.is_empty() || !app.measurements.is_empty() || !app.measure.picks.is_empty()),
            Command::new("app.settings", l.text("Instellingen…", "Settings…"), Msg::Dialog(Some(Dialog::Settings))).icon(small("ui.settings"), large("ui.settings")).shortcut(Shortcut::ctrl(',')).dialog(),
        ]);
    }

    /// The measure tools.
    pub(super) fn measure_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        for tool in Tool::ALL {
            let (id, icon) = match tool {
                Tool::Dimension => ("annotate.dimension", "draw.dimension"),
                Tool::Distance => ("measure.distance", "measure.distance"),
                Tool::Angle => ("measure.angle", "measure.angle"),
                Tool::Area => ("measure.area", "measure.area"),
                Tool::Volume => ("measure.volume", "measure.takeoff"),
                Tool::Polygon => ("measure.polygon", "measure.perimeter"),
                Tool::Note => ("measure.note", "draw.text"),
                Tool::Arrow => ("measure.arrow", "draw.dimension"),
                Tool::Line => ("measure.line", "draw.line"),
                Tool::Cloud => ("measure.cloud", "draw.filled-area"),
            };
            list.push(Command::new(id, tool.label(l), go(Message::Measure(tool))).icon(small(icon), large(icon)).mode(app.measure.tool == Some(tool)).enabled(loaded));
        }
    }
}
