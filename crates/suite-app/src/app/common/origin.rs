//! The zero point of each model: a mark with its three axes over the 3D view, always in sight, and
//! in the right pane, for the model picked in the explorer, where the model is moved to and where
//! its zero point lies in it.
//!
//! Moving a model moves all of it, its zero point along: the models are combined again with the
//! move added to the model's place ([`Model::combine_moved`]), so world coordinates stay those of
//! the file. Moving the zero point leaves the model where it is: only the mark moves. Both are
//! kept in the project file (see [`super::project_file`]), never in the model's own file, and
//! each change of them is a step to take back ([`Places`]).

use crate::app::{App, Message as AppMessage, ModelEntry};
use crate::model::Model;
use crate::theme::Palette;
use glam::{DVec3, Mat4, Vec3};
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::{column, row};
use iced::{alignment, mouse, Color, Element, Length, Point, Rectangle, Task, Vector};
use openaec_ui::{design::widgets as w, Language};
use std::sync::Arc;

/// What a typed place moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moves {
    /// The whole model, its zero point along.
    Model,
    /// The zero point alone, within the model.
    Zero,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// What is done to the fields the project keeps of the picked object of a linked file.
    Metadata(super::linked_metadata::Action),
    /// A coordinate typed for the picked model: what it moves, the axis (0 x, 1 y, 2 z), the text.
    Typed(Moves, usize, String),
    /// Use what is typed (Enter).
    Done(Moves),
    /// The turn typed for the picked model (degrees).
    Turn(String),
    /// Use the turn typed (Enter).
    Turned,
    /// The discipline (0), the party (1) or the file name pattern (2) typed for the picked model.
    Label(usize, String),
    /// Use the discipline or party typed (Enter).
    Labelled(usize),
    /// Place the picked model by a coordinate base.
    Base(Base),
    /// Place every model by a coordinate base, also those added later.
    ProjectBase(Base),
    Remove(usize),
    /// The places of all models side by side in the right pane, open or closed; and that as text on
    /// the clipboard (see [`super::placement_report`]).
    Report(bool),
    CopyReport,
    /// The map of a model (by its id) came, as RGBA rows, or why not.
    Map(u64, Result<Arc<Vec<u8>>, String>),
}

/// The map of where a model lies.
#[derive(Debug, Clone, Default)]
pub enum Map {
    /// Not asked for.
    #[default]
    None,
    Loading,
    Ready(iced::widget::image::Handle),
    Failed(String),
}

/// Where a model was moved to and where its zero point lies in it (metres), with what is typed
/// for each until it is used.
#[derive(Debug, Clone, Default)]
pub struct Placed {
    pub moved: DVec3,
    /// How far the model is turned about its zero point (degrees, anticlockwise seen from above).
    pub turned: f64,
    pub zero: DVec3,
    typed: [[Option<String>; 3]; 2],
    typed_turn: Option<String>,
    /// The discipline and the party as typed, until Enter.
    /// and the file name pattern (the third) of the newer revisions of the file.
    typed_label: [Option<String>; 3],
    /// A pattern of file names (`*` and `?`) that a newer revision of the file matches: when the
    /// project opens and the file is gone, the newest file of its folder that fits stands in
    /// its place, moved and turned as this one.
    pub pattern: String,
    /// The coordinate base the model was last placed by (see [`Base`]); empty when none was chosen.
    pub base: String,
    pub map: Map,
    /// By what a step of the history knows the model, also after a new revision of its file; 0
    /// until it was placed.
    key: u64,
    /// It was just added and is still to be placed by the base of the project.
    pub(crate) by_project: bool,
}

/// Where a model stands and who made it, as a step of the history keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    key: u64,
    moved: DVec3,
    turned: f64,
    zero: DVec3,
    base: String,
    pattern: String,
    discipline: String,
    party: String,
}

/// Where the open models stand and the base new ones are placed by.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Places {
    base: String,
    models: Vec<Place>,
}

/// A base of the list that places every model, with its wording.
#[derive(Debug, Clone, PartialEq)]
struct BaseChoice(Base, String);

impl std::fmt::Display for BaseChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// Which point of a model's file lies at the common zero of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    /// The model as it was loaded: a model of meshes lies by its internal origin; one that takes
    /// part with an analysis model lies by where its file puts its origin in the world.
    Loaded,
    /// The internal origin of each file lies on one spot.
    Internal,
    /// The world origin of each file (where it puts its internal origin in the world): the models
    /// lie against each other as their files' world coordinates say.
    World,
    /// The site placement of each file lies on one spot.
    Site,
    /// The map conversion of each file: the models lie, and are turned, against each other as
    /// they are on the map.
    Map,
}

impl Base {
    pub const ALL: [Base; 5] = [Base::Loaded, Base::Internal, Base::World, Base::Site, Base::Map];

    /// The name the project file and the remote use.
    pub fn key(self) -> &'static str {
        match self {
            Base::Loaded => "loaded",
            Base::Internal => "internal",
            Base::World => "world",
            Base::Site => "site",
            Base::Map => "map",
        }
    }

    pub fn parse(key: &str) -> Option<Base> {
        Self::ALL.into_iter().find(|b| b.key().eq_ignore_ascii_case(key.trim()))
    }

    /// The name as it is kept: nothing for a model as it was loaded.
    fn kept(self) -> String {
        if self == Base::Loaded { String::new() } else { self.key().to_string() }
    }
}

/// The numbers of a model's project information row, when it has the row.
fn info_numbers(info: &[(String, String)], key: &str) -> Option<Vec<f64>> {
    let value = &info.iter().find(|(k, _)| k == key)?.1;
    value.split(',').map(|part| part.trim().parse::<f64>().ok()).collect()
}

/// Where the file puts its site, in metres in its own coordinates.
pub fn site_point(info: &[(String, String)]) -> Option<DVec3> {
    // the keys the IFC reader writes
    let p = info_numbers(info, "IFC site placement (metres)")?;
    (p.len() == 3).then(|| DVec3::new(p[0], p[1], p[2]))
}

/// Where the file's map conversion puts its origin: eastings, northings and height (metres).
pub fn map_point(info: &[(String, String)]) -> Option<DVec3> {
    let en = info_numbers(info, "Georeference eastings, northings (m)")?;
    let height = info_numbers(info, "Georeference height (m)").and_then(|h| h.first().copied()).unwrap_or(0.0);
    (en.len() == 2).then(|| DVec3::new(en[0], en[1], height))
}

/// How far the file's x axis is turned from east on the map (degrees, anticlockwise).
pub fn map_rotation(info: &[(String, String)]) -> Option<f64> {
    info_numbers(info, "Georeference rotation (degrees)")?.first().copied()
}

/// Where a model's internal origin lies on the map by its file's map conversion, and how far the
/// model is turned there. The conversion is of the file's own coordinates, of which the internal
/// origin is `anchor`.
pub(crate) fn on_map(info: &[(String, String)], anchor: DVec3) -> Option<(DVec3, f64)> {
    let (at, rotation) = (map_point(info)?, map_rotation(info).unwrap_or(0.0));
    Some((at + glam::DQuat::from_rotation_z(rotation.to_radians()) * anchor, rotation))
}

/// The true north of the file in degrees anticlockwise from its y axis.
pub fn true_north(info: &[(String, String)]) -> Option<f64> {
    info_numbers(info, "IFC true north (degrees)")?.first().copied()
}

/// The move that puts a model by `base`. `shift` is where the model's internal origin lies in
/// the scene without a move, `own` the project information of its file and `reference` where the
/// first model with a map conversion lies on the map (see [`on_map`]): the others are taken
/// against it. `anchors` are the world origins of the model and of the first model that has one.
/// The translation only: how far a model is turned by its map conversion is [`base_turn`].
pub(crate) fn base_move(base: Base, shift: DVec3, turned: f64, own: &[(String, String)], reference: Option<(DVec3, f64)>, anchors: Option<(DVec3, DVec3)>) -> Result<DVec3, String> {
    match base {
        Base::Loaded => Ok(DVec3::ZERO),
        Base::Internal => Ok(-shift),
        Base::World => anchors.map(|(own, first)| own - first - shift).ok_or_else(|| "The file holds no world origin".to_string()),
        Base::Site => {
            let site = site_point(own).ok_or("The file holds no site placement")?;
            // The IFC reader already subtracted its world anchor from all vertices.
            // Turn the remaining local site offset about that same pivot before aligning.
            let local = site - anchors.map_or(DVec3::ZERO, |(anchor, _)| anchor);
            Ok(-shift - glam::DQuat::from_rotation_z(turned.to_radians()) * local)
        }
        Base::Map => {
            let own = on_map(own, anchors.map_or(DVec3::ZERO, |(anchor, _)| anchor)).ok_or("The file holds no map conversion")?;
            let (first, rotation) = reference.unwrap_or(own);
            // the scene stands as the first model does, whichever way that is turned on the map
            Ok(glam::DQuat::from_rotation_z(-rotation.to_radians()) * (own.0 - first) - shift)
        }
    }
}

/// The turn a model gets with `base` (degrees, from 0 to 360): by its map conversion as it stands
/// against the first model on the map. Another base leaves the turn a model has, unless that came
/// from the map (`was`).
pub(crate) fn base_turn(base: Base, was: Option<Base>, turned: f64, own: &[(String, String)], reference: Option<(DVec3, f64)>) -> f64 {
    match (base, was) {
        (Base::Map, _) => {
            let own = map_rotation(own).unwrap_or(0.0);
            (own - reference.map_or(own, |(_, first)| first)).rem_euclid(360.0)
        }
        (_, Some(Base::Map)) => 0.0,
        _ => turned,
    }
}

/// How far a model is moved and turned, as the explorer shows it under its name; none while it
/// lies where its file puts it.
pub fn offset_text(placed: &Placed, l: Language) -> Option<String> {
    if placed.moved == DVec3::ZERO && placed.turned == 0.0 {
        return None;
    }
    let at = placed.moved;
    let mut said = format!("{}: {} / {} / {}", l.text("verschuiving", "offset"), shown(at.x), shown(at.y), shown(at.z));
    if placed.turned != 0.0 {
        said.push_str(&format!(", {} {}°", l.text("gedraaid", "turned"), shown(placed.turned)));
    }
    Some(said)
}

/// The move and turn of a model that lay two of its points (`from`, in the scene) on two
/// others (`to`): turned so the line between its points runs as the line between the others,
/// and moved so their middles meet. `by` and `turned` are its move and turn now, `pivot` where
/// its zero point lies in the scene (the turn is about it). None when a pair's points lie on
/// top of each other in plan.
pub(crate) fn aligned_by_pairs(by: DVec3, turned: f64, pivot: DVec3, from: [DVec3; 2], to: [DVec3; 2]) -> Option<(DVec3, f64)> {
    let (along_from, along_to) = (from[1] - from[0], to[1] - to[0]);
    if along_from.truncate().length() < 1e-3 || along_to.truncate().length() < 1e-3 {
        return None;
    }
    let turn = along_to.y.atan2(along_to.x) - along_from.y.atan2(along_from.x);
    let (sin, cos) = turn.sin_cos();
    let rotate = |v: DVec3| DVec3::new(v.x * cos - v.y * sin, v.x * sin + v.y * cos, v.z);
    let (a, b) = ((from[0] + from[1]) / 2.0, (to[0] + to[1]) / 2.0);
    // the scene is R(t)(p - c) + c + s + by, with c + s the pivot less the move: turned on, the
    // middle of the model's points lands on the middle of the others
    let moved = rotate(pivot - a) + b - pivot + by;
    let mut degrees = (turned + turn.to_degrees()) % 360.0;
    if degrees > 180.0 {
        degrees -= 360.0;
    } else if degrees <= -180.0 {
        degrees += 360.0;
    }
    Some((moved, degrees))
}

impl App {
    /// Whether a model was fetched here: a map layer, which has no zero point of its own.
    pub fn is_map_layer(&self, model: &Model) -> bool {
        self.gis.fetched.contains(&model.id)
    }

    /// Where the open models stand now, those that a step can speak of.
    pub(crate) fn places(&self) -> Places {
        Places {
            base: self.models_base.clone(),
            models: self
                .models
                .iter()
                .filter(|e| e.placed.key != 0)
                .map(|e| Place { key: e.placed.key, moved: e.placed.moved, turned: e.placed.turned, zero: e.placed.zero, base: e.placed.base.clone(), pattern: e.placed.pattern.clone(), discipline: e.discipline.clone(), party: e.party.clone() })
                .collect(),
        }
    }

    /// Before the person places a model or says who made it: the step that follows goes back to
    /// how the models stand now. (A model that is added or laid on its grids is no step, so the
    /// history does not look at the places by itself.)
    pub(crate) fn note_placing(&mut self) {
        // the Viewer takes no step of the project back
        if self.placing || !self.annotates {
            return;
        }
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        for entry in self.models.iter_mut().filter(|e| e.placed.key == 0) {
            entry.placed.key = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let now = Some(Arc::new(self.places()));
        let before = std::mem::replace(&mut self.modeller.base.places, now.clone());
        // (saved with the models as they stood then: they still do)
        if let Some(saved) = self.modeller.saved.as_mut().filter(|saved| saved.places == before) {
            saved.places = now;
        }
        self.placing = true;
    }

    /// Puts the models back where `then` has them; whether the scene has to be built for it.
    pub(crate) fn take_places(&mut self, then: &Places) -> bool {
        self.models_base = then.base.clone();
        let mut scene = false;
        for place in &then.models {
            let Some(entry) = self.models.iter_mut().find(|e| e.placed.key == place.key) else { continue };
            scene |= (entry.placed.moved, entry.placed.turned) != (place.moved, place.turned) || (&entry.discipline, &entry.party) != (&place.discipline, &place.party);
            (entry.placed.moved, entry.placed.turned, entry.placed.zero) = (place.moved, place.turned, place.zero);
            entry.placed.base = place.base.clone();
            entry.placed.pattern = place.pattern.clone();
            entry.discipline = place.discipline.clone();
            entry.party = place.party.clone();
            // what was typed and not used goes with it
            entry.placed.typed = Default::default();
            entry.placed.typed_turn = None;
            entry.placed.typed_label = Default::default();
        }
        scene
    }

    /// The move and the turn that place model `i` by `base`; `scene` is the one the models were
    /// put together in as they stand now.
    pub(crate) fn placed_by(&self, scene: &Model, i: usize, base: Base) -> Result<(DVec3, f64), String> {
        let entry = self.models.get(i).ok_or_else(|| format!("no model {i}"))?;
        // where the model's internal origin lies in the scene without its move
        let first_origin: usize = self.models[..i].iter().map(|e| e.model.origins.len().max(1)).sum();
        let shift = scene.origins.get(first_origin).map_or(DVec3::ZERO, |o| o.shift) - entry.placed.moved;
        let anchor = |e: &ModelEntry| e.model.origins.iter().find_map(|o| o.anchor);
        let reference = self.models.iter().filter(|e| !self.is_map_layer(&e.model)).find_map(|e| on_map(&e.model.project.info, anchor(e).unwrap_or(DVec3::ZERO)));
        let anchors = anchor(entry).zip(self.models.iter().find_map(anchor));
        let info = &entry.model.project.info;
        let turned = base_turn(base, Base::parse(&entry.placed.base), entry.placed.turned, info, reference);
        Ok((base_move(base, shift, turned, info, reference, anchors)?, turned))
    }

    /// Places each of the models `which` by `base`; gives those whose file has not what it needs,
    /// with the reason: they stay where they are. The elements modelled here lie in the project's
    /// own coordinates and a map layer on the project's map: neither has a base.
    fn place_by(&mut self, scene: &Model, which: impl Fn(&ModelEntry) -> bool, base: Base) -> Vec<String> {
        let own = |app: &App, e: &ModelEntry| app.modeller.shown == Some(e.model.id) || app.is_map_layer(&e.model);
        let found: Vec<_> = (0..self.models.len()).filter(|&i| which(&self.models[i]) && !own(self, &self.models[i])).map(|i| (i, self.placed_by(scene, i, base))).collect();
        let mut without = Vec::new();
        for (i, placed) in found {
            let entry = &mut self.models[i];
            match placed {
                Ok((moved, turned)) => {
                    (entry.placed.moved, entry.placed.turned) = (moved, turned);
                    entry.placed.base = base.kept();
                }
                Err(why) => without.push(format!("{}: {why}", entry.model.file_name())),
            }
        }
        without
    }

    /// Places every open model by `base`, and from here on those that are added to them; says
    /// what it did.
    pub fn set_models_base(&mut self, base: Base) -> Result<String, String> {
        let scene = self.model.clone().ok_or("No model is open")?;
        self.note_placing();
        self.models_base = base.kept();
        let without = self.place_by(&scene, |_| true, base);
        self.replace_models();
        let mut said = format!("The models are placed by {}", base.key());
        for why in without {
            said.push_str(" · ");
            said.push_str(&why);
        }
        Ok(said)
    }

    /// The models just added that the base of the project places, in the `scene` they were put
    /// together in; whether one stands elsewhere now.
    pub(crate) fn place_new(&mut self, scene: &Model) -> bool {
        if !self.models.iter().any(|e| e.placed.by_project) {
            return false;
        }
        let stood: Vec<_> = self.models.iter().map(|e| (e.placed.moved, e.placed.turned)).collect();
        if let Some(base) = Base::parse(&self.models_base) {
            let without = self.place_by(scene, |e| e.placed.by_project, base);
            self.aligned.extend(without);
        }
        self.models.iter_mut().for_each(|e| e.placed.by_project = false);
        self.models.iter().map(|e| (e.placed.moved, e.placed.turned)).ne(stood)
    }

    /// Places model `i` by a coordinate base: its move becomes the one that puts that point of its
    /// file at the common zero (see [`base_move`]); says what it did.
    pub fn set_base(&mut self, i: usize, base: Base) -> Result<String, String> {
        let scene = self.model.clone().ok_or("No model is open")?;
        let (moved, turned) = self.placed_by(&scene, i, base)?;
        self.note_placing();
        let entry = &mut self.models[i];
        entry.placed.moved = moved;
        entry.placed.turned = turned;
        entry.placed.base = base.kept();
        let name = entry.model.file_name();
        self.replace_models();
        let turn = if turned == 0.0 { String::new() } else { format!(", turned {turned:.3}°") };
        Ok(format!("{name} placed by {}: moved {:.3}, {:.3}, {:.3} m{turn}", base.key(), moved.x, moved.y, moved.z))
    }

    /// The remote's `model_opacity`: how see-through a model is drawn, from 1 (solid) down to
    /// 0.05, so that what lies in or under it shows through: a subsurface under a building. A
    /// model by its place in the list or its file name; without an opacity, what each model has.
    /// With `layer` (a part of a layer's name) only the layers named so: the ground of a
    /// subsurface model, while its CPTs and piles stay solid.
    pub fn model_opacity_command(&mut self, a: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        if self.models.is_empty() {
            if let Some(shown) = self.model.clone() {
                self.models.push(ModelEntry::new(shown, 0));
            }
        }
        let of = |model: &Model| model.layers.iter().filter_map(|l| l.colors.as_ref()?.first().map(|c| c[3])).min().map_or(1.0, |a| (a as f64 / 255.0 * 100.0).round() / 100.0);
        let Some(opacity) = a.get("opacity").and_then(|v| v.as_f64()) else {
            return Ok(json!({ "models": self.models.iter().enumerate().map(|(k, e)| json!({ "index": k, "file": e.model.file_name(), "opacity": of(&e.model) })).collect::<Vec<_>>() }));
        };
        let i = match a.get("model") {
            Some(serde_json::Value::Number(n)) => n.as_u64().map(|n| n as usize).filter(|&n| n < self.models.len()).ok_or_else(|| format!("no model {n}; there are {}", self.models.len()))?,
            Some(serde_json::Value::String(name)) => self.models.iter().position(|e| e.model.file_name().eq_ignore_ascii_case(name)).ok_or_else(|| format!("no model named {name}"))?,
            _ if self.models.len() == 1 => 0,
            _ => return Err("give the model: its index or file name".into()),
        };
        let alpha = (opacity.clamp(0.05, 1.0) * 255.0).round() as u8;
        let only = a.get("layer").and_then(|v| v.as_str()).map(str::to_lowercase);
        let model = Arc::make_mut(&mut self.models[i].model);
        for layer in model.layers.iter_mut().filter(|l| only.as_ref().is_none_or(|part| l.name.to_lowercase().contains(part))) {
            let base = [layer.color[0], layer.color[1], layer.color[2]].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            let count = layer.positions.len() / 3;
            let colors = layer.colors.get_or_insert_with(|| vec![[base[0], base[1], base[2], 255]; count]);
            for c in colors.iter_mut() {
                c[3] = alpha;
            }
        }
        self.replace_models();
        Ok(json!({ "index": i, "file": self.models[i].model.file_name(), "opacity": (alpha as f64 / 255.0 * 100.0).round() / 100.0 }))
    }

    /// The remote's `color_elements`: elements drawn in colours of their own, as when a value
    /// over them is shown in a gradient. `colors` is a list of `{ ids, color: [r, g, b] }` (0 to
    /// 255); it replaces what was painted before. `ghost` (`{ keep: [ids], opacity }`) draws
    /// everything but the elements kept faint (opacity 0.12 without one), so that they stand out
    /// while the rest stays in sight. `reset` alone gives every element its own colours back.
    pub fn color_elements_command(&mut self, a: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        if self.models.is_empty() {
            if let Some(shown) = self.model.clone() {
                self.models.push(ModelEntry::new(shown, 0));
            }
        }
        let mut wanted: std::collections::HashMap<u64, [u8; 3]> = Default::default();
        for group in a.get("colors").and_then(|v| v.as_array()).into_iter().flatten() {
            let rgb = group.get("color").and_then(|c| c.as_array()).filter(|c| c.len() >= 3).ok_or("color: [r, g, b], each from 0 to 255")?;
            let rgb = [0, 1, 2].map(|k| rgb[k].as_f64().unwrap_or(0.0).clamp(0.0, 255.0).round() as u8);
            for id in group.get("ids").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_u64()) {
                wanted.insert(id, rgb);
            }
        }
        let ghost = a.get("ghost").filter(|g| g.is_object());
        let keep: std::collections::HashSet<u64> = ghost.and_then(|g| g.get("keep")).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_u64()).collect();
        if ghost.is_some() && keep.is_empty() {
            return Err("ghost: keep (the ids of the elements that stay solid) is required when nothing is selected".into());
        }
        if wanted.is_empty() && ghost.is_none() && !a.get("reset").and_then(|v| v.as_bool()).unwrap_or(false) {
            return Err("colors (a list of { ids, color }), ghost ({ keep, opacity }) or reset: true".into());
        }
        // where the elements lie in the scene: its layers are those of the models, in their order
        let scene = self.model.clone().ok_or("no model is open")?;
        let mut spans: Vec<(usize, u32, u32, [u8; 3])> = Vec::new();
        for (k, layer) in scene.layers.iter().enumerate() {
            spans.extend(layer.elements.iter().filter_map(|(id, first, count)| wanted.get(id).map(|rgb| (k, *first, *count, *rgb))));
        }
        // their own colours back, before the new ones
        for (model, layer, colours) in std::mem::take(&mut self.painted) {
            if let Some(l) = self.models.get_mut(model).and_then(|e| Arc::make_mut(&mut e.model).layers.get_mut(layer)) {
                l.colors = colours;
            }
        }
        // everything faint but the elements kept: the layers of every model, in the scene's order
        if let Some(ghost) = ghost {
            let alpha = (ghost.get("opacity").and_then(|v| v.as_f64()).unwrap_or(0.12).clamp(0.03, 1.0) * 255.0).round() as u8;
            for m in 0..self.models.len() {
                let start = self.models[m].layers.start;
                let model = Arc::make_mut(&mut self.models[m].model);
                for (local, layer) in model.layers.iter_mut().enumerate() {
                    self.painted.push((m, local, layer.colors.clone()));
                    let base = [layer.color[0], layer.color[1], layer.color[2]].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
                    let vertices = layer.positions.len() / 3;
                    let colors = layer.colors.get_or_insert_with(|| vec![[base[0], base[1], base[2], 255]; vertices]);
                    let solid: Vec<u8> = colors.iter().map(|c| c[3]).collect();
                    for c in colors.iter_mut() {
                        c[3] = c[3].min(alpha);
                    }
                    // the elements kept, as they were
                    let Some(shown) = scene.layers.get(start + local) else { continue };
                    for (_, first, count) in shown.elements.iter().filter(|(id, _, _)| keep.contains(id)) {
                        for &v in layer.indices.get(*first as usize..(*first + *count) as usize).unwrap_or(&[]) {
                            if let (Some(c), Some(a)) = (colors.get_mut(v as usize), solid.get(v as usize)) {
                                c[3] = *a;
                            }
                        }
                    }
                }
            }
        }
        let mut painted = 0usize;
        for (k, first, count, rgb) in spans {
            let Some(m) = self.models.iter().position(|e| e.layers.contains(&k)) else { continue };
            let local = k - self.models[m].layers.start;
            let Some(layer) = Arc::make_mut(&mut self.models[m].model).layers.get_mut(local) else { continue };
            if !self.painted.iter().any(|(pm, pl, _)| *pm == m && *pl == local) {
                self.painted.push((m, local, layer.colors.clone()));
            }
            let base = [layer.color[0], layer.color[1], layer.color[2]].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            let vertices = layer.positions.len() / 3;
            let colors = layer.colors.get_or_insert_with(|| vec![[base[0], base[1], base[2], 255]; vertices]);
            let Some(indices) = layer.indices.get(first as usize..(first + count) as usize) else { continue };
            for &v in indices {
                if let Some(c) = colors.get_mut(v as usize) {
                    *c = [rgb[0], rgb[1], rgb[2], c[3]];
                }
            }
            painted += 1;
        }
        self.replace_models();
        Ok(json!({ "painted": painted, "asked": wanted.len(), "kept": keep.len() }))
    }

    /// The remote's `place_model`: where each open model is placed (`list`), a model's move,
    /// turn and zero point set (`set`), a model aligned by two pairs of points (`align`), or a
    /// new revision of its file put in its place (`replace`). A model by its place in the list
    /// or its file name.
    pub fn place_model_command(&mut self, a: &serde_json::Value) -> Result<serde_json::Value, String> {
        use serde_json::json;
        let list = |app: &App| -> serde_json::Value {
            json!(app.models.iter().enumerate().map(|(k, e)| json!({
                "index": k, "file": e.model.file_name(), "visible": e.visible,
                "discipline": e.discipline, "party": e.party,
                "moved": e.placed.moved.to_array(), "turned": e.placed.turned, "zero": e.placed.zero.to_array(),
                "pattern": e.placed.pattern, "base": e.placed.base,
                // what the file holds, to choose a coordinate base by
                "file_holds": { "site_placement": site_point(&e.model.project.info).map(|p| p.to_array()), "map_conversion": map_point(&e.model.project.info).map(|p| p.to_array()), "map_rotation": map_rotation(&e.model.project.info), "true_north": true_north(&e.model.project.info) },
            })).collect::<Vec<_>>())
        };
        let action = a.get("action").and_then(|v| v.as_str()).unwrap_or("list");
        if action == "list" {
            return Ok(json!({ "models": list(self), "base": Base::parse(&self.models_base).unwrap_or(Base::Loaded).key() }));
        }
        // why a model lies off: the places side by side, and what is not as in the others
        if action == "report" {
            use super::placement_report::{as_text, findings};
            let (numbers, all): (Vec<usize>, Vec<_>) = self.placements().into_iter().unzip();
            let models: Vec<_> = numbers.iter().zip(&all).enumerate().map(|(k, (i, m))| json!({
                "index": i, "file": m.file, "unit_metres": m.unit, "world_origin": m.world.map(|p| p.to_array()), "from": m.low.to_array(), "to": m.high.to_array(),
                "findings": findings(&all, k, Language::English),
                "distance_by_base": m.by_base.iter().map(|(b, far)| (b.key().to_string(), json!(far))).collect::<serde_json::Map<_, _>>(),
            })).collect();
            return Ok(json!({ "models": models, "text": as_text(&all, Language::English) }));
        }
        let point = |v: Option<&serde_json::Value>| -> Option<DVec3> {
            let p: Vec<f64> = v?.as_array()?.iter().filter_map(|x| x.as_f64()).collect();
            (p.len() == 3).then(|| DVec3::new(p[0], p[1], p[2]))
        };
        // where the models that are added next stand: at their place when the scene is built
        if action == "next" {
            let placed = a.get("placed").and_then(|v| v.as_array()).ok_or("placed is a list: { moved: [x, y, z], turned } or null per model that follows")?;
            self.placing_added = placed.iter().map(|p| Some((point(p.get("moved"))?, p.get("turned").and_then(|v| v.as_f64()).unwrap_or(0.0)))).collect();
            // (hidden: true per model that starts switched off)
            self.hiding_added = a.get("hidden").and_then(|v| v.as_array()).into_iter().flatten().map(|h| h.as_bool().unwrap_or(false)).collect();
            return Ok(json!({ "next": self.placing_added.len() }));
        }
        // The embedded platform restores the project transform in memory.
        // Its linked source documents stay read-only.
        let project_transform = self.independent_links && action == "set" && a.get("zero").is_none() && a.get("pattern").is_none();
        if !self.annotates && !project_transform {
            return Err("Model placement is read-only in the Viewer".into());
        }
        if self.models.is_empty() {
            // one model shown alone is not yet among the models: it becomes the first
            if let Some(shown) = self.model.clone() {
                self.models.push(ModelEntry::new(shown, 0));
            }
        }
        let base = |a: &serde_json::Value| -> Result<Base, String> {
            let key = a.get("base").and_then(|v| v.as_str()).ok_or("give the base: loaded, internal, world, site or map")?;
            Base::parse(key).ok_or_else(|| format!("unknown base {key} (loaded, internal, world, site, map)"))
        };
        // every model, and those that are added later
        if action == "base" && a.get("all").and_then(|v| v.as_bool()) == Some(true) {
            let said = self.set_models_base(base(a)?)?;
            return Ok(json!({ "said": said, "models": list(self) }));
        }
        let i = match a.get("model") {
            Some(serde_json::Value::Number(n)) => n.as_u64().map(|n| n as usize).filter(|&n| n < self.models.len()).ok_or_else(|| format!("no model {n}; there are {}", self.models.len()))?,
            Some(serde_json::Value::String(name)) => self.models.iter().position(|e| e.model.file_name().eq_ignore_ascii_case(name) || e.model.path.to_string_lossy().eq_ignore_ascii_case(name)).ok_or_else(|| format!("no model named {name}"))?,
            _ if self.models.len() == 1 => 0,
            _ => return Err("give the model: its index or file name (place_model list shows them)".into()),
        };
        let said = match action {
            "remove" => self.remove_session_model(i)?,
            "set" => {
                self.note_placing();
                let entry = &mut self.models[i];
                let before = (entry.placed.moved, entry.placed.turned, entry.placed.zero);
                if let Some(moved) = point(a.get("moved")) {
                    entry.placed.moved = moved;
                }
                if let Some(turned) = a.get("turned").and_then(|v| v.as_f64()) {
                    entry.placed.turned = turned;
                }
                if let Some(zero) = point(a.get("zero")) {
                    entry.placed.zero = zero;
                }
                if let Some(pattern) = a.get("pattern").and_then(|v| v.as_str()) {
                    entry.placed.pattern = pattern.trim().to_string();
                }
                // (placed by hand it lies by no base any more; only the map gives a turn)
                if a.get("moved").is_some() || (before.1 != entry.placed.turned && entry.placed.base == Base::Map.key()) {
                    entry.placed.base.clear();
                }
                let name = entry.model.file_name();
                // (a model that stands there already is not built into the scene again)
                if before != (entry.placed.moved, entry.placed.turned, entry.placed.zero) {
                    self.replace_models();
                }
                format!("{name} placed")
            }
            "base" => self.set_base(i, base(a)?)?,
            "align" => {
                let pairs = a.get("pairs").and_then(|v| v.as_array()).filter(|p| p.len() == 2).ok_or("give two pairs: [{from: [x,y,z], to: [x,y,z]}, {from, to}]")?;
                let pair = |p: &serde_json::Value| -> Result<(Vec3, Vec3), String> {
                    let (from, to) = (point(p.get("from")), point(p.get("to")));
                    Ok((from.ok_or("a pair needs from: [x, y, z]")?.as_vec3(), to.ok_or("a pair needs to: [x, y, z]")?.as_vec3()))
                };
                let (first, second) = (pair(&pairs[0])?, pair(&pairs[1])?);
                self.align_model(i, first, second)?
            }
            #[cfg(not(target_arch = "wasm32"))]
            "replace" => {
                let path = a.get("path").and_then(|v| v.as_str()).ok_or("give the path of the new revision")?;
                let model = crate::loaders::load(std::path::Path::new(path))?;
                self.replace_model(i, Arc::new(model));
                match &self.status {
                    crate::app::Status::Loaded(said) => said.clone(),
                    other => format!("{other:?}"),
                }
            }
            other => return Err(format!("place_model: unknown action {other} (list, next, set, base, align, replace, remove)")),
        };
        Ok(json!({ "said": said, "models": list(self) }))
    }
}

/// A number as typed: a comma counts as a decimal point.
fn number(typed: &str) -> Option<f64> {
    crate::document::typed_number(typed).filter(|v| v.abs() < 1.0e7)
}

/// A coordinate as shown: millimetres kept, no trailing zeros.
pub(crate) fn shown(v: f64) -> String {
    crate::document::short_number(v, 3)
}

impl App {
    pub fn update_origin(&mut self, message: Message) -> Task<AppMessage> {
        if let Message::Metadata(action) = message {
            self.edit_metadata(action);
            return Task::none();
        }
        if let Message::Map(id, result) = message {
            if let Some(entry) = self.models.iter_mut().find(|entry| entry.model.id == id) {
                entry.placed.map = match result {
                    Ok(pixels) => Map::Ready(iced::widget::image::Handle::from_rgba(crate::app::common::origin_map::SIZE.0, crate::app::common::origin_map::SIZE.1, pixels.as_ref().clone())),
                    Err(why) => Map::Failed(why),
                };
            }
            return Task::none();
        }
        if let Message::Report(open) = message {
            self.placement_report = open;
            return Task::none();
        }
        if let Message::CopyReport = message {
            let all: Vec<_> = self.placements().into_iter().map(|(_, lies)| lies).collect();
            return iced::clipboard::write(super::placement_report::as_text(&all, self.collab.language));
        }
        if let Message::Remove(i) = message {
            if let Err(why) = self.remove_session_model(i) {
                self.status = crate::app::Status::Error(why);
            }
            return Task::none();
        }
        if let Message::Base(base) = message {
            if let Some(i) = self.picked_model {
                self.status = match self.set_base(i, base) {
                    Ok(said) => crate::app::Status::Loaded(said),
                    Err(e) => crate::app::Status::Error(e),
                };
            }
            return Task::none();
        }
        if let Message::ProjectBase(base) = message {
            self.status = match self.set_models_base(base) {
                Ok(said) => crate::app::Status::Loaded(said),
                Err(e) => crate::app::Status::Error(e),
            };
            return Task::none();
        }
        self.typed_origin(message);
        Task::none()
    }

    /// Where the file of a model says it lies: latitude and longitude (degrees), of its map
    /// conversion when it has one, else of its site.
    pub fn located(entry: &ModelEntry) -> Option<(f64, f64)> {
        let info = &entry.model.project.info;
        let value = ["Georeference latitude, longitude", "Site latitude, longitude"].iter().find_map(|key| info.iter().find(|(k, _)| k == key))?;
        let (lat, lon) = value.1.split_once(',')?;
        Some((lat.trim().parse().ok()?, lon.trim().parse().ok()?))
    }

    /// Asks for the map of the picked model, once, when its file says where it lies.
    pub fn load_map(&mut self) -> Task<AppMessage> {
        let Some(entry) = self.picked_model.and_then(|i| self.models.get_mut(i)) else { return Task::none() };
        let (Some((lat, lon)), Map::None) = (Self::located(entry), &entry.placed.map) else { return Task::none() };
        entry.placed.map = Map::Loading;
        map_task(entry.model.id, lat, lon)
    }

    fn typed_origin(&mut self, message: Message) {
        if matches!(message, Message::Labelled(_) | Message::Turned | Message::Done(_)) {
            self.note_placing();
        }
        let Some(entry) = self.picked_model.and_then(|i| self.models.get_mut(i)) else { return };
        match message {
            Message::Metadata(..) | Message::Map(..) | Message::Base(..) | Message::ProjectBase(..) | Message::Remove(..) | Message::Report(..) | Message::CopyReport => {}
            Message::Turn(typed) => entry.placed.typed_turn = Some(typed),
            Message::Label(which, typed) => entry.placed.typed_label[which.min(2)] = Some(typed),
            Message::Labelled(which) => {
                let which = which.min(2);
                let Some(typed) = entry.placed.typed_label[which].take() else { return };
                let slot = match which {
                    0 => &mut entry.discipline,
                    1 => &mut entry.party,
                    _ => &mut entry.placed.pattern,
                };
                let typed = typed.trim().to_string();
                if *slot != typed {
                    *slot = typed;
                    // the pattern only matters when the project opens: the scene stays
                    if which < 2 {
                        self.replace_models();
                    }
                }
            }
            Message::Turned => {
                let Some(next) = entry.placed.typed_turn.take().as_deref().and_then(number).map(|degrees| degrees.rem_euclid(360.0)) else { return };
                if next != entry.placed.turned {
                    entry.placed.turned = next;
                    if entry.placed.base == Base::Map.key() {
                        entry.placed.base.clear();
                    }
                    self.replace_models();
                }
            }
            Message::Typed(moves, axis, typed) => {
                if let Some(slot) = entry.placed.typed[moves as usize].get_mut(axis) {
                    *slot = Some(typed);
                }
            }
            Message::Done(moves) => {
                let typed = std::mem::take(&mut entry.placed.typed[moves as usize]);
                let current = if moves == Moves::Model { entry.placed.moved } else { entry.placed.zero };
                let next = DVec3::from_array(std::array::from_fn(|k| typed[k].as_deref().and_then(number).unwrap_or(current[k])));
                if next == current {
                    return;
                }
                if moves == Moves::Zero {
                    entry.placed.zero = next;
                    return;
                }
                entry.placed.moved = next;
                entry.placed.base.clear();
                self.replace_models();
            }
        }
    }

    /// Detach one external source, keeping the open project and its editable model.
    fn remove_session_model(&mut self, i: usize) -> Result<String, String> {
        let entry = self.models.get(i).ok_or("Unknown model")?;
        if self.models.len() < 2 || self.modeller.shown == Some(entry.model.id) {
            return Err("Only an additional source can be removed from the project".into());
        }
        let removed = self.models.remove(i);
        self.gis.fetched.retain(|&id| id != removed.model.id);
        self.reindex_model_layers();
        self.picked_model = None;
        self.moving_model = None;
        self.align_pairs = false;
        self.closed_models.clear();
        self.replace_models();
        self.fit();
        Ok(format!("Removed {}", removed.model.file_name()))
    }

    /// Combines the models again, each at the place it was moved to; one model that was not
    /// moved shows as it was loaded.
    pub fn replace_models(&mut self) {
        let picked = self.picked_model;
        let sources: Vec<Arc<Model>> = self.models.iter().map(|entry| entry.model.clone()).collect();
        let moves: Vec<DVec3> = self.models.iter().map(|entry| entry.placed.moved).collect();
        let turns: Vec<f64> = self.models.iter().map(|entry| entry.placed.turned).collect();
        let scene = match sources.as_slice() {
            [one] if moves[0] == DVec3::ZERO && turns[0] == 0.0 => one.clone(),
            _ => Arc::new(Model::combine_labelled(&sources, &moves, &turns, &self.model_labels())),
        };
        self.set_scene(scene);
        self.restore_model_visibility();
        self.picked_model = picked;
        self.side_tab = crate::app::SideTab::Properties;
    }

    /// Where the zero point of each shown model lies in the 3D view, with the model's name and
    /// whether it is the picked one.
    pub fn zero_points(&self) -> Vec<(Vec3, String, bool)> {
        let Some(scene) = &self.model else { return Vec::new() };
        let mut first = 0usize;
        let mut out = Vec::new();
        for (i, entry) in self.models.iter().enumerate() {
            // a model's own zero is drawn where the scene shifted it to
            let shift = scene.origins.get(first).map_or(DVec3::ZERO, |o| o.shift);
            first += entry.model.origins.len().max(1);
            // a map layer fetched in the GIS tab lies in the project's own frame: no zero of its own
            if entry.visible && !self.is_map_layer(&entry.model) {
                out.push(((shift + entry.placed.zero).as_vec3(), entry.model.file_name(), self.picked_model == Some(i)));
            }
        }
        out
    }

    /// The rows of the right pane for the picked model: where it is moved to and where its zero
    /// point lies in it, each typed in and used on Enter.
    pub fn origin_section(&self, p: Palette, l: Language, entry: &ModelEntry) -> Element<'static, AppMessage> {
        let look = p.look;
        // a point: its name over its three coordinates, so each has the room of its digits
        let line = |label: &str, moves: Moves, at: DVec3| {
            let mut fields = row![].spacing(4);
            for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                let value = entry.placed.typed[moves as usize][axis].clone().unwrap_or_else(|| shown(at[axis]));
                let typed = move |typed| AppMessage::Origin(Message::Typed(moves, axis, typed));
                fields = fields.push(w::text_field_named(look, &format!("{label} {name}"), name, &value, Some(typed), Some(AppMessage::Origin(Message::Done(moves))), w::Density::Compact, None));
            }
            column![w::secondary(look, label.to_string()), fields].spacing(2)
        };
        // who made it: the discipline and the party, told to every element of it
        let label = |name: &str, which: usize, value: &str| {
            let typed = entry.placed.typed_label[which].clone().unwrap_or_else(|| value.to_string());
            let said = format!("{} · {name}", l.text("Nulpunt", "Zero point"));
            let type_it = move |typed| AppMessage::Origin(Message::Label(which, typed));
            w::control_row(look, name, w::text_field_named(look, &said, name, &typed, Some(type_it), Some(AppMessage::Origin(Message::Labelled(which))), w::Density::Compact, None))
        };
        let turn = entry.placed.typed_turn.clone().unwrap_or_else(|| shown(entry.placed.turned));
        let mut rows = column![
            label(l.text("Discipline", "Discipline"), 0, &entry.discipline),
            label(l.text("Partij", "Party"), 1, &entry.party),
            label(l.text("Bestandsnaampatroon", "File name pattern"), 2, &entry.placed.pattern),
            line(l.text("Model verplaatst (m)", "Model moved (m)"), Moves::Model, entry.placed.moved),
            w::text_row(look, l.text("Model gedraaid (°)", "Model turned (°)"), "°", &turn, |typed| AppMessage::Origin(Message::Turn(typed)), Some(AppMessage::Origin(Message::Turned))),
            line(l.text("Nulpunt in model (m)", "Zero point in model (m)"), Moves::Zero, entry.placed.zero),
            w::note(look, l.text("X, Y, Z in meters, de draaiing in graden linksom om het nulpunt; Enter past toe.", "X, Y, Z in metres, the turn in degrees anticlockwise about the zero point; Enter applies.")),
        ]
        .spacing(4);
        // moving by two points picked in the view: a point of the model, then where it goes; or
        // aligning by two pairs of them, which turns it as well
        let moving = self.moving_model.is_some() && !self.align_pairs;
        let aligning = self.moving_model.is_some() && self.align_pairs;
        let press = |label: &str, message: AppMessage| w::button(look, label, w::ButtonKind::Secondary, w::Density::Compact, None, Some(message));
        let chip = |label: &str, on: bool, message: AppMessage| w::toggle_chip(look, label, on, Some(message));
        rows = rows.push(
            row![
                chip(if moving { l.text("Verplaatsen…", "Moving…") } else { l.text("Verplaats met twee punten", "Move by two points") }, moving, AppMessage::MoveModelByPoints),
                chip(if aligning { l.text("Uitlijnen…", "Aligning…") } else { l.text("Uitlijnen met twee paren", "Align by two pairs") }, aligning, AppMessage::AlignModelByPairs),
            ]
            .spacing(4)
            .wrap(),
        );
        if moving {
            rows = rows.push(w::note(look, l.text("Klik een punt van het model en daarna waar het heen moet (bijv. de kruising van twee stramienen). Esc breekt af.", "Click a point of the model, then where it should go (such as where two grids cross). Esc stops.")));
        }
        if aligning {
            rows = rows.push(w::note(look, l.text(
                "Klik een punt van het model en waar het heen moet, en dan een tweede punt en waar dat heen moet (bijv. twee stramienkruisingen). Het model draait en schuift zo dat beide paren op elkaar vallen. Esc breekt af.",
                "Click a point of the model and where it should go, then a second point and where that should go (such as two grid crossings). The model turns and moves so both pairs meet. Esc stops.",
            )));
        }
        // which point of the file lies at the common zero, and what the file holds to choose by
        let chosen = Base::parse(&entry.placed.base).unwrap_or(Base::Loaded);
        let base_label = |b: Base| super::placement_report::base_word(b, l);
        rows = rows.push(w::secondary(look, l.text("Coördinatenbasis", "Coordinate base")));
        rows = rows.push(row(Base::ALL.map(|b| chip(base_label(b), b == chosen, AppMessage::Origin(Message::Base(b))))).spacing(4).wrap());
        // every model by one base, also those that are still to come
        let all: Vec<BaseChoice> = Base::ALL.map(|b| BaseChoice(b, base_label(b).to_string())).to_vec();
        let now = all.iter().find(|c| Some(c.0) == Base::parse(&self.models_base)).or(all.first()).cloned();
        let name = l.text("Alle modellen, ook nieuwe", "All models, new ones too");
        rows = rows.push(w::control_row(look, name, w::select_of(look, name, None, all, now, |c: BaseChoice| AppMessage::Origin(Message::ProjectBase(c.0)), w::Density::Compact)));
        let info = &entry.model.project.info;
        let mut holds = Vec::new();
        if let Some(s) = site_point(info) {
            holds.push(format!("{} {}, {}, {}", base_label(Base::Site), shown(s.x), shown(s.y), shown(s.z)));
        }
        if let Some(m) = map_point(info) {
            let turned = map_rotation(info).filter(|r| *r != 0.0).map(|r| format!(", {} {}°", l.text("gedraaid", "turned"), shown(r))).unwrap_or_default();
            holds.push(format!("{} {}, {}, {}{turned}", base_label(Base::Map), shown(m.x), shown(m.y), shown(m.z)));
        }
        if let Some(n) = true_north(info) {
            holds.push(format!("{} {}°", l.text("Ware noorden", "True north"), shown(n)));
        }
        if !holds.is_empty() {
            rows = rows.push(w::note(look, &format!("{} {}", l.text("Het bestand bevat:", "The file holds:"), holds.join(" · "))));
        }
        // why it lies off, when it does
        if let Some(report) = self.placement_section(look, l, self.picked_model) {
            rows = rows.push(report);
        }
        // a new revision of the file in its place, moved and turned as this one
        rows = rows.push(
            row![press(l.text("Nieuwe revisie…", "New revision…"), AppMessage::ReplaceModelDialog)]
                .spacing(4),
        )
        .push(w::note(look, l.text("Vervangt het bestand door een nieuwe versie; plaats en draaiing blijven.", "Replaces the file by a new version; its place and turn stay.")));
        if let Some(i) = self.picked_model.filter(|_| self.models.len() > 1 && self.modeller.shown != Some(entry.model.id)) {
            let remove = format!("{} · {}", l.text("Verwijderen", "Remove"), entry.model.file_name());
            rows = rows.push(press(&remove, AppMessage::Origin(Message::Remove(i))));
        }
        // the map of where its file says it lies
        let note = |words: String| w::note(look, &words);
        match &entry.placed.map {
            Map::None => {}
            Map::Loading => rows = rows.push(note(l.text("Kaart wordt opgehaald…", "Fetching the map…").to_string())),
            Map::Ready(picture) => {
                rows = rows
                    .push(iced::widget::image(picture.clone()).width(Length::Fill))
                    .push(note("© OpenStreetMap contributors".to_string()));
            }
            Map::Failed(why) => rows = rows.push(note(format!("{}: {why}", l.text("Geen kaart", "No map")))),
        }
        rows.into()
    }
}

/// Fetches the map of a place on a worker thread.
#[cfg(not(target_arch = "wasm32"))]
fn map_task(id: u64, lat: f64, lon: f64) -> Task<AppMessage> {
    Task::perform(
        async move {
            let (tx, rx) = iced::futures::channel::oneshot::channel();
            std::thread::spawn(move || {
                let _ = tx.send(crate::app::common::origin_map::fetch(lat, lon).map(Arc::new));
            });
            rx.await.unwrap_or_else(|_| Err("the map was not fetched".into()))
        },
        move |result| AppMessage::Origin(Message::Map(id, result)),
    )
}

/// The browser build shows no map.
#[cfg(target_arch = "wasm32")]
fn map_task(_: u64, _: f64, _: f64) -> Task<AppMessage> {
    Task::none()
}

/// The zero points over the 3D view: a ring with the three axes (x red, y green, z blue), each a
/// fixed length on screen, and the model's name. Drawn only: the viewport below handles the pointer.
pub struct ZeroPoints {
    pub marks: Vec<(Vec3, String, bool)>,
    /// World to clip space of the current camera.
    pub view_proj: Mat4,
    pub ink: Color,
    pub fill: Color,
    pub accent: Color,
}

/// The length of an axis on screen (logical pixels).
const AXIS: f32 = 44.0;

/// The height of a row of labels (logical pixels), and how near (logical pixels) two zero points
/// are to share a spot.
const LABEL_ROW: f32 = 13.0;
const SAME_SPOT: f32 = 2.0;

/// For each zero point on screen, how many rows down its label stands: points on one spot (the
/// project's origin and the zero of a model placed at it) put their labels under each other,
/// in the order given, instead of over each other.
fn label_rows(centres: &[Option<Point>]) -> Vec<usize> {
    centres
        .iter()
        .enumerate()
        .map(|(k, centre)| match centre {
            Some(c) => centres[..k].iter().flatten().filter(|o| (o.x - c.x).abs() < SAME_SPOT && (o.y - c.y).abs() < SAME_SPOT).count(),
            None => 0,
        })
        .collect()
}

impl<M> canvas::Program<M> for ZeroPoints {
    type State = ();

    fn draw(&self, _: &(), renderer: &iced::Renderer, _: &iced::Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let _timed = crate::frame_log::canvas("ZeroPoints");
        let mut frame = Frame::new(renderer, bounds.size());
        let project = |world: Vec3| {
            let clip = self.view_proj * world.extend(1.0);
            (clip.w > 1e-6).then(|| {
                let ndc = clip.truncate() / clip.w;
                Point::new((ndc.x + 1.0) * 0.5 * bounds.width, (1.0 - ndc.y) * 0.5 * bounds.height)
            })
        };
        let centres: Vec<Option<Point>> = self.marks.iter().map(|(at, ..)| project(*at)).collect();
        let stacked = label_rows(&centres);
        for (k, (at, name, picked)) in self.marks.iter().enumerate() {
            let Some(centre) = centres[k] else { continue };
            let axes = [(Vec3::X, Color::from_rgb(0.86, 0.20, 0.18), "X"), (Vec3::Y, Color::from_rgb(0.18, 0.62, 0.22), "Y"), (Vec3::Z, Color::from_rgb(0.16, 0.38, 0.86), "Z")];
            for (axis, color, letter) in axes {
                // the direction the axis runs on screen, drawn a fixed length
                let Some(tip) = project(*at + axis) else { continue };
                let along = Vector::new(tip.x - centre.x, tip.y - centre.y);
                let length = (along.x * along.x + along.y * along.y).sqrt();
                if length < 1e-3 {
                    continue;
                }
                let end = Point::new(centre.x + along.x / length * AXIS, centre.y + along.y / length * AXIS);
                frame.stroke(&Path::line(centre, end), Stroke::default().with_color(color).with_width(2.5));
                frame.fill_text(canvas::Text {
                    content: letter.into(),
                    position: Point::new(end.x + along.x / length * 8.0, end.y + along.y / length * 8.0),
                    size: iced::Pixels(11.0),
                    color,
                    align_x: alignment::Horizontal::Center.into(),
                    align_y: alignment::Vertical::Center,
                    font: crate::app::FONT_BOLD,
                    ..canvas::Text::default()
                });
            }
            let ring = Path::circle(centre, if *picked { 6.5 } else { 5.0 });
            frame.fill(&ring, self.fill);
            frame.stroke(&ring, Stroke::default().with_color(if *picked { self.accent } else { self.ink }).with_width(if *picked { 2.5 } else { 1.5 }));
            frame.fill(&Path::circle(centre, 1.5), self.ink);
            frame.fill_text(canvas::Text {
                content: name.clone(),
                position: Point::new(centre.x + 10.0, centre.y + 10.0 + LABEL_ROW * stacked[k] as f32),
                size: iced::Pixels(11.0),
                color: self.ink,
                font: crate::app::FONT,
                ..canvas::Text::default()
            });
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_labels_of_zero_points_on_one_spot_stand_under_each_other() {
        let at = |x: f32, y: f32| Some(Point::new(x, y));
        // a model's zero and the project's origin on one spot, another model's zero far off, and one behind the camera
        let rows = label_rows(&[at(100.0, 80.0), at(500.0, 300.0), at(101.0, 79.5), None, at(100.5, 80.5)]);
        assert_eq!(rows, [0, 0, 1, 0, 2]);
        // two spots just apart do not share
        assert_eq!(label_rows(&[at(10.0, 10.0), at(10.0, 14.0)]), [0, 0]);
        assert!(label_rows(&[]).is_empty());
    }

    #[test]
    fn two_pairs_of_points_turn_and_move_a_model_onto_them() {
        // the model's scene: R(t)(p - c) + c + s + by, here with its pivot (c + s + by) given
        let place = |p: DVec3, by: DVec3, turned: f64, pivot: DVec3| {
            let (sin, cos) = turned.to_radians().sin_cos();
            let c = pivot - by; // c + s
            let q = p - c;
            DVec3::new(q.x * cos - q.y * sin, q.x * sin + q.y * cos, q.z) + c + by
        };
        let (by, turned, c) = (DVec3::new(3.0, -1.0, 0.5), 20.0, DVec3::new(7.0, 2.0, 0.0));
        let pivot = c + by;
        // two points of the model, as the scene shows them now
        let (p0, p1) = (DVec3::new(1.0, 1.0, 0.0), DVec3::new(6.0, 4.0, 1.0));
        let (a0, a1) = (place(p0, by, turned, pivot), place(p1, by, turned, pivot));
        // where they should go: turned a further 35 degrees and shifted, a metre up
        let (sin, cos) = 35f64.to_radians().sin_cos();
        let go = |a: DVec3| DVec3::new(a.x * cos - a.y * sin + 40.0, a.x * sin + a.y * cos - 12.0, a.z + 1.0);
        let (b0, b1) = (go(a0), go(a1));
        let (moved, t) = aligned_by_pairs(by, turned, pivot, [a0, a1], [b0, b1]).unwrap();
        assert!((t - 55.0).abs() < 1e-9, "{t}");
        let pivot_after = c + moved;
        assert!(place(p0, moved, t, pivot_after).distance(b0) < 1e-9);
        assert!(place(p1, moved, t, pivot_after).distance(b1) < 1e-9);
        // points on top of each other in plan give no turn
        assert!(aligned_by_pairs(by, turned, pivot, [a0, a0 + DVec3::Z], [b0, b1]).is_none());
    }

    #[test]
    fn a_coordinate_base_moves_the_models_internal_origin_site_or_map_point_to_the_common_zero() {
        let info = |rows: &[(&str, &str)]| rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let own = info(&[
            ("IFC site placement (metres)", "15.867, 23.452, 0"),
            ("Georeference eastings, northings (m)", "155000.5, 463000.25"),
            ("Georeference height (m)", "1"),
        ]);
        // the model lies 3, 4 from the first model's origin in the scene when it is not moved
        let shift = DVec3::new(3.0, 4.0, 0.0);
        let anchors = Some((DVec3::new(110.0, 205.0, 0.0), DVec3::new(100.0, 200.0, 0.0)));
        // the first model's file puts its zero at 155000, 463000, so its internal origin 100, 200 on
        let reference = on_map(&info(&[("Georeference eastings, northings (m)", "155000, 463000")]), DVec3::new(100.0, 200.0, 0.0));
        assert_eq!(reference, Some((DVec3::new(155100.0, 463200.0, 0.0), 0.0)));
        assert_eq!(base_move(Base::Loaded, shift, 0.0, &own, reference, anchors), Ok(DVec3::ZERO));
        assert_eq!(base_move(Base::Internal, shift, 0.0, &own, reference, anchors), Ok(DVec3::new(-3.0, -4.0, 0.0)));
        // the files' world origins lie 10, 5 apart; 3, 4 of it is there already
        assert_eq!(base_move(Base::World, shift, 0.0, &own, reference, anchors), Ok(DVec3::new(7.0, 1.0, 0.0)));
        assert!(base_move(Base::World, shift, 0.0, &own, reference, None).unwrap_err().contains("world origin"));
        let site = base_move(Base::Site, shift, 0.0, &own, reference, anchors).unwrap();
        assert!(site.distance(DVec3::new(91.133, 177.548, 0.0)) < 1e-9, "{site:?}");
        let site_anchor = DVec3::new(15.867, 23.452, 0.0);
        let aligned = base_move(Base::Site, shift, 15.0, &own, reference, Some((site_anchor, DVec3::ZERO))).unwrap();
        assert_eq!(aligned, -shift);
        // on the map the internal origins lie 10.5, 5.25, 1 apart; 3, 4 of it is there already
        assert_eq!(base_move(Base::Map, shift, 0.0, &own, reference, anchors), Ok(DVec3::new(7.5, 1.25, 1.0)));
        // a file without what the base needs says so
        assert!(base_move(Base::Site, shift, 0.0, &[], reference, anchors).unwrap_err().contains("site placement"));
        assert!(base_move(Base::Map, shift, 0.0, &[], reference, anchors).unwrap_err().contains("map conversion"));
        assert_eq!((Base::parse("site"), Base::parse("Map"), Base::parse("x")), (Some(Base::Site), Some(Base::Map), None));
        assert_eq!(Base::parse("world"), Some(Base::World));
    }

    #[test]
    fn a_map_conversion_turns_a_model_as_it_stands_on_the_map() {
        let info = |at: &str, rotation: &str| vec![("Georeference eastings, northings (m)".to_string(), at.to_string()), ("Georeference rotation (degrees)".to_string(), rotation.to_string())];
        // the first model stands a quarter turn round on the map, the second a third
        let (first, second) = (info("1000, 2000", "90"), info("1000, 2010", "120"));
        let reference = on_map(&first, DVec3::ZERO);
        let moved = base_move(Base::Map, DVec3::ZERO, 30.0, &second, reference, None).unwrap();
        // ten metres north on the map is ten metres along the x axis of the first
        assert!(moved.distance(DVec3::new(10.0, 0.0, 0.0)) < 1e-9, "{moved:?}");
        assert!((base_turn(Base::Map, None, 5.0, &second, reference) - 30.0).abs() < 1e-9);
        assert!((base_turn(Base::Map, None, 0.0, &first, on_map(&second, DVec3::ZERO)) - 330.0).abs() < 1e-9);
        // a point of the second then lies where the map says it does
        let point = DVec3::new(3.0, 1.0, 0.0);
        let turn = |degrees: f64| glam::DQuat::from_rotation_z(f64::to_radians(degrees));
        let on_the_map = DVec3::new(1000.0, 2010.0, 0.0) + turn(120.0) * point;
        let in_the_scene = turn(30.0) * point + moved;
        assert!((DVec3::new(1000.0, 2000.0, 0.0) + turn(90.0) * in_the_scene).distance(on_the_map) < 1e-9);
        // another base gives up the turn of the map, and keeps one typed
        assert_eq!(base_turn(Base::Internal, Some(Base::Map), 30.0, &second, reference), 0.0);
        assert_eq!(base_turn(Base::Internal, Some(Base::Site), 12.0, &second, reference), 12.0);
        assert_eq!(base_turn(Base::Loaded, None, 12.0, &second, reference), 12.0);
    }

    #[test]
    fn the_explorer_shows_how_far_a_model_is_moved_and_turned() {
        let mut placed = Placed::default();
        assert_eq!(offset_text(&placed, Language::English), None);
        placed.moved = DVec3::new(21.735, 19.022, 0.0);
        assert_eq!(offset_text(&placed, Language::English).as_deref(), Some("offset: 21.735 / 19.022 / 0"));
        placed.turned = 12.5;
        assert_eq!(offset_text(&placed, Language::Dutch).as_deref(), Some("verschuiving: 21.735 / 19.022 / 0, gedraaid 12.5°"));
    }

    #[test]
    fn a_typed_number_reads_with_a_comma_or_a_point() {
        assert_eq!(number(" 1,5 "), Some(1.5));
        assert_eq!(number("-2.25"), Some(-2.25));
        assert_eq!(number("x"), None);
        assert_eq!(shown(1.5), "1.5");
        assert_eq!(shown(-0.0), "0");
        assert_eq!(shown(12.0), "12");
    }
}
