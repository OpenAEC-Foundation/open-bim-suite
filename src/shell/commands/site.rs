//! The commands of GIS and Geotechnics.

use super::*;

impl Studio {
    /// The site: maps, soundings and borings, terrain and surroundings.
    pub(super) fn site_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        list.extend([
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
        ]);
    }
}
