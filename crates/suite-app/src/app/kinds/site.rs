//! Data types of the site product that the core holds (the app's state and messages).
//! They live here, below the product, so the core does not depend on it; the product
//! re-exports them at their old paths.

pub mod gis {
use crate::model::Model;
use bim_gis::pdok::{Layer, Place};
use bim_gis::{Frame, Rd};
use openaec_ui::Language;
use std::sync::Arc;

/// What the GIS tab holds.
#[derive(Debug, Clone)]
pub struct Gis {
    /// What is typed to search.
    pub query: String,
    pub searching: bool,
    /// The places of the last search; `None` before one.
    pub found: Option<Vec<Place>>,
    /// The place chosen.
    pub place: Option<Place>,
    /// The grid point at the zero of the project while no model says where it lies: the place
    /// of the first fetch, kept while a model fetched then is open.
    pub zero: Option<Rd>,
    /// The height above NAP at the project's zero level while no model says it: the ground at
    /// the zero, set by the first terrain.
    pub zero_level: Option<f64>,
    /// The models fetched (their ids).
    pub fetched: Vec<u64>,
    /// The terrain section.
    pub terrain: crate::app::kinds::site::terrain::State,
    /// The map section.
    pub map: crate::app::kinds::site::map::State,
    /// The Geotechnics tab.
    pub geo: crate::app::kinds::site::geo::State,
    pub radius: u32,
    /// Which layers to fetch, as [`Layer::ALL`].
    pub layers: [bool; bim_gis::pdok::Layer::COUNT],
    pub fetching: bool,
    /// What the last search or fetch came to.
    pub note: Option<Note>,
    /// The sections of the GIS and Geotechnics tabs that are folded, by their names.
    pub folded: std::collections::BTreeSet<&'static str>,
}

/// The section with where the maps and heights come from: folded until it is asked for.
pub const SOURCES: &str = "sources";

impl Default for Gis {
    fn default() -> Self {
        Gis { query: String::new(), searching: false, found: None, place: None, zero: None, zero_level: None, fetched: Vec::new(), terrain: Default::default(), map: Default::default(), geo: Default::default(), radius: RADII[1], layers: [true; bim_gis::pdok::Layer::COUNT], fetching: false, note: None, folded: [SOURCES].into() }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Fold a section of the tab, or open it.
    Fold(&'static str),
    Query(String),
    Search,
    Found(Result<Vec<Place>, String>),
    Pick(usize),
    Radius(u32),
    Layer(Layer, bool),
    /// Fetch the surroundings; the models are named in the language of the interface.
    Fetch(Language),
    /// What was fetched, with how the grid lay in the project when it was asked.
    Fetched(Result<(Frame, Vec<Fetched>), String>),
    /// The terrain section.
    Terrain(crate::app::kinds::site::terrain::Message),
    /// The map section.
    Map(crate::app::kinds::site::map::Message),
    /// The Geotechnics tab.
    Geo(crate::app::kinds::site::geo::Message),
}

/// What the last search or fetch came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// The features loaded per layer, and whether the area held more than was asked for.
    Loaded(Vec<(Layer, usize)>, bool),
    Failed(String),
}

/// The features of a layer as fetched: a model of them, or none where the area has none.
#[derive(Debug, Clone)]
pub struct Fetched {
    pub layer: Layer,
    pub model: Option<Arc<Model>>,
    /// What the reader took off the coordinates (metres of the project).
    pub first: [f64; 2],
    pub count: usize,
    /// The area holds more than was asked for.
    pub more: bool,
}

/// The radii offered for the surroundings (metres).
pub const RADII: [u32; 3] = [100, 250, 500];
}

pub mod terrain {
use crate::model::Model;
use bim_civil::tin::Tin;
use bim_gis::Frame;
use openaec_ui::Language;
use std::sync::Arc;

/// What the terrain section holds.
#[derive(Debug, Clone)]
pub struct State {
    pub interval: f64,
    pub working: bool,
    pub note: Option<Note>,
    /// The last surface made, to lay map layers on and to measure.
    pub kept: Option<Kept>,
    /// The level typed to measure against (m, in the heights of the source).
    pub level: String,
    /// The level measured against and what lies above and below it.
    pub measured: Option<(f64, bim_civil::Volume)>,
    /// The model of the rain over the surface kept, and what it came to.
    pub rain: Option<(u64, Rain)>,
}

impl Default for State {
    fn default() -> Self {
        State { interval: INTERVALS[1], working: false, note: None, kept: None, level: String::new(), measured: None, rain: None }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Interval(f64),
    /// Fetch the ground around the place.
    Fetch(Language),
    /// Ask for a file of survey points.
    Pick(Language),
    /// The surface fetched or read; `None` when the dialog was closed.
    Done(Option<Result<Done, String>>),
    /// The level to measure against, as typed.
    Level(String),
    /// Work out what of the surface lies above and below the level typed.
    Measure,
    /// Work out where rain runs over the surface.
    Rain(Language),
    /// Where it runs over the surface that was added as this model.
    Rained(u64, Arc<Model>, Rain),
}

/// The rain over a surface in numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rain {
    pub streams: usize,
    pub pools: usize,
    /// The water that stays in the pools (m³).
    pub volume: f64,
}

/// What the last terrain came to.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    Loaded(Facts),
    Failed(String),
}

/// A surface kept after it was added to the project.
#[derive(Debug, Clone)]
pub struct Kept {
    /// The model it was added as.
    pub model: u64,
    /// In the coordinates of the project, heights from the project's zero level.
    pub tin: Arc<Tin>,
    /// The height of the source at the project's zero level (m).
    pub level: f64,
    /// Whether it lies in the frame of the map layers (not a file in coordinates of its own).
    pub mapped: bool,
}

/// A surface made, ready to add to the project.
#[derive(Debug, Clone)]
pub struct Done {
    pub model: Arc<Model>,
    /// The surface itself, in the coordinates of the model.
    pub tin: Arc<Tin>,
    /// How the grid lay in the project when the surface was made; `None` for a file in
    /// coordinates of its own.
    pub frame: Option<Frame>,
    /// The height of the source that lies at the project's zero level (m).
    pub level: f64,
    pub facts: Facts,
}

/// A surface in numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facts {
    pub points: usize,
    pub triangles: usize,
    /// The lowest and highest height as the source gives them (m).
    pub low: f64,
    pub high: f64,
    pub contours: usize,
    /// The lines of a points file that were no point.
    pub skipped: usize,
}

/// The contour intervals offered (metres).
pub const INTERVALS: [f64; 3] = [0.25, 0.5, 1.0];
}

pub mod map {
use crate::model::Model;
use bim_gis::Frame;
use openaec_ui::Language;
use std::sync::Arc;

/// What the map section holds.
#[derive(Debug, Clone)]
pub struct State {
    pub source: Source,
    /// The address and layer of the user's own service, as typed.
    pub url: String,
    pub layer: String,
    pub working: bool,
    pub note: Option<Note>,
}

impl Default for State {
    fn default() -> Self {
        State { source: Source::Background, url: String::new(), layer: String::new(), working: false, note: None }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Source(Source),
    Url(String),
    LayerName(String),
    /// Fetch the map around the place; the model is named in the language of the interface.
    Fetch(Language),
    Done(Result<Done, String>),
}

/// Which map is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The background map of the Netherlands.
    Background,
    /// The aerial photograph of the Netherlands.
    Aerial,
    /// A web map service named by the user.
    Own,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// The metres a pixel of the loaded picture covers.
    Loaded(f64),
    Failed(String),
}

/// A map made, ready to add to the project.
#[derive(Debug, Clone)]
pub struct Done {
    pub model: Arc<Model>,
    /// How the grid lay in the project when the map was made.
    pub frame: Frame,
    /// The metres a pixel of its picture covers.
    pub pixel: f64,
}
}

pub mod geo {
use bim_civil::ground::{Boring, Sounding};
use openaec_ui::Language;

/// What the geotechnics tab holds.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub working: bool,
    pub note: Option<Note>,
    /// The borings loaded, to make a model of the ground of.
    pub borings: Vec<Boring>,
    pub borings_note: Option<Note>,
    /// The blocks of the last model of the ground.
    pub modelled: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Fetch the tests around the place.
    Fetch(Language),
    /// Ask for GEF files.
    Pick(Language),
    /// The tests read; `None` when the dialog was closed.
    Done(Language, Option<Result<Read, String>>),
    /// Fetch the borings around the place.
    FetchBorings(Language),
    /// Ask for GEF files of borings.
    PickBorings(Language),
    /// The borings read; `None` when the dialog was closed.
    Bored(Language, Option<Result<Bored, String>>),
    /// Make a model of the ground of the borings loaded.
    Model(Language),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    /// The tests loaded; how many of them say no place; whether the area holds more than were
    /// fetched; the files or tests that could not be read.
    Loaded { count: usize, unplaced: usize, more: bool, failed: Vec<String> },
    /// Nothing found around the place.
    Nothing,
    Failed(String),
}

/// The tests read, ready to add to the project.
#[derive(Debug, Clone)]
pub struct Read {
    pub soundings: Vec<Sounding>,
    /// Where they come from, for their properties.
    pub source: String,
    /// The area holds more tests than were fetched.
    pub more: bool,
    /// What could not be read, and why.
    pub failed: Vec<String>,
}

/// The borings read, ready to add to the project.
#[derive(Debug, Clone)]
pub struct Bored {
    pub borings: Vec<Boring>,
    pub source: String,
    pub more: bool,
    pub failed: Vec<String>,
}
}
