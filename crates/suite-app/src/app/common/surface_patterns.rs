//! The patterns of materials on the model in the 3D view: the joints of brickwork and the like,
//! as lines on the surfaces of every element whose material has a pattern. The patterns are
//! given by the name of the material (the command `surface_patterns` of the page around the
//! viewer, with what a Revit file says of its materials); an element takes the pattern of the
//! material its properties name, else of the material its layer is named after. The lines are made once, when the patterns or the model change, and drawn
//! with the other lines over the model.

use crate::app::App;
use suite_domain::surface_pattern::{self, SurfacePattern};
use std::sync::Arc;

/// The most lines the patterns of one model draw: more would slow the view down.
pub const MOST_LINES: usize = 600_000;

/// How see-through the lines of a pattern are (alpha of 255).
const INK: u8 = 150;

/// Of one material: its name, the layers that took its pattern and the lines it drew.
#[derive(Debug, Clone, PartialEq)]
pub struct Patterned {
    pub material: String,
    pub layers: Vec<String>,
    /// How many elements took it (a layer without elements counts as one).
    pub elements: usize,
    pub lines: usize,
}

/// The pattern of `patterns` a layer named `layer` takes: the material it is named exactly,
/// else the longest name of a material its own name holds.
pub fn pattern_of<'a>(patterns: &'a std::collections::BTreeMap<String, SurfacePattern>, layer: &str) -> Option<(&'a String, &'a SurfacePattern)> {
    let layer = layer.trim().to_lowercase();
    patterns.get_key_value(&layer).or_else(|| patterns.iter().filter(|(name, _)| name.len() >= 4 && layer.contains(name.as_str())).max_by_key(|(name, _)| name.len()))
}

impl App {
    /// Makes the lines of the patterns again on the model shown, and says what took a pattern
    /// and whether the lines were cut off at [`MOST_LINES`].
    pub fn refresh_surface_patterns(&mut self) -> (Vec<Patterned>, bool) {
        let mut all = Vec::new();
        let mut report: Vec<Patterned> = Vec::new();
        let mut cut = false;
        if let Some(model) = self.model.as_ref().filter(|_| self.surface_patterns_on && !self.surface_patterns.is_empty()) {
            let turn = self.model_matrix();
            'layers: for layer in model.layers.iter().filter(|l| !l.points && !l.indices.is_empty()) {
            // the stretches of the layer's triangles that take a pattern: an element's by the
            // material it names, a layer without elements as a whole by its own name
            let whole = [(0u64, 0u32, layer.indices.len() as u32)];
            let stretches: &[(u64, u32, u32)] = if layer.elements.is_empty() { &whole } else { &layer.elements };
            for &(id, first, count) in stretches {
                let material = (!layer.elements.is_empty()).then(|| model.props.get(&id).filter(|json| json.contains("aterial")).and_then(|_| model.element_props(id).into_iter().find(|(k, _)| k.eq_ignore_ascii_case("material")).map(|(_, v)| v))).flatten();
                let Some((name, pattern)) = material.as_deref().and_then(|m| pattern_of(&self.surface_patterns, m)).or_else(|| pattern_of(&self.surface_patterns, &layer.name)) else { continue };
                let Some(indices) = layer.indices.get(first as usize..(first + count) as usize) else { continue };
                let (lines, over) = surface_pattern::lines(&layer.positions, indices, pattern, MOST_LINES.saturating_sub(all.len()));
                cut |= over;
                let colour = [pattern.line[0], pattern.line[1], pattern.line[2], INK];
                match report.iter_mut().find(|r| r.material == *name) {
                    Some(r) => {
                        if !r.layers.contains(&layer.name) {
                            r.layers.push(layer.name.clone());
                        }
                        r.elements += 1;
                        r.lines += lines.len();
                    }
                    None => report.push(Patterned { material: name.clone(), layers: vec![layer.name.clone()], elements: 1, lines: lines.len() }),
                }
                all.extend(lines.into_iter().map(|[a, b]| ([turn.transform_point3(a.into()).to_array(), turn.transform_point3(b.into()).to_array()], colour)));
                if all.len() >= MOST_LINES {
                    cut = true;
                    break 'layers;
                }
            }
            }
        }
        self.surface_pattern_lines = Arc::new(all);
        self.refresh_overlay();
        (report, cut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_takes_the_pattern_of_the_material_it_is_named_after() {
        let mut patterns = std::collections::BTreeMap::new();
        for name in ["baksteen", "g2_baksteen 100", "pir"] {
            patterns.insert(name.to_string(), SurfacePattern::default());
        }
        let of = |layer: &str| pattern_of(&patterns, layer).map(|(name, _)| name.as_str());
        assert_eq!(of("G2_Baksteen 100"), Some("g2_baksteen 100"));
        assert_eq!(of("gevel baksteen rood"), Some("baksteen"));
        // a name of three letters is too short to look for inside another
        assert_eq!((of("pir"), of("spir 40"), of("beton")), (Some("pir"), None, None));
    }
}
