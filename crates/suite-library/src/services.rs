//! Service types in the Library product: ducts, pipes, cable trays, cable ladders and
//! conduits with their sizes and fittings, and the insulation and lining that go with them.
//!
//! **Service types** (`bim_library::service`) are shown by what they carry. A tile says a
//! type's range of sizes, its name and its key; the right pane shows the picked one: its
//! section, its material, the standard its sizes follow, the fittings a run of it takes, and
//! its series of sizes, each with its nominal size, its real outside size, its wall and its
//! clear inside. A size is taken into the project as a linear type, which is what a run of it
//! is drawn and placed as.
//!
//! A type of another library is taken into the project with a button. One of the project is
//! copied (to make a type from an existing one), removed, and edited: its names, its sizes
//! (typed in millimetres, added and removed) and its fittings. What is typed is taken as soon
//! as the type holds together, and until then stays in the field.
//!
//! **Cover types** (insulation and lining) are a category of their own: a tile each, and the
//! name and the thickness of one of the project typed. Without a name of its own a cover is named
//! by what it is of and how thick.
//!
//! Not yet: the MEP tools of the Modeller taking a type and its fittings, and changing a type's
//! section, material or standard.

use crate::ext::library::*;
use crate::{Category, Shelf};
use crate::app::type_follow::{use_note_asked, TypeRef};
use crate::app::{App, Message, FONT_BOLD};
use crate::theme::Palette;
use bim_library::service::{BendStyle, Carrier, Joint, Section, ServiceType, Size, TeeStyle, TransitionStyle};
use bim_library::items::apart;
use bim_library::link::LinkKind;
use bim_library::{Lang, Library, LibraryError};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{button, column, container, row, text, text_input, Column, Space};
use iced::{Center, Element, Fill, Length};
use openaec_ui::design::a11y::{self, Role as Aria};
use openaec_ui::Language;

pub use crate::app::kinds::library::services::Field;

pub use crate::app::kinds::library::services::ServiceMessage;

pub use crate::app::kinds::library::services::ServiceView;


/// A service type of `from` taken into `library`, with its material; its key. A type the
/// library has is not taken twice.
pub fn take(library: &mut Library, from: &Library, id: &str) -> Result<String, LibraryError> {
    let service = from.service_type(id).ok_or(LibraryError::NoKey)?.clone();
    library.bring_material(from, &service.material)?;
    library.add_service_type(service)?;
    library.take_aspects(from, &LinkKind::Service.path(id), &LinkKind::Service.path(id));
    Ok(id.to_string())
}

/// A cover type of `from` taken into `library`, as a service type is.
pub fn take_cover(library: &mut Library, from: &Library, id: &str) -> Result<String, LibraryError> {
    let cover = from.cover_type(id).ok_or(LibraryError::NoKey)?.clone();
    library.bring_material(from, &cover.material)?;
    library.add_cover_type(cover)?;
    library.take_aspects(from, &LinkKind::Cover.path(id), &LinkKind::Cover.path(id));
    Ok(id.to_string())
}

/// A copy of service type `id` beside it, under the first free key of the project's own
/// ("project.service.1", and on), its names told apart; its key.
pub fn copy(library: &mut Library, id: &str) -> Result<String, LibraryError> {
    let at = library.service_types.iter().position(|s| s.id == id).ok_or(LibraryError::NoKey)?;
    let mut service = library.service_types[at].clone();
    service.id = bim_library::first_free(1, |n| format!("project.service.{n}"), |key| library.service_type(key).is_some());
    service.names = apart(&service.names, library.service_types.iter().map(|s| &s.names));
    let key = service.id.clone();
    library.service_types.insert(at + 1, service);
    library.copy_aspects(&LinkKind::Service.path(id), &LinkKind::Service.path(&key));
    Ok(key)
}

/// A copy of cover type `id` beside it, under "project.cover.1", and on; its key.
pub fn copy_cover(library: &mut Library, id: &str) -> Result<String, LibraryError> {
    let at = library.cover_types.iter().position(|c| c.id == id).ok_or(LibraryError::NoKey)?;
    let mut cover = library.cover_types[at].clone();
    cover.id = bim_library::first_free(1, |n| format!("project.cover.{n}"), |key| library.cover_type(key).is_some());
    cover.names = cover.names.map(|names| apart(&names, library.cover_types.iter().filter_map(|c| c.names.as_ref())));
    let key = cover.id.clone();
    library.cover_types.insert(at + 1, cover);
    library.copy_aspects(&LinkKind::Cover.path(id), &LinkKind::Cover.path(&key));
    Ok(key)
}

/// The size `nominal` of service type `id` of `from` into `library` as a linear type, named
/// in `lang`; the linear type's key. One that is there already is not added again.
pub fn run(library: &mut Library, from: &Library, id: &str, nominal: &str, lang: Lang) -> Result<String, LibraryError> {
    let linear = from.service_type(id).and_then(|service| service.linear(nominal, lang)).ok_or(LibraryError::NoKey)?;
    let key = linear.id.clone();
    if library.linear_type(&key).is_none() {
        library.bring_material(from, &linear.material)?;
        library.add_linear_type(linear)?;
    }
    Ok(key)
}

/// Millimetres typed, in metres.
fn metres(typed: &str) -> Option<f64> {
    crate::document::typed_number(typed).map(|mm| mm / 1000.0)
}

/// What is typed into `field` put on `service`; false when it is no number or the type has no
/// such size. A round size stays round: its diameter is both its width and its height.
fn put(service: &mut ServiceType, field: Field, typed: &str) -> bool {
    let round = service.section == Section::Round;
    let size = |sizes: &mut Vec<Size>, at: usize, to: &dyn Fn(&mut Size, f64)| match (sizes.get_mut(at), metres(typed)) {
        (Some(size), Some(value)) => {
            to(size, value);
            true
        }
        _ => false,
    };
    match field {
        Field::Name(lang) => {
            let name = match lang {
                Lang::Nl => &mut service.names.nl,
                Lang::En => &mut service.names.en,
                Lang::De => &mut service.names.de,
                Lang::Fr => &mut service.names.fr,
            };
            *name = typed.trim().to_string();
            true
        }
        Field::Nominal(at) => service.sizes.get_mut(at).map(|size| size.nominal = typed.trim().to_string()).is_some(),
        Field::Width(at) => size(&mut service.sizes, at, &|size, value| {
            size.width = value;
            if round {
                size.height = value;
            }
        }),
        Field::Height(at) => !round && size(&mut service.sizes, at, &|size, value| size.height = value),
        Field::Wall(at) => size(&mut service.sizes, at, &|size, value| size.wall = value),
        Field::Radius => crate::document::typed_number(typed).map(|value| service.fittings.radius = value).is_some(),
        Field::Length if typed.trim().is_empty() => {
            service.length = None;
            true
        }
        Field::Length => metres(typed).map(|value| service.length = Some(value)).is_some(),
        Field::Cover | Field::CoverName => false,
    }
}

/// What `field` of `service` shows.
fn shown(service: &ServiceType, field: Field) -> String {
    let mm = |v: f64| bim_library::millimetres(v, Lang::En);
    let of = |at: usize, what: &dyn Fn(&Size) -> String| service.sizes.get(at).map(what).unwrap_or_default();
    match field {
        Field::Name(lang) => service.name(lang).to_string(),
        Field::Nominal(at) => of(at, &|size| size.nominal.clone()),
        Field::Width(at) => of(at, &|size| mm(size.width)),
        Field::Height(at) => of(at, &|size| mm(size.height)),
        Field::Wall(at) => of(at, &|size| mm(size.wall)),
        Field::Radius => format!("{}", service.fittings.radius),
        Field::Length => service.length.map(mm).unwrap_or_default(),
        Field::Cover | Field::CoverName => String::new(),
    }
}

/// The sizes of a series as a tile says them: its smallest and its largest.
pub fn range(service: &ServiceType) -> String {
    let say = |size: &Size| if service.section == Section::Round { format!("Ø {}", size.nominal) } else { size.nominal.clone() };
    match (service.sizes.first(), service.sizes.last()) {
        (Some(first), Some(last)) if service.sizes.len() > 1 => format!("{} – {}", say(first), say(last)),
        (Some(only), _) => say(only),
        _ => String::new(),
    }
}

/// A fitting to pick, named in the language shown.
#[derive(Debug, Clone, PartialEq)]
struct Choice<T> {
    of: T,
    name: &'static str,
}

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

#[easy_ext::ext(LibraryServicesExt)]
pub impl App {
    fn service_update(&mut self, message: ServiceMessage) {
        let covers = self.category() == Category::Covers;
        match message {
            ServiceMessage::Pick(id) => self.service_view = ServiceView { picked: Some(id), cover: self.service_view.cover.take(), ..ServiceView::default() },
            ServiceMessage::PickCover(id) => self.service_view = ServiceView { cover: Some(id), picked: self.service_view.picked.take(), ..ServiceView::default() },
            ServiceMessage::Take(shelf, id) => {
                let from = self.shelf(shelf).clone();
                match take(&mut self.library, &from, &id) {
                    Ok(new) => {
                        self.note_taken(shelf, &id, &new);
                        let id = new;
                        let carrier = self.library.service_type(&id).map(|s| s.carrier);
                        self.service_view = ServiceView { picked: Some(id), ..ServiceView::default() };
                        if let Some(carrier) = carrier {
                            self.show_in_project(Category::Services(carrier));
                        }
                    }
                    Err(why) => self.service_view.refused = Some(why.to_string()),
                }
            }
            ServiceMessage::TakeCover(shelf, id) => {
                let from = self.shelf(shelf).clone();
                match take_cover(&mut self.library, &from, &id) {
                    Ok(new) => {
                        self.note_taken(shelf, &id, &new);
                        let id = new;
                        self.service_view = ServiceView { cover: Some(id), ..ServiceView::default() };
                        self.show_in_project(Category::Covers);
                    }
                    Err(why) => self.service_view.refused = Some(why.to_string()),
                }
            }
            ServiceMessage::Follow => {
                if let Some(id) = self.service_view.picked.clone() {
                    self.follow_refused.clear();
                    let _ = self.follow_type(TypeRef::Service(&id));
                }
            }
            ServiceMessage::Copy => {
                let copied = match (covers, self.service_view.cover.clone(), self.service_view.picked.clone()) {
                    (true, Some(id), _) => copy_cover(&mut self.library, &id).map(|key| ServiceView { cover: Some(key), ..ServiceView::default() }),
                    (false, _, Some(id)) => copy(&mut self.library, &id).map(|key| ServiceView { picked: Some(key), ..ServiceView::default() }),
                    _ => return,
                };
                match copied {
                    Ok(view) => self.service_view = view,
                    Err(why) => self.service_view.refused = Some(why.to_string()),
                }
            }
            ServiceMessage::Remove => {
                if covers {
                    if let Some(id) = self.service_view.cover.take() {
                        self.library.remove_type(LinkKind::Cover, &id);
                    }
                } else if let Some(id) = self.service_view.picked.take() {
                    self.library.remove_type(LinkKind::Service, &id);
                }
                self.service_view = ServiceView::default();
            }
            ServiceMessage::Typed(Field::Cover, typed) => {
                let Some(at) = self.service_view.cover.as_deref().and_then(|id| self.library.cover_types.iter().position(|c| c.id == id)) else { return };
                let mut changed = self.library.cover_types[at].clone();
                let took = metres(&typed).map(|value| changed.thickness = value).is_some();
                let checked = changed.check(&self.library.materials);
                self.service_view.refused = checked.as_ref().err().filter(|_| took).map(|why| why.to_string());
                if took && checked.is_ok() {
                    self.library.cover_types[at] = changed;
                    self.service_view.draft = None;
                } else {
                    self.service_view.draft = Some((Field::Cover, typed));
                }
            }
            ServiceMessage::Typed(Field::CoverName, typed) => {
                let Some(cover) = self.service_view.cover.as_deref().and_then(|id| self.library.cover_types.iter_mut().find(|c| c.id == id)) else { return };
                // one name in every language, as the user types one; none: the rule's again
                cover.names = Some(typed.trim()).filter(|name| !name.is_empty()).map(bim_library::Names::same);
                self.service_view.refused = None;
                // (a space typed at an end is not kept: it stays in the field)
                self.service_view.draft = (typed.trim() != typed).then_some((Field::CoverName, typed));
            }
            ServiceMessage::Typed(field, typed) => {
                let Some(at) = self.service_at() else { return };
                let mut changed = self.library.service_types[at].clone();
                let took = put(&mut changed, field, &typed);
                let checked = changed.check(&self.library.materials);
                // what does not hold together yet stays in the field, the type as it was; so
                // does a space typed at an end, which the type does not keep
                self.service_view.refused = checked.as_ref().err().filter(|_| took).map(|why| why.to_string());
                if took && checked.is_ok() {
                    self.library.service_types[at] = changed;
                    self.service_view.draft = (typed.trim() != typed).then_some((field, typed));
                } else {
                    self.service_view.draft = Some((field, typed));
                }
            }
            ServiceMessage::AddSize => self.service_change(|service| {
                // one more like the last, named apart so the type still holds together
                if let Some(mut size) = service.sizes.last().cloned() {
                    size.nominal = bim_library::first_free(2, |n| format!("{} ({n})", size.nominal), |name| service.size(name).is_some());
                    service.sizes.push(size);
                }
            }),
            ServiceMessage::RemoveSize(at) => self.service_change(|service| {
                if at < service.sizes.len() {
                    service.sizes.remove(at);
                }
            }),
            ServiceMessage::Bend(bend) => self.service_change(|service| service.fittings.bend = bend),
            ServiceMessage::Tee(tee) => self.service_change(|service| service.fittings.tee = tee),
            ServiceMessage::Transition(transition) => self.service_change(|service| service.fittings.transition = transition),
            ServiceMessage::Joint(joint) => self.service_change(|service| service.fittings.joint = joint),
            ServiceMessage::Run(shelf, id, nominal, lang) => {
                let from = self.shelf(shelf).clone();
                match run(&mut self.library, &from, &id, &nominal, lang) {
                    Ok(key) => {
                        let role = self.library.linear_type(&key).map(|t| t.role);
                        self.service_view.refused = None;
                        if let Some(role) = role {
                            self.show_in_project(Category::Linear(role));
                            self.profile_view.picked = Some(key);
                        }
                    }
                    Err(why) => self.service_view.refused = Some(why.to_string()),
                }
            }
        }
    }

    /// Where the picked service type is in the project's library.
    fn service_at(&self) -> Option<usize> {
        let id = self.service_view.picked.as_deref()?;
        self.library.service_types.iter().position(|s| s.id == id)
    }

    /// A change of the picked service type of the project that is not typed: taken, or
    /// refused with why.
    fn service_change(&mut self, to: impl FnOnce(&mut ServiceType)) {
        let Some(at) = self.service_at() else { return };
        let mut changed = self.library.service_types[at].clone();
        to(&mut changed);
        self.service_view.draft = None;
        match changed.check(&self.library.materials) {
            Ok(()) => {
                self.library.service_types[at] = changed;
                self.service_view.refused = None;
            }
            Err(why) => self.service_view.refused = Some(why.to_string()),
        }
    }

    /// The service types of `carrier` of the source shown as tiles: a type's range of sizes
    /// as its look, its name and its key.
    fn service_tiles<'a>(&'a self, p: Palette, l: Language, library: &'a Library, carrier: Carrier) -> Vec<Element<'a, Message>> {
        let lang = crate::explorer_tab::lang(l);
        library
            .service_types_of(carrier)
            .map(|service| {
                let look = container(text(range(service)).size(13).color(p.text)).width(Fill).align_x(Center);
                let on = self.service_view.picked.as_deref() == Some(service.id.as_str());
                crate::tile(p, look.into(), service.name(lang).to_string(), service.id.clone(), on, Some(Message::Service(ServiceMessage::Pick(service.id.clone()))))
            })
            .collect()
    }

    /// The cover types of the source shown as tiles: a cover's thickness as its look.
    fn cover_tiles<'a>(&'a self, p: Palette, l: Language, library: &'a Library) -> Vec<Element<'a, Message>> {
        let lang = crate::explorer_tab::lang(l);
        library
            .cover_types
            .iter()
            .map(|cover| {
                let look = container(text(format!("{} mm", bim_library::millimetres(cover.thickness, lang))).size(13).color(p.text)).width(Fill).align_x(Center);
                let on = self.service_view.cover.as_deref() == Some(cover.id.as_str());
                crate::tile(p, look.into(), cover.name(&library.materials, lang), cover.id.clone(), on, Some(Message::Service(ServiceMessage::PickCover(cover.id.clone()))))
            })
            .collect()
    }

    /// The right pane for the service types: the picked one of `library`, on `shelf`.
    fn service_pane<'a>(&'a self, p: Palette, l: Language, library: &'a Library, shelf: Shelf) -> Element<'a, Message> {
        let lang = crate::explorer_tab::lang(l);
        let view = &self.service_view;
        let Some(service) = view.picked.as_deref().and_then(|id| library.service_type(id)) else {
            let hint = l.text("Klik een type om zijn maten en hulpstukken te zien.", "Click a type to see its sizes and fittings.");
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into();
        };
        let own = shelf == Shelf::Project;
        let round = service.section == Section::Round;
        let label = move |label: String| text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2));
        let line = |name: String, value: String| -> Element<'a, ServiceMessage> { row![label(name), text(value).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(3))].spacing(8).into() };
        let input = |of: Field, hint: &'static str| -> Element<'a, ServiceMessage> {
            let value = view.draft.as_ref().filter(|(field, _)| *field == of).map_or_else(|| shown(service, of), |(_, typed)| typed.clone());
            a11y::named(text_input(hint, &value).on_input(move |typed| ServiceMessage::Typed(of, typed)).size(12).padding([2, 6]), Aria::TextField, hint).into()
        };
        let act = |label: &'static str, message: ServiceMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        let material = library.material(&service.material).map_or(service.material.as_str(), |m| m.name(lang));
        let mut pane: Column<'_, ServiceMessage> = column![
            text(service.name(lang).to_string()).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            text(format!("{} · {} · {material}", service.carrier.name(lang), service.section.name(lang))).size(11).color(p.text_muted).wrapping(Wrapping::Word),
            line(l.text("Sleutel", "Key").to_string(), service.id.clone()),
        ]
        .spacing(4);
        if own {
            for of in Lang::ALL {
                pane = pane.push(row![label(crate::materials::lang_name(of).to_string()), container(input(Field::Name(of), crate::materials::lang_name(of))).width(Length::FillPortion(3))].spacing(8).align_y(Center));
            }
        }
        if let Some(standard) = &service.standard {
            pane = pane.push(line(l.text("Norm", "Standard").to_string(), standard.clone()));
        }
        pane = pane.push(line("LOD".to_string(), service.lod().number().to_string()));
        pane = pane.push(line("NL-SfB".to_string(), crate::codes::named(library, &service.nlsfb(), lang)));
        let sold = l.text("Handelslengte (mm)", "Stock length (mm)");
        if own {
            pane = pane.push(row![label(sold.to_string()), container(input(Field::Length, sold)).width(Length::FillPortion(3))].spacing(8).align_y(Center));
        } else if service.length.is_some() {
            pane = pane.push(line(sold.to_string(), shown(service, Field::Length)));
        }
        // its fittings: the routing preferences
        let fittings = service.fittings;
        pane = pane.push(text(l.text("Hulpstukken", "Fittings")).size(11).color(p.text_secondary));
        let (bend, radius, tee, transition, joint) = (l.text("Bocht", "Bend"), l.text("Bochtstraal (× de maat)", "Bend radius (× the size)"), l.text("Aftakking", "Branch"), l.text("Verloop", "Transition"), l.text("Verbinding", "Joint"));
        if own {
            let picker = |name: &'static str, control: Element<'a, ServiceMessage>| -> Element<'a, ServiceMessage> { row![label(name.to_string()), container(control).width(Length::FillPortion(3))].spacing(8).align_y(Center).into() };
            let bends: Vec<Choice<BendStyle>> = BendStyle::ALL.iter().map(|of| Choice { of: *of, name: of.name(lang) }).collect();
            let tees: Vec<Choice<TeeStyle>> = TeeStyle::ALL.iter().map(|of| Choice { of: *of, name: of.name(lang) }).collect();
            let transitions: Vec<Choice<TransitionStyle>> = TransitionStyle::ALL.iter().map(|of| Choice { of: *of, name: of.name(lang) }).collect();
            let joints: Vec<Choice<Joint>> = Joint::ALL.iter().map(|of| Choice { of: *of, name: of.name(lang) }).collect();
            let now = |name: &'static str| name;
            pane = pane.push(picker(bend, a11y::named(pick_list(bends, Some(Choice { of: fittings.bend, name: now(fittings.bend.name(lang)) }), |c: Choice<BendStyle>| ServiceMessage::Bend(c.of)).text_size(12).padding([2, 6]).width(Fill), Aria::ComboBox, bend).into()));
            pane = pane.push(picker(radius, input(Field::Radius, radius)));
            pane = pane.push(picker(tee, a11y::named(pick_list(tees, Some(Choice { of: fittings.tee, name: now(fittings.tee.name(lang)) }), |c: Choice<TeeStyle>| ServiceMessage::Tee(c.of)).text_size(12).padding([2, 6]).width(Fill), Aria::ComboBox, tee).into()));
            pane = pane.push(picker(transition, a11y::named(pick_list(transitions, Some(Choice { of: fittings.transition, name: now(fittings.transition.name(lang)) }), |c: Choice<TransitionStyle>| ServiceMessage::Transition(c.of)).text_size(12).padding([2, 6]).width(Fill), Aria::ComboBox, transition).into()));
            pane = pane.push(picker(joint, a11y::named(pick_list(joints, Some(Choice { of: fittings.joint, name: now(fittings.joint.name(lang)) }), |c: Choice<Joint>| ServiceMessage::Joint(c.of)).text_size(12).padding([2, 6]).width(Fill), Aria::ComboBox, joint).into()));
        } else {
            let turns = if fittings.radius > 0.0 { format!("{}, {} {} × {}", fittings.bend.name(lang), l.text("straal", "radius"), fittings.radius, l.text("de maat", "the size")) } else { fittings.bend.name(lang).to_string() };
            pane = pane.push(line(bend.to_string(), turns));
            pane = pane.push(line(tee.to_string(), fittings.tee.name(lang).to_string()));
            pane = pane.push(line(transition.to_string(), fittings.transition.name(lang).to_string()));
            pane = pane.push(line(joint.to_string(), fittings.joint.name(lang).to_string()));
        }
        // its series: nominal, outside, wall; and each size as a linear type of the project
        let series = if round { l.text("Maten: nominaal, buitendiameter, wand (mm)", "Sizes: nominal, outside diameter, wall (mm)") } else { l.text("Maten: nominaal, breedte, hoogte, wand (mm)", "Sizes: nominal, width, height, wall (mm)") };
        pane = pane.push(text(series).size(11).color(p.text_secondary).wrapping(Wrapping::Word));
        let as_type = l.text("Als staaftype naar het project", "Into the project as a linear type");
        for (at, size) in service.sizes.iter().enumerate() {
            let to_project = a11y::named(button(text("→").size(12).color(p.text_secondary)).padding([2, 6]).style(move |_, s| p.row_button(s)).on_press(ServiceMessage::Run(shelf, service.id.clone(), size.nominal.clone(), lang)), Aria::Button, as_type);
            if own {
                let remove = a11y::named(button(text("×").size(12).color(p.text_secondary)).padding([2, 6]).style(move |_, s| p.row_button(s)).on_press(ServiceMessage::RemoveSize(at)), Aria::Button, l.text("Maat verwijderen", "Remove size"));
                let mut cells = row![input(Field::Nominal(at), l.text("nominaal", "nominal")), input(Field::Width(at), if round { l.text("diameter", "diameter") } else { l.text("breedte", "width") })].spacing(4).align_y(Center);
                if !round {
                    cells = cells.push(input(Field::Height(at), l.text("hoogte", "height")));
                }
                pane = pane.push(cells.push(input(Field::Wall(at), l.text("wand", "wall"))).push(to_project).push(remove));
            } else {
                let (inside, _) = size.inside();
                let says = format!("{} · {} · {} {} · {} {}", size.nominal, size.outside(service.section, lang), l.text("wand", "wall"), bim_library::millimetres(size.wall, lang), l.text("binnen", "inside"), bim_library::millimetres(inside, lang));
                pane = pane.push(row![text(says).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph).width(Fill), to_project].spacing(4).align_y(Center));
            }
        }
        pane = pane.push(text(l.text("→ maakt van een maat een staaftype in het project. De plaatdiktes verschillen per fabrikant: een begin om te wijzigen.", "→ makes a size a linear type of the project. Sheet thicknesses differ by maker: a start to change.")).size(11).color(p.text_muted).wrapping(Wrapping::Word));
        let actions = if own {
            row![act(l.text("+ Maat", "+ Size"), ServiceMessage::AddSize), act(l.text("Kopiëren", "Copy"), ServiceMessage::Copy), act(l.text("Verwijderen", "Remove"), ServiceMessage::Remove), Space::new().width(Fill)]
        } else {
            row![act(l.text("Naar het project", "Take into the project"), ServiceMessage::Take(shelf, service.id.clone())), Space::new().width(Fill)]
        };
        if own {
            pane = pane.push(use_note_asked(p, l, &self.type_use(TypeRef::Service(&service.id)), &self.follow_refused, ServiceMessage::Follow));
        }
        pane = pane.push(actions.spacing(4));
        let refused = view.refused.as_ref().map(|why| text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        container(Element::from(pane.push(refused)).map(Message::Service)).padding(8).into()
    }

    /// The right pane for the cover types: the picked one of `library`, on `shelf`.
    fn cover_pane<'a>(&'a self, p: Palette, l: Language, library: &'a Library, shelf: Shelf) -> Element<'a, Message> {
        let lang = crate::explorer_tab::lang(l);
        let view = &self.service_view;
        let Some(cover) = view.cover.as_deref().and_then(|id| library.cover_type(id)) else {
            let hint = l.text("Klik een isolatie of bekleding om te zien wat ze is.", "Click an insulation or a lining to see what it is.");
            return container(text(hint).size(12).color(p.text_muted).wrapping(Wrapping::Word)).padding(8).into();
        };
        let label = move |label: String| text(label).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2));
        let line = |name: String, value: String| -> Element<'a, ServiceMessage> { row![label(name), text(value).size(12).color(p.text).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(3))].spacing(8).into() };
        let act = |label: &'static str, message: ServiceMessage| button(text(label).size(12).color(p.text_secondary)).padding([3, 8]).style(move |_, s| p.row_button(s)).on_press(message);
        let thickness = l.text("Dikte (mm)", "Thickness (mm)");
        let mut pane: Column<'_, ServiceMessage> = column![
            text(cover.name(&library.materials, lang)).size(14).font(FONT_BOLD).color(p.text).wrapping(Wrapping::Word),
            text(match cover.place {
                bim_library::service::Place::Insulation => l.text("om een kanaal of een leiding", "round a duct or a pipe"),
                bim_library::service::Place::Lining => l.text("binnen in een kanaal", "inside a duct"),
            })
            .size(11)
            .color(p.text_muted),
            line(l.text("Sleutel", "Key").to_string(), cover.id.clone()),
            line(l.text("Materiaal", "Material").to_string(), library.material(&cover.material).map_or(cover.material.as_str(), |m| m.name(lang)).to_string()),
        ]
        .spacing(4);
        if shelf == Shelf::Project {
            let name = l.text("Eigen naam", "Name of its own");
            let named = view.draft.as_ref().filter(|(field, _)| *field == Field::CoverName).map_or_else(|| cover.names.as_ref().map(|names| names.get(lang).to_string()).unwrap_or_default(), |(_, typed)| typed.clone());
            // (left empty, the name the rule makes of its material and its thickness)
            let by_rule = bim_library::service::CoverType { names: None, ..cover.clone() }.name(&library.materials, lang);
            let naming = openaec_ui::design::widgets::text_field_named(p.look, name, &by_rule, &named, Some(|typed| ServiceMessage::Typed(Field::CoverName, typed)), None, openaec_ui::design::widgets::Density::Compact, None);
            pane = pane.push(row![label(name.to_string()), container(naming).width(Length::FillPortion(3))].spacing(8).align_y(Center));
            let value = view.draft.as_ref().filter(|(field, _)| *field == Field::Cover).map_or_else(|| bim_library::millimetres(cover.thickness, Lang::En), |(_, typed)| typed.clone());
            let input = a11y::named(text_input("", &value).on_input(|typed| ServiceMessage::Typed(Field::Cover, typed)).size(12).padding([2, 6]), Aria::TextField, thickness);
            pane = pane.push(row![label(thickness.to_string()), container(input).width(Length::FillPortion(3))].spacing(8).align_y(Center));
            pane = pane.push(row![act(l.text("Kopiëren", "Copy"), ServiceMessage::Copy), act(l.text("Verwijderen", "Remove"), ServiceMessage::Remove), Space::new().width(Fill)].spacing(4));
        } else {
            pane = pane.push(line(thickness.to_string(), bim_library::millimetres(cover.thickness, lang)));
            pane = pane.push(row![act(l.text("Naar het project", "Take into the project"), ServiceMessage::TakeCover(shelf, cover.id.clone())), Space::new().width(Fill)]);
        }
        let refused = view.refused.as_ref().map(|why| text(format!("{} ({why})", l.text("Niet overgenomen.", "Not taken."))).size(11).color(p.accent).wrapping(Wrapping::Word));
        container(Element::from(pane.push(refused)).map(Message::Service)).padding(8).into()
    }
}
