//! The properties a class has in the buildingSMART Data Dictionary (bSDD), to make rules of:
//! asking the dictionary of IFC 4.3 for a class gives its property sets and properties. Only the
//! name of the class goes out; nothing of a model. The dictionary's list of classes is asked too,
//! to pick a class from.

pub use crate::app::kinds::validator::bsdd::{Class, Property};

/// The dictionary of IFC 4.3, as bSDD names it.
const IFC: &str = "https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3";

/// The properties in a class's answer of the dictionary.
pub fn parse(json: &str) -> Result<Vec<Property>, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |p: &serde_json::Value, key: &str| p.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let list = value.get("classProperties").and_then(|v| v.as_array()).ok_or("the dictionary gave no properties for this class")?;
    Ok(list.iter().map(|p| Property { set: text(p, "propertySet"), code: text(p, "propertyCode"), name: text(p, "name") }).filter(|p| !p.code.is_empty()).collect())
}

/// The IFC classes in a page of the dictionary's classes, and how many classes it has in all.
/// Left out: the property sets (`GroupOfProperties`) and the predefined types, which bSDD lists
/// as classes of their own (`IfcWallSTANDARD` under `IfcWall`) but a model names by its class.
pub fn parse_classes(json: &str) -> Result<(Vec<Class>, usize), String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |p: &serde_json::Value, key: &str| p.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let list = value.get("classes").and_then(|v| v.as_array()).ok_or("the dictionary gave no classes")?;
    let total = value.get("classesTotalCount").and_then(|v| v.as_u64()).unwrap_or(list.len() as u64) as usize;
    let predefined = |code: &str, parent: &str| !parent.is_empty() && code.strip_prefix(parent).is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'));
    let classes = list
        .iter()
        .filter(|c| c.get("classType").and_then(|v| v.as_str()).is_none_or(|t| t == "Class"))
        .map(|c| (Class { code: text(c, "code"), name: text(c, "name") }, text(c, "parentClassCode")))
        .filter(|(c, parent)| c.code.starts_with("Ifc") && !predefined(&c.code, parent))
        .map(|(c, _)| c)
        .collect();
    Ok((classes, total))
}

#[cfg(not(target_arch = "wasm32"))]
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).user_agent(&format!("OpenBIMSuite/{}", suite_app::version::app())).build()
}

/// Sends a request to the dictionary. When it is busy (too many requests, or for a moment not
/// there) it is asked again a few times, after as long as it says or a little longer each
/// time; what still fails is told in words a user reads, not as the address that failed.
#[cfg(not(target_arch = "wasm32"))]
fn ask(request: impl Fn() -> ureq::Request, dutch: bool, missing: impl Fn() -> String) -> Result<String, String> {
    let t = |nl: &str, en: &str| if dutch { nl.to_string() } else { en.to_string() };
    for attempt in 0..4u64 {
        match request().call() {
            Ok(answer) => return answer.into_string().map_err(|e| e.to_string()),
            Err(ureq::Error::Status(404, _)) => return Err(missing()),
            Err(ureq::Error::Status(code @ (429 | 502 | 503 | 504), answer)) => {
                if attempt == 3 {
                    return Err(if code == 429 {
                        t("bSDD krijgt even te veel aanvragen. Probeer het over een minuut opnieuw.", "bSDD gets too many requests just now. Try again in a minute.")
                    } else {
                        t("bSDD is even niet bereikbaar. Probeer het straks opnieuw.", "bSDD cannot be reached just now. Try again later.")
                    });
                }
                let said = answer.header("Retry-After").and_then(|s| s.trim().parse::<u64>().ok());
                std::thread::sleep(std::time::Duration::from_secs(said.unwrap_or(1 + 2 * attempt).min(8)));
            }
            Err(ureq::Error::Status(code, _)) => return Err(format!("{} ({code})", t("bSDD gaf een fout", "bSDD gave an error"))),
            Err(ureq::Error::Transport(_)) => return Err(t("Geen verbinding met bSDD. Controleer de internetverbinding.", "No connection to bSDD. Check the internet connection.")),
        }
    }
    unreachable!("the last attempt returns")
}

/// Asks the dictionary for the properties of IFC class `class` (`IfcWall`); `dutch` for the
/// language of what goes wrong.
#[cfg(not(target_arch = "wasm32"))]
pub fn class_properties(class: &str, dutch: bool) -> Result<Vec<Property>, String> {
    let class: String = class.trim().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if class.is_empty() {
        return Err(if dutch { "Kies eerst een klasse.".into() } else { "Choose a class first.".into() });
    }
    let uri = format!("{IFC}/class/{class}");
    let agent = agent();
    let json = ask(
        || agent.get("https://api.bsdd.buildingsmart.org/api/Class/v1").query("Uri", &uri).query("IncludeClassProperties", "true"),
        dutch,
        || if dutch { format!("bSDD kent de klasse {class} niet.") } else { format!("bSDD has no class {class}.") },
    )?;
    parse(&json)
}

/// Asks the dictionary for all IFC 4.3 classes, sorted by code. It answers a page at a time.
#[cfg(not(target_arch = "wasm32"))]
pub fn classes(dutch: bool) -> Result<Vec<Class>, String> {
    const PAGE: usize = 1000;
    let agent = agent();
    let mut all = Vec::new();
    let mut offset = 0;
    // a bound on the pages, should the dictionary keep answering
    for _ in 0..20 {
        let json = ask(
            || agent.get("https://api.bsdd.buildingsmart.org/api/Dictionary/v1/Classes").query("Uri", IFC).query("Offset", &offset.to_string()).query("Limit", &PAGE.to_string()),
            dutch,
            || if dutch { "bSDD kent de IFC 4.3-klassen niet.".into() } else { "bSDD has no IFC 4.3 classes.".into() },
        )?;
        let count = serde_json::from_str::<serde_json::Value>(&json).ok().and_then(|v| v.get("classesCount").and_then(|v| v.as_u64())).unwrap_or(0) as usize;
        let (page, total) = parse_classes(&json)?;
        all.extend(page);
        offset += count;
        if count == 0 || offset >= total {
            break;
        }
    }
    all.sort_by(|a, b| a.code.cmp(&b.code));
    all.dedup_by(|a, b| a.code == b.code);
    Ok(all)
}

#[cfg(target_arch = "wasm32")]
pub fn class_properties(_: &str, _: bool) -> Result<Vec<Property>, String> {
    Err("not in the browser".into())
}

#[cfg(target_arch = "wasm32")]
pub fn classes(_: bool) -> Result<Vec<Class>, String> {
    Err("not in the browser".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_properties_of_a_class_read_from_the_dictionarys_answer() {
        let json = r#"{"referenceCode":"IfcWall","classProperties":[
            {"name":"Acoustic Rating","propertyCode":"AcousticRating","propertySet":"Pset_WallCommon"},
            {"name":"Fire Rating","propertyCode":"FireRating","propertySet":"Pset_WallCommon"},
            {"name":"No code"}]}"#;
        let found = parse(json).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[1], Property { set: "Pset_WallCommon".into(), code: "FireRating".into(), name: "Fire Rating".into() });
        assert!(parse("{}").is_err());
    }

    #[test]
    fn the_classes_of_the_dictionary_without_its_property_sets_and_predefined_types() {
        let json = r#"{"classes":[
            {"code":"IfcWall","name":"Wall","classType":"Class","parentClassCode":"IfcBuiltElement"},
            {"code":"IfcWallSTANDARD","name":"Standard","classType":"Class","parentClassCode":"IfcWall"},
            {"code":"IfcWallStandardCase","name":"Wall Standard Case","classType":"Class","parentClassCode":"IfcWall"},
            {"code":"Pset_WallCommon","name":"Wall Common","classType":"GroupOfProperties"},
            {"code":"Other","name":"Not IFC","classType":"Class"}],
            "classesTotalCount":2163,"classesOffset":0,"classesCount":5}"#;
        let (found, total) = parse_classes(json).unwrap();
        assert_eq!(total, 2163);
        assert_eq!(found.iter().map(|c| c.code.as_str()).collect::<Vec<_>>(), ["IfcWall", "IfcWallStandardCase"]);
        assert_eq!(found[0].name, "Wall");
        assert!(parse_classes("{}").is_err());
    }
}
