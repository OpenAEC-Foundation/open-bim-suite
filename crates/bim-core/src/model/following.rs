//! What goes along when elements are copied or get another profile: the connections between
//! members that are copied together, the piles of a copied driving zone, and the sizes of a
//! connection that no longer fits its members.
use super::*;
use crate::frame_joints::{self, Section};

impl Element {
    /// Whether a mirror turns it end for end, to keep what stands out at its left at its left: a
    /// member that does not stand, with a left and a right side.
    pub fn ends_swap(&self) -> bool {
        matches!(&self.shape, Shape::Linear(l) if (l.end - l.start).truncate().length() >= 1e-9 && l.profile.sided())
    }
}

impl Model {
    /// Copies the connections whose members were all copied: `copies` are pairs of an element and
    /// its copy, already in the model. A connection keeps its kind, its sizes, its order and its
    /// stiffness, so a frame copied with its plates and bolts has them again and not the plain
    /// joins of members that meet, and a run that was capped is not open. Of a `mirrored` copy a
    /// run may be turned end for end: it is closed at its other end, and a branch leans the other
    /// way along it. One that cannot be made between the copies is left out. Pairs of each
    /// connection and its copy.
    pub fn connections_copied(&mut self, copies: &[(ElementId, ElementId)], mirrored: bool) -> Vec<(ElementId, ElementId)> {
        let of: std::collections::HashMap<ElementId, ElementId> = copies.iter().copied().collect();
        let copied: std::collections::HashSet<ElementId> = copies.iter().flat_map(|(from, _)| self.connections_of(*from)).map(|e| e.id).filter(|id| !of.contains_key(id)).collect();
        let mut copied: Vec<ElementId> = copied.into_iter().collect();
        copied.sort_unstable();
        let mut made = Vec::new();
        for id in copied {
            let Some(e) = self.get(id) else { continue };
            let Shape::Connection(c) = &e.shape else { continue };
            let Some(members) = c.members().map(|m| of.get(&m).copied()).collect::<Option<Vec<ElementId>>>() else { continue };
            let mut kind = c.kind.clone();
            if mirrored && self.get(c.primary).is_some_and(Element::ends_swap) {
                match &mut kind {
                    ConnectionKind::Cap(cap) => cap.at_end ^= true,
                    ConnectionKind::Tee(tee) => tee.turned ^= true,
                    _ => {}
                }
            }
            let mut twin = e.clone();
            twin.shape = Shape::Connection(ConnectionDef { kind, primary: members[0], secondary: members[1], others: members[2..].to_vec(), ..c.clone() });
            twin.source = None;
            // on the level of its members where it was on that
            let level = |id: ElementId| self.get(id).and_then(|m| m.level.clone());
            if e.level == level(c.secondary) {
                twin.level = level(members[1]);
            }
            let base = e.name.rsplit_once(' ').filter(|(_, n)| n.parse::<u32>().is_ok()).map_or(e.name.as_str(), |(base, _)| base).to_string();
            let number = self.iter().filter(|o| o.base() == crate::element::BaseKind::Connection).count() + 1;
            twin.name = self.free_name(&base, number);
            if let Ok(new) = self.add(twin) {
                made.push((id, new));
            }
        }
        made
    }

    /// Members `turned` were just turned end for end where they lie, as a mirror does with a
    /// channel to keep its sides: a connector on one end of one (stiffeners, a cap, an eye) stays
    /// at the end it was on.
    pub fn connectors_turned(&mut self, turned: &[ElementId]) {
        use bim_library::joint::{Form, Param};
        for id in turned {
            let Some(Shape::Linear(l)) = self.get(*id).map(|e| &e.shape) else { continue };
            let steep = (l.end - l.start).normalize_or_zero().z.abs() > 0.5;
            let on_it: Vec<Element> = self.connections_of(*id).cloned().collect();
            for mut e in on_it {
                let Shape::Connection(ConnectionDef { kind: ConnectionKind::Joint(j), .. }) = &mut e.shape else { continue };
                // (the foot of a standing member is its lower end, whichever way it runs)
                if j.members != 1 || !j.params().contains(&Param::AtStart) || (steep && j.form == Form::Foot) {
                    continue;
                }
                *j = j.with(Param::AtStart, f64::from(u8::from(!j.on(Param::AtStart))));
                let _ = self.replace(e);
            }
        }
    }

    /// The copies of piles whose driving zone was copied with them belong to the copy of the
    /// zone, locked to it or not as they were (`copies`: see [`Model::connections_copied`]).
    pub fn zones_copied(&mut self, copies: &[(ElementId, ElementId)]) {
        for (_, copy) in copies {
            let Some(link) = self.get(*copy).and_then(|e| e.pile_data()?.zone) else { continue };
            let Some((_, zone)) = copies.iter().find(|(from, _)| *from == link.zone) else { continue };
            let Some(mut pile) = self.get(*copy).cloned() else { continue };
            if let Some(link) = pile.kind_data.existing_pile_data_mut().and_then(|d| d.zone.as_mut()) {
                link.zone = *zone;
            }
            let _ = self.replace(pile);
        }
    }

    /// Gives the connections of `changed` members whose bolts or sizes fit no longer (a beam that
    /// got a smaller profile) sizes that do: one of the catalogue the nearest that fit, a plate
    /// drawn by its own sizes those its member asks for (see [`crate::frame_joints`]). Without them
    /// the connection would have no plates and no bolts, and its members would run into each other.
    /// One that nothing fits stays as it is. The connections that changed.
    pub fn refit_connections(&mut self, changed: &[ElementId]) -> Vec<ElementId> {
        let mut near: Vec<ElementId> = changed.iter().flat_map(|id| self.connections_of(*id)).map(|e| e.id).collect();
        near.sort_unstable();
        near.dedup();
        near.retain(|id| {
            let Some(e) = self.get(*id) else { return false };
            let Shape::Connection(c) = &e.shape else { return false };
            if self.join_of(e).as_ref().as_ref().err() != Some(&Refusal::BoltsDoNotFit) {
                return false;
            }
            let Some(kind) = self.sizes_that_fit(c) else { return false };
            let mut fitted = e.clone();
            fitted.shape = Shape::Connection(ConnectionDef { kind, ..c.clone() });
            self.replace(fitted).is_ok()
        });
        near
    }

    /// The kind of `c` with sizes its members ask for.
    fn sizes_that_fit(&self, c: &ConnectionDef) -> Option<ConnectionKind> {
        if let ConnectionKind::Joint(j) = &c.kind {
            return self.fitted_connector(c, j).map(ConnectionKind::Joint);
        }
        let section = Section::of(&self.member(c.secondary).ok()?.profile)?;
        Some(match &c.kind {
            ConnectionKind::EndPlate(p) => ConnectionKind::EndPlate(crate::join::EndPlate { follows_profile: p.follows_profile, ..frame_joints::end_plate(section) }),
            ConnectionKind::Splice(_) => ConnectionKind::Splice(frame_joints::end_plate(section)),
            ConnectionKind::FinPlate(_) => ConnectionKind::FinPlate(frame_joints::fin_plate(section)?),
            ConnectionKind::BasePlate(_) => ConnectionKind::BasePlate(frame_joints::base_plate(section)),
            ConnectionKind::Gusset(_) => ConnectionKind::Gusset(frame_joints::gusset(section)),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::LinearDef;
    use crate::pile::{DrivingZone, PileData, ZoneLink};
    use crate::ProfileDef;
    use glam::DVec3;

    fn steel(m: &mut Model, a: [f64; 3], b: [f64; 3], profile: &str, roll: f64) -> ElementId {
        let grid = m.grid;
        m.add(Element::in_project(&grid, "Member 1", None, Shape::Linear(LinearDef { start: a.into(), end: b.into(), profile: ProfileDef::steel(profile).unwrap(), roll, role: Default::default() }))).unwrap()
    }

    /// A column with a beam on its flange 2.5 m up.
    fn frame(m: &mut Model, x: f64) -> [ElementId; 2] {
        [steel(m, [x, 0.0, 0.0], [x, 0.0, 4.0], "HEA 240", std::f64::consts::FRAC_PI_2), steel(m, [x, 0.0, 2.5], [x + 4.0, 0.0, 2.5], "IPE 300", 0.0)]
    }

    fn with_profile(m: &mut Model, id: ElementId, profile: &str) {
        let e = m.get(id).unwrap().clone();
        let Shape::Linear(l) = e.shape_in_project(&m.grid) else { panic!() };
        let shape = Shape::Linear(LinearDef { profile: ProfileDef::steel(profile).unwrap(), ..l });
        m.replace(e.reshaped(&m.grid, shape)).unwrap();
    }

    #[test]
    fn the_connections_between_copied_members_are_copied_with_their_sizes() {
        let mut m = Model::default();
        let was = frame(&mut m, 0.0);
        let entry = bim_library::joint::catalogue().iter().find(|e| e.joint.form == bim_library::joint::Form::EndPlate && e.joint.place == bim_library::joint::Place::ColumnFlange && e.joint.members == 2).unwrap();
        let (joint, _) = m.connect_with(&was, &entry.joint, "End plate").unwrap();
        let mut stiff = m.get(joint).unwrap().clone();
        let Shape::Connection(c) = &mut stiff.shape else { panic!() };
        c.stiffness = Some(30_000.0);
        m.replace(stiff).unwrap();
        let now = frame(&mut m, 10.0);
        let copies: Vec<_> = was.into_iter().zip(now).collect();
        // one member copied alone takes no connection along
        assert!(m.clone().connections_copied(&copies[..1], false).is_empty());
        let made = m.connections_copied(&copies, false);
        assert_eq!(made.len(), 1);
        let (Shape::Connection(a), Shape::Connection(b)) = (&m.get(joint).unwrap().shape, &m.get(made[0].1).unwrap().shape) else { panic!() };
        assert_eq!((&a.kind, a.stiffness), (&b.kind, b.stiffness));
        assert_eq!(b.members().collect::<std::collections::BTreeSet<_>>(), now.into_iter().collect());
        assert_ne!(m.get(joint).unwrap().name, m.get(made[0].1).unwrap().name);
        // the copy has the same plates and bolts, ten metres on
        let (first, second) = (m.evaluate(joint).unwrap(), m.evaluate(made[0].1).unwrap());
        assert_eq!(first.len(), second.len());
        assert!((first[0].solid.volume() - second[0].solid.volume()).abs() < 1e-12);
        // and no plain join comes on top of it
        assert!(m.update_joins("Connection", Some(&now)).0.is_empty());
    }

    #[test]
    fn a_connection_takes_sizes_that_fit_when_its_beam_gets_another_profile() {
        let bolts = |m: &Model, id: ElementId| m.evaluate(id).map(|parts| parts.iter().filter(|p| p.class == crate::bolt::CLASS).count());
        let plates = [
            ConnectionKind::EndPlate(frame_joints::end_plate(Section::of(&ProfileDef::steel("IPE 300").unwrap()).unwrap())),
            ConnectionKind::FinPlate(frame_joints::fin_plate(Section::of(&ProfileDef::steel("IPE 300").unwrap()).unwrap()).unwrap()),
        ];
        let of_catalogue = bim_library::joint::catalogue().iter().filter(|e| e.joint.of == bim_library::joint::Material::Steel && e.joint.place == bim_library::joint::Place::ColumnFlange && e.joint.members == 2);
        let mut kinds: Vec<ConnectionKind> = plates.to_vec();
        kinds.extend(of_catalogue.map(|e| ConnectionKind::Joint(e.joint)));
        let mut refitted = 0;
        for kind in kinds {
            let mut m = Model::default();
            let [column, beam] = frame(&mut m, 0.0);
            let grid = m.grid;
            let Ok(joint) = m.add(Element::in_project(&grid, "Joint", None, Shape::Connection(ConnectionDef::new(kind, column, beam)))) else { continue };
            assert!(bolts(&m, joint).is_ok());
            // nothing changes while it fits
            assert!(m.refit_connections(&[beam]).is_empty());
            with_profile(&mut m, beam, "IPE 160");
            if bolts(&m, joint).is_err() {
                assert_eq!(m.refit_connections(&[beam]), [joint], "{kind:?}");
                refitted += 1;
            }
            assert!(bolts(&m, joint).is_ok(), "{kind:?}");
            // the beam stops before the column's axis: it is cut by its connection again
            assert!(m.evaluate(beam).unwrap()[0].solid.bounds().0.x > 0.05, "{kind:?}");
        }
        assert!(refitted >= 2, "{refitted}");
    }

    #[test]
    fn piles_copied_with_their_zone_belong_to_the_copy_of_the_zone() {
        let mut m = Model::default();
        let grid = m.grid;
        let mut zone = |x: f64| {
            let outline = [(x, 0.0), (x + 5.0, 0.0), (x + 5.0, 5.0), (x, 5.0)].map(|(x, y)| DVec2::new(x, y)).to_vec();
            m.add(DrivingZone { tip_level: Some(-12.0), ..Default::default() }.element(&grid, "Zone A", None, outline, 0.1)).unwrap()
        };
        let (zone, copy) = (zone(0.0), zone(10.0));
        let mut pile = |x: f64| {
            let mut e = Element::in_project(&grid, "Pile", None, Shape::Linear(LinearDef { start: DVec3::new(x, 1.0, 0.0), end: DVec3::new(x, 1.0, -12.0), profile: ProfileDef::Circle { diameter: 0.3 }, roll: 0.0, role: Default::default() }));
            *e.kind_data.pile_data_mut() = PileData { zone: Some(ZoneLink { zone, locked: true }), ..Default::default() };
            m.add(e).unwrap()
        };
        let (a, b) = (pile(1.0), pile(11.0));
        // copied alone it stays with the zone it was in
        m.zones_copied(&[(a, b)]);
        assert_eq!(m.piles_of_zone(zone), [(a, true), (b, true)]);
        m.zones_copied(&[(a, b), (zone, copy)]);
        assert_eq!((m.piles_of_zone(zone), m.piles_of_zone(copy)), (vec![(a, true)], vec![(b, true)]));
        // which then follows its own zone
        assert_eq!(m.set_zone_values(copy, DrivingZone { tip_level: Some(-15.0), ..Default::default() }).unwrap(), [b]);
    }
}
