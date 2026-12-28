//! Connection types: how elements are joined where they meet, as items of a library.
//!
//! A connection type has a stable **key** (`steel.fin-plate.m20-3`), which is what a project
//! and its elements hold it by, a **family** (what is joined: steel, timber, a timber frame,
//! concrete, masonry, planar elements, finishes, services), what it stands **between**, and its
//! **recipe**: what the kernel does where the elements meet, in the kernel's own terms, with
//! its sizes. The recipes are the ones the kernel makes today (`bim_core::ConnectionKind`): a
//! butt, a mitre, a cut-out, a steel end plate, fin plate, splice and base plate, the fittings of
//! services (a bend, a tee, a transition), and the line join of two planar elements with its
//! edge finish. The joints of a timber frame, of masonry and of finishes are line joins with the
//! joint they leave open, and butts and mitres of members. The connectors (the plates, brackets,
//! tenons, dovetails and corbels of [`crate::joint`]) are types of the library compiled in, each
//! with all the sizes it has ([`connectors`]); a project takes the ones it uses.
//!
//! A type is named by rule from its recipe ("Fin plate 10 mm, 3 × M20"), in Dutch, English,
//! German and French, unless it has names of its own.
//!
//! The sizes of the plates are geometric defaults to start from, as the kernel's are. They are
//! not a checked structural design.
//!
//! In IFCX a connection type is a node with its English name and `openaec::connectiontype`
//! (all of it), and its NL-SfB code as `nlsfb::class` where its family has one. A library holds
//! its connection types ([`crate::Library::connection_types`]).

use crate::joint::{Form, Joint, Param};
use crate::lod::Lod;
use crate::meeting::Meeting;
use crate::material::Names;
use crate::profile::LinearRole;
use crate::{millimetres, uuid, Lang, LibraryError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub mod connectors;

/// The attribute of a type node with its connection type.
pub const CONNECTION_TYPE: &str = "openaec::connectiontype";

/// What a connection joins: its family in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Family {
    Steel,
    Timber,
    TimberFrame,
    Concrete,
    Masonry,
    /// The line joins of planar elements: wall to wall, wall to floor, roof edges.
    Planar,
    /// Skirting boards, cornices, corner beads.
    Finish,
    /// The fittings and the penetrations of ducts, pipes and cables.
    Services,
}

impl Family {
    pub const ALL: [Family; 8] = [Family::Steel, Family::Timber, Family::TimberFrame, Family::Concrete, Family::Masonry, Family::Planar, Family::Finish, Family::Services];

    /// Its name in Dutch and in English, as the library's tree lists it.
    pub fn name(self, lang: Lang) -> &'static str {
        let (nl, en) = match self {
            Family::Steel => ("staal", "steel"),
            Family::Timber => ("hout", "timber"),
            Family::TimberFrame => ("houtskeletbouw", "timber frame"),
            Family::Concrete => ("beton en prefab", "concrete and precast"),
            Family::Masonry => ("metselwerk", "masonry"),
            Family::Planar => ("wand, vloer en dak", "wall, floor and roof"),
            Family::Finish => ("afwerking", "finishes"),
            Family::Services => ("installaties", "services"),
        };
        if lang == Lang::Nl {
            nl
        } else {
            en
        }
    }

    /// The NL-SfB group its connections are of unless they say another code: the main
    /// structure for the structural families; none where the joined elements decide.
    pub fn code(self) -> Option<&'static str> {
        match self {
            Family::Steel | Family::Timber | Family::TimberFrame | Family::Concrete => Some("28"),
            _ => None,
        }
    }
}

/// What a connection stands between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Between {
    /// Two linear members: a beam and a column, two beams.
    Members,
    /// A linear member and the planar element or system it goes through.
    MemberAndPlanar,
    /// Two planar elements.
    Planars,
    /// Any two elements with a body.
    Any,
}

impl Between {
    pub fn name(self, lang: Lang) -> &'static str {
        let (nl, en) = match self {
            Between::Members => ("twee staven", "two members"),
            Between::MemberAndPlanar => ("een staaf en een vlak element", "a member and a planar element"),
            Between::Planars => ("twee vlakke elementen", "two planar elements"),
            Between::Any => ("twee elementen", "any two elements"),
        };
        if lang == Lang::Nl {
            nl
        } else {
            en
        }
    }
}

/// What the kernel does where the elements meet, with its sizes in metres. The fields are the
/// kernel's (`bim_core::join::EndPlate`, `bim_core::join::FinPlate`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Recipe {
    /// The second member stops at the face of the first, which runs through.
    Butt,
    /// Both members are cut by the plane that halves the angle between them.
    Mitre,
    /// The first element cuts its body out of the second.
    Cut,
    /// The second member stops at the web of the first, an I-section, and is coped around its
    /// flanges (the kernel's profile-following butt).
    ButtToProfile,
    /// A plate on the member's end, bolted to the face it stops short of. `margin`: how far the
    /// plate reaches past the profile; `rows`: bolts in each of its two rows; `follows_profile`:
    /// against the web of an I-section, between its flanges, rather than on its outermost face
    /// (off in a recipe written before it existed).
    EndPlate {
        thickness: f64,
        margin: f64,
        bolt: f64,
        hole: f64,
        rows: u32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follows_profile: bool,
    },
    /// A plate welded to the face, bolted through the member's web. `gap`: from the member's
    /// end to the face; `edge`: from a bolt to the plate's edge (bolts are twice that apart);
    /// `rows`: how many bolts.
    FinPlate { thickness: f64, gap: f64, edge: f64, bolt: f64, hole: f64, rows: u32 },
    /// Two planar elements meeting along a line (two walls, a wall and a floor, two slabs), with
    /// how their edges are finished there: square (the first runs through), mitred or bevelled;
    /// `bevel`: how far from the joint a bevel cuts the mitre off (none: the kernel's default, the
    /// thicker element's thickness); `gap`: how far apart the two are kept, the joint of prefab
    /// elements (none: the type says nothing of it, and a join keeps the one it has).
    ///
    /// `rebate`: how deep the one that stops is let into the one that runs through; `core`: it goes
    /// on until the layers that carry meet, whatever their build-ups are; `wrapped`: the outer layer
    /// of the one that runs through goes round its end; `post`: the width and the
    /// height of a rectangular profile along their edge. Each only where the type says so: else a
    /// join keeps its own.
    LineJoin {
        finish: EdgeFinish,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bevel: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rebate: Option<f64>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        core: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        wrapped: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        post: Option<[f64; 2]>,
    },
    /// Two members in one line, end to end: each stops a plate's thickness short and the two
    /// plates are bolted to each other. Sizes as an end plate's (the kernel's splice is one).
    Splice { thickness: f64, margin: f64, bolt: f64, hole: f64, rows: u32 },
    /// A column stands on what is under it: a plate under its end, on a bed of `grout`, held by
    /// four anchors of `bolt` that reach `length` into what it stands on. `margin`: how far the
    /// plate reaches past the profile.
    BasePlate { thickness: f64, margin: f64, grout: f64, bolt: f64, hole: f64, length: f64 },
    /// A fitting that turns one run of a service into another at a corner. `radius`: of its
    /// centre line, as a multiple of the profile's size (at 0.5 the inner side is sharp).
    Bend { radius: f64, role: LinearRole },
    /// A fitting on the face of one run that takes the end of another: `length` is its branch.
    Tee { length: f64, role: LinearRole },
    /// A fitting between two runs in one line with different profiles, `length` long.
    Transition { length: f64, role: LinearRole },
    /// A fitting that closes the open end of a run, `length` long.
    Cap { length: f64, role: LinearRole },
    /// A fitting round the ends of two runs in one line with one profile, `length` long.
    Coupling { length: f64, role: LinearRole },
    /// A connector: its form, what it is made for and its sizes. (Which end of a member it stands
    /// on is the connection's own.)
    Joint(Joint),
    /// As the steps of the type say ([`ConnectionType::steps`]): data, no maker of its own.
    Steps,
}

/// How the edges of planar elements are finished where they meet along a line: the kernel's own
/// (`bim_core::EdgeFinish`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeFinish {
    /// The first runs through; the other stops square at its face.
    Square,
    /// Both are cut along the plane through their inner and outer corners.
    Mitre,
    /// The mitre with its outer corner cut off.
    Bevel,
    /// Two walls that each keep half their thickness where they meet.
    Lap,
}

impl EdgeFinish {
    /// Its name in Dutch, English, German and French.
    fn name(self, lang: Lang) -> &'static str {
        let [nl, en, de, fr] = match self {
            EdgeFinish::Square => ["stomp", "square", "stumpf", "droite"],
            EdgeFinish::Mitre => ["verstek", "mitred", "gehrt", "à onglet"],
            EdgeFinish::Bevel => ["afgeschuind", "bevelled", "gefast", "chanfreinée"],
            EdgeFinish::Lap => ["halfhouts", "half-lapped", "überblattet", "à mi-bois"],
        };
        match lang {
            Lang::Nl => nl,
            Lang::En => en,
            Lang::De => de,
            Lang::Fr => fr,
        }
    }
}

/// What a run is called in a fitting's name.
fn role_word(role: LinearRole, lang: Lang) -> &'static str {
    let [nl, en, de, fr] = match role {
        LinearRole::Pipe => ["leiding", "pipe", "rohr", "tuyau"],
        LinearRole::CableTray => ["kabelgoot", "cable tray", "kabelrinne", "chemin de câbles"],
        _ => ["kanaal", "duct", "kanal", "gaine"],
    };
    match lang {
        Lang::Nl => nl,
        Lang::En => en,
        Lang::De => de,
        Lang::Fr => fr,
    }
}

/// A factor with one decimal, with a decimal comma in the languages that have one.
fn times(value: f64, lang: Lang) -> String {
    let text = format!("{value:.1}");
    if lang.decimal_comma() || lang == Lang::Nl {
        text.replace('.', ",")
    } else {
        text
    }
}

impl Recipe {
    /// Whether it has parts of its own (a plate, bolts).
    pub fn has_parts(&self) -> bool {
        match self {
            // (a joint cut into the timber has none, unless a bolt or a peg goes through it)
            Recipe::Joint(j) => !matches!(j.form, Form::Dovetail | Form::Tenon | Form::Step | Form::Lap | Form::Birdsmouth) || j.get(Param::Bolt) > 0.0,
            _ => matches!(self, Recipe::EndPlate { .. } | Recipe::FinPlate { .. } | Recipe::Splice { .. } | Recipe::BasePlate { .. }),
        }
    }

    /// Whether it is a fitting between runs of a service (a bend, a tee, a transition, a coupling)
    /// or on the end of one.
    pub fn is_fitting(&self) -> bool {
        self.meeting().is_some_and(Meeting::is_fitting)
    }

    /// Whether something flows through it, so that it has a loss factor: a fitting, but no cap.
    pub fn loses(&self) -> bool {
        self.is_fitting() && !matches!(self, Recipe::Cap { .. })
    }

    /// How its elements meet, where that is a butt, a mitre or a fitting; none for the others.
    pub fn meeting(&self) -> Option<Meeting> {
        match self {
            Recipe::Butt => Some(Meeting::Butt),
            Recipe::Mitre => Some(Meeting::Mitre),
            Recipe::ButtToProfile => Some(Meeting::ButtToProfile),
            Recipe::Bend { .. } => Some(Meeting::Bend),
            Recipe::Tee { .. } => Some(Meeting::Tee),
            Recipe::Transition { .. } => Some(Meeting::Transition),
            Recipe::Cap { .. } => Some(Meeting::Cap),
            Recipe::Coupling { .. } => Some(Meeting::Coupling),
            _ => None,
        }
    }

    /// Its sizes as lines to show: what each is, and its value in millimetres or as a count.
    pub fn sizes(&self, lang: Lang) -> Vec<(&'static str, String)> {
        let nl = lang == Lang::Nl;
        let mm = |v: f64| format!("{} mm", millimetres(v, lang));
        let say = |dutch: &'static str, english: &'static str| if nl { dutch } else { english };
        match *self {
            Recipe::Butt | Recipe::Mitre | Recipe::Cut | Recipe::ButtToProfile | Recipe::Steps => Vec::new(),
            Recipe::Joint(j) => {
                let named = |(dutch, english): (&'static str, &'static str)| say(dutch, english);
                let mut sizes = vec![(say("Plaats", "Place"), named(j.place.names()).to_string()), (say("Elementen", "Elements"), j.members.to_string())];
                sizes.extend(j.params().into_iter().filter(|p| !j.idle(*p)).map(|p| (named(p.names()), j.says(p, lang))));
                sizes
            }
            Recipe::LineJoin { finish, bevel, gap, rebate, core, wrapped, post } => {
                let mut sizes = vec![(say("Afwerking", "Finish"), finish.name(lang).to_string())];
                sizes.extend(bevel.map(|b| (say("Afschuining", "Bevel"), mm(b))));
                sizes.extend(gap.map(|g| (say("Tussenruimte", "Gap"), mm(g))));
                sizes.extend(rebate.map(|r| (say("Ingelaten", "Let in"), mm(r))));
                sizes.extend(core.then(|| (say("Hoe diep het erin gaat", "How far it goes in"), say("Kern op kern", "Core to core").to_string())));
                sizes.extend(wrapped.then(|| (say("Wandeind", "End of the wall"), say("Buitenste laag eromheen", "Outer layer round it").to_string())));
                sizes.extend(post.map(|[w, h]| (say("Profiel langs de rand", "Profile along the edge"), format!("{} × {}", millimetres(w, lang), mm(h)))));
                sizes
            }
            Recipe::EndPlate { thickness, margin, bolt, hole, rows, follows_profile } => {
                let mut sizes = vec![
                    (say("Plaatdikte", "Plate thickness"), mm(thickness)),
                    (say("Plaat buiten het profiel", "Plate past the profile"), mm(margin)),
                    (say("Bouten", "Bolts"), format!("2 × {rows} M{}", millimetres(bolt, lang))),
                    (say("Gaten", "Holes"), mm(hole)),
                ];
                if follows_profile {
                    sizes.push((say("Plaats", "Placed"), say("op het lijf", "against the web").to_string()));
                }
                sizes
            }
            Recipe::Splice { thickness, margin, bolt, hole, rows } => vec![
                (say("Plaatdikte", "Plate thickness"), mm(thickness)),
                (say("Plaat buiten het profiel", "Plate past the profile"), mm(margin)),
                (say("Bouten", "Bolts"), format!("2 × {rows} M{}", millimetres(bolt, lang))),
                (say("Gaten", "Holes"), mm(hole)),
            ],
            Recipe::BasePlate { thickness, margin, grout, bolt, hole, length } => vec![
                (say("Plaatdikte", "Plate thickness"), mm(thickness)),
                (say("Plaat buiten het profiel", "Plate past the profile"), mm(margin)),
                (say("Mortellaag", "Grout"), mm(grout)),
                (say("Ankers", "Anchors"), format!("4 × M{}", millimetres(bolt, lang))),
                (say("Gaten", "Holes"), mm(hole)),
                (say("Ankerlengte", "Anchor length"), mm(length)),
            ],
            Recipe::Bend { radius, .. } => vec![(say("Straal", "Radius"), format!("{} × {}", times(radius, lang), say("profiel", "profile")))],
            Recipe::Tee { length, .. } => vec![(say("Aftak", "Branch"), mm(length))],
            Recipe::Transition { length, .. } | Recipe::Cap { length, .. } | Recipe::Coupling { length, .. } => vec![(say("Lengte", "Length"), mm(length))],
            Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows } => vec![
                (say("Plaatdikte", "Plate thickness"), mm(thickness)),
                (say("Ruimte tot het vlak", "Gap to the face"), mm(gap)),
                (say("Randafstand", "Edge distance"), mm(edge)),
                (say("Bouten", "Bolts"), format!("{rows} × M{}", millimetres(bolt, lang))),
                (say("Gaten", "Holes"), mm(hole)),
            ],
        }
    }

    /// What it is called by rule: "Fin plate 10 mm, 3 × M20".
    pub fn name(&self, lang: Lang) -> String {
        let pick = |nl: &str, en: &str, de: &str, fr: &str| match lang {
            Lang::Nl => nl.to_string(),
            Lang::En => en.to_string(),
            Lang::De => de.to_string(),
            Lang::Fr => fr.to_string(),
        };
        let mm = |v: f64| millimetres(v, lang);
        match *self {
            Recipe::Butt => Meeting::Butt.name(lang),
            Recipe::Mitre => Meeting::Mitre.name(lang),
            Recipe::Steps => pick("Eigen verbinding", "Connection of its own", "Eigene Verbindung", "Assemblage propre"),
            Recipe::Cut => pick("Sparing", "Cut-out", "Aussparung", "Réservation"),
            Recipe::ButtToProfile => Meeting::ButtToProfile.name(lang),
            Recipe::EndPlate { thickness, bolt, rows, follows_profile, .. } => {
                let web = if follows_profile { format!(", {}", pick("op het lijf", "to the web", "am Steg", "sur l'âme")) } else { String::new() };
                format!("{} {} mm, 2 × {rows} M{}{web}", pick("Kopplaat", "End plate", "Stirnplatte", "Platine d'about"), mm(thickness), mm(bolt))
            }
            Recipe::FinPlate { thickness, bolt, rows, .. } => format!("{} {} mm, {rows} × M{}", pick("Lipplaat", "Fin plate", "Fahnenblech", "Gousset"), mm(thickness), mm(bolt)),
            Recipe::Splice { thickness, bolt, rows, .. } => format!("{} {} mm, 2 × {rows} M{}", pick("Lasplaat", "Splice", "Laschenstoß", "Éclissage"), mm(thickness), mm(bolt)),
            Recipe::BasePlate { thickness, bolt, .. } => format!("{} {} mm, 4 × M{}", pick("Voetplaat", "Base plate", "Fußplatte", "Platine de pied"), mm(thickness), mm(bolt)),
            Recipe::Bend { radius, role } => format!(
                "{}, R {} × {}",
                Meeting::Bend.named_for(lang, role_word(role, lang)),
                times(radius, lang),
                pick("profiel", "profile", "Profil", "profil")
            ),
            Recipe::Tee { length, role } => format!(
                "{}, {} {} mm",
                Meeting::Tee.named_for(lang, role_word(role, lang)),
                pick("aftak", "branch", "Abgang", "piquage"),
                mm(length)
            ),
            Recipe::Transition { length, role } => format!(
                "{}, {} mm",
                Meeting::Transition.named_for(lang, role_word(role, lang)),
                mm(length)
            ),
            // (named in Dutch and in English, as the catalogue is)
            Recipe::Joint(j) => {
                let has = |p: Param| j.params().contains(&p) && j.get(p) > 0.0;
                let mut name = if lang == Lang::Nl { j.form.names().0 } else { j.form.names().1 }.to_string();
                if has(Param::Thickness) {
                    name += &format!(" {} mm", mm(j.get(Param::Thickness)));
                }
                if j.bolted() && has(Param::Bolt) {
                    name += &format!(", M{}", mm(j.get(Param::Bolt)));
                }
                name
            }
            Recipe::Cap { length, role } => format!("{}, {} mm", Meeting::Cap.named_for(lang, role_word(role, lang)), mm(length)),
            Recipe::Coupling { length, role } => format!("{}, {} mm", Meeting::Coupling.named_for(lang, role_word(role, lang)), mm(length)),
            Recipe::LineJoin { finish, bevel, gap, rebate, core, wrapped, post } => {
                let mut at = bevel.map_or(String::new(), |b| format!(" {} mm", mm(b)));
                if let Some(g) = gap {
                    at += &format!(", {} {} mm", pick("tussenruimte", "gap", "Fuge", "joint"), mm(g));
                }
                if let Some(r) = rebate {
                    at += &format!(", {} {} mm", pick("ingelaten", "let in", "eingelassen", "encastré"), mm(r));
                }
                if core {
                    at += &format!(", {}", pick("kern op kern", "core to core", "Kern an Kern", "âme contre âme"));
                }
                if wrapped {
                    at += &format!(", {}", pick("buitenste laag om het eind", "outer layer round the end", "Außenschicht um das Ende", "couche extérieure autour du bout"));
                }
                if let Some([w, h]) = post {
                    at += &format!(", {} {} × {} mm", pick("randprofiel", "edge profile", "Kantenprofil", "profilé d'arête"), mm(w), mm(h));
                }
                format!("{}, {}{at}", pick("Lijnaansluiting", "Line join", "Linienanschluss", "Jonction linéaire"), finish.name(lang))
            }
        }
    }

    /// Whether its sizes are ones a plate can have: a plate between 1 and 100 mm, bolts between
    /// M6 and M64 in holes no smaller than they are and at most 6 mm wider, one to twelve bolts
    /// in a row, margins and edges that hold a hole.
    fn check(&self) -> Result<(), &'static str> {
        let plate = |thickness: f64, bolt: f64, hole: f64, rows: u32| {
            if !(thickness.is_finite() && (0.001..=0.1).contains(&thickness)) {
                Err("a plate between 1 and 100 mm thick")
            } else if !(bolt.is_finite() && (0.006..=0.064).contains(&bolt)) {
                Err("bolts between M6 and M64")
            } else if !(hole.is_finite() && hole >= bolt && hole <= bolt + 0.006) {
                Err("holes as wide as the bolts, or up to 6 mm wider")
            } else if !(1..=12).contains(&rows) {
                Err("one to twelve bolts in a row")
            } else {
                Ok(())
            }
        };
        let service = |role: LinearRole| matches!(role, LinearRole::Pipe | LinearRole::Duct | LinearRole::CableTray);
        match *self {
            Recipe::Butt | Recipe::Mitre | Recipe::Cut | Recipe::ButtToProfile | Recipe::Steps => Ok(()),
            Recipe::Joint(j) => j.check(),
            Recipe::Splice { thickness, margin, bolt, hole, rows } => {
                plate(thickness, bolt, hole, rows)?;
                if !(margin.is_finite() && margin >= hole && margin <= 0.5) {
                    return Err("a margin that holds a bolt hole, up to 500 mm");
                }
                Ok(())
            }
            Recipe::BasePlate { thickness, margin, grout, bolt, hole, length } => {
                plate(thickness, bolt, hole, 1)?;
                if !(margin.is_finite() && margin >= hole && margin <= 0.5) {
                    return Err("a margin that holds an anchor hole, up to 500 mm");
                }
                if !(grout.is_finite() && (0.001..=0.1).contains(&grout)) {
                    return Err("a bed of grout between 1 and 100 mm");
                }
                if !(length.is_finite() && (0.05..=2.0).contains(&length)) {
                    return Err("anchors between 50 mm and 2 m long");
                }
                Ok(())
            }
            Recipe::Bend { radius, role } => {
                if !service(role) {
                    Err("a fitting of a pipe, a duct or a cable tray")
                } else if !(radius.is_finite() && (0.5..=10.0).contains(&radius)) {
                    Err("a bend radius of 0.5 to 10 times the profile")
                } else {
                    Ok(())
                }
            }
            Recipe::Tee { length, role } | Recipe::Transition { length, role } | Recipe::Cap { length, role } | Recipe::Coupling { length, role } => {
                if !service(role) {
                    Err("a fitting of a pipe, a duct or a cable tray")
                } else if !(length.is_finite() && (0.01..=2.0).contains(&length)) {
                    Err("a fitting between 10 mm and 2 m long")
                } else {
                    Ok(())
                }
            }
            Recipe::LineJoin { finish, bevel, gap, rebate, core, wrapped, post } => {
                let fits = |size: Option<f64>, most: f64| size.is_none_or(|v| v.is_finite() && v > 0.0 && v <= most);
                if !fits(bevel, 1.0) {
                    Err("a bevel above zero, up to 1 m")
                } else if !fits(gap, 0.2) {
                    Err("a gap above zero, up to 200 mm")
                } else if !fits(rebate, 1.0) {
                    Err("a depth let in above zero, up to 1 m")
                } else if (rebate.is_some() || core || wrapped) && finish != EdgeFinish::Square {
                    Err("a square finish for one let into the other or wrapped")
                } else if [gap.is_some(), rebate.is_some(), core].into_iter().filter(|on| *on).count() > 1 {
                    Err("a gap, a depth let in or core to core, one of them")
                } else if !post.is_none_or(|sides| sides.into_iter().all(|v| fits(Some(v), 1.0) && v >= 0.005)) {
                    Err("a profile along the edge between 5 mm and 1 m wide and high")
                } else {
                    Ok(())
                }
            }
            Recipe::EndPlate { thickness, margin, bolt, hole, rows, .. } => {
                plate(thickness, bolt, hole, rows)?;
                if !(margin.is_finite() && margin >= hole && margin <= 0.5) {
                    return Err("a margin that holds a bolt hole, up to 500 mm");
                }
                Ok(())
            }
            Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows } => {
                plate(thickness, bolt, hole, rows)?;
                if !(gap.is_finite() && (0.0..=0.1).contains(&gap)) {
                    return Err("a gap of at most 100 mm");
                }
                if !(edge.is_finite() && edge >= hole && edge <= 0.2) {
                    return Err("an edge distance that holds a bolt hole, up to 200 mm");
                }
                Ok(())
            }
        }
    }
}

/// A connection type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectionType {
    /// Its stable key: what a project and its elements hold it by. Never shown as its name.
    pub id: String,
    pub family: Family,
    pub between: Between,
    pub recipe: Recipe,
    /// What it does step by step, where its recipe is [`Recipe::Steps`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<crate::steps::Step>,
    /// Names of its own, in place of the rule's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub names: Option<Names>,
    /// The key of the material its parts are of, where it has parts and the library has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// An NL-SfB code of its own, in place of its family's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// One an office reaches for first: a picker lists its favourites before the others.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub favourite: bool,
    /// Its rotational stiffness in kNm/rad, where it is known: the joint is semi-rigid to the
    /// analysis then. It comes from a calculation or a test and is typed; nothing here works it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stiffness: Option<f64>,
    /// What a fitting of a service loses, as a factor on the pressure of the flow (ζ), where its
    /// maker says it. A fitting of this type is counted with it unless it has one of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loss_factor: Option<f64>,
    /// The number a fitting of a service is ordered by, where its maker has one for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub article: Option<String>,
}

impl ConnectionType {
    pub fn new(id: &str, family: Family, between: Between, recipe: Recipe) -> Self {
        Self { id: id.into(), family, between, recipe, steps: Vec::new(), names: None, material: None, code: None, favourite: false, stiffness: None, loss_factor: None, article: None }
    }

    /// A type made of `steps`, under names of its own.
    pub fn of_steps(id: &str, family: Family, steps: Vec<crate::steps::Step>, names: Names) -> Self {
        Self { steps, names: Some(names), ..Self::new(id, family, Between::Members, Recipe::Steps) }
    }

    /// Whether it has parts of its own (a plate, bolts, a block).
    pub fn has_parts(&self) -> bool {
        self.recipe.has_parts() || self.steps.iter().any(crate::steps::Step::has_part)
    }

    /// Its name: its own, else the rule's for its recipe.
    pub fn name(&self, lang: Lang) -> String {
        match &self.names {
            Some(names) => names.get(lang).to_string(),
            None => self.recipe.name(lang),
        }
    }

    /// Its NL-SfB code: its own, else its family's, where the family has one.
    pub fn nlsfb(&self) -> Option<String> {
        self.code.clone().or_else(|| self.family.code().map(str::to_string))
    }

    /// Its level of development: a connection with its parts worked out is LOD 350; one that
    /// only says how the elements meet LOD 300.
    pub fn lod(&self) -> Lod {
        if self.has_parts() || matches!(self.recipe, Recipe::Joint(_)) {
            Lod::L350
        } else {
            Lod::L300
        }
    }

    /// Whether it holds together: a key without spaces, names (where it has its own) in every
    /// language, a recipe with sizes a plate can have, a code that is one.
    pub fn check(&self) -> Result<(), LibraryError> {
        if self.id.trim().is_empty() {
            return Err(LibraryError::NoKey);
        }
        let bad = |what: &str| Err(LibraryError::BadConnection(format!("{}: {what}", self.id)));
        if self.id.chars().any(char::is_whitespace) {
            return bad("a key without spaces");
        }
        if self.names.as_ref().is_some_and(|names| Lang::ALL.into_iter().any(|lang| names.get(lang).trim().is_empty())) {
            return bad("a name in every language");
        }
        if let Err(what) = self.recipe.check() {
            return bad(what);
        }
        if self.recipe == Recipe::Steps {
            if let Err(what) = crate::steps::check(&self.steps) {
                return bad(what);
            }
        } else if !self.steps.is_empty() {
            return bad("no steps beside its recipe");
        }
        if self.stiffness.is_some_and(|k| !(k.is_finite() && k > 0.0)) {
            return bad("a stiffness above zero");
        }
        if !self.recipe.is_fitting() && (self.loss_factor.is_some() || self.article.is_some()) {
            return bad("a loss factor and an article number of a fitting of a service only");
        }
        if self.loss_factor.is_some() && !self.recipe.loses() {
            return bad("no loss factor of a cap: nothing flows through it");
        }
        if self.loss_factor.is_some_and(|factor| !(factor.is_finite() && factor >= 0.0)) {
            return bad("a loss factor of zero or more");
        }
        if self.article.as_ref().is_some_and(|article| article.trim().is_empty()) {
            return bad("an article number that is not empty");
        }
        if let Some(code) = &self.code {
            if !crate::nlsfb::valid(code) {
                return Err(LibraryError::BadCode(code.clone()));
            }
        }
        Ok(())
    }
}

/// The path of the node of connection type `id`.
pub fn path(id: &str) -> String {
    uuid(&format!("openaec-library/connectiontype/{id}"))
}

/// The node of a connection type.
pub fn node(connection: &ConnectionType) -> Value {
    let mut attributes = json!({
        "bsi::ifc::prop::Name": connection.name(Lang::En),
        CONNECTION_TYPE: connection,
    });
    if connection.has_parts() {
        attributes["bsi::ifc::class"] = crate::schema::class_value("IfcElementAssemblyType");
        attributes["bsi::ifc::prop::PredefinedType"] = json!("USERDEFINED");
    }
    if let Some(code) = connection.nlsfb() {
        attributes[crate::nlsfb::CLASS] = crate::nlsfb::class_value(&code);
    }
    json!({"path": path(&connection.id), "attributes": attributes})
}

/// The order a picker lists types in: the favourites first, then those used last (the latest
/// first), then the others; within each as the library has them.
pub fn pick_order<'a>(types: impl Iterator<Item = &'a ConnectionType>, recent: &[String]) -> Vec<&'a ConnectionType> {
    let mut all: Vec<&ConnectionType> = types.collect();
    let used = |t: &ConnectionType| recent.iter().position(|id| *id == t.id).unwrap_or(usize::MAX);
    all.sort_by_key(|t| (!t.favourite, used(t)));
    all
}

/// What is typed to find a type: every word of it, or another word for the same, is in the
/// type's name, its key or its family's name, whatever its case and accents. Nothing typed finds
/// every type.
pub fn found(connection: &ConnectionType, typed: &str, lang: Lang) -> bool {
    crate::search::Query::new(typed).hit(&[&connection.name(lang), &connection.id, connection.family.name(lang)], &[]).is_some()
}

/// The joints of a timber frame, of masonry and of finishes: how prefabricated elements are kept
/// apart to set them, the mortar, glue and movement joints of walls, and the corners of skirtings
/// and boards. The widths are the usual ones to start from; what a joint must take up in a building
/// is to be worked out for it.
fn joints() -> Vec<ConnectionType> {
    use Between::{Members, Planars};
    use EdgeFinish::{Mitre, Square};
    let of = |id: &str, family: Family, between: Between, recipe: Recipe, names: [&str; 4]| {
        let [nl, en, de, fr] = names;
        ConnectionType { names: Some(Names::new(nl, en, de, fr)), ..ConnectionType::new(id, family, between, recipe) }
    };
    let line = |finish: EdgeFinish, gap: Option<f64>| Recipe::LineJoin { finish, bevel: None, gap, rebate: None, core: false, wrapped: false, post: None };
    vec![
        of("timber-frame.butt", Family::TimberFrame, Members, Recipe::Butt, ["Stijl op regel, stomp", "Stud on plate, butted", "Ständer auf Schwelle, stumpf", "Montant sur lisse, en bout"]),
        of("timber-frame.corner", Family::TimberFrame, Planars, line(Square, Some(0.01)), ["Hoek van wandelementen, 10 mm stelruimte", "Corner of wall panels, 10 mm to set", "Ecke von Wandelementen, 10 mm Montagefuge", "Angle de panneaux de mur, jeu de 10 mm"]),
        of("timber-frame.tee", Family::TimberFrame, Planars, line(Square, Some(0.005)), ["Binnenwandelement tegen wand, 5 mm stelruimte", "Partition panel against wall, 5 mm to set", "Innenwandelement an Wand, 5 mm Montagefuge", "Panneau de cloison contre mur, jeu de 5 mm"]),
        of("timber-frame.on-floor", Family::TimberFrame, Planars, line(Square, Some(0.02)), ["Wandelement op vloer, 20 mm stelruimte", "Wall panel on floor, 20 mm to set", "Wandelement auf Decke, 20 mm Montagefuge", "Panneau de mur sur plancher, jeu de 20 mm"]),
        of("timber-frame.ridge", Family::TimberFrame, Planars, line(Mitre, Some(0.02)), ["Dakelementen in de nok, 20 mm stelruimte", "Roof panels at the ridge, 20 mm to set", "Dachelemente am First, 20 mm Montagefuge", "Panneaux de toit au faîtage, jeu de 20 mm"]),
        // (the bond itself is not drawn: both faces run round the corner)
        of("masonry.bonded-corner", Family::Masonry, Planars, line(Mitre, None), ["Hoek in verband gemetseld", "Bonded corner", "Ecke im Verband gemauert", "Angle harpé"]),
        of("masonry.mortar-joint", Family::Masonry, Planars, line(Square, Some(0.01)), ["Stomp met mortelvoeg, 10 mm", "Butted with mortar joint, 10 mm", "Stumpfstoß mit Mörtelfuge, 10 mm", "Bout à bout au mortier, 10 mm"]),
        of("masonry.glued-joint", Family::Masonry, Planars, line(Square, Some(0.003)), ["Stomp gelijmd, 3 mm", "Butted with thin joint, 3 mm", "Stumpfstoß mit Dünnbettfuge, 3 mm", "Bout à bout à joint mince, 3 mm"]),
        of("masonry.movement-joint", Family::Masonry, Planars, line(Square, Some(0.012)), ["Dilatatievoeg, 12 mm", "Movement joint, 12 mm", "Dehnungsfuge, 12 mm", "Joint de dilatation, 12 mm"]),
        of("masonry.under-floor", Family::Masonry, Planars, line(Square, Some(0.02)), ["Wand onder vloer, 20 mm voeg", "Wall under floor, 20 mm joint", "Wand unter Decke, 20 mm Fuge", "Mur sous plancher, joint de 20 mm"]),
        of("finish.mitre", Family::Finish, Members, Recipe::Mitre, ["Plint of lijst in verstek", "Skirting or moulding, mitred", "Sockel- oder Zierleiste, Gehrung", "Plinthe ou moulure, à onglet"]),
        of("finish.butt", Family::Finish, Members, Recipe::Butt, ["Plint of lijst, stomp", "Skirting or moulding, butted", "Sockel- oder Zierleiste, stumpf", "Plinthe ou moulure, à bout droit"]),
        of("finish.board-mitre", Family::Finish, Planars, line(Mitre, None), ["Plaat in verstek", "Boards, mitred", "Platten auf Gehrung", "Panneaux à onglet"]),
        of("finish.sealant", Family::Finish, Planars, line(Square, Some(0.005)), ["Kitvoeg, 5 mm", "Sealant joint, 5 mm", "Dichtstofffuge, 5 mm", "Joint de mastic, 5 mm"]),
        of("finish.tile-joint", Family::Finish, Planars, line(Square, Some(0.003)), ["Tegelvoeg, 3 mm", "Tile joint, 3 mm", "Fliesenfuge, 3 mm", "Joint de carrelage, 3 mm"]),
        of("finish.shadow-gap", Family::Finish, Planars, line(Square, Some(0.01)), ["Schaduwvoeg, 10 mm", "Shadow gap, 10 mm", "Schattenfuge, 10 mm", "Joint creux, 10 mm"]),
    ]
}

/// The connection types a library starts with: the recipes the kernel makes, for steel and
/// timber members and for what goes through a wall or a floor, with the usual plate sizes, and the
/// joints of planar elements.
pub fn starter() -> Vec<ConnectionType> {
    let steel = |key: &str, recipe: Recipe| ConnectionType { material: recipe.has_parts().then(|| "steel".to_string()), ..ConnectionType::new(&format!("steel.{key}"), Family::Steel, Between::Members, recipe) };
    let fin = |bolt: u32, rows: u32, thickness: f64| {
        let d = f64::from(bolt) / 1000.0;
        steel(&format!("fin-plate.m{bolt}-{rows}"), Recipe::FinPlate { thickness, gap: 0.01, edge: f64::from(2 * bolt) / 1000.0, bolt: d, hole: f64::from(bolt + 2) / 1000.0, rows })
    };
    let end = |bolt: u32, rows: u32, thickness: f64, margin: f64| {
        let d = f64::from(bolt) / 1000.0;
        steel(&format!("end-plate.m{bolt}-2x{rows}"), Recipe::EndPlate { thickness, margin, bolt: d, hole: f64::from(bolt + 2) / 1000.0, rows, follows_profile: false })
    };
    let mut types = [Recipe::Butt, Recipe::Mitre, Recipe::ButtToProfile].map(|r| steel(r.meeting().expect("a meeting").id(), r)).to_vec();
    // fin plates: M16 on an 8 mm plate, M20 on 10 mm (the kernel's own default is M20 × 3),
    // M24 on 12 mm
    for rows in 2..=4 {
        types.push(fin(16, rows, 0.008));
    }
    for rows in 2..=6 {
        types.push(fin(20, rows, 0.01));
    }
    for rows in 3..=6 {
        types.push(fin(24, rows, 0.012));
    }
    // end plates: two rows of bolts (the kernel's own default is 15 mm with 2 × 2 M20)
    types.extend([end(16, 2, 0.012, 0.07), end(20, 2, 0.015, 0.08), end(20, 3, 0.015, 0.08), end(20, 4, 0.02, 0.08), end(24, 2, 0.02, 0.09), end(24, 3, 0.02, 0.09), end(24, 4, 0.025, 0.09)]);
    // splices: two end plates bolted to each other, as the end plates above
    for (bolt, rows, thickness, margin) in [(20_u32, 2_u32, 0.015, 0.08), (20, 3, 0.015, 0.08), (24, 3, 0.02, 0.09)] {
        let d = f64::from(bolt) / 1000.0;
        types.push(steel(&format!("splice.m{bolt}-2x{rows}"), Recipe::Splice { thickness, margin, bolt: d, hole: f64::from(bolt + 2) / 1000.0, rows }));
    }
    // the kernel's own base plate: 20 mm on 30 mm of grout, four M24 anchors
    types.push(steel("base-plate.m24", Recipe::BasePlate { thickness: 0.02, margin: 0.08, grout: 0.03, bolt: 0.024, hole: 0.03, length: 0.4 }));
    let of = |id: &str, family: Family, between: Between, recipe: Recipe| ConnectionType::new(id, family, between, recipe);
    types.extend([
        of(&format!("timber.{}", Meeting::Butt.id()), Family::Timber, Between::Members, Recipe::Butt),
        of(&format!("timber.{}", Meeting::Mitre.id()), Family::Timber, Between::Members, Recipe::Mitre),
        of(&format!("concrete.{}", Meeting::Butt.id()), Family::Concrete, Between::Members, Recipe::Butt),
        of("services.penetration", Family::Services, Between::Any, Recipe::Cut),
    ]);
    let cut = &mut types.last_mut().expect("the penetration").names;
    *cut = Some(Names::new("Doorvoer", "Penetration", "Durchführung", "Traversée"));
    // made of steps: to use, and to copy for a type of one's own
    types.push(ConnectionType::of_steps("timber.housed", Family::Timber, crate::steps::housed(), Names::new("Ingelaten, 20 mm", "Housed, 20 mm", "Eingelassen, 20 mm", "Entaillé, 20 mm")));
    let bearer = ConnectionType::of_steps("timber.bearer", Family::Timber, crate::steps::on_a_bearer(), Names::new("Op een klos", "On a bearer", "Auf einer Knagge", "Sur tasseau"));
    types.push(ConnectionType { material: Some("timber".into()), ..bearer });
    // the fittings of services, as the kernel makes them with its own defaults
    for (key, role) in [("duct", LinearRole::Duct), ("pipe", LinearRole::Pipe), ("cable-tray", LinearRole::CableTray)] {
        for recipe in [Recipe::Bend { radius: 1.0, role }, Recipe::Tee { length: 0.1, role }, Recipe::Transition { length: 0.3, role }, Recipe::Cap { length: 0.02, role }, Recipe::Coupling { length: 0.1, role }] {
            let meeting = recipe.meeting().expect("a fitting");
            types.push(of(&format!("services.{}.{key}", meeting.id()), Family::Services, Between::Members, recipe));
        }
    }
    // the ways the edges of walls, floors and roofs meet along a line; a bevel at the distance
    // the kernel takes for the elements it is between
    for (key, finish) in [("square", EdgeFinish::Square), ("mitre", EdgeFinish::Mitre), ("bevel", EdgeFinish::Bevel), ("lap", EdgeFinish::Lap)] {
        types.push(of(&format!("planar.{key}"), Family::Planar, Between::Planars, Recipe::LineJoin { finish, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None }));
    }
    types.extend(joints());
    types
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_starter_types_hold_together_under_stable_keys() {
        let types = starter();
        assert_eq!(types.len(), 67);
        assert_eq!(types.iter().filter(|t| t.family == Family::Planar).map(|t| t.id.as_str()).collect::<Vec<_>>(), ["planar.square", "planar.mitre", "planar.bevel", "planar.lap"]);
        let keys: HashSet<&str> = types.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(keys.len(), types.len(), "every key once");
        for t in &types {
            t.check().unwrap_or_else(|e| panic!("{}: {e}", t.id));
            for lang in Lang::ALL {
                assert!(!t.name(lang).trim().is_empty(), "{} {lang:?}", t.id);
            }
            assert_eq!(t.lod(), if t.has_parts() { Lod::L350 } else { Lod::L300 }, "{}", t.id);
            assert_eq!(t.material.is_some(), t.has_parts(), "{}", t.id);
        }
        // the kernel's own defaults are types of the catalogue, by their keys
        let by = |key: &str| types.iter().find(|t| t.id == key).unwrap_or_else(|| panic!("{key}"));
        assert_eq!(by("steel.fin-plate.m20-3").recipe, Recipe::FinPlate { thickness: 0.01, gap: 0.01, edge: 0.04, bolt: 0.02, hole: 0.022, rows: 3 });
        assert_eq!(by("steel.end-plate.m20-2x2").recipe, Recipe::EndPlate { thickness: 0.015, margin: 0.08, bolt: 0.02, hole: 0.022, rows: 2, follows_profile: false });
        // named by rule in four languages, or by names of their own
        let fin = by("steel.fin-plate.m20-3");
        assert_eq!((fin.name(Lang::Nl), fin.name(Lang::En), fin.name(Lang::De), fin.name(Lang::Fr)), ("Lipplaat 10 mm, 3 × M20".into(), "Fin plate 10 mm, 3 × M20".into(), "Fahnenblech 10 mm, 3 × M20".into(), "Gousset 10 mm, 3 × M20".into()));
        assert_eq!(by("steel.end-plate.m24-2x4").name(Lang::Nl), "Kopplaat 25 mm, 2 × 4 M24");
        // a butt that follows the web of an I-section is a steel type of its own, named in every language
        let follow = by("steel.butt-to-profile");
        assert_eq!((follow.recipe, follow.family, follow.between, follow.material.clone()), (Recipe::ButtToProfile, Family::Steel, Between::Members, None));
        assert_eq!((follow.name(Lang::Nl), follow.name(Lang::En)), ("Stomp op profiel".into(), "Butt to profile".into()));
        assert!(follow.recipe.sizes(Lang::En).is_empty() && !follow.recipe.has_parts());
        assert_eq!((by("services.penetration").name(Lang::Nl), by("timber.mitre").name(Lang::En)), ("Doorvoer".into(), "Mitre".into()));
        assert_eq!(fin.recipe.sizes(Lang::En), [("Plate thickness", "10 mm".to_string()), ("Gap to the face", "10 mm".to_string()), ("Edge distance", "40 mm".to_string()), ("Bolts", "3 × M20".to_string()), ("Holes", "22 mm".to_string())]);
        // steel and timber are of the main structure; a penetration takes its elements' code
        assert_eq!((fin.nlsfb().as_deref(), by("services.penetration").nlsfb()), (Some("28"), None));
        for family in Family::ALL {
            assert!(!family.name(Lang::Nl).is_empty() && !family.name(Lang::En).is_empty());
        }
    }

    #[test]
    fn a_joint_is_named_with_the_width_it_leaves_open() {
        // a name of its own does not follow the recipe, so the two are held to each other here
        for t in joints() {
            let Recipe::LineJoin { gap: Some(gap), .. } = t.recipe else { continue };
            let width = format!("{} mm", (gap * 1000.0).round());
            for lang in Lang::ALL {
                assert!(t.name(lang).contains(&width), "{}: {}", t.id, t.name(lang));
            }
        }
        // it is found by what people call it
        let library = crate::Library::starter();
        let hits = |typed: &str, lang| library.connection_types.iter().filter(|t| found(t, typed, lang)).map(|t| t.id.as_str()).collect::<Vec<_>>();
        assert_eq!(hits("dilatatie", Lang::Nl), ["masonry.movement-joint"]);
        assert!(hits("timber frame", Lang::En).contains(&"timber-frame.corner"));
    }

    #[test]
    fn a_connection_is_found_by_its_key_after_a_save_and_a_reload() {
        let mut library = crate::Library::starter();
        // an office's own fin plate beside the catalogue's, with a code and names of its own
        let mut own = ConnectionType::new("office.fin-plate.m20-3-12", Family::Steel, Between::Members, Recipe::FinPlate { thickness: 0.012, gap: 0.015, edge: 0.045, bolt: 0.02, hole: 0.022, rows: 3 });
        own.material = Some("steel".into());
        own.code = Some("28.1".into());
        own.names = Some(Names::new("Lipplaat kantoor", "Office fin plate", "Fahnenblech Büro", "Gousset bureau"));
        library.add_connection_type(own.clone()).unwrap();
        assert_eq!(library.add_connection_type(own.clone()), Err(LibraryError::Duplicate(own.id.clone())), "a key once");
        let mut of_air = own.clone();
        (of_air.id, of_air.material) = ("office.fin-2".into(), Some("no-such-material".into()));
        assert_eq!(library.add_connection_type(of_air), Err(LibraryError::UnknownMaterial("no-such-material".into())));
        let file = crate::ifcx::file(&library, "test", "test", "2026-11-20T00:00:00Z");
        let node = file["data"].as_array().unwrap().iter().find(|n| n["path"] == path("steel.fin-plate.m20-3")).expect("its node, by its key");
        assert_eq!(node["attributes"]["bsi::ifc::prop::Name"], "Fin plate 10 mm, 3 × M20");
        assert_eq!(node["attributes"][CONNECTION_TYPE]["recipe"], json!({"kind": "fin_plate", "thickness": 0.01, "gap": 0.01, "edge": 0.04, "bolt": 0.02, "hole": 0.022, "rows": 3}));
        assert_eq!(node["attributes"]["bsi::ifc::class"]["code"], "IfcElementAssemblyType");
        assert_eq!(node["attributes"][crate::nlsfb::CLASS]["code"], "28");
        // read back: the same types under the same keys, in the same order
        let read = crate::ifcx::read(&file).expect("the library reads");
        assert_eq!(read.connection_types, library.connection_types);
        assert_eq!(read.connection_type("steel.fin-plate.m20-3"), library.connection_type("steel.fin-plate.m20-3"));
        assert_eq!(read.connection_type("office.fin-plate.m20-3-12"), Some(&own));
        assert_eq!(read.connection_types_of(Family::Steel).count(), 27);
        assert!(read.connection_type("steel.fin-plate").is_none());
        assert_eq!([Family::TimberFrame, Family::Masonry, Family::Finish].map(|f| read.connection_types_of(f).count()), [5, 5, 6]);
        // the code's types count it; a library that has a key does not take it again
        assert_eq!(read.coded("28.1", false), ["office.fin-plate.m20-3-12"]);
        let mut other = crate::Library::starter();
        let before = other.connection_types.len();
        other.merge(&read);
        assert_eq!(other.connection_types.len(), before + 1);
    }

    #[test]
    fn a_splice_a_base_plate_and_the_fittings_of_services_are_recipes_too() {
        let types = starter();
        let by = |key: &str| types.iter().find(|t| t.id == key).unwrap_or_else(|| panic!("{key}"));
        // the kernel's own defaults are types of the catalogue, by their keys
        assert_eq!(by("steel.splice.m20-2x2").recipe, Recipe::Splice { thickness: 0.015, margin: 0.08, bolt: 0.02, hole: 0.022, rows: 2 });
        assert_eq!(by("steel.base-plate.m24").recipe, Recipe::BasePlate { thickness: 0.02, margin: 0.08, grout: 0.03, bolt: 0.024, hole: 0.03, length: 0.4 });
        assert_eq!(by("services.bend.duct").recipe, Recipe::Bend { radius: 1.0, role: crate::profile::LinearRole::Duct });
        assert_eq!(by("services.tee.pipe").recipe, Recipe::Tee { length: 0.1, role: crate::profile::LinearRole::Pipe });
        assert_eq!(by("services.transition.cable-tray").recipe, Recipe::Transition { length: 0.3, role: crate::profile::LinearRole::CableTray });
        // named by rule in four languages; a steel one has parts, a fitting has none of steel
        let splice = by("steel.splice.m20-2x2");
        assert_eq!((splice.name(Lang::Nl), splice.name(Lang::En)), ("Lasplaat 15 mm, 2 × 2 M20".into(), "Splice 15 mm, 2 × 2 M20".into()));
        assert_eq!(by("steel.base-plate.m24").name(Lang::En), "Base plate 20 mm, 4 × M24");
        assert_eq!((by("services.bend.duct").name(Lang::Nl), by("services.bend.duct").name(Lang::En)), ("Bocht kanaal, R 1,0 × profiel".into(), "Duct bend, R 1.0 × profile".into()));
        assert_eq!(by("services.tee.pipe").name(Lang::En), "Pipe tee, branch 100 mm");
        assert_eq!(by("services.transition.duct").name(Lang::De), "Kanal-Übergang, 300 mm");
        assert_eq!((by("services.cap.pipe").name(Lang::Nl), by("services.cap.pipe").name(Lang::En)), ("Eindkap leiding, 20 mm".into(), "Pipe cap, 20 mm".into()));
        assert_eq!((by("services.coupling.pipe").name(Lang::Nl), by("services.coupling.cable-tray").name(Lang::En)), ("Koppeling leiding, 100 mm".into(), "Cable tray coupling, 100 mm".into()));
        for t in [splice, by("steel.base-plate.m24"), by("services.coupling.duct"), by("services.bend.pipe"), by("services.tee.duct"), by("services.transition.pipe")] {
            assert!(t.check().is_ok(), "{}", t.id);
            for lang in Lang::ALL {
                assert!(!t.name(lang).trim().is_empty(), "{} {lang:?}", t.id);
            }
        }
        assert_eq!((splice.family, splice.between, splice.material.as_deref()), (Family::Steel, Between::Members, Some("steel")));
        assert_eq!((by("services.bend.duct").family, by("services.bend.duct").material.clone()), (Family::Services, None));
        assert!(splice.recipe.has_parts() && by("steel.base-plate.m24").recipe.has_parts() && !by("services.bend.duct").recipe.has_parts());
        // what is no fitting or plate is refused
        assert!(Recipe::Bend { radius: 0.4, role: crate::profile::LinearRole::Pipe }.check().is_err(), "a bend sharper than a sharp corner");
        assert!(Recipe::Bend { radius: 1.0, role: crate::profile::LinearRole::Beam }.check().is_err(), "a fitting of a member");
        assert!(Recipe::Tee { length: 0.0, role: crate::profile::LinearRole::Duct }.check().is_err());
        assert!(Recipe::Transition { length: f64::NAN, role: crate::profile::LinearRole::Duct }.check().is_err());
        assert!(Recipe::Coupling { length: 0.0, role: crate::profile::LinearRole::Pipe }.check().is_err());
        assert!(Recipe::BasePlate { thickness: 0.02, margin: 0.08, grout: 0.0, bolt: 0.024, hole: 0.03, length: 0.4 }.check().is_err(), "no grout");
        assert!(Recipe::BasePlate { thickness: 0.02, margin: 0.08, grout: 0.03, bolt: 0.024, hole: 0.03, length: 0.0 }.check().is_err(), "anchors that reach nowhere");
        // in a file as its kind, and read back the same
        let value = serde_json::to_value(by("services.tee.pipe").recipe).unwrap();
        assert_eq!(value, json!({"kind": "tee", "length": 0.1, "role": "pipe"}));
        assert_eq!(serde_json::from_value::<Recipe>(value).unwrap(), by("services.tee.pipe").recipe);
        let library = crate::Library::starter();
        let file = crate::ifcx::file(&library, "test", "test", "2026-12-03T00:00:00Z");
        assert_eq!(crate::ifcx::read(&file).unwrap().connection_types, library.connection_types);
    }

    #[test]
    fn a_fitting_may_have_a_loss_factor_and_an_article_number_and_a_file_without_them_reads() {
        let mut library = crate::Library::starter();
        // the catalogue says neither: they are its maker's to say
        assert!(library.connection_types.iter().all(|t| t.loss_factor.is_none() && t.article.is_none()));
        let written = |library: &crate::Library| {
            let file = crate::ifcx::file(library, "test", "test", "2026-12-28T00:00:00Z");
            let node = file["data"].as_array().unwrap().iter().find(|n| n["path"] == path("services.bend.duct")).unwrap()["attributes"][CONNECTION_TYPE].clone();
            (node, crate::ifcx::read(&file).unwrap())
        };
        // one that says neither is written as before they were there
        let (plain, read) = written(&library);
        assert!(plain.get("loss_factor").is_none() && plain.get("article").is_none(), "{plain}");
        assert_eq!(read.connection_types, library.connection_types);
        let at = library.connection_types.iter().position(|t| t.id == "services.bend.duct").unwrap();
        (library.connection_types[at].loss_factor, library.connection_types[at].article) = (Some(0.35), Some("B-300".into()));
        assert!(library.connection_types[at].check().is_ok());
        let (said, read) = written(&library);
        assert_eq!((&said["loss_factor"], &said["article"]), (&json!(0.35), &json!("B-300")));
        assert_eq!(read.connection_types, library.connection_types);
        // not of a butt; a cap has a number and no factor; and what is no factor is none
        let with = |id: &str, factor: Option<f64>, article: Option<&str>| {
            let t = library.connection_type(id).unwrap().clone();
            ConnectionType { loss_factor: factor, article: article.map(String::from), ..t }.check()
        };
        assert!(with("steel.butt", Some(0.3), None).is_err() && with("steel.butt", None, Some("X")).is_err());
        assert!(with("services.cap.duct", None, Some("K-300")).is_ok() && with("services.cap.duct", Some(0.3), None).is_err());
        assert!(with("services.tee.duct", Some(0.0), None).is_ok());
        for none in [-0.1, f64::NAN, f64::INFINITY] {
            assert!(with("services.tee.duct", Some(none), None).is_err(), "{none}");
        }
        assert!(with("services.tee.duct", None, Some(" ")).is_err());
    }

    #[test]
    fn what_is_no_connection_is_refused() {
        let good = (0.01, 0.01, 0.04, 0.02, 0.022, 3);
        let fin = |(thickness, gap, edge, bolt, hole, rows): (f64, f64, f64, f64, f64, u32)| ConnectionType::new("steel.fin", Family::Steel, Between::Members, Recipe::FinPlate { thickness, gap, edge, bolt, hole, rows }).check();
        assert!(fin(good).is_ok());
        assert!(fin((0.0, good.1, good.2, good.3, good.4, good.5)).is_err(), "no plate");
        assert!(fin((good.0, good.1, good.2, good.3, 0.018, good.5)).is_err(), "a hole smaller than its bolt");
        assert!(fin((good.0, good.1, good.2, good.3, good.4, 0)).is_err(), "no bolts");
        assert!(fin((good.0, good.1, 0.01, good.3, good.4, good.5)).is_err(), "an edge that holds no hole");
        assert!(fin((good.0, f64::NAN, good.2, good.3, good.4, good.5)).is_err());
        let mut spaced = ConnectionType::new("steel butt", Family::Steel, Between::Members, Recipe::Butt);
        assert!(spaced.check().is_err(), "a key has no spaces");
        spaced.id = "steel.butt-2".into();
        spaced.code = Some("wand".into());
        assert_eq!(spaced.check(), Err(LibraryError::BadCode("wand".into())));
        spaced.code = Some("28.1".into());
        spaced.names = Some(Names::new("stomp", "butt", "", "bout"));
        assert!(spaced.check().is_err(), "a name in every language");
    }
    #[test]
    fn a_picker_lists_favourites_first_then_the_last_used_and_finds_by_words() {
        let mut library = crate::Library::starter();
        let ids: Vec<String> = library.connection_types.iter().map(|t| t.id.clone()).collect();
        assert!(ids.len() >= 4);
        let order = |library: &crate::Library, recent: &[String]| pick_order(library.connection_types.iter(), recent).into_iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        assert_eq!(order(&library, &[]), ids, "as the library has them");
        // the last used first, the latest before the one before
        let recent = vec![ids[3].clone(), ids[1].clone()];
        assert_eq!(order(&library, &recent)[..3], [ids[3].clone(), ids[1].clone(), ids[0].clone()]);
        // a favourite before those
        library.connection_types[2].favourite = true;
        assert_eq!(order(&library, &recent)[..3], [ids[2].clone(), ids[3].clone(), ids[1].clone()]);
        // kept in a file; one that is none writes nothing
        let file = crate::ifcx::file(&library, "test", "test", "2026-11-23T00:00:00Z");
        let read = crate::ifcx::read(&file).unwrap();
        assert_eq!(read.connection_types.iter().filter(|t| t.favourite).map(|t| t.id.clone()).collect::<Vec<_>>(), [ids[2].clone()]);
        assert!(serde_json::to_value(&library.connection_types[0]).unwrap().get("favourite").is_none());
        // found by words of its name, its key or its family
        let fin = library.connection_type("steel.fin-plate.m20-3").unwrap();
        assert!(found(fin, "", Lang::En) && found(fin, "FIN m20", Lang::En) && found(fin, "steel plate", Lang::En) && found(fin, "staal", Lang::Nl));
        assert!(!found(fin, "end plate", Lang::En) && !found(fin, "timber", Lang::En));
    }

    #[test]
    fn a_line_join_says_how_one_goes_into_the_other_and_what_lies_along_their_edge() {
        let square = |gap, rebate, core, post| Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap, rebate, core, wrapped: false, post };
        let of = |recipe| ConnectionType::new("project.join", Family::Planar, Between::Planars, recipe);
        let deep = of(square(None, Some(0.05), false, None));
        assert!(deep.check().is_ok());
        assert_eq!((deep.name(Lang::Nl), deep.name(Lang::En)), ("Lijnaansluiting, stomp, ingelaten 50 mm".into(), "Line join, square, let in 50 mm".into()));
        let core = of(square(None, None, true, Some([0.1, 0.12])));
        assert!(core.check().is_ok());
        assert_eq!(core.name(Lang::En), "Line join, square, core to core, edge profile 100 × 120 mm");
        assert_eq!(core.recipe.sizes(Lang::En)[1..], [("How far it goes in", "Core to core".to_string()), ("Profile along the edge", "100 × 120 mm".to_string())]);
        // read as it was written, and one that says nothing of it writes nothing of it
        let written = serde_json::to_value(core.recipe).unwrap();
        assert_eq!(written, json!({"kind": "line_join", "finish": "square", "core": true, "post": [0.1, 0.12]}));
        assert_eq!(serde_json::from_value::<Recipe>(written).unwrap(), core.recipe);
        // one way in at a time, with a square end
        for bad in [square(Some(0.01), Some(0.05), false, None), square(None, Some(0.05), true, None), square(None, Some(0.0), false, None), square(None, None, false, Some([0.1, 0.0]))] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
        assert!(Recipe::LineJoin { finish: EdgeFinish::Mitre, bevel: None, gap: None, rebate: None, core: true, wrapped: false, post: None }.check().is_err());
    }

    #[test]
    fn a_line_join_of_planar_elements_is_named_by_its_finish_and_kept_as_it_is() {
        let mitre = ConnectionType::new("planar.mitre", Family::Planar, Between::Planars, Recipe::LineJoin { finish: EdgeFinish::Mitre, bevel: None, gap: None, rebate: None, core: false, wrapped: false, post: None });
        assert!(mitre.check().is_ok());
        assert_eq!((mitre.name(Lang::Nl), mitre.name(Lang::En), mitre.name(Lang::De), mitre.name(Lang::Fr)), ("Lijnaansluiting, verstek".into(), "Line join, mitred".into(), "Linienanschluss, gehrt".into(), "Jonction linéaire, à onglet".into()));
        assert_eq!(mitre.recipe.sizes(Lang::En), [("Finish", "mitred".to_string())]);
        assert!(!mitre.recipe.has_parts() && mitre.lod() == Lod::L300);
        // a bevel at a distance of its own: named and told with it, written with it; one of
        // nothing is no bevel
        let bevel = ConnectionType::new("planar.bevel-50", Family::Planar, Between::Planars, Recipe::LineJoin { finish: EdgeFinish::Bevel, bevel: Some(0.05), gap: None, rebate: None, core: false, wrapped: false, post: None });
        assert!(bevel.check().is_ok());
        assert_eq!((bevel.name(Lang::Nl), bevel.name(Lang::En)), ("Lijnaansluiting, afgeschuind 50 mm".into(), "Line join, bevelled 50 mm".into()));
        assert_eq!(bevel.recipe.sizes(Lang::En), [("Finish", "bevelled".to_string()), ("Bevel", "50 mm".to_string())]);
        assert_eq!(serde_json::to_value(bevel.recipe).unwrap(), json!({"kind": "line_join", "finish": "bevel", "bevel": 0.05}));
        assert!(Recipe::LineJoin { finish: EdgeFinish::Bevel, bevel: Some(0.0), gap: None, rebate: None, core: false, wrapped: false, post: None }.check().is_err());
        // one that keeps its elements apart says how far, and is read as it was written
        let apart = ConnectionType::new("planar.gap-10", Family::Planar, Between::Planars, Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: Some(0.01), rebate: None, core: false, wrapped: false, post: None });
        assert_eq!(apart.check(), Ok(()));
        assert!(apart.name(Lang::En).ends_with("square, gap 10 mm") && apart.name(Lang::Nl).ends_with("tussenruimte 10 mm"), "{}", apart.name(Lang::En));
        assert_eq!(serde_json::from_value::<ConnectionType>(serde_json::to_value(&apart).unwrap()).unwrap(), apart);
        assert!(!serde_json::to_string(&mitre).unwrap().contains("gap"));
        for gap in [0.0, -0.01, 0.3, f64::NAN] {
            assert!(Recipe::LineJoin { finish: EdgeFinish::Square, bevel: None, gap: Some(gap), rebate: None, core: false, wrapped: false, post: None }.check().is_err(), "{gap}");
        }
        // in a file as its kind and its finish, and read back the same
        let value = serde_json::to_value(mitre.recipe).unwrap();
        assert_eq!(value, json!({"kind": "line_join", "finish": "mitre"}));
        assert_eq!(serde_json::from_value::<Recipe>(value).unwrap(), mitre.recipe);
    }

    #[test]
    fn an_end_plate_on_the_web_is_named_so_and_an_old_one_reads_as_on_the_face() {
        // written before it could follow the profile: it reads as on the outermost face, and
        // writes as it was
        let old = json!({"kind": "end_plate", "thickness": 0.015, "margin": 0.08, "bolt": 0.02, "hole": 0.022, "rows": 2});
        let read: Recipe = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(read, Recipe::EndPlate { thickness: 0.015, margin: 0.08, bolt: 0.02, hole: 0.022, rows: 2, follows_profile: false });
        assert_eq!(serde_json::to_value(read).unwrap(), old);
        // on the web: so named in every language, and told among its sizes
        let web = ConnectionType::new("steel.end-plate.web", Family::Steel, Between::Members, Recipe::EndPlate { thickness: 0.015, margin: 0.08, bolt: 0.02, hole: 0.022, rows: 2, follows_profile: true });
        assert!(web.check().is_ok());
        assert_eq!(
            (web.name(Lang::Nl), web.name(Lang::En), web.name(Lang::De), web.name(Lang::Fr)),
            ("Kopplaat 15 mm, 2 × 2 M20, op het lijf".into(), "End plate 15 mm, 2 × 2 M20, to the web".into(), "Stirnplatte 15 mm, 2 × 2 M20, am Steg".into(), "Platine d'about 15 mm, 2 × 2 M20, sur l'âme".into())
        );
        assert_eq!(web.recipe.sizes(Lang::En).last(), Some(&("Placed", "against the web".to_string())));
        let value = serde_json::to_value(web.recipe).unwrap();
        assert_eq!(value["follows_profile"], json!(true));
        assert_eq!(serde_json::from_value::<Recipe>(value).unwrap(), web.recipe);
    }
}
