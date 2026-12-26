//! The reinforcement of an element in its properties: baskets, cages and nets, cover per side,
//! extra bars and their sorts, and the rows that set them.

use super::*;
use iced::widget::column;

#[easy_ext::ext(ElementRebarExt)]
pub impl App {
    /// Gives the selected member the usual reinforcement (a beam or a column its bars and
    /// stirrups, a slab or a wall its nets), or takes its reinforcement away. Refused when a
    /// member's section is no rectangle or the bars do not fit.
    fn reinforce(&mut self, on: bool) {
        let Some(e) = self.defined().cloned() else { return };
        self.modeller.refusal = None;
        let mut changed = e.clone();
        match &e.shape {
            // only a kind that may carry reinforcement is given it (it can always be taken away)
            Shape::Linear(_) if on && !e.linear_kind().is_some_and(bim_core::LinearKind::may_carry_reinforcement) => return,
            Shape::Linear(member) => {
                changed.reinforcement = on.then(Default::default);
                // a round one: its bars all round it
                let round = member.profile.profile().is_ok_and(|p| bim_core::reinforcement::round_section(&p).is_some());
                if let (true, Some(r)) = (round, &mut changed.reinforcement) {
                    r.bottom.count = 6;
                }
                // a block standing up, less high than it is long: a pile cap
                if on && !round {
                    changed.reinforcement = basket_of(member).or(changed.reinforcement);
                }
            }
            Shape::Planar(_) => changed.nets = on.then(Default::default),
            _ => return,
        }
        // what was drawn besides it goes with it
        if !on {
            changed.extras.clear();
        }
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// Lays the reinforcement of the selected member as the basket of a pile cap, or as a cage
    /// again. Refused when it does not fit.
    fn set_basket(&mut self, on: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let (Shape::Linear(member), Some(now)) = (&e.shape, e.reinforcement) else { return };
        self.modeller.refusal = None;
        let bare = bim_core::reinforcement::Reinforcement { basket: on, ..Default::default() };
        let laid = if on { basket_of(member).unwrap_or(bim_core::reinforcement::Reinforcement { side: now.bottom, ..bare }) } else { bare };
        let changed = Element { reinforcement: Some(laid), ..e.clone() };
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// Gives the selected wall, reinforced or not yet, cages round its openings instead of nets,
    /// or its nets again. Refused when they do not fit in its thickness.
    fn set_cages(&mut self, on: bool) {
        let Some(e) = self.defined().filter(|e| wall_of(e).is_some()).cloned() else { return };
        self.modeller.refusal = None;
        let mut changed = e.clone();
        let mut nets = e.nets.unwrap_or_default();
        nets.cages = on.then(|| nets.cages.unwrap_or_default());
        changed.nets = Some(nets);
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// The walls equal to `e`: as long, high and thick, with the same openings in the same places
    /// (within 5 mm), but reinforced otherwise.
    fn equal_walls(&self, e: &Element) -> Vec<bim_core::ElementId> {
        let Some(own) = wall_of(e) else { return Vec::new() };
        let near = |a: f64, b: f64| (a - b).abs() < 0.005;
        let openings = |id| {
            let mut all: Vec<[f64; 4]> = self.modeller.model.openings_of(id).iter().map(|o| [o.along, o.sill, o.width, o.height]).collect();
            all.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
            all
        };
        let mine = openings(e.id);
        self.modeller
            .model
            .iter()
            .filter(|o| o.id != e.id && (o.nets != e.nets || o.covers() != e.covers()) && wall_of(o).is_some_and(|w| (0..3).all(|k| near(w[k], own[k]))))
            .filter(|o| {
                let theirs = openings(o.id);
                theirs.len() == mine.len() && theirs.iter().flatten().zip(mine.iter().flatten()).all(|(a, b)| near(*a, *b))
            })
            .map(|o| o.id)
            .collect()
    }

    /// The elements of the type of `e`, which is reinforced, that have no reinforcement yet:
    /// members of its profile, walls or slabs of its build-up and thickness.
    fn bare_alike<'a>(&'a self, e: &'a Element) -> impl Iterator<Item = &'a Element> {
        self.modeller.model.iter().filter(move |o| {
            o.id != e.id && o.reinforcement.is_none() && o.nets.is_none()
                && match (&e.shape, &o.shape) {
                    (Shape::Linear(l), Shape::Linear(m)) => e.reinforcement.is_some() && e.linear_kind() == o.linear_kind() && l.profile == m.profile,
                    (Shape::Planar(p), Shape::Planar(q)) => {
                        let of = |d: &PlanarDef| (std::mem::discriminant(&d.form), d.build_up.as_ref().map(|b| b.id.clone()));
                        e.nets.is_some() && (p.total_thickness() - q.total_thickness()).abs() < 1e-6 && of(p) == of(q)
                    }
                    _ => false,
                }
        })
    }

    /// Gives every element of the type of the selected one that has no reinforcement the one it
    /// has; one step. A member need not be as long: what is closer or more near an end of the
    /// selected one is so near that end of the others. An element it does not fit is left out.
    fn reinforce_type(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let length = |e: &Element| if let Shape::Linear(l) = &e.shape { l.start.distance(l.end) } else { 0.0 };
        let with = |o: &Element| {
            let extras = if e.nets.is_some() { Vec::new() } else { e.extras.iter().filter_map(|x| x.along_another(length(&e), length(o))).collect() };
            Element { reinforcement: e.reinforcement, nets: e.nets, cover: if e.nets.is_some() { e.cover.clone() } else { o.cover.clone() }, extras, ..o.clone() }
        };
        let mut alike: Vec<Element> = self.bare_alike(&e).map(with).collect();
        alike.retain(|o| !matches!(bars_of(&self.modeller.model, o), Some(Err(_))));
        self.reinforced_as(&e, alike);
    }

    /// The button that does so; none where no other is without.
    fn reinforce_type_row<'a>(&self, e: &Element, p: Palette, l: Language) -> Option<Widget<'a, Message>> {
        let bare = self.bare_alike(e).count();
        if bare == 0 { return None }
        let word = format!("{} {bare} {}", l.text("Zelfde wapening op", "Same reinforcement on"), l.text("van dit type zonder wapening", "of this type without any"));
        Some(a11y::named(button(text(word.clone()).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::ReinforceType), a11y::Role::Button, word))
    }

    /// Gives every wall equal to the selected one its reinforcement and its cover; one step.
    fn reinforce_equal(&mut self) {
        let Some(e) = self.defined().cloned() else { return };
        let walls: Vec<Element> = self.equal_walls(&e).into_iter().filter_map(|id| self.modeller.model.get(id)).map(|o| Element { nets: e.nets, cover: e.cover.clone(), ..o.clone() }).collect();
        self.reinforced_as(&e, walls);
    }

    /// Puts `changed`, the elements that got the reinforcement of `e`, in the model.
    fn reinforced_as(&mut self, e: &Element, changed: Vec<Element>) {
        if changed.is_empty() {
            return;
        }
        self.modeller.refusal = None;
        match self.modeller.model.edit_connected(changed, &[]) {
            Ok(ids) => {
                self.joins_follow(&ids);
                self.show_modelled();
                self.select_modelled(e.id);
            }
            Err(refusal) => self.modeller.refusal = Some(refusal),
        }
    }

    /// Gives `e` the extras `extras`, when its reinforcement can be made with them; else the
    /// refusal is told and it stays as it was.
    fn change_extras(&mut self, e: &Element, extras: Vec<bim_core::reinforcement::Extra>) {
        let mut changed = e.clone();
        changed.extras = extras;
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ => {
                self.modeller.refusal = None;
                self.change_element(changed);
            }
        }
    }

    /// Changes the covers of slab or wall `e`, when its reinforcement still fits inside them;
    /// else the refusal is told and it stays as it was. The nets of an earlier file have a cover
    /// of their own where their element has none: that becomes the element's.
    fn change_cover(&mut self, e: &Element, change: impl FnOnce(&mut bim_core::reinforcement::Cover)) {
        let mut cover = shown_cover(e);
        change(&mut cover);
        let mut changed = e.clone();
        if e.cover.is_none() {
            if let Some(nets) = &mut changed.nets {
                nets.cover = None;
            }
        }
        changed.cover = Some(cover);
        self.modeller.refusal = None;
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != *e => self.change_element(changed),
            _ => {}
        }
    }

    /// Side `k` of the selected slab or wall has the cover of its sides again.
    fn clear_cover_side(&mut self, k: usize) {
        let Some(e) = self.defined().cloned() else { return };
        self.modeller.typing = None;
        self.change_cover(&e, |c| c.clear(k));
    }

    /// The nets of the selected slab or wall get a cover of their own (to start with that of
    /// its top), or lie inside the covers of their element again.
    fn set_own_cover(&mut self, own: bool) {
        let Some(e) = self.defined().cloned() else { return };
        let mut changed = e.clone();
        let cover = shown_cover(&e);
        let Some(nets) = &mut changed.nets else { return };
        nets.cover = own.then_some(cover.top);
        changed.cover = Some(cover);
        self.modeller.typing = None;
        self.modeller.refusal = None;
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ if changed != e => self.change_element(changed),
            _ => {}
        }
    }

    /// The covers of slab or wall `e`: of its faces, of each side with one of its own, and
    /// whether its nets have a cover of their own instead.
    fn cover_rows(&self, e: &Element, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'static, Message> {
        use ElementField as F;
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
        let wall = matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. }));
        let (top, bottom) = if wall { (l.text("Dekking rechts (m)", "Cover right (m)"), l.text("Dekking links (m)", "Cover left (m)")) } else { (l.text("Dekking boven (m)", "Cover top (m)"), l.text("Dekking onder (m)", "Cover bottom (m)")) };
        let mut rows = column![field(top, F::CoverTop), field(bottom, F::CoverBottom), field(l.text("Dekking zijkant (m)", "Cover sides (m)"), F::CoverSides)].spacing(5);
        for (k, _) in &shown_cover(e).sides {
            rows = rows.push(field(&format!("{} {} (m)", l.text("Dekking zijde", "Cover side"), k + 1), F::CoverSide(*k))).push(press(l.text("Als de andere zijden", "As the other sides"), Message::CoverSideClear(*k)));
        }
        // (of an earlier file the nets' cover is shown as the element's)
        match e.nets.as_ref().filter(|_| e.cover.is_some()).map(|n| n.cover.is_some()) {
            Some(true) => rows.push(field(l.text("Dekking wapening (m)", "Reinforcement cover (m)"), F::Cover)).push(press(l.text("Dekking van het element", "Cover of the element"), Message::CoverOwn(false))),
            _ if e.nets.is_some() => rows.push(press(l.text("Eigen dekking wapening", "Own reinforcement cover"), Message::CoverOwn(true))),
            _ => rows,
        }
    }

    /// Gives the selected member closer stirrups over a metre at both its ends (half their usual
    /// spacing), more bars above its bottom bars over its whole length, or more bars below its
    /// top bars at both its ends; one step.
    fn add_member_extra(&mut self, what: crate::app::kinds::modeller::rebar::MemberExtra) {
        use bim_core::reinforcement::Extra;
        use crate::app::kinds::modeller::rebar::MemberExtra;
        let Some(e) = self.defined().cloned() else { return };
        let (Shape::Linear(l), Some(r)) = (&e.shape, e.reinforcement) else { return };
        let (first, last) = (r.cover, l.start.distance(l.end) - r.cover);
        let over = 1.0_f64.min((last - first) / 3.0);
        let mut extras = e.extras.clone();
        let ends = [(first, first + over), (last - over, last)];
        match what {
            MemberExtra::EndStirrups => extras.extend(ends.map(|(from, to)| Extra::Stirrups { from, to, diameter: r.stirrup, spacing: r.spacing / 2.0, sort: None })),
            MemberExtra::Below => extras.push(Extra::Bars { from: first, to: last, count: 2, diameter: r.bottom.diameter, top: false, sort: None }),
            MemberExtra::EndTops => extras.extend(ends.map(|(from, to)| Extra::Bars { from, to, count: 2, diameter: r.top.diameter, top: true, sort: None })),
        }
        self.change_extras(&e, extras);
    }

    /// Takes extra `k` of the selected element away.
    fn remove_extra(&mut self, k: usize) {
        let Some(e) = self.defined().cloned() else { return };
        if k < e.extras.len() {
            let mut extras = e.extras.clone();
            extras.remove(k);
            self.modeller.typing = None;
            self.change_extras(&e, extras);
        }
    }

    /// Says what extra `k` of the selected element is for.
    fn set_extra_sort(&mut self, k: usize, sort: bim_core::reinforcement::BarSort) {
        let Some(e) = self.defined().cloned() else { return };
        let mut extras = e.extras.clone();
        let Some(extra) = extras.get_mut(k) else { return };
        extra.set_sort(sort);
        self.change_extras(&e, extras);
    }

    /// The loose reinforcing bars selected.
    fn selected_bars(&self) -> Vec<bim_core::ElementId> {
        self.selected_modelled().into_iter().filter(|id| self.modeller.model.get(*id).is_some_and(|e| e.kind_data.bar().is_some())).collect()
    }

    /// Says what the selected loose bars are for, all of them in one step.
    fn set_bar_sort(&mut self, sort: bim_core::reinforcement::BarSort) {
        let changed: Vec<Element> = self.selected_bars().into_iter().filter_map(|id| {
            let mut e = self.modeller.model.get(id)?.clone();
            e.kind_data.bar_mut()?.sort = Some(sort);
            Some(e)
        }).collect();
        if !changed.is_empty() && self.modeller.model.edit_connected(changed, &[]).is_ok() {
            self.show_modelled();
        }
    }

    /// The buttons that register the columns among `ids` as piles and that make those columns
    /// again; each only where there is something for it to do.
    fn pile_switches(&self, ids: &[bim_core::ElementId], l: Language) -> Vec<Widget<'static, Message>> {
        let any = |of: &dyn Fn(&bim_core::Element) -> bool| ids.iter().filter_map(|id| self.modeller.model.get(*id)).any(of);
        let register = any(&|e| e.linear_kind().is_some_and(bim_core::LinearKind::may_register_as_pile));
        let release = any(&|e| self.may_release_pile(e));
        [(register, l.text("Opnemen in paalstaat", "Register as pile"), Message::DesignatePiles), (release, l.text("Uit paalstaat halen", "Take out of pile schedule"), Message::ReleasePiles)]
            .into_iter()
            .filter(|(shown, ..)| *shown)
            .map(|(_, label, message)| a11y::named(button(text(label).size(12)).on_press(message), a11y::Role::Button, label))
            .collect()
    }

    /// The button that flips the selected members about their own axis; none when their left and
    /// right sides are the same.
    fn flip_row<'a>(&self, p: crate::theme::Palette, l: Language) -> Option<Widget<'a, Message>> {
        if self.members_to_flip().is_empty() { return None }
        let word = l.text("Links en rechts wisselen", "Swap left and right");
        Some(a11y::named(button(text(word).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(Message::FlipMembers), a11y::Role::Button, word))
    }

    /// The row that says what the selected loose bars are for, to pick; none without such bars.
    fn bar_sort_row<'a>(&self, p: crate::theme::Palette, l: Language) -> Option<Widget<'a, Message>> {
        let bars = self.selected_bars();
        let sorts: Vec<_> = bars.iter().filter_map(|id| Some(self.modeller.model.get(*id)?.kind_data.bar()?.sort)).collect();
        let first = *sorts.first()?;
        let now = first.filter(|_| sorts.iter().all(|s| *s == first));
        Some(sort_row(p, l, l.text("Soort wapening", "Sort of reinforcement"), now, Message::BarSort))
    }

    /// Makes extra `k` of the selected element the next of its forms: a member's bars below or
    /// on top; a line's bars hairpins, straight on top or straight below.
    fn next_extra_form(&mut self, k: usize) {
        use bim_core::reinforcement::{Extra, LineForm};
        let Some(e) = self.defined().cloned() else { return };
        let mut extras = e.extras.clone();
        match extras.get_mut(k) {
            Some(Extra::Bars { top, .. }) => *top = !*top,
            Some(Extra::Starters { left, floor, .. }) => {
                // the other side of the floor; once both had their turn, the next floor the wall meets, if any
                let floors = self.modeller.model.footings_of(&e);
                let either = bim_core::reinforcement::footing_at(&floors, *floor).is_none_or(|f| f.inward_left.is_none());
                if floors.len() < 2 || either && *left {
                    *left = !*left;
                } else {
                    *left = true;
                    *floor = if usize::from(*floor) + 1 < floors.len() { *floor + 1 } else { 0 };
                }
            }
            Some(Extra::Line { form, .. }) => {
                *form = match form {
                    LineForm::Hairpin => LineForm::Top,
                    LineForm::Top => LineForm::Bottom,
                    LineForm::Bottom => LineForm::Hairpin,
                }
            }
            _ => return,
        }
        self.change_extras(&e, extras);
    }

    /// Gives the selected wall starter bars along its foot (`head` false) or hairpins over its head,
    /// with the usual sizes (a wall with no nets gets its usual ones first): the starter's slab leg
    /// points to the side the slab it stands on lies on. Refused when they do not fit; one step.
    fn add_wall_bars(&mut self, head: bool) {
        use bim_core::reinforcement::Extra;
        let Some(e) = self.defined().cloned() else { return };
        if !matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            return;
        }
        self.modeller.refusal = None;
        let mut changed = e.clone();
        changed.nets.get_or_insert_with(Default::default);
        // into the first floor the wall meets that has no starters yet
        let floors = self.modeller.model.footings_of(&e);
        let taken = |k: u8| e.extras.iter().any(|x| matches!(x, Extra::Starters { floor, .. } if *floor == k));
        let floor = (0..floors.len() as u8).find(|k| !taken(*k)).unwrap_or(0);
        let left = floors.get(usize::from(floor)).and_then(|f| f.inward_left).unwrap_or(true);
        changed.extras.push(if head { Extra::HeadHairpins { diameter: 0.008, spacing: 0.1, leg: 0.3, sort: None } } else { Extra::Starters { diameter: 0.008, spacing: 0.1, up: 0.9, into: 0.8, left, floor, sort: None } });
        match bars_of(&self.modeller.model, &changed) {
            Some(Err(refusal)) => self.modeller.refusal = Some(refusal),
            _ => self.change_element(changed),
        }
    }

    /// The buttons that give a wall starter bars and hairpins over its head; none for another element.
    fn wall_bar_buttons<'a>(&self, e: & Element, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'a, Message> {
        let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
        let mut rows = column![].spacing(5);
        if matches!(&e.shape, Shape::Planar(PlanarDef { form: PlanarForm::Wall { .. }, .. })) {
            rows = rows.push(press(l.text("Stekken toevoegen", "Add starter bars"), Message::AddStarters)).push(press(l.text("Haarspelden over de kop", "Add hairpins over the head"), Message::AddHeadHairpins));
        }
        rows
    }

    /// The rows of the extras of `e` in the properties: of each its sizes to type, its form to
    /// change and a button that takes it away.
    fn extra_rows<'a>(&self, e: & Element, p: crate::theme::Palette, l: Language) -> iced::widget::Column<'a, Message> {
        use bim_core::reinforcement::{Extra, LineForm};
        use ElementField as F;
        let field = |label: &str, f: ElementField| field_row(p, label, self.element_field_text(e, f), f);
        let press = |label: &'static str, message: Message| a11y::named(button(text(label).size(12)).padding([3, 10]).style(move |_, s| p.row_button(s)).on_press(message), a11y::Role::Button, label);
        let mut rows = column![].spacing(5);
        for (k, extra) in e.extras.iter().enumerate() {
            let n = k + 1;
            match extra {
                Extra::Stirrups { .. } => {
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Traject", "Stretch")), l.text("beugels", "stirrups").to_string()))
                        .push(field(l.text("Van (m)", "From (m)"), F::ExtraFrom(k)))
                        .push(field(l.text("Tot (m)", "To (m)"), F::ExtraTo(k)))
                        .push(field(l.text("Beugel (m)", "Stirrup (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("Beugelafstand (m)", "Stirrup spacing (m)"), F::ExtraAmount(k)));
                }
                Extra::Bars { top, .. } => {
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Traject", "Stretch")), if *top { l.text("bijleg boven", "extra bars on top") } else { l.text("bijleg onder", "extra bars below") }.to_string()))
                        .push(field(l.text("Van (m)", "From (m)"), F::ExtraFrom(k)))
                        .push(field(l.text("Tot (m)", "To (m)"), F::ExtraTo(k)))
                        .push(field(l.text("Aantal staven", "Number of bars"), F::ExtraAmount(k)))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(press(l.text("Onder / boven", "Below / on top"), Message::ExtraForm(k)));
                }
                Extra::Line { form, .. } => {
                    let what = match form {
                        LineForm::Hairpin => l.text("haarspelden", "hairpins"),
                        LineForm::Top => l.text("bijleg boven", "extra bars on top"),
                        LineForm::Bottom => l.text("bijleg onder", "extra bars below"),
                    };
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Lijn", "Line")), what.to_string()))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("H.o.h. (m)", "Spacing (m)"), F::ExtraAmount(k)))
                        .push(field(l.text("Lengte (m)", "Length (m)"), F::ExtraLength(k)))
                        .push(press(l.text("Haarspeld / boven / onder", "Hairpin / top / bottom"), Message::ExtraForm(k)));
                }
                Extra::Starters { left, floor, .. } => {
                    // at the edge of a slab there is one side the leg can lie: no choice
                    let floors = self.modeller.model.footings_of(e);
                    let footing = bim_core::reinforcement::footing_at(&floors, *floor);
                    let left = &bim_core::reinforcement::starter_side(*left, footing);
                    let either = footing.is_none_or(|f| f.inward_left.is_none());
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Stekken", "Starters")), if *left { l.text("naar links", "to the left") } else { l.text("naar rechts", "to the right") }.to_string()))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("H.o.h. (m)", "Spacing (m)"), F::ExtraAmount(k)))
                        .push(field(l.text("Been in wand (m)", "Leg in wall (m)"), F::ExtraLength(k)))
                        .push(field(l.text("Been in vloer (m)", "Leg in slab (m)"), F::ExtraInto(k)));
                    if let Some(f) = footing.filter(|_| floors.len() > 1) {
                        rows = rows.push(prop_row(p, l.text("In vloer op", "Into floor at").to_string(), format!("{:+.3} m", f.top)));
                    }
                    if floors.len() > 1 {
                        rows = rows.push(press(l.text("Andere kant of vloer", "Other side or floor"), Message::ExtraForm(k)));
                    } else if either {
                        rows = rows.push(press(l.text("Links / rechts", "Left / right"), Message::ExtraForm(k)));
                    }
                }
                Extra::HeadHairpins { .. } => {
                    rows = rows
                        .push(prop_row(p, format!("{} {n}", l.text("Haarspelden", "Hairpins")), l.text("over de kop van de wand", "over the head of the wall").to_string()))
                        .push(field(l.text("Diameter (m)", "Diameter (m)"), F::ExtraDiameter(k)))
                        .push(field(l.text("H.o.h. (m)", "Spacing (m)"), F::ExtraAmount(k)))
                        .push(field(l.text("Been (m)", "Leg (m)"), F::ExtraLength(k)));
                }
            }
            rows = rows.push(sort_row(p, l, l.text("Soort wapening", "Sort of reinforcement"), Some(extra.sort()), move |sort| Message::ExtraSort(k, sort)));
            rows = rows.push(press(l.text("Traject verwijderen", "Remove stretch"), Message::ExtraRemove(k)));
        }
        rows
    }

    /// A click of the Reinforcement tool selected an element: it gets the usual reinforcement,
    /// unless it has one already. The tool stays on.
    fn reinforce_clicked(&mut self) {
        if self.defined().is_some_and(|e| e.reinforcement.is_none() && e.nets.is_none()) {
            self.reinforce(true);
        } else {
            self.modeller.refusal = None;
        }
    }
}
