//! What is wrong with the connectors of an object type: a service there is not or that another
//! kind of run carries, a stub over the edge of its side, and two in each other's place. A type
//! with such a connector is kept as it is (it may come from a file); the library says what is
//! wrong with it.

use crate::element::{LinearRole, Service};
use bim_library::object::{Side, TypeConnector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// It is of a service that is none of ours.
    NoService,
    /// What it is of does not run in what it takes: cold water in a duct.
    OtherRun,
    /// Its stub stands over the edge of its side.
    OverEdge,
    /// It stands in the place of another, by its place in the list.
    InAnother(usize),
}

/// The width of a side of a box of `size` and its height, and where a place on it is from its
/// middle.
fn on_side(c: &TypeConnector, [width, depth, height]: [f64; 3]) -> ([f64; 2], [f64; 2]) {
    let (face, up) = match c.side {
        Side::Left | Side::Right => ([depth, height], height / 2.0),
        Side::Front | Side::Back => ([width, height], height / 2.0),
        Side::Top | Side::Bottom => ([width, depth], 0.0),
    };
    (face, [c.at[0], c.at[1] - up])
}

/// What is wrong with the `connectors` of an object of `size`, each by its place in the list.
pub fn faults(size: [f64; 3], connectors: &[TypeConnector]) -> Vec<(usize, Fault)> {
    let mut found = Vec::new();
    for (k, c) in connectors.iter().enumerate() {
        match c.service.as_deref().map(Service::of_key) {
            Some(None) => found.push((k, Fault::NoService)),
            Some(Some(service)) if service.role() != LinearRole::of_library(c.role) => found.push((k, Fault::OtherRun)),
            _ => {}
        }
        let (face, at) = on_side(c, size);
        if (0..2).any(|i| at[i].abs() + c.size / 2.0 > face[i] / 2.0 + 1e-6) {
            found.push((k, Fault::OverEdge));
        }
        let another = connectors[..k].iter().position(|o| o.side == c.side && (o.at[0] - c.at[0]).hypot(o.at[1] - c.at[1]) + 1e-6 < (o.size + c.size) / 2.0);
        found.extend(another.map(|other| (k, Fault::InAnother(other))));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use bim_library::LinearRole as Run;

    #[test]
    fn the_connectors_of_every_object_in_the_library_are_right() {
        use crate::element::PointRole;
        let objects = bim_library::object::starter();
        for object in &objects {
            assert_eq!(faults(object.size, &object.connectors), Vec::new(), "{}", object.id);
        }
        // every kind of appliance is there, by its class, with the runs that go to it
        for role in PointRole::APPLIANCES.into_iter().filter(|role| !matches!(role, PointRole::Boiler | PointRole::HeatPump)) {
            let fits = |o: &&bim_library::object::ObjectType| o.ifc().0 == role.class() && role.predefined().is_none_or(|p| o.ifc().2 == p);
            let object = objects.iter().find(fits).unwrap_or_else(|| panic!("{role:?}"));
            assert!(!object.connectors.is_empty(), "{}", object.id);
        }
    }

    #[test]
    fn a_connector_says_what_is_wrong_with_it() {
        let good = TypeConnector { side: Side::Back, at: [0.0, 0.3], role: Run::Pipe, service: Some("cold_water".into()), size: 0.02 };
        let size = [0.6, 0.4, 0.6];
        assert_eq!(faults(size, &[good.clone(), TypeConnector { side: Side::Left, ..good.clone() }]), Vec::new());
        let wrong = [
            good.clone(),
            TypeConnector { side: Side::Front, service: Some("steam".into()), ..good.clone() },
            TypeConnector { side: Side::Left, role: Run::Duct, ..good.clone() },
            TypeConnector { at: [0.295, 0.3], ..good.clone() },
            TypeConnector { at: [0.01, 0.3], ..good.clone() },
            // on the top it is counted from the middle both ways
            TypeConnector { side: Side::Top, at: [0.0, 0.195], ..good.clone() },
            TypeConnector { at: [0.0, 0.005], ..good },
        ];
        let expected = [(1, Fault::NoService), (2, Fault::OtherRun), (3, Fault::OverEdge), (4, Fault::InAnother(0)), (5, Fault::OverEdge), (6, Fault::OverEdge)];
        assert_eq!(faults(size, &wrong), expected);
    }
}
