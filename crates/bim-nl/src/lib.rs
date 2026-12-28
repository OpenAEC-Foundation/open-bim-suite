//! The extension for the Netherlands: what the Dutch national annexes say where a Eurocode
//! leaves it to a country. Headless; the suite shows it while the extension is switched on.
//!
//! So far the concrete cover ([`cover`]), the least sizes of a stair ([`stair`]) and the least
//! ventilation of the rooms of a dwelling ([`air`]).

pub mod air;
pub mod cover;
pub mod stair;
