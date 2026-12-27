//! What the surfaces of a model are made of, for the rendered view: brickwork with its joints,
//! timber along its grain, concrete, metal, roof tiles. It is told from the name of the material:
//! of the part a triangle is of (a wall's layers), else the one an element's properties name, else
//! that of its layer. The view draws each by its own pattern in the colour of the material, so a
//! model needs no images of its own.

use super::model::{Layer, Model};
use bim_library::HatchKind;

/// What a surface is drawn as. The numbers are those of `rendered.wgsl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Finish {
    Brick = 1,
    /// Large blocks and elements with thin joints: sand-lime, cellular concrete, concrete blocks.
    Block = 2,
    Concrete = 3,
    Timber = 4,
    Metal = 5,
    Glass = 6,
    Plaster = 7,
    Insulation = 8,
    RoofTile = 9,
    Tile = 10,
    Grass = 11,
    /// Earth, sand and gravel.
    Soil = 12,
    Roofing = 13,
    Stone = 14,
}

/// Where the number of the axis a timber's grain runs along starts in a vertex's finish.
const GRAIN: u32 = 5;

/// The words that tell a finish, in Dutch, English and German, the first that a name holds: what
/// is named after another material (cellular concrete, wood-fibre insulation) stands before it.
/// Words of three letters count only by themselves.
const WORDS: [(Finish, &[&str]); 16] = [
    (Finish::Insulation, &["isolat", "insul", "dämm", "daemm", "glaswol", "steenwol", "mineral wool", "minerale wol", "pir", "pur", "eps", "xps"]),
    (Finish::RoofTile, &["dakpan", "roof tile", "rooftile", "dachziegel", "dachstein"]),
    (Finish::Block, &["kalkzandsteen", "sand-lime", "sand lime", "sandlime", "kalksandstein", "cellenbeton", "gasbeton", "aerated", "porenbeton", "betonblok", "concrete block", "blockwork"]),
    (Finish::Tile, &["tegel", "tile", "fliese", "keramiek", "ceramic"]),
    (Finish::Brick, &["baksteen", "metselwerk", "brick", "masonry", "klinker", "mauerwerk", "ziegel"]),
    (Finish::Stone, &["natuursteen", "hardsteen", "zandsteen", "sandstone", "marmer", "marble", "graniet", "granite", "naturstein", "leisteen", "slate", "stone"]),
    (Finish::Concrete, &["beton", "concrete", "cement", "dekvloer", "screed", "estrich"]),
    (Finish::Plaster, &["gips", "gypsum", "stuc", "plaster", "pleister", "putz", "verf", "paint"]),
    (Finish::Roofing, &["bitum", "epdm", "dakbedekking", "roofing", "asfalt", "asphalt", "dachbahn"]),
    (Finish::Glass, &["glas", "glazing"]),
    (Finish::Timber, &["hout", "timber", "wood", "holz", "multiplex", "triplex", "spaanplaat", "osb", "clt", "vuren", "grenen", "eiken", "lariks", "spruce", "larch", "bamboo", "bamboe"]),
    (Finish::Metal, &["staal", "steel", "stahl", "metal", "metaal", "alumin", "zink", "zinc", "koper", "copper", "wapening", "reinforcement", "rebar", "rvs", "iron", "lood"]),
    (Finish::Grass, &["gras", "gazon", "lawn"]),
    (Finish::Soil, &["zand", "sand", "grond", "soil", "earth", "aarde", "klei", "grind", "gravel", "terrein", "terrain", "maaiveld", "toposolid"]),
    (Finish::Timber, &["plank", "parket", "parquet"]),
    (Finish::Brick, &["steens"]),
];

impl Finish {
    /// What a material of this name is drawn as; none where the name tells nothing.
    pub fn of(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        let holds = |word: &str| {
            if word.chars().count() > 3 {
                return name.contains(word);
            }
            name.split(|c: char| !c.is_alphabetic()).any(|w| w == word)
        };
        WORDS.iter().find(|(_, words)| words.iter().any(|w| holds(w))).map(|(finish, _)| *finish)
    }

    /// What a material of the library is drawn as whose name tells nothing: by its hatch.
    fn hatched(kind: HatchKind) -> Option<Self> {
        match kind {
            HatchKind::Brick => Some(Finish::Brick),
            HatchKind::SandLime => Some(Finish::Block),
            HatchKind::Concrete => Some(Finish::Concrete),
            HatchKind::Timber => Some(Finish::Timber),
            HatchKind::Steel => Some(Finish::Metal),
            HatchKind::Insulation => Some(Finish::Insulation),
            HatchKind::Gypsum => Some(Finish::Plaster),
            HatchKind::Air | HatchKind::Generic => None,
        }
    }
}

/// The finish of every vertex of layer `l` of `model`, as the rendered view reads it: the number of
/// its [`Finish`] (0: none) and, five bits up, the axis its grain runs along. None where nothing
/// of the layer has one.
pub fn finishes(model: &Model, l: usize) -> Option<Vec<u8>> {
    let layer = model.layers.get(l).filter(|layer| !layer.points && !layer.indices.is_empty())?;
    let mut all = vec![0u8; layer.vertex_count()];
    let by_layer = Finish::of(&layer.name);
    let whole = [(0u64, 0u32, layer.indices.len() as u32)];
    let stretches: &[(u64, u32, u32)] = if layer.elements.is_empty() { &whole } else { &layer.elements };
    // (many elements name the same materials)
    let mut known: std::collections::HashMap<String, Option<Finish>> = Default::default();
    for &(id, first, count) in stretches {
        let named = (!layer.elements.is_empty()).then(|| material(model, id)).flatten();
        let finish = named.and_then(|m| *known.entry(m).or_insert_with_key(|m| m.split([',', ';']).find_map(Finish::of)));
        lay(layer, first, count, finish.or(by_layer), &mut all);
    }
    let from = model.project.parts.partition_point(|p| p.0 < l);
    for &(_, first, count, material) in model.project.parts[from..].iter().take_while(|p| p.0 == l) {
        if let Some(finish) = model.project.part_materials.get(material as usize).and_then(|m| Finish::of(&m.name).or_else(|| Finish::hatched(m.kind))) {
            lay(layer, first, count, Some(finish), &mut all);
        }
    }
    // what is seen through is glass, whatever the element it is in is made of
    for (finish, colour) in all.iter_mut().zip(layer.colors.iter().flatten()) {
        if colour[3] < 250 {
            *finish = Finish::Glass as u8;
        }
    }
    all.iter().any(|f| *f != 0).then_some(all)
}

/// The material the properties of element `id` name.
fn material(model: &Model, id: u64) -> Option<String> {
    model.props.get(&id).filter(|json| json.contains("aterial"))?;
    model.element_props(id).into_iter().find(|(key, _)| key.eq_ignore_ascii_case("material") || key.eq_ignore_ascii_case("materials")).map(|(_, value)| value)
}

/// Gives the vertices of `count` indices from `first` on this finish.
fn lay(layer: &Layer, first: u32, count: u32, finish: Option<Finish>, all: &mut [u8]) {
    let Some(finish) = finish else { return };
    let Some(indices) = layer.indices.get(first as usize..(first + count) as usize) else { return };
    let mut value = finish as u8;
    if finish == Finish::Timber {
        // the grain runs along the piece
        let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for &v in indices {
            for k in 0..3 {
                let q = layer.positions[v as usize * 3 + k];
                (low[k], high[k]) = (low[k].min(q), high[k].max(q));
            }
        }
        let axis = (0..3).max_by(|&a, &b| (high[a] - low[a]).total_cmp(&(high[b] - low[b]))).unwrap_or(0);
        value |= (axis as u8) << GRAIN;
    }
    for &v in indices {
        all[v as usize] = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_tells_what_a_material_looks_like() {
        for (name, finish) in [
            ("Baksteen, waalformaat", Some(Finish::Brick)),
            ("metselwerk 100", Some(Finish::Brick)),
            ("Sand-lime brick", Some(Finish::Block)),
            ("kalkzandsteen CS12", Some(Finish::Block)),
            ("Beton C30/37", Some(Finish::Concrete)),
            ("cellenbeton G4", Some(Finish::Block)),
            ("Vurenhout C24", Some(Finish::Timber)),
            ("houtvezelisolatie", Some(Finish::Insulation)),
            ("isolatie PIR", Some(Finish::Insulation)),
            ("PIR 120", Some(Finish::Insulation)),
            ("Steel S355", Some(Finish::Metal)),
            ("aluminium", Some(Finish::Metal)),
            ("keramische dakpan", Some(Finish::RoofTile)),
            ("glass", Some(Finish::Glass)),
            ("gipsplaat", Some(Finish::Plaster)),
            ("Grass", Some(Finish::Grass)),
            // three letters inside another word tell nothing
            ("Spiraal", None),
            ("Default", None),
            ("", None),
        ] {
            assert_eq!(Finish::of(name), finish, "{name}");
        }
    }

    /// Two boxes' worth of loose triangles: enough to have a finish of their own.
    fn model() -> Model {
        let layer = Layer {
            name: "Walls".into(),
            // an upright strip, one along x, and one that is seen through
            positions: vec![0., 0., 0., 0.1, 0., 0., 0., 0., 3., 0., 1., 0., 4., 1., 0., 0., 1., 0.1, 0., 2., 0., 1., 2., 0., 0., 2., 1.],
            normals: [0.0, -1.0, 0.0].repeat(9),
            colors: Some([[200, 180, 150, 255]; 6].into_iter().chain([[200, 220, 255, 80]; 3]).collect()),
            indices: (0..9).collect(),
            elements: vec![(1, 0, 3), (2, 3, 3), (3, 6, 3)],
            props: vec![(1, r#"{"Material":"Vuren C24"}"#.into()), (2, r#"{"Materials":"Unknown; Timber C24"}"#.into())],
            ..Default::default()
        };
        Model::new("m".into(), "m", vec![layer])
    }

    #[test]
    fn each_vertex_has_the_finish_of_its_material_and_timber_its_grain_along_the_piece() {
        let mut model = model();
        let wood = Finish::Timber as u8;
        let glass = Finish::Glass as u8;
        assert_eq!(finishes(&model, 0).unwrap(), [[wood | 2 << GRAIN; 3], [wood; 3], [glass; 3]].concat());
        // the part a triangle is of comes before what its element is said to be made of
        model.project.parts = vec![(0, 3, 3, 0)];
        model.project.part_materials = vec![crate::hatching::PartMaterial { name: "Waalformaat".into(), kind: HatchKind::Brick, pattern: None, face: None }];
        assert_eq!(finishes(&model, 0).unwrap()[3..6], [Finish::Brick as u8; 3]);
        assert_eq!(finishes(&model, 1), None, "no such layer");
    }

    #[test]
    fn a_layer_that_tells_nothing_has_none() {
        let mut layer = Layer { name: "0".into(), positions: vec![0.0; 9], normals: vec![0.0; 9], indices: vec![0, 1, 2], ..Default::default() };
        assert_eq!(finishes(&Model::new("m".into(), "m", vec![layer.clone()]), 0), None);
        layer.name = "Concrete walls".into();
        assert_eq!(finishes(&Model::new("m".into(), "m", vec![layer]), 0), Some(vec![Finish::Concrete as u8; 3]));
    }
}
