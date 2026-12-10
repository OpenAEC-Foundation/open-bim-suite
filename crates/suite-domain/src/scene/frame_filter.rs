//! Which elements of an opened file are frames to take over: by what they are (window, door,
//! curtain wall), their layer, name, level and one property, and by their size.

use super::element_class::ifc_class;
use super::frame_candidate::FrameCandidate;
use super::model::Model;
use super::pattern::fits;

/// What a frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Window,
    Door,
    CurtainWall,
}

impl FrameKind {
    /// What an element is, from its class in `format`; `None` for anything else.
    pub fn of(format: &str, layer: &str, props: &[(String, String)]) -> Option<Self> {
        match ifc_class(format, layer, props)?.as_str() {
            "IFCWINDOW" => Some(Self::Window),
            "IFCDOOR" => Some(Self::Door),
            "IFCCURTAINWALL" => Some(Self::CurtainWall),
            _ => None,
        }
    }

    /// Its IFC class, as written.
    pub fn class(self) -> &'static str {
        match self {
            Self::Window => "IfcWindow",
            Self::Door => "IfcDoor",
            Self::CurtainWall => "IfcCurtainWall",
        }
    }
}

/// The frames to take. A pattern is as [`fits`] reads it (`*`, `?`, `|`); an empty one takes
/// anything. Sizes are in metres; `None` is no limit.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameFilter {
    pub windows: bool,
    pub doors: bool,
    pub curtain_walls: bool,
    pub layer: String,
    /// The element's name or its type's.
    pub name: String,
    pub level: String,
    /// A property and the value it must have; an empty property asks nothing.
    pub property: String,
    pub value: String,
    pub width: (Option<f64>, Option<f64>),
    pub height: (Option<f64>, Option<f64>),
}

impl Default for FrameFilter {
    fn default() -> Self {
        Self {
            windows: true,
            doors: true,
            curtain_walls: true,
            layer: String::new(),
            name: String::new(),
            level: String::new(),
            property: String::new(),
            value: String::new(),
            width: (None, None),
            height: (None, None),
        }
    }
}

/// A frame the filter found in a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub id: u64,
    pub kind: FrameKind,
    pub name: String,
    /// The level the file says, else the one it stands on.
    pub level: Option<String>,
    pub frame: FrameCandidate,
}

/// How far under its floor a frame may start and still stand on it.
const LEVEL_SLACK: f64 = 0.05;

impl FrameFilter {
    fn takes_kind(&self, kind: FrameKind) -> bool {
        match kind {
            FrameKind::Window => self.windows,
            FrameKind::Door => self.doors,
            FrameKind::CurtainWall => self.curtain_walls,
        }
    }

    fn takes_size(&self, frame: &FrameCandidate) -> bool {
        let within = |v: f64, (lo, hi): (Option<f64>, Option<f64>)| lo.is_none_or(|lo| v >= lo - 1e-6) && hi.is_none_or(|hi| v <= hi + 1e-6);
        within(frame.width, self.width) && within(frame.height, self.height)
    }

    /// The frames of `model` this takes, each element once, in the order of its layers.
    pub fn find(&self, model: &Model) -> Vec<Found> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for layer in model.layers.iter().filter(|l| !l.points) {
            if !fits(&self.layer, &layer.name) {
                continue;
            }
            for &(id, ..) in &layer.elements {
                if !seen.insert(id) {
                    continue;
                }
                let props = model.element_props(id);
                let Some(kind) = FrameKind::of(&model.format, &layer.name, &props).filter(|k| self.takes_kind(*k)) else { continue };
                let get = |key: &str| props.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.trim()).filter(|v| !v.is_empty());
                if !self.name.trim().is_empty() && ![get("Name"), get("Type")].into_iter().flatten().any(|n| fits(&self.name, n)) {
                    continue;
                }
                if !self.property.trim().is_empty() && !get(self.property.trim()).is_some_and(|v| fits(&self.value, v)) {
                    continue;
                }
                let Some(frame) = model.frame_candidate(id, None).filter(|f| self.takes_size(f)) else { continue };
                let level = get("level").map(str::to_string).or_else(|| frame.on_level(&model.project.levels, LEVEL_SLACK).map(|(name, _)| name.to_string()));
                if !self.level.trim().is_empty() && !level.as_deref().is_some_and(|l| fits(&self.level, l)) {
                    continue;
                }
                let name = get("Name").or(get("Type")).unwrap_or_default().to_string();
                out.push(Found { id, kind, name, level, frame });
            }
        }
        out
    }
}

/// What to say of a frame taken over, for [`super::frame_candidate::frames_model`]: its class,
/// name and level, its sill above that level, and where it came from.
pub fn said_of(found: &Found, model: &Model, source: &str) -> Vec<(String, String)> {
    let mut said = vec![("class".to_string(), found.kind.class().to_string()), ("Source".to_string(), source.to_string()), ("Source id".to_string(), found.id.to_string())];
    if !found.name.is_empty() {
        said.push(("Name".into(), found.name.clone()));
    }
    let props = model.element_props(found.id);
    if let Some((_, global_id)) = props.iter().find(|(k, _)| k == "GlobalId") {
        said.push(("Source GlobalId".into(), global_id.clone()));
    }
    if let Some(level) = &found.level {
        said.push(("level".into(), level.clone()));
        if let Some((_, z)) = model.project.levels.iter().find(|(name, _)| name == level) {
            said.push(("Sill (mm)".into(), format!("{:.0}", (found.frame.sill() - f64::from(*z)) * 1000.0)));
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Layer;

    /// A box along x of `size` (width, depth, height) with its lower corner at `at`.
    fn boxed(layer: &mut Layer, id: u64, at: [f32; 3], size: [f32; 3], props: &[(&str, &str)]) {
        let base = layer.vertex_count() as u32;
        let first = layer.indices.len() as u32;
        for i in 0..8u32 {
            layer.positions.extend([at[0] + size[0] * (i & 1) as f32, at[1] + size[1] * ((i >> 1) & 1) as f32, at[2] + size[2] * ((i >> 2) & 1) as f32]);
        }
        const QUADS: [[u32; 4]; 6] = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        for q in QUADS {
            layer.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i| base + i));
        }
        layer.elements.push((id, first, 36));
        let map: serde_json::Map<String, serde_json::Value> = props.iter().map(|(k, v)| (k.to_string(), (*v).into())).collect();
        layer.props.push((id, serde_json::Value::Object(map).to_string()));
    }

    fn building() -> Model {
        let mut windows = Layer { name: "A-GLAZ".into(), ..Layer::default() };
        boxed(&mut windows, 1, [1.0, 0.0, 0.9], [1.2, 0.1, 1.5], &[("IfcType", "IfcWindow"), ("Name", "Kozijn A"), ("GlobalId", "0abc")]);
        boxed(&mut windows, 2, [4.0, 0.0, 3.9], [2.4, 0.1, 1.5], &[("IfcType", "IfcWindow"), ("Name", "Kozijn B"), ("Pset_WindowCommon.IsExternal", "true")]);
        let mut rest = Layer { name: "A-DOOR".into(), ..Layer::default() };
        boxed(&mut rest, 3, [8.0, 0.0, 0.0], [0.93, 0.1, 2.315], &[("IfcType", "IfcDoorStandardCase"), ("Name", "Deur")]);
        boxed(&mut rest, 4, [0.0, 0.0, 0.0], [10.0, 0.3, 6.0], &[("IfcType", "IfcWall"), ("Name", "Wand")]);
        let mut model = Model::new("gebouw.ifc".into(), "IFC", vec![windows, rest]);
        model.project.levels = vec![("00".into(), 0.0), ("01".into(), 3.0)];
        model
    }

    fn ids(filter: &FrameFilter, model: &Model) -> Vec<u64> {
        filter.find(model).iter().map(|f| f.id).collect()
    }

    #[test]
    fn takes_the_windows_and_doors_and_leaves_the_wall() {
        let model = building();
        assert_eq!(ids(&FrameFilter::default(), &model), [1, 2, 3]);
        assert_eq!(ids(&FrameFilter { doors: false, ..Default::default() }, &model), [1, 2]);
        assert_eq!(ids(&FrameFilter { windows: false, ..Default::default() }, &model), [3]);
    }

    #[test]
    fn takes_by_layer_name_level_property_and_size() {
        let model = building();
        let only = |filter: FrameFilter| ids(&filter, &model);
        assert_eq!(only(FrameFilter { layer: "*GLAZ".into(), ..Default::default() }), [1, 2]);
        assert_eq!(only(FrameFilter { name: "kozijn b|deur".into(), ..Default::default() }), [2, 3]);
        assert_eq!(only(FrameFilter { level: "01".into(), ..Default::default() }), [2]);
        assert_eq!(only(FrameFilter { property: "Pset_WindowCommon.IsExternal".into(), value: "true".into(), ..Default::default() }), [2]);
        assert_eq!(only(FrameFilter { width: (Some(1.0), Some(1.5)), ..Default::default() }), [1]);
        assert_eq!(only(FrameFilter { height: (Some(2.0), None), ..Default::default() }), [3]);
    }

    #[test]
    fn says_of_a_frame_what_it_is_where_it_stands_and_where_it_came_from() {
        let model = building();
        let found = FrameFilter::default().find(&model);
        assert_eq!(found[1].level.as_deref(), Some("01"));
        let said = said_of(&found[1], &model, "gebouw.ifc");
        let get = |key: &str| said.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        assert_eq!(get("class"), Some("IfcWindow"));
        assert_eq!(get("Name"), Some("Kozijn B"));
        assert_eq!(get("level"), Some("01"));
        assert_eq!(get("Sill (mm)"), Some("900"));
        assert_eq!(get("Source id"), Some("2"));
        assert_eq!(said_of(&found[0], &model, "x").iter().find(|(k, _)| k == "Source GlobalId").map(|(_, v)| v.as_str()), Some("0abc"));
    }
}
