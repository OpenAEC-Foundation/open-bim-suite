//! Two-storey coordination example built exclusively from native definitions.
use crate::app::{ext::*, App};
use bim_core::{Element, ElementId, LinearDef, LinearKind, PointDef, PointRole, Service, Shape};
use glam::DVec3;
use Service::*;

struct Plant {
    app: App,
    level: String,
    floor: usize,
    z: f64,
    seq: usize,
}

impl Plant {
    fn insert(
        &mut self,
        shape: Shape,
        service: Service,
        label: &str,
        series: Option<&str>,
    ) -> ElementId {
        self.seq += 1;
        let model = &mut self.app.modeller.model;
        let mut e = Element::in_project(
            &model.grid,
            format!(
                "L{} · {} · {} {:03}",
                self.floor,
                service.name(),
                label,
                self.seq
            ),
            Some(self.level.clone()),
            shape,
        );
        e.service = Some(service);
        e.service_type = series.map(str::to_string);
        model.add(e).unwrap()
    }

    fn device(
        &mut self,
        role: PointRole,
        service: Service,
        label: &str,
        at: [f64; 3],
        size: [f64; 3],
    ) {
        let p = PointDef {
            at: DVec3::from_array(at) + DVec3::Z * self.z,
            rotation: 0.,
            size: size.into(),
            opening: None,
            mirrored: false,
            role,
        };
        self.insert(Shape::Point(p), service, label, None);
    }

    fn route(&mut self, service: Service, label: &str, width: f64, height: f64, path: &[[f64; 3]]) {
        let kind = LinearKind::of_service(service.role()).unwrap();
        let series = match service {
            SupplyAir | ReturnAir | ExhaustAir if height > 0. => "duct.rectangular-galvanised",
            SupplyAir | ReturnAir | ExhaustAir => "duct.spiral-galvanised",
            Waste | RainWater => "pipe.pvc-drain",
            Power | Data => "tray.cable-tray-60",
            _ => "pipe.copper",
        };
        let row = self
            .app
            .library
            .service_type(series)
            .unwrap()
            .sizes
            .iter()
            .find(|r| {
                (r.width * 1000. - width).abs() < 0.01
                    && (height == 0. || (r.height * 1000. - height).abs() < 0.01)
            })
            .expect("catalogue size");
        let profile = suite_modeller::service_profile(
            kind,
            height == 0.,
            row.width,
            row.height,
            Some(row.wall),
        );
        for pair in path.windows(2) {
            let at = |q: [f64; 3]| DVec3::from_array(q) + DVec3::Z * self.z;
            let l = LinearDef {
                start: at(pair[0]),
                end: at(pair[1]),
                profile: profile.clone(),
                role: service.role(),
                roll: 0.,
            };
            self.insert(Shape::Linear(l), service, label, Some(series));
        }
    }

    fn air(&mut self) {
        self.device(
            PointRole::AirHandlingUnit,
            SupplyAir,
            "AHU",
            [-2.5, 0.2, 2.7],
            [3., 2.4, 1.8],
        );
        self.route(
            ExhaustAir,
            "Facade discharge",
            400.,
            200.,
            &[[-4., 0.8, 3.6], [-5.6, 0.8, 3.6], [-5.6, 3., 3.6]],
        );
        self.route(
            ReturnAir,
            "Plenum",
            500.,
            300.,
            &[
                [-4., -0.4, 3.6],
                [-5., -0.4, 3.6],
                [-5., -2., 3.6],
                [-5., -2., 2.95],
                [0., -2., 2.95],
                [0., -0.8, 2.95],
                [12., -0.8, 2.95],
            ],
        );
        self.route(
            SupplyAir,
            "Plenum",
            600.,
            300.,
            &[[-1., 0.8, 3.6], [12., 0.8, 3.6]],
        );
        for (service, y, z, offset) in [(SupplyAir, 0.8, 3.6, 0.), (ReturnAir, -0.8, 2.95, 1.7)] {
            self.route(
                service,
                "Reduced main",
                400.,
                200.,
                &[[12., y, z], [21.5 + offset, y, z]],
            );
            for bay in 0..6 {
                for side in [-1., 1.] {
                    let x = 1.5 + 4. * bay as f64 + offset + if side < 0. { -0.8 } else { 0. };
                    let end = side * if service == SupplyAir { 5.65 } else { 4.15 };
                    self.route(
                        service,
                        "Terminal branch",
                        200.,
                        0.,
                        &[[x, y, z], [x, end, z], [x, end, 2.51]],
                    );
                    self.device(
                        PointRole::AirTerminal,
                        service,
                        "Ceiling terminal",
                        [x, end, 2.39],
                        [0.65, 0.65, 0.12],
                    );
                }
            }
        }
    }

    fn perimeter(&mut self) {
        for side in [-1., 1.] {
            for i in 0..6 {
                self.device(
                    PointRole::Radiator,
                    HeatingSupply,
                    "Perimeter radiator",
                    [2. + 4. * i as f64, 6.65 * side, 0.16],
                    [1.6, 0.16, 0.7],
                );
            }
            for (s, x, y, dx, z) in [
                (HeatingSupply, -1., 7.1, -0.8, 0.51),
                (HeatingReturn, -1.45, 7.45, 0.8, 0.78),
            ] {
                let y = y * side;
                let supply = s == HeatingSupply;
                let half = if supply { 0.25 } else { 0.1 };
                self.device(
                    if supply {
                        PointRole::Pump
                    } else {
                        PointRole::Valve
                    },
                    s,
                    if supply {
                        "Circulation pump"
                    } else {
                        "Isolation valve"
                    },
                    [0., y, z - 0.15],
                    [half * 2., 0.24, 0.30],
                );
                self.route(s, "Riser link", 54., 0., &[[x, y, z], [-half, y, z]]);
                self.route(
                    s,
                    "Perimeter header",
                    54.,
                    0.,
                    &[[half, y, z], [22. + dx, y, z]],
                );
                if self.floor == 0 {
                    self.route(
                        s,
                        "Heating riser",
                        54.,
                        0.,
                        &[[x, y, -0.65], [x, y, z + 4.5]],
                    );
                }
                for i in 0..6 {
                    let tap = 2. + 4. * i as f64 + dx;
                    self.route(
                        s,
                        "Radiator tail",
                        22.,
                        0.,
                        &[[tap, y, z], [tap, 6.65 * side, z], [tap, 6.65 * side, 0.23]],
                    );
                }
            }
        }
    }

    fn wet_core(&mut self) {
        for x in [-4., -2.5, -1.] {
            self.device(
                PointRole::Sanitary,
                ColdWater,
                "Wash basin",
                [x, 4.2, 0.5],
                [0.8, 0.6, 0.4],
            );
        }
        for (s, dx, y, z, w, branch) in [
            (ColdWater, -0.2, 5.2, 1.15, 35., 15.),
            (HotWater, 0.2, 5.5, 1.42, 28., 15.),
            (Waste, 0., 5.8, 0.26, 110., 50.),
        ] {
            let fall = if s == Waste { 0.02 } else { 0. };
            self.route(
                s,
                "Distribution",
                w,
                0.,
                &[[-5., y, z], [-1. + dx, y, z + (4. + dx) * fall]],
            );
            if self.floor == 0 {
                self.route(s, "Riser", w, 0., &[[-5., y, -0.65], [-5., y, 5.1 + z]]);
            }
            for x in [-4., -2.5, -1.] {
                let x = x + dx;
                let near = if s == Waste { 0.58 } else { 0.82 };
                let link = z + (x + 5.) * fall;
                self.route(
                    s,
                    "Basin connection",
                    branch,
                    0.,
                    &[
                        [x, 4.5, near],
                        [x, 4.95, near],
                        [x, 4.95, link + fall * (y - 4.95)],
                        [x, y, link],
                    ],
                );
            }
        }
    }

    fn electrical(&mut self) {
        for (s, y, h, w) in [(Power, 0.24, 2.47, 300.), (Data, -0.24, 2.33, 150.)] {
            self.route(
                s,
                "Distribution tray",
                w,
                60.,
                &[[-0.45, y, h], [23.6, y, h]],
            );
            for i in 0..5 {
                let x = 4.5 + 4. * i as f64 + if s == Power { 0. } else { 0.65 };
                self.route(
                    s,
                    "Zone tray",
                    100.,
                    60.,
                    &[[x, y, h], [x, y.signum() * 3.2, h]],
                );
            }
            if self.floor == 0 {
                self.route(
                    s,
                    "Riser tray",
                    w,
                    60.,
                    &[[-0.45, y, h], [-0.45, y, h + 4.5]],
                );
            }
        }
    }
}

#[test]
#[ignore = "writes an example to MEP_EXAMPLE"]
fn installation_example() {
    let mut app = App::default();
    app.new_model("00 · Ground floor");
    let idx = app.document.add_level("01 · First floor", 4.5).unwrap();
    let upper = app.document.levels()[idx].path.clone();
    app.level_added(&upper);
    let mut plant = Plant {
        app,
        level: String::new(),
        floor: 0,
        z: 0.,
        seq: 0,
    };
    for floor in 0..2 {
        plant.floor = floor;
        plant.z = floor as f64 * 4.5;
        plant.level = plant
            .app
            .document
            .levels()
            .iter()
            .find(|l| l.elevation == plant.z)
            .unwrap()
            .path
            .clone();
        plant.air();
        plant.perimeter();
        plant.wet_core();
        plant.electrical();
    }
    let app = &mut plant.app;
    let ids = app.modeller.model.iter().map(|e| e.id).collect::<Vec<_>>();
    app.joins_follow(&ids);
    let model = &app.modeller.model;
    let mut stats = std::collections::BTreeMap::new();
    let mut boundaries = 0;
    for e in model.iter() {
        let parts = model
            .evaluate(e.id)
            .unwrap_or_else(|r| panic!("{}: {r:?}", e.name));
        assert!(!parts.is_empty(), "{}", e.name);
        let class = match &e.shape {
            Shape::Connection(c) => match c.kind {
                bim_core::ConnectionKind::Bend(_) => "Bend",
                bim_core::ConnectionKind::Transition(_) => "Transition",
                bim_core::ConnectionKind::Tee(_) => "Tee",
                _ => panic!("Unexpected connection"),
            },
            Shape::Linear(_) => {
                assert!(e.service_type.is_some());
                for pt in model.open_service_ends(e.id) {
                    assert!(
                        e.name.contains("Riser")
                            || e.name.contains("riser")
                            || e.name.contains("tray")
                            || e.name.contains("Facade discharge"),
                        "{} open at {pt}",
                        e.name
                    );
                    boundaries += 1;
                }
                e.class()
            }
            Shape::Point(_) => {
                for (port, run) in model.connectors(e.id) {
                    assert!(run.is_some(), "{} open at {:?}", e.name, port.at);
                }
                e.class()
            }
            _ => panic!(),
        };
        *stats.entry(class).or_insert(0) += 1;
    }
    // 24 tray ends, two facade discharges and ten wet/heat riser ends.
    assert_eq!(boundaries, 36);
    assert_eq!(
        (stats["Tee"], stats["Bend"], stats["Transition"]),
        (126, 170, 4)
    );
    println!("{} elements: {stats:?}", model.iter().count());
    app.show_modelled();
    let mut bytes = Vec::new();
    crate::export::ifcx::write(
        app.model.as_ref().unwrap(),
        &app.document_now(),
        "MEP-Studio.ifcx",
        &mut bytes,
    )
    .unwrap();
    let file = crate::loaders::load_with(
        &crate::loaders::Source::Bytes {
            name: "MEP-Studio.ifcx".into(),
            data: std::sync::Arc::new(bytes.clone()),
        },
        &crate::loaders::Progress::default(),
    )
    .unwrap();
    let mut back = App::default();
    back.set_model(std::sync::Arc::new(file));
    assert_eq!(
        back.modeller.model.iter().count(),
        app.modeller.model.iter().count()
    );
    for e in app.modeller.model.iter() {
        let loaded = back.modeller.model.get(e.id).unwrap();
        assert_eq!(e.service_type, loaded.service_type);
        assert_eq!(e.service, loaded.service);
        assert!(back.modeller.model.evaluate(e.id).is_ok());
    }
    // Exercise edits against the reloaded document, keeping the example pristine.
    use crate::app::Message;
    use suite_modeller::type_select::TypeSelectMessage;
    let branch = back
        .modeller
        .model
        .iter()
        .find(|e| {
            e.service == Some(SupplyAir)
                && e.name.contains("Terminal branch")
                && matches!(&e.shape, Shape::Linear(l) if (l.end.y-l.start.y).abs()>1.)
        })
        .unwrap()
        .clone();
    let id = branch.id;
    let fittings = |app: &App| {
        app.modeller
            .model
            .connections_of(id)
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    let before = fittings(&back);
    assert_eq!(before.len(), 2);
    let mut moved = branch;
    moved.translate(&back.modeller.model.grid, DVec3::X * 0.2);
    back.modeller
        .model
        .edit_connected(vec![moved], &[])
        .unwrap();
    back.joins_follow(&[id]);
    assert_eq!(fittings(&back), before);
    back.show_modelled();
    back.select_modelled(id);
    let target = "duct.rectangular-galvanised";
    let _ = back.update(Message::TypeSelect(TypeSelectMessage::Pick(Some(
        target.into(),
    ))));
    assert_eq!(
        back.modeller.model.get(id).unwrap().service_type.as_deref(),
        Some(target)
    );
    assert_eq!(fittings(&back), before);
    for f in before {
        assert!(back.modeller.model.evaluate(f).is_ok());
    }
    use suite_modeller::element_props::ElementField;
    let tail = back
        .modeller
        .model
        .iter()
        .find(|e| {
            e.service == Some(HeatingSupply)
                && e.name.contains("Radiator tail")
                && matches!(&e.shape, Shape::Linear(l) if (l.end.y-l.start.y).abs()>0.4)
        })
        .unwrap()
        .id;
    let links = |app: &App| {
        app.modeller
            .model
            .connections_of(tail)
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    let before = links(&back);
    assert_eq!(before.len(), 2);
    back.select_modelled(tail);
    back.type_element_field(ElementField::Diameter, "0.028".into());
    back.finish_element_field();
    let pipe = back.modeller.model.get(tail).unwrap();
    assert_eq!(pipe.service_type.as_deref(), Some("pipe.copper"));
    let Shape::Linear(l) = &pipe.shape else {
        panic!()
    };
    assert!(
        matches!(l.profile,bim_core::ProfileDef::Catalogue{shape:bim_library::ProfileShape::Chs{d,..},..} if (d-0.028).abs()<1e-8)
    );
    assert_eq!(links(&back), before);
    for f in before {
        assert!(back.modeller.model.evaluate(f).is_ok());
    }
    std::fs::write(std::env::var("MEP_EXAMPLE").unwrap(), bytes).unwrap();
}
