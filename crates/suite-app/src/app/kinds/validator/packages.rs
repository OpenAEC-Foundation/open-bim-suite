use crate::app::kinds::validator::state::Side;
use crate::app::kinds::validator::inform::Key;
use crate::app::kinds::validator::work_packages::InputStatus;
use crate::app::kinds::validator::work_packages::Member;
use crate::app::kinds::validator::work_packages::Stage;
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
pub struct Panel {
    pub active: Option<usize>,
    pub name: String,
    pub label: String,
    pub reference: String,
    pub subject: String,
    pub indexed: Option<u64>,
    pub items: BTreeMap<u64, Item>,
    pub resolved: BTreeMap<Member, u64>,
    pub candidates: Vec<u64>,
    pub page: usize,
    pub hidden: HashSet<u64>,
    /// The group of the package open lies over the 3D view.
    pub group_shown: bool,
}

pub struct Item {
    pub key: Member,
    pub name: String,
    pub steel: bool,
}

#[derive(Debug, Clone)]
pub enum Action {
    Name(String),
    Create,
    Open(usize),
    Steel(bool),
    Page(usize),
    AddSelection,
    RemoveSelection,
    Preview(u64),
    Confirm(u64),
    ShowMembers,
    Label(String),
    Reference(String),
    AddInput,
    InputStatus(usize, InputStatus),
    Subject(String),
    Link(usize),
    Agree(usize, bool),
    Status(Stage),
    Supersede,
    Replace,
    ClearSwap,
    /// The group: what it takes, by which property and value; the steel of the models.
    GroupSide(Side),
    GroupKey(Key),
    GroupValue(String),
    GroupSteel,
    /// Over the view, or off again.
    GroupShow,
    /// Its elements into the package.
    GroupAdd,
    /// Kept as a view of the rule set.
    GroupKeep,
    /// The package's elements by type, with how many and their quantities, for buying them.
    Quantities,
}
