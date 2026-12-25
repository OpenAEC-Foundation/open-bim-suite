//! How a view of a drawing looks, field by field, as the right pane sets it: the width and the
//! fill of what it cuts, its grid lines and levels, its caption on a sheet, the tones of an
//! isometric view. All of it is kept in the view's own presentation; a field left empty is as the
//! view's kind of drawing has it.

use crate::document::Document;
use serde_json::{json, Value};

/// Something of a view's look that is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    /// The width of the lines cut and of those seen beyond (millimetres of paper).
    Cut,
    Beyond,
    BeyondDashes,
    /// How much of an element a cut through it shows; empty: as its template says.
    Detail,
    /// The one colour what is cut is filled with, instead of its hatch.
    Solid,
    Hatched,
    /// Parts that touch are drawn as one.
    OnePiece,
    /// The reinforcing bars it cuts and those just beyond; whether a view that does not say so
    /// shows them (a section does, a plan does not).
    Bars(bool),
    /// The view says itself how its grid lines and levels look.
    Own,
    /// The grid line or level of this name is drawn on it.
    Shows(String),
    /// The side its grid lines have their bubble on: `low`, `high` or `both`.
    Heads,
    GridColour,
    LevelColour,
    /// Its grid lines, and the marks of sections, as every plan has them.
    Grids,
    SectionMarks,
    /// Its dimensions and its levels: as its template says, until the view says it itself.
    Dimensions,
    Levels,
    /// A frame round it on a sheet, where it is cropped.
    Frame,
    /// A caption of its own on a sheet, and what that says.
    Caption,
    CaptionText,
    CaptionRight,
    CaptionUp,
    CaptionSize,
    Separator,
    CaptionItalic,
    CaptionBold,
    /// The faces of an isometric view in tone.
    Shade,
    /// How it draws the elements of an IFC class, over what its template says of them.
    Class(String, ClassPart),
}

/// Something of how a view draws the elements of one class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassPart {
    /// The width of its lines cut and of those seen beyond (millimetres of paper).
    Cut,
    Beyond,
    Colour,
    /// Said `on` or `off`; empty: as the view does.
    Hatched,
    Faint,
    /// How much a cut through them shows.
    Detail,
}

/// How much of an element a view with presentation `shown` says it shows itself.
pub fn detail(shown: &Value) -> Option<bim_library::template::Detail> {
    serde_json::from_value(shown["drawingStyle"]["detail"].clone()).ok()
}

/// A level of detail as it is typed or picked: its word, or nothing at all.
fn detail_typed(text: &str) -> Option<Value> {
    if text.is_empty() {
        return Some(Value::Null);
    }
    serde_json::from_value::<bim_library::template::Detail>(text.into()).ok().map(|_| text.into())
}

impl ClassPart {
    fn key(self) -> &'static str {
        match self {
            ClassPart::Cut => "cut_mm",
            ClassPart::Beyond => "beyond_mm",
            ClassPart::Colour => "colour",
            ClassPart::Hatched => "hatched",
            ClassPart::Faint => "faint",
            ClassPart::Detail => "detail",
        }
    }
}

/// Where a view keeps how it draws the elements of a class.
pub const CLASSES: &str = "class_looks";

/// How a view draws the elements of one class: what is none is as its template or its kind of
/// drawing has it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ClassLook {
    pub cut: Option<f32>,
    pub beyond: Option<f32>,
    pub colour: Option<[u8; 3]>,
    pub hatched: Option<bool>,
    pub faint: Option<bool>,
    pub detail: Option<bim_library::template::Detail>,
}

impl ClassLook {
    /// Those of a view with presentation `shown`, by class.
    pub fn all(shown: &Value) -> std::collections::BTreeMap<String, ClassLook> {
        let width = |v: &Value| v.as_f64().filter(|mm| (0.01..=5.0).contains(mm)).map(|mm| mm as f32);
        let read = |v: &Value| ClassLook { cut: width(&v["cut_mm"]), beyond: width(&v["beyond_mm"]), colour: serde_json::from_value(v["colour"].clone()).ok(), hatched: v["hatched"].as_bool(), faint: v["faint"].as_bool(), detail: serde_json::from_value(v["detail"].clone()).ok() };
        shown[CLASSES].as_object().into_iter().flatten().map(|(class, v)| (class.clone(), read(v))).filter(|(_, look)| *look != ClassLook::default()).collect()
    }

    /// Draws an element that way, over how `look` has it.
    pub fn put(&self, look: &mut crate::drawing::hatching::Look) {
        if self.colour.is_some() {
            (look.color, look.cut_line.color, look.seen_line.color) = (self.colour, self.colour, self.colour);
        }
        look.cut_line.width = self.cut.or(look.cut_line.width);
        look.seen_line.width = self.beyond.or(look.seen_line.width);
        look.no_pattern = self.hatched.map_or(look.no_pattern, |on| !on);
        look.halftone = self.faint.unwrap_or(look.halftone);
        look.whole = self.detail.map(Into::into).or(look.whole);
    }
}

/// The keys of a view's presentation these fields are kept under.
pub const KEYS: [&str; 11] = [CLASSES, "drawingStyle", "look", "grids", "section_marks", "sheet_frame", "dimensions", "levels", "caption", "sheet_caption", "shade"];

/// Where a view keeps what its drawing template says of its dimensions and levels.
pub const BY_TEMPLATE: &str = "template_writes";

/// Whether a view with presentation `shown` writes its `what` ("dimensions", "levels"): as it
/// says itself, else as its drawing template does, else yes.
pub fn writes(shown: &Value, what: &str) -> bool {
    shown[what].as_bool().or_else(|| shown[BY_TEMPLATE][what].as_bool()).unwrap_or(true)
}

fn flag(on: bool) -> String {
    if on { "on" } else { "" }.to_string()
}

fn millimetres(v: &Value, or: f64) -> String {
    ((v.as_f64().unwrap_or(or) * 1e5).round() / 100.0).to_string()
}

fn hex(v: &Value) -> String {
    serde_json::from_value::<[u8; 3]>(v.clone()).map_or(String::new(), |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
}

/// What a view with presentation `shown` has in `field`, as it is typed or `on`.
pub fn typed(shown: &Value, field: &Field) -> String {
    let (style, look, caption) = (&shown["drawingStyle"], &shown["look"], &shown["caption"]);
    let plain = |v: &Value| v.as_f64().map_or(String::new(), |v| v.to_string());
    match field {
        Field::Cut => plain(&style["cut_mm"]),
        Field::Beyond => plain(&style["beyond_mm"]),
        Field::BeyondDashes => style["beyond_dashes"].as_array().into_iter().flatten().filter_map(Value::as_f64).map(|v| v.to_string()).collect::<Vec<_>>().join(" "),
        Field::Detail => style["detail"].as_str().unwrap_or("").to_string(),
        Field::Solid => hex(&style["solid"]),
        Field::Hatched => flag(style["hatched"] != false),
        Field::OnePiece => flag(style["one_piece"] == true),
        Field::Bars(usual) => flag(style["bars"].as_bool().unwrap_or(*usual)),
        Field::Own => flag(look.is_object()),
        Field::Shows(name) => flag(look["show"].as_array().is_none_or(|all| all.iter().any(|n| n.as_str() == Some(name)))),
        Field::Heads => look["grid"]["heads"].as_str().unwrap_or("high").to_string(),
        Field::GridColour => hex(&look["grid"]["color"]),
        Field::LevelColour => hex(&look["level"]["color"]),
        Field::Grids => flag(shown["grids"] != false),
        Field::SectionMarks => flag(shown["section_marks"] != false),
        Field::Dimensions => flag(writes(shown, "dimensions")),
        Field::Levels => flag(writes(shown, "levels")),
        // (which views have one by themselves: `Document::view_has_sheet_frame`)
        Field::Frame => flag(shown["sheet_frame"] != false),
        Field::Caption => flag(caption.is_object()),
        Field::CaptionText => caption["text"].as_str().unwrap_or("").to_string(),
        Field::CaptionRight => millimetres(&caption["offset"][0], 0.0),
        Field::CaptionUp => millimetres(&caption["offset"][1], 0.0),
        Field::CaptionSize => millimetres(&caption["size"], 0.003),
        Field::Separator => caption["separator"].as_str().unwrap_or(" · 1:").to_string(),
        Field::CaptionItalic => flag(caption["italic"] == true),
        Field::CaptionBold => flag(caption["bold"] == true),
        Field::Shade => flag(shown["shade"].is_object() || shown["shade"] == true),
        Field::Class(class, part) => {
            let v = &shown[CLASSES][class][part.key()];
            match part {
                ClassPart::Cut | ClassPart::Beyond => plain(v),
                ClassPart::Colour => hex(v),
                ClassPart::Detail => v.as_str().unwrap_or("").to_string(),
                ClassPart::Hatched | ClassPart::Faint => v.as_bool().map_or("", |on| if on { "on" } else { "off" }).to_string(),
            }
        }
    }
}

/// `shown` with `text` in `field` (`all`: the names of the grid lines and levels there are); none
/// while that says nothing it can have.
pub fn retyped(shown: &Value, field: &Field, text: &str, all: &[String]) -> Option<Value> {
    let number = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite());
    let width = || if text.trim().is_empty() { Some(Value::Null) } else { number(text).filter(|v| (0.01..=5.0).contains(v)).map(Value::from) };
    let colour = || if text.trim().is_empty() { Some(Value::Null) } else { crate::drawing::signs::edit::colour_typed(text).map(|c| json!(c)) };
    let paper = |least: f64| number(text).filter(|v| (least..=2000.0).contains(v)).map(|v| Value::from(v / 1000.0));
    let on = text == "on";
    let own = shown["look"].is_object();
    let captioned = shown["caption"].is_object();
    let path: (&[&str], Value) = match field {
        Field::Cut => (&["drawingStyle", "cut_mm"], width()?),
        Field::Beyond => (&["drawingStyle", "beyond_mm"], width()?),
        Field::BeyondDashes => {
            let dashes: Vec<f64> = text.split_whitespace().map(|t| number(t).filter(|v| (0.01..=100.0).contains(v))).collect::<Option<_>>()?;
            (&["drawingStyle", "beyond_dashes"], if dashes.is_empty() { Value::Null } else { dashes.into() })
        }
        Field::Detail => (&["drawingStyle", "detail"], detail_typed(text)?),
        Field::Solid => (&["drawingStyle", "solid"], colour()?),
        Field::Hatched => (&["drawingStyle", "hatched"], on.into()),
        Field::OnePiece => (&["drawingStyle", "one_piece"], on.into()),
        Field::Bars(_) => (&["drawingStyle", "bars"], on.into()),
        Field::Own if on == own => return Some(shown.clone()),
        Field::Own => (&["look"], if on { json!({"grid": {"heads": "high"}}) } else { Value::Null }),
        Field::Shows(_) | Field::Heads | Field::GridColour | Field::LevelColour if !own => return None,
        Field::Shows(name) => {
            let mut names: Vec<String> = match shown["look"]["show"].as_array() {
                Some(now) => now.iter().filter_map(Value::as_str).map(str::to_string).collect(),
                None => all.to_vec(),
            };
            names.retain(|n| n != name);
            if on {
                names.push(name.clone());
            }
            (&["look", "show"], names.into())
        }
        Field::Heads => (&["look", "grid", "heads"], ["low", "high", "both"].contains(&text).then(|| text.into())?),
        Field::GridColour => (&["look", "grid", "color"], colour()?),
        Field::LevelColour => (&["look", "level", "color"], colour()?),
        Field::Grids => (&["grids"], if on { Value::Null } else { false.into() }),
        Field::SectionMarks => (&["section_marks"], if on { Value::Null } else { false.into() }),
        Field::Dimensions | Field::Levels => {
            let what = if *field == Field::Levels { "levels" } else { "dimensions" };
            // (as its template has it: the view says nothing itself)
            let own = shown[BY_TEMPLATE][what].as_bool().unwrap_or(true) != on;
            let mut out = shown.clone();
            set(&mut out, &[what], if own { on.into() } else { Value::Null });
            return Some(out);
        }
        Field::Frame => (&["sheet_frame"], on.into()),
        Field::Caption if on == captioned => return Some(shown.clone()),
        Field::Caption => {
            // (its own takes the place of the one a sheet gives every view)
            let mut out = shown.clone();
            set(&mut out, &["sheet_caption"], if on { false.into() } else { Value::Null });
            set(&mut out, &["caption"], if on { json!({"offset": [0.0, -0.05]}) } else { Value::Null });
            return Some(out);
        }
        Field::CaptionText | Field::CaptionRight | Field::CaptionUp | Field::CaptionSize | Field::Separator | Field::CaptionItalic | Field::CaptionBold if !captioned => return None,
        Field::CaptionRight | Field::CaptionUp => {
            let mut at = [0, 1].map(|k| shown["caption"]["offset"][k].as_f64().unwrap_or(0.0));
            at[usize::from(*field == Field::CaptionUp)] = number(text).filter(|v| v.abs() <= 2000.0)? / 1000.0;
            (&["caption", "offset"], json!(at))
        }
        // (empty: the view's own name)
        Field::CaptionText => (&["caption", "text"], if text.trim().is_empty() { Value::Null } else { text.into() }),
        Field::CaptionSize => (&["caption", "size"], paper(0.5)?),
        Field::Separator => (&["caption", "separator"], text.into()),
        Field::CaptionItalic => (&["caption", "italic"], on.into()),
        Field::CaptionBold => (&["caption", "bold"], on.into()),
        Field::Class(class, part) => {
            let v = match part {
                ClassPart::Cut | ClassPart::Beyond => width()?,
                ClassPart::Colour => colour()?,
                ClassPart::Detail => detail_typed(text)?,
                ClassPart::Hatched | ClassPart::Faint => match text {
                    "" => Value::Null,
                    "on" => true.into(),
                    "off" => false.into(),
                    _ => return None,
                },
            };
            let mut out = shown.clone();
            set(&mut out, &[CLASSES, class, part.key()], v);
            // a class of which nothing is said is not kept
            if out[CLASSES][class].as_object().is_some_and(|o| o.is_empty()) {
                set(&mut out, &[CLASSES, class], Value::Null);
            }
            if out[CLASSES].as_object().is_some_and(|o| o.is_empty()) {
                set(&mut out, &[CLASSES], Value::Null);
            }
            return Some(out);
        }
        Field::Shade => (&["shade"], if on { json!({"depth": 1.0}) } else { Value::Null }),
    };
    let mut out = shown.clone();
    set(&mut out, path.0, path.1);
    Some(out)
}

/// Puts `v` in `into` at `path`, or takes away what is there when it is nothing.
fn set(into: &mut Value, path: &[&str], v: Value) {
    if !into.is_object() {
        if v.is_null() {
            return;
        }
        *into = json!({});
    }
    let Some((key, rest)) = path.split_first() else { return };
    if rest.is_empty() {
        if v.is_null() {
            into.as_object_mut().map(|o| o.remove(*key));
        } else {
            into[*key] = v;
        }
    } else if !v.is_null() || into[*key].is_object() {
        set(&mut into[*key], rest, v);
    }
}

impl Document {
    /// Sets `field` of the look of view `path`: whether that changed anything.
    pub fn set_view_look(&mut self, path: &str, field: &Field, text: &str, all: &[String]) -> bool {
        let now = self.view_presentation(path);
        let Some(next) = retyped(now, field, text, all).filter(|next| next != now) else { return false };
        self.set_view_presentation(path, next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_of_a_view_s_look_is_set_and_read_back() {
        let mut shown = Value::Null;
        for (field, text) in [(Field::Cut, "0.35"), (Field::BeyondDashes, "1.5 1.5"), (Field::Solid, "#c0c0c0"), (Field::Detail, "coarse"), (Field::OnePiece, "on"), (Field::Own, "on"), (Field::Heads, "low"), (Field::GridColour, "#0000ff"), (Field::Frame, ""), (Field::Frame, "on"), (Field::Caption, "on"), (Field::CaptionUp, "-45.5"), (Field::CaptionSize, "4.94"), (Field::Separator, " , Schaal 1 : "), (Field::CaptionItalic, "on"), (Field::Shade, "on")] {
            shown = retyped(&shown, &field, text, &[]).unwrap_or_else(|| panic!("{field:?}"));
            assert_eq!(typed(&shown, &field), text, "{field:?}");
        }
        assert_eq!((&shown["sheet_caption"], &shown["drawingStyle"]["solid"]), (&json!(false), &json!([192, 192, 192])));
        // left empty it is as the kind of drawing has it
        let shown = retyped(&shown, &Field::Cut, "", &[]).unwrap();
        assert!(shown["drawingStyle"].get("cut_mm").is_none());
        let shown = retyped(&shown, &Field::Caption, "", &[]).unwrap();
        assert!(shown.get("caption").is_none() && shown.get("sheet_caption").is_none());
        // what says nothing is not taken
        for (field, text) in [(Field::Cut, "wide"), (Field::Cut, "9"), (Field::Solid, "grey"), (Field::Detail, "much"), (Field::Heads, "left"), (Field::CaptionSize, "4")] {
            assert_eq!(retyped(&shown, &field, text, &[]), None, "{field:?}");
        }
    }

    #[test]
    fn a_class_is_given_a_look_of_its_own_and_loses_it_when_nothing_is_said() {
        let wall = |part| Field::Class("IfcWall".into(), part);
        let mut shown = json!({"grids": false});
        for (part, text) in [(ClassPart::Cut, "0.7"), (ClassPart::Beyond, "0.13"), (ClassPart::Colour, "#ff0000"), (ClassPart::Hatched, "off"), (ClassPart::Faint, "on"), (ClassPart::Detail, "outline")] {
            shown = retyped(&shown, &wall(part), text, &[]).unwrap_or_else(|| panic!("{part:?}"));
            assert_eq!(typed(&shown, &wall(part)), text, "{part:?}");
        }
        assert_eq!(retyped(&shown, &wall(ClassPart::Faint), "perhaps", &[]), None);
        let looks = ClassLook::all(&shown);
        assert_eq!(looks.len(), 1);
        let look = looks["IfcWall"];
        assert_eq!(look, ClassLook { cut: Some(0.7), beyond: Some(0.13), colour: Some([255, 0, 0]), hatched: Some(false), faint: Some(true), detail: Some(bim_library::template::Detail::Outline) });
        // it stands over what a template or a filter says, and leaves the rest
        let mut drawn = crate::drawing::hatching::Look { halftone: true, transparency: 30, ..Default::default() };
        ClassLook { faint: Some(false), cut: Some(0.7), ..ClassLook::default() }.put(&mut drawn);
        assert_eq!((drawn.halftone, drawn.cut_line.width, drawn.cut_line.color, drawn.transparency), (false, Some(0.7), None, 30));
        // emptied, nothing of it is kept
        for part in [ClassPart::Cut, ClassPart::Beyond, ClassPart::Colour, ClassPart::Hatched, ClassPart::Faint, ClassPart::Detail] {
            shown = retyped(&shown, &wall(part), "", &[]).unwrap();
        }
        assert_eq!(shown, json!({"grids": false}));
    }

    #[test]
    fn the_first_grid_line_switched_off_leaves_the_others_on() {
        let names = ["1", "2", "A"].map(String::from);
        let own = retyped(&Value::Null, &Field::Own, "on", &names).unwrap();
        assert_eq!(typed(&own, &Field::Shows("2".into())), "on");
        let less = retyped(&own, &Field::Shows("2".into()), "", &names).unwrap();
        assert_eq!(less["look"]["show"], json!(["1", "A"]));
        assert_eq!((typed(&less, &Field::Shows("2".into())).as_str(), typed(&less, &Field::Shows("A".into())).as_str()), ("", "on"));
        // a view without a look of its own has none to choose from
        assert_eq!(retyped(&Value::Null, &Field::Shows("2".into()), "", &names), None);
    }
}
