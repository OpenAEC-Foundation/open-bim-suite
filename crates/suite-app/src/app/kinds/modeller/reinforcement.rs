use bim_core::{
    reinforcement::Area, ElementId,
};
use glam::DVec2;

#[derive(Clone, Debug)]
pub enum Action {
    Select(ElementId, String),
    Edit(ElementId, String),
    Hairpins(ElementId),
    Redraw,
    Finish,
    Cancel,
    Parameter(usize, String),
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub wall: ElementId,
    pub area: Area,
    pub drawing: bool,
    pub cursor: Option<DVec2>,
    pub held: Option<usize>,
    pub error: Option<&'static str>,
    pub params: [String; 4],
}
