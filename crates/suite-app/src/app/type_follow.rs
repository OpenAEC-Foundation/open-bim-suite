//! Elements follow their type.
//!
//! An element of the modelled project keeps a copy of its type, so it is whole without the
//! library: a wall or a slab its build-up's layers, a system its type's grid, members, panels
//! and layers, a column or a beam its type's profile. When a type is changed in the Library
//! product, the elements made of it are made again as the type is now, each as far as the
//! kernel can make it. One the kernel refuses stays as it was, and the editor's pane says so.
//!
//! A wall, a slab or a system holds its type by the type's id. A column or a beam holds it by
//! the type's English name, kept as its profile's designation, as a profile of the steel table
//! is held by its designation: when a linear type's name changes (with its profile, its
//! material or a name typed for it) its elements take the new name with the new profile.
//! A join holds the connection type it was given by the type's id (see `joined`).
//!
//! The change of a type and of its elements is one step of the history: taken back, the type
//! and its elements are as they were (see `undo`). Elements can still be behind their type, in
//! a file whose elements were made before their type changed: the pane then says how many
//! elements are not as the type is now, with a button that makes them so.

use crate::theme::Palette;
use bim_core::{BuildUpDef, Element, ElementId, LinearDef, Model, ProfileDef, Refusal, Shape};
use bim_library::{Lang, Library, LinearRole};
use iced::widget::text::Wrapping;
use iced::widget::{button, row, text, Column};
use iced::{Center, Element as Widget, Fill};
use openaec_ui::Language;

pub use crate::app::kinds::modeller::type_follow::TypeRef;

pub use crate::app::kinds::modeller::type_follow::Use;

pub use crate::app::kinds::modeller::type_follow::Followed;

pub use crate::app::kinds::modeller::type_follow::LinearLink;

/// The ties of every linear type of `library`.
pub fn linear_links(library: &Library) -> Vec<LinearLink> {
    LinearRole::ALL
        .into_iter()
        .flat_map(|role| library.linear_names(role, Lang::En))
        .filter_map(|(id, name)| library.linear_type(id).map(|t| LinearLink { id: id.to_string(), role: t.role, name, profile: t.profile.clone() }))
        .collect()
}

/// The tie element `e` holds to: by its profile's designation and by what it is. A column is of
/// a column type and any other member of a beam type, as the tools place them; a type of
/// another role has no tool of its own and takes either.
pub fn link_of<'a>(links: &'a [LinearLink], e: &Element) -> Option<&'a LinearLink> {
    let Shape::Linear(LinearDef { profile: ProfileDef::Catalogue { designation, .. }, .. }) = &e.shape else { return None };
    let role = e.linear_kind()?.library_role()?;
    if role == LinearRole::Pile {
        return links.iter().find(|link| link.role == role && link.name == *designation);
    }
    let named = || links.iter().filter(|link| link.name == *designation);
    named().find(|link| link.role == role).or_else(|| named().find(|link| !matches!(link.role, LinearRole::Column | LinearRole::Beam | LinearRole::Pile)))
}

/// A linear element's profile as its type has it: the type's profile under the type's name.
pub fn linear_profile(library: &Library, id: &str) -> Option<ProfileDef> {
    let t = library.linear_type(id)?;
    Some(ProfileDef::Catalogue { designation: library.linear_name(id, Lang::En)?, shape: t.profile.clone() })
}

/// `shape` as the type it holds by id makes it now: a wall or a slab by its build-up, a system
/// by its system type. `None` when it holds no such type, when the library lacks the type, and
/// for a system whose type lies while it stands (or the other way round): a system keeps the
/// way it was laid out.
pub fn as_typed(shape: &Shape, library: &Library) -> Option<Shape> {
    match shape {
        Shape::Planar(p) => {
            let def = BuildUpDef::from_library(library, &p.build_up.as_ref()?.id)?;
            Some(Shape::Planar(p.clone().with_build_up(Some(def))))
        }
        Shape::System(s) => {
            let t = library.system_type(&s.system_type.as_ref()?.id)?;
            Some(Shape::System(s.clone().typed(t)?))
        }
        _ => None,
    }
}

/// What element `e` is to become to be as type `of` is now: `None` when it is not of that type,
/// `Some(None)` when it is and is as the type is, `Some(Some(shape))` when it is to be made
/// again. `links` are the ties of the library's linear types.
pub(crate) fn due(e: &Element, library: &Library, links: &[LinearLink], of: TypeRef) -> Option<Option<Shape>> {
    let held = match (&e.shape, of) {
        (Shape::Planar(p), TypeRef::BuildUp(id)) => p.build_up.as_ref().is_some_and(|b| b.id == id),
        (Shape::System(s), TypeRef::System(id)) => s.system_type.as_ref().is_some_and(|t| t.id == id),
        (Shape::Linear(_), TypeRef::Linear(id)) => link_of(links, e).is_some_and(|link| link.id == id),
        _ => false,
    };
    if !held {
        return None;
    }
    let now = match (&e.shape, of) {
        (Shape::Linear(l), TypeRef::Linear(id)) => linear_profile(library, id).map(|profile| Shape::Linear(LinearDef { profile, ..l.clone() })),
        (shape, _) => as_typed(shape, library),
    };
    Some(now.filter(|now| *now != e.shape))
}

/// The elements of `model` made of type `of`, and those of them that are not as the type is now.
pub fn users(model: &Model, library: &Library, of: TypeRef) -> Use {
    let links = if matches!(of, TypeRef::Linear(_)) { linear_links(library) } else { Vec::new() };
    let mut used = Use::default();
    for e in model.iter() {
        // (whether it is of the type, and is not as the type is now)
        let stale = match of {
            TypeRef::Connection(id) => super::joined::due(e, model, library, id).map(|now| now.is_some()),
            _ => due(e, library, &links, of).map(|now| now.is_some()),
        };
        if let Some(stale) = stale {
            used.elements.push(e.id);
            if stale {
                used.stale.push(e.id);
            }
        }
    }
    used
}

/// Makes each of `shapes` the shape of its element, as far as the kernel can make it.
pub fn replace_all(model: &mut Model, shapes: Vec<(ElementId, Shape)>) -> Followed {
    let mut done = Followed::default();
    for (id, shape) in shapes {
        let Some(mut element) = model.get(id).cloned() else { continue };
        element.shape = shape;
        match model.replace(element) {
            Ok(()) => done.changed.push(id),
            Err(refusal) => done.refused.push((id, refusal)),
        }
    }
    done
}

/// Puts each of `elements` in the place of the one it is made from, as far as the kernel can make
/// it.
pub fn replace_elements(model: &mut Model, elements: Vec<Element>) -> Followed {
    let mut done = Followed::default();
    for element in elements {
        let id = element.id;
        match model.replace(element) {
            Ok(()) => done.changed.push(id),
            Err(refusal) => done.refused.push((id, refusal)),
        }
    }
    done
}

/// Puts each of `joins` in the place of the one it is made from, as far as what they join can be
/// made with it: a plate can be too large for a beam it was not made for.
fn replace_joins(model: &mut Model, joins: Vec<Element>) -> Followed {
    let mut done = Followed::default();
    if joins.is_empty() {
        return done;
    }
    let ids: Vec<ElementId> = joins.iter().map(|e| e.id).collect();
    if model.edit_connected(joins.clone(), &[]).is_ok() {
        done.changed = ids;
        return done;
    }
    // not all of them can be: each by itself, so one that cannot does not keep the others back
    for join in joins {
        let id = join.id;
        match model.edit_connected(vec![join], &[]) {
            Ok(_) => done.changed.push(id),
            Err(refusal) => done.refused.push((id, refusal)),
        }
    }
    done
}

/// Makes the elements of `model` made of type `of` as the type is now.
pub fn follow(model: &mut Model, library: &Library, of: TypeRef) -> Followed {
    if let TypeRef::Connection(id) = of {
        let joins = model.iter().filter_map(|e| super::joined::due(e, model, library, id)?).collect();
        return replace_joins(model, joins);
    }
    let links = if matches!(of, TypeRef::Linear(_)) { linear_links(library) } else { Vec::new() };
    let shapes = model.iter().filter_map(|e| Some((e.id, due(e, library, &links, of)??))).collect();
    replace_all(model, shapes)
}

/// After the linear types of `library` changed: the elements of `model` that were of a type by
/// the ties read `before` the change take the name and the profile the type has now. A type
/// that is as it was leaves its elements alone; one that is gone leaves them what they had.
pub fn relink(model: &mut Model, before: &[LinearLink], library: &Library) -> Followed {
    let shapes = model
        .iter()
        .filter_map(|e| {
            let Shape::Linear(l) = &e.shape else { return None };
            let link = link_of(before, e)?;
            let profile = linear_profile(library, &link.id)?;
            let as_it_was = matches!(&profile, ProfileDef::Catalogue { designation, shape } if *designation == link.name && *shape == link.profile);
            (!as_it_was && profile != l.profile).then(|| (e.id, Shape::Linear(LinearDef { profile, ..l.clone() })))
        })
        .collect();
    replace_all(model, shapes)
}

/// The lines of an editor's pane about the elements of the picked type: how many elements of
/// the model are made of it, how many of them are not as the type is now (with a button that
/// makes them so), and how many the kernel refused to make so, with why.
pub fn use_note<'a, M: Clone + 'a>(p: Palette, l: Language, used: &Use, refused: &[(ElementId, Refusal)], update: M) -> Widget<'a, M> {
    use_lines(p, l, used, refused, update, l.text("Ze volgen een wijziging van het type.", "They follow a change of the type."))
}

/// [`use_note`] of a type whose elements keep what they are until they are asked to follow: an
/// object or a service, that may stand otherwise than its type says on purpose.
pub fn use_note_asked<'a, M: Clone + 'a>(p: Palette, l: Language, used: &Use, refused: &[(ElementId, Refusal)], update: M) -> Widget<'a, M> {
    use_lines(p, l, used, refused, update, l.text("Ze volgen een wijziging van het type met Bijwerken.", "They follow a change of the type with Update."))
}

fn use_lines<'a, M: Clone + 'a>(p: Palette, l: Language, used: &Use, refused: &[(ElementId, Refusal)], update: M, follows: &str) -> Widget<'a, M> {
    let mut lines = Column::new().spacing(4);
    let count = used.elements.len();
    let about = if count == 0 {
        l.text("Geen element in het model is van dit type.", "No element of the model is of this type.").to_string()
    } else {
        format!("{}: {count}. {}", l.text("Elementen van dit type in het model", "Elements of this type in the model"), follows)
    };
    lines = lines.push(text(about).size(11).color(p.text_muted).wrapping(Wrapping::Word));
    if !used.stale.is_empty() {
        let stale = text(format!("{}: {}", l.text("Niet zoals het type nu is", "Not as the type is now"), used.stale.len())).size(11).color(p.accent).wrapping(Wrapping::Word).width(Fill);
        let make = button(text(l.text("Bijwerken", "Update")).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(update);
        lines = lines.push(row![stale, make].spacing(6).align_y(Center));
    }
    if let Some((_, why)) = refused.first() {
        let told = format!("{}: {} ({})", l.text("Niet bijgewerkt", "Not updated"), refused.len(), l.translate(why.reason()));
        lines = lines.push(text(told).size(11).color(p.accent).wrapping(Wrapping::Word));
    }
    lines.into()
}

/// The name of the general library of `key`, in words.
fn source_name(key: &str, l: Language) -> &'static str {
    match key {
        bim_library::link::NETHERLANDS => l.text("Nederlandse bibliotheek", "Dutch library"),
        _ => l.text("algemene bibliotheek", "general library"),
    }
}

/// What a type of the project's library is to the general library, in the selector's block and
/// in an editor's pane: linked and in sync (it follows the general library, and is changed
/// there, not here), or project-specific (no link, or the link is broken); with the action that
/// fits: break the link, restore it, or link the type to the general type it is just as. `None`
/// for an id the library has no type of.
pub fn link_note<'a>(p: Palette, l: Language, library: &Library, id: &str) -> Option<Widget<'a, crate::app::Message>> {
    use crate::app::kinds::modeller::type_select::TypeSelectMessage as T;
    use crate::app::Message;
    library.link_kind(id)?;
    let link = library.link_of(id);
    let mut lines = Column::new().spacing(4);
    let about = match link {
        Some(link) if !link.broken => format!("{}: {}", l.text("Gekoppeld aan", "Linked to"), source_name(&link.source, l)),
        Some(_) => format!("{} ({})", l.text("Projectspecifiek", "Project-specific"), l.text("koppeling verbroken", "link broken")),
        None => l.text("Projectspecifiek", "Project-specific").to_string(),
    };
    lines = lines.push(text(about).size(11).color(p.text_muted).wrapping(Wrapping::Word));
    if link.is_some_and(|k| !k.broken) {
        lines = lines.push(text(l.text("Een gekoppeld type volgt de algemene bibliotheek. Verbreek de koppeling om het hier te wijzigen.", "A linked type follows the general library. Break the link to change it here.")).size(11).color(p.text_muted).wrapping(Wrapping::Word));
    }
    let act = |label: &'static str, message: T| {
        // framed, as the selector's other actions
        let framed = move |_: &iced::Theme, s: button::Status| {
            let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
            button::Style { background: Some(iced::Background::Color(if hover { p.hover } else { iced::Color::TRANSPARENT })), text_color: p.text_secondary, border: iced::border::rounded(3).color(p.border).width(1), ..button::Style::default() }
        };
        openaec_ui::design::a11y::named(button(text(label).size(11)).padding([3, 8]).style(framed).on_press(Message::TypeSelect(message)), openaec_ui::design::a11y::Role::Button, label)
    };
    let mut actions = row![].spacing(4);
    actions = match link {
        Some(k) if !k.broken => actions.push(act(l.text("Koppeling verbreken", "Break link"), T::BreakLink(id.to_string()))),
        Some(_) => actions.push(act(l.text("Koppeling herstellen", "Restore link"), T::RestoreLink(id.to_string()))),
        None => actions.push(act(l.text("Koppelen aan bibliotheektype", "Link to library type"), T::LinkIdentical(id.to_string()))),
    };
    if library.links.iter().any(|k| !k.broken) {
        actions = actions.push(act(l.text("Bijwerken vanuit bibliotheek", "Update from library"), T::RefreshLinks));
    }
    Some(lines.push(actions.wrap()).into())
}
