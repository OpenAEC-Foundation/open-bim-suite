//! What a topic refers to beside its comments and viewpoints: the models it is about, links,
//! documents, a piece of a model and other topics. Nothing is done with them here; they are kept
//! so that a topic another tool made does not lose them when it is changed.

use crate::escape;
use roxmltree::Node;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct References {
    /// The number the server the topic comes from gave it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub server_id: String,
    /// The models the topic is about.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<Model>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<Snippet>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Document>,
    /// The guids of topics that have to do with it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<String>,
}

/// A model file a topic is about.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Model {
    /// The GlobalId of its IfcProject.
    pub project: String,
    /// The GlobalId of the part of the building it is about.
    pub part: String,
    pub external: bool,
    pub name: String,
    pub date: String,
    pub reference: String,
}

/// A piece of a model or of another file that goes with a topic.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Snippet {
    pub kind: String,
    pub external: bool,
    pub reference: String,
    pub schema: String,
}

/// A document that goes with a topic: in the archive, by its path from the topic's folder, or
/// elsewhere, by its address.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Document {
    pub guid: String,
    pub external: bool,
    pub reference: String,
    pub description: String,
}

/// Where BCF 3.0 keeps the documents of an archive, seen from a topic's folder.
const DOCUMENTS: &str = "../documents/";

fn text(node: Node, name: &str) -> String {
    node.children().find(|n| n.has_tag_name(name)).and_then(|n| n.text()).unwrap_or("").trim().to_owned()
}

fn attribute(node: Node, name: &str) -> String {
    // (2.1 writes `isExternal`, 3.0 `IsExternal`)
    node.attributes().find(|a| a.name().eq_ignore_ascii_case(name)).map(|a| a.value().trim().to_owned()).unwrap_or_default()
}

fn external(node: Node, or: bool) -> bool {
    match attribute(node, "IsExternal").to_ascii_lowercase().as_str() {
        "true" | "1" => true,
        "false" | "0" => false,
        _ => or,
    }
}

fn tag(name: &str, value: &str) -> String {
    if value.is_empty() { String::new() } else { format!("<{name}>{}</{name}>", escape(value)) }
}

fn attributes(list: &[(&str, &str)]) -> String {
    list.iter().filter(|(_, value)| !value.is_empty()).map(|(name, value)| format!(" {name}=\"{}\"", escape(value))).collect()
}

impl References {
    pub fn is_empty(&self) -> bool {
        *self == References::default()
    }

    /// Those of a markup, of BCF 2.x or 3.0: `root` is its whole, `topic` the topic in it.
    pub(crate) fn read(root: Node, topic: Node) -> References {
        // a list of its own in 3.0, one after the other in 2.x
        let each = |name: &'static str| topic.descendants().filter(move |n| n.has_tag_name(name));
        References {
            server_id: attribute(topic, "ServerAssignedId"),
            models: root
                .children()
                .filter(|n| n.has_tag_name("Header"))
                .flat_map(|header| header.descendants().filter(|n| n.has_tag_name("File")))
                .map(|n| Model { project: attribute(n, "IfcProject"), part: attribute(n, "IfcSpatialStructureElement"), external: external(n, true), name: text(n, "Filename"), date: text(n, "Date"), reference: text(n, "Reference") })
                .collect(),
            links: each("ReferenceLink").filter_map(|n| n.text()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect(),
            snippet: each("BimSnippet").next().map(|n| Snippet { kind: attribute(n, "SnippetType"), external: external(n, false), reference: text(n, "Reference"), schema: text(n, "ReferenceSchema") }),
            // (2.0 names each document and topic as 3.0 names the list of them)
            documents: topic
                .descendants()
                .filter(|n| n.has_tag_name("DocumentReference") || (n.has_tag_name("DocumentReferences") && !text(*n, "ReferencedDocument").is_empty()))
                .map(|n| {
                    let (inside, url) = (text(n, "DocumentGuid"), text(n, "Url"));
                    let (external, reference) = if !inside.is_empty() {
                        (false, format!("{DOCUMENTS}{inside}"))
                    } else if !url.is_empty() {
                        (true, url)
                    } else {
                        (external(n, false), text(n, "ReferencedDocument"))
                    };
                    Document { guid: attribute(n, "Guid"), external, reference, description: text(n, "Description") }
                })
                .collect(),
            related: each("RelatedTopic").chain(each("RelatedTopics")).map(|n| attribute(n, "Guid")).filter(|g| !g.is_empty()).collect(),
        }
    }

    /// The models, as they stand before the topic.
    pub(crate) fn header(&self, three: bool) -> String {
        if self.models.is_empty() {
            return String::new();
        }
        let files: String = self
            .models
            .iter()
            .map(|m| {
                let of = attributes(&[("IfcProject", &m.project), ("IfcSpatialStructureElement", &m.part), (if three { "IsExternal" } else { "isExternal" }, if m.external { "true" } else { "false" })]);
                format!("<File{of}>{}{}{}</File>", tag("Filename", &m.name), tag("Date", &m.date), tag("Reference", &m.reference))
            })
            .collect();
        if three { format!("<Header><Files>{files}</Files></Header>") } else { format!("<Header>{files}</Header>") }
    }

    /// The attribute of the topic (3.0 only).
    pub(crate) fn number(&self, three: bool) -> String {
        if three { attributes(&[("ServerAssignedId", &self.server_id)]) } else { String::new() }
    }

    /// The links, as they stand before the topic's title.
    pub(crate) fn before_title(&self, three: bool) -> String {
        let links: String = self.links.iter().map(|l| tag("ReferenceLink", l)).collect();
        if three && !links.is_empty() { format!("<ReferenceLinks>{links}</ReferenceLinks>") } else { links }
    }

    /// The rest, as it stands after the topic's description.
    pub(crate) fn after_description(&self, three: bool) -> String {
        let is_external = if three { "IsExternal" } else { "isExternal" };
        let mut out = String::new();
        if let Some(s) = &self.snippet {
            let of = attributes(&[("SnippetType", &s.kind), (is_external, if s.external { "true" } else { "false" })]);
            out += &format!("<BimSnippet{of}><Reference>{}</Reference>{}</BimSnippet>", escape(&s.reference), tag("ReferenceSchema", &s.schema));
        }
        let documents: String = self
            .documents
            .iter()
            .map(|d| {
                let of = attributes(&[("Guid", &d.guid)]);
                let at = match (three, d.reference.strip_prefix(DOCUMENTS)) {
                    (true, Some(guid)) if uuid::Uuid::parse_str(guid).is_ok() => tag("DocumentGuid", guid),
                    (true, _) => tag("Url", &d.reference),
                    (false, _) => tag("ReferencedDocument", &d.reference),
                };
                let of = if three { of } else { of + &attributes(&[(is_external, if d.external { "true" } else { "false" })]) };
                format!("<DocumentReference{of}>{at}{}</DocumentReference>", tag("Description", &d.description))
            })
            .collect();
        let related: String = self.related.iter().map(|guid| format!("<RelatedTopic Guid=\"{}\"/>", escape(guid))).collect();
        for (list, all) in [("DocumentReferences", documents), ("RelatedTopics", related)] {
            out += &if three && !all.is_empty() { format!("<{list}>{all}</{list}>") } else { all };
        }
        out
    }
}
