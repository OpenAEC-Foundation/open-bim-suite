/// The drains a slab falls to.
#[derive(Debug, Clone)]
pub enum FallMessage {
    /// The clicks that follow place drains, or do so no more.
    Place,
    Remove(usize),
    /// The fall being typed (percent), and taking it over.
    Typed(String),
    Apply,
    /// The underside falls along.
    Even(bool),
}
