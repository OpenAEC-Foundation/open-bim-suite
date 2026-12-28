//! The commands of the point cloud.

use super::*;

impl Studio {
    /// Pointcloud: how the points show, the meshes, exports and drawing made of a cloud (on the
    /// desktop) and the card with what the file holds and how the jobs are done.
    pub(super) fn cloud_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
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
            let (points, mesh, view, drawing, cancel) = (event(Cloud::Export(Export::Points)), event(Cloud::Export(Export::Mesh)), event(Cloud::DrawingView), event(Cloud::Export(Export::Drawing)), event(Cloud::Cancel));
            #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
            let (cloud, idle, last, running) = (false, false, false, false);
            #[cfg(not(all(feature = "pointcloud", not(target_arch = "wasm32"))))]
            let (terrain, surface, closed, smaller, larger, points, mesh, view, drawing, cancel): (Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>, Option<Msg>) = (None, None, None, None, None, None, None, None, None, None);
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
            add("cloud.drawing-view", l.text("Tekenweergave", "Drawing view"), "drawing.section", view, cloud && boxed, l.text("Toont de plak bij een vlak van de doorsnedebox recht van voren in een eigen tabblad. De box is de uitsnede: versleep de vlakken ervan. Het vlak en de dikte staan bij de details van de puntenwolk.", "Shows the slab at a face of the section box square on in a tab of its own. The box is its crop: drag its faces. The face and the depth are with the details of the point cloud."));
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
    }

    /// How the points of a cloud are coloured.
    pub(super) fn cloud_color_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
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
    }
}
