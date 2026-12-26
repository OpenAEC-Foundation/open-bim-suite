//! Terrain in the GIS tab: the ground around the project as a surface with its contours (design
//! in `docs/superpowers/specs/2026-11-18-civil-design.md`).
//!
//! Two ways to a surface, both through `bim-civil`:
//!
//! - the heights of the national height model around the place of the project, fetched as a grid;
//! - a surveyor's file of points, triangulated.
//!
//! A surface is added to the project as a model: the ground as one element, each contour a line
//! that can be picked and says its height. In the Dutch national grid it lands where the other
//! map layers do (see `gis`), with the project's zero level at the ground of the place unless a
//! model says at which height it stands; a file in coordinates of its own keeps them, moved to
//! its first point.

use crate::ext::site::*;
use crate::app::{App, Message as AppMessage};
use crate::model::{Layer, Model};
use crate::theme::Palette;
use bim_civil::tin::{self, Input, Tin};
use bim_gis::{Frame, Rd};
use glam::DVec3;
use iced::widget::text::Wrapping;
use iced::widget::column;
use iced::{Element, Task};
use openaec_ui::Language;
use std::path::PathBuf;
use std::sync::Arc;

pub use crate::app::kinds::site::terrain::INTERVALS;
/// The cells a fetched terrain has in all, about.
#[cfg(not(target_arch = "wasm32"))]
const CELLS: usize = 250_000;
/// How far over the ground a contour is drawn, so it shows on it (metres).
const OVER: f64 = 0.02;


pub use crate::app::kinds::site::terrain::Kept;

pub use crate::app::kinds::site::terrain::Note;

pub use crate::app::kinds::site::terrain::Facts;

pub use crate::app::kinds::site::terrain::Done;

pub use crate::app::kinds::site::terrain::Rain;

/// The names a surface's layers get, in the language of the interface.
#[derive(Debug, Clone)]
pub struct Words {
    pub model: String,
    pub ground: String,
    pub contours: String,
}

pub use crate::app::kinds::site::terrain::Message;

#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
/// The model of a surface: the ground as one element and its contours as lines. `level` is the
/// height of the source at the project's zero level: the surface's own heights are relative to
/// it, the properties say the source's heights.
pub fn surface_model(tin: &Tin, interval: f64, level: f64, source: &str, words: &Words, skipped: usize) -> (Model, Facts) {
    let (low, high) = tin.range().unwrap_or((0.0, 0.0));
    let positions: Vec<f32> = tin.points.iter().flat_map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    let indices: Vec<u32> = tin.triangles.iter().flatten().copied().collect();
    let normals = crate::model::smooth_normals(&positions, &indices);
    let ground_props = serde_json::json!({
        "Name": words.ground,
        "Source": source,
        "Points": tin.points.len(),
        "Triangles": tin.triangles.len(),
        "Area (m²)": (tin.area() * 10.0).round() / 10.0,
        "Lowest (m)": round(low + level),
        "Highest (m)": round(high + level),
        "Height at the zero level (m)": round(level),
    });
    let count = indices.len() as u32;
    let ground = Layer {
        name: words.ground.clone(),
        color: [0.62, 0.66, 0.50],
        positions,
        normals,
        indices,
        elements: vec![(1, 0, count)],
        props: vec![(1, ground_props.to_string())],
        ..Layer::default()
    };
    // the contours: each level a curve of its own, a little over the ground
    let mut lines = Layer { name: words.contours.clone(), color: [0.33, 0.27, 0.18], ..Layer::default() };
    // round in the heights of the source, as a map has them: 2, 3, 4 m NAP, wherever the project's
    // zero level lies
    let levels = tin.contours_from(interval, level);
    for (k, (height, chains)) in levels.iter().enumerate() {
        let element = k as u64 + 2;
        let first = lines.lines.len() as u32;
        for chain in chains {
            let start = lines.vertex_count() as u32;
            for p in chain {
                lines.positions.extend([p[0] as f32, p[1] as f32, (height + OVER) as f32]);
                lines.normals.extend([0.0, 0.0, 1.0]);
            }
            for i in 0..chain.len().saturating_sub(1) as u32 {
                lines.lines.extend([start + i, start + i + 1]);
            }
        }
        let count = lines.lines.len() as u32 - first;
        if count > 0 {
            lines.line_elements.push((element, first, count));
            lines.props.push((element, serde_json::json!({ "Name": words.contours, "Height (m)": round(height + level), "Source": source }).to_string()));
        }
    }
    let facts = Facts { points: tin.points.len(), triangles: tin.triangles.len(), low: low + level, high: high + level, contours: lines.line_elements.len(), skipped };
    (Model::new(PathBuf::from(&words.model), "Terrain", vec![ground, lines]), facts)
}

/// The names of the model of the rain and its layers, in the language of the interface.
#[derive(Debug, Clone)]
pub struct RainWords {
    pub model: String,
    pub streams: String,
    pub pools: String,
}

/// The part of a surface that has to drain through a place before a stream is drawn there.
const STREAM: f64 = 0.01;
/// Water less deep than this is no pool: a height model is no better than that (metres).
const POOL: f64 = 0.05;

/// Where rain runs over a surface and where it stays: each stream a line, each pool the water
/// that stands in it. `level` is the height of the source at the project's zero level.
pub fn rain_model(tin: &Tin, level: f64, words: &RainWords) -> (Model, Rain) {
    let runs = bim_civil::Drainage::of(tin);
    let (streams, pools) = (runs.streams(tin, tin.area() * STREAM), runs.pools(tin, POOL));
    let mut lines = Layer { name: words.streams.clone(), color: [0.10, 0.38, 0.78], ..Layer::default() };
    for (k, stream) in streams.iter().enumerate() {
        let (start, first) = (lines.vertex_count() as u32, lines.lines.len() as u32);
        for p in &stream.points {
            // over the contours, so it shows where they cross
            lines.positions.extend([p[0] as f32, p[1] as f32, (p[2] + 2.0 * OVER) as f32]);
            lines.normals.extend([0.0, 0.0, 1.0]);
        }
        for i in 0..stream.points.len() as u32 - 1 {
            lines.lines.extend([start + i, start + i + 1]);
        }
        let element = k as u64 + 1;
        lines.line_elements.push((element, first, lines.lines.len() as u32 - first));
        let length: f64 = stream.points.windows(2).map(|p| DVec3::from(p[0]).distance(p[1].into())).sum();
        lines.props.push((element, serde_json::json!({ "Name": words.streams, "Drains (m²)": stream.area.round(), "Length (m)": round(length) }).to_string()));
    }
    let mut water = Layer { name: words.pools.clone(), color: [0.36, 0.62, 0.90], ..Layer::default() };
    for (k, pool) in pools.iter().enumerate() {
        let first = water.indices.len() as u32;
        let mut area = 0.0;
        for t in &pool.triangles {
            let wet = bim_civil::drainage::under_water(tin.triangles[*t as usize].map(|i| tin.points[i as usize]), pool.level);
            if wet.len() < 3 {
                continue;
            }
            let start = water.vertex_count() as u32;
            for p in &wet {
                water.positions.extend([p[0] as f32, p[1] as f32, (pool.level + OVER) as f32]);
                water.normals.extend([0.0, 0.0, 1.0]);
            }
            for i in 1..wet.len() as u32 - 1 {
                water.indices.extend([start, start + i, start + i + 1]);
                let (a, b, c) = (wet[0], wet[i as usize], wet[i as usize + 1]);
                area += ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0;
            }
        }
        let element = (streams.len() + k) as u64 + 1;
        water.elements.push((element, first, water.indices.len() as u32 - first));
        water.props.push((element, serde_json::json!({
            "Name": words.pools,
            "Depth (m)": round(pool.depth()),
            "Water level (m)": round(pool.level + level),
            "Area (m²)": (area * 10.0).round() / 10.0,
            "Volume (m³)": (pool.volume * 10.0).round() / 10.0,
        }).to_string()));
    }
    let facts = Rain { streams: streams.len(), pools: pools.len(), volume: pools.iter().map(|p| p.volume).sum() };
    (Model::new(PathBuf::from(&words.model), "Terrain", vec![lines, water]), facts)
}

/// A height to the millimetre, for a property.
fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The surface of a grid of heights of the national grid, in the coordinates of `frame`. `level`
/// is the height at the project's zero level when a model says it; else the ground at the zero
/// of the frame takes it (or, with that outside the grid, the middle of the grid).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn of_grid(grid: &bim_gis::heights::Grid, frame: &Frame, level: Option<f64>, interval: f64, words: &Words) -> Result<Done, String> {
    if grid.known() == 0 {
        return Err("the height model has no heights here".into());
    }
    let mut heights = grid.heights.clone();
    tin::fill_gaps(grid.cols, grid.rows, &mut heights);
    let cell_of = |rd: Rd| {
        let (c, r) = ((rd.x - grid.west) / grid.cell[0], (grid.north - rd.y) / grid.cell[1]);
        (c >= 0.0 && r >= 0.0 && (c as usize) < grid.cols && (r as usize) < grid.rows).then(|| r as usize * grid.cols + c as usize)
    };
    let level = level.unwrap_or_else(|| f64::from(heights[cell_of(frame.origin).unwrap_or(grid.rows / 2 * grid.cols + grid.cols / 2)]));
    let relative: Vec<f32> = heights.iter().map(|z| (f64::from(*z) - level) as f32).collect();
    let tin = Tin::from_grid(grid.cols, grid.rows, &relative, |c, r| frame.local(grid.point(c, r)));
    let (model, facts) = surface_model(&tin, interval, level, bim_gis::heights::SOURCE, words, 0);
    Ok(Done { model: Arc::new(model), tin: Arc::new(tin), frame: Some(*frame), level, facts })
}

/// The surface of a surveyor's file of points. Points in the Dutch national grid go through
/// `frame` (how the grid lies in the project) and `level`, as fetched heights do; other points
/// keep their coordinates, moved to the first of them.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub fn of_points(text: &str, file: &str, frame: &Frame, level: Option<f64>, interval: f64, words: &Words) -> Result<Done, String> {
    let parsed = bim_civil::points::parse(text, bim_civil::points::Order::Auto);
    let Some(first) = parsed.points.first() else { return Err(format!("{file}: no points with a height found")) };
    let in_grid = parsed.points.iter().all(|p| Rd::new(p.x, p.y).valid());
    let level = if in_grid { level.unwrap_or(first.z) } else { 0.0 };
    let points: Vec<[f64; 3]> = parsed
        .points
        .iter()
        .map(|p| if in_grid { frame.local(Rd::new(p.x, p.y)) } else { [p.x - first.x, p.y - first.y] })
        .zip(&parsed.points)
        .map(|([x, y], p)| [x, y, p.z - level])
        .collect();
    let built = Tin::build(&Input { points: &points, ..Input::default() }).map_err(|e| format!("{file}: {e}"))?;
    let (model, facts) = surface_model(&built.tin, interval, level, file, words, parsed.skipped);
    Ok(Done { model: Arc::new(model), tin: Arc::new(built.tin), frame: in_grid.then_some(*frame), level, facts })
}

#[easy_ext::ext(TerrainExt)]
pub impl App {
    fn update_terrain(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Interval(interval) => self.gis.terrain.interval = interval,
            Message::Fetch(l) => {
                let Some(center) = self.gis_center().filter(|_| !self.gis.terrain.working) else { return Task::none() };
                let (frame, _) = self.gis_frame(center);
                self.gis.terrain.working = true;
                self.gis.terrain.note = None;
                let words = self.terrain_words(l, None);
                let bounds = bim_gis::pdok::Bounds::around(center, f64::from(self.gis.radius));
                return fetch_task(bounds, frame, self.gis_level(), self.gis.terrain.interval, words);
            }
            Message::Pick(l) => {
                if self.gis.terrain.working {
                    return Task::none();
                }
                // the frame a file in the national grid lands in: the project's, or one at its own points
                let frame = self.gis_center().map(|center| self.gis_frame(center).0);
                let words = self.terrain_words(l, Some(l.text("Oppervlak", "Surface")));
                self.gis.terrain.working = true;
                return pick_task(frame, self.gis_level(), self.gis.terrain.interval, words);
            }
            Message::Level(typed) => {
                self.gis.terrain.level = typed;
                self.gis.terrain.measured = None;
            }
            Message::Measure => {
                let typed = crate::document::typed_number(&self.gis.terrain.level);
                self.gis.terrain.measured = typed.zip(self.kept_surface()).map(|(level, kept)| (level, kept.tin.volume(level - kept.level)));
            }
            Message::Rain(l) => {
                let Some((model, tin, level)) = self.kept_surface().filter(|_| !self.gis.terrain.working).map(|kept| (kept.model, kept.tin.clone(), kept.level)) else { return Task::none() };
                let words = RainWords {
                    model: l.text("Regenwater", "Rainwater").to_string(),
                    streams: l.text("Waterloop", "Water course").to_string(),
                    pools: l.text("Plas", "Pool").to_string(),
                };
                self.gis.terrain.working = true;
                return rain_task(model, tin, level, words);
            }
            Message::Rained(ground, model, rain) => {
                self.gis.terrain.working = false;
                self.take_rain(ground, model, rain);
            }
            Message::Done(done) => {
                self.gis.terrain.working = false;
                match done {
                    Some(Ok(done)) => self.take_surface(done),
                    Some(Err(why)) => self.gis.terrain.note = Some(Note::Failed(why)),
                    None => {}
                }
            }
        }
        Task::none()
    }

    /// For the command line (`--gis PLACE`): the terrain around the place chosen, fetched and
    /// added. Waits for the service.
    #[cfg(not(target_arch = "wasm32"))]
    fn open_terrain(&mut self, l: Language) -> Result<(), String> {
        let Some(center) = self.gis_center() else { return Ok(()) };
        let (frame, _) = self.gis_frame(center);
        let bounds = bim_gis::pdok::Bounds::around(center, f64::from(self.gis.radius));
        let done = fetch(bounds, frame, self.gis_level(), self.gis.terrain.interval, self.terrain_words(l, None))?;
        self.take_surface(done);
        Ok(())
    }

    /// The names of a surface's model and layers: the model after the place, or after `named`.
    fn terrain_words(&self, l: Language, named: Option<&str>) -> Words {
        let place = self.gis.place.as_ref().map_or_else(String::new, |place| place.name.clone());
        let model = match named {
            Some(name) => name.to_string(),
            None => crate::gis::file_name(l.text("Terrein", "Terrain"), &place).trim_end_matches(".geojson").trim().to_string(),
        };
        Words { model, ground: l.text("Terrein", "Terrain").to_string(), contours: l.text("Hoogtelijnen", "Contours").to_string() }
    }

    /// The surface made last, while its model is open.
    fn kept_surface(&self) -> Option<&Kept> {
        self.gis.terrain.kept.as_ref().filter(|kept| self.models.iter().any(|entry| entry.model.id == kept.model))
    }

    /// The terrain map layers are laid on: the surface made last, when it lies in their frame.
    fn kept_terrain(&self) -> Option<&Kept> {
        self.kept_surface().filter(|kept| kept.mapped)
    }

    /// Adds a surface to the project: in the national grid where the map layers lie, else as
    /// its file has it.
    fn take_surface(&mut self, done: Done) {
        let first_model = self.models.is_empty();
        self.gis.terrain.kept = Some(Kept { model: done.model.id, tin: done.tin.clone(), level: done.level, mapped: done.frame.is_some() });
        self.gis.terrain.measured = None;
        let georeferenced = self.georeferenced();
        let to_scene = georeferenced.map_or(DVec3::ZERO, |(_, to_scene)| to_scene);
        let id = done.model.id;
        // the ground of this place loaded before (with another radius or interval): this one comes
        // in its stead, and the rain over that surface goes
        let before = done.frame.and_then(|_| self.models.iter().position(|entry| self.is_map_layer(&entry.model) && entry.model.path == done.model.path));
        match before {
            Some(i) => {
                self.refresh_gis_layer(i, done.model.clone(), to_scene);
                self.drop_rain();
            }
            None => self.add_model(done.model.clone()),
        }
        if let Some(frame) = done.frame {
            // a map layer: no zero point of its own, and it sets the project's zero where no model does
            if before.is_none() {
                self.gis.fetched.push(id);
                if let Some(entry) = self.models.last_mut() {
                    entry.placed.moved = to_scene;
                }
            }
            if georeferenced.is_none() {
                self.gis.zero = Some(frame.origin);
                self.gis.zero_level = Some(done.level);
            }
            self.replace_models();
        }
        if first_model {
            self.fit();
        }
        self.side_tab = crate::app::SideTab::Gis;
        self.gis.terrain.note = Some(Note::Loaded(done.facts));
    }

    /// Takes the rain worked out last off the project.
    fn drop_rain(&mut self) {
        let at = self.gis.terrain.rain.take().and_then(|(id, _)| self.models.iter().position(|entry| entry.model.id == id));
        if let Some(i) = at {
            self.models.remove(i);
            self.gis.fetched.retain(|id| self.models.iter().any(|entry| entry.model.id == *id));
            self.reindex_model_layers();
        }
    }

    /// Lays the rain over the surface it was worked out for, in place of that worked out before;
    /// nothing when that surface was closed in the meantime.
    fn take_rain(&mut self, ground: u64, model: Arc<Model>, rain: Rain) {
        let Some(moved) = self.models.iter().find(|entry| entry.model.id == ground).map(|entry| entry.placed.moved) else { return };
        self.drop_rain();
        let id = model.id;
        self.add_model(model);
        // it goes with the ground: no zero point of its own
        self.gis.fetched.push(id);
        if let Some(entry) = self.models.last_mut() {
            entry.placed.moved = moved;
        }
        self.replace_models();
        self.gis.terrain.rain = Some((id, rain));
    }

    /// The terrain section of the GIS tab.
    fn terrain_section(&self, p: Palette, l: Language) -> Element<'static, AppMessage> {
        use openaec_ui::design::widgets::{self as w, ButtonKind as K, Density as D};
        let look = p.look;
        use crate::gis::lined;
        let note = |words: String| lined(w::secondary(look, words).wrapping(Wrapping::WordOrGlyph));
        let plain = |words: String| lined(w::body(look, words).wrapping(Wrapping::WordOrGlyph));
        let state = &self.gis.terrain;
        if cfg!(target_arch = "wasm32") {
            return note(l.text("De browserversie haalt nog geen terrein op.", "The browser build does not fetch terrain yet.").to_string());
        }
        let mut rows = column![].spacing(4);
        let intervals: Vec<(f64, String)> = INTERVALS.into_iter().map(|interval| (interval, format!("{interval} m"))).collect();
        rows = rows.push(w::property_row(look, l.text("Hoogtelijnen", "Contours"), w::choice_bar(look, w::ChoiceWeight::Setting, &intervals, &[], INTERVALS.len(), state.interval, |interval| AppMessage::Gis(crate::gis::Message::Terrain(Message::Interval(interval))))));
        let ready = !state.working;
        let send = |message: Message| AppMessage::Gis(crate::gis::Message::Terrain(message));
        rows = rows.push(lined(
            w::button(look, if state.working { l.text("Terrein wordt opgehaald…", "Fetching the terrain…") } else { l.text("Terrein laden", "Load terrain") }, K::Secondary, D::Compact, None, (ready && self.gis_center().is_some()).then(|| send(Message::Fetch(l)))),
        ));
        rows = rows.push(lined(
            w::button(look, l.text("Oppervlak uit puntenbestand…", "Surface from a points file…"), K::Secondary, D::Compact, None, ready.then(|| send(Message::Pick(l)))),
        ));
        match &state.note {
            Some(Note::Loaded(facts)) => {
                rows = rows.push(plain(format!("{}: {:.2} – {:.2} m", l.text("Terrein", "Terrain"), facts.low, facts.high)));
                rows = rows.push(plain(format!("{}: {}", l.text("Hoogtelijnen", "Contours"), facts.contours)));
                if facts.skipped > 0 {
                    rows = rows.push(note(format!("{}: {}", l.text("Regels zonder punt overgeslagen", "Lines without a point left out"), facts.skipped)));
                }
            }
            Some(Note::Failed(why)) => rows = rows.push(note(why.clone())),
            None => {}
        }
        // what of the surface lies above and below a level
        if self.kept_surface().is_some() {
            rows = rows.push(
                w::property_row(look, l.text("Grondverzet tegen niveau (m)", "Cut and fill against level (m)"), w::text_field_submit(look, "0.00", &state.level, Some(move |typed| send(Message::Level(typed))), send(Message::Measure), D::Compact)),
            );
            if let Some((level, volume)) = &state.measured {
                rows = rows.push(plain(format!("{} {level:.2} m: {:.0} m³", l.text("Boven", "Above"), volume.above)));
                rows = rows.push(plain(format!("{} {level:.2} m: {:.0} m³", l.text("Onder", "Below"), volume.below)));
            }
        }
        // where rain runs over it
        if self.kept_surface().is_some() {
            rows = rows.push(lined(
                w::button(look, l.text("Waar loopt regenwater heen?", "Where does rain run?"), K::Secondary, D::Compact, None, ready.then(|| send(Message::Rain(l)))),
            ));
            if let Some((_, rain)) = state.rain.as_ref().filter(|(id, _)| self.models.iter().any(|entry| entry.model.id == *id)) {
                rows = rows.push(plain(format!("{}: {}", l.text("Waterlopen", "Water courses"), rain.streams)));
                rows = rows.push(plain(format!("{}: {} ({:.1} m³)", l.text("Plassen", "Pools"), rain.pools, rain.volume)));
                rows = rows.push(note(l.text("Alleen het maaiveld telt: niets zakt weg en er zijn geen kolken of riolen. Plassen vanaf 5 cm diep.", "Only the ground counts: nothing soaks away and there are no gullies or sewers. Pools from 5 cm deep.").to_string()));
            }
        }
        rows.into()
    }
}

/// Works out the rain over a surface on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
fn rain_task(ground: u64, tin: Arc<Tin>, level: f64, words: RainWords) -> Task<AppMessage> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(rain_model(&tin, level, &words));
    });
    Task::perform(rx, move |made| {
        AppMessage::Gis(crate::gis::Message::Terrain(match made {
            Ok((model, rain)) => Message::Rained(ground, Arc::new(model), rain),
            Err(_) => Message::Done(Some(Err("the rain was not worked out".into()))),
        }))
    })
}

#[cfg(target_arch = "wasm32")]
fn rain_task(ground: u64, tin: Arc<Tin>, level: f64, words: RainWords) -> Task<AppMessage> {
    let (model, rain) = rain_model(&tin, level, &words);
    Task::done(AppMessage::Gis(crate::gis::Message::Terrain(Message::Rained(ground, Arc::new(model), rain))))
}

/// The ground in `bounds` as a surface in the coordinates of `frame`.
#[cfg(not(target_arch = "wasm32"))]
fn fetch(bounds: bim_gis::pdok::Bounds, frame: Frame, level: Option<f64>, interval: f64, words: Words) -> Result<Done, String> {
    let side = bounds.max.x - bounds.min.x;
    let cells = bim_gis::heights::cells(side, CELLS);
    let answer = crate::gis::get_bytes(&bim_gis::heights::coverage_url(bounds, cells, cells))?;
    of_grid(&bim_gis::heights::parse(&answer)?, &frame, level, interval, &words)
}

/// Fetches the terrain on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
fn fetch_task(bounds: bim_gis::pdok::Bounds, frame: Frame, level: Option<f64>, interval: f64, words: Words) -> Task<AppMessage> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(fetch(bounds, frame, level, interval, words));
            });
            rx.await.unwrap_or_else(|_| Err("the terrain did not come back".into()))
        },
        |result| AppMessage::Gis(crate::gis::Message::Terrain(Message::Done(Some(result)))),
    )
}

/// Asks for a file of survey points (the native dialog), then makes its surface on a worker
/// thread; nothing when the dialog is closed.
#[cfg(not(target_arch = "wasm32"))]
fn pick_task(frame: Option<Frame>, level: Option<f64>, interval: f64, mut words: Words) -> Task<AppMessage> {
    let dialog = rfd::AsyncFileDialog::new().set_title("Survey points").add_filter("CSV, TXT, XYZ, PNT", &["csv", "txt", "xyz", "pnt", "asc"]);
    Task::perform(
        async move {
            let file = dialog.pick_file().await?;
            let (name, path) = (file.file_name(), file.path().to_path_buf());
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                words.model = format!("{} {name}", words.model);
                let made = std::fs::read(&path).map_err(|e| format!("{name}: {e}")).and_then(|bytes| {
                    let text = String::from_utf8_lossy(&bytes);
                    // a file in the national grid without a project place: the frame lies at its first point
                    let own = bim_civil::points::parse(&text, bim_civil::points::Order::Auto).points.first().map(|p| Frame::at(Rd::new(p.x, p.y)));
                    let frame = frame.or(own).unwrap_or(Frame::at(Rd::new(0.0, 0.0)));
                    of_points(&text, &name, &frame, level, interval, &words)
                });
                let _ = tx.send(made);
            });
            Some(rx.await.unwrap_or_else(|_| Err("the surface was not made".into())))
        },
        |result| AppMessage::Gis(crate::gis::Message::Terrain(Message::Done(result))),
    )
}

/// The browser build does not fetch or pick yet.
#[cfg(target_arch = "wasm32")]
fn fetch_task(_: bim_gis::pdok::Bounds, _: Frame, _: Option<f64>, _: f64, _: Words) -> Task<AppMessage> {
    Task::done(AppMessage::Gis(crate::gis::Message::Terrain(Message::Done(None))))
}

#[cfg(target_arch = "wasm32")]
fn pick_task(_: Option<Frame>, _: Option<f64>, _: f64, _: Words) -> Task<AppMessage> {
    Task::done(AppMessage::Gis(crate::gis::Message::Terrain(Message::Done(None))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_gis::heights::Grid;

    fn words() -> Words {
        Words { model: "Terrain".into(), ground: "Terrain".into(), contours: "Contours".into() }
    }

    /// A grid of 11 by 11 heights every 10 m around a place: one metre up every ten to the east,
    /// from 2 m above NAP at the west edge, and a gap (a building) in the middle.
    fn grid(center: Rd) -> Grid {
        let mut heights: Vec<f32> = (0..11).flat_map(|_| (0..11).map(|c| 2.0 + c as f32)).collect();
        heights[5 * 11 + 5] = f32::NAN;
        Grid { west: center.x - 55.0, north: center.y + 55.0, cell: [10.0, 10.0], cols: 11, rows: 11, heights }
    }

    #[test]
    fn a_model_that_says_its_height_takes_the_terrain_at_that_height() {
        // the project's zero level lies 3 m above NAP: the ground runs from 1 m below it to 9 m above
        let center = Rd::new(154_800.0, 463_200.0);
        let done = of_grid(&grid(center), &Frame::at(center), Some(3.0), 1.0, &words()).unwrap();
        assert_eq!(done.level, 3.0);
        let tin_low = done.model.layers[0].positions.chunks_exact(3).map(|p| p[2]).fold(f32::INFINITY, f32::min);
        assert!((tin_low + 1.0).abs() < 1e-6, "{tin_low}");
        // a grid without any height is no terrain
        let mut empty = grid(center);
        empty.heights.iter_mut().for_each(|z| *z = f32::NAN);
        assert!(of_grid(&empty, &Frame::at(center), None, 1.0, &words()).is_err());
    }

    #[test]
    fn contours_lie_at_round_heights_of_the_source_whatever_the_zero_level() {
        // the ground at the place lies at 6.37 m NAP: the contours are those of whole metres NAP
        let center = Rd::new(154_800.0, 463_200.0);
        let done = of_grid(&grid(center), &Frame::at(center), Some(6.37), 1.0, &words()).unwrap();
        let heights: Vec<f64> = done.model.layers[1].line_elements.iter().map(|(id, ..)| serde_json::from_str::<serde_json::Value>(&done.model.props[id]).unwrap()["Height (m)"].as_f64().unwrap()).collect();
        assert_eq!(heights, (2..12).map(f64::from).collect::<Vec<_>>());
        // and drawn there: the contour of 3 m NAP 3.37 m under the zero level (and a little over the ground)
        let (_, first, _) = done.model.layers[1].line_elements[1];
        let at = done.model.layers[1].lines[first as usize] as usize;
        assert!((f64::from(done.model.layers[1].positions[3 * at + 2]) - (3.0 - 6.37 + OVER)).abs() < 1e-5);
    }

    #[test]
    fn a_points_file_becomes_a_surface_in_its_own_coordinates_or_in_the_grid() {
        // local coordinates: moved to the first point, heights as in the file
        let local = "1,1000,2000,10.0,TOPO\n2,1020,2000,12.0,TOPO\n3,1020,2020,12.0,TOPO\n4,1000,2020,10.0,TOPO\nnot a point\n";
        let done = of_points(local, "survey.csv", &Frame::at(Rd::new(0.0, 0.0)), None, 0.5, &words()).unwrap();
        assert_eq!((done.frame, done.level, done.facts.points, done.facts.triangles, done.facts.skipped), (None, 0.0, 4, 2, 1));
        assert_eq!((done.facts.low, done.facts.high, done.facts.contours), (10.0, 12.0, 4));
        let ground = &done.model.layers[0];
        let east = ground.positions.chunks_exact(3).map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(east, 20.0);
        // in the national grid: through the frame of the project, the first point at the zero level
        let grid = "155000 463000 1.5\n155020 463000 2.5\n155020 463020 2.5\n155000 463020 1.5\n";
        let frame = Frame::at(Rd::new(154_990.0, 462_990.0));
        let done = of_points(grid, "terrein.xyz", &frame, None, 0.5, &words()).unwrap();
        assert_eq!((done.frame, done.level), (Some(frame), 1.5));
        let ground = &done.model.layers[0];
        let (west, low) = ground.positions.chunks_exact(3).fold((f32::INFINITY, f32::INFINITY), |(w, l), p| (w.min(p[0]), l.min(p[2])));
        assert_eq!((west, low), (10.0, 0.0));
        // too few points, or none
        assert!(of_points("1,0,0,1\n2,1,1,1\n", "two.csv", &frame, None, 0.5, &words()).unwrap_err().starts_with("two.csv"));
        assert!(of_points("nothing here\n", "none.csv", &frame, None, 0.5, &words()).is_err());
    }

    #[test]
    #[ignore = "asks the live services of PDOK"]
    fn the_live_height_service_gives_the_ground_of_a_place() {
        let center = Rd::new(154_792.0, 463_172.0);
        let done = fetch(bim_gis::pdok::Bounds::around(center, 100.0), Frame::at(center), None, 0.5, words()).unwrap();
        // 200 m at half a metre: 400 cells a side, a few metres above NAP
        assert_eq!(done.facts.points, 160_000);
        assert!(done.facts.low > -5.0 && done.facts.high < 25.0 && done.facts.contours >= 2, "{:?}", done.facts);
    }
}
