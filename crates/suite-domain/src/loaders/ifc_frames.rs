//! What an IFC file says about its windows, doors and curtain walls besides their shape: the
//! overall size, the storey, the wall they stand in and their property sets. A frame taken over
//! from the file needs these, and the geometry pass does not carry them.

use super::ifc::Step;
use ifc_lite_core::{decode_ifc_string, AttributeValue};
use std::collections::HashMap;

/// The properties to add to each window, door and curtain wall, by express id:
/// `Overall width (m)`, `Overall height (m)`, `level`, `Host`, `Host GlobalId` and one
/// `Pset.Property` per single value of its property sets. `scale` is metres per file unit.
pub(super) fn frame_facts<'a>(step: impl Into<Step<'a>>, scale: f64) -> HashMap<u32, Vec<(String, String)>> {
    let step = step.into();
    let mut scanner = step.scanner();
    let mut decoder = step.decoder();
    let mut facts: HashMap<u32, Vec<(String, String)>> = HashMap::new();
    let mut storey_names: HashMap<u32, String> = HashMap::new();
    let mut storey_of: HashMap<u32, u32> = HashMap::new();
    let mut opening_of: HashMap<u32, u32> = HashMap::new();
    let mut host_of_opening: HashMap<u32, u32> = HashMap::new();
    let mut sets: Vec<(Vec<u32>, u32)> = Vec::new();
    let text = |s: &str| decode_ifc_string(s).trim().to_string();
    while let Some((id, keyword, start, end)) = scanner.next_entity() {
        let kind = keyword.to_ascii_uppercase();
        match kind.as_str() {
            "IFCWINDOW" | "IFCWINDOWSTANDARDCASE" | "IFCDOOR" | "IFCDOORSTANDARDCASE" => {
                let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
                let said = facts.entry(id).or_default();
                let metres = |i: usize| e.get_float(i).map(|v| v * scale).filter(|v| v.is_finite() && *v > 0.0);
                if let Some(height) = metres(8) {
                    said.push(("Overall height (m)".into(), number(height)));
                }
                if let Some(width) = metres(9) {
                    said.push(("Overall width (m)".into(), number(width)));
                }
            }
            "IFCCURTAINWALL" => {
                facts.entry(id).or_default();
            }
            "IFCBUILDINGSTOREY" => {
                let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
                let name = [2, 7].into_iter().find_map(|i| e.get_string(i).map(&text).filter(|s| !s.is_empty()));
                storey_names.insert(id, name.unwrap_or_else(|| format!("Storey #{id}")));
            }
            "IFCRELCONTAINEDINSPATIALSTRUCTURE" => {
                let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
                let (Some(elements), Some(structure)) = (e.get_refs(4), e.get_ref(5)) else { continue };
                for element in elements {
                    storey_of.insert(element, structure);
                }
            }
            "IFCRELFILLSELEMENT" => {
                let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
                if let (Some(opening), Some(element)) = (e.get_ref(4), e.get_ref(5)) {
                    opening_of.insert(element, opening);
                }
            }
            "IFCRELVOIDSELEMENT" => {
                let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
                if let (Some(host), Some(opening)) = (e.get_ref(4), e.get_ref(5)) {
                    host_of_opening.insert(opening, host);
                }
            }
            "IFCRELDEFINESBYPROPERTIES" => {
                let Ok(e) = decoder.decode_at_uncached(start, end) else { continue };
                if let (Some(objects), Some(set)) = (e.get_refs(4), e.get_ref(5)) {
                    sets.push((objects, set));
                }
            }
            _ => {}
        }
    }
    for (id, said) in &mut facts {
        // A storey holds the element itself, or (IFC4 curtain walls and filled openings) its host.
        let host = opening_of.get(id).and_then(|opening| host_of_opening.get(opening)).copied();
        let storey = storey_of.get(id).or_else(|| host.and_then(|h| storey_of.get(&h)));
        if let Some(name) = storey.and_then(|s| storey_names.get(s)) {
            said.push(("level".into(), name.clone()));
        }
        if let Some(wall) = host.and_then(|h| decoder.decode_by_id(h).ok()) {
            if let Some(name) = wall.get_string(2).map(&text).filter(|s| !s.is_empty()) {
                said.push(("Host".into(), name));
            }
            if let Some(global_id) = wall.get_string(0).map(&text).filter(|s| !s.is_empty()) {
                said.push(("Host GlobalId".into(), global_id));
            }
        }
    }
    for (objects, set) in sets {
        if !objects.iter().any(|o| facts.contains_key(o)) {
            continue;
        }
        let Ok(pset) = decoder.decode_by_id(set) else { continue };
        let Some(set_name) = pset.get_string(2).map(&text).filter(|s| !s.is_empty()) else { continue };
        let mut values = Vec::new();
        for property in pset.get_refs(4).unwrap_or_default() {
            let Ok(p) = decoder.decode_by_id(property) else { continue };
            let (Some(name), Some(value)) = (p.get_string(0).map(&text), p.get(2).and_then(said_value)) else { continue };
            values.push((format!("{set_name}.{name}"), value));
        }
        for object in objects {
            if let Some(said) = facts.get_mut(&object) {
                said.extend(values.iter().cloned());
            }
        }
    }
    facts
}

/// A length or count without a trail of zeros.
fn number(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A nominal value as a person reads it; `None` for an empty one or a list.
fn said_value(value: &AttributeValue) -> Option<String> {
    if let Some(flag) = value.as_bool() {
        return Some(if flag { "true" } else { "false" }.to_string());
    }
    if let Some(s) = value.as_string() {
        let s = decode_ifc_string(s).trim().to_string();
        return (!s.is_empty()).then_some(s);
    }
    if let Some(i) = value.as_int() {
        return Some(i.to_string());
    }
    if let Some(f) = value.as_float() {
        return f.is_finite().then(|| number(f));
    }
    value.as_enum().map(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "ISO-10303-21;
HEADER;FILE_DESCRIPTION((''),'2;1');FILE_NAME('','',(''),(''),'','','');FILE_SCHEMA(('IFC4'));ENDSEC;
DATA;
#10=IFCBUILDINGSTOREY('0storey',$,'01 Eerste verdieping',$,$,$,$,$,.ELEMENT.,2950.);
#20=IFCWALL('0wall',$,'Buitenwand noord',$,$,$,$,$,$);
#21=IFCOPENINGELEMENT('0opening',$,'Sparing',$,$,$,$,$,$);
#22=IFCWINDOW('0window',$,'Kozijn A',$,$,$,$,$,1500.,1200.,.WINDOW.,$,$);
#23=IFCDOOR('0door',$,'Deur',$,$,$,$,$,2315.,930.,.DOOR.,$,$);
#24=IFCCURTAINWALL('0curtain',$,'Pui',$,$,$,$,$,$);
#30=IFCRELVOIDSELEMENT('0voids',$,$,$,#20,#21);
#31=IFCRELFILLSELEMENT('0fills',$,$,$,#21,#22);
#32=IFCRELCONTAINEDINSPATIALSTRUCTURE('0contained',$,$,$,(#20,#23,#24),#10);
#40=IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$);
#41=IFCPROPERTYSINGLEVALUE('Reference',$,IFCIDENTIFIER('K01'),$);
#42=IFCPROPERTYSINGLEVALUE('ThermalTransmittance',$,IFCTHERMALTRANSMITTANCEMEASURE(1.3),$);
#43=IFCPROPERTYSET('0pset',$,'Pset_WindowCommon',$,(#40,#41,#42));
#44=IFCRELDEFINESBYPROPERTIES('0defines',$,$,$,(#22,#20),#43);
ENDSEC;
END-ISO-10303-21;
";

    fn said(facts: &HashMap<u32, Vec<(String, String)>>, id: u32, key: &str) -> Option<String> {
        facts.get(&id)?.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    #[test]
    fn a_window_says_its_size_its_storey_its_wall_and_its_property_sets() {
        let facts = frame_facts(FILE.as_bytes(), 0.001);
        assert_eq!(said(&facts, 22, "Overall width (m)").as_deref(), Some("1.2"));
        assert_eq!(said(&facts, 22, "Overall height (m)").as_deref(), Some("1.5"));
        // The window is in no storey of its own: it stands on that of its wall.
        assert_eq!(said(&facts, 22, "level").as_deref(), Some("01 Eerste verdieping"));
        assert_eq!(said(&facts, 22, "Host").as_deref(), Some("Buitenwand noord"));
        assert_eq!(said(&facts, 22, "Host GlobalId").as_deref(), Some("0wall"));
        assert_eq!(said(&facts, 22, "Pset_WindowCommon.IsExternal").as_deref(), Some("true"));
        assert_eq!(said(&facts, 22, "Pset_WindowCommon.Reference").as_deref(), Some("K01"));
        assert_eq!(said(&facts, 22, "Pset_WindowCommon.ThermalTransmittance").as_deref(), Some("1.3"));
    }

    #[test]
    fn a_door_and_a_curtain_wall_say_their_storey_and_a_wall_says_nothing() {
        let facts = frame_facts(FILE.as_bytes(), 0.001);
        assert_eq!(said(&facts, 23, "Overall width (m)").as_deref(), Some("0.93"));
        assert_eq!(said(&facts, 23, "level").as_deref(), Some("01 Eerste verdieping"));
        assert_eq!(said(&facts, 23, "Host"), None);
        assert_eq!(said(&facts, 24, "level").as_deref(), Some("01 Eerste verdieping"));
        assert!(!facts.contains_key(&20), "only frames are added to");
    }
}
