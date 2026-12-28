//! The rows of the properties pane for a modelled element: its definition, field by field.

use super::*;
use iced::widget::column;

#[easy_ext::ext(ElementRowsExt)]
pub impl App {
    /// See [`Self::definition_rows`]; under them the properties the user gave the element.
    fn element_properties(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        let e = self.defined()?;
        Some(column![self.definition_rows(p, l)?, self.fact_rows(e, p, l)].spacing(10).into())
    }

    /// The Definition section: the selected modelled element's values to type in, and the openings
    /// of a wall or a timber frame.
    fn definition_rows(&self, p: Palette, l: Language) -> Option<Widget<'static, Message>> {
        if !self.annotates { return None; }
        // area reinforcement picked: its own properties, not those of its slab
        if let Some(rows) = self.area_rows(p, l) {
            return Some(rows);
        }
        // a whole group picked: its name, whether it is an assembly, and then its mark
        if let Some(group) = crate::groups::GroupsExt::selected_group(self).and_then(|id| self.modeller.model.group(id)) {
            use crate::app::kinds::modeller::explorer::{ExplorerMessage, GroupMessage};
            let id = group.id;
            let typing = |mark: bool, own: &str| match &self.modeller.group_typing {
                Some((of, m, text)) if *of == id && *m == mark => text.clone(),
                _ => own.to_string(),
            };
            let typed = move |mark: bool| move |text: String| Message::Explorer(ExplorerMessage::Group(GroupMessage::Typed { id, mark, text }));
            let done = || Message::Explorer(ExplorerMessage::Group(GroupMessage::Done));
            let line = |label: &'static str, value: String, mark: bool| -> Widget<'static, Message> {
                row![
                    text(label).size(12).color(p.text_secondary).width(Length::FillPortion(2)),
                    container(a11y::node(
                        text_input("", &value).on_input(typed(mark)).on_submit(done()).size(12).padding([2, 6]),
                        a11y::Node::new(a11y::Role::TextField, label).value(value.clone()),
                    ))
                    .width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center)
                .into()
            };
            let mut rows = column![
                line(l.text("Groepsnaam", "Group name"), typing(false, &group.name), false),
                prop_row(p, l.text("Elementen", "Elements").into(), group.members.len().to_string()),
                iced::widget::checkbox(group.assembly)
                    .label(l.text("Samenstel (assembly)", "Assembly"))
                    .on_toggle(move |on| Message::Explorer(ExplorerMessage::Group(GroupMessage::Assembly(id, on))))
                    .size(14)
                    .text_size(12),
            ]
            .spacing(5);
            if group.assembly {
                rows = rows.push(line(l.text("Merk", "Mark"), typing(true, group.mark.as_deref().unwrap_or_default()), true));
            }
            // the point it is moved and turned by, and the parts of the gizmo that stands there
            let moving = self.modeller.transform.as_ref().is_some_and(|t| t.origin == Some(id));
            let at = group.origin.map_or_else(|| l.text("midden van de groep", "middle of the group").to_string(), |o| {
                let mm = |v: f64| format!("{:.0}", v * 1000.0);
                format!("{} · {} · {} mm", mm(o.x), mm(o.y), mm(o.z))
            });
            rows = rows.push(prop_row(p, l.text("Nulpunt (x · y · z)", "Origin (x · y · z)").into(), at));
            let act = |word: &'static str, message: Option<GroupMessage>| {
                a11y::named(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press_maybe(message.map(|m| Message::Explorer(ExplorerMessage::Group(m)))), a11y::Role::Button, word)
            };
            rows = rows.push(act(if moving { l.text("Klik het nieuwe nulpunt · stoppen", "Click the new origin · stop") } else { l.text("Nulpunt verplaatsen", "Move the origin") }, Some(GroupMessage::MoveOrigin(id))));
            if group.origin.is_some() {
                rows = rows.push(act(l.text("Nulpunt naar het midden", "Origin to the middle"), Some(GroupMessage::ResetOrigin(id))));
            }
            {
                use crate::app::kinds::modeller::gizmo::GizmoSwitch;
                let parts = self.gizmo_parts;
                for switch in std::iter::once(GizmoSwitch::Shown).chain(GizmoSwitch::PARTS.into_iter().filter(|_| parts.shown)) {
                    rows = rows.push(iced::widget::checkbox(parts.has(switch)).label(switch.label(l)).on_toggle(move |_| Message::ToggleGizmo(switch)).size(14).text_size(12));
                }
            }
            // its drawing: a plan and two sections of it alone, with their dimensions, on a sheet
            let word = if group.assembly { l.text("Samensteltekening", "Assembly drawing") } else { l.text("Groepstekening", "Group drawing") };
            rows = rows.push(a11y::named(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawing(l)), a11y::Role::Button, word));
            return Some(rows.into());
        }
        if self.defined().is_none() {
            // several loose bars: what they are for, all of them at once
            if let Some(sort) = self.bar_sort_row(p, l) { return Some(column![sort].into()); }
            if self.selected_modelled().len() > 1 {
                let mut rows: Vec<Widget<'static, Message>> = self.flip_row(p, l).into_iter().collect();
                rows.extend(self.grades_row(p, l));
                rows.extend(self.flow_row(p, l));
                rows.extend(self.fitting_fields(p, l));
                rows.extend(self.pile_switches(&self.selected_modelled(), l));
                rows.extend(self.mark_sheets_row(p, l));
                return (!rows.is_empty()).then(|| iced::widget::Column::with_children(rows).spacing(5).into());
            }
            let source = self.source_gripped()?;
            let Shape::Linear(axis) = source.shape else { return None };
            let edit = l.text("Sweep bewerken", "Edit sweep");
            let label = l.text("Lengte (mm)", "Length (mm)");
            let length = axis.start.distance(axis.end);
            return Some(column![
                a11y::named(button(text(edit).size(12)).on_press(Message::EditMode), a11y::Role::Button, edit),
                prop_row(p, label.into(), shown_mm(&format!("{length:.4}"))),
                prop_row(p, l.text("Profiel", "Profile").into(), axis.profile.name()),
            ].spacing(5).into());
        }
        let e = self.defined()?;
        let shape = e.shape_in_project(&self.modeller.model.grid);
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        use ElementField as F;
        let mut rows = column![field(l.text("Naam", "Name"), F::Name)].spacing(5);
        if let Some(bim_core::studio::StudioDesign::Assembly { frame_id,parts,.. }) = e.studio.as_deref() {
            let editor=if frame_id.is_some() {"Open Frame Studio"} else {"Open Stair Studio"};
            rows=rows.push(prop_row(p,l.text("Bewerken (Tab)","Edit (Tab)").into(),editor.to_owned()))
                .push(prop_row(p,l.text("Onderdelen","Parts").into(),parts.len().to_string()));
            for (f,name) in [(F::Base,l.text("Basis (m)","Base (m)")),(F::Turn,l.text("Draaiing (°)","Turn (°)"))] {
                if value(&shape,f).is_some() { rows=rows.push(field(name,f)); }
            }
            return Some(rows.into());
        }
        // what is cast into another element: what it is, its sizes, and the element that holds it
        if let (Some(cast), Shape::Point(point)) = (&e.cast_in, &shape) {
            let dutch = l == openaec_ui::Language::Dutch;
            let host = self.modeller.model.get(cast.host).map_or_else(|| "-".to_string(), |h| h.name.clone());
            if cast.kind.recess() {
                rows = rows.push(prop_row(p, l.text("Soort", "Kind").into(), cast.kind.name(dutch).to_string()));
                for (f, name) in crate::recesses::rows(cast.kind, l) {
                    rows = rows.push(field(name, f));
                }
                rows = rows.push(prop_row(p, l.text("Sparing in", "Recess in").into(), host));
                return Some(rows.into());
            }
            rows = rows
                .push(prop_row(p, l.text("Soort", "Kind").into(), cast.kind.name(dutch).to_string()))
                .push(prop_row(p, l.text("Aanduiding", "Designation").into(), cast.kind.designation(point.size)))
                .push(field(if cast.kind.round() { l.text("Diameter (m)", "Diameter (m)") } else { l.text("Breedte (m)", "Width (m)") }, F::Width));
            if !cast.kind.round() {
                rows = rows.push(field(l.text("Diepte (m)", "Depth (m)"), F::Depth));
            }
            // a sleeve is as long as its host is thick
            rows = if cast.kind.through() { rows.push(prop_row(p, l.text("Lengte (mm)", "Length (mm)").into(), shown_mm(&self.element_field_text(e, F::Height)))) } else { rows.push(field(l.text("Lengte (m)", "Length (m)"), F::Height)) };
            rows = rows.push(prop_row(p, l.text("Ingestort in", "Cast into").into(), host));
            return Some(self.stop_rows(e, rows, p, l).into());
        }
        if e.void_form().is_some() {
            return Some(self.void_rows(e, rows, p, l).into());
        }
        rows = self.frame_void_row(e, rows, p, l);
        rows = self.host_void_rows(e, rows, p, l);
        if let Some(sort) = self.bar_sort_row(p, l) { rows = rows.push(sort); }
        if let Shape::Linear(axis) = &shape {
            if axis.role.is_service() {
                rows=rows.push(field(l.text("Lengte (m)","Length (m)"), F::AxisLength))
                    .push(prop_row(p,l.text("Profiel","Section").into(),axis.profile.name()));
            }
            if axis.role.is_member() {
                let edit = if self.modeller.edit.is_some() { l.text("Sweep afronden", "Finish sweep") } else { l.text("Sweep bewerken", "Edit sweep") };
                rows = rows.push(a11y::named(button(text(edit).size(12)).on_press(Message::EditMode), a11y::Role::Button, edit))
                    .push(field(l.text("Lengte (m)", "Length (m)"), F::AxisLength))
                    .push(prop_row(p, l.text("Profiel", "Profile").into(), axis.profile.name()));
                if let Some(flip) = self.flip_row(p, l) { rows = rows.push(flip); }
            }
        }
        // a drawing of this element alone, on a sheet of its own
        if crate::app::drawings::element_drawing::frame(&shape).is_some() {
            let word = if e.reinforcement.is_some() || e.plate_bars().is_some() { l.text("Wapeningstekening", "Reinforcement drawing") } else { l.text("Elementtekening", "Element drawing") };
            rows = rows.push(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawing(l)));
        }
        if let Some(number) = e.pile_number() {
            rows = rows.push(text(format!("{} {number:02}", l.text("Paalnummer", "Pile number"))).size(12))
                .push(field(l.text("Paalmerk", "Pile mark"), F::PileMark));
        }
        if let Some(pile) = self.pile_rows(e, p, l).or_else(|| self.zone_rows(e, p, l)) {
            rows = rows.push(pile);
        }
        rows = rows.extend(self.pile_switches(&[e.id], l));
        let has = |f: F| value(&shape, f).is_some();
        let fields: [(F, &str); 15] = [
            (F::Height, l.text("Hoogte (m)", "Height (m)")),
            (F::Risers, l.text("Aantal optreden", "Risers")),
            (F::Winders, l.text("Treden per bocht", "Winders per turn")),
            (F::Thickness, l.text("Dikte (m)", "Thickness (m)")),
            (F::Base, l.text("Basis (m)", "Base (m)")),
            (F::Width, l.text("Breedte (m)", "Width (m)")),
            (F::Depth, l.text("Diepte (m)", "Depth (m)")),
            (F::Diameter, l.text("Diameter (m)", "Diameter (m)")),
            (F::Turn, l.text("Draaiing (°)", "Turn (°)")),
            (F::Slope, l.text("Helling (°)", "Slope (°)")),
            (F::Eave, l.text("Dakvoet (rand nr.)", "Eave (edge no.)")),
            (F::Fall, l.text("Afschot (1:n)", "Fall (1:n)")),
            (F::Invert, l.text("Binnenonderkant begin (m)", "Invert at start (m)")),
            (F::SpacingAlong, l.text("Raster langs (m)", "Spacing along (m)")),
            (F::SpacingUp, l.text("Raster omhoog (m)", "Spacing up (m)")),
        ];
        let system_type = match &shape {
            Shape::System(bim_core::SystemDef { system_type: Some(t), .. }) => Some(t),
            _ => None,
        };
        if let Some(t) = system_type {
            // a frame made in prefab units: their lengths, its frame as long as its corners make it
            let asked = matches!(&e.shape, Shape::System(s) if !s.breaks.is_empty());
            if t.framing.is_some_and(|f| f.unit.is_some()) || asked {
                if let Ok(units) = bim_core::system::joined_units(&self.modeller.model, e) {
                    let lengths: Vec<String> = units.iter().map(|u| bim_library::millimetres(*u, crate::app::kinds::library::explorer_tab::lang(l))).collect();
                    rows = rows.push(prop_row(p, l.text("Prefab-elementen", "Prefab units").to_string(), lengths.join(" + ")));
                }
            }
            // where it meets another frame in a corner: which of the two runs through
            let ends = [l.text("Hoek bij begin", "Corner at start"), l.text("Hoek bij eind", "Corner at end")];
            for (meeting, end) in bim_core::system::corners(&self.modeller.model, e).into_iter().zip(ends) {
                let Some(meeting) = meeting else { continue };
                let role = if meeting.through { l.text("Loopt door", "Runs through") } else { l.text("Stopt tegen de andere", "Stops against the other") };
                rows = rows.push(prop_row(p, end.to_string(), role.to_string()));
            }
            // where it stands against the side of another frame, and how many stand against its own
            let tees = bim_core::system::tees(&self.modeller.model, e);
            let ends = [l.text("T-aansluiting bij begin", "T junction at start"), l.text("T-aansluiting bij eind", "T junction at end")];
            for (_, end) in tees.ends.into_iter().zip(ends).filter(|(with, _)| with.is_some()) {
                rows = rows.push(prop_row(p, end.to_string(), l.text("Staat tegen de andere", "Stands against the other").to_string()));
            }
            if !tees.sides.is_empty() {
                rows = rows.push(prop_row(p, l.text("Wanden ertegenaan", "Frames against it").to_string(), tees.sides.len().to_string()));
            }
        }
        // a floor of slabs lies: what is a wall's height is how far its slabs span, and its base is
        // where its top is
        let lies = matches!(&shape, Shape::System(s) if s.lies());
        let fields = fields.map(|(f, label)| match f {
            F::Height if lies => (f, l.text("Overspanning (m)", "Span (m)")),
            F::Base if lies => (f, l.text("Bovenkant (m)", "Top (m)")),
            _ => (f, label),
        });
        for (f, label) in fields.into_iter().filter(|(f, _)| has(*f) && !(e.surface.is_some() && matches!(f, F::Slope | F::Eave))) {
            // what the type gives is shown, not typed (the selector at the top names the type)
            let fixed = match f {
                // a top that reaches a level gives the height
                F::Height => e.top.is_some(),
                _ => crate::type_select::type_defined(e, f),
            };
            rows = if fixed { rows.push(given_row(p, label, self.element_field_text(e, f))) } else { rows.push(field(label, f)) };
        }
        if let Some(falls) = crate::falls::FallsExt::fall_rows(self, e, p, l) {
            rows = rows.push(falls);
        }
        if let Some(pit) = crate::excavation::ExcavationExt::dig_rows(self, e, p, l) {
            rows = rows.push(pit);
        }
        if let Some(dormers) = crate::dormers::DormersExt::dormer_rows(self, e, p, l) {
            rows = rows.push(dormers);
        }
        if let Some(ties) = crate::ties::TiesExt::tie_rows(self, e, p, l) {
            rows = rows.push(ties);
        }
        if let Some(paint) = crate::paint::PaintExt::paint_rows(self, e, p, l) {
            rows = rows.push(paint);
        }
        if let Some(mass) = crate::massing::MassingExt::mass_rows(self, e, p, l) {
            rows = rows.push(mass);
        }
        // a door, a window or an opening: into another wall
        if crate::openings::OpeningsExt::walled_opening(self).is_some() {
            let (label, on) = if self.modeller.rehosting.is_some() { (l.text("Klik op de wand", "Click the wall"), true) } else { (l.text("Naar andere wand", "To another wall"), false) };
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.ribbon_button(on, s)).on_press(Message::PickWall), a11y::Role::Button, label));
        }
        // a wall along an arc
        if e.can_bow() {
            let label = l.text("Pijl van de boog naar buiten (mm)", "Rise of the arc to the outside (mm)");
            rows = rows.push(crate::element_props::field_row(p, label, self.element_field_text(e, ElementField::Bow), ElementField::Bow));
        }
        // a wall: up to the roof or floor above it, or let go of it
        if matches!(&shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
            match e.under.and_then(|id| self.modeller.model.get(id)) {
                Some(above) => {
                    rows = rows
                        .push(prop_row(p, l.text("Bovenkant tot onder", "Top up to the underside of").to_string(), above.name.clone()))
                        .push(press(l.text("Bovenkant losmaken", "Let go of the top"), Message::AttachTop(false)));
                }
                None if self.modeller.model.slab_above(e).is_some() => {
                    rows = rows.push(press(l.text("Bovenkant tot dak of vloer erboven", "Top up to the roof or floor above"), Message::AttachTop(true)));
                }
                None => {}
            }
        }
        // and down to the floor or roof it stands on
        if matches!(&shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
            match e.on.and_then(|id| self.modeller.model.get(id)) {
                Some(below) => {
                    rows = rows
                        .push(prop_row(p, l.text("Onderkant op", "Foot on").to_string(), below.name.clone()))
                        .push(press(l.text("Onderkant losmaken", "Let go of the foot"), Message::AttachBase(false)));
                }
                None if self.modeller.model.slab_below(e).is_some() => {
                    rows = rows.push(press(l.text("Onderkant op vloer of dak eronder", "Foot on the floor or roof below"), Message::AttachBase(true)));
                }
                None => {}
            }
        }
        // a slab is a floor, a roof or a ceiling: the same element, to change into another
        if let Shape::Planar(PlanarDef { form: PlanarForm::Slab { role, .. }, .. }) = &shape {
            let mut kinds = iced::widget::Row::new().spacing(4);
            for (of, name) in [(bim_core::SlabRole::Floor, l.text("Vloer", "Floor")), (bim_core::SlabRole::Roof, l.text("Dak", "Roof")), (bim_core::SlabRole::Ceiling, l.text("Plafond", "Ceiling"))] {
                let on = *role == of;
                let choice = button(text(name).size(12)).padding([3, 10])
                    .style(move |_, st| p.ribbon_button(on, st))
                    .on_press(Message::SlabRole(of));
                kinds = kinds.push(a11y::named(choice, a11y::Role::Button, name));
            }
            rows = rows.push(prop_row(p, l.text("Soort", "Kind").to_string(), String::new())).push(kinds);
        }
        // a member: its strength class, its ends and its length
        let kind = e.linear_kind();
        if kind.is_some_and(bim_core::LinearKind::takes_grade) {
            rows = rows.push(field(l.text("Sterkteklasse", "Grade"), F::Grade));
        }
        // a member's reinforcement: given and taken away, its sizes, and what it weighs
        if kind.is_some_and(bim_core::LinearKind::may_carry_reinforcement) {
            let label = if e.reinforcement.is_some() { l.text("Wapening verwijderen", "Remove reinforcement") } else { l.text("Wapening", "Reinforcement") };
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Reinforce(e.reinforcement.is_none())), a11y::Role::Button, label));
            if let (Some(r), Some(Ok(bars))) = (&e.reinforcement, bars_of(&self.modeller.model, e)) {
                let rules = self.document.bar_rules().in_concrete(e.grade.as_deref());
                let weight: f64 = bars.iter().map(|b| b.made_weight(&rules)).sum();
                rows = rows
                    .push(prop_row(p, l.text("Wapening", "Reinforcement").to_string(), format!("{} · {weight:.0} kg", bars_text(r))))
                    .push(field(l.text("Dekking (m)", "Cover (m)"), F::Cover));
                let hoops = bars.iter().any(|b| matches!(b.shape, bim_core::reinforcement::BarShape::Hoop(_)));
                if e.linear_kind() == Some(bim_core::LinearKind::Column) && !hoops {
                    let label = l.text("Poerkorf", "Pile cap basket");
                    rows = rows.push(a11y::node(iced::widget::checkbox(r.basket).label(label).on_toggle(Message::Basket).size(14).text_size(12), a11y::Node::new(a11y::Role::CheckBox, label).checked(r.basket)));
                }
                rows = if r.basket {
                    rows.push(field(l.text("Staven onder, langs", "Bottom bars, along"), F::BottomBars))
                        .push(field(l.text("Diameter onder, langs (m)", "Bottom diameter, along (m)"), F::BottomBar))
                        .push(field(l.text("Staven onder, dwars", "Bottom bars, across"), F::SideBars))
                        .push(field(l.text("Diameter onder, dwars (m)", "Bottom diameter, across (m)"), F::SideBar))
                        .push(field(l.text("Staven boven, elke richting", "Top bars, each way"), F::TopBars))
                        .push(field(l.text("Diameter boven (m)", "Top diameter (m)"), F::TopBar))
                } else if bars.iter().any(|b| matches!(b.shape, bim_core::reinforcement::BarShape::Hoop(_))) {
                    rows.push(field(l.text("Staven rondom", "Bars all round"), F::BottomBars))
                        .push(field(l.text("Diameter staven (m)", "Bar diameter (m)"), F::BottomBar))
                } else {
                    let rows = rows
                        .push(field(l.text("Staven boven", "Top bars"), F::TopBars))
                        .push(field(l.text("Diameter boven (m)", "Top diameter (m)"), F::TopBar))
                        .push(field(l.text("Staven onder", "Bottom bars"), F::BottomBars))
                        .push(field(l.text("Diameter onder (m)", "Bottom diameter (m)"), F::BottomBar))
                        .push(field(l.text("Flankstaven per zijde", "Bars up each side"), F::SideBars));
                    if r.side.count > 0 { rows.push(field(l.text("Diameter flank (m)", "Side diameter (m)"), F::SideBar)) } else { rows }
                };
                rows = rows
                    .push(field(l.text("Beugel (m)", "Stirrup (m)"), F::Stirrup))
                    .push(field(l.text("Beugelafstand (m)", "Stirrup spacing (m)"), F::StirrupSpacing));
                if bars.iter().any(|b| b.kind == bim_core::reinforcement::BarKind::Lying) {
                    rows = rows.push(field(l.text("Hoekstaven (m)", "Corner bars (m)"), F::CornerBar));
                }
                rows = rows.push(self.extra_rows(e, p, l));
                if !r.basket {
                    use crate::app::kinds::modeller::rebar::MemberExtra;
                    let add = |label: &'static str, what| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ExtraAdd(what)), a11y::Role::Button, label);
                    rows = rows
                        .push(add(l.text("Dichtere beugels aan beide einden", "Closer stirrups at both ends"), MemberExtra::EndStirrups))
                        .push(add(l.text("Bijleg onder over de lengte", "Extra bars below along it"), MemberExtra::Below))
                        .push(add(l.text("Bijleg boven aan beide einden", "Extra bars on top at both ends"), MemberExtra::EndTops));
                }
                if !self.slab_ties().is_empty() {
                    let label = l.text("Koppelhaarspelden naar de vloer", "Hairpins into the slab");
                    rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::TieToSlab), a11y::Role::Button, label));
                }
                if let Some(row) = self.reinforce_type_row(e, p, l) {
                    rows = rows.push(row);
                }
            }
        }
        if let Shape::Planar(PlanarDef { form: PlanarForm::Stair { height, risers, shape, .. }, .. }) = &shape {
            rows = rows.push(crate::dutch_stair::DutchStairExt::dutch_stair_rows(self, *height, *risers, shape, p, l));
        }
        // a slab's or a wall's nets: given and taken away, their sizes, and what they weigh
        if matches!(&shape, Shape::Planar(_)) {
            rows = rows.push(field(l.text("Sterkteklasse", "Grade"), F::Grade)).push(self.cover_rows(e, p, l)).push(crate::dutch_cover::DutchCoverExt::dutch_cover_rows(self, e, p, l));
            let label = match (e.nets.is_some(), e.bar_areas.is_empty()) {
                (true, true) => l.text("Wapening verwijderen", "Remove reinforcement"),
                (true, false) => l.text("Basisnet verwijderen", "Remove base net"),
                (false, true) => l.text("Wapening", "Reinforcement"),
                (false, false) => l.text("Basisnet", "Base net"),
            };
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Reinforce(e.nets.is_none())), a11y::Role::Button, label));
            rows = rows.push(self.area_list(e, p, l));
            if let (Some(n), Some(Ok(bars))) = (&e.nets, bars_of(&self.modeller.model, e)) {
                let rules = self.document.bar_rules().in_concrete(e.grade.as_deref());
                let weight: f64 = bars.iter().map(|b| b.made_weight(&rules)).sum();
                let holed = wall_of(e).is_some() && !self.modeller.model.openings_of(e.id).is_empty();
                let press = |label: String, message: Message| a11y::named(button(text(label.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
                let equal = self.equal_walls(e).len();
                if equal > 0 {
                    rows = rows.push(press(format!("{} {equal} {}", l.text("Zelfde wapening op", "Same reinforcement on"), if equal == 1 { l.text("gelijke wand", "equal wall") } else { l.text("gelijke wanden", "equal walls") }), Message::ReinforceEqual));
                }
                if let Some(row) = self.reinforce_type_row(e, p, l) {
                    rows = rows.push(row);
                }
                if holed {
                    let on = n.cages.is_some();
                    let label = l.text("Korven rond openingen", "Cages round openings");
                    rows = rows.push(a11y::node(iced::widget::checkbox(on).label(label).on_toggle(Message::Cages).size(14).text_size(12), a11y::Node::new(a11y::Role::CheckBox, label).checked(on)));
                    if on {
                        rows = rows
                            .push(prop_row(p, l.text("Wapening", "Reinforcement").to_string(), format!("{} · {weight:.0} kg", nets_text(n, true, "", ""))));
                        for size in bim_core::reinforcement::CageSize::ALL {
                            let (nl, en) = size.names();
                            rows = rows.push(field(l.text(nl, en), F::Cage(*size)));
                        }
                    }
                }
                if !(holed && n.cages.is_some()) {
                // the nets of a wall lie on its left and its right, as its covers do
                let wall = matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }));
                let [low, high, low_bar, low_spacing, high_bar, high_spacing] = if wall {
                    [l.text("links", "left"), l.text("rechts", "right"), l.text("Net links Ø (m)", "Left net Ø (m)"), l.text("Net links h.o.h. (m)", "Left net spacing (m)"), l.text("Net rechts Ø (m)", "Right net Ø (m)"), l.text("Net rechts h.o.h. (m)", "Right net spacing (m)")]
                } else {
                    [l.text("onder", "bottom"), l.text("boven", "top"), l.text("Ondernet Ø (m)", "Bottom net Ø (m)"), l.text("Ondernet h.o.h. (m)", "Bottom net spacing (m)"), l.text("Bovennet Ø (m)", "Top net Ø (m)"), l.text("Bovennet h.o.h. (m)", "Top net spacing (m)")]
                };
                rows = rows
                    .push(prop_row(p, l.text("Wapening", "Reinforcement").to_string(), format!("{} · {weight:.0} kg", nets_text(n, false, low, high))))
                    .push(field(low_bar, F::BottomBar))
                    .push(field(low_spacing, F::BottomSpacing))
                    .push(field(high_bar, F::TopBar))
                    .push(field(high_spacing, F::TopSpacing))
                    .push(self.wall_bar_buttons(e, p, l))
                    .push(self.extra_rows(e, p, l));
                }
            }
        }
        for (label, value) in self.member_rows(e, l) {
            rows = rows.push(prop_row(p, label, value));
        }
        // between levels: the level it stands on and the one its top reaches
        rows = rows.push(self.base_level_row(e, p, l));
        rows = rows.push(self.top_rows(e, p, l));
        // a wall: how it is joined to the walls it meets
        rows = rows.push(self.wall_joint_rows(e, p, l));
        // a join: its kind to choose, and an end plate's sizes
        if let Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) = &shape {
            let Shape::Connection(c) = &shape else { return None };
            rows = rows.push(self.connector_rows(p, l, c, *j));
        }
        if let Shape::Connection(c) = &shape {
            if !matches!(c.kind, ConnectionKind::Cut | ConnectionKind::Joint(_)) {
                let choice = |label: &str, kind: ConnectionKind| {
                    let on = std::mem::discriminant(&c.kind) == std::mem::discriminant(&kind);
                    a11y::named(button(text(label.to_string()).size(12))
                        .padding([3, 10])
                        .style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) })
                        .on_press(Message::JoinKind(kind)),a11y::Role::Button,label)
                };
                let name = |id: bim_core::ElementId| self.modeller.model.get(id).map_or_else(String::new, |e| e.name.clone());
                let systems = [c.primary, c.secondary].iter().any(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() == bim_core::BaseKind::System));
                // (a framed system meets a wall or a slab as another one does)
                let of = |base: bim_core::BaseKind| c.members().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.base() == base)).count();
                let planars = of(bim_core::BaseKind::Planar) > 0 && of(bim_core::BaseKind::Planar) + of(bim_core::BaseKind::System) == c.members().count();
                let linear=self.modeller.model.get(c.primary).and_then(|e|e.linear_kind());
                if linear.is_some() {
                    // what each does in it; members kept apart and a cap (its one run is both
                    // its members) do nothing to another
                    if self.modeller.model.roles(c).is_empty() {
                        let members = if c.primary == c.secondary { 1 } else { usize::MAX };
                        for (i,id) in c.members().enumerate().take(members) {
                            rows=rows.push(prop_row(p, if i==0 {l.text("Hoofdelement","Primary").to_string()} else {format!("{} {i}",l.text("Aansluiting","Branch"))}, name(id)));
                        }
                    }
                    rows = self.role_rows(p, l, rows, c);
                }
                let walls = c.members().all(|id| self.modeller.model.get(id).is_some_and(|e| e.shape.is_wall()));
                rows = if planars && !c.others.is_empty() {
                    // three or more walls at one point: one runs through, or all are mitred
                    let rows = rows.push(row![choice(l.text("Eén loopt door", "One runs through"), ConnectionKind::Butt), choice(l.text("Alles verstek", "All mitred"), ConnectionKind::Mitre)].spacing(6));
                    if c.kind == ConnectionKind::Butt {
                        c.members().fold(rows, |rows, id| {
                            if id == c.primary {
                                rows.push(prop_row(p, l.text("Loopt door", "Runs through").to_string(), name(id)))
                            } else {
                                let go = a11y::named(button(text(l.text("Laten doorlopen", "Let it run through")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::JoinThrough(id)), a11y::Role::Button, l.text("Laten doorlopen", "Let it run through"));
                                rows.push(row![text(name(id)).size(12).width(Length::Fill), go].align_y(Center))
                            }
                        })
                    } else {
                        rows
                    }
                } else if planars {
                    // planar elements meeting along a line: how their edges are finished
                    let finish = |label: &str, f: bim_core::EdgeFinish| {
                        let on = c.kind != ConnectionKind::Apart && c.finish() == f;
                        button(text(label.to_string()).size(12))
                            .padding([3, 10])
                            .style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) })
                            .on_press(Message::JoinFinish(f))
                    };
                    let lap = (walls || c.line.gap.is_none()).then(|| finish(l.text("Liplas", "Half lap"), bim_core::EdgeFinish::Lap));
                    let rows = rows
                        .push(text(l.text("Randafwerking", "Edge finish")).size(12).color(p.text_secondary))
                        .push(
                            row![
                                finish(l.text("Haaks", "Square"), bim_core::EdgeFinish::Square),
                                finish(l.text("Verstek", "Mitre"), bim_core::EdgeFinish::Mitre),
                                finish(l.text("Afgeschuind", "Bevel"), bim_core::EdgeFinish::Bevel),
                            ]
                            .push(lap)
                            .push(choice(l.text("Los", "Apart"), ConnectionKind::Apart))
                            .spacing(6)
                            .wrap(),
                        )
                        .push(self.join_type_picker(p, l, c));
                    let joined = c.kind != ConnectionKind::Apart;
                    let rows = if joined && c.finish() == bim_core::EdgeFinish::Bevel { rows.push(field(l.text("Afschuinafstand (m)", "Bevel distance (m)"), F::Bevel)) } else { rows };
                    // square: one runs through, the other stops at its face
                    if joined && c.finish() == bim_core::EdgeFinish::Square && c.others.is_empty() {
                        let turn = a11y::named(button(text(l.text("Andere loopt door", "Other runs through")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::SwapJoin), a11y::Role::Button, l.text("Andere loopt door", "Other runs through"));
                        rows.push(prop_row(p, l.text("Loopt door", "Runs through").to_string(), name(c.primary))).push(prop_row(p, l.text("Stopt ertegen", "Stops against it").to_string(), name(c.secondary))).push(turn)
                    } else {
                        rows
                    }
                } else if systems {
                    // two building systems: joined butt (the first runs through a corner) or apart
                    let turn = a11y::named(button(text(l.text("Andere loopt door", "Other runs through")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::SwapJoin), a11y::Role::Button, l.text("Andere loopt door", "Other runs through"));
                    let rows = rows.push(row![choice(l.text("Stomp", "Butt"), ConnectionKind::Butt), choice(l.text("Los", "Apart"), ConnectionKind::Apart)].spacing(6));
                    if c.kind == ConnectionKind::Butt {
                        rows.push(prop_row(p, l.text("Loopt door", "Runs through").to_string(), name(c.primary))).push(prop_row(p, l.text("Stopt ertegen", "Stops against it").to_string(), name(c.secondary))).push(turn)
                    } else {
                        rows
                    }
                } else if matches!(c.kind, ConnectionKind::Cap(_)) {
                    rows.push(self.join_type_picker(p, l, c)).push(field(l.text("Lengte (m)", "Fitting length (m)"), F::FittingLength))
                } else if let Some(base)=linear.filter(|k|k.is_service()) {
                    let role=base.service_role();
                    let tee = ConnectionKind::Tee(bim_core::join::Tee::of(role));
                    let tee = self.fitting_of_type(&ConnectionDef { kind: tee, ..c.clone() }).unwrap_or(tee);
                    let mut options=row![choice(if c.others.is_empty() { l.text("T-stuk","Tee") } else { l.text("Kruisstuk","Cross") }, tee)].spacing(4);
                    if c.others.is_empty() {
                        // a bend as the type of the runs has it
                        let bend = ConnectionKind::Bend(bim_core::join::Bend::of(role));
                        let bend = self.fitting_of_type(&ConnectionDef { kind: bend, ..c.clone() }).unwrap_or(bend);
                        options=options.push(choice(l.text("Bocht","Bend"),bend))
                            .push(choice(l.text("Verloop","Transition"),ConnectionKind::Transition(bim_core::join::Transition::of(role))));
                    }
                    rows=rows.push(options).push(self.join_type_picker(p,l,c));
                    match c.kind {
                        ConnectionKind::Bend(bend)=>{
                            use bim_core::join::BendMake;
                            let makes=BendMake::ALL.iter().fold(row![].spacing(4),|makes,make|{
                                let label=match make {
                                    BendMake::Smooth=>l.text("Vloeiend","Smooth"),
                                    BendMake::Segments=>l.text("Segmenten","Segments"),
                                    BendMake::Mitre=>l.text("Verstek","Mitre"),
                                };
                                let on=bend.make==*make;
                                makes.push(a11y::named(button(text(label).size(12)).padding([3,10])
                                    .style(move |_,s| if on {p.primary_button(s)} else {p.row_button(s)})
                                    .on_press(Message::JoinKind(ConnectionKind::Bend(bim_core::join::Bend{make:*make,..bend}))),a11y::Role::Button,label))
                            });
                            rows.push(makes).push(field(l.text("Radiusfactor","Radius factor"),F::BendFactor))
                        }
                        ConnectionKind::Transition(made) if made.offset.is_some()=>{
                            use bim_core::join::{Offset,Transition};
                            let makes=Offset::ALL.iter().fold(row![].spacing(4),|makes,make|{
                                let label=match make {
                                    Offset::Straight=>l.text("Recht","Straight"),
                                    Offset::Round=>l.text("Vloeiend","Smooth"),
                                };
                                let on=made.offset==Some(*make);
                                makes.push(a11y::named(button(text(label).size(12)).padding([3,10])
                                    .style(move |_,s| if on {p.primary_button(s)} else {p.row_button(s)})
                                    .on_press(Message::JoinKind(ConnectionKind::Transition(Transition{offset:Some(*make),..made}))),a11y::Role::Button,label))
                            });
                            rows.push(makes).push(field(l.text("Lengte (m)","Fitting length (m)"),F::FittingLength))
                        }
                        ConnectionKind::Tee(made)=>{
                            use bim_core::join::{Tee,TeeMake};
                            let button_of=|label:&'static str,on:bool,to:Tee|a11y::named(button(text(label).size(12)).padding([3,10])
                                .style(move |_,s| if on {p.primary_button(s)} else {p.row_button(s)})
                                .on_press(Message::JoinKind(ConnectionKind::Tee(to))),a11y::Role::Button,label);
                            for makes in TeeMake::ALL.chunks(3) {
                                rows=rows.push(makes.iter().fold(row![].spacing(4),|line,make|{
                                    let label=match make {
                                        TeeMake::Straight=>l.text("Recht","Straight"),
                                        TeeMake::Saddle=>l.text("Zadel","Saddle"),
                                        TeeMake::Shoe=>l.text("Schoen","Shoe"),
                                        TeeMake::Cone=>l.text("Conisch","Conical"),
                                        TeeMake::Wye=>l.text("Y 45°","Wye 45°"),
                                    };
                                    line.push(button_of(label,made.make==*make,Tee{make:*make,..made}))
                                }));
                            }
                            // which way along the run it leans
                            if made.make.leans() {
                                rows=rows.push(button_of(l.text("Andere kant op","The other way"),made.turned,Tee{turned:!made.turned,..made}));
                            }
                            rows.push(field(l.text("Lengte (m)","Fitting length (m)"),F::FittingLength))
                        }
                        ConnectionKind::Transition(_) | ConnectionKind::Coupling(_)=>rows.push(field(l.text("Lengte (m)","Fitting length (m)"),F::FittingLength)),
                        _=>rows
                    }
                } else {
                    let library = l.text("Kies uit de catalogus…", "Pick from the catalogue…");
                    rows = rows.push(a11y::named(button(text(library).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Open(true))), a11y::Role::Button, library));
                    rows=rows.push(row![choice(l.text("Kopplaat","End plate"),ConnectionKind::EndPlate(bim_core::join::EndPlate::default())),
                        choice(l.text("Lip","Fin plate"),ConnectionKind::FinPlate(bim_core::join::FinPlate::default()))].spacing(4))
                        .push(row![choice(l.text("Stomp","Butt"),ConnectionKind::Butt),choice(l.text("Stomp op profiel","Butt to profile"),ConnectionKind::ButtToProfile)].spacing(4))
                        .push(self.join_type_picker(p,l,c));
                    if c.others.is_empty() {
                        rows.push(row![choice(l.text("Verstek","Mitre"),ConnectionKind::Mitre),
                            choice(l.text("Stuik","Splice"),ConnectionKind::Splice(bim_core::join::EndPlate::default())),
                            choice(l.text("Voetplaat","Base plate"),ConnectionKind::BasePlate(bim_core::join::BasePlate::default()))].spacing(4))
                    } else {rows}
                };
            }
            if let Some(row) = self.join_alike_row(c, p, l) {
                rows = rows.push(row);
            }
            // walls and slabs may be kept apart by a joint, as prefab elements are
            let all = |of: fn(&bim_core::Element) -> bool| c.members().all(|id| self.modeller.model.get(id).is_some_and(of));
            if matches!(c.kind, ConnectionKind::Butt | ConnectionKind::Mitre) && all(|e| matches!(e.base(), bim_core::BaseKind::Planar | bim_core::BaseKind::System)) && !all(|e| e.base() == bim_core::BaseKind::System) {
                let set = |label: &'static str, on: bool, message: Message| {
                    a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(message), a11y::Role::Button, label)
                };
                let gap = c.line.gap;
                rows = rows.push(text(l.text("Voeg", "Joint gap")).size(12).color(p.text_secondary)).push(
                    row![
                        set(l.text("Geen voeg", "No gap"), gap.is_none(), Message::JoinGap(None)),
                        set(l.text("Prefab, 10 mm", "Prefab, 10 mm"), gap == Some(0.01), Message::JoinGap(Some(0.01))),
                    ]
                    .spacing(6),
                );
                if gap.is_some() {
                    rows = rows.push(field(l.text("Voegbreedte (m)", "Gap width (m)"), F::JoinGap));
                    rows = rows.push(row![set(l.text("Gevuld", "Filled"), !c.line.open, Message::JoinFilled(true)), set(l.text("Open", "Left open"), c.line.open, Message::JoinFilled(false))].spacing(6));
                    if c.finish() == bim_core::EdgeFinish::Square && all(|e| e.shape.is_wall()) {
                        rows = rows.push(text(l.text("Eind van de wand die stopt", "End of the wall that stops")).size(12).color(p.text_secondary)).push(
                            row![
                                set(l.text("Evenwijdig aan de andere", "Parallel to the other"), !c.line.square_end, Message::JoinSquareEnd(false)),
                                set(l.text("Haaks op zichzelf", "Square to itself"), c.line.square_end, Message::JoinSquareEnd(true)),
                            ]
                            .spacing(6)
                            .wrap(),
                        );
                    }
                }
            }
            // the outer layer of a wall of layers can close its end
            let layered = |id| matches!(self.modeller.model.get(id).map(|e| &e.shape), Some(Shape::Planar(w)) if w.build_up.as_ref().is_some_and(|b| b.layers.len() > 1));
            if c.others.is_empty() && c.finish() == bim_core::EdgeFinish::Square && all(|e| e.shape.is_wall()) && layered(c.primary) {
                rows = rows.push(openaec_ui::design::widgets::checkbox(p.look, l.text("Buitenste laag om het wandeind", "Outer layer round the end of the wall"), c.line.wrapped, Some(Message::JoinWrapped)));
            }
            if all(|e| matches!(e.base(), bim_core::BaseKind::Planar | bim_core::BaseKind::System)) && !all(|e| e.base() == bim_core::BaseKind::System) {
                rows = rows.push(self.join_edge_rows(c, p, l));
            }
            // what it is to the analysis model
            if let Some(fixity) = c.fixity() {
                let word = match fixity {
                    bim_core::Fixity::Pinned => l.text("Scharnierend", "Pinned"),
                    bim_core::Fixity::Rigid => l.text("Momentvast", "Rigid"),
                    bim_core::Fixity::SemiRigid => l.text("Verend", "Semi-rigid"),
                };
                // the stiffness is the engineer's: with none given the kind says what it is
                rows = rows
                    .push(prop_row(p, l.text("Voor de berekening", "For the analysis").to_string(), word.to_string()))
                    .push(field(l.text("Rotatiestijfheid (kNm/rad)", "Rotational stiffness (kNm/rad)"), F::Stiffness));
            }
            if matches!(c.kind, ConnectionKind::FinPlate(_)) {
                rows = rows
                    .push(field(l.text("Plaatdikte (m)", "Plate thickness (m)"), F::PlateThickness))
                    .push(field(l.text("Randafstand (m)", "Edge distance (m)"), F::PlateMargin))
                    .push(field(l.text("Bout (m)", "Bolt (m)"), F::Bolt))
                    .push(field(l.text("Gat (m)", "Hole (m)"), F::Hole))
                    .push(field(l.text("Aantal bouten", "Number of bolts"), F::BoltRows));
            }
            if matches!(c.kind, ConnectionKind::BasePlate(_)) {
                rows = rows
                    .push(field(l.text("Plaatdikte (m)", "Plate thickness (m)"), F::PlateThickness))
                    .push(field(l.text("Plaat voorbij profiel (m)", "Plate past profile (m)"), F::PlateMargin))
                    .push(field(l.text("Ondersabeling (m)", "Grout (m)"), F::Grout))
                    .push(field(l.text("Anker (m)", "Anchor (m)"), F::Bolt))
                    .push(field(l.text("Gat (m)", "Hole (m)"), F::Hole))
                    .push(field(l.text("Ankerlengte (m)", "Anchor length (m)"), F::AnchorLength));
            }
            if matches!(c.kind, ConnectionKind::EndPlate(_) | ConnectionKind::Splice(_)) {
                rows = rows
                    .push(field(l.text("Plaatdikte (m)", "Plate thickness (m)"), F::PlateThickness))
                    .push(field(l.text("Plaat voorbij profiel (m)", "Plate past profile (m)"), F::PlateMargin))
                    .push(field(l.text("Bout (m)", "Bolt (m)"), F::Bolt))
                    .push(field(l.text("Gat (m)", "Hole (m)"), F::Hole))
                    .push(field(l.text("Bouten per rij", "Bolts per row"), F::BoltRows));
            }
            // an end plate lies on the outermost face, or against the web of an I-section
            if let ConnectionKind::EndPlate(plate) = c.kind {
                let on = plate.follows_profile;
                let label = l.text("Plaat tegen het lijf", "Plate against the web");
                rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| if on { p.primary_button(s) } else { p.row_button(s) }).on_press(Message::JoinOnWeb(!on)), a11y::Role::Button, label));
            }
        }
        // a system with a grid of its own: how its bays are divided along its line
        if let Shape::System(s) = &shape {
            let t = s.system_type.as_ref();
            if t.is_none_or(|t| t.framing.is_none() && t.pattern == bim_library::Pattern::Stack) {
                let now = s.divided();
                let name = |d: bim_core::Division| match d {
                    bim_core::Division::Equal => l.text("Gelijk verdeeld", "Equal bays"),
                    bim_core::Division::FromStart => l.text("Heel vanaf begin", "Whole from the start"),
                    bim_core::Division::FromEnd => l.text("Heel vanaf eind", "Whole from the end"),
                    bim_core::Division::Centred => l.text("Gecentreerd", "Centred"),
                };
                rows = rows.push(text(format!("{}: {}", l.text("Verdeling", "Division"), name(now))).size(12));
                let pick = |d: bim_core::Division| a11y::named(button(text(name(d)).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::SetDivision(d)), a11y::Role::Button, name(d));
                rows = rows.push(row![pick(bim_core::Division::Equal), pick(bim_core::Division::FromStart)].spacing(6)).push(row![pick(bim_core::Division::FromEnd), pick(bim_core::Division::Centred)].spacing(6));
            }
        }
        // a floor made as a system: its openings, across it where a wall's are up it
        let lying = matches!(&shape, Shape::System(s) if s.lies());
        if lying {
            rows = rows.push(field(l.text("Richting platen (°)", "Slab direction (°)"), F::Turn));
        }
        if let (true, Some((openings, _))) = (lying, openings_of(&shape)) {
            for i in 0..openings.len() {
                let round = openings[i].framing.is_some_and(|f| f.round);
                let kind = if round { l.text("Ronde sparing", "Round opening") } else { l.text("Sparing", "Opening") };
                let remove = a11y::named(button(text(l.text("Verwijderen", "Remove")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::RemoveOpening(i)), a11y::Role::Button, l.text("Verwijderen", "Remove"));
                rows = rows
                    .push(row![text(format!("{kind} {}", i + 1)).size(12).width(Length::Fill), remove].align_y(Center))
                    .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::Along(i)))
                    .push(field(l.text("Uit de lijn (m)", "Off the line (m)"), F::Sill(i)));
                rows = if round {
                    rows.push(field(l.text("Diameter (m)", "Diameter (m)"), F::OpeningWidth(i)))
                } else {
                    rows.push(field(l.text("Breedte (m)", "Width (m)"), F::OpeningWidth(i))).push(field(l.text("Lengte (m)", "Length (m)"), F::OpeningHeight(i)))
                };
            }
            let add = |label: &str, round: bool| a11y::named(button(text(label.to_string()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::AddRecess(round)), a11y::Role::Button, label);
            rows = rows.push(row![add(l.text("Sparing toevoegen", "Add opening"), false), add(l.text("Ronde sparing toevoegen", "Add round opening"), true)].spacing(6));
            // the plan its slabs are laid from: on a sheet of the project, or as a file
            let label = l.text("Legplan op blad", "Laying plan on a sheet");
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::LayingSheet(l)), a11y::Role::Button, label));
            let label = l.text("Legplan…", "Laying plan…");
            rows = rows.push(a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawings(l)), a11y::Role::Button, label));
            rows = rows.push(sheets_button(p, l.text("Legplan op blad", "Laying plan on a sheet"), l));
        }
        if let (false, Some((openings, _))) = (lying, openings_of(&shape)) {
            for i in 0..openings.len() {
                let kind = if openings[i].sill <= bim_core::LINEAR_TOLERANCE { l.text("Deur", "Door") } else { l.text("Raam", "Window") };
                let remove = a11y::named(button(text(l.text("Verwijderen", "Remove")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::RemoveOpening(i)), a11y::Role::Button, l.text("Verwijderen", "Remove"));
                rows = rows
                    .push(row![text(format!("{kind} {}", i + 1)).size(12).width(Length::Fill), remove].align_y(Center))
                    .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::Along(i)))
                    .push(field(l.text("Borstwering (m)", "Sill (m)"), F::Sill(i)))
                    .push(field(l.text("Breedte (m)", "Width (m)"), F::OpeningWidth(i)))
                    .push(field(l.text("Hoogte (m)", "Height (m)"), F::OpeningHeight(i)));
                // in a timber frame: its framing, the type's until it is given its own
                if matches!(&shape, Shape::System(_)) {
                    rows = rows
                        .push(field(l.text("Latei (m)", "Header (m)"), F::OpeningHeader(i)))
                        .push(field(l.text("Doorgaande stijlen per zijde", "King studs per side"), F::OpeningKings(i)))
                        .push(field(l.text("Zijstijlen per zijde", "Trimmers per side"), F::OpeningTrimmers(i)));
                    if openings[i].framing.is_some() {
                        let reset = a11y::named(button(text(l.text("Als het type", "As the type")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::ResetOpeningFraming(i)), a11y::Role::Button, l.text("Als het type", "As the type"));
                        rows = rows.push(row![text(l.text("Eigen regelwerk", "Framing of its own")).size(12).width(Length::Fill), reset].align_y(Center));
                    }
                }
            }
            let add = |label: &str, door: bool| a11y::named(button(text(label.to_string()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::AddOpening(door)), a11y::Role::Button, label);
            rows = rows.push(row![add(l.text("Deur toevoegen", "Add door"), true), add(l.text("Raam toevoegen", "Add window"), false)].spacing(6));
        }
        // a curtain wall with a grid of its own: its lines, each typed where it stands or removed
        if let Shape::System(s) = &shape {
            if let Some(own) = s.grid.as_ref().filter(|_| crate::curtain::has_grid(s)) {
                let small = |label: &'static str, message: Message| a11y::named(button(text(label).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
                for i in 0..own.along.len() {
                    rows = rows
                        .push(row![text(format!("{} {}", l.text("Staande rasterlijn", "Upright grid line"), i + 1)).size(12).width(Length::Fill), small(l.text("Verwijderen", "Remove"), Message::RemoveGridLine(true, i))].align_y(Center))
                        .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::GridAlong(i)));
                }
                for i in 0..own.up.len() {
                    rows = rows
                        .push(row![text(format!("{} {}", l.text("Liggende rasterlijn", "Level grid line"), i + 1)).size(12).width(Length::Fill), small(l.text("Verwijderen", "Remove"), Message::RemoveGridLine(false, i))].align_y(Center))
                        .push(field(l.text("Boven de voet (m)", "Above its foot (m)"), F::GridUp(i)));
                }
                if own.released.is_empty() {
                    rows = rows.push(small(l.text("Gelijke vakken", "Equal bays"), Message::EqualGrid));
                }
            }
        }
        // a timber frame: the joints between its prefab units that were asked for
        if let Shape::System(s) = &shape {
            if s.system_type.as_ref().is_some_and(|t| t.framing.is_some()) {
                for i in 0..s.breaks.len() {
                    let remove = a11y::named(button(text(l.text("Verwijderen", "Remove")).size(11)).padding([2, 8]).style(move |_, s| p.row_button(s)).on_press(Message::RemoveBreak(i)), a11y::Role::Button, l.text("Verwijderen", "Remove"));
                    rows = rows
                        .push(row![text(format!("{} {}", l.text("Elementnaad", "Unit joint"), i + 1)).size(12).width(Length::Fill), remove].align_y(Center))
                        .push(field(l.text("Vanaf begin (m)", "From start (m)"), F::Break(i)));
                }
                let add = a11y::named(button(text(l.text("Elementnaad toevoegen", "Add unit joint")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::AddBreak), a11y::Role::Button, l.text("Elementnaad toevoegen", "Add unit joint"));
                rows = rows.push(add);
                // the drawings its units are made from in the workshop
                let draw = a11y::named(button(text(l.text("Elementtekeningen…", "Element drawings…")).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ElementDrawings(l)), a11y::Role::Button, l.text("Elementtekeningen…", "Element drawings…"));
                rows = rows.push(draw).push(sheets_button(p, l.text("Elementtekeningen op blad", "Element drawings on sheets"), l));
                // the frame is chosen first: what stands on a sheet is laid out round its title block
                rows = rows.push(text(l.text("Tekeningkader (alle bladen)", "Drawing frame (all sheets)")).size(12).color(p.text_secondary));
                let framed = &self.house.framed().key;
                let frames = self.offered_styles().into_iter().map(|style| {
                    let on = style.key == *framed;
                    let name = style.company.name.clone();
                    let choose = Message::House(crate::app::kinds::library::house::HouseMessage::Frame(style.key));
                    button(text(name).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(choose).into()
                });
                rows = rows.push(iced::widget::Row::with_children(frames).spacing(4).wrap());
                let set = l.text("Hele tekeningset op bladen", "Whole drawing set on sheets");
                rows = rows.push(a11y::named(button(text(set).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::FramedSet(l)), a11y::Role::Button, set));
            }
        }
        // a run, a fitting or an appliance of the building services: its connectors and its network
        rows = self.service_rows(e, rows, p, l);
        let base = match e.base() {
            bim_core::BaseKind::Point => l.text("Puntvormig", "Point"),
            bim_core::BaseKind::Linear => l.text("Lijnvormig", "Linear"),
            bim_core::BaseKind::Planar => l.text("Vlak", "Planar"),
            bim_core::BaseKind::System => l.text("Systeem", "System"),
            bim_core::BaseKind::Connection => l.text("Verbinding", "Connection"),
        };
        rows = rows.push(prop_row(p, l.text("Basiselement", "Base element").to_string(), base.to_string()));
        Some(rows.into())
    }
}
