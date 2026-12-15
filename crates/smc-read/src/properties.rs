use crate::stream::{Data, Elem, V};

/// What an element says of itself, as the flat object the properties panel shows.
pub fn props(data: &Data, e: &Elem, model: &str) -> String {
    let mut map = serde_json::Map::new();
    let plain = |v: V| -> Option<serde_json::Value> {
        match v {
            V::Str(_) => data.text(v).filter(|s| !s.is_empty()).map(|s| s.into()),
            V::Num(x) if x.is_finite() => Some((((x as f64) * 1e4).round() / 1e4).into()),
            V::Int(n) => Some(n.into()),
            V::Bool(b) => Some(b.into()),
            _ => None,
        }
    };
    for (key, v) in [
        ("IfcType", e.ifc_type),
        ("Name", e.name),
        ("GlobalId", e.guid),
        ("ObjectType", e.object_type),
        ("Description", e.description),
        ("Tag", e.tag),
    ] {
        if let Some(value) = plain(v) {
            map.insert(key.into(), value);
        }
    }
    map.insert("Model".into(), model.into());
    for &(class, field, v) in e.own.iter() {
        if let (Some(value), Some(f)) = (plain(v), data.classes[class as usize].fields.get(field as usize)) {
            map.entry(f.name.to_string()).or_insert(value);
        }
    }
    // the sets of properties, each property as `Set.Property`
    let V::Props(all) = e.psets else {
        return serde_json::Value::Object(map).to_string();
    };
    for set in data.list(data.props[all as usize].1) {
        let V::Props(k) = *set else { continue };
        let (name, list) = data.props[k as usize];
        let set_name = data.text(name).unwrap_or("");
        for item in data.list(list) {
            let V::Named(n) = *item else { continue };
            let (key, v) = data.named[n as usize];
            if let (Some(key), Some(value)) = (data.text(key), plain(v)) {
                map.entry(if set_name.is_empty() {
                    key.to_string()
                } else {
                    format!("{set_name}.{key}")
                })
                .or_insert(value);
            }
        }
    }
    serde_json::Value::Object(map).to_string()
}
