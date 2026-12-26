#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A property of a class: its property set, its name as IFC writes it, and what it is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub set: String,
    pub code: String,
    pub name: String,
}

#[cfg(all(feature = "validator", not(target_arch = "wasm32")))]
/// A class of the dictionary: its code as IFC writes it (`IfcWall`), and what it is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Class {
    pub code: String,
    pub name: String,
}
