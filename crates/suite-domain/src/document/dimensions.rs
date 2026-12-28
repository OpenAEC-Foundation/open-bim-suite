use super::*;

/// How far a new dimension's line runs off what it measures (metres on paper).
pub const DIMENSION_OFFSET: f64 = 0.006;

/// How the ends of a dimension line are marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tick {
    /// A diagonal stroke.
    Slash,
    /// A filled arrow head.
    Arrow,
    /// A filled dot.
    #[default]
    Dot,
    /// An open ring.
    Ring,
    /// Nothing.
    None,
}

impl Tick {
    pub const ALL: [Tick; 5] = [Tick::Slash, Tick::Arrow, Tick::Dot, Tick::Ring, Tick::None];

    /// Its name in IFCX (`tick` of a dimension style).
    pub fn key(self) -> &'static str {
        match self {
            Tick::Slash => "slash",
            Tick::Arrow => "arrow",
            Tick::Dot => "dot",
            Tick::Ring => "ring",
            Tick::None => "none",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }
}

/// The unit a dimension's figure is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DimensionUnit {
    #[default]
    Millimetres,
    Centimetres,
    Metres,
}

impl DimensionUnit {
    pub const ALL: [DimensionUnit; 3] = [DimensionUnit::Millimetres, DimensionUnit::Centimetres, DimensionUnit::Metres];

    /// How many of it go in a metre.
    pub fn per_metre(self) -> f64 {
        match self {
            DimensionUnit::Millimetres => 1000.0,
            DimensionUnit::Centimetres => 100.0,
            DimensionUnit::Metres => 1.0,
        }
    }

    /// The decimals a figure in it is usually written with, down to a millimetre.
    pub fn usual_decimals(self) -> u8 {
        match self {
            DimensionUnit::Millimetres => 0,
            DimensionUnit::Centimetres => 1,
            DimensionUnit::Metres => 3,
        }
    }

    /// Its name in IFCX (`unit` of a dimension style).
    pub fn key(self) -> &'static str {
        match self {
            DimensionUnit::Millimetres => "mm",
            DimensionUnit::Centimetres => "cm",
            DimensionUnit::Metres => "m",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.key() == key)
    }
}

/// How dimensions look: a dimension names one of the document's styles. Sizes are on paper
/// (metres); a view's scale makes them that much larger on its drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionStyle {
    pub name: String,
    /// The height of the figure's letters.
    pub size: f64,
    /// Explicit typeface and nominal em size in typographic points on paper.
    pub font_family: Option<Arc<str>>,
    pub font_size_pt: Option<f64>,
    /// Read the figure along its measurement line from the foot or right side of the page.
    pub aligned_text: bool,
    /// Give a chain intervals that add up to its rounded reference stations.
    pub round_stations: bool,
    pub tick: Tick,
    /// Half the length of a slash, the length of an arrow, the diameter of a dot or a ring.
    pub tick_size: f64,
    /// How far an extension line runs past the dimension line.
    pub extension: f64,
    /// How far an extension line starts from the point it measures.
    pub gap: f64,
    /// Extension lines run from what is measured; without them each end has a short stroke of
    /// `extension` to either side of the dimension line.
    pub witness_lines: bool,
    /// How far the dimension line runs on past its ends.
    pub overshoot: f64,
    /// How far the foot of an aligned figure stands off its line.
    pub label_gap: f64,
    /// Nothing of the drawing shows behind the figure.
    pub opaque: bool,
    pub unit: DimensionUnit,
    /// The decimals of the figure, in its unit.
    pub decimals: u8,
}

impl DimensionStyle {
    /// The name of the style every document has.
    pub const STANDARD: &'static str = "Standard";

    /// The style of a dimension that names none.
    pub fn standard() -> Self {
        Self { name: Self::STANDARD.to_string(), size: NOTE_HEIGHT, font_family: None, font_size_pt: None, aligned_text: true, round_stations: false, tick: Tick::default(), tick_size: 0.0012, extension: 0.0015, gap: 0.0015, witness_lines: true, overshoot: 0.0, label_gap: Self::ALIGNED_LABEL_GAP, opaque: false, unit: DimensionUnit::Millimetres, decimals: 0 }
    }

    pub fn paper_font_size(&self) -> f64 {
        self.font_size_pt.map_or(self.size, |pt| pt * 0.0254 / 72.0)
    }

    pub fn label_family(&self) -> Option<Arc<str>> {
        self.font_family.clone().or_else(|| self.font_size_pt.map(|_| Arc::from("Inter")))
    }

    /// A readable baseline in the drawing's y-up coordinate system.
    pub fn label_angle(&self, dx: f64, dy: f64) -> f64 {
        if !self.aligned_text { return 0.0; }
        if dx < 0.0 || (dx == 0.0 && dy < 0.0) {
            (-dy).atan2(-dx)
        } else {
            dy.atan2(dx)
        }
    }

    /// Paper distance of a baseline above an aligned dimension line.
    pub const ALIGNED_LABEL_GAP: f64 = 0.0008;

    /// The figure of a length (metres) in this style; [`EQUAL`] is "EQ".
    pub fn figure(&self, length: f64) -> String {
        if length == EQUAL {
            return "EQ".to_string();
        }
        let decimals = self.decimals.min(6) as usize;
        format!("{:.*}", decimals, length * self.unit.per_metre())
    }

    pub(crate) fn to_ifcx(&self) -> Value {
        let mut value = json!({"name": self.name, "size": self.size, "tick": self.tick.key(), "tick_size": self.tick_size, "extension": self.extension, "gap": self.gap, "unit": self.unit.key(), "decimals": self.decimals});
        if let Some(family) = &self.font_family { value["font_family"] = family.as_ref().into(); }
        if let Some(pt) = self.font_size_pt { value["font_size_pt"] = pt.into(); }
        if self.round_stations || self.name == "3BM ronde stip" { value["round_stations"] = self.round_stations.into(); }
        value["aligned_text"] = self.aligned_text.into();
        // (said only where they differ from what every style did before)
        if !self.witness_lines { value["witness_lines"] = false.into(); }
        if self.overshoot != 0.0 { value["overshoot"] = self.overshoot.into(); }
        if self.label_gap != Self::ALIGNED_LABEL_GAP { value["label_gap"] = self.label_gap.into(); }
        if self.opaque { value["opaque"] = true.into(); }
        value
    }

    /// A style of an IFCX file; a missing or senseless value is the standard style's.
    pub fn from_ifcx(v: &Value) -> Option<Self> {
        let standard = Self::standard();
        let name = v.get("name")?.as_str()?.trim();
        let size = |key: &str, or: f64| v.get(key).and_then(Value::as_f64).filter(|s| s.is_finite() && (0.0..=0.1).contains(s)).unwrap_or(or);
        let office = name == "3BM ronde stip";
        let legacy_size = Some(size("size", standard.size)).filter(|s| *s > 0.0).unwrap_or(standard.size);
        let font_family = v.get("font_family").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
            .or_else(|| office.then_some(crate::typeface::ARIAL_NARROW)).map(Arc::from);
        let font_size_pt = v.get("font_size_pt").and_then(Value::as_f64).filter(|s| s.is_finite() && *s > 0.0 && *s <= 288.0)
            .or_else(|| (office && (legacy_size-standard.size).abs()<1e-12).then_some(6.8));
        (!name.is_empty()).then(|| Self {
            name: name.to_string(),
            size: legacy_size,
            font_family, font_size_pt, aligned_text: v["aligned_text"].as_bool().unwrap_or(true),
            round_stations: v["round_stations"].as_bool().unwrap_or(office),
            tick: v.get("tick").and_then(Value::as_str).and_then(Tick::from_key).unwrap_or_default(),
            tick_size: size("tick_size", standard.tick_size),
            extension: size("extension", standard.extension),
            gap: size("gap", standard.gap),
            witness_lines: v["witness_lines"].as_bool().unwrap_or(true),
            overshoot: size("overshoot", 0.0),
            label_gap: size("label_gap", standard.label_gap),
            opaque: v["opaque"] == true,
            unit: v.get("unit").and_then(Value::as_str).and_then(DimensionUnit::from_key).unwrap_or_default(),
            decimals: v.get("decimals").and_then(Value::as_u64).map_or(0, |d| d.min(6) as u8),
        })
    }
}

/// The dimension styles of a document: the standard one first, always.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct DimensionStyles(pub(super) Vec<DimensionStyle>);

impl Default for DimensionStyles {
    fn default() -> Self {
        Self(vec![DimensionStyle::standard()])
    }
}

/// Where a text stands on its point: its lower left, the middle of its foot, or its lower right;
/// its lines are set the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

impl Align {
    /// Its name in IFCX (`align` of a text).
    pub fn key(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [Align::Left, Align::Center, Align::Right].into_iter().find(|a| a.key() == key)
    }
}

/// A region of a drawing filled in one colour (red, green, blue; black is the ink of the
/// drawing): its outlines, the first its outer one and the others its holes (a floor plan's x, y,
/// a section's u, v; metres).
#[derive(Debug, Clone, PartialEq)]
pub struct Fill {
    pub loops: Vec<Vec<[f64; 2]>>,
    pub color: [u8; 3],
}

impl Fill {
    pub(super) fn to_ifcx(&self) -> Value {
        json!({"loops": self.loops, "color": self.color})
    }

    /// The fills of a view of an IFCX file; one without an outline of three points is left out.
    pub(super) fn from_ifcx(v: Option<&Value>) -> Vec<Fill> {
        let point = |p: &Value| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]).filter(|p| p.iter().all(|x| x.is_finite()));
        let all = v.and_then(Value::as_array).into_iter().flatten();
        all.filter_map(|f| {
            let loops: Vec<Vec<[f64; 2]>> = f.get("loops")?.as_array()?.iter().filter_map(|l| Some(l.as_array()?.iter().filter_map(point).collect::<Vec<_>>())).filter(|l| l.len() >= 3).collect();
            let c = f.get("color")?.as_array()?;
            let color = [u8::try_from(c.first()?.as_u64()?).ok()?, u8::try_from(c.get(1)?.as_u64()?).ok()?, u8::try_from(c.get(2)?.as_u64()?).ok()?];
            (!loops.is_empty()).then_some(Fill { loops, color })
        })
        .collect()
    }
}

/// A dimension on a drawing: the distance between two of its points (a floor plan's x, y in the
/// model's frame, a section's u, v; metres).
#[derive(Debug, Clone, PartialEq)]
pub struct Dimension {
    pub chain: Option<DimensionChain>,
    pub from: [f64; 2],
    pub to: [f64; 2],
    /// Which of the document's dimension styles it has (0: the standard one).
    pub style: usize,
    /// What its ends hold on to, `from` then `to`: an end with an anchor follows its element.
    pub anchors: [Option<Anchor>; 2],
}

/// What stands for the length of a stretch of a dimension that divides equally: its figure is EQ.
pub const EQUAL: f64 = -1.0;

/// What a dimension keeps as it is while the model changes: the elements it holds on to move.
#[derive(Debug, Clone, PartialEq)]
pub enum Keep {
    /// All its stretches as long as each other: what lies between its ends moves.
    Equal,
    /// The stretches it had when it was locked, as the stations its points were at then (metres
    /// along its axis): what one of them holds on to takes the others along.
    Locked(Vec<f64>),
}

impl Keep {
    pub(super) fn to_ifcx(&self) -> Value {
        match self {
            Keep::Equal => json!("equal"),
            Keep::Locked(stations) => json!({ "locked": stations }),
        }
    }

    pub(super) fn from_ifcx(v: &Value) -> Option<Self> {
        if v == "equal" {
            return Some(Keep::Equal);
        }
        let stations = v.get("locked")?.as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<_>>>()?;
        stations.iter().all(|s| s.is_finite()).then_some(Keep::Locked(stations))
    }
}

/// Within this two stretches are as long as each other (metres).
const SAME: f64 = 0.0005;

/// Direction of a continuous dimension and its model references between the ends.
#[derive(Debug, Clone, PartialEq)]
pub struct DimensionChain {
    /// A point on a dimension line placed explicitly in model coordinates.
    pub(super) baseline: Option<[f64; 2]>,
    pub(super) offset: f64,
    pub(super) axis: [f64; 2],
    pub(super) inner: Vec<([f64; 2], Option<Anchor>)>,
    /// How far each figure was moved along the line from the middle of what it measures (metres
    /// on paper, along the axis); one that is lacking was not.
    pub(super) shifts: Vec<f64>,
    /// What it keeps as it is; none: it only measures.
    pub(super) keep: Option<Keep>,
    /// The rule of a drawing set that placed it; none: the user did.
    pub(super) rule: Option<RuleMark>,
}

/// Which rule of a drawing set placed a dimension or a level mark, and of what.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RuleMark {
    /// The key of the rule.
    pub rule: String,
    /// The id of the element it is of.
    pub element: u64,
    /// Which of the dimensions the rule gives that element.
    pub place: usize,
    /// The user changed it (its line, its points or its figures): the rules leave it as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_hand: bool,
}

/// How a dimension of a rule that the user took off is written among what was dismissed.
pub(super) fn dismissed(rule: &str, place: usize) -> String {
    format!("#{rule}/{place}")
}

/// What an end of a dimension holds on to: a point of a modelled element (a wall's start or end,
/// a slab's corner, an object's place: the element's points as edit mode has them), and how far
/// from that point the end lies. For an element with a direction (a wall, a beam) the offset is
/// along it and to its left, so the end turns with the element; else along x and y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    /// The id of the modelled element.
    pub element: u64,
    pub point: usize,
    pub offset: [f64; 2],
    /// The element is gone: the end stays where it was, and the dimension is marked.
    pub lost: bool,
    /// Which face of a wall the end lies on: 1 its left one, -1 its right one (from its start to
    /// its end), 0 where it was clicked. A face follows the wall's thickness.
    pub side: i8,
    /// `element` is the place of a grid line in the project's list, not an element: the end lies
    /// on that line, `offset[0]` along it from its start and `offset[1]` square to it.
    pub grid: bool,
}

impl Anchor {
    pub(super) fn to_ifcx(self) -> Value {
        let mut v = json!([self.element, self.point, self.offset[0], self.offset[1]]);
        if self.side != 0 || self.grid {
            let list = v.as_array_mut().expect("an array");
            list.push(self.side.into());
            list.push(u8::from(self.grid).into());
        }
        v
    }

    pub(super) fn from_ifcx(v: &Value) -> Option<Self> {
        Some(Self { element: v.get(0)?.as_u64()?, point: v.get(1)?.as_u64()? as usize, offset: [v.get(2)?.as_f64()?, v.get(3)?.as_f64()?], lost: false,
            side: v.get(4).and_then(Value::as_i64).map_or(0, |s| s.signum() as i8), grid: v.get(5).and_then(Value::as_u64) == Some(1) })
    }
}

impl Dimension {
    pub fn references(&self) -> impl Iterator<Item = ([f64; 2], Option<Anchor>)> + '_ {
        std::iter::once((self.from, self.anchors[0]))
            .chain(self.chain.iter().flat_map(|c| c.inner.iter().copied()))
            .chain(std::iter::once((self.to, self.anchors[1])))
    }

    pub fn interval_value(&self, from: [f64; 2], to: [f64; 2], style: &DimensionStyle) -> f64 {
        if self.keep() == Some(&Keep::Equal) && self.divides_equally() {
            return EQUAL;
        }
        let Some(chain) = self.chain.as_ref().filter(|_| style.round_stations) else {
            return (to[0]-from[0]).hypot(to[1]-from[1]);
        };
        let precision = style.unit.per_metre() * 10.0_f64.powi(i32::from(style.decimals.min(6)));
        let station = |q: [f64; 2]| ((q[0]*chain.axis[0] + q[1]*chain.axis[1]) * precision).round_ties_even();
        (station(to)-station(from)).abs() / precision
    }

    /// What it keeps as it is while the model changes.
    pub fn keep(&self) -> Option<&Keep> {
        self.chain.as_ref()?.keep.as_ref()
    }

    /// Its points along its axis, from the origin of the drawing (metres).
    fn stations(&self) -> Vec<f64> {
        let u = self.axis();
        self.references().map(|(q, _)| q[0] * u[0] + q[1] * u[1]).collect()
    }

    /// All its stretches as long as each other from now on, or no longer. False when there is
    /// but one.
    pub fn divide_equally(&mut self, on: bool) -> bool {
        if self.references().count() < 3 {
            return false;
        }
        self.set_keep(on.then_some(Keep::Equal));
        true
    }

    /// Its stretches stay as they are from now on, or no longer.
    pub fn lock(&mut self, on: bool) {
        let keep = on.then(|| Keep::Locked(self.stations()));
        self.set_keep(keep);
    }

    fn set_keep(&mut self, keep: Option<Keep>) {
        if self.from == self.to || self.keep() == keep.as_ref() {
            return;
        }
        let axis = self.axis();
        self.chain.get_or_insert_with(|| DimensionChain { baseline: None, offset: 0.006, axis, inner: Vec::new(), shifts: Vec::new(), keep: None, rule: None }).keep = keep;
        self.touch();
    }

    /// A locked one is locked as it lies now.
    pub fn lock_again(&mut self) {
        if matches!(self.keep(), Some(Keep::Locked(_))) {
            let now = Some(Keep::Locked(self.stations()));
            if let Some(chain) = &mut self.chain {
                chain.keep = now;
            }
        }
    }

    /// A locked one of a single stretch is locked at `length`, its point `end` (0 or 1) further.
    pub fn lock_length(&mut self, end: usize, length: f64) {
        let grow = length - self.length();
        if let Some(Keep::Locked(stations)) = self.chain.as_mut().and_then(|c| c.keep.as_mut()) {
            if let Some(s) = stations.get_mut(end) {
                *s += if end == 0 { -grow } else { grow };
            }
        }
    }

    /// Whether its stretches are as long as each other.
    pub fn divides_equally(&self) -> bool {
        let s = self.stations();
        let one = (s[s.len() - 1] - s[0]) / (s.len() - 1) as f64;
        s.windows(2).all(|w| (w[1] - w[0] - one).abs() < SAME)
    }

    /// Whether it cannot keep what it is to keep: what it holds on to does not move so.
    pub fn broken(&self) -> bool {
        match self.keep() {
            None => false,
            Some(Keep::Equal) => !self.divides_equally(),
            Some(Keep::Locked(then)) => {
                let now = self.stations();
                now.len() != then.len() || now.windows(2).zip(then.windows(2)).any(|(n, t)| ((n[1] - n[0]) - (t[1] - t[0])).abs() >= SAME)
            }
        }
    }

    /// How far each of its points has to go along its axis for it to keep what it is to keep
    /// (metres); those that stay are left out. `fixed` says which points cannot move.
    pub fn kept_moves(&self, fixed: &dyn Fn(usize) -> bool) -> Vec<(usize, f64)> {
        const STILL: f64 = 1e-6;
        let now = self.stations();
        let last = now.len() - 1;
        let go: Vec<(usize, f64)> = match self.keep() {
            Some(Keep::Equal) => (1..last).map(|i| (i, now[0] + (now[last] - now[0]) * i as f64 / last as f64 - now[i])).collect(),
            Some(Keep::Locked(then)) if then.len() == now.len() => {
                let went = |i: &usize| (now[*i] - then[*i]).abs() > STILL;
                let all = || 0..now.len();
                // what cannot move holds the others; else what moved takes them along
                let Some(by) = all().find(|i| fixed(*i) && went(i)).or_else(|| all().find(|i| fixed(*i))).or_else(|| all().find(went)) else { return Vec::new() };
                all().filter(|i| *i != by).map(|i| (i, then[i] + now[by] - then[by] - now[i])).collect()
            }
            _ => return Vec::new(),
        };
        go.into_iter().filter(|(i, d)| d.abs() > STILL && !fixed(*i)).collect()
    }

    /// How far figure `index` was moved along its line (metres on paper).
    pub fn figure_shift(&self, index: usize) -> f64 {
        self.chain.as_ref().and_then(|c| c.shifts.get(index)).copied().unwrap_or(0.0)
    }

    /// Moves figure `index` to `shift` along its line from the middle of what it measures
    /// (metres on paper); false where there is no such figure.
    pub fn set_figure_shift(&mut self, index: usize, shift: f64) -> bool {
        let figures = self.references().count() - 1;
        if index >= figures || !shift.is_finite() || self.from == self.to { return false; }
        let axis = self.axis();
        let chain = self.chain.get_or_insert_with(|| DimensionChain { baseline: None, offset: DIMENSION_OFFSET, axis, inner: Vec::new(), shifts: Vec::new(), keep: None, rule: None });
        chain.shifts.resize(figures, 0.0);
        chain.shifts[index] = shift;
        if chain.shifts.iter().all(|s| *s == 0.0) { chain.shifts.clear(); }
        self.touch();
        true
    }

    /// Moves each figure too wide for what it measures, on paper at 1 : `scale`, off to the side
    /// with the most room beside it: past the end of the line, or over a neighbour that has it.
    /// A neighbour it would run into moves up. One that has no room on either side stays, and so
    /// does one moved before.
    pub fn spread_figures(&mut self, style: &DimensionStyle, scale: f64) {
        // the least a figure stands off what is beside it (metres on paper)
        const ROOM: f64 = 0.0006;
        // and off another figure: nearer than about a digit they read as one
        const APART: f64 = 0.0016;
        let points: Vec<[f64; 2]> = self.references().map(|(q, _)| q).collect();
        let wide = |figure: &str| style.label_family().map_or(figure.chars().count() as f64 * 0.6, |family| crate::signs::em_width(figure, &family, false, false)) * style.paper_font_size();
        // of each figure what it measures and how wide it is, both on paper
        let on: Vec<(f64, f64)> = points.windows(2).map(|w| {
            ((self.station(w[1]) - self.station(w[0])).abs() / scale, wide(&style.figure(self.interval_value(w[0], w[1], style))))
        }).collect();
        let fits = |(run, width): (f64, f64)| width + 2.0 * ROOM <= run;
        // what is left beside the figure of a neighbour, to either side of it
        let mut left: Vec<[f64; 2]> = on.iter().map(|&(run, width)| [(run - width) / 2.0 - ROOM; 2]).collect();
        for (i, &(run, width)) in on.iter().enumerate() {
            if fits((run, width)) || self.figure_shift(i) != 0.0 { continue; }
            // the room over the neighbour on a side, and how much more there is when it moves up
            let over = |k: Option<usize>, near: usize| match k {
                None => (f64::INFINITY, 0.0),
                Some(k) if !fits(on[k]) => (0.0, 0.0),
                Some(k) => (left[k][near], if self.figure_shift(k) == 0.0 { left[k][1 - near].max(0.0) } else { 0.0 }),
            };
            let (first, next) = (i.checked_sub(1), (i + 1 < on.len()).then_some(i + 1));
            let (before, after) = (over(first, 1), over(next, 0));
            let back = before.0 > after.0 || (before.0 == after.0 && before.1 > after.1);
            let (room, more) = if back { before } else { after };
            if room + more < width + APART { continue; }
            if let Some(k) = if back { first } else { next } {
                let near = usize::from(back);
                let up = (width + APART - room).max(0.0);
                if up > 0.0 {
                    self.set_figure_shift(k, if back { -up } else { up });
                    left[k][1 - near] -= up;
                }
                left[k][near] = 0.0;
            }
            self.set_figure_shift(i, (run / 2.0 + ROOM + width / 2.0) * if back { -1.0 } else { 1.0 });
        }
    }

    /// How far on paper (metres) its line runs off its first point, to the left of the way it runs.
    pub fn paper_offset(&self) -> f64 { self.chain.as_ref().map_or(DIMENSION_OFFSET, |c| c.offset) }

    /// Whether its line still runs where a new one's does: nobody moved it.
    pub fn stands_as_made(&self) -> bool {
        self.paper_offset() == DIMENSION_OFFSET && self.chain.as_ref().and_then(|c| c.baseline).is_none_or(|b| self.references().any(|(q, _)| q == b))
    }

    /// Lets its line run `offset` off its points on paper.
    pub fn set_paper_offset(&mut self, offset: f64) {
        let axis = self.axis();
        self.chain.get_or_insert_with(|| DimensionChain { baseline: None, offset, axis, inner: Vec::new(), shifts: Vec::new(), keep: None, rule: None }).offset = offset;
    }

    /// Shift the line normal to its axis while retaining its witnesses and anchors.
    pub fn shift_baseline(&mut self, delta: [f64; 2]) {
        if self.from == self.to || !delta.iter().all(|v| v.is_finite()) { return; }
        let axis = self.axis();
        let chain = self.chain.get_or_insert_with(|| DimensionChain { baseline: None, offset: DIMENSION_OFFSET, axis, inner: Vec::new(), shifts: Vec::new(), keep: None, rule: None });
        let p = chain.baseline.unwrap_or(self.from);
        chain.baseline = Some([p[0]+delta[0], p[1]+delta[1]]);
        self.touch();
    }

    /// It holds on to nothing any more and is of no rule: it measures the points it is at.
    pub fn let_go(&mut self) {
        self.anchors = [None, None];
        if let Some(chain) = &mut self.chain {
            chain.inner.iter_mut().for_each(|(_, anchor)| *anchor = None);
            (chain.keep, chain.rule) = (None, None);
        }
    }

    /// The rule that placed it, if one did.
    pub fn rule(&self) -> Option<&RuleMark> {
        self.chain.as_ref()?.rule.as_ref()
    }

    /// Changed by the user: from now on the rules of a drawing set leave it as it is.
    fn touch(&mut self) {
        if let Some(mark) = self.chain.as_mut().and_then(|c| c.rule.as_mut()) {
            mark.by_hand = true;
        }
    }

    /// Whether it holds on to the model: an end or a point between lies on an element or a grid
    /// line that is there. Such a dimension follows the model; a loose one stands where it was put.
    pub fn holds_on(&self) -> bool {
        self.references().any(|(_, a)| a.is_some_and(|a| !a.lost))
    }

    /// Moves it whole: a loose one with the points it measures. One that holds on to the model
    /// keeps those where the model has them, and its line moves.
    pub fn shift(&mut self, delta: [f64; 2]) {
        if self.holds_on() {
            return self.shift_baseline(delta);
        }
        if !delta.iter().all(|v| v.is_finite()) { return; }
        let add = |q: &mut [f64; 2]| *q = [q[0] + delta[0], q[1] + delta[1]];
        add(&mut self.from);
        add(&mut self.to);
        if let Some(chain) = &mut self.chain {
            chain.baseline.iter_mut().for_each(add);
            chain.inner.iter_mut().for_each(|(q, _)| add(q));
        }
    }

    /// It with reference `index` at `at`, holding on to `anchor`: its line and the way it measures
    /// stay. `None` when that point would measure nothing: it lies on another one's station.
    pub fn with_reference(&self, index: usize, at: [f64; 2], anchor: Option<Anchor>) -> Option<Dimension> {
        let mut refs = self.references().collect::<Vec<_>>();
        if index >= refs.len() || !at.iter().all(|v| v.is_finite()) || self.from == self.to {
            return None;
        }
        let pos = self.station(at);
        if refs.iter().enumerate().any(|(i, (q, _))| i != index && (self.station(*q) - pos).abs() < 0.001) {
            return None;
        }
        refs[index] = (at, anchor);
        refs.sort_by(|a, b| self.station(a.0).total_cmp(&self.station(b.0)));
        // its line stays where it is, whichever point moves
        let mut moved = self.clone();
        moved.shift_baseline([0.0, 0.0]);
        moved.set_references(&refs, self.axis());
        moved.lock_again();
        Some(moved)
    }

    pub fn measured_ends(&self) -> [[f64; 2]; 2] {
        [self.project(self.from), self.project(self.to)]
    }

    fn project(&self, q: [f64; 2]) -> [f64; 2] {
        let Some(c) = &self.chain else { return q };
        let origin = c.baseline.unwrap_or(self.from);
        // Preserve exact stations when projecting onto horizontal or vertical measurement lines.
        if c.axis[1] == 0.0 { return [q[0], origin[1]]; }
        if c.axis[0] == 0.0 { return [origin[0], q[1]]; }
        let t = (q[0]-origin[0])*c.axis[0] + (q[1]-origin[1])*c.axis[1];
        [origin[0]+t*c.axis[0], origin[1]+t*c.axis[1]]
    }

    /// The way it measures: a unit vector.
    pub fn axis(&self) -> [f64; 2] {
        self.chain.as_ref().map_or_else(|| {
            let length = self.length();
            [(self.to[0] - self.from[0]) / length, (self.to[1] - self.from[1]) / length]
        }, |c| c.axis)
    }

    fn station(&self, q: [f64; 2]) -> f64 {
        let u = self.axis();
        (q[0] - self.from[0]) * u[0] + (q[1] - self.from[1]) * u[1]
    }

    /// Actual references and their perpendicular projections onto the measurement axis.
    pub fn intervals(&self) -> impl Iterator<Item = ([[f64; 2]; 2], [[f64; 2]; 2])> + '_ {
        self.references().zip(self.references().skip(1)).map(|((a, _), (b, _))| {
            let actual = [a, b];
            let projected = actual.map(|q| self.project(q));
            (actual, projected)
        })
    }

    pub fn reference_mut(&mut self, index: usize) -> Option<(&mut [f64; 2], &mut Option<Anchor>)> {
        let count = self.chain.as_ref().map_or(0, |c| c.inner.len());
        if index == 0 { return Some((&mut self.from, &mut self.anchors[0])); }
        if index == count + 1 { return Some((&mut self.to, &mut self.anchors[1])); }
        let (at, anchor) = self.chain.as_mut()?.inner.get_mut(index - 1)?;
        Some((at, anchor))
    }

    pub fn order_references(&mut self) {
        let Some(chain) = &self.chain else { return };
        // (a locked one goes back to the order it was locked in)
        if matches!(chain.keep, Some(Keep::Locked(_))) { return; }
        let axis = chain.axis;
        let mut refs = self.references().collect::<Vec<_>>();
        refs.sort_by(|a,b| self.station(a.0).total_cmp(&self.station(b.0)));
        self.set_references(&refs, axis);
    }

    pub(super) fn set_references(&mut self, refs: &[([f64; 2], Option<Anchor>)], axis: [f64; 2]) {
        let baseline = self.chain.as_ref().and_then(|c| c.baseline)
            .or_else(|| (refs.len() > 2).then_some(self.from));
        (self.from, self.anchors[0]) = refs[0];
        (self.to, self.anchors[1]) = refs[refs.len() - 1];
        let offset = self.paper_offset();
        // the figures stay where they were put as long as they measure the same stretches
        let shifts = self.chain.as_mut().map(|c| std::mem::take(&mut c.shifts)).filter(|s| s.len() < refs.len()).unwrap_or_default();
        let rule = self.chain.as_mut().and_then(|c| c.rule.take());
        let mut keep = self.chain.as_mut().and_then(|c| c.keep.take());
        match &mut keep {
            Some(Keep::Equal) if refs.len() < 3 => keep = None,
            // a point more or less: locked as it lies now
            Some(Keep::Locked(then)) if then.len() != refs.len() => *then = refs.iter().map(|(q, _)| q[0] * axis[0] + q[1] * axis[1]).collect(),
            _ => {}
        }
        let end = self.to;
        let off_axis = ((end[0]-self.from[0])*axis[1] - (end[1]-self.from[1])*axis[0]).abs() > 1e-9;
        self.chain = (refs.len() > 2 || offset != DIMENSION_OFFSET || off_axis || baseline.is_some() || !shifts.is_empty() || keep.is_some() || rule.is_some()).then(|| DimensionChain { axis, offset, baseline, inner: refs[1..refs.len() - 1].to_vec(), shifts, keep, rule });
    }

    /// The dimension of a section as it is when the section looks the other way: its points
    /// mirrored in u about the middle of a line `length` long. The result is the mirror image of
    /// what it was, line and all.
    pub fn mirror_u(&mut self, length: f64) {
        let m = |q: [f64; 2]| [length - q[0], q[1]];
        let mut refs: Vec<_> = self.references().map(|(q, a)| (m(q), a)).collect();
        refs.reverse();
        let axis = self.axis();
        if let Some(c) = &mut self.chain {
            c.baseline = c.baseline.map(m);
        }
        self.set_references(&refs, [axis[0], -axis[1]]);
        self.lock_again();
    }

    /// Its length (metres).
    pub fn length(&self) -> f64 {
        if self.chain.is_some() { self.station(self.to).abs() }
        else { (self.to[0] - self.from[0]).hypot(self.to[1] - self.from[1]) }
    }
}

impl PlanView {
    /// Recover explicit reference points and measurement-line positions from a view that
    /// also supplies ordinary two-point dimensions for readers without continuous dimensions.
    pub(super) fn adopt_dimension_chains(&mut self) {
        let Some(records) = self.presentation["dimensionChains"].as_array() else { return };
        let mut replacements = std::collections::BTreeMap::new();
        let mut witnesses = Vec::new();
        for record in records {
            let Some(first) = record["firstDimension"].as_u64().and_then(|v| usize::try_from(v).ok()) else { continue };
            let Some(count) = record["segments"].as_u64().and_then(|v| usize::try_from(v).ok()) else { continue };
            let Some(end) = first.checked_add(count) else { continue };
            let Some(segments) = self.dimensions.get(first..end).filter(|s| !s.is_empty()) else { continue };
            let Some(axis @ 0..=1) = record["axis"].as_u64().map(|v| v as usize) else { continue };
            let Some(offset) = record["offset"].as_f64().filter(|v| v.is_finite()) else { continue };
            let Some(points) = record["references"].as_array().and_then(|rs| {
                rs.iter().map(|r| serde_json::from_value::<[f64; 2]>(r.clone()).ok()).collect::<Option<Vec<_>>>()
            }).filter(|p| p.len() == count + 1) else { continue };
            let cross = 1-axis;
            let mut u = [0.,0.];
            u[axis] = (points[count][axis]-points[0][axis]).signum();
            let station_matches = |a: f64,b: f64| (a-b).abs() < 1e-7;
            if !segments.iter().zip(points.windows(2)).all(|(d,w)| {
                d.chain.is_none() && d.style == segments[0].style && (w[1][axis]-w[0][axis])*u[axis] >= 0.001
                    && station_matches(d.from[axis],w[0][axis]) && station_matches(d.to[axis],w[1][axis])
                    && station_matches(d.from[cross],offset) && station_matches(d.to[cross],offset)
            }) { continue; }
            if replacements.range(..end).next_back().is_some_and(|(_, (prev_end,_))| *prev_end > first) { continue; }
            let mut baseline = points[0];
            baseline[cross] = offset;
            let mut refs = Vec::new();
            for (i,q) in points.iter().copied().enumerate() {
                let mut anchor = if i == count { segments[count-1].anchors[1] } else { segments[i].anchors[0] };
                // A fallback anchor belongs to the stored endpoint; an actual reference can
                // reuse it only when it names that same physical point.
                if !station_matches(q[cross], offset) { anchor = None; }
                refs.push((q,anchor));
            }
            let mut d = segments[0].clone();
            d.chain = Some(DimensionChain { axis: u, baseline: Some(baseline), offset: 0., inner: Vec::new(), shifts: Vec::new(), keep: None, rule: None });
            d.set_references(&refs,u);
            witnesses.extend(points.iter().map(|q| (axis,*q,offset)));
            replacements.insert(first,(end,d));
        }
        if replacements.is_empty() { return; }
        let raw = std::mem::take(&mut self.dimensions);
        let mut skip = 0;
        for (i,d) in raw.into_iter().enumerate() {
            if i < skip { continue; }
            if let Some((end,chain)) = replacements.remove(&i) {
                self.dimensions.push(chain);
                skip = end;
            } else { self.dimensions.push(d); }
        }
        // An ungrouped, unstyled perpendicular crossing the very same tick on the
        // reference's side is fallback witness ink. Leave shape and pen index ranges intact.
        if self.shapes.is_empty() && self.presentation["pens"].is_null() {
            self.lines.retain(|[a,b]| {
                // A centreline through a measured point (e.g. the head of a nearby
                // pile) belongs to the drawing, even when another row crosses it.
                let middle = [(a[0]+b[0])/2., (a[1]+b[1])/2.];
                if witnesses.iter().any(|(_,q,_)| (middle[0]-q[0]).hypot(middle[1]-q[1]) < 1e-7) { return true; }
                !witnesses.iter().any(|&(axis,q,offset)| {
                let cross = 1-axis;
                let side = (q[cross]-offset).signum();
                let along = |p: [f64;2]| (p[cross]-offset)*side;
                (a[axis]-q[axis]).abs() < 1e-7 && (b[axis]-q[axis]).abs() < 1e-7
                    && along(*a).min(along(*b)) < 0. && along(*a).max(along(*b)) > 0.
                    && along(*a).max(along(*b)) < (q[cross]-offset).abs()
                })
            });
        }
        if let Some(obj) = self.presentation.as_object_mut() { obj.remove("dimensionChains"); }
    }
}

/// Adjacent legacy segments form one axis only when they touch, point in the same
/// direction and use the same style and shared object reference.
pub(super) fn join_legacy_dimensions(dimensions: Vec<Dimension>) -> Vec<Dimension> {
    let mut out: Vec<Dimension> = Vec::new();
    for next in dimensions {
        let prev = out.last_mut();
        if let Some(d) = prev.filter(|d| d.to == next.from && d.style == next.style
                && d.anchors[1] == next.anchors[0] && next.chain.is_none()) {
            let axis = d.axis();
            let u = next.axis();
            if axis[0] * u[0] + axis[1] * u[1] > 0.999999999999 {
                let mut refs = d.references().collect::<Vec<_>>();
                refs.push((next.to, next.anchors[1]));
                d.set_references(&refs, axis);
                continue;
            }
        }
        out.push(next);
    }
    out
}

impl Document {
    /// The dimensions and the crop of a view (floor plan, section or elevation).
    pub fn view_marks(&self, path: &str) -> Option<(&[Dimension], Option<([f64; 2], [f64; 2])>)> {
        if let Some(p) = self.plan(path) {
            return Some((&p.dimensions, p.crop));
        }
        self.section(path).map(|s| (&s.dimensions[..], s.crop))
    }

    /// The dimensions a view draws: all it has, or none where it leaves them out.
    pub fn view_dimensions(&self, path: &str) -> &[Dimension] {
        let written = crate::drawing::view_look::writes(self.view_presentation(path), "dimensions");
        self.view_marks(path).filter(|_| written).map_or(&[], |(dimensions, _)| dimensions)
    }

    /// The dimensions and crop of a view, to change.
    pub(super) fn marks_mut(&mut self, path: &str) -> Option<(&mut Vec<Dimension>, &mut Option<([f64; 2], [f64; 2])>)> {
        if let Some(p) = self.plans.iter_mut().find(|p| p.path == path) {
            return Some((&mut p.dimensions, &mut p.crop));
        }
        self.sections.iter_mut().find(|s| s.path == path).map(|s| (&mut s.dimensions, &mut s.crop))
    }

    /// Adds a dimension between two points to a view's drawing; two points less than a
    /// millimetre apart, or not finite, measure nothing.
    pub fn add_dimension(&mut self, view: &str, from: [f64; 2], to: [f64; 2]) -> bool {
        let dimension = Dimension { from, to, style: 0, anchors: [None, None], chain: None };
        if !(from.iter().chain(&to).all(|v| v.is_finite()) && dimension.length() >= 0.001) {
            return false;
        }
        let Some((dimensions, _)) = self.marks_mut(view) else { return false };
        dimensions.push(dimension);
        true
    }

    /// Adds a dimension that measures level or plumb, whichever its two points lie further
    /// apart in: its line runs along x or along y through `from`, and what it says is how far the
    /// points are apart that way, not the slanting distance between them. False where
    /// [`add_dimension`](Self::add_dimension) would be, or the points are not apart that way.
    pub fn add_linear_dimension(&mut self, view: &str, from: [f64; 2], to: [f64; 2]) -> bool {
        let (dx, dy) = ((to[0] - from[0]).abs(), (to[1] - from[1]).abs());
        if !(dx.is_finite() && dy.is_finite()) || dx.max(dy) < 0.001 {
            return false;
        }
        // (the axis points from the first point to the second, so its stations rise)
        let axis = if dx >= dy { [(to[0] - from[0]).signum(), 0.0] } else { [0.0, (to[1] - from[1]).signum()] };
        // points that lie level or plumb already measure the same along their own line: such a
        // dimension is the plain one, as a file gives it back
        let chain = (dx.min(dy) > 1e-9).then(|| DimensionChain { baseline: None, offset: DIMENSION_OFFSET, axis, inner: Vec::new(), shifts: Vec::new(), keep: None, rule: None });
        let dimension = Dimension { from, to, style: 0, anchors: [None, None], chain };
        let Some((dimensions, _)) = self.marks_mut(view) else { return false };
        dimensions.push(dimension);
        true
    }

    /// Adds an ordered chain, with one measured interval per pair of adjacent references.
    pub fn add_dimension_chain(&mut self, view: &str, points: &[[f64; 2]]) -> bool {
        let (Some(&from), Some(&to)) = (points.first(), points.last()) else { return false };
        if points.len() < 2 || points.iter().flatten().any(|x| !x.is_finite()) { return false; }
        let mut d = Dimension { from, to, style: 0, anchors: [None, None], chain: None };
        if d.length() < 0.001 || points.windows(2).any(|p| d.station(p[1]) - d.station(p[0]) < 0.001) { return false; }
        let refs = points.iter().map(|&q| (q, None)).collect::<Vec<_>>();
        d.set_references(&refs, d.axis());
        let Some((dims, _)) = self.marks_mut(view) else { return false };
        dims.push(d);
        true
    }

    pub fn insert_dimension_reference(&mut self, view: &str, index: usize, at: [f64; 2], anchor: Option<Anchor>) -> bool {
        let Some(d) = self.dimension_mut(view, index) else { return false };
        let pos = d.station(at);
        if !pos.is_finite() || d.references().any(|(q, _)| (d.station(q) - pos).abs() < 0.001) { return false; }
        let mut refs = d.references().collect::<Vec<_>>();
        refs.push((at, anchor));
        refs.sort_by(|a,b| d.station(a.0).total_cmp(&d.station(b.0)));
        d.set_references(&refs, d.axis());
        d.touch();
        true
    }

    /// An independent overall dimension of the two outside references, one row further out.
    pub fn add_dimension_chain_total(&mut self, view: &str, index: usize) -> bool {
        let scale = self.view_scale(view).unwrap_or(SHEET_SCALE);
        let Some((dims,_)) = self.marks_mut(view) else { return false };
        let Some(d) = dims.get(index) else { return false };
        if d.references().count() < 3 { return false; }
        let axis = d.axis();
        let line = d.measured_ends()[0];
        let normal = [-axis[1],axis[0]];
        let end = [(d.from[0]+d.to[0])/2., (d.from[1]+d.to[1])/2.];
        let signed = (line[0]-end[0])*normal[0] + (line[1]-end[1])*normal[1] + d.paper_offset()*scale;
        let offset = d.paper_offset() + if signed < 0. { -0.008 } else { 0.008 };
        if dims.iter().any(|other| other.from == d.from && other.to == d.to && other.paper_offset() == offset) {
            return false;
        }
        let total = Dimension { from: d.from, to: d.to, style: d.style, anchors: d.anchors,
            chain: Some(DimensionChain { axis, baseline: d.chain.as_ref().and_then(|c| c.baseline), offset, inner: Vec::new(), shifts: Vec::new(), keep: None, rule: None }) };
        dims.push(total);
        true
    }

    /// Reference `reference` of a dimension goes to `at` and holds on to `anchor` there (see
    /// [`Dimension::with_reference`]).
    pub fn move_dimension_reference(&mut self, view: &str, index: usize, reference: usize, at: [f64; 2], anchor: Option<Anchor>) -> bool {
        let Some(d) = self.dimension_mut(view, index) else { return false };
        let Some(moved) = d.with_reference(reference, at, anchor) else { return false };
        *d = moved;
        true
    }

    pub fn remove_dimension_reference(&mut self, view: &str, index: usize, reference: usize) -> bool {
        let Some(d) = self.dimension_mut(view, index) else { return false };
        let mut refs = d.references().collect::<Vec<_>>();
        if refs.len() <= 2 || reference >= refs.len() { return false; }
        refs.remove(reference);
        d.set_references(&refs, d.axis());
        d.touch();
        true
    }

    /// The document's dimension styles, the standard one first.
    pub fn dimension_styles(&self) -> &[DimensionStyle] {
        &self.dimension_styles.0
    }

    /// The style a dimension names (the standard one when there is none such).
    pub fn dimension_style(&self, index: usize) -> &DimensionStyle {
        self.dimension_styles.0.get(index).unwrap_or(&self.dimension_styles.0[0])
    }

    /// Takes a style: in place of the one of its name, else as a new one. Gives its place.
    pub fn set_dimension_style(&mut self, style: DimensionStyle) -> usize {
        match self.dimension_styles.0.iter().position(|s| s.name == style.name) {
            Some(k) => {
                self.dimension_styles.0[k] = style;
                k
            }
            None => {
                self.dimension_styles.0.push(style);
                self.dimension_styles.0.len() - 1
            }
        }
    }

    /// Changes a style where it is; false when there is none such.
    pub fn edit_dimension_style(&mut self, index: usize, edit: impl FnOnce(&mut DimensionStyle)) -> bool {
        let Some(style) = self.dimension_styles.0.get_mut(index) else { return false };
        let name = style.name.clone();
        edit(style);
        style.name = name;
        true
    }

    /// Renames a style; its dimensions keep it. False for the standard one, and for a name that
    /// is empty or taken.
    pub fn rename_dimension_style(&mut self, index: usize, name: &str) -> bool {
        let name = name.trim();
        let styles = &mut self.dimension_styles.0;
        if index == 0 || index >= styles.len() || name.is_empty() || styles.iter().any(|s| s.name == name) {
            return false;
        }
        styles[index].name = name.to_string();
        true
    }

    /// Gives a view's dimension another of the document's styles.
    pub fn set_dimension_style_of(&mut self, view: &str, index: usize, style: usize) -> bool {
        if style >= self.dimension_styles.0.len() {
            return false;
        }
        let Some(d) = self.marks_mut(view).and_then(|(d, _)| d.get_mut(index)) else { return false };
        d.style = style;
        true
    }

    /// Puts a view's dimension on the other side of what it measures: its line stands to the
    /// left of from → to, so the two swap.
    pub fn flip_dimension(&mut self, view: &str, index: usize) -> bool {
        let Some(d) = self.marks_mut(view).and_then(|(d, _)| d.get_mut(index)) else { return false };
        std::mem::swap(&mut d.from, &mut d.to);
        d.anchors.swap(0, 1);
        if let Some(c) = &mut d.chain {
            c.inner.reverse();
            if let Some(b) = &mut c.baseline {
                let n = [-c.axis[1], c.axis[0]];
                let middle = [(d.from[0]+d.to[0])/2., (d.from[1]+d.to[1])/2.];
                let distance = (b[0]-middle[0])*n[0] + (b[1]-middle[1])*n[1];
                *b = [b[0]-2.*distance*n[0], b[1]-2.*distance*n[1]];
            }
            c.axis = c.axis.map(|x| -x);
        }
        true
    }

    /// Turns dimension `index` of a view by `angle` (radians, anticlockwise), its points put through
    /// `onto`. Its ends let go of what they held on to: they are no longer there.
    pub fn turn_dimension(&mut self, view: &str, index: usize, angle: f64, onto: &dyn Fn([f64; 2]) -> [f64; 2]) {
        let Some(d) = self.dimension_mut(view, index) else { return };
        let (sin, cos) = angle.sin_cos();
        (d.from, d.to, d.anchors) = (onto(d.from), onto(d.to), [None; 2]);
        if let Some(c) = &mut d.chain {
            c.axis = [c.axis[0] * cos - c.axis[1] * sin, c.axis[0] * sin + c.axis[1] * cos];
            c.baseline = c.baseline.map(onto);
            c.inner.iter_mut().for_each(|(q, anchor)| (*q, *anchor) = (onto(*q), None));
        }
    }

    /// Dimension `index` of a view, to change.
    pub fn dimension_mut(&mut self, view: &str, index: usize) -> Option<&mut Dimension> {
        self.marks_mut(view)?.0.get_mut(index)
    }

    /// Removes a dimension of a view.
    pub fn remove_dimension(&mut self, view: &str, index: usize) -> bool {
        let Some((dimensions, _)) = self.marks_mut(view) else { return false };
        if index >= dimensions.len() {
            return false;
        }
        let gone = dimensions.remove(index);
        // one a rule placed stays off: the next application does not bring it back
        if let Some(mark) = gone.rule() {
            let mut annotation = self.view_annotation(view);
            annotation.dismissed.push((mark.element, dismissed(&mark.rule, mark.place)));
            self.set_view_annotation(view, &annotation);
        }
        true
    }

    /// Gives `view` the dimension a rule of a drawing set asks for (its key, the
    /// element and which of that element's it is) over `points`, its line `offset` from them
    /// (metres on paper). One that is there is made anew where it differs, unless the user changed
    /// it; one the user took off stays off. Whether it was added.
    pub fn place_rule_dimension(&mut self, view: &str, (rule, element, place): (&str, u64, usize), points: &[([f64; 2], Option<Anchor>)], offset: f64) -> bool {
        let (Some(&(from, _)), Some(&(to, _))) = (points.first(), points.last()) else { return false };
        let run = (to[0] - from[0]).hypot(to[1] - from[1]);
        if points.len() < 2 || !(run >= 0.001) || !offset.is_finite() {
            return false;
        }
        let axis = [(to[0] - from[0]) / run, (to[1] - from[1]) / run];
        let mark = RuleMark { rule: rule.to_string(), element, place, by_hand: false };
        let mut d = Dimension { from, to, style: 0, anchors: [None, None], chain: Some(DimensionChain { baseline: None, offset, axis, inner: Vec::new(), shifts: Vec::new(), keep: None, rule: Some(mark) }) };
        d.set_references(points, axis);
        if points.windows(2).any(|p| d.station(p[1].0) - d.station(p[0].0) < 0.0005) {
            return false;
        }
        let off = self.view_annotation(view).dismissed.iter().any(|(e, what)| *e == element && *what == dismissed(rule, place));
        let Some((dimensions, _)) = self.marks_mut(view) else { return false };
        let there = dimensions.iter_mut().find(|d| d.rule().is_some_and(|m| m.rule == rule && m.element == element && m.place == place));
        match there {
            Some(old) => {
                if old.rule().is_some_and(|m| !m.by_hand) {
                    d.style = old.style;
                    if *old != d {
                        *old = d;
                    }
                }
                false
            }
            None if off => false,
            None => {
                dimensions.push(d);
                true
            }
        }
    }

    /// Takes the dimensions off `view` that a rule placed and none of `wanted` (rule,
    /// element, which of them) is, except those the user changed; how many.
    pub fn keep_rule_dimensions(&mut self, view: &str, wanted: &[(String, u64, usize)]) -> usize {
        let Some((dimensions, _)) = self.marks_mut(view) else { return 0 };
        let before = dimensions.len();
        dimensions.retain(|d| d.rule().is_none_or(|m| m.by_hand || wanted.iter().any(|(rule, element, place)| *rule == m.rule && *element == m.element && *place == m.place)));
        before - dimensions.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dimension(anchor: Option<Anchor>) -> Dimension {
        Dimension { chain: None, from: [0.0, 0.0], to: [4.0, 0.0], style: 0, anchors: [anchor, None] }
    }

    fn anchor(lost: bool) -> Option<Anchor> {
        Some(Anchor { element: 1, point: 0, offset: [0.0; 2], lost, side: 0, grid: false })
    }

    #[test]
    fn a_loose_dimension_moves_whole_and_one_that_holds_on_moves_its_line() {
        for loose in [None, anchor(true)] {
            let mut d = dimension(loose);
            assert!(!d.holds_on());
            d.shift([1.0, 2.0]);
            assert_eq!((d.from, d.to), ([1.0, 2.0], [5.0, 2.0]));
            assert_eq!(d.measured_ends(), [[1.0, 2.0], [5.0, 2.0]]);
            // with its line put elsewhere, that goes along too
            d.shift_baseline([0.0, 1.0]);
            d.shift([1.0, 1.0]);
            assert_eq!((d.from, d.measured_ends()), ([2.0, 3.0], [[2.0, 4.0], [6.0, 4.0]]));
        }
        let mut d = dimension(anchor(false));
        assert!(d.holds_on());
        d.shift([1.0, 2.0]);
        assert_eq!((d.from, d.to), ([0.0, 0.0], [4.0, 0.0]), "the points measured stay on the model");
        assert_eq!(d.measured_ends(), [[0.0, 2.0], [4.0, 2.0]]);
    }

    /// A dimension along x over points at these stations.
    fn over(stations: &[f64]) -> Dimension {
        let refs: Vec<_> = stations.iter().map(|x| ([*x, 0.0], None)).collect();
        let mut d = Dimension { from: refs[0].0, to: refs[refs.len() - 1].0, style: 0, anchors: [None, None], chain: None };
        d.set_references(&refs, [1.0, 0.0]);
        d
    }

    #[test]
    fn a_dimension_that_divides_equally_says_so_and_how_far_its_points_go() {
        let style = DimensionStyle::standard();
        let mut d = over(&[0.0, 1.0, 6.0]);
        assert!(!over(&[0.0, 1.0]).divide_equally(true), "one stretch has no equal");
        assert!(d.divide_equally(true) && d.broken());
        // not equal yet: it says what it measures
        assert_eq!(d.interval_value([0.0, 0.0], [1.0, 0.0], &style), 1.0);
        assert_eq!(d.kept_moves(&|_| false), [(1, 2.0)]);
        assert!(d.kept_moves(&|i| i == 1).is_empty());
        let mut d = over(&[0.0, 3.0, 6.0]);
        d.divide_equally(true);
        assert_eq!(style.figure(d.interval_value([0.0, 0.0], [3.0, 0.0], &style)), "EQ");
        assert!(!d.broken() && d.kept_moves(&|_| false).is_empty());
        // with one point left out there is nothing to divide
        d.set_references(&[([0.0, 0.0], None), ([6.0, 0.0], None)], [1.0, 0.0]);
        assert_eq!(d.keep(), None);
    }

    #[test]
    fn a_locked_dimension_takes_its_points_along_with_the_one_that_moved() {
        let mut d = over(&[0.0, 1.0, 6.0]);
        d.lock(true);
        assert!(!d.broken() && d.kept_moves(&|_| false).is_empty());
        *d.reference_mut(2).unwrap().0 = [7.0, 0.0];
        assert!(d.broken());
        assert_eq!(d.kept_moves(&|_| false), [(0, 1.0), (1, 1.0)]);
        // what cannot move brings the one that did back
        assert_eq!(d.kept_moves(&|i| i == 0), [(2, -1.0)]);
        d.lock_again();
        assert!(!d.broken());
        // and it comes back so from a file
        for keep in [Keep::Equal, d.keep().unwrap().clone()] {
            assert_eq!(Keep::from_ifcx(&keep.to_ifcx()), Some(keep));
        }
        d.lock(false);
        assert_eq!(d.keep(), None);
    }

    #[test]
    fn a_figure_too_wide_for_what_it_measures_stands_beside_it() {
        let style = DimensionStyle::standard();
        let made = |stations: &[f64]| {
            let mut doc = Document::default();
            doc.add_level("Ground floor", 0.0).unwrap();
            let level = doc.levels()[0].path.clone();
            let plan = doc.add_plan(&level).unwrap();
            assert!(doc.add_dimension_chain(&plan, &stations.iter().map(|x| [*x, 0.0]).collect::<Vec<_>>()));
            let mut d = doc.dimension_mut(&plan, 0).unwrap().clone();
            d.spread_figures(&style, 100.0);
            (0..stations.len() - 1).map(|i| (d.figure_shift(i) * 1e6).round() / 1000.0).collect::<Vec<_>>()
        };
        // 300 of 3 mm on paper, 4.5 wide: each over the long piece on its own side
        assert_eq!(made(&[0.0, 5.0, 5.3, 5.6, 10.0]), [0.0, -4.35, 4.35, 0.0]);
        // past the ends of the line
        assert_eq!(made(&[0.0, 0.3, 5.0, 5.3]), [-4.35, 0.0, 4.35]);
        // alone; and with room enough nothing moves
        assert_eq!(made(&[0.0, 0.3]), [4.35]);
        assert_eq!(made(&[0.0, 1.2, 2.4]), [0.0, 0.0]);
        // 16 mm for 1600, 6 wide, has 5 left on either side: it moves up to stand 1.6 off the 200
        assert_eq!(made(&[0.0, 1.6, 1.8, 3.4]), [0.0, 3.85, 1.7]);
        // 10 mm for 1000 has no room for both
        assert_eq!(made(&[0.0, 1.0, 1.2, 2.2]), [0.0; 3]);
        // between two others as narrow it stays
        assert_eq!(made(&[0.0, 0.3, 0.6, 0.9]), [-4.35, 0.0, 4.35]);
    }

    #[test]
    fn a_point_of_a_dimension_moves_and_its_line_stays() {
        let mut d = dimension(None);
        d.shift_baseline([0.0, 1.0]);
        // either end, off the line: it still measures along the line
        let last = d.with_reference(1, [6.0, -0.5], anchor(false)).unwrap();
        assert_eq!((last.length(), last.measured_ends()), (6.0, [[0.0, 1.0], [6.0, 1.0]]));
        assert!(last.anchors[1].is_some());
        let first = dimension(None).with_reference(0, [1.0, 3.0], None).unwrap();
        assert_eq!((first.length(), first.measured_ends()), (3.0, [[1.0, 0.0], [4.0, 0.0]]));
        // past the other end they change places; on it there is nothing to measure
        let past = d.with_reference(0, [7.0, 0.0], None).unwrap();
        assert_eq!((past.from, past.to), ([4.0, 0.0], [7.0, 0.0]));
        assert!(d.with_reference(0, [4.0, 2.0], None).is_none());
        assert!(d.with_reference(2, [5.0, 2.0], None).is_none());
    }
}
