//! The open services of PDOK, the geodata platform of the Dutch government: what to ask and how
//! to read the answer. They need no key and no account.
//!
//! - The place search (Locatieserver): an address, street, town or postcode to a point of RD New.
//! - The cadastral map (BRK, the land registry): the parcels in a square.
//! - The register of buildings and addresses (BAG): the buildings in a square.
//!
//! A request tells the service where one is looking; nothing else goes along. The caller sends
//! it: no network here.

use crate::rd::{Frame, Rd};
use serde_json::{json, Map, Value};

const SEARCH: &str = "https://api.pdok.nl/bzk/locatieserver/search/v3_1/free";
const PARCELS: &str = "https://api.pdok.nl/kadaster/brk-kadastrale-kaart/ogc/v1/collections/perceel/items";
const BUILDINGS: &str = "https://api.pdok.nl/kadaster/bag/ogc/v2/collections/pand/items";
/// The large-scale topography (BGT): what the ground is, object by object.
const ROADS: &str = "https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/wegdeel/items";
const ROADSIDES: &str = "https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/ondersteunendwegdeel/items";
const WATER: &str = "https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/waterdeel/items";
const VEGETATION: &str = "https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/begroeidterreindeel/items";
const BARE: &str = "https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/onbegroeidterreindeel/items";
/// The heights of the buildings, from the 3D register of buildings (3DBAG).
const HEIGHTS: &str = "https://api.3dbag.nl/collections/pand/items";
/// RD New as the services name it.
const RD_CRS: &str = "http://www.opengis.net/def/crs/EPSG/0/28992";
/// The features a service gives in one page, at most.
pub const PAGE: usize = 1000;

/// A place the search found.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// As the search writes it: "Stadhuisplein 1, 3811LM Amersfoort".
    pub name: String,
    /// What it is, in the search's own word: `adres`, `weg`, `woonplaats`, `postcode`, `gemeente`.
    pub kind: String,
    pub rd: Rd,
}

/// The address of a search for `query`, for the `rows` best places.
pub fn search_url(query: &str, rows: usize) -> String {
    format!("{SEARCH}?q={}&rows={rows}&fl=weergavenaam,type,centroide_rd", encode(query.trim()))
}

/// The places in the answer to a search, the best first. A place without a point is left out.
pub fn parse_search(answer: &str) -> Result<Vec<Place>, String> {
    let answer: Value = serde_json::from_str(answer).map_err(|e| format!("the place search answered something else than JSON: {e}"))?;
    let docs = answer["response"]["docs"].as_array().ok_or("the place search answered without a list of places")?;
    Ok(docs
        .iter()
        .filter_map(|doc| {
            Some(Place { name: doc["weergavenaam"].as_str()?.to_string(), kind: doc["type"].as_str().unwrap_or_default().to_string(), rd: point(doc["centroide_rd"].as_str()?)? })
        })
        .collect())
}

/// The point of a `POINT(x y)`.
fn point(wkt: &str) -> Option<Rd> {
    let inner = wkt.trim().strip_prefix("POINT")?.trim().strip_prefix('(')?.strip_suffix(')')?;
    let mut numbers = inner.split_whitespace().map(str::parse::<f64>);
    let rd = Rd::new(numbers.next()?.ok()?, numbers.next()?.ok()?);
    rd.valid().then_some(rd)
}

/// A square of the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: Rd,
    pub max: Rd,
}

impl Bounds {
    /// The square of `radius` to each side of `center`.
    pub fn around(center: Rd, radius: f64) -> Self {
        Bounds { min: Rd::new(center.x - radius, center.y - radius), max: Rd::new(center.x + radius, center.y + radius) }
    }

    pub fn center(self) -> Rd {
        Rd::new((self.min.x + self.max.x) / 2.0, (self.min.y + self.max.y) / 2.0)
    }
}

/// What can be asked for around a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    /// The parcels of the cadastral map.
    Parcels,
    /// The buildings of the register of buildings and addresses.
    Buildings,
    /// The roads of the large-scale topography: carriageways, cycle paths, pavements, parking.
    Roads,
    /// What lies beside a road: verges and traffic islands.
    Roadsides,
    /// Water: ditches, canals, ponds.
    Water,
    /// Ground with plants on it: grass, shrubs, wood, fields.
    Vegetation,
    /// Ground without: yards, paved and unpaved terrain.
    Bare,
}

impl Layer {
    pub const ALL: [Layer; 7] = [Layer::Parcels, Layer::Buildings, Layer::Roads, Layer::Roadsides, Layer::Water, Layer::Vegetation, Layer::Bare];
    pub const COUNT: usize = Layer::ALL.len();

    /// Whether it is a layer of the large-scale topography (BGT): areas of the ground, of which
    /// the register also keeps those that are no longer there.
    pub fn topography(self) -> bool {
        !matches!(self, Layer::Parcels | Layer::Buildings)
    }

    /// The colour its areas are drawn in (`#rrggbb`), where it has one of its own.
    pub fn fill(self) -> Option<&'static str> {
        match self {
            Layer::Parcels | Layer::Buildings => None,
            Layer::Roads => Some("#8c8c8c"),
            Layer::Roadsides => Some("#b9b49f"),
            Layer::Water => Some("#6fa8dc"),
            Layer::Vegetation => Some("#8fbf7a"),
            Layer::Bare => Some("#d6cba3"),
        }
    }

    /// Its name in a file and on the command line.
    pub fn key(self) -> &'static str {
        match self {
            Layer::Parcels => "parcels",
            Layer::Buildings => "buildings",
            Layer::Roads => "roads",
            Layer::Roadsides => "roadsides",
            Layer::Water => "water",
            Layer::Vegetation => "vegetation",
            Layer::Bare => "bare",
        }
    }

    /// Where its features are asked for.
    fn items(self) -> &'static str {
        match self {
            Layer::Parcels => PARCELS,
            Layer::Buildings => BUILDINGS,
            Layer::Roads => ROADS,
            Layer::Roadsides => ROADSIDES,
            Layer::Water => WATER,
            Layer::Vegetation => VEGETATION,
            Layer::Bare => BARE,
        }
    }

    /// Whose data it is, to say with the data.
    pub fn source(self) -> &'static str {
        match self {
            Layer::Parcels => "Kadaster, BRK Kadastrale kaart (PDOK)",
            Layer::Buildings => "Kadaster, BAG (PDOK)",
            _ => "Basisregistratie Grootschalige Topografie, BGT (PDOK)",
        }
    }
}

/// The address of the first page of a layer's features in `bounds`, in RD New.
pub fn items_url(layer: Layer, bounds: Bounds) -> String {
    let crs = encode(RD_CRS);
    format!("{}?f=json&limit={PAGE}&bbox={:.1},{:.1},{:.1},{:.1}&bbox-crs={crs}&crs={crs}", layer.items(), bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y)
}

/// A page of a layer's features.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// The features as the service gives them: GeoJSON, coordinates in RD New.
    pub features: Vec<Value>,
    /// The address of the page after this one, when there is one.
    pub next: Option<String>,
}

/// The page in an answer. The address of the next page counts only when it is the layer's own:
/// an answer cannot send the caller elsewhere.
pub fn parse_page(layer: Layer, answer: &str) -> Result<Page, String> {
    let answer: Value = serde_json::from_str(answer).map_err(|e| format!("the service answered something else than JSON: {e}"))?;
    let features = answer["features"].as_array().ok_or("the service answered without features")?.clone();
    let next = answer["links"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|link| link["rel"] == "next")
        .and_then(|link| link["href"].as_str())
        .filter(|href| href.strip_prefix(layer.items()).is_some_and(|rest| rest.starts_with('?')))
        .map(str::to_string);
    Ok(Page { features, next })
}

/// What a feature is called: a parcel by its cadastral designation (`AMF00 E 7948`), a building
/// by the number of its register.
pub fn name(layer: Layer, properties: &Map<String, Value>) -> String {
    let text = |key: &str| match &properties.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    match layer {
        Layer::Parcels => [text("akr_kadastrale_gemeente_code_waarde"), text("sectie"), text("perceelnummer")].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" "),
        Layer::Buildings => text("identificatie"),
        // what it is: its function, what it is made of, or its kind
        _ => [text("functie"), text("fysiek_voorkomen"), text("type"), text("plus_type")].into_iter().find(|part| !part.is_empty() && part != "waardeOnbekend").unwrap_or_default(),
    }
}

/// The address of the first page of the heights of the buildings in `bounds`.
pub fn heights_url(bounds: Bounds) -> String {
    format!("{HEIGHTS}?limit=100&bbox={:.1},{:.1},{:.1},{:.1}", bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y)
}

/// The heights in an answer of the 3D register: per building, by the number of its register, how
/// far its roof (70 % of it lies under this) stands above the ground beside it (m). And the
/// address of the page after this one, when it is the register's own.
pub fn parse_heights(answer: &str) -> Result<(Vec<(String, f64)>, Option<String>), String> {
    let answer: Value = serde_json::from_str(answer).map_err(|e| format!("the 3D register answered something else than JSON: {e}"))?;
    let mut heights = Vec::new();
    for feature in answer["features"].as_array().into_iter().flatten() {
        for (id, object) in feature["CityObjects"].as_object().into_iter().flatten() {
            let attributes = &object["attributes"];
            let (Some(roof), Some(ground)) = (attributes["b3_h_dak_70p"].as_f64().or_else(|| attributes["b3_h_dak_max"].as_f64()), attributes["b3_h_maaiveld"].as_f64()) else { continue };
            let number = id.rsplit('.').next().unwrap_or(id);
            if roof - ground > 0.5 && number.chars().all(|c| c.is_ascii_digit()) {
                heights.push((number.to_string(), ((roof - ground) * 100.0).round() / 100.0));
            }
        }
    }
    let next = answer["links"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|link| link["rel"] == "next")
        .and_then(|link| link["href"].as_str())
        .filter(|href| href.strip_prefix(HEIGHTS).is_some_and(|rest| rest.starts_with('?')))
        .map(str::to_string);
    Ok((heights, next))
}

/// The buildings with their height: each feature whose number the heights know gets `height`,
/// so a reader draws it as a block of that height.
pub fn with_heights(items: &mut [Value], heights: &[(String, f64)]) -> usize {
    let by: std::collections::HashMap<&str, f64> = heights.iter().map(|(id, h)| (id.as_str(), *h)).collect();
    let mut given = 0;
    for item in items {
        let Some(height) = item["properties"]["identificatie"].as_str().and_then(|id| by.get(id).copied()) else { continue };
        item["properties"]["height"] = json!(height);
        given += 1;
    }
    given
}

/// The features of a layer for a GeoJSON reader, in the coordinates of a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    /// A GeoJSON feature collection in metres of the project (see [`Frame`]).
    pub geojson: Value,
    /// Its first position: what a reader that moves a file to a local origin takes off.
    pub first: Option<[f64; 2]>,
    /// The features in it.
    pub count: usize,
}

/// The features of a layer as one GeoJSON collection in the coordinates of `frame`. Each feature
/// has its `name` and keeps what the register says about it (links to other records left out).
/// A parcel comes as its boundary lines, a building as its area.
pub fn collection(layer: Layer, items: &[Value], frame: &Frame) -> Collection {
    collection_on(layer, items, frame, None)
}

/// The height of the ground at a place of the project, where it is known.
pub type Ground<'a> = &'a dyn Fn(f64, f64) -> Option<f64>;

/// How far over the ground a feature lies, so it shows on it (m).
pub const LIFT: f64 = 0.05;
/// The longest piece of a boundary line between two heights of the ground (m).
const STEP: f64 = 5.0;

/// As [`collection`], with the features laid on the ground: a parcel's boundary follows it,
/// a height every few metres, and a building lies flat at the highest ground under its outline.
/// Where the ground is not known a boundary keeps the last height it had.
pub fn collection_on(layer: Layer, items: &[Value], frame: &Frame, ground: Option<Ground>) -> Collection {
    let mut features = Vec::new();
    for item in items {
        // the topography keeps what was: an object whose registration ended is not there now
        if layer.topography() && !item["properties"]["eind_registratie"].is_null() {
            continue;
        }
        let Some(geometry) = item.get("geometry").and_then(|g| shape(layer, g, frame, ground)) else { continue };
        let given = item["properties"].as_object().cloned().unwrap_or_default();
        let mut properties = Map::new();
        properties.insert("name".into(), json!(name(layer, &given)));
        properties.insert("source".into(), json!(layer.source()));
        if let Some(fill) = layer.fill() {
            properties.insert("fill".into(), json!(fill));
        }
        for (key, value) in given {
            // a link to another record of the register is no property of this one
            if key.ends_with(".href") || key == "rdf_seealso" || value.is_null() {
                continue;
            }
            properties.entry(key).or_insert(value);
        }
        features.push(json!({ "type": "Feature", "geometry": geometry, "properties": properties }));
    }
    let first = features.first().and_then(|f| first_position(&f["geometry"]["coordinates"]));
    let count = features.len();
    // a name that is not WGS 84: the coordinates are metres, however small
    let geojson = json!({
        "type": "FeatureCollection",
        "crs": { "type": "name", "properties": { "name": "Project metres (from EPSG:28992)" } },
        "features": features,
    });
    Collection { geojson, first, count }
}

/// A geometry of the service in the coordinates of `frame`: the rings of a parcel as lines, a
/// building as it is, both on the ground when it is given. `None` for anything but areas.
fn shape(layer: Layer, geometry: &Value, frame: &Frame, ground: Option<Ground>) -> Option<Value> {
    let polygons: Vec<Vec<Vec<[f64; 2]>>> = match geometry["type"].as_str()? {
        "Polygon" => vec![rings(&geometry["coordinates"], frame)?],
        "MultiPolygon" => geometry["coordinates"].as_array()?.iter().map(|polygon| rings(polygon, frame)).collect::<Option<_>>()?,
        _ => return None,
    };
    match layer {
        Layer::Parcels => {
            let lines: Vec<Value> = polygons.iter().flatten().map(|ring| draped(ring, ground)).collect();
            Some(json!({ "type": "MultiLineString", "coordinates": lines }))
        }
        // a building and an area of the topography: flat, on the ground
        _ => {
            let flat = |polygon: &Vec<Vec<[f64; 2]>>| -> Value {
                // the highest ground under the outline, so the whole building shows
                let top = ground.and_then(|ground| polygon.first()?.iter().filter_map(|p| ground(p[0], p[1])).reduce(f64::max));
                let position = |p: &[f64; 2]| match top {
                    Some(top) => json!([p[0], p[1], top + LIFT]),
                    None => json!([p[0], p[1]]),
                };
                Value::Array(polygon.iter().map(|ring| Value::Array(ring.iter().map(position).collect())).collect())
            };
            Some(match &polygons[..] {
                [one] if geometry["type"] == "Polygon" => json!({ "type": "Polygon", "coordinates": flat(one) }),
                many => json!({ "type": "MultiPolygon", "coordinates": many.iter().map(flat).collect::<Vec<_>>() }),
            })
        }
    }
}

/// The rings of a polygon of the service in the coordinates of `frame`.
fn rings(polygon: &Value, frame: &Frame) -> Option<Vec<Vec<[f64; 2]>>> {
    polygon
        .as_array()?
        .iter()
        .map(|ring| ring.as_array()?.iter().map(|p| Some(frame.local(Rd::new(p.get(0)?.as_f64()?, p.get(1)?.as_f64()?)))).collect::<Option<Vec<_>>>())
        .collect()
}

/// A line as positions: as it is without ground; on the ground with a height at its points and
/// every few metres between them.
fn draped(line: &[[f64; 2]], ground: Option<Ground>) -> Value {
    let Some(ground) = ground else { return Value::Array(line.iter().map(|p| json!([p[0], p[1]])).collect()) };
    let mut last = 0.0;
    let mut at = |p: [f64; 2]| {
        last = ground(p[0], p[1]).map_or(last, |z| z + LIFT);
        json!([p[0], p[1], last])
    };
    let mut out = Vec::new();
    for pair in line.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let pieces = ((a[0] - b[0]).hypot(a[1] - b[1]) / STEP).ceil().max(1.0) as usize;
        for k in 0..pieces {
            let t = k as f64 / pieces as f64;
            out.push(at([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]));
        }
    }
    if let Some(end) = line.last() {
        out.push(at(*end));
    }
    Value::Array(out)
}

/// The first position in nested positions.
fn first_position(coordinates: &Value) -> Option<[f64; 2]> {
    let list = coordinates.as_array()?;
    match (list.first().and_then(Value::as_f64), list.get(1).and_then(Value::as_f64)) {
        (Some(x), Some(y)) => Some([x, y]),
        _ => first_position(list.first()?),
    }
}

/// `s` for the query of an address: everything but letters, digits and `-._~` escaped.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the place search answers, shortened.
    const FOUND: &str = r#"{"response":{"numFound":464241,"start":0,"docs":[
        {"type":"weg","weergavenaam":"Stadhuisplein, Amersfoort","centroide_rd":"POINT(154841.405 463136.52)"},
        {"type":"adres","weergavenaam":"Stadhuisplein 1, 3811LM Amersfoort","centroide_rd":"POINT(154792.05 463172.16)"},
        {"type":"adres","weergavenaam":"Without a point"},
        {"type":"adres","weergavenaam":"Elsewhere","centroide_rd":"POINT(0 0)"}]}}"#;

    #[test]
    fn a_search_is_asked_with_the_query_escaped() {
        let url = search_url("  Stadhuisplein 1, Amersfoort & co ", 5);
        assert_eq!(url, "https://api.pdok.nl/bzk/locatieserver/search/v3_1/free?q=Stadhuisplein%201%2C%20Amersfoort%20%26%20co&rows=5&fl=weergavenaam,type,centroide_rd");
        assert!(search_url("Curaçao", 1).contains("q=Cura%C3%A7ao&"));
    }

    #[test]
    fn the_places_found_come_with_their_point_and_one_without_is_left_out() {
        let places = parse_search(FOUND).unwrap();
        assert_eq!(places.len(), 2, "{places:?}");
        assert_eq!(places[1], Place { name: "Stadhuisplein 1, 3811LM Amersfoort".into(), kind: "adres".into(), rd: Rd::new(154_792.05, 463_172.16) });
        assert!(parse_search("<html>").unwrap_err().contains("JSON"));
        assert!(parse_search("{}").is_err());
    }

    #[test]
    fn features_are_asked_in_the_square_in_rd_new() {
        let bounds = Bounds::around(Rd::new(154_800.0, 463_200.0), 100.0);
        assert_eq!(bounds.center(), Rd::new(154_800.0, 463_200.0));
        let url = items_url(Layer::Parcels, bounds);
        assert!(url.starts_with("https://api.pdok.nl/kadaster/brk-kadastrale-kaart/ogc/v1/collections/perceel/items?f=json&limit=1000&bbox=154700.0,463100.0,154900.0,463300.0&bbox-crs=http%3A%2F%2F"), "{url}");
        assert!(url.ends_with("&crs=http%3A%2F%2Fwww.opengis.net%2Fdef%2Fcrs%2FEPSG%2F0%2F28992"), "{url}");
        assert!(items_url(Layer::Buildings, bounds).starts_with("https://api.pdok.nl/kadaster/bag/ogc/v2/collections/pand/items?"));
    }

    #[test]
    fn a_page_gives_its_features_and_the_next_page_of_the_same_service_only() {
        let page = |next: &str| format!(r#"{{"type":"FeatureCollection","links":[{{"rel":"self","href":"x"}},{{"rel":"next","href":"{next}"}}],"features":[{{"type":"Feature"}}]}}"#);
        let own = "https://api.pdok.nl/kadaster/bag/ogc/v2/collections/pand/items?cursor=abc";
        assert_eq!(parse_page(Layer::Buildings, &page(own)).unwrap(), Page { features: vec![json!({"type": "Feature"})], next: Some(own.into()) });
        // the next page of another service, or of another host, is not followed
        assert_eq!(parse_page(Layer::Parcels, &page(own)).unwrap().next, None);
        assert_eq!(parse_page(Layer::Buildings, &page("https://example.org/items?cursor=abc")).unwrap().next, None);
        assert_eq!(parse_page(Layer::Buildings, &page("https://api.pdok.nl/kadaster/bag/ogc/v2/collections/pand/items.evil.org/?x")).unwrap().next, None);
        // the last page has no next
        assert_eq!(parse_page(Layer::Buildings, r#"{"features":[]}"#).unwrap(), Page { features: vec![], next: None });
        assert!(parse_page(Layer::Buildings, r#"{"title":"Bad request"}"#).is_err());
    }

    #[test]
    fn the_collection_names_each_feature_and_keeps_what_the_register_says() {
        let frame = Frame::at(Rd::new(154_800.0, 463_200.0));
        let building = json!({"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[154803.0,463203.0],[154796.0,463198.0],[154792.0,463204.0],[154803.0,463203.0]]]},
            "properties":{"identificatie":"0307100000370278","bouwjaar":1974,"status":"Pand in gebruik","name":"given","oppervlakte":null,"verblijfsobject.href":["https://example.org/a"],"rdf_seealso":"http://example.org/b"}});
        let without_shape = json!({"type":"Feature","geometry":null,"properties":{}});
        let point = json!({"type":"Feature","geometry":{"type":"Point","coordinates":[154803.0,463203.0]},"properties":{}});
        let collection = collection(Layer::Buildings, &[without_shape, point, building], &frame);
        assert_eq!((collection.count, collection.first), (1, Some([3.0, 3.0])));
        // a name that says metres, so a reader does not take small numbers for degrees
        let crs = collection.geojson["crs"]["properties"]["name"].as_str().unwrap();
        assert!(!crs.contains("CRS84") && !crs.ends_with("4326"), "{crs}");
        let feature = &collection.geojson["features"][0];
        assert_eq!(feature["geometry"], json!({"type":"Polygon","coordinates":[[[3.0,3.0],[-4.0,-2.0],[-8.0,4.0],[3.0,3.0]]]}));
        let b = &feature["properties"];
        assert_eq!((b["name"].as_str(), b["bouwjaar"].as_i64(), b["source"].as_str()), (Some("0307100000370278"), Some(1974), Some("Kadaster, BAG (PDOK)")));
        assert!(b.get("verblijfsobject.href").is_none() && b.get("rdf_seealso").is_none() && b.get("oppervlakte").is_none());
    }

    #[test]
    fn features_lie_on_the_ground_where_it_is_known() {
        // ground that rises a metre every ten to the east, known only east of the zero
        let ground = |x: f64, _y: f64| (x >= 0.0).then_some(x / 10.0);
        let frame = Frame::at(Rd::new(100_000.0, 400_000.0));
        let parcel = json!({"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[100000.0,400000.0],[100020.0,400000.0],[100020.0,400004.0],[100000.0,400000.0]]]},"properties":{}});
        let on = collection_on(Layer::Parcels, &[parcel], &frame, Some(&ground));
        let line = on.geojson["features"][0]["geometry"]["coordinates"][0].as_array().unwrap().clone();
        // 20 m in four pieces, 4 m in one, back in five: a height at each, a little over the ground
        assert_eq!(line.len(), 4 + 1 + 5 + 1);
        assert_eq!(line[0], json!([0.0, 0.0, LIFT]));
        assert_eq!(line[2], json!([10.0, 0.0, 1.0 + LIFT]));
        assert_eq!(line[4], json!([20.0, 0.0, 2.0 + LIFT]));
        assert_eq!(on.first, Some([0.0, 0.0]));
        // a building lies flat at the highest ground under its outline
        let building = json!({"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[100010.0,400000.0],[100030.0,400000.0],[100030.0,400010.0],[100010.0,400000.0]]]},"properties":{"identificatie":"1"}});
        let on = collection_on(Layer::Buildings, &[building.clone()], &frame, Some(&ground));
        assert_eq!(on.geojson["features"][0]["geometry"]["coordinates"][0][0], json!([10.0, 0.0, 3.0 + LIFT]));
        // where no ground is known the building stays as it was
        let west = Frame::at(Rd::new(100_100.0, 400_000.0));
        let off = collection_on(Layer::Buildings, &[building], &west, Some(&ground));
        assert_eq!(off.geojson["features"][0]["geometry"]["coordinates"][0][0], json!([-90.0, 0.0]));
    }

    #[test]
    fn a_parcel_comes_as_its_boundary_lines_in_the_frame_of_the_project() {
        // a parcel of two parts, the first with a hole; the project's x axis points north
        let parcel = json!({"type":"Feature","geometry":{"type":"MultiPolygon","coordinates":[
            [[[100010.0,400000.0],[100020.0,400000.0],[100020.0,400010.0],[100010.0,400000.0]], [[100012.0,400001.0],[100018.0,400001.0],[100018.0,400006.0],[100012.0,400001.0]]],
            [[[100030.0,400000.0],[100040.0,400000.0],[100040.0,400010.0],[100030.0,400000.0]]]]},
            "properties":{"akr_kadastrale_gemeente_code_waarde":"AMF00","sectie":"E","perceelnummer":7948,"kadastrale_grootte_waarde":6242}});
        let single = json!({"type":"Feature","geometry":{"type":"Polygon","coordinates":[[[100000.0,400000.0],[100005.0,400000.0],[100005.0,400005.0],[100000.0,400000.0]]]},"properties":{"sectie":"E","perceelnummer":1}});
        let frame = Frame { origin: Rd::new(100_000.0, 400_000.0), rotation: 90.0 };
        let collection = collection(Layer::Parcels, &[parcel, single], &frame);
        assert_eq!(collection.count, 2);
        let first = collection.first.unwrap();
        assert!(first[0].abs() < 1e-9 && (first[1] + 10.0).abs() < 1e-9, "{first:?}");
        let feature = &collection.geojson["features"][0];
        assert_eq!(feature["geometry"]["type"], "MultiLineString");
        assert_eq!(feature["geometry"]["coordinates"].as_array().unwrap().len(), 3);
        assert_eq!((feature["properties"]["name"].as_str(), feature["properties"]["kadastrale_grootte_waarde"].as_i64()), (Some("AMF00 E 7948"), Some(6242)));
        let single = &collection.geojson["features"][1];
        assert_eq!((single["geometry"]["type"].as_str(), single["geometry"]["coordinates"].as_array().unwrap().len(), single["properties"]["name"].as_str()), (Some("MultiLineString"), 1, Some("E 1")));
    }

    #[test]
    fn the_topography_comes_as_coloured_areas_of_what_is_there_now() {
        let frame = Frame::at(Rd::new(74_500.0, 412_200.0));
        let square = |x: f64| json!({"type": "Polygon", "coordinates": [[[x, 412_200.0], [x + 10.0, 412_200.0], [x + 10.0, 412_210.0], [x, 412_210.0], [x, 412_200.0]]]});
        let items = vec![
            json!({"type": "Feature", "geometry": square(74_500.0), "properties": {"functie": "rijbaan lokale weg", "fysiek_voorkomen": "gesloten verharding", "eind_registratie": null}}),
            // a road that was: its registration ended
            json!({"type": "Feature", "geometry": square(74_520.0), "properties": {"functie": "fietspad", "eind_registratie": "2020-07-13T07:33:19Z"}}),
        ];
        let roads = collection(Layer::Roads, &items, &frame);
        assert_eq!(roads.count, 1);
        let road = &roads.geojson["features"][0];
        assert_eq!((road["geometry"]["type"].as_str(), road["properties"]["name"].as_str(), road["properties"]["fill"].as_str()), (Some("Polygon"), Some("rijbaan lokale weg"), Some("#8c8c8c")));
        // water has no function: it is named by its kind
        let water = collection(Layer::Water, &[json!({"type": "Feature", "geometry": square(74_500.0), "properties": {"type": "watervlakte", "plus_type": "sloot", "eind_registratie": null}})], &frame);
        assert_eq!((water.geojson["features"][0]["properties"]["name"].as_str(), water.geojson["features"][0]["properties"]["fill"].as_str()), (Some("watervlakte"), Some("#6fa8dc")));
        // every layer of the topography is asked of the register's own address, each its own
        let urls: Vec<String> = Layer::ALL.into_iter().filter(|l| l.topography()).map(|l| items_url(l, Bounds::around(Rd::new(74_500.0, 412_200.0), 100.0))).collect();
        assert_eq!(urls.len(), 5);
        assert!(urls.iter().all(|u| u.starts_with("https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/")) && urls[0].contains("/wegdeel/items?"));
        // and its next page counts only there
        let next = r#"{"features":[],"links":[{"rel":"next","href":"https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/wegdeel/items?cursor=x"}]}"#;
        assert!(parse_page(Layer::Roads, next).unwrap().next.is_some());
        assert!(parse_page(Layer::Water, next).unwrap().next.is_none());
    }

    #[test]
    fn a_building_gets_its_height_from_the_3d_register() {
        let answer = r#"{"type":"FeatureCollection","features":[
            {"type":"CityJSONFeature","id":"NL.IMBAG.Pand.0580100000242391","CityObjects":{
                "NL.IMBAG.Pand.0580100000242391":{"attributes":{"b3_h_dak_70p":10.895,"b3_h_dak_max":12.0,"b3_h_maaiveld":-0.133}},
                "NL.IMBAG.Pand.0580100000242391-0":{"attributes":{}}}},
            {"type":"CityJSONFeature","id":"NL.IMBAG.Pand.0580100000000002","CityObjects":{"NL.IMBAG.Pand.0580100000000002":{"attributes":{"b3_h_dak_70p":null,"b3_h_dak_max":null,"b3_h_maaiveld":0.1}}}}],
            "links":[{"rel":"next","href":"https://api.3dbag.nl/collections/pand/items?bbox=1,2,3,4&offset=100"},{"rel":"self","href":"x"}]}"#;
        let (heights, next) = parse_heights(answer).unwrap();
        assert_eq!(heights, vec![("0580100000242391".to_string(), 11.03)]);
        assert_eq!(next.as_deref(), Some("https://api.3dbag.nl/collections/pand/items?bbox=1,2,3,4&offset=100"));
        // a next page elsewhere is not followed
        assert!(parse_heights(r#"{"features":[],"links":[{"rel":"next","href":"https://example.org/collections/pand/items?x"}]}"#).unwrap().1.is_none());
        let mut items = vec![json!({"properties": {"identificatie": "0580100000242391"}}), json!({"properties": {"identificatie": "0580100000000009"}})];
        assert_eq!(with_heights(&mut items, &heights), 1);
        assert_eq!((items[0]["properties"]["height"].as_f64(), items[1]["properties"].get("height")), (Some(11.03), None));
        assert!(heights_url(Bounds::around(Rd::new(74_500.0, 412_200.0), 100.0)).starts_with("https://api.3dbag.nl/collections/pand/items?limit=100&bbox=74400.0,412100.0,"));
    }
}
