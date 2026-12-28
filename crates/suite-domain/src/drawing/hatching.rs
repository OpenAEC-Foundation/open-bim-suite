//! The hatches of a drawing's cut faces: what an element is made of, read from its properties or
//! its layer's name, gives the hatch of the drawing standard, and that hatch becomes lines inside
//! the face's outlines, in the drawing's own metres. Headless, like the drawing.

use crate::drawing::{Cut, Fill, Segment};
use crate::model::Model;
use crate::surface_pattern::{PatternGrid, SurfacePattern};
use bim_library::hatch::Spots;
use bim_library::{DrawingStandard, HatchKind, HatchPattern};

/// A face takes about this many hatch lines at most; a larger one gets a coarser hatch.
const MOST_LINES: f64 = 20_000.0;
/// And about this many filled areas.
const MOST_AREAS: f64 = 5_000.0;
/// Insulation's zigzag, which wants the layer's own direction, is drawn in a free outline as
/// crossed lines this far apart (metres), at 60° and 120°.
const INSULATION_SPACING: f64 = 0.06;

/// Hatches the cut faces of `cut`, a drawing at 1 : `scale`, by what the model says its elements
/// are made of.
pub fn hatch(cut: &mut Cut, model: &Model, standard: DrawingStandard, scale: f64) {
    hatch_with(cut, model, standard, scale, None);
}

/// [`hatch`], with the looks a view gives its elements otherwise (`looks`, by element: the
/// filters of a Revit view) over what they are made of.
pub fn hatch_with(cut: &mut Cut, model: &Model, standard: DrawingStandard, scale: f64, looks: Option<&std::collections::HashMap<u64, Look>>) {
    hatch_as(cut, model, standard, scale, looks, Whole::Parts);
}

/// How much of an element a cut through it shows, the least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Whole {
    /// Its outline, filled in one tone.
    Plain,
    /// One hatch, that of its main material, without the lines between its layers.
    Main,
    /// Its layers, each in the hatch of its material.
    #[default]
    Parts,
}

impl From<bim_library::template::Detail> for Whole {
    fn from(detail: bim_library::template::Detail) -> Self {
        use bim_library::template::Detail;
        match detail {
            Detail::Outline => Whole::Plain,
            Detail::Coarse => Whole::Main,
            Detail::Layers | Detail::Full => Whole::Parts,
        }
    }
}

/// The tone of what is cut where no more than its outline is shown.
const OUTLINE_TONE: [u8; 3] = [208, 208, 208];

/// The face each cut face of an element of several parts is hatched as: the one of its largest
/// part, that reads as its main material. (Position in the cut's fills, for each of them.)
fn main_parts(cut: &Cut) -> Vec<usize> {
    use std::collections::HashMap;
    // (without its holes: a lining round a core is not larger than the core)
    let area = |fill: &Fill| {
        let loops: Vec<Vec<[f64; 2]>> = fill.loops.iter().map(|l| l.iter().map(|p| p.map(f64::from)).collect()).collect();
        crate::caps::filled_area(&loops)
    };
    let mut sizes: HashMap<(usize, u64), Vec<(Option<u32>, f64, usize)>> = HashMap::new();
    for (k, fill) in cut.fills.iter().enumerate() {
        let Some(element) = fill.element else { continue };
        let parts = sizes.entry((fill.layer, element)).or_default();
        match parts.iter_mut().find(|p| p.0 == fill.part) {
            Some(part) => part.1 += area(fill),
            None => parts.push((fill.part, area(fill), k)),
        }
    }
    let main: HashMap<(usize, u64), usize> = sizes.into_iter().filter_map(|(of, parts)| Some((of, parts.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))?.2))).collect();
    cut.fills.iter().enumerate().map(|(k, fill)| fill.element.and_then(|e| main.get(&(fill.layer, e)).copied()).unwrap_or(k)).collect()
}

/// [`hatch_with`]; `whole`: how much it shows of an element whose own look says nothing of that.
pub fn hatch_as(cut: &mut Cut, model: &Model, standard: DrawingStandard, scale: f64, looks: Option<&std::collections::HashMap<u64, Look>>, whole: Whole) {
    let mut patterns = Vec::with_capacity(cut.fills.len());
    let look_of = |fill: &Fill| fill.element.and_then(|e| looks?.get(&e));
    let shows = |fill: &Fill| look_of(fill).and_then(|look| look.whole).unwrap_or(whole);
    let main = if cut.fills.iter().any(|fill| shows(fill) == Whole::Main) { main_parts(cut) } else { Vec::new() };
    let made: Vec<Pattern> = cut.fills.iter().enumerate().map(|(k, fill)| match shows(fill) {
        Whole::Plain => Pattern { fill: Some(OUTLINE_TONE), line: OUTLINE_TONE, ..Pattern::default() },
        Whole::Main => fill_pattern(model, &cut.fills[main[k]], standard),
        Whole::Parts => fill_pattern(model, fill, standard),
    }).collect();
    for (fill, pattern) in cut.fills.iter_mut().zip(made) {
        let pattern = pattern.at(scale);
        let pattern = match look_of(fill) {
            Some(look) => look.apply(pattern),
            None => pattern,
        };
        fill.look = Some(pattern.look());
        (fill.rows, fill.apart) = rows(&fill.loops, &pattern, scale);
        fill.spots = areas(&fill.loops, &pattern);
        patterns.push((fill.layer, pattern));
    }
    // elements of one category and one material that meet are of one piece: joined walls
    // and so are elements of one material that the file says are joined, whatever their
    // categories (a wall on a beam): the line between them goes, the elements stay apart
    let elements: Vec<Option<u64>> = cut.fills.iter().map(|f| f.element).collect();
    let joined = |a: usize, b: usize| match (elements[a], elements[b]) {
        (Some(a), Some(b)) => model.project.joins.contains(&(a.min(b), a.max(b))),
        _ => false,
    };
    crate::drawing::join(cut, &|a, b| patterns[a] == patterns[b] || (patterns[a].1 == patterns[b].1 && joined(a, b)));
}

/// The pieces the joined elements of the model make: elements the file says are joined and that
/// are hatched alike are of one piece (an element to its piece, counted from 1). A drawing leaves
/// out the edges on the seams within a piece; the elements stay what they are.
pub fn pieces(model: &Model, standard: DrawingStandard) -> std::collections::HashMap<u64, u32> {
    use std::collections::HashMap;
    let mut out = HashMap::new();
    if model.project.joins.is_empty() {
        return out;
    }
    let layer_of: HashMap<u64, usize> = model.layers.iter().enumerate().flat_map(|(i, l)| l.elements.iter().map(move |e| (e.0, i))).collect();
    let mut patterns: HashMap<u64, Option<Pattern>> = HashMap::new();
    let mut pattern = |id: u64| patterns.entry(id).or_insert_with(|| layer_of.get(&id).map(|&layer| pattern_of(model, layer, Some(id), standard))).clone();
    // every element starts as its own piece; a join of two hatched alike makes theirs one
    let mut head: HashMap<u64, u64> = HashMap::new();
    fn top(head: &mut HashMap<u64, u64>, mut id: u64) -> u64 {
        while let Some(&up) = head.get(&id).filter(|up| **up != id) {
            id = up;
        }
        id
    }
    for &(a, b) in &model.project.joins {
        let (Some(pa), Some(pb)) = (pattern(a), pattern(b)) else { continue };
        if pa == pb {
            let (ta, tb) = (top(&mut head, a), top(&mut head, b));
            head.insert(ta, ta);
            head.insert(tb, ta);
        }
    }
    let mut numbers: HashMap<u64, u32> = HashMap::new();
    for id in head.keys().copied().collect::<Vec<_>>() {
        let piece = top(&mut head, id);
        let next = numbers.len() as u32 + 1;
        out.insert(id, *numbers.entry(piece).or_insert(next));
    }
    out
}

/// The pieces of a model that is cast in one: every element hatched alike is of one piece with the
/// others, whether the file says they are joined or not (an element to its piece, from 1).
pub fn pieces_alike(model: &Model, standard: DrawingStandard) -> std::collections::HashMap<u64, u32> {
    let mut kinds: Vec<Pattern> = Vec::new();
    let mut out = std::collections::HashMap::new();
    for (layer, l) in model.layers.iter().enumerate() {
        for e in &l.elements {
            let pattern = pattern_of(model, layer, Some(e.0), standard);
            let piece = kinds.iter().position(|k| *k == pattern).unwrap_or_else(|| {
                kinds.push(pattern);
                kinds.len() - 1
            });
            out.insert(e.0, piece as u32 + 1);
        }
    }
    out
}

/// The hatch of an element's cut: the cut pattern of its material where the file brought one (a
/// Revit model), else the hatch `standard` gives what it is made of.
pub fn pattern_of(model: &Model, layer: usize, element: Option<u64>, standard: DrawingStandard) -> Pattern {
    // the earth under a cut terrain: the material the site's settings give it
    let terrain = model.layers.get(layer).is_some_and(|l| l.name.contains("Topograph"));
    let earth = model.project.earth.as_ref().filter(|_| terrain).and_then(|e| e.1.as_ref()).and_then(|name| model.project.cut_patterns.get(name));
    if let Some(earth) = earth {
        return earth.clone();
    }
    material_pattern(model, element).unwrap_or_else(|| kind_of(model, layer, element).pattern(standard).into())
}

/// The cut pattern of the first of an element's materials that has one.
fn material_pattern(model: &Model, element: Option<u64>) -> Option<Pattern> {
    let patterns = &model.project.cut_patterns;
    if patterns.is_empty() {
        return None;
    }
    let props = model.element_props(element?);
    let (_, named) = props.iter().find(|(k, _)| k.eq_ignore_ascii_case("materials") || k.eq_ignore_ascii_case("material"))?;
    patterns.get(named.as_str()).or_else(|| named.split(", ").find_map(|name| patterns.get(name))).cloned()
}

/// What an element is made of: its material property, else what its other properties and its
/// layer's name say, else nothing in particular.
pub fn kind_of(model: &Model, layer: usize, element: Option<u64>) -> HatchKind {
    let props = element.map(|id| model.element_props(id)).unwrap_or_default();
    let named = |key: &str| {
        let key = key.to_lowercase();
        key.contains("materia") || key.contains("matéri")
    };
    let material = props.iter().filter(|(k, _)| named(k)).find_map(|(_, v)| kind_in(v));
    let other = || props.iter().filter(|(k, _)| !named(k)).find_map(|(_, v)| kind_in(v));
    let layer = || model.layers.get(layer).and_then(|l| kind_in(&l.name));
    material.or_else(other).or_else(layer).unwrap_or(HatchKind::Generic)
}

/// The hatch a text names (Dutch, English, German, French), if it names a material.
pub fn kind_in(text: &str) -> Option<HatchKind> {
    use HatchKind::*;
    const WORDS: [(HatchKind, &[&str]); 8] = [
        // the layered and the specific before the general: "kalkzandsteen" is not "steen"
        (Insulation, &["isolatie", "insulation", "dämm", "daemm", "isolant", "isolation", "minerale wol", "mineral wool", "mineralwolle", "glaswol", "steenwol", "rockwool", "eps", "xps", "pir"]),
        (SandLime, &["kalkzandsteen", "sand-lime", "sand lime", "kalksandstein", "silico-calcaire", "cellenbeton", "aerated", "porenbeton"]),
        (Gypsum, &["gips", "gypsum", "plasterboard", "plâtre", "platre", "stuc"]),
        (Concrete, &["beton", "béton", "concrete", "kanaalplaat", "hollow-core", "hollow core", "breedplaat", "cement", "screed", "estrich", "chape", "dekvloer"]),
        (Brick, &["metselwerk", "baksteen", "brick", "mauerwerk", "ziegel", "maçonnerie", "maconnerie", "brique", "masonry"]),
        (Timber, &["hout", "timber", "wood", "holz", "bois", "multiplex", "plywood", "osb", "vuren", "grenen", "eiken", "lvl", "clt"]),
        (Steel, &["staal", "steel", "stahl", "acier", "s235", "s355"]),
        (Air, &["spouw", "cavity", "luftschicht", "lame d'air", "luchtlaag"]),
    ];
    let text = text.to_lowercase();
    // short codes count as words only, so "pir" is not found in "inspiration"
    let has = |word: &str| {
        if word.len() > 3 {
            return text.contains(word);
        }
        text.split(|c: char| !c.is_alphanumeric()).any(|part| part == word)
    };
    WORDS.iter().find(|(_, words)| words.iter().any(|w| has(w))).map(|(kind, _)| *kind)
}

/// A hatch as it is drawn: what lies behind its lines, their colour, and the lines themselves as
/// grids of parallel rows. Open BIM Studio's hatches and the cut patterns of a Revit material
/// both come to this.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Pattern {
    /// The colour behind the lines; paper white without one.
    pub fill: Option<[u8; 3]>,
    pub line: [u8; 3],
    /// Filled in the line colour, without lines.
    pub solid: bool,
    pub grids: Vec<Grid>,
    /// What it repeats beside its lines: filled areas and dots, sized in the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spots: Option<Box<Spots>>,
    /// The grids are sized on paper (a drafting pattern), so they grow with the drawing's scale;
    /// else in the model.
    pub on_paper: bool,
    /// Its lines are drawn on drawings at 1 : `from` and larger; 0: at every scale.
    pub from: f64,
    /// What a smaller drawing shows in their place: this colour; none: the paper.
    pub below: Option<[u8; 3]>,
}

/// Parallel rows of a hatch: lines at `angle` (radians, anticlockwise from x), the first through
/// `origin`, each next one `offset` across and `shift` along; `dashes` are the lengths drawn and
/// left open in turn from the row's start (none: a full line). Metres.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Grid {
    pub angle: f64,
    pub origin: [f64; 2],
    pub shift: f64,
    pub offset: f64,
    pub dashes: Vec<f64>,
}

/// What a part of an element is made of (a layer of a modelled wall): its material's name, its
/// hatch kind, and its own hatch where it has one.
#[derive(Debug, Clone, PartialEq)]
pub struct PartMaterial {
    pub name: String,
    pub kind: HatchKind,
    pub pattern: Option<Pattern>,
    /// What a face of it shows where a section or an elevation sees it, if anything.
    pub face: Option<FacePattern>,
}

/// The hatch of a face seen: its lines on the face, and the scale it is drawn from (1 : `from`;
/// 0: on every drawing). A smaller drawing shows the face bare.
#[derive(Debug, Clone, PartialEq)]
pub struct FacePattern {
    pub pattern: SurfacePattern,
    pub from: f64,
}

impl FacePattern {
    /// Whether a drawing at 1 : `scale` draws it.
    pub fn drawn_at(&self, scale: f64) -> bool {
        self.from <= 0.0 || scale <= self.from + 1e-9
    }
}

/// The hatch material `m` of `library` has for a face seen, under the library's chosen hatch
/// standard. None where it names none, and at a level of detail that is an outline alone.
pub fn face_pattern(library: &bim_library::Library, m: &bim_library::Material) -> Option<FacePattern> {
    let own = library.material_hatch(&m.key).filter(|_| library.hatches_cuts())?;
    let Pattern { line, grids, .. } = match own.face_lines {
        Some(lines) => lines.into(),
        None => own.face_hatch()?.into(),
    };
    if grids.is_empty() {
        return None;
    }
    let grids = grids.into_iter().map(|g| PatternGrid { angle: g.angle, origin: g.origin, shift: g.shift, offset: g.offset, dashes: g.dashes }).collect();
    Some(FacePattern { pattern: SurfacePattern { line, grids }, from: own.from })
}

/// The materials of `library` as the parts of a model name them: in the library's order, each
/// with its hatch kind and its own hatch of the hatch catalogue where it has one.
pub fn part_materials(library: &bim_library::Library) -> Vec<PartMaterial> {
    library.materials.iter().map(|m| PartMaterial { name: m.name(bim_library::Lang::En).to_string(), kind: m.hatch, pattern: cut_pattern(library, m), face: face_pattern(library, m) }).collect()
}

/// The hatch of a cut through material `m` of `library` under the library's chosen hatch
/// standard, where that gives it one: lines of its own, a hatch of the catalogue or the standard's
/// pattern for its kind, with the scale it is drawn from and what a smaller drawing shows (the
/// hatch's colour, else the material's; or the paper).
pub fn cut_pattern(library: &bim_library::Library, m: &bim_library::Material) -> Option<Pattern> {
    // at a level of detail of 200 what is cut is an outline alone: the paper, without lines
    if !library.hatches_cuts() {
        return Some(Pattern::default());
    }
    let own = library.material_hatch(&m.key)?;
    let hatch: Pattern = match (own.cut_hatch(), own.lines) {
        (Some(hatch), _) => hatch.into(),
        (None, Some(lines)) => lines.into(),
        (None, None) => library.hatch_standard()?.pattern(m)?.into(),
    };
    let below = match own.below {
        bim_library::Below::Fill => Some(hatch.fill.unwrap_or(m.colour)),
        bim_library::Below::Nothing => None,
    };
    Some(Pattern { from: own.from, below, ..hatch })
}

/// The pattern a cut has by the kind of its material where no material of `library` says more: that
/// of the chosen hatch standard, NEN 47 where it names none.
pub fn by_kind(library: &bim_library::Library) -> DrawingStandard {
    library.hatch_standard().and_then(|s| s.drawing).unwrap_or_default()
}

/// The hatch of a cut face: of its part's material where the face is of a part of an element
/// (the material's own hatch, else the hatch `standard` gives its kind), else [`pattern_of`] its
/// element.
pub fn fill_pattern(model: &Model, fill: &Fill, standard: DrawingStandard) -> Pattern {
    match fill.part.and_then(|part| model.project.part_materials.get(part as usize)) {
        Some(material) => material.pattern.clone().unwrap_or_else(|| material.kind.pattern(standard).into()),
        None => pattern_of(model, fill.layer, fill.element, standard),
    }
}

/// A hatch of the hatch catalogue as a drawing draws it: its lines as rows over its colour, in
/// the model at the scale the catalogue is drawn for, with its filled areas and its dots.
impl From<&bim_library::Hatch> for Pattern {
    fn from(hatch: &bim_library::Hatch) -> Self {
        let grids = hatch.rows().0.into_iter().map(|row| Grid { angle: row.angle, origin: row.origin, shift: row.shift, offset: row.offset, dashes: row.dashes }).collect();
        Pattern { fill: hatch.fill, line: hatch.ink(), grids, spots: hatch.spots().map(Box::new), ..Pattern::default() }
    }
}

/// The cut patterns of the materials of `library` that have a hatch of their own in the hatch
/// catalogue, by the English name an element's `Material` property has.
pub fn library_patterns(library: &bim_library::Library) -> std::collections::HashMap<String, Pattern> {
    library.materials.iter().filter_map(|m| Some((m.name(bim_library::Lang::En).to_string(), cut_pattern(library, m)?))).collect()
}

impl From<HatchPattern> for Pattern {
    fn from(p: HatchPattern) -> Self {
        let grid = |degrees: f64, offset: f64| Grid { angle: degrees.to_radians(), offset, ..Grid::default() };
        let grids = if p.zigzag {
            vec![grid(60.0, INSULATION_SPACING), grid(120.0, INSULATION_SPACING)]
        } else if p.spacing <= 0.0 {
            Vec::new()
        } else if p.crossed {
            vec![grid(p.angle, p.spacing), grid(p.angle + 90.0, p.spacing)]
        } else if p.pair > 0.0 {
            // pairs of lines: the same rows once more, their gap across
            let (sin, cos) = p.angle.to_radians().sin_cos();
            vec![grid(p.angle, p.spacing), Grid { origin: [-sin * p.pair, cos * p.pair], ..grid(p.angle, p.spacing) }]
        } else {
            vec![grid(p.angle, p.spacing)]
        };
        Pattern { fill: Some(p.fill), line: p.line, grids, ..Pattern::default() }
    }
}

/// How a view draws an element otherwise than what it is made of says (a Revit view's filters):
/// what is not given stays as the material has it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    /// Drawn faint (in halftone).
    pub halftone: bool,
    /// The pattern of its cut: its grids and whether they are sized on paper; no grids: solid.
    pub pattern: Option<(Vec<Grid>, bool)>,
    /// The colour of that pattern.
    pub color: Option<[u8; 3]>,
    /// The colour behind the pattern.
    pub behind: Option<[u8; 3]>,
    /// The pattern of its cut is not drawn.
    pub no_pattern: bool,
    /// Nothing is drawn behind the pattern.
    pub no_behind: bool,
    /// The pen of its cut lines, and of its edges beyond the cut.
    pub cut_line: crate::drawing::Ink,
    pub seen_line: crate::drawing::Ink,
    /// The pens (numbers) of those as the file gives them, whose width depends on the view's
    /// scale: read into their inks per view.
    pub pens: [Option<i64>; 2],
    /// The colour of its surfaces as seen (not cut): in a 3D view, where a solid pattern
    /// covers them.
    pub surface: Option<[u8; 3]>,
    /// How transparent its surfaces are, in percent (0: as its material).
    pub transparency: u8,
    /// How much of it a cut shows; none: as the drawing does.
    pub whole: Option<Whole>,
}

impl Look {
    /// Whether it changes anything.
    pub fn is_empty(&self) -> bool {
        *self == Look::default()
    }

    /// `self` where it gives something, else `under` (a filter lower in the view's list).
    pub fn over(self, under: &Look) -> Look {
        Look {
            halftone: self.halftone || under.halftone,
            pattern: self.pattern.or_else(|| under.pattern.clone()),
            color: self.color.or(under.color),
            behind: self.behind.or(under.behind),
            no_pattern: self.no_pattern || under.no_pattern,
            no_behind: self.no_behind || under.no_behind,
            cut_line: ink_over(self.cut_line, under.cut_line),
            seen_line: ink_over(self.seen_line, under.seen_line),
            pens: [self.pens[0].or(under.pens[0]), self.pens[1].or(under.pens[1])],
            surface: self.surface.or(under.surface),
            transparency: if self.transparency > 0 { self.transparency } else { under.transparency },
            whole: self.whole.or(under.whole),
        }
    }

    /// `pattern` as this look draws it.
    pub fn apply(&self, mut pattern: Pattern) -> Pattern {
        if let Some((grids, on_paper)) = &self.pattern {
            pattern.solid = grids.is_empty();
            pattern.grids = grids.clone();
            pattern.spots = None;
            pattern.on_paper = *on_paper;
        }
        if let Some(color) = self.color {
            pattern.line = color;
            for area in pattern.spots.iter_mut().flat_map(|s| &mut s.areas) {
                area.1 = color;
            }
        }
        if let Some(behind) = self.behind {
            pattern.fill = Some(behind);
        }
        if self.no_pattern {
            pattern.solid = false;
            pattern.grids.clear();
            pattern.spots = None;
        }
        if self.no_behind {
            pattern.fill = None;
        }
        pattern
    }
}

/// `ink` where it gives something, else `under`.
fn ink_over(ink: crate::drawing::Ink, under: crate::drawing::Ink) -> crate::drawing::Ink {
    crate::drawing::Ink { color: ink.color.or(under.color), width: ink.width.or(under.width) }
}

impl Pattern {
    /// The pattern as a drawing at 1 : `scale` draws it: itself, or on a drawing smaller than
    /// the scale it is drawn from what it shows below that, without lines.
    pub fn at(self, scale: f64) -> Pattern {
        if self.from <= 0.0 || scale <= self.from + 1e-9 {
            return self;
        }
        Pattern { fill: self.below, solid: false, grids: Vec::new(), spots: None, ..self }
    }

    /// The colours a face takes: behind its lines, and its lines.
    pub fn look(&self) -> ([u8; 3], [u8; 3]) {
        (if self.solid { self.line } else { self.fill.unwrap_or([255; 3]) }, self.line)
    }

    /// How far apart its closest rows are (metres) on a drawing at 1 : `scale`; 0 without lines.
    pub fn apart(&self, scale: f64) -> f64 {
        if self.solid {
            return 0.0;
        }
        let unit = if self.on_paper { scale } else { 1.0 };
        let closest = self.grids.iter().map(|g| g.offset.abs() * unit).filter(|o| *o > 0.0).fold(f64::INFINITY, f64::min);
        if closest.is_finite() { closest } else { 0.0 }
    }
}

/// The lines of `pattern` inside `loops` on a drawing at 1 : `scale`, each with its row, and how
/// far apart its rows came to be: a face that would take more than [`MOST_LINES`] lines gets a
/// coarser hatch, twice as wide each time, until it fits. The dots of a pattern without lines are
/// rows too, each dot of its tile one ([`dots`]).
pub fn rows(loops: &[Vec<[f32; 2]>], pattern: &Pattern, scale: f64) -> (Vec<(i32, Segment)>, f32) {
    if let Some(spots) = pattern.spots.as_ref().filter(|s| !pattern.solid && pattern.grids.is_empty() && !s.dots.is_empty()) {
        return dots(loops, spots);
    }
    if pattern.apart(scale) <= 0.0 {
        return (Vec::new(), 0.0);
    }
    let (lo, hi) = loops.iter().flatten().fold(([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
    let across = f64::from((hi[0] - lo[0]).hypot(hi[1] - lo[1]));
    if !(across > 0.0) {
        return (Vec::new(), 0.0);
    }
    let unit = if pattern.on_paper { scale } else { 1.0 };
    // about how many lines a grid draws across the face
    let lines = |g: &Grid, unit: f64| {
        let rows = across / (g.offset.abs() * unit).max(1e-9);
        let period: f64 = g.dashes.iter().map(|d| d.abs()).sum::<f64>() * unit;
        let pieces = if period > 0.0 { (across / period).max(1.0) * (g.dashes.len() as f64 / 2.0).max(1.0) } else { 1.0 };
        rows * pieces
    };
    let mut coarse = 1.0;
    while pattern.grids.iter().filter(|g| g.offset != 0.0).map(|g| lines(g, unit * coarse)).sum::<f64>() > MOST_LINES {
        coarse *= 2.0;
    }
    let out = pattern.grids.iter().filter(|g| g.offset != 0.0).flat_map(|g| grid_lines(loops, g, unit * coarse)).collect();
    (out, (pattern.apart(scale) * coarse) as f32)
}

/// The tiles of `spots`, by how many steps they are from the first, that may reach the box from
/// `lo` to `hi`.
fn tiles(spots: &Spots, lo: [f64; 2], hi: [f64; 2]) -> impl Iterator<Item = [f64; 2]> + Clone {
    let [a, b] = spots.steps;
    let whole = a[0] * b[1] - a[1] * b[0];
    // a point as steps along the one and the other
    let steps = |p: [f64; 2]| [(p[0] * b[1] - p[1] * b[0]) / whole, (a[0] * p[1] - a[1] * p[0]) / whole];
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]].map(steps);
    let reach = |k: usize| {
        let (from, to) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(from, to), c| (from.min(c[k]), to.max(c[k])));
        from.floor() as i64 - 1..=to.ceil() as i64
    };
    let across = reach(0);
    reach(1).flat_map(move |j| across.clone().map(move |i| [i as f64 * a[0] + j as f64 * b[0], i as f64 * a[1] + j as f64 * b[1]]))
}

/// The corners of what `loops` are within, and its surface.
fn bounds<P: Copy + Into<f64>>(loops: &[Vec<[P; 2]>]) -> Option<([f64; 2], [f64; 2])> {
    let (lo, hi) = loops.iter().flatten().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| {
        let p = p.map(Into::into);
        ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])])
    });
    (lo[0] < hi[0] && lo[1] < hi[1]).then_some((lo, hi))
}

/// The dots of `spots` inside `loops`, each a dash as long as the dot is wide, with its place on
/// the tile as its row, and how far apart they are on average. A face that would take more than
/// [`MOST_LINES`] keeps as many dots of the tile as it can take, spread over them; where that is
/// not one, the tile gets larger, twice each time.
fn dots(loops: &[Vec<[f32; 2]>], spots: &Spots) -> (Vec<(i32, Segment)>, f32) {
    let Some((lo, hi)) = bounds(loops) else { return (Vec::new(), 0.0) };
    if spots.dots.is_empty() || spots.tile() <= 0.0 {
        return (Vec::new(), 0.0);
    }
    // how many dots a tile may have
    let (mut unit, mut most) = (1.0, MOST_LINES * spots.tile() / ((hi[0] - lo[0]) * (hi[1] - lo[1])));
    while most < 1.0 {
        (unit, most) = (unit * 2.0, most * 4.0);
    }
    let keep = (most as usize).min(spots.dots.len());
    let half = spots.width / 2.0;
    let larger = Spots { steps: spots.steps.map(|s| s.map(|v| v * unit)), ..Spots::default() };
    let tiles = tiles(&larger, lo, hi);
    let mut out = Vec::new();
    for k in 0..keep {
        let dot = spots.dots[k * spots.dots.len() / keep];
        for tile in tiles.clone() {
            let p = [dot[0] * unit + tile[0], dot[1] * unit + tile[1]];
            // (whole or not at all: no dot lies over the edge)
            let within = p[0] - half >= lo[0] && p[0] + half <= hi[0] && p[1] >= lo[1] && p[1] <= hi[1];
            let ends = [[(p[0] - half) as f32, p[1] as f32], [(p[0] + half) as f32, p[1] as f32]];
            if within && ends.iter().all(|end| bim_core::predicates::in_loops(loops, *end)) {
                out.push((k as i32, ends));
            }
        }
    }
    (out, (larger.tile() / keep as f64).sqrt() as f32)
}

/// The filled areas of `pattern` inside `loops`, each in its colour: an outline and its holes. A
/// face that would take more than [`MOST_AREAS`] gets them larger, twice each time.
pub fn areas(loops: &[Vec<[f32; 2]>], pattern: &Pattern) -> Vec<([u8; 3], Vec<Vec<[f32; 2]>>)> {
    let Some(spots) = pattern.spots.as_ref().filter(|s| !pattern.solid && !s.areas.is_empty()) else { return Vec::new() };
    let Some((lo, hi)) = bounds(loops) else { return Vec::new() };
    let mut unit = 1.0;
    while (hi[0] - lo[0]) * (hi[1] - lo[1]) / (spots.tile() * unit * unit) * spots.areas.len() as f64 > MOST_AREAS {
        unit *= 2.0;
    }
    let larger = Spots { steps: spots.steps.map(|s| s.map(|v| v * unit)), ..Spots::default() };
    let face: Vec<Vec<[f64; 2]>> = loops.iter().map(|l| l.iter().map(|p| p.map(f64::from)).collect()).collect();
    let sides: Vec<[[f64; 2]; 2]> = face.iter().flat_map(|l| (0..l.len()).map(move |k| [l[k], l[(k + 1) % l.len()]])).collect();
    let mut out = Vec::new();
    for tile in tiles(&larger, lo, hi) {
        for (points, colour) in &spots.areas {
            let area: Vec<[f64; 2]> = points.iter().map(|p| [p[0] * unit + tile[0], p[1] * unit + tile[1]]).collect();
            let Some((from, to)) = bounds(std::slice::from_ref(&area)) else { continue };
            if (0..2).any(|k| to[k] <= lo[k] || from[k] >= hi[k]) {
                continue;
            }
            // where no side of the face comes near, it is in the face whole or not at all
            let near = sides.iter().any(|[a, b]| (0..2).all(|k| a[k].min(b[k]) <= to[k] && a[k].max(b[k]) >= from[k]));
            let shapes = match near {
                true => bim_core::silhouette::shared(&face, std::slice::from_ref(&area)),
                false if bim_core::predicates::in_loops(&face, area[0]) => vec![vec![area]],
                false => continue,
            };
            out.extend(shapes.into_iter().map(|shape| (*colour, shape.into_iter().map(|l| l.into_iter().map(|p| p.map(|v| v as f32)).collect()).collect())));
        }
    }
    out
}

/// The lines of one grid, its sizes times `unit`, inside `loops` by the even-odd rule. Rows count
/// from the drawing's origin, so the hatches of faces side by side run on.
fn grid_lines(loops: &[Vec<[f32; 2]>], grid: &Grid, unit: f64) -> Vec<(i32, Segment)> {
    let (sin, cos) = grid.angle.sin_cos();
    // along the lines and across them
    let turned = |p: [f64; 2]| [p[0] * cos + p[1] * sin, -p[0] * sin + p[1] * cos];
    let back = |q: [f64; 2]| [(q[0] * cos - q[1] * sin) as f32, (q[0] * sin + q[1] * cos) as f32];
    let edges: Vec<[[f64; 2]; 2]> = loops
        .iter()
        .flat_map(|l| (0..l.len()).map(move |k| [l[k], l[(k + 1) % l.len()]]))
        .map(|[a, b]| [turned(a.map(f64::from)), turned(b.map(f64::from))])
        .collect();
    let (low, high) = edges.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
    if !(high > low) {
        return Vec::new();
    }
    let start = turned([grid.origin[0] * unit, grid.origin[1] * unit]);
    let (offset, shift) = (grid.offset * unit, grid.shift * unit);
    let dashes: Vec<f64> = grid.dashes.iter().map(|d| d.abs() * unit).collect();
    let period: f64 = dashes.iter().sum();
    let (a, b) = ((low - start[1]) / offset, (high - start[1]) / offset);
    let (first, last) = (a.min(b).ceil() as i64, a.max(b).floor() as i64);
    let mut out = Vec::new();
    for row in first..=last {
        // half a hair off the row, so a line never runs along an edge or through a corner
        let v = start[1] + row as f64 * offset + offset.abs() * 1e-4;
        let mut crossings: Vec<f64> = edges
            .iter()
            .filter(|[a, b]| (a[1] > v) != (b[1] > v))
            .map(|[a, b]| a[0] + (v - a[1]) / (b[1] - a[1]) * (b[0] - a[0]))
            .collect();
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.chunks_exact(2) {
            let (from, to) = (pair[0], pair[1]);
            if to - from <= 1e-6 {
                continue;
            }
            if period <= 0.0 {
                out.push((row as i32, [back([from, v]), back([to, v])]));
                continue;
            }
            // the dashes of this row, from where it starts
            let zero = start[0] + row as f64 * shift;
            let mut at = zero + ((from - zero) / period).floor() * period;
            while at < to {
                let mut x = at;
                for (k, d) in dashes.iter().enumerate() {
                    if k % 2 == 0 {
                        // a dot is drawn as a dash a hair long
                        let (p, q) = (x.max(from), (x + d.max(period * 1e-3)).min(to));
                        if q > p {
                            out.push((row as i32, [back([p, v]), back([q, v])]));
                        }
                    }
                    x += d;
                }
                at += period;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view's filter changes what it gives of a material's hatch, the filter higher in the
    /// view's list first.
    #[test]
    fn a_look_changes_only_what_it_gives() {
        let brick = Pattern { fill: Some([200, 100, 50]), line: [0; 3], solid: false, from: 0.0, below: None, grids: vec![Grid { angle: 0.785, offset: 0.003, ..Grid::default() }], on_paper: true, spots: None };
        let grey = Look { pattern: Some((Vec::new(), true)), color: Some([192; 3]), ..Look::default() };
        let solid = grey.apply(brick.clone());
        assert!(solid.solid && solid.grids.is_empty());
        assert_eq!(solid.look(), ([192; 3], [192; 3]));
        let bare = Look { no_behind: true, ..Look::default() }.apply(brick.clone());
        assert_eq!((bare.fill, bare.grids.len()), (None, 1));
        assert_eq!(Look::default().apply(brick.clone()), brick);
        // the higher filter's colour, the lower one's pattern and halftone
        let lower = Look { halftone: true, pattern: Some((Vec::new(), true)), color: Some([1; 3]), ..Look::default() };
        let both = Look { color: Some([9; 3]), ..Look::default() }.over(&lower);
        assert_eq!((both.color, both.halftone, both.pattern.is_some()), (Some([9; 3]), true, true));
        assert!(Look::default().is_empty() && !both.is_empty());
        // the pens of its lines: the higher filter's colour, the lower one's width
        let red = crate::drawing::Ink { color: Some([255, 0, 0]), width: None };
        let thick = crate::drawing::Ink { color: Some([0; 3]), width: Some(0.5) };
        let lines = Look { cut_line: red, pens: [None, Some(3)], ..Look::default() }.over(&Look { cut_line: thick, pens: [Some(5), Some(1)], ..Look::default() });
        assert_eq!((lines.cut_line.color, lines.cut_line.width, lines.pens), (Some([255, 0, 0]), Some(0.5), [Some(5), Some(3)]));
        assert_eq!(lines.apply(brick.clone()), brick, "a pen leaves the faces as they are");
    }
    use crate::drawing::{cut_at, section_at, Shown};
    use crate::model::Layer;
    use std::path::PathBuf;

    /// A closed box from (0, 0, 0) to (4, 2, 3).
    fn box_layer(name: &str) -> Layer {
        let positions = vec![0., 0., 0., 4., 0., 0., 4., 2., 0., 0., 2., 0., 0., 0., 3., 4., 0., 3., 4., 2., 3., 0., 2., 3.];
        let indices = vec![0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
        Layer { name: name.into(), color: [0.5; 3], normals: vec![0.0; positions.len()], positions, colors: None, indices, elements: Vec::new(), props: Vec::new(), hidden: false, points: false, lines: Vec::new(), inside: Vec::new(), line_elements: Vec::new(), splats: None, texturing: None }
    }

    fn model(layers: Vec<Layer>) -> Model {
        Model::new(PathBuf::from("test.obj"), "OBJ", layers)
    }

    #[test]
    fn joined_elements_of_one_material_lose_the_line_between_them() {
        // a concrete wall against a concrete beam: two categories, two elements, side by side
        let mut wall = box_layer("Wanden beton");
        wall.elements = vec![(1, 0, 36)];
        let mut beam = box_layer("Balken beton");
        beam.elements = vec![(2, 0, 36)];
        for p in beam.positions.chunks_exact_mut(3) {
            p[0] += 4.0;
        }
        let between = |cut: &Cut| cut.segments.iter().filter(|[a, b]| (a[0] - 4.0).abs() < 1e-3 && (b[0] - 4.0).abs() < 1e-3).map(|[a, b]| (b[1] - a[1]).abs()).sum::<f32>();
        let mut model = model(vec![wall, beam]);
        let mut apart = cut_at(&model, Shown::all(), 1.5);
        hatch(&mut apart, &model, DrawingStandard::Nen47, 100.0);
        assert!(between(&apart) > 1.9, "not joined in the file: the line between them stays ({})", between(&apart));
        model.project.joins.insert((1, 2));
        let mut joined = cut_at(&model, Shown::all(), 1.5);
        hatch(&mut joined, &model, DrawingStandard::Nen47, 100.0);
        assert!(between(&joined) < 1e-3, "joined: the line is gone ({})", between(&joined));
        assert_eq!(joined.fills.iter().map(|f| f.element).collect::<Vec<_>>(), [Some(1), Some(2)], "the elements stay apart");
        // cast in one, it goes without the file saying so
        model.project.joins.clear();
        let mut cast = cut_at(&model, Shown::all(), 1.5);
        hatch(&mut cast, &model, DrawingStandard::Nen47, 100.0);
        cast.join_alike();
        assert!(between(&cast) < 1e-3, "cast in one: the line is gone ({})", between(&cast));
        let pieces = pieces_alike(&model, DrawingStandard::Nen47);
        assert_eq!(pieces[&1], pieces[&2]);
        // of another material the line stays, joined or not
        let mut brick = box_layer("Wanden metselwerk");
        brick.elements = vec![(1, 0, 36)];
        let mut beam = box_layer("Balken beton");
        beam.elements = vec![(2, 0, 36)];
        for p in beam.positions.chunks_exact_mut(3) {
            p[0] += 4.0;
        }
        let mut model = super::tests::model(vec![brick, beam]);
        model.project.joins.insert((1, 2));
        let mut mixed = cut_at(&model, Shown::all(), 1.5);
        hatch(&mut mixed, &model, DrawingStandard::Nen47, 100.0);
        assert!(between(&mixed) > 1.9, "brick against concrete: {}", between(&mixed));
        mixed.join_alike();
        assert!(between(&mixed) > 1.9, "cast in one only what is hatched alike");
        let pieces = pieces_alike(&model, DrawingStandard::Nen47);
        assert_ne!(pieces[&1], pieces[&2]);
    }

    #[test]
    fn drawn_coarse_a_face_of_several_materials_has_the_hatch_of_the_largest() {
        let square = |x: f32, wide: f32, part: u32| Fill { layer: 0, element: Some(7), part: Some(part), loops: vec![vec![[x, 0.0], [x + wide, 0.0], [x + wide, 4.0], [x, 4.0]]], ..Fill::default() };
        // three layers, and an element of its own beside them
        let other = Fill { element: Some(8), part: None, ..square(1.0, 0.1, 0) };
        let cut = Cut { fills: vec![square(0.0, 0.1, 0), square(0.1, 0.214, 1), square(0.314, 0.012, 2), other], ..Cut::default() };
        assert_eq!(main_parts(&cut), [1, 1, 1, 3]);
    }

    #[test]
    fn a_lining_round_a_core_is_not_the_main_part_of_a_column() {
        let square = |half: f32| vec![[-half, -half], [half, -half], [half, half], [-half, half]];
        let part = |part: u32, loops: Vec<Vec<[f32; 2]>>| Fill { layer: 0, element: Some(7), part: Some(part), loops, ..Fill::default() };
        // 12 mm of board round a column of 300 mm
        let cut = Cut { fills: vec![part(0, vec![square(0.162), square(0.15)]), part(1, vec![square(0.15)])], ..Cut::default() };
        assert_eq!(main_parts(&cut), [1, 1]);
    }

    #[test]
    fn an_element_shows_as_much_as_its_own_look_says_whatever_the_drawing_does() {
        let mut model = model(vec![box_layer("Walls")]);
        let material = |name: &str, kind| PartMaterial { name: name.into(), kind, pattern: None, face: None };
        model.project.part_materials = vec![material("Brick", HatchKind::Brick), material("Insulation", HatchKind::Insulation), material("Concrete", HatchKind::Concrete)];
        let square = |x: f32, wide: f32, part: u32, element: u64| Fill { layer: 0, element: Some(element), part: Some(part), loops: vec![vec![[x, 0.0], [x + wide, 0.0], [x + wide, 4.0], [x, 4.0]]], ..Fill::default() };
        // two walls of three layers, apart
        let fills: Vec<Fill> = [(0.0, 7), (9.0, 8)].into_iter().flat_map(|(x, e)| [square(x, 0.1, 0, e), square(x + 0.1, 0.14, 1, e), square(x + 0.24, 0.2, 2, e)]).collect();
        let drawn = |whole: Whole, own: Option<Whole>| {
            let mut cut = Cut { fills: fills.clone(), ..Cut::default() };
            let looks = std::collections::HashMap::from([(8, Look { whole: own, ..Look::default() })]);
            hatch_as(&mut cut, &model, DrawingStandard::Nen47, 20.0, Some(&looks), whole);
            // how many different faces each of the two has
            [7, 8].map(|e| {
                let mut faces: Vec<_> = cut.fills.iter().filter(|f| f.element == Some(e)).map(|f| f.look).collect();
                faces.dedup();
                faces.len()
            })
        };
        assert_eq!((drawn(Whole::Parts, None), drawn(Whole::Main, None), drawn(Whole::Plain, None)), ([3, 3], [1, 1], [1, 1]));
        assert_eq!((drawn(Whole::Parts, Some(Whole::Plain)), drawn(Whole::Plain, Some(Whole::Parts)), drawn(Whole::Main, Some(Whole::Parts))), ([3, 1], [1, 3], [1, 3]));
    }

    #[test]
    fn a_text_names_its_material_in_four_languages() {
        for (text, kind) in [
            ("Metselwerk - rood", HatchKind::Brick),
            ("Kalkzandsteen 100", HatchKind::SandLime),
            ("Concrete, Cast-in-Place gray", HatchKind::Concrete),
            ("Stahlbeton C30/37", HatchKind::Concrete),
            ("Bois lamellé", HatchKind::Timber),
            ("Isolatie PIR 120", HatchKind::Insulation),
            ("Gipsplaat 12,5", HatchKind::Gypsum),
            ("S355", HatchKind::Steel),
        ] {
            assert_eq!(kind_in(text), Some(kind), "{text}");
        }
        assert_eq!(kind_in("Inspiration"), None, "a short code counts as a word only");
        assert_eq!(kind_in("Wanden"), None);
    }

    #[test]
    fn a_cut_box_gives_one_face_hatched_by_its_layers_name() {
        let model = model(vec![box_layer("Metselwerk")]);
        let mut cut = cut_at(&model, Shown::all(), 1.5);
        assert_eq!(cut.fills.len(), 1);
        assert_eq!((cut.fills[0].loops.len(), cut.fills[0].loops[0].len()), (1, 8), "its corners and where the diagonals of its sides cross: {:?}", cut.fills[0].loops);
        hatch(&mut cut, &model, DrawingStandard::Nen47, 100.0);
        let fill = &cut.fills[0];
        assert_eq!(fill.look, Some(([212, 144, 143], [0, 0, 0])), "brick under NEN 47");
        // pairs of 45° lines, a pair every 0.1125, across 4 × 2: the box is (4 + 2) / √2 wide
        // across them
        let across = 6.0 / 2f32.sqrt();
        assert!((fill.rows.len() as f32 - 2.0 * across / 0.1125).abs() <= 2.0, "{} rows", fill.rows.len());
        for (_, [a, b]) in &fill.rows {
            for p in [a, b] {
                assert!(p[0] > -1e-3 && p[0] < 4.001 && p[1] > -1e-3 && p[1] < 2.001, "{p:?} is in the box");
            }
            assert!(((b[1] - a[1]) - (b[0] - a[0])).abs() < 1e-3, "at 45°");
        }
        assert!((fill.spacing() - 0.1125).abs() < 1e-3, "{}", fill.spacing());
        assert_eq!(fill.lines(1.0, 3.0).count(), fill.rows.iter().filter(|(r, _)| r.rem_euclid(3) == 0).count(), "every third row when they stand too close");
        assert_eq!(fill.lines(5.0, 3.0).count(), fill.rows.len());
    }

    #[test]
    fn concrete_is_filled_without_lines_and_a_section_has_its_face_too() {
        let model = model(vec![box_layer("Beton")]);
        let mut cut = section_at(&model, Shown::all(), [-1.0, 1.0], [5.0, 1.0], 1.0);
        hatch(&mut cut, &model, DrawingStandard::Nen47, 100.0);
        assert_eq!(cut.fills.len(), 1);
        assert_eq!(cut.fills[0].look, Some(([192, 192, 192], [192, 192, 192])));
        assert!(cut.fills[0].rows.is_empty());
        hatch(&mut cut, &model, DrawingStandard::Din1356, 100.0);
        assert!(!cut.fills[0].rows.is_empty(), "crossed in DIN 1356");
    }

    #[test]
    fn a_hole_stays_open() {
        // a square ring: 4 × 4 with a 2 × 2 hole
        let outer = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
        let inner = vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]];
        let rows = grid_lines(&[outer, inner], &Grid { offset: 0.5, ..Grid::default() }, 1.0);
        let through: Vec<_> = rows.iter().filter(|(_, [a, _])| (a[1] - 2.0).abs() < 0.01).collect();
        assert_eq!(through.len(), 2, "a line through the hole is two pieces: {through:?}");
        // an island in the hole is hatched again
        let island = vec![[1.8, 1.8], [2.2, 1.8], [2.2, 2.2], [1.8, 2.2]];
        let (ring, hole) = (vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]], vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 3.0]]);
        let with = grid_lines(&[island, hole, ring], &Grid { offset: 0.5, ..Grid::default() }, 1.0);
        assert_eq!(with.iter().filter(|(_, [a, _])| (a[1] - 2.0).abs() < 0.01).count(), 3);
        assert_eq!(with.len(), rows.len() + 1);
        assert!(rows.iter().all(|(_, [a, b])| !(a[1] > 1.01 && a[1] < 2.99 && a[0].min(b[0]) < 2.0 && a[0].max(b[0]) > 2.0)), "none crosses the hole");
    }

    #[test]
    fn a_face_is_cut_back_to_the_crop() {
        let fill = Fill { loops: vec![vec![[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]]], ..Fill::default() };
        assert_eq!(fill.cropped(None).len(), 1);
        let cut = fill.cropped(Some(([1.0, -1.0], [3.0, 1.0])));
        assert_eq!(cut.len(), 1);
        let (lo, hi) = cut[0].iter().fold(([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        assert_eq!((lo, hi), ([1.0, 0.0], [3.0, 1.0]));
        assert!(fill.cropped(Some(([5.0, 5.0], [6.0, 6.0]))).is_empty(), "nothing of it is in the crop");
    }

    /// The surface of filled shapes, without their holes.
    fn surface(shapes: &[([u8; 3], Vec<Vec<[f32; 2]>>)]) -> f64 {
        shapes.iter().map(|(_, loops)| crate::caps::filled_area(&loops.iter().map(|l| l.iter().map(|p| p.map(f64::from)).collect()).collect::<Vec<_>>())).sum()
    }

    #[test]
    fn the_filled_areas_and_the_dots_of_a_hatch_are_drawn_inside_the_face() {
        let of = |key: &str| Pattern::from(bim_library::hatch::hatch(key).unwrap());
        let square = |lo: f32, hi: f32| vec![[lo, lo], [hi, lo], [hi, hi], [lo, hi]];
        // of lead half of every tile is black: half of a ring of 4 by 4 with a hole of 2 by 2
        let ring = [square(0.013, 4.013), square(1.013, 3.013)];
        let lead = areas(&ring, &of("nen47-20"));
        assert!((surface(&lead) - 6.0).abs() < 0.15, "{}", surface(&lead));
        assert!(lead.iter().all(|(colour, loops)| *colour == [0; 3] && loops.iter().flatten().all(|p| p.iter().all(|v| (0.0129..=4.0131).contains(v)))));
        let in_hole = |p: &[f32; 2]| p.iter().all(|v| (1.0131..=3.0129).contains(v));
        assert!(!lead.iter().flat_map(|(_, l)| l.iter().flatten()).any(in_hole));
        // sand has its 531 dots in every tile, none in the hole, thinned out by their own row
        let sand = of("nen47-26");
        let (dots, apart) = rows(&ring, &sand, 50.0);
        let expected = 12.0 / (1.875 * 1.875) * 531.0;
        assert!((dots.len() as f64 - expected).abs() < expected * 0.1, "{} of {expected}", dots.len());
        assert!(!dots.iter().any(|(_, [a, b])| in_hole(a) || in_hole(b)) && (0.05..0.12).contains(&apart), "{apart}");
        assert!(areas(&ring, &sand).is_empty());
        let fill = Fill { rows: dots, apart, ..Fill::default() };
        let half = fill.lines(apart, 2.0 * apart).count();
        assert!((half as f64 / fill.rows.len() as f64 - 0.5).abs() < 0.05, "{half}");
        // a large face has no more than it can take
        let (many, _) = rows(&[square(0.0, 200.0)], &sand, 50.0);
        assert!(many.len() as f64 <= MOST_LINES * 1.1 && many.len() as f64 > MOST_LINES * 0.5, "{}", many.len());
        assert!(areas(&[square(0.0, 200.0)], &of("nen47-20")).len() as f64 <= MOST_AREAS * 1.2);
        // a smaller drawing than they are drawn from has neither, nor has a look without a pattern
        let from = Pattern { from: 50.0, ..of("nen47-28") };
        assert!(from.clone().at(100.0).spots.is_none() && from.clone().at(50.0).spots.is_some());
        assert!(Look { no_pattern: true, ..Look::default() }.apply(from.clone()).spots.is_none());
        assert!(Look { color: Some([9; 3]), ..Look::default() }.apply(from).spots.is_some_and(|s| s.areas.iter().all(|a| a.1 == [9; 3])));
    }

    #[test]
    fn a_chosen_standard_of_another_country_and_an_offices_own_lines_hatch_a_cut() {
        let mut library = bim_library::Library::starter();
        let timber = library.material("timber").unwrap().clone();
        assert_eq!(by_kind(&library), DrawingStandard::Nen47);
        assert!(library.choose_hatch_standard("iso128"));
        assert_eq!(by_kind(&library), DrawingStandard::Iso128);
        let iso = cut_pattern(&library, &timber).unwrap();
        assert_eq!((iso.fill, iso.grids.clone()), { let p = Pattern::from(HatchKind::Timber.pattern(DrawingStandard::Iso128)); (p.fill, p.grids) });
        // the office's own lines come before it, for a cut and for a face seen
        let lines = HatchPattern { fill: [1, 2, 3], line: [4, 5, 6], angle: 30.0, spacing: 0.08, pair: 0.0, crossed: true, zigzag: false };
        library.set_material_hatch("timber", "iso128", Some(bim_library::MaterialHatch { lines: Some(lines), face_lines: Some(lines), from: 20.0, ..Default::default() })).unwrap();
        let own = cut_pattern(&library, &timber).unwrap();
        assert_eq!((own.fill, own.line, own.grids.len(), own.from, own.below), (Some([1, 2, 3]), [4, 5, 6], 2, 20.0, Some([1, 2, 3])));
        assert!(face_pattern(&library, &timber).is_some_and(|f| f.pattern.grids.len() == 2 && f.pattern.line == [4, 5, 6] && !f.drawn_at(50.0)));
    }

    #[test]
    fn an_open_surface_gives_no_face() {
        let mut open = box_layer("Beton");
        open.indices.truncate(30); // one side left out
        let model = model(vec![open]);
        assert!(cut_at(&model, Shown::all(), 1.5).fills.is_empty());
    }
    #[test]
    fn at_a_level_of_detail_of_200_a_cut_is_an_outline_alone() {
        let mut library = bim_library::Library::starter();
        let timber = library.material("timber").unwrap().clone();
        let hatched = cut_pattern(&library, &timber).expect("timber has a hatch of the catalogue");
        assert!(!hatched.grids.is_empty() || hatched.fill.is_some() || hatched.solid);
        library.detail = Some(bim_library::detail::Detail::D200);
        let plain = cut_pattern(&library, &timber).expect("an outline");
        assert_eq!((plain.grids.len(), plain.fill, plain.solid, plain.look().0), (0, None, false, [255; 3]));
        // a material without a hatch of the catalogue is an outline too, not the hatch of its kind
        let generic = library.materials.iter().find(|m| m.sign.is_none()).cloned();
        if let Some(generic) = generic {
            assert!(cut_pattern(&library, &generic).is_some_and(|p| p.grids.is_empty() && p.fill.is_none()));
        }
        library.detail = Some(bim_library::detail::Detail::D500);
        assert_eq!(cut_pattern(&library, &timber), Some(hatched));
    }

}
