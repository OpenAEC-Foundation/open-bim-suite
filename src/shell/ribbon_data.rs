/// What a ribbon group is known by in the settings: its first command.
pub(super) fn group_key(group: &(&'static str, Vec<RibbonPart>)) -> &'static str {
    match group.1.first() {
        Some(RibbonPart::Large(id)) => id,
        Some(RibbonPart::Smalls(ids)) => ids.first().copied().unwrap_or(""),
        None => "",
    }
}

/// A part of a ribbon group: its main command large, or a column of small ones.
pub(super) enum RibbonPart {
    Large(&'static str),
    Smalls(Vec<&'static str>),
}

/// From what width of the window the title bar names the products to come.
pub(super) const SOON_WIDTH: f32 = 1410.0;
/// How much of the title bar the switch between the products takes at most.
pub(super) const PRODUCTS_SHARE: f32 = 0.5;
/// The products to come, named on the switch but not to be chosen yet.
pub(super) const SOON: [&str; 1] = ["Requirements"];

/// The side of a small ribbon button that shows its icon only (a narrow window).
pub(super) const RIBBON_ICON: f32 = 22.0;
