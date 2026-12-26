use crate::app::ext::*;
use super::*;

impl Studio {
    /// Every command of the viewer with its default shortcut: the ribbon, the title bar, the
    /// Bestand page and the keyboard all use this list.
    pub(super) fn default_commands(&self) -> Vec<Command<Msg>> {
        let l = self.l();
        let app = &self.app;
        let loaded = app.model.is_some();
        let has_grids = app.model.as_ref().is_some_and(|m| !m.project.grids.is_empty());
        let key = |c: char| Shortcut { key: ShortcutKey::Char(c), ctrl: false, shift: false, alt: false };
        let go = |m: Message| Msg::App(m);
        let hairpins = match app.hairpin_wall() {
            Some(wall) => Message::Reinforcement(crate::app::reinforcement::Action::Hairpins(wall)),
            None => Message::RebarTool(crate::app::rebar::RebarTool::Hairpins),
        };
        let mut list = vec![
            // an empty project to model in, with a first level; beside a model it opens in a tab of its own
            Command::new("file.new", l.text("Nieuw", "New"), go(Message::NewModel(l.text("Niveau 0", "Level 0")))).icon(small("file.new"), large("file.new")).shortcut(Shortcut::ctrl('n')),
            Command::new("file.open", l.text("Openen…", "Open…"), go(Message::OpenDialog)).icon(small("file.open"), large("file.open")).shortcut(Shortcut::ctrl('o')).dialog(),
            // a model kept as a folder: a Tekla model folder, an Allplan project
            Command::new("file.open-folder", l.text("Map openen…", "Open folder…"), go(Message::OpenFolderDialog)).icon(small("file.open"), large("file.open")).dialog(),
            Command::new("file.add", l.text("Toevoegen…", "Add…"), go(Message::AddDialog))
                .icon(small("file.import"), large("file.import"))
                .shortcut(Shortcut::ctrl_shift('o'))
                .dialog(),
            Command::new("file.save", l.text("Opslaan", "Save"), go(Message::Save))
                .icon(small("file.save-as"), large("file.save-as"))
                .shortcut(Shortcut::ctrl('s'))
                .enabled(loaded),
            Command::new("file.save-as", if app.models.len() > 1 { l.text("Opslaan als samengevoegd model…", "Save as merged model…") } else { l.text("Opslaan als…", "Save as…") }, go(Message::SaveDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .shortcut(Shortcut::ctrl_shift('s'))
                .enabled(loaded)
                .detail(if app.models.len() > 1 { l.text("Schrijft alle modellen als één model; de bronmodellen blijven alleen herkenbaar aan de eigenschap SourceModel van elk element", "Writes all models as one model; the source models stay known only by the SourceModel property of each element") } else { "" })
                .dialog(),
            Command::new("file.save-project", if app.models.len() > 1 { l.text("Opslaan als federatief project…", "Save as federated project…") } else { l.text("Project opslaan…", "Save project…") }, go(Message::SaveProjectDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded)
                .detail(l.text("Houdt elk bronmodel apart: het projectbestand noemt de bestanden en bewaart plaats, zichtbaarheid, discipline, regels en kaarten, en kopieert niets", "Keeps every source model apart: the project file names the files and keeps their place, visibility, discipline, rules and cards, and copies nothing"))
                .dialog(),
            Command::new("file.render", l.text("Renderen…", "Render…"), go(Message::RenderDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && cfg!(not(target_arch = "wasm32")))
                .detail(l.text("Schrijft een afbeelding van het model zoals het beeld het toont (Blender rendert hem)", "Writes an image of the model as the view shows it (Blender renders it)"))
                .dialog(),
            Command::new("file.build-film", l.text("Bouwfilm…", "Build film…"), go(Message::BuildFilmDialog))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && cfg!(not(target_arch = "wasm32")))
                .detail(l.text("Schrijft een film waarin het model wordt opgebouwd (Blender rendert hem)", "Writes a film in which the model is built up (Blender renders it)"))
                .dialog(),
            Command::new("agents.show", l.text("Agents tonen", "Show agents"), go(Message::Crew(crate::app::common::crew::CrewMessage::Toggle)))
                .icon(small("view.saved"), large("view.saved"))
                .detail(l.text("Wat een AI via MCP maakt, zie je agents met naam en kleur in de 3D-weergave, de plattegronden en de tekenbladen neerzetten; Esc zet alles er in een keer", "What an AI makes over MCP is put in place by agents with a name and a colour, in the 3D view, the floor plans and the sheets; Esc puts it all there at once"))
                .toggle(app.crew.on),
            Command::new("agents.play", l.text("Agents laten bouwen", "Let agents build"), go(Message::Crew(crate::app::common::crew::CrewMessage::Play)))
                .icon(small("view.saved"), large("view.saved"))
                .enabled(loaded)
                .detail(l.text("Tien agents bouwen het project nog eens voor je op: het model, de maatlijnen en de tekenbladen", "Ten agents build the project once more for you: the model, the dimensions and the sheets")),
            Command::new("agents.film", l.text("Film van agents…", "Film of agents…"), go(Message::Crew(crate::app::common::crew::CrewMessage::FilmDialog)))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded && cfg!(not(target_arch = "wasm32")))
                .detail(l.text("Schrijft een video (MP4) waarin tien agents het project opbouwen; ffmpeg moet geïnstalleerd zijn", "Writes a video (MP4) in which ten agents build the project; ffmpeg has to be installed"))
                .dialog(),
            Command::new("file.export-step", l.text("Exporteren als STEP…", "Export STEP…"), go(Message::ExportStep))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(self.product() == Product::Modeller && !self.app.modeller.model.is_empty())
                .detail(l.text("Schrijft de gemodelleerde elementen als exacte solids voor CAD: ronde kolommen en gebogen randen als echte cilinders en bogen", "Writes the modelled elements as exact solids for CAD: round columns and bowed edges as true cylinders and arcs"))
                .dialog(),
            Command::new("file.export-ifc4x3", l.text("Exporteren als IFC 4x3…", "Export IFC 4x3…"), go(Message::SaveIfcDialog(crate::export::IfcSchema::Ifc4x3)))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(loaded)
                .dialog(),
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
            Command::new("section.box", l.text("Doorsnedebox", "Section box"), go(Message::ToggleSection)).icon(small("section.box"), large("section.box")).toggle(app.section_on).enabled(loaded),
            Command::new("section.plane", l.text("Doorsnedevlak", "Section plane"), go(Message::TogglePlane))
                .icon(small("section.plane-z"), large("section.plane-z"))
                .toggle(app.plane.is_some() || app.plane_picking)
                .enabled(loaded),
            Command::new("section.flip", l.text("Omdraaien", "Flip"), go(Message::FlipPlane)).icon(small("transform.mirror"), large("transform.mirror")).enabled(app.plane.is_some()),
            Command::new("edit.undo", l.text("Ongedaan maken", "Undo"), go(Message::Undo)).icon(small("edit.undo"), large("edit.undo")).shortcut(Shortcut::ctrl('z')).enabled(app.can_undo()),
            Command::new("edit.redo", l.text("Opnieuw", "Redo"), go(Message::Redo)).icon(small("edit.redo"), large("edit.redo")).shortcut(Shortcut::ctrl('y')).enabled(app.can_redo()),
            Command::new("selection.layer", l.text("Laag selecteren", "Select layer"), go(Message::SelectLayerOfSelection))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .enabled(!app.sel.is_empty()),
            Command::new("selection.instances", l.text("Alle exemplaren selecteren", "Select all instances"), go(Message::ContextMenu(crate::app::MenuItem::SelectInstances)))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .detail(l.text("Selecteert alle elementen van hetzelfde type als wat geselecteerd is, in het hele project: alle deuren van dit deurtype, alle wanden van dit wandtype.", "Selects every element of the same type as what is selected, in the entire project: all doors of this door type, all walls of this wall type."))
                .enabled(app.instance_key().is_some()),
            Command::new("selection.instances-view", l.text("Exemplaren in aanzicht", "Instances in view"), go(Message::ContextMenu(crate::app::MenuItem::SelectInstancesInView)))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .detail(l.text("Selecteert alle elementen van hetzelfde type die het aanzicht nu toont.", "Selects every element of the same type that the view shows now."))
                .enabled(app.instance_key().is_some()),
            Command::new("frames.select", l.text("Kozijnen selecteren", "Select frames"), go(Message::SelectFrames))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .enabled(app.model.is_some()),
            Command::new("frames.take-over", l.text("Kozijnen overnemen", "Take frames over"), go(Message::TakeFramesOver))
                .icon(small("object.show"), large("object.show"))
                .enabled(app.model.is_some()),
            Command::new("object.hide", l.text("Verbergen", "Hide"), go(Message::HideSelection))
                .icon(small("object.hide"), large("object.hide"))
                .shortcut(key('h'))
                .enabled(app.has_selection()),
            Command::new("object.isolate", l.text("Isoleren", "Isolate"), go(Message::IsolateSelection))
                .icon(small("object.show"), large("object.show"))
                .shortcut(key('i'))
                .enabled(app.has_selection()),
            Command::new("object.show-all", l.text("Alles tonen", "Show all"), go(Message::ShowAllElements))
                .icon(small("object.show"), large("object.show"))
                .shortcut(Shortcut::ctrl_shift('h'))
                .enabled(!app.hidden.is_empty()),
            Command::new("object.reveal-hidden", l.text("Verborgen elementen tonen", "Reveal hidden elements"), go(Message::ToggleRevealHidden))
                .icon(small("object.show"), large("object.show"))
                .detail(l.text("Toont wat verborgen is in magenta en de rest vervaagd, zodat je ziet wat het aanzicht weglaat. Selecteer een verborgen element en kies Zichtbaar maken om het terug te halen.", "Shows what is hidden in magenta and the rest faint, so you see what the view leaves out. Select a hidden element and choose Unhide to bring it back."))
                .toggle(app.reveal_hidden)
                .enabled(loaded),
            Command::new("object.unhide", l.text("Zichtbaar maken", "Unhide"), go(Message::UnhideSelection))
                .icon(small("object.show"), large("object.show"))
                .detail(l.text("Haalt de geselecteerde verborgen elementen terug in het aanzicht.", "Brings the selected hidden elements back into the view."))
                .enabled(app.selection_hidden()),
            Command::new("section.selection", l.text("Om selectie", "To selection"), go(Message::SectionToSelection))
                .icon(small("section.fit-selection"), large("section.fit-selection"))
                .enabled(!app.selection.is_empty()),
            Command::new("section.fill", l.text("Snijvlak vullen", "Fill cut"), go(Message::ToggleSectionFill))
                .icon(small("section.clear"), large("section.clear"))
                .toggle(app.section_fill)
                .enabled(app.section_on || app.plane.is_some()),
            Command::new("section.reset", l.text("Herstellen", "Reset"), go(Message::ResetSection))
                .icon(small("section.reset-box"), large("section.reset-box"))
                .enabled(app.section_on || app.plane.is_some()),
            // Docs: the project folder, and opening and linking the picked document
            Command::new("docs.folder", l.text("Projectmap", "Project folder"), go(Message::Docs(crate::app::DocsMessage::Choose))).icon(small("project.folder"), large("project.folder")),
            // FM: readings read from a CSV file, and the model coloured by the temperatures (or off)
            Command::new("fm.import", l.text("CSV inlezen", "Read CSV"), go(Message::Fm(crate::app::fm::Event::Import))).icon(small("file.import"), large("file.import")),
            Command::new(
                "fm.colour",
                l.text("Kleuren op meetwaarde", "Colour by reading"),
                go(Message::Fm(crate::app::fm::Event::Show(if app.fm.shown.is_some() { None } else { Some(crate::app::fm::SensorKind::Temperature) }))),
            )
            .icon(small("theme.light"), large("theme.light"))
            .toggle(app.fm.shown.is_some()),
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
            Command::new("gis.map", l.text("Kaart laden", "Load map"), go(Message::Gis(crate::app::GisMessage::Map(crate::app::MapMessage::Fetch(l))))).icon(small("view.top"), large("view.top")).detail(l.text("Legt de kaart die in het tabblad GIS rechts gekozen is onder het project: de achtergrondkaart, de luchtfoto of een eigen WMS-dienst.", "Lays the map chosen in the GIS tab on the right under the project: the background map, the aerial photograph or a WMS service of your own.")),
            Command::new("geo.fetch", l.text("Sonderingen laden", "Load soundings"), go(Message::Gis(crate::app::GisMessage::Geo(crate::app::GeoMessage::Fetch(l))))).icon(small("draw.coordinate"), large("draw.coordinate")).detail(l.text("Haalt de sonderingen rond de plek op uit de Basisregistratie Ondergrond en zet ze in het model.", "Fetches the soundings around the place from the Dutch register of the subsurface and puts them in the model.")),
            Command::new("geo.borings", l.text("Boringen laden", "Load borings"), go(Message::Gis(crate::app::GisMessage::Geo(crate::app::GeoMessage::FetchBorings(l))))).icon(small("pile.columns"), large("pile.columns")).detail(l.text("Haalt de geotechnische boringen rond de plek op uit de Basisregistratie Ondergrond en zet ze in het model.", "Fetches the geotechnical borings around the place from the Dutch register of the subsurface and puts them in the model.")),
            Command::new("geo.open-borings", l.text("GEF openen", "Open GEF"), go(Message::Gis(crate::app::GisMessage::Geo(crate::app::GeoMessage::PickBorings(l))))).icon(small("file.import"), large("file.import")).detail(l.text("Opent boringen uit GEF-bestanden en zet ze in het model.", "Opens borings from GEF files and puts them in the model.")).dialog(),
            Command::new("geo.model", l.text("Ondergrondmodel", "Ground model"), go(Message::Gis(crate::app::GisMessage::Geo(crate::app::GeoMessage::Model(l))))).icon(small("mesh.closed"), large("mesh.closed")).detail(l.text("Maakt een 3D-model van de ondergrond uit de geladen boringen: elke plek krijgt de lagen van de dichtstbijzijnde boring.", "Makes a 3D model of the ground of the borings loaded: every place takes the layers of the nearest boring.")),
            Command::new("geo.open", l.text("GEF openen", "Open GEF"), go(Message::Gis(crate::app::GisMessage::Geo(crate::app::GeoMessage::Pick(l))))).icon(small("file.import"), large("file.import")).detail(l.text("Opent sonderingen uit GEF-bestanden en zet ze in het model.", "Opens soundings from GEF files and puts them in the model.")).dialog(),
            Command::new("gis.surroundings", l.text("Omgeving laden", "Load surroundings"), go(Message::Gis(crate::app::GisMessage::Fetch(l)))).icon(small("drawing.plan"), large("drawing.plan")).detail(l.text("Haalt de percelen en panden rond de plek op die in het tabblad GIS rechts gekozen is.", "Fetches the parcels and buildings around the place chosen in the GIS tab on the right.")),
            Command::new("gis.terrain", l.text("Terrein laden", "Load terrain"), go(Message::Gis(crate::app::GisMessage::Terrain(crate::app::TerrainMessage::Fetch(l))))).icon(small("mesh.surface"), large("mesh.surface")).detail(l.text("Haalt het maaiveld rond de plek op, met hoogtelijnen.", "Fetches the ground around the place, with contours.")),
            Command::new("gis.points", l.text("Oppervlak uit punten", "Surface from points"), go(Message::Gis(crate::app::GisMessage::Terrain(crate::app::TerrainMessage::Pick(l))))).icon(small("file.import"), large("file.import")).detail(l.text("Maakt een oppervlak met hoogtelijnen van een puntenbestand van een landmeter.", "Makes a surface with contours of a surveyor's file of points.")),
            Command::new("gis.rain", l.text("Regenwater", "Rainwater"), go(Message::Gis(crate::app::GisMessage::Terrain(crate::app::TerrainMessage::Rain(l)))))
                .icon(small("site.rain"), large("site.rain"))
                .enabled(app.kept_surface().is_some())
                .detail(l.text("Laat zien waar regen over het geladen terrein heen loopt en waar plassen blijven staan.", "Shows where rain runs over the terrain loaded and where pools stay.")),
            Command::new("docs.refresh", l.text("Vernieuwen", "Refresh"), go(Message::Docs(crate::app::DocsMessage::Refresh)))
                .icon(small("view.reset-camera"), large("view.reset-camera"))
                .enabled(app.docs.folder.is_some()),
            Command::new("docs.leave", l.text("Loslaten", "Let go"), go(Message::Docs(crate::app::DocsMessage::Leave)))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .enabled(app.docs.folder.is_some()),
            Command::new("docs.open", l.text("Openen in de suite", "Open in the suite"), go(Message::Docs(crate::app::DocsMessage::OpenModel { add: false })))
                .icon(small("file.open"), large("file.open"))
                .enabled(app.docs_reads_picked()),
            Command::new("docs.open-outside", l.text("Openen in programma", "Open in its program"), go(Message::Docs(crate::app::DocsMessage::OpenOutside)))
                .icon(small("file.import"), large("file.import"))
                .enabled(app.docs_picked().is_some()),
            Command::new("docs.reveal", l.text("Tonen in map", "Show in folder"), go(Message::Docs(crate::app::DocsMessage::Reveal)))
                .icon(small("panel.left"), large("panel.left"))
                .enabled(app.docs_picked().is_some()),
            Command::new("docs.save", l.text("Model opslaan in projectmap", "Save model in project folder"), go(Message::Docs(crate::app::DocsMessage::Save)))
                .icon(small("file.save-as"), large("file.save-as"))
                .enabled(app.docs_save_target().is_some()),
            Command::new("docs.link", l.text("Koppelen aan selectie", "Link to selection"), go(Message::Docs(crate::app::DocsMessage::Link)))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.docs_can_link()),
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
            Command::new("model.new", l.text("Nieuw model", "New model"), go(Message::NewModel(l.text("Niveau 0", "Level 0")))).icon(small("object.add"), large("object.add")),
            // the Select tool of the Modeller: on when no other tool is
            Command::new("model.select", l.text("Selecteren", "Select"), go(Message::SelectTool))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .mode(app.selecting())
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.butt", if app.selected_node_kind().is_some() {l.text("Knoop", "Join node")} else {l.text("Stomp", "Butt")}, go(Message::Connect(bim_core::ConnectionKind::Butt, l.text("Verbinding", "Connection"))))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_joinable() || app.selected_node_kind().is_some()),
            Command::new("model.butt-profile", l.text("Stomp op profiel", "Butt to profile"), go(Message::Connect(bim_core::ConnectionKind::ButtToProfile, l.text("Verbinding", "Connection"))))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_node_kind().map_or_else(|| app.selected_linear()==2, |k| k.is_member())),
            Command::new("model.apart", l.text("Los", "Apart"), go(Message::Connect(bim_core::ConnectionKind::Apart, l.text("Verbinding", "Connection"))))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .enabled(app.selected_joinable()),
            Command::new("model.connector", l.text("Verbinder", "Connector"), go(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Open(!app.modeller.connectors.open))))
                .icon(small("construction.library"), large("construction.library"))
                .mode(app.modeller.connectors.open)
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.connect-frame", l.text("Verbind skelet", "Connect frame"), go(Message::ConnectFrame))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.modeller.model.len() > 1),
            Command::new("model.end-plate", l.text("Kopplaat", "End plate"), go(Message::Connect(bim_core::ConnectionKind::EndPlate(bim_core::join::EndPlate::default()), l.text("Kopplaat", "End plate"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_node_kind().map_or_else(|| app.selected_linear()==2, |k| k.is_member())),
            Command::new("model.fin-plate", l.text("Lip", "Fin plate"), go(Message::Connect(bim_core::ConnectionKind::FinPlate(bim_core::join::FinPlate::default()), l.text("Lip", "Fin plate"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_node_kind().map_or_else(|| app.selected_linear()==2, |k| k.is_member())),
            Command::new("model.splice", l.text("Stuik", "Splice"), go(Message::Connect(bim_core::ConnectionKind::Splice(bim_core::join::EndPlate::default()), l.text("Stuik", "Splice"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_linear() == 2),
            Command::new("model.base-plate", l.text("Voetplaat", "Base plate"), go(Message::Connect(bim_core::ConnectionKind::BasePlate(bim_core::join::BasePlate::default()), l.text("Voetplaat", "Base plate"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_linear() == 2),
            // the Reinforcement tool: a click gives a member its bars, a slab or a wall its nets
            Command::new("model.rebar", l.text("Wapening", "Reinforcement"), go(Message::RebarTool(crate::app::rebar::RebarTool::Usual)))
                .icon(small("mesh.surface"), large("mesh.surface"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Usual))
                .enabled(app.modeller.shown.is_some()),
            // over a stretch or along a line, with two clicks
            Command::new("model.rebar-stirrups", l.text("Beugels", "Stirrups"), go(Message::RebarTool(crate::app::rebar::RebarTool::Stirrups)))
                .icon(small("mesh.closed"), large("mesh.closed"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Stirrups))
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.rebar-extra", l.text("Bijleg", "Extra bars"), go(Message::RebarTool(crate::app::rebar::RebarTool::Bars)))
                .icon(small("draw.line"), large("draw.line"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Bars))
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.rebar-hairpins", l.text("Haarspelden", "Hairpins"), go(hairpins))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Hairpins))
                .enabled(app.modeller.shown.is_some()),
            // nets over a part of a slab, drawn on it
            Command::new("model.rebar-area", l.text("Vlakwapening", "Area reinforcement"), go(Message::RebarTool(crate::app::rebar::RebarTool::Area)))
                .icon(small("draw.filled-area"), large("draw.filled-area"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Area))
                .enabled(app.modeller.shown.is_some()),
            // the concrete cover of a face: a click on it gives it the cover chosen
            Command::new("model.rebar-cover", l.text("Dekking", "Cover"), go(Message::RebarTool(crate::app::rebar::RebarTool::Cover)))
                .icon(small("mesh.surface"), large("mesh.surface"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Cover))
                .enabled(app.modeller.shown.is_some()),
            // a hairpin area drawn on the face of the wall selected (its areas are picked in the view)
            Command::new("model.rebar-hairpin-area", l.text("Haarspeldgebied", "Hairpin area"), go(Message::Reinforcement(crate::app::modeller::reinforcement::Action::Hairpins(app.hairpin_wall().unwrap_or(bim_core::ElementId(0))))))
                .icon(small("draw.filled-area"), large("draw.filled-area"))
                .enabled(app.hairpin_wall().is_some())
                .detail(l.text("Tekent een haarspeldgebied op het vlak van de geselecteerde wand", "Draws a hairpin area on the face of the selected wall")),
            Command::new("model.cut", l.text("Uitsparen", "Cut"), go(Message::Connect(bim_core::ConnectionKind::Cut, l.text("Uitsparing", "Cut-out"))))
                .icon(small("edit.cut"), large("edit.cut"))
                .enabled(app.selected_bodies() == 2),
            Command::new("model.join-again", l.text("Opnieuw verbinden", "Join again"), go(Message::JoinAgain))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_linear() > 0)
                .detail(l.text("Verbindt de geselecteerde staven met alles waar ze op aansluiten; een poer blijft heel en de balk stopt ertegen", "Joins the selected members with all they meet; a pile cap stays whole and the beam stops at it")),
            Command::new("model.mitre", l.text("Verstek", "Mitre"), go(Message::Connect(bim_core::ConnectionKind::Mitre, l.text("Verbinding", "Connection"))))
                .icon(small("draw.l-shape"), large("draw.l-shape"))
                .enabled(app.selected_linear() == 2),
            // a wall and a slab, or two slabs, joined along the line they meet at
            Command::new("model.join-planes", l.text("Vlakken", "Planes"), go(Message::JoinPlanes(l.text("Verbinding", "Connection"))))
                .icon(small("draw.l-shape"), large("draw.l-shape"))
                .enabled(app.selected_planars()),
            // two elements with faces in one plane: the second follows the first
            Command::new("model.keep-flush", l.text("Gelijk houden", "Keep flush"), go(Message::TieSelected))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.tie_wanted().is_some()),
            // three or more walls meeting at one point: one runs through, or all are mitred
            Command::new("model.walls-through", l.text("Eén loopt door", "One runs through"), go(Message::JoinWallsThrough(l.text("Verbinding", "Connection"))))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_wall_node()),
            Command::new("model.walls-mitre", l.text("Alles verstek", "All mitred"), go(Message::JoinWallsMitre(l.text("Verbinding", "Connection"))))
                .icon(small("draw.l-shape"), large("draw.l-shape"))
                .enabled(app.selected_wall_node()),
            Command::new("model.edit", l.text("Bewerken", "Edit"), go(Message::EditMode))
                .icon(small("object.edit"), large("object.edit"))
                .toggle(app.modeller.edit.is_some() || app.modeller.sketch.is_some())
                .enabled(app.wants_tab()),
            Command::new("model.group", l.text("Groeperen", "Group"), go(Message::ModelKey(crate::app::modeller::keys::ModelKey::Group, l)))
                .icon(small("section.fit-selection"), large("section.fit-selection"))
                .detail(l.text("Maakt van de geselecteerde elementen één groep: samen te selecteren, verplaatsen en kopiëren.", "Makes the selected elements one group: picked, moved and copied as one."))
                .enabled(app.selected_modelled().len() > 1),
            Command::new("model.ungroup", l.text("Groep opheffen", "Ungroup"), go(Message::ModelKey(crate::app::modeller::keys::ModelKey::Ungroup, l)))
                .icon(small("section.reset-box"), large("section.reset-box"))
                .detail(l.text("Heft de groep van de selectie op; de elementen blijven staan.", "Takes the group of the selection apart; its elements stay."))
                .enabled(app.selected_modelled().iter().any(|id| app.modeller.model.group_of(*id).is_some())),
            Command::new("model.number", l.text("Nummeren", "Number"), go(Message::Explorer(crate::app::kinds::modeller::explorer::ExplorerMessage::Numbering(crate::app::kinds::modeller::numbering::NumberingMessage::Open(None)))))
                .icon(small("data.table"), large("data.table"))
                .detail(l.text("Geeft de selectie, of alle elementen, een nummer in de volgorde waarin ze in het gebouw staan.", "Gives the selection, or every element, a number in the order they stand in the building."))
                .toggle(app.modeller.numbering.is_some())
                .enabled(!app.modeller.model.is_empty()),
            Command::new("model.delete", l.text("Verwijderen", "Delete"), go(Message::DeletePicked))
                .icon(small("edit.delete"), large("edit.delete"))
                .enabled(!app.selected_modelled().is_empty() || !app.picked_modelled_grids().is_empty() || app.mark_pick.is_some()),
        ];
        // in an environment with Blender (the web app): a render of the file opened from Docs
        #[cfg(target_arch = "wasm32")]
        if crate::host::renders() {
            list.push(
                Command::new("file.render-blender", l.text("Renderen met Blender", "Render with Blender"), go(Message::BlenderRender))
                    .icon(small("mesh.surface"), large("mesh.surface"))
                    .enabled(crate::host::can_render()),
            );
        }
        // through the clashes with the keys: the next and the one before, accept, reject, issue
        // (the Validator's, which the web build leaves out)
        #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
        list.extend([
            Command::new("clash.next", l.text("Volgende clash", "Next clash"), go(Message::Collab(crate::app::collab::Event::Step(1)))).shortcut(key('j')).enabled(!app.collab.clashes.is_empty()),
            Command::new("clash.previous", l.text("Vorige clash", "Previous clash"), go(Message::Collab(crate::app::collab::Event::Step(-1)))).shortcut(key('k')).enabled(!app.collab.clashes.is_empty()),
            Command::new("clash.accept", l.text("Clash akkoord", "Accept clash"), go(Message::Collab(crate::app::collab::Event::DecidePicked(crate::app::collab::Decision::Accepted))))
                .shortcut(key('y'))
                .enabled(app.collab.clash.is_some() || app.collab.open_group.is_some()),
            Command::new("clash.reject", l.text("Clash afwijzen", "Reject clash"), go(Message::Collab(crate::app::collab::Event::DecidePicked(crate::app::collab::Decision::Rejected))))
                .shortcut(key('r'))
                .enabled(app.collab.clash.is_some() || app.collab.open_group.is_some()),
            Command::new("clash.issue", l.text("Issue van clash", "Issue of clash"), go(Message::Collab(crate::app::collab::Event::IssueFromPicked)))
                .shortcut(key('t'))
                .enabled(app.collab.clash.is_some() || app.collab.open_group.is_some()),
        ]);
        // a roof by its footprint: the Slab tool making a roof, in its sketch
        let roofing = app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && !s.stair) && app.modeller.placement.of(crate::app::modeller::ModelTool::Slab).role == bim_core::SlabRole::Roof && !app.roof_system_on();
        list.push(Command::new("model.roof", l.text("Dak", "Roof"), go(Message::RoofTool(l.text("Dak", "Roof")))).icon(small("curtain.new"), large("curtain.new")).mode(roofing).enabled(loaded));
        let ceiling = app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && !s.stair) && app.modeller.placement.of(crate::app::modeller::ModelTool::Slab).role == bim_core::SlabRole::Ceiling;
        list.push(
            Command::new("model.ramp", l.text("Hellingbaan", "Ramp"), go(Message::RampTool))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Klik het onderste en het bovenste eind: de hellingbaan stijgt van dit niveau naar het volgende. De helling staat in de balk boven het aanzicht.", "Click the lower and the upper end: the ramp rises from this level to the next. Its slope shows in the bar over the view."))
                .toggle(app.modeller.ramp.is_some())
                .enabled(loaded),
        );
        list.push(
            Command::new("model.ceiling", l.text("Plafond", "Ceiling"), go(Message::CeilingTool(l.text("Plafond", "Ceiling"))))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Schetst een plafond zoals een vloer; het ligt op de plafondhoogte boven het niveau.", "Sketches a ceiling as a floor is sketched; it lies at the ceiling height above the level."))
                .mode(ceiling)
                .enabled(loaded),
        );
        list.push(
            Command::new("model.ceiling-room", l.text("Automatisch plafond", "Automatic ceiling"), go(Message::CeilingRoomTool))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Klik in een ruimte: het plafond volgt de wanden eromheen.", "Click in a room: the ceiling follows the walls around it."))
                .toggle(app.modeller.ceiling_room)
                .enabled(loaded),
        );
        // the sketch that is open: its drawing tools, and how it ends (their two letters, Tab and
        // Esc do the same); on the Sketch tab of the ribbon while it lasts, not over the view
        let sketch_tool = app.modeller.sketch.as_ref().map(|s| s.tool);
        let sketching = sketch_tool.is_some();
        let stair_sketch = app.modeller.sketch.as_ref().is_some_and(|s| s.stair);
        use suite_modeller::sketch::SketchTool;
        let sketch_tools: [(&'static str, &str, &str, SketchTool, &'static str); 11] = [
            ("sketch.pick", l.text("Kiezen", "Pick"), l.text("Kiest een lijn van de schets; slepen verplaatst een punt", "Picks a line of the sketch; dragging moves a point"), SketchTool::Pick, "view.fit-selection"),
            ("sketch.line", l.text("Lijn (LI)", "Line (LI)"), l.text("Tekent lijnen door de punten te klikken", "Draws lines by clicking the points"), SketchTool::Line, "draw.line"),
            ("sketch.rectangle", l.text("Rechthoek (RC)", "Rectangle (RC)"), l.text("Tekent een rechthoek met twee hoeken", "Draws a rectangle from two corners"), SketchTool::Rectangle, "draw.rectangle"),
            ("sketch.circle", l.text("Cirkel (CI)", "Circle (CI)"), l.text("Tekent een cirkel met middelpunt en een punt erop", "Draws a circle from its centre and a point on it"), SketchTool::Circle, "draw.circle"),
            ("sketch.arc", l.text("Boog (AR)", "Arc (AR)"), l.text("Tekent een boog met begin, eind en een punt erop", "Draws an arc from its start, its end and a point on it"), SketchTool::Arc, "draw.arc"),
            ("sketch.ellipse", l.text("Ellips (EL)", "Ellipse (EL)"), l.text("Tekent een ellips met middelpunt, het eind van een as en een punt dat de andere halve as geeft", "Draws an ellipse from its centre, the end of an axis and a point that gives the other half axis"), SketchTool::Ellipse, "draw.ellipse"),
            ("sketch.spline", l.text("Spline (SP)", "Spline (SP)"), l.text("Tekent een vloeiende kromme door de punten die je klikt; Enter of de rechtermuisknop eindigt hem, een klik op het eerste punt sluit hem", "Draws a smooth curve through the points you click; Enter or the right button ends it, a click on the first point closes it"), SketchTool::Spline, "sketch.spline"),
            ("sketch.trace", l.text("Overnemen (PK)", "Pick lines (PK)"), l.text("Neemt een wandzijde, vloerrand, balk of stramienlijn over als lijn", "Takes a side of a wall, an edge of a floor, a beam or a grid line over as a line"), SketchTool::Trace, "draw.polyline"),
            ("sketch.trim", l.text("Trimmen (TR)", "Trim (TR)"), l.text("Haalt het aangeklikte stuk van een lijn weg", "Takes away the stretch of a line that is clicked"), SketchTool::Trim, "transform.trim"),
            ("sketch.copy", l.text("Kopiëren (CO)", "Copy (CO)"), l.text("Kopieert de gekozen lijn: kies de lijn, het basispunt en het doelpunt", "Copies the picked line: pick the line, the base point and the destination point"), SketchTool::Copy, "sketch.copy"),
            ("sketch.path", l.text("Looplijn (LP)", "Climb line (LP)"), l.text("Tekent de lijn waarlangs de trap klimt, vanaf de voet", "Draws the line the stair climbs along, from its foot"), SketchTool::Path, "draw.polyline"),
        ];
        list.extend(sketch_tools.into_iter().map(|(id, label, detail, tool, icon)| {
            Command::new(id, label, go(Message::SketchTool(tool))).icon(small(icon), large(icon)).mode(sketch_tool == Some(tool)).enabled(sketching && (tool != SketchTool::Path || stair_sketch)).detail(detail)
        }));
        list.push(
            Command::new("sketch.finish", l.text("Klaar (Tab)", "Finish (Tab)"), go(Message::EditMode))
                .icon(small("object.edit"), large("object.edit"))
                .enabled(sketching)
                .detail(l.text("Maakt van de schets het element; Enter en Tab doen hetzelfde", "Makes the element of the sketch; Enter and Tab do the same")),
        );
        list.push(
            Command::new("sketch.cancel", l.text("Annuleren (Esc)", "Cancel (Esc)"), go(Message::SketchCancel))
                .icon(small("window.close"), large("window.close"))
                .enabled(sketching)
                .detail(l.text("Sluit de schets zonder iets te maken of te veranderen", "Closes the sketch without making or changing anything")),
        );
        // the floor, roof or zone selected: its outline opens as a sketch, as Tab opens it
        let sketchable = !sketching && app.has_sketch_selection();
        list.push(
            Command::new("sketch.edit", l.text("Schets bewerken", "Edit sketch"), go(Message::SketchEdit))
                .icon(small("object.edit"), large("object.edit"))
                .enabled(sketchable)
                .detail(l.text("Opent de omtrek van het geselecteerde element als schets: lijnen kiezen, tekenen, trimmen, een gat of ellips toevoegen. Klaar maakt het element opnieuw.", "Opens the outline of the selected element as a sketch: pick, draw and trim lines, add a hole or an ellipse. Finish rebuilds the element.")),
        );
        // free modelling: a face drawn on the work plane, and pushed up or down
        let body = app.modeller.sketch.as_ref().is_some_and(|s| s.body);
        for (id, label, tool, icon) in [
            ("free.line", l.text("Lijn", "Line"), SketchTool::Line, "draw.line"),
            ("free.rectangle", l.text("Vlak", "Face"), SketchTool::Rectangle, "draw.rectangle"),
            ("free.circle", l.text("Cirkel", "Circle"), SketchTool::Circle, "draw.circle"),
            ("free.arc", l.text("Boog", "Arc"), SketchTool::Arc, "draw.arc"),
        ] {
            list.push(Command::new(id, label, go(Message::BodyTool(tool))).icon(small(icon), large(icon)).mode(body && sketch_tool == Some(tool)).enabled(loaded && (body || !sketching)).detail(l.text("Tekent een gesloten vlak op het werkvlak. Klaar (Tab) maakt er een vorm van, die je meteen omhoog trekt.", "Draws a closed face on the work plane. Finish (Tab) makes it a body, which you pull up at once.")));
        }
        list.push(
            Command::new("free.push", l.text("Duwen/trekken", "Push/pull"), go(Message::PushPull))
                .icon(small("transform.extend"), large("transform.extend"))
                .mode(app.edit_follows_cursor())
                .enabled(!app.selected_modelled().is_empty())
                .detail(l.text("Trekt de gekozen vorm of kolom omhoog of omlaag: klik waar hij eindigt of typ de afstand", "Pulls the selected body or column up or down: click where it ends or type the distance")),
        );
        // a driving zone by its outline: the piles driven in it take its values
        let zoning = app.modeller.sketch.as_ref().is_some_and(|s| s.zone);
        list.push(
            Command::new("model.zone", l.text("Heizone", "Driving zone"), go(Message::ZoneTool))
                .icon(small("draw.filled-area"), large("draw.filled-area"))
                .mode(zoning)
                .enabled(loaded)
                .detail(l.text("Tekent de omtrek van een heizone. De palen die erin geheid worden, krijgen de kop- en puntniveaus en de sondering van de zone.", "Draws the outline of a driving zone. The piles driven in it take the zone's head and tip level and its sounding.")),
        );
        // the piles selected with a driving zone are driven in it
        list.push(
            Command::new("model.assign-zone", l.text("Aan zone toewijzen", "Assign to zone"), go(Message::AssignToZone))
                .icon(small("pile.columns"), large("pile.columns"))
                .enabled(loaded && app.can_assign_to_zone())
                .detail(l.text("Wijst de geselecteerde palen toe aan de geselecteerde heizone. Ze houden hun eigen waarden totdat ze aan de zone vergrendeld worden.", "Assigns the selected piles to the selected driving zone. They keep their own values until they are locked to the zone.")),
        );
        // the grid of curtain walls: a line added or taken away, a bay's panel
        list.extend(crate::app::modeller::curtain::CurtainTool::ALL.map(|tool| {
            Command::new(tool.id(), tool.label(l), go(Message::CurtainTool(tool))).icon(small(tool.icon()), large(tool.icon())).mode(app.modeller.curtain == Some(tool)).enabled(loaded)
        }));
        list.push(
            Command::new("model.split", l.text("Splitsen", "Split"), go(Message::SplitTool))
                .icon(small("edit.cut"), large("edit.cut"))
                .detail(l.text("Knipt een wand, ligger, kolom of getekende lijn in tweeën waar je klikt; elk deel houdt wat het geheel had.", "Cuts a wall, a beam, a column or a drawn line in two where you click; each part keeps what the whole had."))
                .toggle(app.modeller.split)
                .enabled(loaded),
        );
        list.push(
            Command::new("model.match-type", l.text("Type overnemen", "Match type"), go(Message::MatchType))
                .icon(small("construction.types"), large("construction.types"))
                .detail(l.text("Geeft het type van het ene onderdeel aan de onderdelen van dezelfde soort die je daarna aanklikt.", "Gives the type of one element to the elements of the same sort that you click after it."))
                .toggle(app.modeller.matching.is_some())
                .enabled(loaded),
        );
        // move, copy, turn and mirror what is selected
        list.extend(crate::app::transform::TransformKind::ALL.map(|kind| {
            Command::new(kind.id(), kind.label(l), go(Message::Transform(kind)))
                .icon(small(kind.icon()), large(kind.icon()))
                .toggle(app.modeller.transform.as_ref().is_some_and(|t| t.kind == kind))
                .enabled(if app.editing_mesh() {
                    kind == crate::app::transform::TransformKind::Move && app.mesh_selection_count() > 0 && !app.edit_follows_cursor()
                } else {
                    !app.selected_modelled().is_empty() || app.modeller.transform.is_some() || app.drawn_picked().is_some() || (kind != crate::app::transform::TransformKind::Align && !app.picked_modelled_grids().is_empty())
                        // a dimension, a text or a section line on a drawing; a level; what a file brought
                        || match kind {
                            crate::app::transform::TransformKind::Move | crate::app::transform::TransformKind::Rotate => app.mark_to_transform().is_some() || app.can_edit_mesh(),
                            crate::app::transform::TransformKind::Copy => app.picked_level_now().is_some() || app.can_edit_mesh(),
                            _ => false,
                        }
                })
        }));
        // the Edit tools of the Draw tab, on the line or shape picked on a floor plan
        list.push(
            Command::new("edit.offset", l.text("Offset", "Offset"), go(Message::OffsetTool))
                .icon(small("transform.offset"), large("transform.offset"))
                .toggle(app.modeller.offset.is_some())
                .enabled(app.drawn_picked().is_some() || app.run_picked().is_some() || app.modeller.offset.is_some()),
        );
        let on_plan = app.shown_drawing().is_some_and(|v| app.document.plan(&v).is_some());
        list.extend(crate::app::drawn_edit::PairKind::ALL.map(|kind| {
            Command::new(kind.id(), kind.label(l), go(Message::PairEdit(kind)))
                .icon(small(kind.icon()), large(kind.icon()))
                .toggle(app.modeller.pair_edit.as_ref().is_some_and(|e| e.kind == kind))
                .enabled(on_plan)
        }));
        list.push(Command::new("edit.explode", l.text("Exploderen", "Explode"), go(Message::ExplodeDrawn)).icon(small("transform.explode"), large("transform.explode")).enabled(app.shape_picked()));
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
        // dimensions, texts and sections in the floor plan or on the sheet shown
        let (annotatable, sections) = app.annotatable();
        let in_scene = app.modeller.in_modeller && app.can_walk();
        let dimension_on = if in_scene { app.measure.tool == Some(Tool::Dimension) } else { app.dimension_tool && annotatable };
        list.push(
            Command::new("annotate.dimension", l.text("Maatvoering", "Dimension"), go(Message::DimensionTool(!dimension_on)))
                .icon(small("draw.dimension"), large("draw.dimension"))
                .toggle(dimension_on)
                .enabled(annotatable || (in_scene && app.modeller.edit.is_none() && app.modeller.grid_edit.is_none() && app.modeller.sketch.is_none())),
        );
        // the standard dimensions of the drawing view shown
        let plan_shown = app.shown_drawing();
        list.push(
            Command::new(
                "annotate.standard-dimensions",
                l.text("Standaard maatvoering", "Standard dimensions"),
                plan_shown.clone().map_or(Msg::Dialog(None), |v| go(Message::StandardDimensions(v))),
            )
            .icon(small("draw.dimension"), large("draw.dimension"))
            .enabled(plan_shown.is_some()),
        );
        for kind in crate::app::DrawKind::ALL.into_iter().chain(crate::app::DrawKind::signs()) {
            let icon = kind.icon();
            let on = app.draw_tool == Some(kind);
            let drawable = app.shown_drawing().is_some();
            list.push(Command::new(kind.command(), kind.label(l), go(Message::DrawTool(Some(kind)))).icon(small(icon), large(icon)).toggle(on && drawable).enabled(drawable));
        }
        list.push(
            Command::new("annotate.image", l.text("Afbeelding invoegen", "Insert image"), go(Message::InsertImage))
                .icon(small("view.saved"), large("view.saved"))
                .detail(l.text("Legt een PNG of JPEG op de plattegrond: sleep hem op zijn plek, een hoek maakt hem groter of kleiner. Een PDF, DWG of DXF komt als onderlegger op het niveau.", "Lays a PNG or JPEG on the floor plan: drag it into place, a corner sizes it. A PDF, DWG or DXF goes under the level as an underlay."))
                .enabled(app.shown_view().is_some_and(|v| app.document.plan(v).is_some())),
        );
        list.push(
            Command::new("annotate.text", l.text("Tekst", "Text"), go(Message::NoteTool(!app.note_tool)))
                .icon(small("draw.text"), large("draw.text"))
                .toggle(app.note_tool && !app.level_tool && annotatable)
                .enabled(annotatable),
        );
        for (id, all, nl, en) in [("annotate.label", false, "Label", "Label"), ("annotate.label-all", true, "Label per soort", "Label all of a kind")] {
            list.push(
                Command::new(id, l.text(nl, en), go(Message::LabelTool(Some(all))))
                    .icon(small("draw.text"), large("draw.text"))
                    .toggle(app.label_tool == Some(all) && plan_shown.as_deref().is_some_and(|v| app.document.takes_labels(v)))
                    .enabled(plan_shown.as_deref().is_some_and(|v| app.document.takes_labels(v))),
            );
        }
        list.push(
            Command::new("annotate.level", l.text("Peilmaat", "Level mark"), go(Message::LevelTool(!(app.note_tool && app.level_tool))))
                .icon(small("resource.level"), large("resource.level"))
                .toggle(app.note_tool && app.level_tool && annotatable)
                .enabled(annotatable),
        );
        list.push(
            Command::new("project.isometric", l.text("Isometrie", "Isometric"), go(Message::NewIsometric(l.text("Isometrie", "Isometric")))).icon(small("view.isometric"), large("view.isometric")).enabled(loaded)
                .detail(l.text("Maakt een isometrie van het model, om op een blad te zetten", "Makes an isometric view of the model, to place on a sheet")),
        );
        list.push(
            Command::new("project.empty-view", l.text("Leeg aanzicht", "Empty view"), go(Message::NewEmptyView(l.text("Leeg aanzicht", "Empty view"), false))).icon(small("drawing.sheet-new"), large("drawing.sheet-new")).enabled(!app.document.levels().is_empty())
                .detail(l.text("Een weergave zonder model, om een renvooi of een toelichting op te tekenen.", "A view without the model, to draw a legend or a note on.")),
        );
        list.push(
            Command::new("schedule.own", l.text("Eigen staat", "Own schedule"), go(Message::OwnSchedule(crate::app::common::own_schedules::OwnScheduleMessage::New))).icon(small("panel.schedules"), large("panel.schedules")).enabled(loaded && !app.document.levels().is_empty())
                .detail(l.text("Een tabel van de elementen die je kiest, met eigen kolommen, formules, gelijke rijen samen en een totaal; hij kan op een blad en naar Excel.", "A table of the elements you choose, with columns of your own, formulas, equal rows grouped and a total; it goes on a sheet and to Excel.")),
        );
        list.push(
            Command::new("project.lap-table", l.text("Renvooi wapening", "Reinforcement legend"), go(Message::NewEmptyView(l.text("Renvooi wapening", "Reinforcement legend"), true))).icon(small("view.grid"), large("view.grid")).enabled(!app.document.levels().is_empty())
                .detail(l.text("De tabel met overlappingslengten; de lengten vul je zelf in.", "The table of lap lengths; you fill in the lengths yourself.")),
        );
        list.push(
            Command::new("annotate.section", l.text("Doorsnede", "Section"), go(Message::SectionTool(!app.section_tool)))
                .icon(small("drawing.section"), large("drawing.section"))
                .toggle(app.section_tool && !app.camera_tool && sections)
                .enabled(sections),
        );
        list.push(
            Command::new("annotate.camera", l.text("Camera", "Camera"), go(Message::CameraTool(!(app.camera_tool && app.section_tool))))
                .icon(small("view.isometric"), large("view.isometric"))
                .toggle(app.camera_tool && app.section_tool && sections)
                .enabled(sections)
                .detail(l.text("Een perspectief op ooghoogte: klik op de plattegrond waar je staat en waar je naar kijkt.", "A perspective at eye height: click on the floor plan where you stand and what you look at.")),
        );
        list.push(
            Command::new("project.dependent-view", l.text("Afhankelijke weergave", "Dependent view"), go(Message::NewDependentView))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .enabled(app.shown_view().is_some_and(|v| app.document.plan(v).is_some() || app.document.section(v).is_some()))
                .detail(l.text("Een deel van deze weergave met een eigen uitsnede; maten, teksten en uiterlijk blijven overal gelijk.", "A part of this view with a crop of its own; dimensions, texts and look stay the same on all.")),
        );
        for tool in crate::app::modeller::ModelTool::ALL.into_iter().chain(crate::app::modeller::ModelTool::OPENINGS).chain(crate::app::modeller::ModelTool::VOIDS).chain(crate::app::modeller::ModelTool::APPLIANCES).chain(crate::app::modeller::ModelTool::CAST_INS) {
            let curtain = tool == crate::app::modeller::ModelTool::System;
            let on = app.modeller.tool.is_some_and(|t| t.0 == tool) && (!curtain || app.system_group() == bim_library::SystemGroup::CurtainWall);
            let action=if curtain {
                go(Message::SystemTool(bim_library::SystemGroup::CurtainWall, tool.label(l)))
            } else if tool == crate::app::modeller::ModelTool::Stair && super::design_studio::present("stair") {
                Msg::DesignStudio("stair")
            } else {go(Message::ModelTool(Some((tool, tool.label(l)))))};
            list.push(Command::new(tool.id(), tool.label(l),action).icon(small(tool.icon()), large(tool.icon())).mode(on).enabled(loaded));
        }
        // the building systems: the generator of the curtain wall with the types of one group
        list.extend(crate::app::modeller::SystemPreset::ALL.map(|p| {
            use crate::app::modeller::ModelTool;
            let on = app.system_tool_on(p.group);
            Command::new(p.id, p.label(l), go(Message::SystemTool(p.group, ModelTool::System.label(l))))
                .icon(small(p.icon), large(p.icon))
                .mode(on)
                .enabled(loaded && app.library.system_types_of(p.group).next().is_some())
        }));
        {
            list.push(Command::new("project.trace", l.text("Referentie overnemen", "Trace reference"), go(Message::TraceDialog))
                .icon(small("file.import"), large("file.import")).enabled(loaded).dialog());
            list.push(Command::new("project.register", l.text("Tekeningenlijst inlezen", "Import drawing set"), go(Message::DrawingSetDialog))
                .icon(small("file.import"), large("file.import")).enabled(loaded).dialog());
            let stair=crate::app::modeller::ModelTool::Stair;
            list.push(Command::new("studio.quick-stair",l.text("Eenvoudige trap","Basic stair"),go(Message::ModelTool(Some((stair,stair.label(l)))))).icon(small(stair.icon()),large(stair.icon())).enabled(loaded));
            use crate::app::modeller::stair_studio::Action;
            for (id, label, action, icon, enabled) in [
                ("stair.place", l.text("Steektrap plaatsen", "Place straight stair"), Action::Place, "file.open", loaded),
                ("stair.detail", l.text("Detailmodel toevoegen", "Add stair detail"), Action::Detail, "file.import", loaded && !cfg!(target_arch = "wasm32")),
                ("stair.export", l.text("Steektrap exporteren", "Export straight stair"), Action::Export, "file.save-as", app.stair_project().is_some()),
            ] {
                list.push(Command::new(id, label, go(Message::StairDialog(action, l))).icon(small(icon), large(icon)).enabled(enabled).dialog());
            }
        }
        {
            use bim_core::Service::*;
            for (id,service) in [
                ("mep.supply",SupplyAir), ("mep.return",ReturnAir), ("mep.exhaust",ExhaustAir),
                ("mep.heat",HeatingSupply), ("mep.heat-return",HeatingReturn), ("mep.gas",Gas),
                ("mep.cold",ColdWater), ("mep.hot",HotWater), ("mep.waste",Waste),
                ("mep.rain",RainWater), ("mep.fire-water",FireWater), ("mep.power",Power), ("mep.data",Data),
            ] {
                let on=app.modeller.tool.is_some_and(|(t,_)|t.service()==Some(service.role()) &&
                    app.modeller.placement.of(t).service==Some(service));
                let icon=if matches!(service,Power|Data) { "draw.l-shape" } else { "draw.line" };
                list.push(Command::new(id,suite_modeller::placement::service_label(service,l),Msg::ServiceRun(service))
                    .icon(small(icon),large(icon)).mode(on).enabled(loaded));
            }
            list.push(Command::new("mep.network",l.text("Netwerk selecteren","Select network"),go(Message::SelectNetwork))
                .icon(small("draw.line"),large("draw.line")).enabled(!app.selected_modelled().is_empty()));
            list.push(Command::new("mep.open",l.text("Open uiteinden","Open ends"),Msg::OpenRuns)
                .icon(small("draw.line"),large("draw.line")).enabled(loaded));
            list.push(Command::new("mep.beside",l.text("Evenwijdig","Parallel run"),go(Message::RunBeside))
                .icon(small("draw.line"),large("draw.line")).enabled(!app.selected_runs().is_empty()));
            list.push(Command::new("mep.offset",l.text("Sprong","Offset"),go(Message::OffsetRuns))
                .icon(small("draw.line"),large("draw.line")).enabled(app.selected_beside().is_some()));
            list.push(Command::new("mep.sleeve",l.text("Doorvoeren","Sleeves"),go(Message::SleeveRuns))
                .icon(small("draw.line"),large("draw.line")).enabled(!app.selected_runs().is_empty()));
            list.push(Command::new("mep.cap",l.text("Eindkap","Cap ends"),go(Message::CapOpenEnds))
                .icon(small("draw.line"),large("draw.line")).enabled(app.selected_open_runs()));
        }
        // the one linear tool, started as the kind of each command
        for preset in crate::app::modeller::ModelTool::LINEAR {
            let tool = crate::app::modeller::ModelTool::Linear(preset.kind);
            let on = app.modeller.tool.is_some_and(|t| t.0 == tool) && (!preset.kind.has_section_choice() || app.modeller.placement.of(tool).round == preset.round);
            list.push(Command::new(preset.id, preset.label(l), go(Message::LinearTool(preset.kind, preset.round))).icon(small(preset.icon), large(preset.icon)).mode(on).enabled(loaded));
        }
        // Quick place keeps the most recently used opening tool.
        {
            let frame = app.modeller.placement.frame;
            let on = app.modeller.tool.is_some_and(|t| crate::app::modeller::ModelTool::OPENINGS.contains(&t.0));
            let quick=go(Message::ModelTool(Some((frame, frame.label(l)))));
            list.push(Command::new("studio.quick-frame",l.text("Eenvoudig kozijn","Basic frame"),quick.clone()).icon(small(frame.icon()),large(frame.icon())).enabled(loaded));
            list.push(
                Command::new("model.frame", l.text("Kozijn", "Frame"), if super::design_studio::present("frame") { Msg::DesignStudio("frame") } else { quick })
                    .icon(small(frame.icon()), large(frame.icon()))
                    .mode(on)
                    .enabled(loaded),
            );
        }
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
        // the switch at the top right; no shortcuts of their own until one is set
        let shown = self.product();
        for &product in &self.products {
            list.push(Command::new(product.command(), product.full_name(), Msg::Product(product)).mode(product == shown).detail(product.purpose(l)));
        }
        // Library, the product: the source whose library its page shows
        for source in crate::app::libraries::Source::ALL {
            let show = go(Message::Libraries(crate::app::LibrariesMessage::Source(source)));
            list.push(Command::new(source.command(), source.label(l), show).icon(small(source.icon()), large(source.icon())).mode(app.libraries.source == source).detail(source.purpose(l)));
        }
        list.push(
            Command::new("library.purge", l.text("Ongebruikt opruimen", "Purge unused"), go(Message::Libraries(crate::app::LibrariesMessage::Purge)))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .detail(l.text("Haalt de typen en materialen uit de projectbibliotheek die niets in het project gebruikt. Wat elk nieuw project heeft, blijft.", "Takes the types and materials out of the project's library that nothing in the project uses. What every new project has stays.")),
        );
        // the Validator's commands: issues, checks, clashes and the rule set
        // Pointcloud: how the points show, the meshes, exports and drawing made of a cloud (on the
        // desktop) and the card with what the file holds and how the jobs are done
        {
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            let (cloud, idle, last, running) = (app.cloud_file().is_some(), !app.meshing, app.cloud.last.is_some(), app.meshing);
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            let event = |e: crate::app::pointcloud::Event| Some(go(Message::Pointcloud(e)));
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            use crate::app::pointcloud::{Event as Cloud, Export, Mesh};
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            let (faces, faces_json, found) = (event(Cloud::Mesh(Mesh::Faces)), event(Cloud::Export(Export::Faces)), app.cloud.last.as_ref().is_some_and(|m| m.faces_file.is_some()));
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            let (terrain, surface, closed, smaller, larger) = (event(Cloud::Mesh(Mesh::Terrain)), event(Cloud::Mesh(Mesh::Surface)), event(Cloud::Mesh(Mesh::Closed)), event(Cloud::PointSize(false)), event(Cloud::PointSize(true)));
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            let (points, mesh, drawing, cancel) = (event(Cloud::Export(Export::Points)), event(Cloud::Export(Export::Mesh)), event(Cloud::Export(Export::Drawing)), event(Cloud::Cancel));
            #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
            let (cloud, idle, last, running) = (false, false, false, false);
            #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
            let (terrain, surface, closed, smaller, larger, points, mesh, drawing, cancel): (Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>) = (None, None, None, None, None, None, None, None, None);
            #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
            let (faces, faces_json, found): (Option<Msg>, Option<Msg>, bool) = (None, None, false);
            let boxed = app.active_section().is_some();
            let mut add = |id: &'static str, label: &'static str, icon: &'static str, message: Option<Msg>, on: bool, detail: &'static str| {
                list.push(Command::new(id, label, message.clone().unwrap_or(Msg::Dialog(None))).icon(small(icon), large(icon)).enabled(message.is_some() && on).detail(detail));
            };
            add("cloud.mesh-terrain", l.text("Terreinmesh", "Terrain mesh"), "mesh.surface", terrain, cloud && idle, l.text("Maakt een oppervlak over de punten, van boven gezien: maaiveld, een terrein, een dakvlak. Wanden en overstekken komen er niet in.", "Makes a surface over the points as seen from above: ground, a site, a roof plane. Walls and overhangs are left out."));
            add("cloud.mesh-surface", l.text("Oppervlakmesh", "Surface mesh"), "mesh.faces", surface, cloud && idle, l.text("Maakt een oppervlak door de punten in alle richtingen: wanden, plafonds, objecten.", "Makes a surface through the points in all directions: walls, ceilings, objects."));
            add("cloud.mesh-closed", l.text("Gesloten mesh", "Closed mesh"), "mesh.closed", closed, cloud && idle, l.text("Past een oppervlak op de punten, dicht kleine gaten en vereenvoudigt vlakke delen. Het langzaamst en het best voor gebouwen; zet de doorsnedebox om het deel dat je nodig hebt.", "Fits a surface to the points, closes small gaps and simplifies flat parts. The slowest and the best for buildings; put the section box around the part you need."));
            add("cloud.faces", l.text("Vlakken", "Faces"), "mesh.faces", faces, cloud && idle, l.text("Zoekt de vlakke wanden, vloeren, plafonds en daken en de ronde kolommen en leidingen in de punten, elk als een eigen vlak in de kleur van zijn soort. Zet de doorsnedebox om de ruimte die je nodig hebt.", "Finds the flat walls, floors, ceilings and roofs and the round columns and pipes in the points, each as a face of its own in the colour of its kind. Put the section box around the room you need."));
            add("cloud.points-smaller", l.text("Punten kleiner", "Smaller points"), "view.zoom-out", smaller, loaded, l.text("Tekent de punten van een puntenwolk een stap kleiner.", "Draws the points of a cloud a step smaller."));
            add("cloud.points-larger", l.text("Punten groter", "Larger points"), "view.zoom-in", larger, loaded, l.text("Tekent de punten van een puntenwolk een stap groter.", "Draws the points of a cloud a step larger."));
            add("cloud.export-points", l.text("Punten exporteren…", "Export points…"), "file.save-as", points, cloud && idle, l.text("Schrijft de punten van de wolk als LAS, LAZ, E57, PLY, XYZ, PTS of CSV: alle punten, een aandeel ervan, of wat in de doorsnedebox ligt.", "Writes the points of the cloud as LAS, LAZ, E57, PLY, XYZ, PTS or CSV: all of them, a share of them, or what lies in the section box."));
            add("cloud.export-mesh", l.text("Mesh exporteren…", "Export mesh…"), "bcf.export", mesh, last && idle, l.text("Schrijft de laatst gemaakte mesh als OBJ, PLY, STL, DXF, DWG of IFC, op de coördinaten van de puntenwolk.", "Writes the mesh made last as OBJ, PLY, STL, DXF, DWG or IFC, at the coordinates of the point cloud."));
            add("cloud.export-faces", l.text("Vlakken exporteren…", "Export faces…"), "bcf.export", faces_json, found && idle, l.text("Schrijft de laatst gevonden vlakken als JSON: van elk de soort, het vlak, de omtrek, de oppervlakte en hoe goed de punten erop liggen.", "Writes the faces found last as JSON: of each its kind, plane, outline, area and how well the points lie on it."));
            add("cloud.drawing", l.text("Doorsnedetekening…", "Section drawing…"), "drawing.section", drawing, cloud && idle && boxed, l.text("Tekent de punten in een plak bij een vlak van de doorsnedebox als DXF of DWG: de plattegrond bij het bovenvlak, of een aanzicht.", "Draws the points in a slab at a face of the section box as DXF or DWG: the plan at the top face, or an elevation."));
            add("cloud.cancel", l.text("Stoppen", "Stop"), "edit.clear-all", cancel, running, l.text("Stopt de mesh, de export of de tekening die wordt gemaakt.", "Stops the mesh, the export or the drawing that is being made."));
            // picking, deleting, moving and scaling points (the move and scale fields are in the right pane)
            #[cfg(all(feature = "pointcloud", not(target_arch = "wasm32")))]
            {
                use crate::app::pointcloud::Pick;
                let (picking, picked) = (app.cloud.points.picking, !app.cloud.points.picked.is_empty());
                list.push(Command::new("cloud.pick", l.text("Kader slepen", "Drag a box"), go(Message::Pointcloud(Cloud::Picking))).icon(small("draw.rectangle"), large("draw.rectangle")).mode(picking).enabled(cloud).detail(l.text("Kiest de punten in een kader dat je over de 3D-weergave sleept. Shift voegt toe aan wat gekozen is.", "Picks the points in a box you drag over the 3D view. Shift adds to what is picked.")));
                list.push(Command::new("cloud.pick-all", l.text("Alles kiezen", "Pick all"), go(Message::Pointcloud(Cloud::Pick(Pick::All)))).icon(small("object.show"), large("object.show")).enabled(cloud).detail(l.text("Kiest alle punten van de wolk.", "Picks all the points of the cloud.")));
                list.push(Command::new("cloud.pick-none", l.text("Niets kiezen", "Pick none"), go(Message::Pointcloud(Cloud::Pick(Pick::None)))).icon(small("edit.clear-all"), large("edit.clear-all")).enabled(picked).detail(l.text("Laat de gekozen punten los.", "Lets go of the picked points.")));
                list.push(Command::new("cloud.delete", l.text("Punten verwijderen", "Delete points"), go(Message::Pointcloud(Cloud::Delete))).icon(small("edit.delete"), large("edit.delete")).enabled(picked).detail(l.text("Haalt de gekozen punten uit de wolk. Ctrl+Z maakt het ongedaan; het bestand blijft ongemoeid.", "Takes the picked points out of the cloud. Ctrl+Z takes it back; the file is left as it is.")));
                list.push(Command::new("cloud.thin", l.text("Punten uitdunnen", "Thin out points"), go(Message::Pointcloud(Cloud::Thin))).icon(small("view.zoom-out"), large("view.zoom-out")).enabled(cloud).detail(l.text("Laat van de gekozen punten, of van de hele wolk, er één over per stukje ruimte. De afstand staat in het rechterpaneel. Ctrl+Z maakt het ongedaan; het bestand blijft ongemoeid.", "Leaves one of the picked points, or of the whole cloud, in each piece of space. The distance is in the right pane. Ctrl+Z takes it back; the file is left as it is.")));
            }
            #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
            for id in ["cloud.pick", "cloud.pick-all", "cloud.pick-none", "cloud.delete", "cloud.thin"] {
                list.push(Command::new(id, id, go(Message::ToggleCloudDepth)).enabled(false));
            }
            list.push(
                Command::new("cloud.details", l.text("Gegevens", "Details"), Msg::Dialog(Some(Dialog::Cloud)))
                    .icon(small("status.info"), large("status.info"))
                    .enabled(cfg!(all(feature = "pointcloud", not(target_arch = "wasm32"))))
                    .detail(l.text("Wat het bestand van de puntenwolk bevat, en hoe de meshes, de export en de tekening worden gemaakt.", "What the file of the point cloud holds, and how the meshes, the export and the drawing are made."))
                    .dialog(),
            );
        }
        list.push(Command::new("cloud.depth", l.text("Diepte", "Depth"), go(Message::ToggleCloudDepth)).icon(small("view.isometric"), large("view.isometric")).toggle(app.cloud_depth).enabled(loaded).detail(l.text("Maakt punten donkerder waar ze achter hun buren liggen, zodat de vorm van een wolk te zien is.", "Darkens points where they lie behind their neighbours, so the shape of a cloud shows.")));
        // Structural Analysis: the internal forces, the deformed shape, reactions and loads
        {
            use crate::structural::diagrams::{Change, Force};
            let doc = app.model.as_ref().and_then(|m| m.structural.first()).map(|p| p.doc.clone());
            let results = doc.as_ref().and_then(|d| d.results.get(app.analysis.set)).and_then(|r| r.inline.as_ref());
            let (forces, moved, held) = (results.is_some_and(|r| r.member_forces.is_some()), results.is_some_and(|r| r.node_displacements.is_some()), results.is_some_and(|r| r.reactions.is_some()));
            let (cases, sets) = doc.as_ref().map_or((0, 0), |d| (d.load_cases.len(), d.results.len()));
            let named = [
                (Force::N, "analysis.n", l.text("Normaalkracht N", "Axial force N")),
                (Force::Vy, "analysis.vy", l.text("Dwarskracht Vy", "Shear force Vy")),
                (Force::Vz, "analysis.vz", l.text("Dwarskracht Vz", "Shear force Vz")),
                (Force::Mx, "analysis.mx", l.text("Wringing Mx", "Torsion Mx")),
                (Force::My, "analysis.my", l.text("Moment My", "Moment My")),
                (Force::Mz, "analysis.mz", l.text("Moment Mz", "Moment Mz")),
            ];
            for (force, id, label) in named {
                list.push(Command::new(id, label, go(Message::Analysis(Change::Force(force)))).icon(small("measure.perimeter"), large("measure.perimeter")).mode(app.analysis.force == Some(force)).enabled(forces).detail(l.text("Tekent deze snedekracht langs elke staaf, met de grootste waarde erbij.", "Draws this internal force along every member, with its largest value.")));
            }
            let mut add = |id: &'static str, label: &'static str, icon: &'static str, change: Change, on: bool, enabled: bool, detail: &'static str| {
                list.push(Command::new(id, label, go(Message::Analysis(change))).icon(small(icon), large(icon)).mode(on).enabled(enabled).detail(detail));
            };
            add("analysis.deformed", l.text("Vervorming", "Deformed shape"), "transform.flip-vertical", Change::Deformed, app.analysis.deformed, moved, l.text("Tekent de staven tussen hun verplaatste knopen, vergroot.", "Draws the members between their displaced nodes, enlarged."));
            add("analysis.reactions", l.text("Reacties", "Reactions"), "section.plane-z", Change::Reactions, app.analysis.reactions, held, l.text("Tekent bij elke oplegging de kracht op de constructie.", "Draws at every support the force on the structure."));
            add("analysis.supports", l.text("Opleggingen", "Supports"), "section.plane-z", Change::Supports, app.analysis.supports, loaded, l.text("Tekent bij elke oplegging haar symbool en bij elk scharnierend staafeinde een cirkel.", "Draws a symbol at every support and a circle at every released member end."));
            add("analysis.loads", l.text("Belastingen", "Loads"), "file.import", Change::Loads, app.analysis.loads.is_some(), cases > 0, l.text("Tekent de belastingen van een belastinggeval als pijlen.", "Draws the loads of a load case as arrows."));
            add("analysis.case-next", l.text("Volgend geval", "Next case"), "page.next", Change::Case(true), false, cases > 1, l.text("Toont de belastingen van het volgende belastinggeval.", "Shows the loads of the next load case."));
            add("analysis.case-previous", l.text("Vorig geval", "Previous case"), "page.previous", Change::Case(false), false, cases > 1, l.text("Toont de belastingen van het vorige belastinggeval.", "Shows the loads of the previous load case."));
            add("analysis.set-next", l.text("Volgend resultaat", "Next result set"), "page.next", Change::Set(true), false, sets > 1, l.text("Toont de resultaten van het volgende belastinggeval of de volgende combinatie.", "Shows the results of the next load case or combination."));
            add("analysis.set-previous", l.text("Vorig resultaat", "Previous result set"), "page.previous", Change::Set(false), false, sets > 1, l.text("Toont de resultaten van het vorige belastinggeval of de vorige combinatie.", "Shows the results of the previous load case or combination."));
            add("analysis.larger", l.text("Groter", "Larger"), "view.zoom-in", Change::Scale(true), false, loaded, l.text("Tekent de lijnen en pijlen groter.", "Draws the diagrams and arrows larger."));
            add("analysis.smaller", l.text("Kleiner", "Smaller"), "view.zoom-out", Change::Scale(false), false, loaded, l.text("Tekent de lijnen en pijlen kleiner.", "Draws the diagrams and arrows smaller."));
        }
        // which field of a simulation file colours its mesh, at which time step
        {
            use crate::app::fields::FieldChange as F;
            let fields = app.shown_fields();
            let (channels, steps) = fields.as_ref().map_or((0, 0), |f| (f.channels.len(), f.steps.len()));
            let ways = [
                ("field.next", F::NextChannel(true), l.text("Volgend veld", "Next field"), "page.next", channels > 0, l.text("Kleurt het net naar het volgende veld van het bestand, zoals een temperatuur of een verplaatsing.", "Colours the mesh by the file's next field, such as a temperature or a displacement.")),
                ("field.previous", F::NextChannel(false), l.text("Vorig veld", "Previous field"), "page.previous", channels > 0, l.text("Kleurt het net naar het vorige veld van het bestand.", "Colours the mesh by the file's previous field.")),
                ("field.step-next", F::NextStep(true), l.text("Volgende stap", "Next step"), "page.next", steps > 1, l.text("Toont de waarden van de volgende tijdstap.", "Shows the values of the next time step.")),
                ("field.step-previous", F::NextStep(false), l.text("Vorige stap", "Previous step"), "page.previous", steps > 1, l.text("Toont de waarden van de vorige tijdstap.", "Shows the values of the previous time step.")),
            ];
            for (id, change, label, icon, enabled, detail) in ways {
                list.push(Command::new(id, label, go(Message::Field(change))).icon(small(icon), large(icon)).enabled(enabled).detail(detail));
            }
        }
        // how the points of a cloud are coloured
        {
            use crate::cloud_color::CloudColor as C;
            let ways = [
                ("cloud.color-stored", C::Stored, l.text("Eigen kleur", "Stored colour"), "object.show", l.text("Kleurt de punten zoals het bestand ze bewaart: hun kleuren, of hun klasse of scan met de intensiteit als tint.", "Colours the points as the file stores them: their colours, or their class or scan shaded by intensity.")),
                ("cloud.color-elevation", C::Elevation, l.text("Hoogte", "Elevation"), "resource.level", l.text("Kleurt de punten naar hun hoogte, van blauw laag naar rood hoog.", "Colours the points by their height, from blue low to red high.")),
                ("cloud.color-intensity", C::Intensity, l.text("Intensiteit", "Intensity"), "theme.light", l.text("Kleurt de punten naar wat ze terugkaatsten, van donker naar licht. Een bestand zonder intensiteit wordt wit.", "Colours the points by what they reflected, from dark to light. A file without intensity turns white.")),
                ("cloud.color-class", C::Class, l.text("Klasse of scan", "Class or scan"), "construction.types", l.text("Geeft elke klasse van een geclassificeerde wolk, of elke scan, één kleur.", "Gives every class of a classified cloud, or every scan, one colour.")),
            ];
            for (id, way, label, icon, detail) in ways {
                list.push(Command::new(id, label, go(Message::CloudColor(way))).icon(small(icon), large(icon)).mode(app.cloud_color == way).enabled(loaded).detail(detail));
            }
        }
        for planned in PLANNED {
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            let (message, ready, mode) = (planned.event(&app.collab).map(|e| go(Message::Collab(e))), planned.enabled(&app.collab), planned.mode(&app.collab));
            // optimizing works on a model of IFC on disk: the one open or the one picked
            #[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
            let ready = ready && (planned.id != "collaborate.optimize" || app.optimizer_source().is_some());
            #[cfg(not(all(feature = "validator", not(target_arch = "wasm32"))))]
            let (message, ready, mode): (Option<Msg>, bool, Option<bool>) = (None, false, None);
            let mut command = Command::new(planned.id, planned.label(l), message.clone().unwrap_or(Msg::Dialog(None))).icon(small(planned.icon), large(planned.icon)).enabled(message.is_some() && ready).detail(planned.detail(l));
            // a command that switches something shows whether it is on
            if let Some(on) = mode {
                command = command.mode(on);
            }
            list.push(command);
        }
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
