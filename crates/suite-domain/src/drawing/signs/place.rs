//! Placing a sign: what a tool puts on a view with its clicks. What is set for the tool (its
//! texts, its widths, its colour) is a sign without a place; the clicks give it one.

use super::*;
use serde_json::json;

/// The signs that can be placed, in the order of their tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SignKind {
    /// A text, with a leader to what it is about.
    Leader,
    Net,
    Slab,
    /// The short mark of a section.
    Section,
    /// The frame round what a detail shows.
    Callout,
    Level,
    /// Bars cut across: in a row at a distance, or one at every click.
    Bars,
    /// A line with a width and dashes of its own.
    Pen,
    /// The toothed line of a cast joint.
    Joint,
    Area,
    /// A cloud round what was changed since the last issue.
    Cloud,
    /// The angle between two lines.
    Angle,
    /// The radius or the diameter of a circle.
    Radius,
    ArcLength,
    /// Where a point is.
    Coordinate,
    /// An arrow down a slope.
    Slope,
    /// A detail that repeats along a line: brickwork, insulation, battens, the ground.
    Repeat,
}

impl SignKind {
    pub const ALL: [SignKind; 17] = [SignKind::Leader, SignKind::Net, SignKind::Slab, SignKind::Section, SignKind::Callout, SignKind::Level, SignKind::Bars, SignKind::Pen, SignKind::Joint, SignKind::Area, SignKind::Cloud, SignKind::Angle, SignKind::Radius, SignKind::ArcLength, SignKind::Coordinate, SignKind::Slope, SignKind::Repeat];

    /// The sign its tool starts with.
    pub fn template(self) -> Value {
        match self {
            SignKind::Leader => json!({"kind": "leader", "text": "", "size": LARGE, "width": 0.13, "head": 1.88, "head_half": 0.39}),
            SignKind::Net => json!({"kind": "net", "text": ["8- 150", "8- 150"], "layers": [1, 2], "diagonal": true}),
            SignKind::Slab => json!({"kind": "slab", "text": ["", ""]}),
            SignKind::Section => json!({"kind": "section", "text": ""}),
            SignKind::Callout => json!({"kind": "callout", "text": ""}),
            SignKind::Level => json!({"kind": "level", "length": 20.0}),
            SignKind::Bars => json!({"kind": "dots", "size": 0.47, "step": 150.0}),
            SignKind::Pen => json!({"kind": "line", "width": 0.25}),
            SignKind::Joint => json!({"kind": "line", "width": 0.18, "teeth": true}),
            SignKind::Area => json!({"kind": "area", "color": [235, 235, 235]}),
            SignKind::Cloud => json!({"kind": "cloud", "width": 0.35, "length": 5.0, "color": [200, 30, 30]}),
            SignKind::Angle => json!({"kind": "angle", "size": 2.5}),
            SignKind::Radius => json!({"kind": "radius", "size": 2.5}),
            SignKind::ArcLength => json!({"kind": "arc-length", "size": 2.5}),
            SignKind::Coordinate => json!({"kind": "coordinate", "size": 2.5}),
            SignKind::Slope => json!({"kind": "slope", "size": 2.5}),
            SignKind::Repeat => json!({"kind": "repeat", "motif": "brick"}),
        }
    }
}

/// How many clicks place `sign`; none when it goes through as many as it is given.
pub fn clicks(sign: &Value) -> Option<usize> {
    match sign["kind"].as_str() {
        Some("net") if sign["diagonal"] == true => Some(3),
        Some("section" | "callout") => Some(2),
        Some("dots") if number(&sign["step"], 0.0) > 0.0 => Some(2),
        Some("dots" | "line" | "area" | "leader" | "cloud" | "repeat") => None,
        Some("angle" | "arc-length") => Some(4),
        Some("radius" | "coordinate" | "slope") => Some(2),
        _ => Some(1),
    }
}

/// How many points `sign` has at least.
pub fn least(sign: &Value) -> usize {
    match sign["kind"].as_str() {
        Some("area" | "cloud") => 3,
        Some("line" | "callout" | "section" | "repeat") => 2,
        Some("net" | "angle" | "arc-length" | "radius" | "coordinate" | "slope") => clicks(sign).unwrap_or(1),
        _ => 1,
    }
}

/// `sign` where `points` were clicked, on a drawing with `mm` metres to a millimetre of paper;
/// `looks`: the way the view it is of looks. With fewer clicks than it takes it is what shows
/// while the pointer looks for the next; none while there is nothing to show.
pub fn placed(sign: &Value, points: &[[f64; 2]], mm: f64, looks: Option<[f64; 2]>) -> Option<Value> {
    let (first, last) = (*points.first()?, *points.last()?);
    if !points.iter().flatten().all(|v| v.is_finite()) || !(mm.is_finite() && mm > 0.0) {
        return None;
    }
    let mut out = sign.clone();
    match sign["kind"].as_str()? {
        "net" => {
            out["at"] = json!(last);
            if sign["diagonal"] == true && points.len() > 1 {
                out["diagonal"] = json!([first, points[1]]);
            } else {
                out.as_object_mut()?.remove("diagonal");
            }
        }
        "section" => {
            let run = (DVec2::from(last) - DVec2::from(first)).try_normalize()?;
            // along the line the two clicks give, and the way the view looks, square to it
            let looks = looks.map_or(run.perp(), DVec2::from);
            out["at"] = json!(first);
            out["way"] = if run.dot(-looks.perp()) < 0.0 { -1 } else { 1 }.into();
            if sign["view"].is_null() {
                out["looks"] = json!(looks.to_array());
            }
        }
        "callout" => {
            (out["from"], out["to"]) = (json!(first), json!(last));
            if points.len() < 2 {
                return None;
            }
        }
        "leader" => {
            let (tip, end) = (DVec2::from(first), DVec2::from(last));
            let size = number(&sign["size"], LARGE);
            out["at"] = json!(last);
            if points.len() > 1 {
                // the text stands past the end of its leader, the way that leads
                let left = end.x < DVec2::from(points[points.len() - 2]).x;
                let aside = DVec2::new(if left { -2.0 } else { 2.0 }, -0.354 * size) * mm;
                out["at"] = json!((end + aside).to_array());
                if left {
                    out["align"] = "right".into();
                }
                let mut line: Vec<[f64; 2]> = points[1..].iter().rev().copied().collect();
                line.push(tip.to_array());
                out["lines"] = json!([line]);
            }
        }
        "dots" => {
            let step = number(&sign["step"], 0.0) / 1000.0;
            out.as_object_mut()?.remove("step");
            let all = if step > 0.0 {
                let (a, b) = (DVec2::from(first), DVec2::from(last));
                let run = (b - a).normalize_or_zero();
                let n = ((a.distance(b) + 1e-6) / step).floor().min(2000.0) as usize;
                (0..=n).map(|k| (a + run * step * k as f64).to_array()).collect()
            } else {
                points.to_vec()
            };
            out["points"] = json!(all);
        }
        "line" | "area" | "cloud" | "repeat" | "angle" | "arc-length" | "radius" | "coordinate" | "slope" => out["points"] = json!(points),
        _ => out["at"] = json!(last),
    }
    Some(out)
}

/// A mark with its name beside it, away from what it marks, where it does not say where that is.
fn named(doc: &Document, sign: Value) -> Value {
    if !matches!(sign["kind"].as_str(), Some("section" | "callout")) || !sign["label"].is_null() {
        return sign;
    }
    let says = said(doc, &sign);
    let wide = em_width(says["text"].as_str().unwrap_or_default(), FAMILY, false, true) * number(&sign["size"], SMALL);
    let shift = if sign["kind"] == "callout" {
        [-wide - 0.6, -3.3]
    } else {
        let looks = point(&says["looks"]).unwrap_or(DVec2::Y);
        let along = if number(&sign["way"], 1.0) < 0.0 { looks.perp() } else { -looks.perp() };
        if along.x.abs() >= along.y.abs() {
            [if along.x > 0.0 { -wide - 1.6 } else { 1.6 }, -0.5]
        } else {
            [-wide - 0.6, if along.y > 0.0 { -3.4 } else { 1.4 }]
        }
    };
    let mut sign = sign;
    sign["label"] = json!(shift.map(|v: f64| (v * 100.0).round() / 100.0));
    sign
}

/// A text with a leader more, beside the ones it has, to be pulled to what it points at.
pub fn led(sign: &Value, mm: f64) -> Option<Value> {
    let at = point(&sign["at"]).filter(|_| sign["kind"] == "leader")?;
    let first = points(&sign["lines"][0]);
    let line = match first[..] {
        [from, .., tip] => vec![from, tip + (tip - from).perp().normalize_or(DVec2::Y) * 6.0 * mm],
        _ => vec![at + DVec2::new(-2.0, 0.354 * number(&sign["size"], LARGE)) * mm, at + DVec2::new(-14.0, -6.0) * mm],
    };
    let mut out = sign.clone();
    if !out["lines"].is_array() {
        out["lines"] = json!([]);
    }
    out["lines"].as_array_mut()?.push(json!(line.iter().map(|p| p.to_array()).collect::<Vec<_>>()));
    Some(out)
}

impl Document {
    /// `sign` as it is on view `path`: what says a height or a slope there knows it stands upright.
    pub fn sign_on(&self, path: &str, mut sign: Value) -> Value {
        if matches!(sign["kind"].as_str(), Some("coordinate" | "slope")) && self.section(path).is_some() {
            sign["upright"] = true.into();
        }
        sign
    }

    /// Puts `sign` on view `path`, over the others; its place among them.
    pub fn add_sign(&mut self, path: &str, sign: Value) -> Option<usize> {
        let mut all = self.view_presentation(path).clone();
        if !all.is_object() {
            all = json!({});
        }
        if !all["signs"].is_array() {
            all["signs"] = json!([]);
        }
        let signs = all["signs"].as_array_mut()?;
        signs.push(named(self, self.sign_on(path, sign)));
        let k = signs.len() - 1;
        self.set_view_presentation(path, all).then_some(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(sign: &Value) -> [f64; 2] {
        point(&sign["at"]).unwrap().to_array()
    }

    #[test]
    fn a_leader_runs_from_its_text_to_the_first_click() {
        let text = json!({"kind": "leader", "text": "net", "size": 2.0});
        let right = placed(&text, &[[0.0, 0.0], [1.0, 1.0], [2.0, 1.0]], 0.05, None).unwrap();
        assert_eq!(right["lines"], json!([[[2.0, 1.0], [1.0, 1.0], [0.0, 0.0]]]));
        assert!((at(&right)[0] - 2.1).abs() < 1e-9 && at(&right)[1] < 1.0 && right["align"].is_null());
        let left = placed(&text, &[[0.0, 0.0], [-1.0, 1.0]], 0.05, None).unwrap();
        assert!((at(&left)[0] + 1.1).abs() < 1e-9 && left["align"] == "right");
        // one click: the text alone
        let alone = placed(&text, &[[3.0, 4.0]], 0.05, None).unwrap();
        assert!(at(&alone) == [3.0, 4.0] && alone["lines"].is_null());
        assert!(placed(&text, &[], 0.05, None).is_none() && placed(&text, &[[f64::NAN, 0.0]], 0.05, None).is_none());
        // a second leader comes beside the first
        let two = led(&right, 0.05).unwrap();
        assert_eq!((two["lines"].as_array().unwrap().len(), &two["lines"][0]), (2, &right["lines"][0]));
        assert_eq!(led(&alone, 0.05).unwrap()["lines"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn bars_stand_at_their_distance_or_where_they_are_clicked() {
        let row = json!({"kind": "dots", "step": 150.0});
        assert_eq!(clicks(&row), Some(2));
        let bars = placed(&row, &[[0.0, 0.0], [0.5, 0.0]], 0.02, None).unwrap();
        assert_eq!(points(&bars["points"]).len(), 4);
        assert!(points(&bars["points"])[3].distance(DVec2::new(0.45, 0.0)) < 1e-9 && bars["step"].is_null());
        let loose = json!({"kind": "dots", "step": 0.0});
        assert_eq!((clicks(&loose), placed(&loose, &[[0.0, 0.0], [0.5, 0.0]], 0.02, None).unwrap()["points"].as_array().unwrap().len()), (None, 2));
    }

    #[test]
    fn a_net_takes_the_corners_of_its_field_and_then_its_place() {
        let net = SignKind::Net.template();
        assert_eq!(clicks(&net), Some(3));
        let on = placed(&net, &[[0.0, 0.0], [4.0, 2.0], [1.0, 1.0]], 0.05, None).unwrap();
        assert!(on["diagonal"] == json!([[0.0, 0.0], [4.0, 2.0]]) && at(&on) == [1.0, 1.0]);
        let mut plain = net.clone();
        plain["diagonal"] = false.into();
        assert_eq!(clicks(&plain), Some(1));
        assert!(placed(&plain, &[[1.0, 1.0]], 0.05, None).unwrap()["diagonal"].is_null());
    }

    #[test]
    fn a_section_mark_runs_where_it_is_clicked_and_looks_as_its_view_does() {
        let mark = SignKind::Section.template();
        // looking up, its line to the right, and to the left
        for (to, way) in [([1.0, 0.0], 1), ([-1.0, 0.0], -1)] {
            assert_eq!(placed(&mark, &[[0.0, 0.0], to], 0.05, Some([0.0, 1.0])).unwrap()["way"], way);
        }
        // of no view: it looks to the left of its line
        let own = placed(&mark, &[[0.0, 0.0], [2.0, 0.0]], 0.05, None).unwrap();
        assert_eq!((own["way"].as_i64(), &own["looks"]), (Some(1), &json!([-0.0, 1.0])));
        assert!(placed(&mark, &[[0.0, 0.0]], 0.05, None).is_none());
    }

    #[test]
    fn a_mark_without_words_is_called_after_its_view() {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).unwrap();
        let mut mark = SignKind::Section.template();
        mark["view"] = plan.clone().into();
        assert_eq!(said(&doc, &mark)["text"].as_str(), doc.view_name(&plan));
        assert!(named(&doc, mark.clone())["label"][0].as_f64().unwrap() < -1.6, "clear of the mark by the width of the name");
        mark["text"] = "A-A".into();
        assert_eq!(said(&doc, &mark)["text"], "A-A");
    }

    #[test]
    fn every_sign_of_the_tools_is_drawn_where_it_is_placed_and_kept_with_its_view() {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).unwrap();
        let points = [[0.0, 0.0], [3.0, 1.0], [2.0, 3.0], [1.0, 2.0]];
        for (n, kind) in SignKind::ALL.into_iter().enumerate() {
            let mut sign = kind.template();
            if matches!(kind, SignKind::Leader | SignKind::Section | SignKind::Callout) {
                sign["text"] = "V001".into();
            }
            let sign = placed(&sign, &points[..clicks(&sign).unwrap_or(4)], 0.05, None).unwrap();
            assert_eq!(doc.add_sign(&plan, sign), Some(n), "{kind:?}");
            assert!(!edit::one(&doc, &doc.view_signs(&plan)[n], 50.0).is_empty(), "{kind:?}");
            assert_eq!(doc.view_signs(&plan)[n]["label"].is_array(), matches!(kind, SignKind::Section | SignKind::Callout));
        }
        assert_eq!(doc.add_sign("no view", json!({})), None);
    }
}
