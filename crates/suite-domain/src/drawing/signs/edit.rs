//! The signs of a view one by one: which of them lies under the pointer, how one is moved,
//! reshaped, worded or removed. A sign is changed where it is kept, in the view's own
//! presentation: the model and the other views stay as they are.

use super::*;
use bim_core::predicates::{even_odd, to_segment};

/// Something of a sign that is typed in the right pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// One of its texts: a row of a text, or what a net says one way and the other.
    Text(usize),
    Name,
    /// The width of its lines, in millimetres of paper.
    Width,
    /// The height of its text or the size of its spots, in millimetres of paper.
    Size,
    /// Its dashes and gaps, in millimetres of paper.
    Dashes,
    /// How long its line is, in millimetres of paper.
    Length,
    Colour,
    /// The hatch of the catalogue an area is drawn with, by its key.
    Hatch,
    /// The view it is of, by its path.
    View,
    /// How many nets lie one way (0) and the other (1).
    Layers(usize),
    /// How far apart the bars of a row are, in millimetres of the model.
    Step,
    /// What repeats along a line, by its key, and how deep that is, in millimetres of the model.
    Motif,
    Depth,
    /// How long the point of a leader's arrow is and how wide, in millimetres of paper.
    Head,
    HeadWidth,
    /// Where its name stands beside it: to the right and up, in millimetres of paper.
    NameRight,
    NameUp,
    /// How a text is turned, in degrees anticlockwise.
    Turn,
    /// Something that is on or off.
    Switch(Switch),
}

/// What of a sign is on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    Bold,
    Italic,
    /// A text in a box.
    Frame,
    /// A bar cut across drawn as a ring.
    Hollow,
    /// A net with the diagonal of its field.
    Diagonal,
    /// The mark of a section that looks the other way.
    Flipped,
    /// A circle measured across, not from its centre.
    Diameter,
    /// What repeats along a line lies to its right.
    OtherSide,
}

/// The places of a sign on the drawing, in a fixed order; with the one it stands on where `own`.
fn places(sign: &mut Value, own: bool) -> Vec<&mut Value> {
    let mut out = Vec::new();
    for (key, v) in sign.as_object_mut().into_iter().flatten() {
        match key.as_str() {
            "at" if own => out.push(v),
            "from" | "to" => out.push(v),
            "points" | "diagonal" => out.extend(v.as_array_mut().into_iter().flatten()),
            "lines" => out.extend(v.as_array_mut().into_iter().flatten().filter_map(Value::as_array_mut).flatten()),
            _ => {}
        }
    }
    out.retain(|p| point(p).is_some());
    out
}

/// A sign with every place of it where `onto` takes it; as it was when that is nowhere.
pub fn mapped(sign: &Value, onto: &dyn Fn([f64; 2]) -> [f64; 2]) -> Value {
    let mut out = sign.clone();
    for place in places(&mut out, true) {
        let Some(q) = point(place).map(|q| onto(q.to_array())) else { continue };
        if !q.iter().all(|v| v.is_finite()) {
            return sign.clone();
        }
        *place = serde_json::json!(q);
    }
    out
}

/// A sign taken `by` along with the pointer: a text leaves the points of its leaders where they
/// are, for those say what it is about.
pub fn carried(sign: &Value, by: [f64; 2]) -> Value {
    let add = |q: [f64; 2]| [q[0] + by[0], q[1] + by[1]];
    let mut out = mapped(sign, &add);
    if sign["kind"] == "leader" && number(&sign["head"], 1.8) > 0.0 {
        for (k, line) in sign["lines"].as_array().into_iter().flatten().enumerate() {
            if let Some((last, tip)) = line.as_array().and_then(|l| (l.len() > 1).then(|| (l.len() - 1, l[l.len() - 1].clone()))) {
                out["lines"][k][last] = tip;
            }
        }
    }
    out
}

/// The points of a sign that can be taken hold of.
pub fn grips(sign: &Value) -> Vec<[f64; 2]> {
    places(&mut sign.clone(), false).into_iter().filter_map(|p| point(p)).map(|p| p.to_array()).collect()
}

/// A sign with grip `k` moved `by`.
pub fn reshaped(sign: &Value, k: usize, by: [f64; 2]) -> Value {
    let mut out = sign.clone();
    if let Some((place, q)) = places(&mut out, false).into_iter().nth(k).and_then(|p| point(p).map(|q| (p, q + DVec2::from(by)))) {
        if q.is_finite() {
            *place = serde_json::json!(q.to_array());
        }
    }
    out
}

/// How far `q` is from what `ops` draw, when that is within `reach` (metres of the drawing).
/// Within a text it is on it; within a large area it is as far as `reach`, so that what is drawn
/// over the area goes before it.
pub fn distance(ops: &[Op], q: [f64; 2], reach: f64) -> Option<f64> {
    let q = DVec2::from(q);
    ops.iter()
        .filter_map(|op| match op {
            Op::Line(a, b, ..) => Some(to_segment(q, *a, *b)),
            Op::Area(points, _) => {
                let round: Vec<DVec2> = points.iter().map(|p| DVec2::from(*p)).collect();
                let (lo, hi) = round.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
                if even_odd(points, q) {
                    return Some(if (hi - lo).max_element() <= 6.0 * reach { 0.0 } else { reach });
                }
                round.iter().zip(round.iter().cycle().skip(1)).map(|(a, b)| to_segment(q, *a, *b)).min_by(f64::total_cmp)
            }
            Op::Text(t) => {
                let wide = em_width(&t.text, t.family.as_deref().unwrap_or(FAMILY), t.bold, t.italic) * t.height;
                let left = match t.align {
                    Align::Left => 0.0,
                    Align::Center => -wide / 2.0,
                    Align::Right => -wide,
                };
                let at = DVec2::from_angle(-t.angle).rotate(q - DVec2::from(t.at));
                let off = DVec2::new((left - at.x).max(at.x - left - wide).max(0.0), (-0.25 * t.height - at.y).max(at.y - t.height).max(0.0));
                Some(off.length())
            }
            Op::Mask(_) => None,
        })
        .filter(|d| *d <= reach)
        .min_by(f64::total_cmp)
}

/// `ops` as something picked shows: in `ink`, its lines heavier.
pub fn lit(ops: &[Op], ink: [u8; 3]) -> Vec<Op> {
    let mut out = ops.to_vec();
    for op in &mut out {
        match op {
            Op::Line(_, _, width, colour) => (*width, *colour) = (*width * 1.8, ink),
            Op::Area(_, colour) => *colour = ink,
            Op::Text(t) => t.color = Some(ink),
            Op::Mask(_) => {}
        }
    }
    out
}

/// A sign that says by itself what it takes from the view it is of.
pub fn resolved(doc: &Document, sign: &Value) -> Value {
    said(doc, sign).into_owned()
}

/// What one sign draws at 1 to `scale`.
pub fn one(doc: &Document, sign: &Value, scale: f64) -> Vec<Op> {
    let mut d = Draw { mm: scale / 1000.0, ops: Vec::new() };
    if d.mm.is_finite() && d.mm > 0.0 {
        sign_of(&mut d, &said(doc, sign));
    }
    d.ops
}

/// What can be typed of a sign.
pub fn fields(sign: &Value) -> Vec<Field> {
    use Field::*;
    let placing = sign["at"].is_null() && sign["points"].is_null() && sign["from"].is_null();
    match sign["kind"].as_str() {
        Some("net") => {
            let mut all = vec![Text(0), Text(1), Layers(0), Layers(1)];
            all.extend(placing.then_some(Switch(self::Switch::Diagonal)));
            all
        }
        Some("slab") => vec![Text(0), Text(1)],
        // (a row more than it has, to go on in)
        Some("leader") => (0..=sign["text"].as_str().unwrap_or_default().lines().count()).map(Text).chain([Size, Width, Head, HeadWidth, Colour, Switch(self::Switch::Bold), Switch(self::Switch::Italic), Switch(self::Switch::Frame)]).collect(),
        Some("section") => {
            let mut all = vec![View, Text(0), Length];
            if !placing {
                all.extend([NameRight, NameUp]);
                // (one of a view looks as that does)
                all.extend(sign["view"].is_null().then_some(Switch(self::Switch::Flipped)));
            }
            all
        }
        Some("callout") if placing => vec![View, Text(0)],
        Some("callout") => vec![View, Text(0), NameRight, NameUp],
        Some("level") => vec![Text(0), Name, Length],
        Some("line") => vec![Width, Dashes, Colour],
        Some("dots") if placing => vec![Step, Size, Colour, Switch(self::Switch::Hollow)],
        Some("dots") => vec![Size, Colour, Switch(self::Switch::Hollow)],
        Some("area") => vec![Hatch, Colour],
        Some("repeat") => vec![Motif, Depth, Step, Width, Colour, Switch(self::Switch::OtherSide)],
        Some("cloud") => vec![Text(0), Length, Width, Colour],
        Some("angle" | "arc-length" | "slope") => vec![Text(0), Size, Colour],
        Some("radius") => vec![Text(0), Size, Colour, Switch(self::Switch::Diameter)],
        Some("coordinate") => vec![Size, Colour],
        _ => Vec::new(),
    }
}

fn default_of(sign: &Value, field: Field) -> f64 {
    match (field, sign["kind"].as_str()) {
        (Field::Size, Some("dots")) => 0.3,
        (Field::Size, _) => LARGE,
        (Field::Length, Some("section")) => 15.6,
        (Field::Length, Some("cloud")) => 5.0,
        (Field::Length, _) => 20.0,
        (Field::Head, _) => 1.8,
        (Field::HeadWidth, _) => number(&sign["head"], 1.8) * 0.18,
        (Field::Depth, _) => repeat::motif(sign).1,
        (Field::Step, Some("repeat")) => repeat::motif(sign).2,
        (Field::Step, _) => 0.0,
        _ => 0.18,
    }
}

fn key(field: Field) -> &'static str {
    match field {
        Field::Text(_) => "text",
        Field::Name => "name",
        Field::Width => "width",
        Field::Size => "size",
        Field::Dashes => "dashes",
        Field::Length => "length",
        Field::Colour => "color",
        Field::Hatch => "hatch",
        Field::View => "view",
        Field::Layers(_) => "layers",
        Field::Step => "step",
        Field::Motif => "motif",
        Field::Depth => "depth",
        Field::Head => "head",
        Field::HeadWidth => "head_half",
        Field::NameRight | Field::NameUp => "label",
        Field::Turn => "angle",
        Field::Switch(Switch::Bold) => "bold",
        Field::Switch(Switch::Italic) => "italic",
        Field::Switch(Switch::Frame) => "frame",
        Field::Switch(Switch::Hollow) => "hollow",
        Field::Switch(Switch::Diagonal) => "diagonal",
        Field::Switch(Switch::Flipped) => "looks",
        Field::Switch(Switch::Diameter) => "diameter",
        Field::Switch(Switch::OtherSide) => "other_side",
    }
}

/// What a sign has in `field`, as it is typed.
pub fn typed(sign: &Value, field: Field) -> String {
    let v = &sign[key(field)];
    match field {
        Field::Text(k) if sign["kind"] == "leader" => v.as_str().and_then(|t| t.lines().nth(k)).unwrap_or_default().to_string(),
        Field::Text(k) => v[k].as_str().or(v.as_str()).unwrap_or_default().to_string(),
        Field::Motif => repeat::motif(sign).0.to_string(),
        Field::Name | Field::View | Field::Hatch => v.as_str().unwrap_or_default().to_string(),
        Field::Layers(k) => v[k].as_u64().unwrap_or(1).to_string(),
        Field::HeadWidth => ((number(v, default_of(sign, field)) * 2000.0).round() / 1000.0).to_string(),
        Field::NameRight | Field::NameUp => number(&v[usize::from(field == Field::NameUp)], 0.0).to_string(),
        Field::Switch(Switch::Flipped) => String::new(),
        Field::Switch(_) => if v == true { "on" } else { "" }.to_string(),
        Field::Width | Field::Size | Field::Length | Field::Step | Field::Depth | Field::Head => number(v, default_of(sign, field)).to_string(),
        Field::Turn => number(v, 0.0).to_string(),
        Field::Dashes => points_of_paper(v).iter().map(f64::to_string).collect::<Vec<_>>().join(" "),
        Field::Colour => {
            let [r, g, b] = colour(v).unwrap_or(BLACK);
            format!("#{r:02x}{g:02x}{b:02x}")
        }
    }
}

fn points_of_paper(v: &Value) -> Vec<f64> {
    v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect()
}

/// A colour as it is typed: `#rrggbb`.
pub fn colour_typed(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().trim_start_matches('#');
    let n = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6)?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// A sign with `text` typed in `field`; none while that says nothing it can have.
pub fn retyped(sign: &Value, field: Field, text: &str) -> Option<Value> {
    if !fields(sign).contains(&field) {
        return None;
    }
    let any = crate::document::typed_number;
    let size = |t: &str| any(t).filter(|v| (0.01..=1000.0).contains(v));
    // the sign for a diameter is on no keyboard: the letter that looks like it stands for it
    let text = &text.replace(['Ø', 'ø'], "⌀")[..];
    let v: Value = match field {
        Field::Text(k) if sign["kind"] == "leader" => {
            let mut rows: Vec<&str> = sign["text"].as_str().unwrap_or_default().lines().collect();
            rows.resize(rows.len().max(k + 1), "");
            rows[k] = text;
            while rows.last().is_some_and(|r| r.is_empty()) {
                rows.pop();
            }
            rows.join("\n").into()
        }
        Field::Text(k) if matches!(sign["kind"].as_str(), Some("net" | "slab")) => {
            let mut both = [typed(sign, Field::Text(0)), typed(sign, Field::Text(1))];
            *both.get_mut(k)? = text.to_string();
            serde_json::json!(both)
        }
        // (empty: it says the name of its view, or its height, by itself)
        Field::Text(_) | Field::Name | Field::View if text.trim().is_empty() => Value::Null,
        Field::View => text.into(),
        Field::Hatch if text.is_empty() => Value::Null,
        // (it brings the colour behind its lines)
        Field::Hatch => {
            let hatch = bim_library::hatch::hatch(text)?;
            let mut out = sign.clone();
            out["hatch"] = text.into();
            out["color"] = serde_json::json!(hatch.fill.unwrap_or([255; 3]));
            return Some(out);
        }
        Field::Layers(k) => {
            let mut both = [0, 1].map(|k| sign["layers"][k].as_u64().unwrap_or(1));
            *both.get_mut(k)? = text.trim().parse().ok().filter(|n| (1..=4).contains(n))?;
            serde_json::json!(both)
        }
        // (another motif has its own sizes)
        Field::Motif => {
            let (motif, ..) = repeat::MOTIFS.into_iter().find(|m| m.0 == text)?;
            let mut out = sign.clone();
            out["motif"] = motif.into();
            out.as_object_mut()?.retain(|k, _| k != "depth" && k != "step");
            return Some(out);
        }
        Field::Depth | Field::Step if sign["kind"] == "repeat" && text.trim().is_empty() => Value::Null,
        Field::Depth => any(text).filter(|v| (1.0..=10_000.0).contains(v))?.into(),
        Field::Step if sign["kind"] == "repeat" => any(text).filter(|v| (1.0..=10_000.0).contains(v))?.into(),
        // (none: a text without an arrow, bars where they are clicked)
        Field::Head | Field::Step if text.trim().is_empty() => 0.0.into(),
        Field::Head | Field::Step => any(text).filter(|v| (0.0..=10_000.0).contains(v))?.into(),
        Field::HeadWidth => (size(text)? / 2.0).into(),
        Field::NameRight | Field::NameUp => {
            let mut both = [0, 1].map(|k| number(&sign["label"][k], 0.0));
            both[usize::from(field == Field::NameUp)] = any(text).filter(|v| v.abs() <= 1000.0)?;
            serde_json::json!(both)
        }
        Field::Switch(Switch::Flipped) => {
            let mut out = sign.clone();
            out["looks"] = serde_json::json!((-point(&sign["looks"]).unwrap_or(DVec2::Y)).to_array());
            out["way"] = (-number(&sign["way"], 1.0)).into();
            return Some(out);
        }
        Field::Switch(_) => (text == "on").into(),
        Field::Text(_) | Field::Name => text.into(),
        Field::Width | Field::Size | Field::Length => size(text)?.into(),
        Field::Turn => any(text)?.into(),
        Field::Dashes if text.trim().is_empty() => Value::Null,
        Field::Dashes => text.split_whitespace().map(size).collect::<Option<Vec<f64>>>()?.into(),
        Field::Colour => serde_json::json!(colour_typed(text)?),
    };
    let mut out = sign.clone();
    if v.is_null() {
        out.as_object_mut()?.remove(key(field));
    } else {
        out[key(field)] = v;
    }
    Some(out)
}

/// What a detail frame stands round: its two corners, the least and the greatest.
pub fn frame(sign: &Value) -> Option<([f64; 2], [f64; 2])> {
    if sign["kind"] != "callout" {
        return None;
    }
    let corner = |key: &str| Some([sign[key][0].as_f64()?, sign[key][1].as_f64()?]);
    let (a, b) = (corner("from")?, corner("to")?);
    Some(([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]))
}

fn same_frame(a: ([f64; 2], [f64; 2]), b: ([f64; 2], [f64; 2])) -> bool {
    (0..2).all(|i| (a.0[i] - b.0[i]).abs() < 1e-6 && (a.1[i] - b.1[i]).abs() < 1e-6)
}

impl Document {
    /// The signs of view `path`.
    pub fn view_signs(&self, path: &str) -> &[Value] {
        self.view_presentation(path)["signs"].as_array().map_or(&[], |s| &s[..])
    }

    /// Puts `sign` in place of sign `k` of view `path`: whether that changed anything.
    pub fn set_sign(&mut self, path: &str, k: usize, sign: Value) -> bool {
        let Some(before) = self.view_signs(path).get(k).filter(|now| **now != sign).cloned() else { return false };
        let after = sign.clone();
        if !self.change_signs(path, |all| all[k] = sign) {
            return false;
        }
        // a detail frame that was moved or resized takes the crop of its detail along, as long
        // as that still was what the frame stood round
        if let (Some(was), Some(now), Some(of)) = (frame(&before), frame(&after), after["view"].as_str().filter(|of| before["view"] == *of)) {
            if !same_frame(was, now) && self.crop_region(of).is_some_and(|crop| same_frame(crop, was)) {
                self.set_crop_region(of, now);
            }
        }
        true
    }

    /// The crop of view `of` went from `was` to `now`: the detail frames on other views that
    /// stood round it follow.
    pub(crate) fn frames_follow(&mut self, of: &str, was: ([f64; 2], [f64; 2]), now: ([f64; 2], [f64; 2])) {
        let views: Vec<String> = self.plans().iter().map(|p| p.path.clone()).chain(self.sections().iter().map(|s| s.path.clone())).filter(|p| p != of).collect();
        for view in views {
            let tied = |s: &Value| s["view"] == of && frame(s).is_some_and(|f| same_frame(f, was));
            if self.view_signs(&view).iter().any(tied) {
                self.change_signs(&view, |all| {
                    for s in all.iter_mut().filter(|s| tied(s)) {
                        s["from"] = serde_json::json!(now.0);
                        s["to"] = serde_json::json!(now.1);
                    }
                });
            }
        }
    }

    pub fn remove_sign(&mut self, path: &str, k: usize) -> bool {
        k < self.view_signs(path).len() && self.change_signs(path, |all| drop(all.remove(k)))
    }

    fn change_signs(&mut self, path: &str, change: impl FnOnce(&mut Vec<Value>)) -> bool {
        let mut all = self.view_presentation(path).clone();
        let Some(signs) = all["signs"].as_array_mut() else { return false };
        change(signs);
        self.set_view_presentation(path, all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_text_is_carried_and_its_leader_keeps_its_point() {
        let sign = json!({"kind": "leader", "text": "a", "at": [0.0, 0.0], "lines": [[[1.0, 0.0], [2.0, 0.0], [3.0, 1.0]]]});
        let moved = carried(&sign, [0.0, 2.0]);
        assert_eq!((&moved["at"], &moved["lines"]), (&json!([0.0, 2.0]), &json!([[[1.0, 2.0], [2.0, 2.0], [3.0, 1.0]]])));
        assert_eq!(grips(&sign), [[1.0, 0.0], [2.0, 0.0], [3.0, 1.0]]);
        assert_eq!(reshaped(&sign, 2, [1.0, 0.0])["lines"][0][2], json!([4.0, 1.0]));
        assert_eq!(reshaped(&sign, 9, [1.0, 0.0]), sign);
        assert_eq!(mapped(&sign, &|_| [f64::NAN, 0.0]), sign);
        // a sign of another kind goes whole
        let line = json!({"kind": "line", "points": [[0.0, 0.0], [1.0, 0.0]]});
        assert_eq!(carried(&line, [1.0, 1.0])["points"], json!([[1.0, 1.0], [2.0, 1.0]]));
    }

    #[test]
    fn every_kind_of_sign_is_under_the_pointer_where_it_is_drawn() {
        let doc = Document::default();
        let near = |sign: Value, q: [f64; 2]| distance(&one(&doc, &sign, 20.0), q, 0.01);
        assert!(near(json!({"kind": "line", "points": [[0, 0], [1, 0]]}), [0.5, 0.005]).is_some());
        assert!(near(json!({"kind": "line", "points": [[0, 0], [1, 0]]}), [0.5, 0.05]).is_none());
        assert_eq!(near(json!({"kind": "dots", "points": [[0, 0], [1, 0]], "size": 0.5}), [1.0, 0.001]), Some(0.0));
        let text = json!({"kind": "leader", "text": "rebar", "at": [0, 0], "lines": [[[1, 0], [2, 0]]]});
        assert_eq!(near(text.clone(), [0.05, 0.03]), Some(0.0), "on its letters");
        assert!(near(text.clone(), [1.5, 0.0]).is_some(), "on its leader");
        assert!(near(text, [0.7, 0.0]).is_none(), "between the two");
        assert_eq!(near(json!({"kind": "area", "points": [[0, 0], [1, 0], [1, 1], [0, 1]]}), [0.5, 0.5]), Some(0.01));
        for sign in [json!({"kind": "net", "at": [0, 0], "text": "8-150"}), json!({"kind": "slab", "at": [0, 0], "text": ["250", "0"]}), json!({"kind": "level", "at": [0, 0]}), json!({"kind": "section", "at": [0, 0]})] {
            let ops = one(&doc, &sign, 20.0);
            let Some(Op::Line(a, ..)) = ops.iter().find(|o| matches!(o, Op::Line(..))) else { panic!("{sign}") };
            assert!(distance(&ops, *a, 0.01).is_some(), "{sign}");
        }
        assert!(near(json!({"kind": "callout", "from": [0, 0], "to": [1, 1]}), [0.5, 0.0]).is_some());
    }

    #[test]
    fn what_is_typed_changes_the_sign() {
        let text = json!({"kind": "leader", "text": "a\nb", "at": [0, 0]});
        assert_eq!(fields(&text)[..3], [Field::Text(0), Field::Text(1), Field::Text(2)]);
        assert_eq!(retyped(&text, Field::Text(2), "c").unwrap()["text"], "a\nb\nc");
        assert_eq!(retyped(&text, Field::Text(1), "").unwrap()["text"], "a");
        assert_eq!(retyped(&text, Field::Size, "2,5").unwrap()["size"], 2.5);
        assert!(retyped(&text, Field::Size, "x").is_none() && retyped(&text, Field::Dashes, "1 2").is_none());
        let net = json!({"kind": "net", "at": [0, 0], "text": "8-150"});
        assert_eq!(retyped(&net, Field::Text(1), "8-100").unwrap()["text"], json!(["8-150", "8-100"]));
        let line = json!({"kind": "line", "points": [[0, 0], [1, 0]], "color": [255, 0, 16]});
        assert_eq!(typed(&line, Field::Colour), "#ff0010");
        assert_eq!(retyped(&line, Field::Colour, "#010203").unwrap()["color"], json!([1, 2, 3]));
        let dashed = retyped(&line, Field::Dashes, "8 4").unwrap();
        assert_eq!((typed(&dashed, Field::Dashes).as_str(), dashed["dashes"].as_array().unwrap().len()), ("8 4", 2));
        assert!(retyped(&dashed, Field::Dashes, " ").unwrap()["dashes"].is_null());
    }

    #[test]
    fn an_area_is_drawn_with_a_hatch_of_the_catalogue_within_its_outline() {
        let doc = Document::default();
        let area = json!({"kind": "area", "points": [[0.0, 0.0], [4.0, 0.0], [4.0, 2.0], [0.0, 2.0]], "color": [10, 20, 30]});
        let lines = |sign: &Value, scale: f64| one(&doc, sign, scale).into_iter().filter_map(|op| if let Op::Line(a, b, ..) = op { Some([a, b]) } else { None }).collect::<Vec<_>>();
        assert!(lines(&area, 50.0).is_empty());
        let with_lines = bim_library::hatch::catalogue().iter().find(|h| !h.rows().0.is_empty()).expect("a hatch of lines");
        let hatched = retyped(&area, Field::Hatch, &with_lines.key).unwrap();
        assert_eq!((typed(&hatched, Field::Hatch), &hatched["color"]), (with_lines.key.clone(), &json!(with_lines.fill.unwrap_or([255; 3]))));
        let drawn = lines(&hatched, 50.0);
        assert!(!drawn.is_empty() && drawn.iter().flatten().all(|p| (-1e-3..=4.001).contains(&p[0]) && (-1e-3..=2.001).contains(&p[1])));
        // on a small drawing its rows do not run into each other
        assert!(lines(&hatched, 1000.0).len() < drawn.len());
        assert!(retyped(&hatched, Field::Hatch, "").unwrap().get("hatch").is_none() && retyped(&area, Field::Hatch, "none such").is_none());
    }

    #[test]
    fn a_sign_changed_or_removed_is_taken_back_as_one() {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).unwrap();
        let sign = |x: f64| json!({"kind": "dots", "points": [[x, 0.0]]});
        assert!(doc.set_view_presentation(&plan, json!({"signs": [sign(0.0), sign(1.0)]})));
        let before = doc.annotations();
        assert!(doc.set_sign(&plan, 1, sign(2.0)) && !doc.set_sign(&plan, 1, sign(2.0)) && !doc.set_sign(&plan, 2, sign(2.0)));
        assert!(!doc.annotations_are(&before));
        assert!(doc.remove_sign(&plan, 0) && !doc.remove_sign(&plan, 1));
        assert_eq!(doc.view_signs(&plan), [sign(2.0)]);
        doc.set_annotations(&before);
        assert_eq!(doc.view_signs(&plan), [sign(0.0), sign(1.0)]);
        // the crop of a view goes back with its marks
        assert!(doc.set_crop(&plan, Some(([0.0; 2], [1.0; 2]))) && !doc.annotations_are(&before));
        doc.set_annotations(&before);
        assert!(doc.view_marks(&plan).unwrap().1.is_none() && doc.annotations_are(&before));
    }

    #[test]
    fn a_detail_frame_and_the_crop_of_its_detail_follow_each_other() {
        let mut doc = Document::default();
        doc.add_level("Ground", 0.0).unwrap();
        let level = doc.levels()[0].path.clone();
        let plan = doc.add_plan(&level).unwrap();
        let detail = doc.add_detail(&plan, "Detail", ([1.0, 1.0], [3.0, 2.0]), 20.0).unwrap();
        let other = doc.add_detail(&plan, "Other", ([5.0, 5.0], [6.0, 6.0]), 20.0).unwrap();
        let framed = |from: [f64; 2], to: [f64; 2], of: &str| json!({"kind": "callout", "from": from, "to": to, "text": "1", "view": of});
        assert!(doc.add_sign(&plan, framed([1.0, 1.0], [3.0, 2.0], &detail)).is_some());
        // (a frame that refers to a view it does not stand round leaves that view as it is)
        assert!(doc.add_sign(&plan, framed([0.0, 0.0], [9.0, 9.0], &other)).is_some());
        let crop = |doc: &Document, of: &str| doc.view_marks(of).unwrap().1.unwrap();
        // the frame dragged: the detail shows what it stands round now
        assert!(doc.set_sign(&plan, 0, framed([2.0, 1.5], [4.5, 3.0], &detail)));
        assert_eq!(crop(&doc, &detail), ([2.0, 1.5], [4.5, 3.0]));
        assert!(doc.set_sign(&plan, 1, framed([0.0, 0.0], [8.0, 8.0], &other)));
        assert_eq!(crop(&doc, &other), ([5.0, 5.0], [6.0, 6.0]));
        // the crop of the detail changed in its own tab: the frame on the plan follows
        assert!(doc.set_crop(&detail, Some(([2.0, 1.0], [5.0, 3.0]))));
        assert_eq!(frame(&doc.view_signs(&plan)[0]), Some(([2.0, 1.0], [5.0, 3.0])));
        assert_eq!(frame(&doc.view_signs(&plan)[1]), Some(([0.0, 0.0], [8.0, 8.0])));
        // the detail shows all there is for a while: its frame is still the one on the plan
        assert!(doc.crop_view(&detail, false, None) && doc.set_crop_region(&detail, ([2.0, 1.0], [6.0, 3.0])));
        assert_eq!(frame(&doc.view_signs(&plan)[0]), Some(([2.0, 1.0], [6.0, 3.0])));
        assert!(doc.set_sign(&plan, 0, framed([2.0, 1.0], [5.0, 3.0], &detail)) && doc.view_marks(&detail).unwrap().1.is_none());
        assert!(doc.crop_view(&detail, true, None));
        assert_eq!(crop(&doc, &detail), ([2.0, 1.0], [5.0, 3.0]));
        // a text typed in the frame moves nothing
        let mut named = doc.view_signs(&plan)[0].clone();
        named["text"] = "A".into();
        assert!(doc.set_sign(&plan, 0, named));
        assert_eq!(crop(&doc, &detail), ([2.0, 1.0], [5.0, 3.0]));
    }
}
