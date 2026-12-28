//! The shared IFCX schema of OpenAEC (github.com/OpenAEC-Foundation/ifcx-schema), which every
//! IFCX file of the suite names in its `imports`: a fixed weekly release, that of the week
//! before. A new release is taken over by changing [`RELEASE`], and that of `bim-docs`,
//! `bim-platform` and its page (`web/platform/src/schema.js`).

use serde_json::{json, Map, Value};

/// The release of the schema the suite writes by.
pub const RELEASE: &str = "2026.52.1";

/// What the address of every release starts with.
const ADDRESS: &str = "https://github.com/OpenAEC-Foundation/ifcx-schema/releases/download/v";

/// The import of the schema's release, as a file's `imports` name it.
pub fn import() -> Value {
    json!({"uri": format!("{ADDRESS}{RELEASE}/openaec.ifcx")})
}

/// The release an import names, when it is one of this schema.
pub fn release_of(uri: &str) -> Option<&str> {
    uri.trim().strip_prefix(ADDRESS)?.strip_suffix("/openaec.ifcx").filter(|v| !v.is_empty() && !v.contains('/'))
}

/// The release of the schema that file `path` says it is written by, from its beginning alone: a
/// file of the suite names it before its nodes. None for a file of another kind, and for one that
/// says it nowhere or only at its end.
pub fn release_of_file(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    if !path.extension()?.eq_ignore_ascii_case("ifcx") {
        return None;
    }
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(64 * 1024).read_to_end(&mut head).ok()?;
    release_in(&String::from_utf8_lossy(&head)).map(str::to_string)
}

/// The release named in `head`, the first part of a file: by an import, else in its header.
fn release_in(head: &str) -> Option<&str> {
    let quoted = |rest: &str| rest.find('"').map(|end| rest[..end].len());
    let by_import = head.match_indices(ADDRESS).find_map(|(at, _)| release_of(&head[at..at + quoted(&head[at..])?]));
    by_import.or_else(|| {
        let rest = head.split_once("\"openaecSchema\"")?.1.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
        Some(rest[..quoted(rest)?].trim().trim_start_matches('v')).filter(|v| !v.is_empty())
    })
}

/// The value of `bsi::ifc::class` for IFC class `code`: the code and its address at
/// buildingSMART.
pub fn class_value(code: &str) -> Value {
    json!({"code": code, "uri": format!("https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3/class/{code}")})
}

/// An IFCX file as it is written: its header, imports and schemas before its nodes, so what opens
/// it finds the release of the schema without reading it whole.
pub struct Ordered<'a>(pub &'a Value);

impl serde::Serialize for Ordered<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(PARTS.into_iter().filter_map(|part| Some((part, self.0.get(part)?))))
    }
}

/// The parts of an IFCX file, in the order they are written.
pub const PARTS: [&str; 4] = ["header", "imports", "schemas", "data"];

/// `value` without the fields of its objects that are null: IFCX has no null in a value, an
/// empty field is left out. The items of a list stay, as their place in it counts.
pub fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(fields.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, without_nulls(v))).collect::<Map<_, _>>()),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

/// The unit of a property IFCX has as a number, by its name: a length, an area or a volume.
fn unit_of(property: &str) -> Option<&'static str> {
    match property {
        "Height" | "Length" | "Width" | "Depth" => Some("m"),
        "GrossFloorArea" | "NetArea" | "NetFloorArea" | "NetSideArea" | "CrossSectionArea" => Some("m²"),
        "Volume" | "NetVolume" => Some("m³"),
        _ => None,
    }
}

/// The value of property `property` in a file: a length, area or volume the suite shows with its
/// unit ("2.800 m") is a number in SI, as the schema has it. Any other stays the text it is,
/// also a number without a unit, whose unit is not known.
pub fn property_value(property: &str, shown: &str) -> Value {
    let number = |unit: &str| shown.trim().strip_suffix(unit)?.strip_suffix(' ')?.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    match unit_of(property) {
        Some("m") => number("mm").map(|v| (v * 1e6).round() / 1e9).or_else(|| number("m")),
        Some(unit) => number(unit),
        None => None,
    }
    .map_or_else(|| shown.into(), Value::from)
}

/// A property's number as the suite shows it: with its unit, to the millimetre or finer where
/// the file is. None for a property without a unit.
pub fn shown_property(property: &str, value: f64) -> Option<String> {
    let unit = unit_of(property)?;
    let exact = value.to_string();
    let decimals = exact.split_once('.').map_or(0, |(_, d)| d.len());
    Some(if decimals < 3 { format!("{value:.3} {unit}") } else { format!("{exact} {unit}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_with_its_unit_is_a_number_in_a_file_and_shows_the_same_again() {
        assert_eq!(property_value("Height", "2.800 m"), json!(2.8));
        assert_eq!(property_value("Width", "120 mm"), json!(0.12));
        assert_eq!(property_value("Volume", "5.895 m³"), json!(5.895));
        // no unit, another unit, or a property that is no such number: as it was
        for (property, shown) in [("Height", "2800"), ("Volume", "3 m"), ("Height", "5 m²"), ("Size", "2 m"), ("Height", "")] {
            assert_eq!(property_value(property, shown), json!(shown), "{property} {shown}");
        }
        assert_eq!(shown_property("Height", 2.8).as_deref(), Some("2.800 m"));
        assert_eq!(shown_property("Volume", 1.23456).as_deref(), Some("1.23456 m³"));
        assert_eq!(shown_property("RefElevation", 1.0), None);
    }

    #[test]
    fn an_import_says_which_release_it_is() {
        assert_eq!(release_of(import()["uri"].as_str().unwrap()), Some(RELEASE));
        assert_eq!(release_of("https://ifcx.dev/@openusd.org/usd@v1.ifcx"), None);
    }

    #[test]
    fn the_release_of_a_file_is_read_from_its_beginning() {
        let file = json!({"header": {}, "imports": [{"uri": "https://ifcx.dev/@openusd.org/usd@v1.ifcx"}, import()], "schemas": {}, "data": [1]});
        for text in [serde_json::to_string(&Ordered(&file)).unwrap(), serde_json::to_string_pretty(&Ordered(&file)).unwrap()] {
            assert_eq!(release_in(&text), Some(RELEASE));
        }
        // in the header alone, as some tools say it
        assert_eq!(release_in(r#"{"header": {"openaecSchema" : "v2026.51.0"}, "data": []}"#), Some("2026.51.0"));
        // said nowhere, cut off within it, or no text of ours
        for text in [r#"{"header": {}, "data": []}"#, r#"{"header": {"openaecSchema": "2026."#, "", &format!("\"{ADDRESS}2026.5")] {
            assert_eq!(release_in(text), None, "{text}");
        }
        assert_eq!(release_of_file(std::path::Path::new("model.ifc")), None);
        assert_eq!(release_of_file(std::path::Path::new("no such file.ifcx")), None);
    }

    #[test]
    fn a_file_says_its_release_before_its_nodes() {
        let text = serde_json::to_string(&Ordered(&json!({"data": [1], "header": {}, "imports": [import()], "schemas": {}}))).unwrap();
        assert!(text.starts_with(r#"{"header":{},"imports":[{"uri":"https://"#) && text.ends_with(r#""schemas":{},"data":[1]}"#), "{text}");
    }

    #[test]
    fn null_fields_go_and_the_places_of_a_list_stay() {
        assert_eq!(without_nulls(json!({"crop": null, "a": {"b": null, "c": 1}, "l": [1, null, {"d": null}]})), json!({"a": {"c": 1}, "l": [1, null, {}]}));
    }
}
