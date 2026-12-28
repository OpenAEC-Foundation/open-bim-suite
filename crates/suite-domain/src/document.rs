//! The project document in IfcX (IFC5) form, kept beside the loaded model: what the app
//! recognises in a model and what the user adds, in the shape of IfcX nodes, so that it can be
//! written as `.ifcx` (the native format to come): levels, the plans made on them, sections and
//! elevations, 3D views and sheets.
//!
//! Headless: no GUI or GPU, so the MCP server and a later BIM kernel crate can use it as it is.

mod annotation_types;
mod dimensions;
mod drawn;
mod curves;
mod dependent;
pub use curves::*;
mod ifcx;
mod labels;
mod levels;
mod notes;
pub mod own_schedule;
pub mod parameters;
mod pieces;
pub mod phases;
mod sheets;

mod soundings;

#[cfg(test)]
mod tests;
mod view_ops;
mod views;

pub use annotation_types::*;
pub use dimensions::*;
pub use drawn::*;
pub use ifcx::*;
pub use labels::*;
pub use levels::*;
pub use notes::*;
pub use pieces::*;
pub use sheets::*;
pub use views::*;

use crate::model::Model;
use bim_library::house::Field;
use std::collections::HashMap;
type TitleFields = HashMap<Field, String>;
use crate::units::UnitKeySet;
use serde_json::{json, Value};
use std::sync::Arc;

/// An aligned dimension in one 3D view, in world metres. An unnamed view
/// denotes the main 3D tab.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Dimension3d {
    pub view: Option<String>,
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub offset: [f32; 3],
    pub extensions: Vec<([f32; 3], [f32; 3])>,
}

/// The project document.
#[derive(Debug, Clone, Default)]
pub struct Document {
    /// Highest issued pile number, including piles since removed.
    pub pile_high_water: u64,
    pub dimensions_3d: Arc<Vec<Dimension3d>>,
    /// Low to high; equal elevations by name.
    levels: Vec<Level>,
    /// Floor plans, in the order they were made.
    plans: Vec<PlanView>,
    /// Sections and elevations, in the order they were made.
    sections: Vec<SectionView>,
    /// 3D views, in the order they were made.
    views_3d: Vec<View3d>,
    /// Sheets, in the order they were made.
    sheets: Vec<Sheet>,
    project_fields: TitleFields,
    pub project_address: String,
    /// The phases it is built in, the first first; none: it has not said any.
    phases: Vec<String>,
    /// The phase that work is done in which parts name instead of a phase: work, phase.
    phase_work: std::collections::BTreeMap<String, String>,
    /// How far what is made in a phase is worked out: phase, the most a drawing shows of it.
    phase_detail: std::collections::BTreeMap<String, bim_library::template::Detail>,
    /// The properties it asks of every element of a kind.
    parameters: Vec<parameters::Parameter>,
    /// How dimensions look; a dimension names one by its place here.
    dimension_styles: DimensionStyles,
    /// The kinds of label the document has made (see [`LabelType::defaults`] for those it has anyway).
    label_types: Vec<LabelType>,
    /// The types of the texts, lines, sections and grid lines of the drawings (see [`AnnotationTypes`]).
    annotation_types: AnnotationTypes,
    /// Levels and views made so far, for the paths of new ones.
    added: u64,
    /// Where the project's zero level (peil) lies above NAP, in metres; `None` while the project
    /// does not say.
    reference_height: Option<f64>,
    /// Where the ground round the building lies against the zero level, in metres; `None` while
    /// the project does not say.
    ground_height: Option<f64>,
    /// How a level and a level mark show their height.
    level_basis: bim_core::LevelBasis,
    /// What the reinforcement of the project is detailed with: the concrete of an element that
    /// names none, the steel, the length bars are delivered in, and the part lapped at one place.
    bar_rules: bim_core::reinforcement::detailing::Detailing,
    /// Views taken out of the project, for when that is taken back (see [`Self::set_sheets`] and
    /// [`Self::set_views_there`]). Not saved.
    aside: (Vec<PlanView>, Vec<SectionView>, Vec<View3d>),
    /// What each main view and its dependents last agreed on. Not saved.
    agreed: dependent::Agreed,
}

impl Document {
    /// The document of a model: its levels, recognised as IfcX levels.
    pub fn from_model(model: &Model) -> Self {
        let mut document = Self::default();
        document.recognise(model);
        document
    }

    /// The levels, low to high.
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// Takes the levels of `model` (in place of those recognised before) and keeps the added
    /// ones, except an added level whose name the model now has.
    pub fn recognise(&mut self, model: &Model) {
        let mut levels: Vec<Level> = model
            .project
            .levels
            .iter()
            .filter(|(_, z)| z.is_finite())
            .map(|(name, z)| {
                let elevation = as_written(*z);
                // the path the file names the level by, so its elements and plans still find it
                let named = model.project.level_paths.iter().find(|(n, _)| n == name).map(|(_, path)| path.clone());
                Level { path: named.unwrap_or_else(|| uuid(&format!("level/{name}/{}", micrometres(f64::from(*z))))), name: name.clone(), elevation, added: false, area: None }
            })
            .collect();
        let branches = &model.project.level_branches;
        if !branches.is_empty() {
            levels.retain(|l| !branches.values().any(|b| b.name == l.name && as_written(b.elevation) == l.elevation));
            levels.extend(branches.iter().map(|(path,b)| Level {
                path: path.clone(), name:b.name.clone(), elevation:as_written(b.elevation), added:false, area: None,
            }));
        }
        // Repeated storey references would traverse the same subtree twice on reopen.
        let mut paths = std::collections::HashSet::new();
        levels.retain(|level| paths.insert(level.path.clone()));
        // how far they reach is the document's own
        for level in &mut levels {
            level.area = self.levels.iter().find(|l| l.path == level.path).and_then(|l| l.area);
        }
        let taken = |name: &str, levels: &[Level]| levels.iter().any(|l| same_name(&l.name, name));
        let kept: Vec<Level> = self.levels.drain(..).filter(|l| l.added).collect();
        for level in kept {
            if !taken(&level.name, &levels) {
                levels.push(level);
            }
        }
        self.levels = levels;
        self.sort();
        self.drop_orphan_plans();
        // where the zero lies against NAP, as the file's site says
        let site = model.project.info.iter().find(|(key, _)| key == SITE_REFERENCE_KEY).and_then(|(_, v)| v.trim().parse::<f64>().ok());
        if let Some(height) = site.filter(|h| h.is_finite()) {
            self.reference_height = Some(micrometres(height));
        }
        let grids = model.project.modelled_grid_names();
        let elements = std::cell::OnceCell::new();
        let element = |path: &str| {
            let elements = elements.get_or_init(|| crate::export::ifcx::elements_by_path(model));
            let id = *elements.get(path)?;
            let from = model.element_props(id).into_iter().find(|(k, _)| k == "SourceModel").map(|(_, v)| v);
            Some((ReadElement { model: from.unwrap_or_else(|| model.file_name()), source: model.element_key(id).source }, id))
        };
        let hidden = |view: &Value| crate::export::ifcx::hidden_in(model, view);
        self.adopt_ifcx_of(&model.project.drawings, &DrawingsRead { hidden: &hidden, grids: &grids, element: &element });
        self.retext_level_marks(true);
    }

    fn sort(&mut self) {
        self.levels.sort_by(|a, b| a.elevation.total_cmp(&b.elevation).then_with(|| a.name.cmp(&b.name)));
    }
}

/// A number as the user types it: with a comma or a point, spaces around it left out. `None` for
/// what is no number, and for one without an end (`inf`, `nan`).
pub fn typed_number(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A number with exactly `decimals` decimals, a half away from zero (12.5 is 13, as a person
/// rounds it); never `-0`.
pub fn fixed_number(v: impl Into<f64>, decimals: usize) -> String {
    let v = v.into();
    let scale = 10f64.powi(decimals as i32);
    let rounded = (v * scale).round() / scale;
    // (what is too large to scale has no decimals to round; `+ 0.0` makes a zero of a `-0`)
    format!("{:.decimals$}", if rounded.is_finite() { rounded } else { v } + 0.0)
}

/// A written number without the zeros it does not need behind its point.
pub fn without_zeros(figure: &str) -> &str {
    if figure.contains('.') { figure.trim_end_matches('0').trim_end_matches('.') } else { figure }
}

/// A number with at most `decimals` decimals and no trailing zeros; never `-0`.
pub fn short_number(v: f64, decimals: usize) -> String {
    without_zeros(&fixed_number(v, decimals)).to_string()
}

/// A length in metres with its unit: `2.50 m`.
pub fn metres_text(metres: impl Into<f64>, decimals: usize) -> String {
    format!("{} m", fixed_number(metres, decimals))
}

/// A length in metres as millimetres with their unit: `2500 mm`.
pub fn millimetres_text(metres: impl Into<f64>, decimals: usize) -> String {
    format!("{} mm", fixed_number(metres.into() * 1000.0, decimals))
}

/// A length in metres as a figure in millimetres, with a decimal where there is one: `12.5`.
pub fn short_mm(metres: f64) -> String {
    short_number(metres * 1000.0, 1)
}

/// An elevation as the user types it: metres, a comma or a point, an optional `m`; or
/// millimetres with `mm` behind them.
pub fn parse_elevation(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Some(mm) = text.strip_suffix("mm") {
        return typed_number(mm).map(|z| z / 1000.0);
    }
    typed_number(text.strip_suffix('m').unwrap_or(text))
}

/// A length the model keeps in metres as its field shows it, in millimetres to a tenth: `value`
/// is the length in metres, or what is being typed (see [`typed_mm`]).
pub fn shown_mm(value: &str) -> String {
    if let Some(typed) = value.strip_suffix(" mm") {
        return typed.to_string();
    }
    match value.trim().parse::<f64>() {
        Ok(v) => short_mm(v),
        Err(_) => value.to_string(),
    }
}

/// What is typed in a field of millimetres, with its unit: `number` reads it as metres. An empty
/// field stays empty. A lone `m` behind it is no value (yet): it is half of `mm`, and a length
/// taken as metres on the way there would be a thousand times too long.
pub fn typed_mm(typed: &str) -> String {
    if typed.trim().is_empty() { typed.to_string() } else { format!("{} mm", typed.strip_suffix("mm").unwrap_or(typed)) }
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The elevation a loader read in single precision, as the number it was written as: 23.47, where
/// the single itself is 23.469999.
fn as_written(z: f32) -> f64 {
    micrometres(z.to_string().parse().unwrap_or(f64::from(z)))
}

/// Rounded to micrometres.
fn micrometres(z: f64) -> f64 {
    (z * 1e6).round() / 1e6
}

pub use bim_library::uuid;
