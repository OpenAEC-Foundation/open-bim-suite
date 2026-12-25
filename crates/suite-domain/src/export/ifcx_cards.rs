//! A node of an IFCX or IFC file as a card, for the node view of the IFC tab: its name and
//! class at the top, its attributes and aspects (properties, material, type, geometry, planning,
//! costs) as rows, and the links to other nodes as rows too, each with the IFC relation it
//! stands for. A row that links is where a wire to another card starts.

use super::ifcx_structure::{Relation, Structure};

/// What a row of a card tells of its node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Aspect {
    Properties,
    Material,
    Type,
    Geometry,
    Planning,
    Costs,
    /// Any other attribute of the file.
    Other,
    /// A link to another node that is none of the above (contains, voids, fills, parts).
    Relation,
}

/// A link a row stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wire {
    /// The link, as `Structure::links` has it.
    pub link: u32,
    pub relation: Relation,
    /// The node at the other end.
    pub other: u32,
    /// The link leaves this node (else it arrives at it, from `other`).
    pub outgoing: bool,
}

/// One row of a card.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub aspect: Aspect,
    /// The attribute's name without its namespace, or the name the link has.
    pub key: String,
    pub value: String,
    pub wire: Option<Wire>,
}

/// A node as a card.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub node: u32,
    pub title: String,
    pub class: Option<String>,
    pub rows: Vec<Row>,
}

/// Where an attribute of a node belongs, and the name to show for it.
fn aspect_of(key: &str) -> (Aspect, String) {
    let lower = key.to_lowercase();
    let last = key.rsplit("::").next().unwrap_or(key).to_string();
    if let Some((_, name)) = key.split_once("::prop::") {
        let aspect = match name {
            _ if name.starts_with("Planned") => Aspect::Planning,
            _ if name.starts_with("Cost") => Aspect::Costs,
            _ => Aspect::Properties,
        };
        (aspect, name.to_string())
    } else if lower.contains("material") {
        (Aspect::Material, last)
    } else if lower.contains("usdgeom") || lower.contains("mesh") || lower.contains("geometry") || lower.contains("representation") {
        (Aspect::Geometry, last)
    } else if lower.contains("schedule") || lower.contains("phase") || lower.contains("task") || lower.contains("plan") {
        (Aspect::Planning, last)
    } else if lower.contains("cost") {
        (Aspect::Costs, last)
    } else if lower.contains("::type") {
        (Aspect::Type, last)
    } else {
        (Aspect::Other, last)
    }
}

fn aspect_of_relation(relation: Relation) -> Aspect {
    match relation {
        Relation::Type => Aspect::Type,
        Relation::Material => Aspect::Material,
        _ => Aspect::Relation,
    }
}

impl Structure {
    /// The card of `node`: its attributes first (grouped by aspect, in the file's order within
    /// one), then the links that leave it, then those that arrive at it.
    pub fn card(&self, node: u32) -> Option<Card> {
        let n = self.nodes.get(node as usize)?;
        let mut rows: Vec<Row> = Vec::new();
        for &entry in &n.entries {
            for (key, value) in &self.entries[entry as usize].attributes {
                if key == "bsi::ifc::class" {
                    continue;
                }
                let (aspect, key) = aspect_of(key);
                // a later entry's value of the same attribute wins
                match rows.iter_mut().find(|r| r.aspect == aspect && r.key == key) {
                    Some(row) => row.value = value.clone(),
                    None => rows.push(Row { aspect, key, value: value.clone(), wire: None }),
                }
            }
        }
        rows.sort_by_key(|r| r.aspect);
        let label = |k: u32| self.nodes[k as usize].label().to_string();
        for (k, link) in self.links.iter().enumerate() {
            let Some(to) = link.to else { continue };
            if link.from == node {
                rows.push(Row { aspect: aspect_of_relation(link.kind), key: link.name.clone(), value: label(to), wire: Some(Wire { link: k as u32, relation: link.kind, other: to, outgoing: true }) });
            }
        }
        for (k, link) in self.links.iter().enumerate() {
            if link.to == Some(node) && link.from != node {
                rows.push(Row { aspect: aspect_of_relation(link.kind), key: link.name.clone(), value: label(link.from), wire: Some(Wire { link: k as u32, relation: link.kind, other: link.from, outgoing: false }) });
            }
        }
        Some(Card { node, title: n.label().to_string(), class: n.class.clone(), rows })
    }

    /// The nodes linked to `node`, either way, in the order of their links, each once.
    pub fn neighbours(&self, node: u32) -> Vec<u32> {
        let mut out = Vec::new();
        for link in &self.links {
            let other = match (link.from == node, link.to) {
                (true, Some(to)) => to,
                (false, Some(to)) if to == node => link.from,
                _ => continue,
            };
            if other != node && !out.contains(&other) {
                out.push(other);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small() -> Structure {
        let ifc = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4X3_ADD2'));\nENDSEC;\nDATA;\n\
            #1=IFCPROJECT('0aaaaaaaaaaaaaaaaaaaa1',$,'Project',$,$,$,$,$,$);\n\
            #2=IFCBUILDING('0aaaaaaaaaaaaaaaaaaaa2',$,'Building',$,$,$,$,$,$,$,$,$);\n\
            #3=IFCBUILDINGSTOREY('0aaaaaaaaaaaaaaaaaaaa3',$,'Ground floor',$,$,$,$,$,$,0.);\n\
            #4=IFCWALL('0aaaaaaaaaaaaaaaaaaaa4',$,'Wall A','outer',$,$,$,'W1',$);\n\
            #5=IFCWALLTYPE('0aaaaaaaaaaaaaaaaaaaa5',$,'Brick 100',$,$,$,$,$,$,.STANDARD.);\n\
            #6=IFCMATERIAL('Brick',$,$);\n\
            #10=IFCRELAGGREGATES('0aaaaaaaaaaaaaaaaaaa10',$,$,$,#1,(#2));\n\
            #11=IFCRELAGGREGATES('0aaaaaaaaaaaaaaaaaaa11',$,$,$,#2,(#3));\n\
            #12=IFCRELCONTAINEDINSPATIALSTRUCTURE('0aaaaaaaaaaaaaaaaaaa12',$,$,$,(#4),#3);\n\
            #13=IFCRELDEFINESBYTYPE('0aaaaaaaaaaaaaaaaaaa13',$,$,$,(#4),#5);\n\
            #14=IFCRELASSOCIATESMATERIAL('0aaaaaaaaaaaaaaaaaaa14',$,$,$,(#4),#6);\n\
            #20=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('REI 60, tested'),$);\n\
            #22=IFCPROPERTYSET('0aaaaaaaaaaaaaaaaaaa22',$,'Pset_WallCommon',$,(#20));\n\
            #23=IFCRELDEFINESBYPROPERTIES('0aaaaaaaaaaaaaaaaaaa23',$,$,$,(#4),#22);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
        Structure::read_step("small.ifc", ifc.as_bytes()).expect("an IFC file")
    }

    #[test]
    fn a_wall_is_a_card_with_its_properties_and_a_row_for_each_link_named_after_its_relation() {
        let s = small();
        let wall = s.index["#4"];
        let card = s.card(wall).expect("a card");
        assert_eq!((card.title.as_str(), card.class.as_deref()), ("Wall A", Some("IfcWall")));
        let tag = card.rows.iter().find(|r| r.key == "Tag").expect("its tag");
        assert_eq!((tag.aspect, tag.value.as_str(), tag.wire), (Aspect::Properties, "W1", None));
        // its property set is a node of its own, one link away, and holds the fire rating
        let set = s.card(s.index["#22"]).expect("the property set");
        assert!(set.rows.iter().any(|r| r.key == "FireRating" && r.value == "REI 60, tested"), "{:?}", set.rows);
        // out to its type, its material, and in from the storey that contains it
        let wires: Vec<(Relation, bool, &str)> = card.rows.iter().filter_map(|r| r.wire.map(|w| (w.relation, w.outgoing, r.value.as_str()))).collect();
        assert!(wires.contains(&(Relation::Type, true, "Brick 100")), "{wires:?}");
        assert!(wires.contains(&(Relation::Material, true, "Brick")), "{wires:?}");
        assert!(wires.contains(&(Relation::Contains, false, "Ground floor")), "{wires:?}");
        // the aspects come in their order: properties before the links
        let aspects: Vec<Aspect> = card.rows.iter().map(|r| r.aspect).collect();
        assert!(aspects.windows(2).all(|w| w[0] <= w[1]) || aspects.iter().position(|a| *a == Aspect::Properties) < aspects.iter().position(|a| *a == Aspect::Relation), "{aspects:?}");
        assert!(s.card(9999).is_none());
    }

    #[test]
    fn neighbours_are_the_nodes_linked_either_way_each_once() {
        let s = small();
        let at = |p: &str| s.index[p];
        let mut next = s.neighbours(at("#4"));
        next.sort();
        let mut want = vec![at("#3"), at("#5"), at("#6"), at("#22")];
        want.sort();
        assert_eq!(next, want);
        assert_eq!(s.neighbours(at("#1")), vec![at("#2")]);
    }

    #[test]
    fn when_an_element_is_planned_and_what_it_costs_are_aspects_of_their_own() {
        let aspect = |name: &str| aspect_of(&format!("bsi::ifc::prop::{name}"));
        assert_eq!(aspect("PlannedStart"), (Aspect::Planning, "PlannedStart".into()));
        assert_eq!(aspect("Cost"), (Aspect::Costs, "Cost".into()));
        assert_eq!(aspect("Supplier"), (Aspect::Properties, "Supplier".into()));
    }
}
