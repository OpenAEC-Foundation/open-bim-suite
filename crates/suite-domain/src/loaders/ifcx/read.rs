//! The text of an IFCX file as its header, imports and nodes, read in one pass. What `inherits`
//! holds keeps the order of the file, as the later one wins; the numbers of a shape go straight
//! into rows of numbers, a tenth of what they take as JSON values; and a value of the wrong kind
//! costs that value, not the file. (The document model the OpenAEC programs share, `ifcx-core`,
//! does none of these three; it stays the one that writes.)

use super::notes::{self, Notes};
use glam::DVec3;
use serde::de::{DeserializeSeed, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;
use std::rc::Rc;

/// A file as it stands.
#[derive(Default)]
pub struct File {
    pub header: Value,
    /// The `uri` of each import, in order: the later stronger.
    pub imports: Vec<String>,
    pub nodes: Vec<Node>,
}

/// One node as it stands: names with what they say, in the order of the file.
#[derive(Default)]
pub struct Node {
    pub path: Rc<str>,
    /// `None` takes the child away.
    pub children: Vec<(Rc<str>, Option<Rc<str>>)>,
    /// `None` takes the inheritance away.
    pub inherits: Vec<(Rc<str>, Option<Rc<str>>)>,
    pub attributes: Vec<(Rc<str>, Attribute)>,
}

/// The value of an attribute, shared by every node that has it by inheritance.
#[derive(Clone, Debug)]
pub enum Attribute {
    Value(Rc<Value>),
    /// The points and faces of a mesh, a curve or a point cloud.
    Shape(Rc<Shape>),
}

impl Attribute {
    /// Its JSON value; none for a shape and for `null`.
    pub fn value(&self) -> Option<&Value> {
        match self {
            Self::Value(value) if !value.is_null() => Some(value),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Value(value) if value.is_null())
    }
}

/// The numbers of a shape. A point or a corner that is no number keeps its place (as what is no
/// number, or as -1), so what is counted from the first one stays right.
#[derive(Default, Debug)]
pub struct Shape {
    pub points: Vec<DVec3>,
    pub indices: Vec<i64>,
    /// The number of corners of each face, or of points of each curve; none given: empty.
    pub counts: Vec<i64>,
    /// The faces, by number, that are holes in the others.
    pub holes: Vec<i64>,
    pub normals: Vec<DVec3>,
    /// The colours of a cloud, 0 to 1.
    pub colours: Vec<DVec3>,
    /// The colours of the points of a mesh, 0 to 255.
    pub rgba: Vec<[f64; 4]>,
    /// The same as runs: a number of points and their colour.
    pub runs: Vec<[f64; 5]>,
    /// Its faces go round clockwise.
    pub clockwise: bool,
}

/// The attributes that are read as a [`Shape`].
pub const MESH: &str = "usd::usdgeom::mesh";
pub const CURVES: &str = "usd::usdgeom::basiscurves";
pub const POINTS: &str = "points::array";

/// The file a text holds.
pub fn file(bytes: &[u8], notes: &mut Notes) -> Result<File, String> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let context = Context { notes: RefCell::new(notes), names: RefCell::default() };
    let mut json = serde_json::Deserializer::from_slice(bytes);
    let read = FileOf(&context).deserialize(&mut json).and_then(|file| json.end().map(|()| file));
    read.map_err(|e| if e.is_eof() && !bytes.is_empty() { format!("not an IFCX file, or one that is cut off ({e})") } else { format!("not an IFCX file ({e})") })
}

/// What the parts of a file share while it is read.
struct Context<'a> {
    notes: RefCell<&'a mut Notes>,
    /// The names of attributes and children, each kept once: they repeat for every node.
    names: RefCell<HashSet<Rc<str>>>,
}

impl Context<'_> {
    fn name(&self, text: &str) -> Rc<str> {
        let mut names = self.names.borrow_mut();
        if let Some(name) = names.get(text) {
            return name.clone();
        }
        let name: Rc<str> = text.into();
        names.insert(name.clone());
        name
    }

    /// Says that `what` is of the wrong kind.
    fn wrong(&self, what: &str) {
        self.notes.borrow_mut().say(&notes::WRONG, what);
    }
}

/// The attribute a name stands for: `bsi::ifc::v5a::class`, as earlier files have it, is
/// `bsi::ifc::class`.
fn canonical(name: &str) -> String {
    let versioned = name.strip_prefix("bsi::ifc::").and_then(|rest| rest.split_once("::"));
    match versioned {
        Some((version, rest)) if version.starts_with('v') && version[1..].starts_with(|c: char| c.is_ascii_digit()) => format!("bsi::ifc::{rest}"),
        _ => name.to_string(),
    }
}

/// The answers of a visitor to the kinds of value it is not made for: read past, and `$other`,
/// in which `$me` is the visitor.
macro_rules! otherwise {
    ($me:ident => $other:expr; $($kind:ident),*) => { $(otherwise!(@$kind $me $other);)* };
    (@numbers $me:ident $other:expr) => {
        fn visit_i64<E: Error>(self, _: i64) -> Result<Self::Value, E> { let $me = self; Ok($other) }
        fn visit_u64<E: Error>(self, _: u64) -> Result<Self::Value, E> { let $me = self; Ok($other) }
        fn visit_f64<E: Error>(self, _: f64) -> Result<Self::Value, E> { let $me = self; Ok($other) }
    };
    (@truth $me:ident $other:expr) => {
        fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> { let $me = self; Ok($other) }
    };
    (@text $me:ident $other:expr) => {
        fn visit_str<E: Error>(self, _: &str) -> Result<Self::Value, E> { let $me = self; Ok($other) }
    };
    (@null $me:ident $other:expr) => {
        fn visit_unit<E: Error>(self) -> Result<Self::Value, E> { let $me = self; Ok($other) }
    };
    (@list $me:ident $other:expr) => {
        fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
            while list.next_element::<IgnoredAny>()?.is_some() {}
            let $me = self;
            Ok($other)
        }
    };
    (@object $me:ident $other:expr) => {
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            let $me = self;
            Ok($other)
        }
    };
}

/// A seed that is its own visitor: it takes whatever kind of value stands there.
macro_rules! seed {
    ([$($life:lifetime),*] $seed:ident => $value:ty, $expecting:literal, { $($body:tt)* }) => {
        impl<'de, $($life),*> DeserializeSeed<'de> for $seed<$($life),*> {
            type Value = $value;
            fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<$value, D::Error> {
                from.deserialize_any(self)
            }
        }
        impl<'de, $($life),*> Visitor<'de> for $seed<$($life),*> {
            type Value = $value;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str($expecting)
            }
            $($body)*
        }
    };
}

struct FileOf<'c, 'n>(&'c Context<'n>);

seed!(['c, 'n] FileOf => File, "an object with a list of nodes, `data`", {
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<File, A::Error> {
        let (mut file, mut nodes) = (File::default(), None);
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "header" => {
                    file.header = map.next_value()?;
                    if !(file.header.is_object() || file.header.is_null()) {
                        self.0.wrong("header");
                    }
                }
                "imports" => match map.next_value::<Value>()? {
                    Value::Array(all) => {
                        for import in all {
                            // (an earlier layout has the address alone)
                            match import.get("uri").unwrap_or(&import).as_str() {
                                Some(uri) => file.imports.push(uri.trim().to_string()),
                                None => self.0.wrong("imports"),
                            }
                        }
                    }
                    Value::Null => {}
                    _ => self.0.wrong("imports"),
                },
                "data" => nodes = map.next_value_seed(NodesOf(self.0))?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        file.nodes = nodes.ok_or_else(|| Error::custom("it has no list of nodes, `data`"))?;
        Ok(file)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, _: A) -> Result<File, A::Error> {
        Err(Error::custom("it is a list, as the first drafts of IFC5 were; this reads the layout since, with `header` and `data`"))
    }
});

struct NodesOf<'c, 'n>(&'c Context<'n>);

seed!(['c, 'n] NodesOf => Option<Vec<Node>>, "a list of nodes", {
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
        let mut nodes = Vec::new();
        while let Some(node) = list.next_element_seed(NodeOf(self.0))? {
            nodes.extend(node);
        }
        Ok(Some(nodes))
    }
    otherwise!(_me => None; numbers, truth, text, null, object);
});

struct NodeOf<'c, 'n>(&'c Context<'n>);

seed!(['c, 'n] NodeOf => Option<Node>, "a node", {
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut node = Node::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "path" => {
                    if let Link::To(path) = map.next_value_seed(LinkOf)? {
                        node.path = path;
                    }
                }
                "children" => node.children = map.next_value_seed(LinksOf(self.0, "children"))?,
                "inherits" => node.inherits = map.next_value_seed(LinksOf(self.0, "inherits"))?,
                "attributes" => node.attributes = map.next_value_seed(AttributesOf(self.0))?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        if node.path.is_empty() {
            self.0.notes.borrow_mut().say(&notes::NAMELESS, "");
            return Ok(None);
        }
        Ok(Some(node))
    }
    otherwise!(me => { me.0.wrong("data"); None }; numbers, truth, text, null, list);
});

/// What stands where the path of a node belongs.
enum Link {
    To(Rc<str>),
    Null,
    Wrong,
}

struct LinkOf;

seed!([] LinkOf => Link, "the path of a node", {
    fn visit_str<E: Error>(self, path: &str) -> Result<Link, E> {
        Ok(Link::To(path.into()))
    }
    otherwise!(_me => Link::Null; null);
    otherwise!(_me => Link::Wrong; numbers, truth, list, object);
});

struct LinksOf<'c, 'n>(&'c Context<'n>, &'static str);

seed!(['c, 'n] LinksOf => Vec<(Rc<str>, Option<Rc<str>>)>, "names with the paths of nodes", {
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut links = Vec::new();
        while let Some(name) = map.next_key::<String>()? {
            match map.next_value_seed(LinkOf)? {
                Link::To(path) => links.push((self.0.name(&name), Some(path))),
                Link::Null => links.push((self.0.name(&name), None)),
                Link::Wrong => self.0.wrong(&format!("{}, {name}", self.1)),
            }
        }
        Ok(links)
    }
    otherwise!(_me => Vec::new(); null);
    otherwise!(me => { me.0.wrong(me.1); Vec::new() }; numbers, truth, text, list);
});

struct AttributesOf<'c, 'n>(&'c Context<'n>);

seed!(['c, 'n] AttributesOf => Vec<(Rc<str>, Attribute)>, "attributes by name", {
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut attributes = Vec::new();
        while let Some(name) = map.next_key::<String>()? {
            let name = self.0.name(&canonical(&name));
            let value = match &*name {
                MESH | CURVES | POINTS => map.next_value_seed(ShapeOf(self.0, &name))?,
                _ => Attribute::Value(Rc::new(map.next_value()?)),
            };
            attributes.push((name, value));
        }
        Ok(attributes)
    }
    otherwise!(_me => Vec::new(); null);
    otherwise!(me => { me.0.wrong("attributes"); Vec::new() }; numbers, truth, text, list);
});

struct ShapeOf<'c, 'n>(&'c Context<'n>, &'c str);

seed!(['c, 'n] ShapeOf => Attribute, "the points of a shape", {
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut shape = Shape::default();
        while let Some(key) = map.next_key::<String>()? {
            let mut wrong = 0;
            let mut numbers = |map: &mut A, width: usize| -> Result<Vec<f64>, A::Error> { map.next_value_seed(Rows { width, wrong: &mut wrong }) };
            match key.as_str() {
                "points" | "positions" => shape.points = triples(&numbers(&mut map, 3)?),
                "normals" => shape.normals = triples(&numbers(&mut map, 3)?),
                "colors" => shape.colours = triples(&numbers(&mut map, 3)?),
                "faceVertexIndices" => shape.indices = whole(&numbers(&mut map, 1)?),
                "faceVertexCounts" | "curveVertexCounts" => shape.counts = whole(&numbers(&mut map, 1)?),
                "holeIndices" => shape.holes = whole(&numbers(&mut map, 1)?),
                "openaec::vertexRGBA8" => shape.rgba = numbers(&mut map, 4)?.as_chunks().0.to_vec(),
                crate::export::ifcx::COLOUR_RUNS => shape.runs = numbers(&mut map, 5)?.as_chunks().0.to_vec(),
                "orientation" => shape.clockwise = map.next_value::<Value>()?.as_str() == Some("leftHanded"),
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            if wrong > 0 {
                self.0.notes.borrow_mut().count(&notes::WRONG, wrong, &format!("{}, {key}", self.1));
            }
        }
        Ok(Attribute::Shape(Rc::new(shape)))
    }
    otherwise!(_me => Attribute::Value(Rc::default()); null);
    otherwise!(me => { me.0.wrong(me.1); Attribute::Shape(Rc::default()) }; numbers, truth, text, list);
});

fn triples(numbers: &[f64]) -> Vec<DVec3> {
    numbers.as_chunks::<3>().0.iter().map(|p| DVec3::from_array(*p)).collect()
}

/// Whole numbers; what is none is -1, which no index and no count is.
fn whole(numbers: &[f64]) -> Vec<i64> {
    numbers.iter().map(|n| if n.fract() == 0.0 { *n as i64 } else { -1 }).collect()
}

/// The numbers of `[[a, b, c], ..]` or `[a, b, c, ..]`, `width` to a row: a longer row is cut
/// off, a shorter one filled up with what is no number.
struct Rows<'w> {
    width: usize,
    /// How many numbers or rows were none.
    wrong: &'w mut usize,
}

seed!(['w] Rows => Vec<f64>, "a list of numbers", {
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
        let mut all = Vec::new();
        // whether the numbers stand in rows, as the first item has it
        let mut rows = None;
        loop {
            let from = all.len();
            let Some(item) = list.next_element_seed(Item { all: &mut all, width: self.width })? else { break };
            // (of what is counted one by one, an item that is wrong is one number)
            let rows = *rows.get_or_insert(item == Stood::Row || (item == Stood::Wrong && self.width > 1));
            let right = if rows { Stood::Row } else { Stood::Number };
            if item != right {
                *self.wrong += 1;
                all.truncate(from);
                all.resize(from + if rows { self.width } else { 1 }, f64::NAN);
            }
        }
        Ok(all)
    }
    otherwise!(_me => Vec::new(); null);
    otherwise!(me => { *me.wrong += 1; Vec::new() }; numbers, truth, text, object);
});

/// What an item of a list of numbers is.
#[derive(PartialEq, Clone, Copy)]
enum Stood {
    Number,
    Row,
    Wrong,
}

struct Item<'a> {
    all: &'a mut Vec<f64>,
    width: usize,
}

seed!(['a] Item => Stood, "a number or a row of them", {
    fn visit_f64<E: Error>(self, n: f64) -> Result<Stood, E> {
        self.all.push(n);
        Ok(Stood::Number)
    }
    fn visit_i64<E: Error>(self, n: i64) -> Result<Stood, E> {
        self.visit_f64(n as f64)
    }
    fn visit_u64<E: Error>(self, n: u64) -> Result<Stood, E> {
        self.visit_f64(n as f64)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Stood, A::Error> {
        let until = self.all.len() + self.width;
        let mut right = true;
        while let Some(n) = list.next_element_seed(Number)? {
            right &= n.is_some();
            if self.all.len() < until {
                self.all.push(n.unwrap_or(f64::NAN));
            }
        }
        // (a point of two numbers is none; a fourth number of one is let go)
        right &= self.all.len() == until;
        self.all.resize(until, f64::NAN);
        Ok(if right { Stood::Row } else { Stood::Wrong })
    }
    otherwise!(_me => Stood::Wrong; truth, text, null, object);
});

struct Number;

seed!([] Number => Option<f64>, "a number", {
    fn visit_f64<E: Error>(self, n: f64) -> Result<Self::Value, E> {
        Ok(Some(n))
    }
    fn visit_i64<E: Error>(self, n: i64) -> Result<Self::Value, E> {
        Ok(Some(n as f64))
    }
    fn visit_u64<E: Error>(self, n: u64) -> Result<Self::Value, E> {
        Ok(Some(n as f64))
    }
    otherwise!(_me => None; truth, text, null, list, object);
});
