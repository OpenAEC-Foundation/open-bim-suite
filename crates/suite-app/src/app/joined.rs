//! Which connection type of the library a join is of, and what the type makes it.
//!
//! A join of the model keeps a copy of what its type says (its kind with its sizes, how its
//! edges are finished, its stiffness), so it is whole without the library, and the key of the
//! type it was given (`ConnectionDef::type_id`). While it is as its type makes it, it follows a
//! change of the type; one that is given sizes of its own lets its type go.
//!
//! A join that was never given a type (one the model made itself, or one of an older file) is of
//! the first type that does just what it does: it takes the key of that type when the type
//! changes, and follows it from then on.

use bim_core::join::{BasePlate, Bend, Cap, Coupling, EndPlate, FinPlate, Tee, Transition};
use bim_core::{ConnectionDef, ConnectionKind, EdgePiece, Element, ElementId, Model, PlanarDef, ProfileDef, Shape};
use bim_library::connection::{Between, ConnectionType, EdgeFinish, Family, Recipe};
use bim_library::joint::{Form, Param};
use bim_library::link::{self, LinkKind};
use bim_library::{HatchKind, Library};

/// What the kernel makes of a recipe.
pub fn kind(recipe: &Recipe) -> ConnectionKind {
    match *recipe {
        Recipe::Butt => ConnectionKind::Butt,
        Recipe::Mitre => ConnectionKind::Mitre,
        Recipe::Cut => ConnectionKind::Cut,
        Recipe::Steps => ConnectionKind::Steps,
        Recipe::ButtToProfile => ConnectionKind::ButtToProfile,
        Recipe::EndPlate { thickness, margin, bolt, hole, rows, follows_profile } => ConnectionKind::EndPlate(EndPlate { thickness, margin, bolt, hole, rows, follows_profile, weld: EndPlate::default().weld }),
        Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows } => ConnectionKind::FinPlate(FinPlate { thickness, gap, edge, bolt, hole, rows, weld: FinPlate::default().weld }),
        Recipe::Splice { thickness, margin, bolt, hole, rows } => ConnectionKind::Splice(EndPlate { thickness, margin, bolt, hole, rows, follows_profile: false, weld: EndPlate::default().weld }),
        Recipe::BasePlate { thickness, margin, grout, bolt, hole, length } => ConnectionKind::BasePlate(BasePlate { thickness, margin, grout, bolt, hole, length, weld: BasePlate::default().weld }),
        Recipe::Bend { radius, role } => ConnectionKind::Bend(Bend { radius, ..Bend::of(bim_core::LinearRole::of_library(role)) }),
        Recipe::Tee { length, role } => ConnectionKind::Tee(Tee { length, ..Tee::of(bim_core::LinearRole::of_library(role)) }),
        Recipe::Transition { length, role } => ConnectionKind::Transition(Transition { length, ..Transition::of(bim_core::LinearRole::of_library(role)) }),
        // (a type says nothing of which end it closes: a cap stays on the end it is on)
        Recipe::Cap { length, role } => ConnectionKind::Cap(Cap { length, ..Cap::of(bim_core::LinearRole::of_library(role)) }),
        Recipe::Coupling { length, role } => ConnectionKind::Coupling(Coupling { length, ..Coupling::of(bim_core::LinearRole::of_library(role)) }),
        // (a type of the library says nothing of welds: its plate is welded as the kernel's own)
        // a line join: square is the butt (its first runs through), the others the mitre with their
        // finish set (see [`line`])
        Recipe::LineJoin { finish: EdgeFinish::Square, .. } => ConnectionKind::Butt,
        Recipe::LineJoin { .. } => ConnectionKind::Mitre,
        Recipe::Joint(j) => ConnectionKind::Joint(j),
    }
}

/// The recipe of what a join does; none for two elements kept apart, which is no connection.
pub fn recipe(kind: &ConnectionKind) -> Option<Recipe> {
    Some(match *kind {
        ConnectionKind::Butt => Recipe::Butt,
        ConnectionKind::Mitre => Recipe::Mitre,
        ConnectionKind::Cut => Recipe::Cut,
        ConnectionKind::Steps => Recipe::Steps,
        ConnectionKind::ButtToProfile => Recipe::ButtToProfile,
        ConnectionKind::EndPlate(EndPlate { thickness, margin, bolt, hole, rows, follows_profile, .. }) => Recipe::EndPlate { thickness, margin, bolt, hole, rows, follows_profile },
        ConnectionKind::FinPlate(FinPlate { thickness, gap, edge, bolt, hole, rows, .. }) => Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows },
        ConnectionKind::Splice(EndPlate { thickness, margin, bolt, hole, rows, .. }) => Recipe::Splice { thickness, margin, bolt, hole, rows },
        ConnectionKind::BasePlate(BasePlate { thickness, margin, grout, bolt, hole, length, .. }) => Recipe::BasePlate { thickness, margin, grout, bolt, hole, length },
        ConnectionKind::Bend(Bend { radius, role, .. }) => Recipe::Bend { radius, role: role.library_role()? },
        ConnectionKind::Tee(Tee { length, role, .. }) => Recipe::Tee { length, role: role.library_role()? },
        ConnectionKind::Transition(Transition { length, role, .. }) => Recipe::Transition { length, role: role.library_role()? },
        ConnectionKind::Cap(Cap { length, role, .. }) => Recipe::Cap { length, role: role.library_role()? },
        ConnectionKind::Coupling(Coupling { length, role }) => Recipe::Coupling { length, role: role.library_role()? },
        // (which end of a member it stands on is no part of its type)
        ConnectionKind::Joint(j) => Recipe::Joint(j.with(Param::AtStart, 0.0)),
        // (the library has no gusset plates yet: one keeps the sizes it was made with)
        ConnectionKind::Apart | ConnectionKind::Gusset(_) => return None,
    })
}

/// The line join properties of a recipe: its edge finish, bevel distance, gap and depth let in, for a
/// line join of planar elements; plain for every other. (Which layers meet core to core is of the
/// elements: see [`as_type_makes`].)
pub fn line(recipe: &Recipe) -> bim_core::LineJoin {
    let Recipe::LineJoin { finish, bevel, gap, rebate, wrapped, .. } = *recipe else { return bim_core::LineJoin::default() };
    let finish = match finish {
        EdgeFinish::Square => bim_core::EdgeFinish::Square,
        EdgeFinish::Mitre => bim_core::EdgeFinish::Mitre,
        EdgeFinish::Bevel => bim_core::EdgeFinish::Bevel,
        EdgeFinish::Lap => bim_core::EdgeFinish::Lap,
    };
    bim_core::LineJoin { finish: Some(finish), bevel, gap, rebate, wrapped, ..Default::default() }
}

/// The profile a recipe lays along the edge of two planar elements, of `material`.
fn edge(recipe: &Recipe, material: Option<String>) -> Option<EdgePiece> {
    let Recipe::LineJoin { post: Some([width, height]), .. } = *recipe else { return None };
    Some(EdgePiece { profile: ProfileDef::Rectangle { width, height }, material })
}

/// The layer of `p` that carries, by what `library` says of its materials: of the layers that are
/// no insulation, no board and no cavity the thickest, brickwork (a facing) after the others. The
/// one layer of an element without a build-up.
pub fn core_layer(library: &Library, p: &PlanarDef) -> Option<u8> {
    let Some(b) = &p.build_up else { return Some(0) };
    let rank = |l: &bim_core::LayerDef| match library.material(&l.material).map(|m| m.hatch) {
        _ if l.cavity => None,
        Some(HatchKind::Insulation | HatchKind::Gypsum | HatchKind::Air) => None,
        Some(HatchKind::Brick) => Some(1),
        None | Some(HatchKind::Generic) => Some(2),
        Some(_) => Some(0),
    };
    let ranked = b.layers.iter().enumerate().filter_map(|(k, l)| Some((rank(l)?, l.thickness, k)));
    let best = ranked.min_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)))?;
    u8::try_from(best.2).ok()
}

/// The layers of the first two members of `c` that carry; none where one of them has none.
pub fn cores(model: &Model, library: &Library, c: &ConnectionDef) -> Option<[u8; 2]> {
    let of = |id: ElementId| match &model.get(id)?.shape {
        Shape::Planar(p) => core_layer(library, p),
        _ => None,
    };
    Some([of(c.primary)?, of(c.secondary)?])
}

/// The recipe of a join of two planar elements: a line join with the finish it is made with, the
/// bevel distance and the gap it sets, how the one goes into the other and the profile along them.
pub fn line_recipe(c: &bim_core::ConnectionDef) -> Recipe {
    let finish = match c.finish() {
        bim_core::EdgeFinish::Square => EdgeFinish::Square,
        bim_core::EdgeFinish::Mitre => EdgeFinish::Mitre,
        bim_core::EdgeFinish::Bevel => EdgeFinish::Bevel,
        bim_core::EdgeFinish::Lap => EdgeFinish::Lap,
    };
    let post = match c.edge.as_ref().map(|e| &e.profile) {
        Some(ProfileDef::Rectangle { width, height }) => Some([*width, *height]),
        _ => None,
    };
    Recipe::LineJoin { finish, bevel: c.line.bevel, gap: c.line.gap, rebate: c.line.rebate, core: c.line.core.is_some(), wrapped: c.line.wrapped, post }
}

/// The connection a join of two planar elements gets from `recipe`: its kind and its line join
/// properties, between `primary` (which runs through where it is square) and `secondary`.
pub fn line_join(recipe: &Recipe, primary: bim_core::ElementId, secondary: bim_core::ElementId) -> bim_core::ConnectionDef {
    bim_core::ConnectionDef { line: line(recipe), edge: edge(recipe, None), ..bim_core::ConnectionDef::new(kind(recipe), primary, secondary) }
}

/// Whether a type is a connector: it is picked from the list of connectors, at the elements.
pub fn is_connector(t: &ConnectionType) -> bool {
    matches!(t.recipe, Recipe::Joint(_))
}

/// The types of `library` that stand between two planar elements: what a line join can be.
pub fn for_planars(library: &Library) -> impl Iterator<Item = &ConnectionType> {
    library.connection_types.iter().filter(|t| t.between == Between::Planars && !is_connector(t))
}

/// The types of `library` that stand between two members: what a join of two members can be.
pub fn for_members(library: &Library) -> impl Iterator<Item = &ConnectionType> {
    library.connection_types.iter().filter(|t| t.between == Between::Members && !is_connector(t))
}

/// The types of `library` a join that does `now` can be of: the caps for a cap, which has one
/// member; the other fittings for a join that is one (a bend, a tee, a transition or a coupling
/// between service runs), the others for every other join of two members.
pub fn for_join<'a>(library: &'a Library, now: &ConnectionKind) -> impl Iterator<Item = &'a ConnectionType> {
    let cap = |meeting: Option<bim_library::meeting::Meeting>| meeting == Some(bim_library::meeting::Meeting::Cap);
    let (fitting, capped) = (now.is_fitting(), cap(now.meeting()));
    // (one made of steps is for whatever meets, runs of a service too)
    for_members(library).filter(move |t| !capped && t.recipe == Recipe::Steps || t.recipe.is_fitting() == fitting && cap(t.recipe.meeting()) == capped)
}

/// The type of `library` a join that does `kind` is of: the first between two members with
/// that recipe, sizes and all. (One made of steps is known by its key or its steps, not by its kind.)
pub fn type_of<'a>(library: &'a Library, kind: &ConnectionKind) -> Option<&'a ConnectionType> {
    let recipe = recipe(kind).filter(|r| *r != Recipe::Steps)?;
    for_members(library).find(|t| t.recipe == recipe)
}

/// The type of `library` a join of two planar elements is of: the one it was given; else the
/// first line join of walls, floors and roofs with its finish and its gap, and with its bevel
/// distance where it is bevelled, of those that go into each other and have a profile along the
/// edge as it does; else the first of those that say nothing of a gap, nor of that. (A joint of
/// masonry, of a timber frame or of a finish says what it stands in: only a join that was given
/// one is of it.)
pub fn line_type_of<'a>(library: &'a Library, c: &bim_core::ConnectionDef) -> Option<&'a ConnectionType> {
    if c.kind == ConnectionKind::Apart {
        return None;
    }
    if let Some(given) = c.type_id.as_deref().and_then(|id| for_planars(library).find(|t| t.id == id)) {
        return Some(given);
    }
    let does = line_recipe(c);
    let now = line(&does);
    let into = |recipe: &Recipe| match *recipe {
        Recipe::LineJoin { rebate, core, wrapped, post, .. } => (rebate, core, wrapped, post),
        _ => (None, false, false, None),
    };
    let with = |gap: Option<f64>, wanted| {
        for_planars(library).filter(|t| t.family == Family::Planar).find(|t| {
            let of = line(&t.recipe);
            of.finish == now.finish && of.gap == gap && into(&t.recipe) == wanted && (of.finish != Some(bim_core::EdgeFinish::Bevel) || of.bevel == now.bevel)
        })
    };
    [into(&does), (None, false, false, None)].into_iter().find_map(|wanted| with(now.gap, wanted).or_else(|| with(None, wanted)))
}

/// Whether what `c` joins are planar elements, all of them; a framed system among them is one too.
pub fn of_planars(model: &Model, c: &ConnectionDef) -> bool {
    use bim_core::BaseKind::{Planar, System};
    let is = |of: fn(bim_core::BaseKind) -> bool| c.members().filter(move |id| model.get(*id).is_some_and(|e| of(e.base()))).count();
    is(|b| b == Planar) > 0 && is(|b| matches!(b, Planar | System)) == c.members().count()
}

/// The type of `library` that join `c` of `model` is of: the one it was given, else the first
/// that does what it does, sizes, finish and stiffness; none where its sizes are its own.
pub fn type_of_join<'a>(library: &'a Library, model: &Model, c: &ConnectionDef) -> Option<&'a ConnectionType> {
    if let Some(given) = c.type_id.as_deref().and_then(|id| library.connection_type(id)) {
        return Some(given);
    }
    let connector = matches!(c.kind, ConnectionKind::Joint(_));
    if c.kind != ConnectionKind::Cut && !connector && of_planars(model, c) {
        return line_type_of(library, c);
    }
    let does = recipe(&c.kind)?;
    library.connection_types.iter().find(|t| (connector || t.between != Between::Planars) && t.recipe == does && t.steps == c.steps && t.stiffness == c.stiffness)
}

/// The type of `library` that fitting `e` of `model` is of (see [`type_of_join`]): it may say what
/// the fitting loses and the number it is ordered by, where neither is said of the fitting itself.
/// None for what is no fitting of a service.
pub fn type_of_fitting<'a>(library: &'a Library, model: &Model, e: &Element) -> Option<&'a ConnectionType> {
    match &e.shape {
        Shape::Connection(c) if c.kind.is_fitting() => type_of_join(library, model, c),
        _ => None,
    }
}

/// Join `c` as the recipe of a type makes it, `kind`, `line` and `stiffness`: what the type does
/// not say (the end a cap is on, how a bend is made, the gap of a line join) stays as the join
/// has it. None when the recipe is not one for this join: a cut stays a cut, no other join
/// becomes a cap, an edge finish is for planar elements (`planars`) and only for those, and a
/// connector takes that of another for as many elements of the same material.
pub fn retyped(c: &ConnectionDef, planars: bool, kind: ConnectionKind, line: bim_core::LineJoin, stiffness: Option<f64>) -> Option<ConnectionDef> {
    match (kind, c.kind) {
        (ConnectionKind::Joint(made), ConnectionKind::Joint(now)) => {
            // (a strip on a support takes as many as lie on it)
            let made = if (made.form, now.form) == (Form::Infill, Form::Infill) { made.joining(now.members) } else { made };
            let kind = ConnectionKind::Joint(made.with(Param::AtStart, now.get(Param::AtStart)));
            return ((made.members, made.of) == (now.members, now.of)).then(|| ConnectionDef { kind, stiffness, ..c.clone() });
        }
        (ConnectionKind::Joint(_), _) | (_, ConnectionKind::Joint(_)) => return None,
        _ => {}
    }
    if c.kind == ConnectionKind::Cut || kind == ConnectionKind::Cut || planars != line.finish.is_some() {
        return None;
    }
    let line = if planars {
        let mut made = bim_core::LineJoin { finish: line.finish, bevel: line.bevel, wrapped: line.wrapped || c.line.wrapped, ..c.line };
        made.set_gap(line.gap.or(c.line.gap));
        if line.rebate.is_some() {
            (made.gap, made.core, made.rebate) = (None, None, line.rebate);
        }
        made
    } else {
        c.line
    };
    // a cap stays on the end it is on, which its type does not say; no other join becomes one
    let kind = match (kind, c.kind) {
        (ConnectionKind::Cap(cap), ConnectionKind::Cap(on)) => ConnectionKind::Cap(Cap { at_end: on.at_end, ..cap }),
        (ConnectionKind::Cap(_), _) | (_, ConnectionKind::Cap(_)) => return None,
        // (nor does one of a bend say how it is made)
        (ConnectionKind::Bend(bend), ConnectionKind::Bend(now)) => ConnectionKind::Bend(Bend { make: now.make, ..bend }),
        // (nor one of a tee how its branch leaves the run)
        (ConnectionKind::Tee(tee), ConnectionKind::Tee(now)) => ConnectionKind::Tee(Tee { make: now.make, turned: now.turned, ..tee }),
        // (nor one of a transition that it lies between two lines)
        (ConnectionKind::Transition(made), ConnectionKind::Transition(now)) => ConnectionKind::Transition(Transition { offset: now.offset, ..made }),
        // (nor one with a plate how it is welded)
        (ConnectionKind::EndPlate(plate), ConnectionKind::EndPlate(now)) => ConnectionKind::EndPlate(EndPlate { weld: now.weld, ..plate }),
        (ConnectionKind::FinPlate(plate), ConnectionKind::FinPlate(now)) => ConnectionKind::FinPlate(FinPlate { weld: now.weld, ..plate }),
        (ConnectionKind::Splice(plate), ConnectionKind::Splice(now)) => ConnectionKind::Splice(EndPlate { weld: now.weld, ..plate }),
        (ConnectionKind::BasePlate(plate), ConnectionKind::BasePlate(now)) => ConnectionKind::BasePlate(BasePlate { weld: now.weld, ..plate }),
        (kind, _) => kind,
    };
    // (what its steps are, its type says: see [`as_type_makes`])
    let steps = if kind == ConnectionKind::Steps { c.steps.clone() } else { Vec::new() };
    Some(ConnectionDef { kind, line, steps, stiffness, ..c.clone() })
}

/// Join `c` of `model` as type `t` of `library` makes it now; none when the type is not one for it.
/// One core to core lets the layers meet that carry in the build-ups the two have.
pub fn as_type_makes(model: &Model, library: &Library, c: &ConnectionDef, t: &ConnectionType) -> Option<ConnectionDef> {
    let mut made = retyped(c, of_planars(model, c), kind(&t.recipe), line(&t.recipe), t.stiffness)?;
    made.steps = t.steps.clone();
    if matches!(t.recipe, Recipe::LineJoin { core: true, .. }) {
        (made.line.gap, made.line.rebate, made.line.core) = (None, None, Some(cores(model, library, c)?));
    }
    if let Some(piece) = edge(&t.recipe, c.edge.as_ref().and_then(|e| e.material.clone())) {
        made.edge = Some(piece);
    }
    Some(made)
}

/// A join that is changed by hand from `before` to `now`: it lets the type it was given go when it
/// is no longer as that type makes it.
pub fn let_go(library: &Library, model: &Model, before: &ConnectionDef, now: &mut ConnectionDef) {
    if now.type_id.is_none() || now.type_id != before.type_id || (now.kind, now.line, now.stiffness, &now.edge) == (before.kind, before.line, before.stiffness, &before.edge) {
        return;
    }
    let given = now.type_id.as_deref().and_then(|id| library.connection_type(id));
    if given.and_then(|t| as_type_makes(model, library, now, t)).is_none_or(|made| made != *now) {
        now.type_id = None;
    }
}

/// The joins of `model` that were given no type (or one `library` lacks), each with the type it is
/// of by what it does.
pub fn untold(model: &Model, library: &Library) -> Vec<(ElementId, String)> {
    model
        .iter()
        .filter_map(|e| {
            let Shape::Connection(c) = &e.shape else { return None };
            let told = c.type_id.as_deref().is_some_and(|id| library.connection_type(id).is_some());
            Some((e.id, type_of_join(library, model, c).filter(|_| !told)?.id.clone()))
        })
        .collect()
}

/// Gives the joins of `untold` that are of type `id` its key, so they follow a change of it.
pub fn tell(model: &mut Model, untold: &[(ElementId, String)], id: &str) {
    for (join, _) in untold.iter().filter(|(_, of)| of == id) {
        let Some(mut e) = model.get(*join).cloned() else { continue };
        let Shape::Connection(c) = &mut e.shape else { continue };
        c.type_id = Some(id.to_string());
        let _ = model.replace(e);
    }
}

/// Makes connector `join` one of type `t`, when it was made just as the type says: one that was
/// made smaller, to fit what it joins, has sizes of its own. Whether it is of the type now.
pub fn give(model: &mut Model, library: &Library, join: ElementId, t: &ConnectionType) -> bool {
    let Some(mut e) = model.get(join).cloned() else { return false };
    let Shape::Connection(c) = &mut e.shape else { return false };
    let Some(made) = as_type_makes(model, library, c, t).filter(|made| made.kind == c.kind) else { return false };
    *c = ConnectionDef { type_id: Some(t.id.clone()), ..made };
    model.replace(e).is_ok()
}

/// Sees to it that `library`, a project's, has connection type `id`: taken from the general library
/// with what it is made of, and linked to it. False when neither has it.
pub fn take_general(library: &mut Library, id: &str) -> bool {
    if library.connection_type(id).is_some() {
        return true;
    }
    let Some(from) = link::source(link::GENERAL) else { return false };
    let Some(t) = from.connection_type(id).cloned() else { return false };
    let taken = library.bring_materials_of(from, LinkKind::Connection, id).and_then(|()| library.add_connection_type(t)).is_ok();
    taken && library.link_taken(link::GENERAL, from, id, id)
}

/// What join `e` of `model` is to become to be as type `id` of `library` is now: `None` when it is
/// not of that type, `Some(None)` when it is and is as the type is, `Some(Some(element))` when it
/// is to be made again.
pub(crate) fn due(e: &Element, model: &Model, library: &Library, id: &str) -> Option<Option<Element>> {
    let Shape::Connection(c) = &e.shape else { return None };
    let t = type_of_join(library, model, c).filter(|t| t.id == id)?;
    let made = as_type_makes(model, library, c, t).filter(|made| made != c);
    Some(made.map(|made| Element { shape: Shape::Connection(made), ..e.clone() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join(kind: ConnectionKind) -> ConnectionDef {
        ConnectionDef::new(kind, ElementId(1), ElementId(2))
    }

    #[test]
    fn a_type_leaves_a_join_what_the_type_does_not_say() {
        use bim_core::LinearRole as Run;
        let none = bim_core::LineJoin::default();
        // the end a cap is on and the weld of a plate stay, the sizes are the type's
        let start = join(ConnectionKind::Cap(Cap { at_end: false, ..Cap::of(Run::Duct) }));
        let longer = ConnectionKind::Cap(Cap { length: 0.05, ..Cap::of(Run::Duct) });
        assert!(matches!(retyped(&start, false, longer, none, None).unwrap().kind, ConnectionKind::Cap(c) if !c.at_end && c.length == 0.05));
        let welded = FinPlate { weld: FinPlate::default().weld + 0.002, ..FinPlate::default() };
        let thicker = ConnectionKind::FinPlate(FinPlate { thickness: 0.012, ..FinPlate::default() });
        assert!(matches!(retyped(&join(ConnectionKind::FinPlate(welded)), false, thicker, none, None).unwrap().kind, ConnectionKind::FinPlate(p) if p.weld == welded.weld && p.thickness == 0.012));
        // a gap the type says nothing of is the join's own; one it says is the type's
        let mut walls = join(ConnectionKind::Mitre);
        walls.line.gap = Some(0.01);
        let square = |gap| Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap, rebate: None, core: false, wrapped: false, post: None };
        let of = |recipe: Recipe| retyped(&walls, true, kind(&recipe), line(&recipe), None).unwrap().line.gap;
        assert_eq!((of(square(None)), of(square(Some(0.003)))), (Some(0.01), Some(0.003)));
        // what is not for this join leaves it alone
        assert!(retyped(&walls, true, ConnectionKind::Butt, none, None).is_none(), "a type of members between walls");
        assert!(retyped(&join(ConnectionKind::Cut), false, ConnectionKind::Butt, none, None).is_none(), "a cut stays a cut");
        assert!(retyped(&join(ConnectionKind::Butt), false, longer, none, None).is_none(), "no join becomes a cap");
    }

    #[test]
    fn a_connector_takes_the_sizes_of_its_type_and_keeps_the_end_it_is_on() {
        let j = |key: &str| bim_library::joint::entry(key).unwrap().joint;
        let none = bim_core::LineJoin::default();
        let flush = j("steel.end-plate.flush");
        let start = join(ConnectionKind::Joint(flush.with(Param::AtStart, 1.0)));
        assert_eq!(recipe(&start.kind), Some(Recipe::Joint(flush)));
        let thick = flush.with(Param::Thickness, 0.025);
        for planars in [false, true] {
            let made = retyped(&start, planars, ConnectionKind::Joint(thick), none, None).unwrap();
            assert_eq!(made.kind, ConnectionKind::Joint(thick.with(Param::AtStart, 1.0)));
        }
        assert!(retyped(&start, false, ConnectionKind::Joint(j("timber.tenon.beam")), none, None).is_none(), "of another material");
        assert!(retyped(&start, false, ConnectionKind::Butt, none, None).is_none() && retyped(&join(ConnectionKind::Butt), false, start.kind, none, None).is_none());
        // a project gets the type from the general library once, with its link
        let mut library = Library::starter();
        let before = library.connection_types.len();
        assert!(take_general(&mut library, "steel.end-plate.flush") && take_general(&mut library, "steel.end-plate.flush") && !take_general(&mut library, "no.such"));
        assert_eq!((library.connection_types.len(), library.link_of("steel.end-plate.flush").map(|l| l.broken)), (before + 1, Some(false)));
        // (it is not offered for a join that is no connector)
        assert!(for_members(&library).all(|t| !is_connector(t)));
    }

    #[test]
    fn a_join_lets_its_type_go_when_it_gets_sizes_of_its_own() {
        let (library, model) = (Library::starter(), Model::default());
        let fin = library.connection_type("steel.fin-plate.m20-3").expect("a type of the catalogue");
        let before = ConnectionDef { type_id: Some(fin.id.clone()), ..join(kind(&fin.recipe)) };
        let after = |change: fn(&mut ConnectionDef)| {
            let mut now = before.clone();
            change(&mut now);
            let_go(&library, &model, &before, &mut now);
            now.type_id
        };
        assert_eq!(after(|c| c.stiffness = Some(9000.0)), None);
        assert_eq!(after(|c| c.kind = ConnectionKind::Butt), None);
        // turned round it is of its type as before, and so it is with another weld
        assert_eq!(after(|c| std::mem::swap(&mut c.primary, &mut c.secondary)).as_deref(), Some("steel.fin-plate.m20-3"));
        assert_eq!(after(|c| c.kind = ConnectionKind::FinPlate(FinPlate { weld: FinPlate::default().weld + 0.002, ..FinPlate::default() })).as_deref(), Some("steel.fin-plate.m20-3"));
        // given another type it is of that one
        assert_eq!(after(|c| (c.kind, c.type_id) = (ConnectionKind::Butt, Some("steel.butt".into()))).as_deref(), Some("steel.butt"));
    }
}
