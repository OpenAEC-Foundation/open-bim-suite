//! What each member of a connector does in it ([`Role`]), and which elements a connector is made
//! for ([`Joint::suits`]): how many, of what material, how they lie, at which angle and of which
//! profile. Both follow from its form and its place, so a line of the catalogue says them by
//! itself. Whether the sizes fit is for the kernel, which makes it.

use super::*;

words! {
    /// What a member does in a connection.
    Role {
        RunsThrough "runs_through" "Loopt door" "Runs through",
        Stops "stops" "Stopt" "Stops",
        Carries "carries" "Draagt" "Carries",
        Carried "carried" "Rust erop" "Rests on it",
    }
}

words! {
    /// Why a connector is not for the elements picked.
    Misfit {
        Count "count" "vraagt meer elementen" "asks for more elements",
        Material "material" "voor een ander materiaal" "for another material",
        Member "member" "vraagt een staaf" "asks for a member",
        Upright "upright" "vraagt een staande staaf" "asks for an upright member",
        Lying "lying" "vraagt een liggende staaf" "asks for a lying member",
        InLine "in_line" "vraagt staven in elkaars verlengde" "asks for members in one line",
        Angle "angle" "vraagt staven onder een hoek" "asks for members at an angle",
        Slant "slant" "vraagt een schuine staaf" "asks for a member at a slant",
        Plane "plane" "vraagt staven in één vlak" "asks for members in one plane",
        Floor "floor" "vraagt een vloer" "asks for a floor",
        Laid "laid" "vraagt een vloer van platen" "asks for a floor made of slabs",
        Support "support" "vraagt een wand of balk" "asks for a wall or a beam",
        Web "web" "vraagt een profiel met een lijf" "asks for a section with a web",
        FlangeSide "flange_side" "vraagt een ligger op de flens van de kolom" "asks for a beam on the flange of the column",
        WebSide "web_side" "vraagt een ligger op het lijf van de kolom" "asks for a beam on the web of the column",
        Round "round" "vraagt een ronde buis" "asks for a round tube",
        Hollow "hollow" "vraagt een buis of koker" "asks for a hollow section",
    }
}

/// How far two members in one line may turn from each other (radians), and how far two beams that
/// rest on each other's end may.
const IN_LINE: f64 = 0.002;
const ON_EACH_OTHER: f64 = 0.262;
/// From where on two members stand at an angle, and between which angles one is at a slant.
const ANGLE: f64 = 0.05;
const SLANT: std::ops::RangeInclusive<f64> = 0.17..=1.4;
/// How far a member may lie out of the plane of the others.
const PLANE: f64 = 0.03;
/// From how steep on a member stands upright: the sine of 60 degrees.
const UPRIGHT: f64 = 0.866;
/// A beam lies on the flange of a column from where it comes within 60 degrees of the way the web
/// runs, and on the web from 30 degrees off that way: between the two it may be either.
const ON_FLANGE: f64 = 0.5;
const ON_WEB: f64 = 0.866;
/// Of so many directions the angles are compared.
const DIRECTIONS: usize = 48;

/// The section of a member, as far as a connector asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// With a web and flanges: an I, an H, a channel or a T.
    Web,
    RoundTube,
    Tube,
    Other,
    /// Drawn as an outline: it may be any.
    Unknown,
}

/// The elements a connector is to be made of, summed up for [`Joint::suits`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Picked {
    pub count: usize,
    /// Slabs and floors, those of them made of slabs laid side by side, and walls.
    pub floors: usize,
    pub laid: usize,
    pub walls: usize,
    /// The materials of the members; empty where one is not known.
    pub of: Vec<Material>,
    upright: usize,
    lying: usize,
    sections: Vec<(bool, Section)>,
    directions: Vec<glam::DVec3>,
    in_line: Option<f64>,
    /// Which way the webs of the upright members with one run in plan ([`Picked::web`]).
    webs: Vec<glam::DVec2>,
}

impl Picked {
    /// Adds a member that runs along `axis`.
    pub fn member(&mut self, axis: glam::DVec3, section: Section) {
        let axis = axis.normalize_or_zero();
        let upright = axis.z.abs() > UPRIGHT;
        self.count += 1;
        *(if upright { &mut self.upright } else { &mut self.lying }) += 1;
        if !self.sections.contains(&(upright, section)) {
            self.sections.push((upright, section));
        }
        let turned = self.directions.iter().map(|d| turn(*d, axis)).fold(f64::INFINITY, f64::min);
        if turned.is_finite() {
            self.in_line = Some(self.in_line.map_or(turned, |t| t.min(turned)));
        }
        if turned > 1e-6 && self.directions.len() < DIRECTIONS {
            self.directions.push(axis);
        }
    }

    /// Says that the web of one of its upright members runs along `depth`, from flange to flange.
    pub fn web(&mut self, depth: glam::DVec3) {
        let depth = depth.truncate().normalize_or_zero();
        if depth != glam::DVec2::ZERO && !self.webs.iter().any(|w| w.perp_dot(depth).abs() < 1e-6) {
            self.webs.push(depth);
        }
    }

    /// Whether a lying member comes at an upright one the way that `is` of how much it runs along
    /// its web: 1 onto the flange, 0 onto the web. Where the uprights are not all said to have one
    /// it may.
    fn at_column(&self, is: impl Fn(f64) -> bool) -> bool {
        self.webs.is_empty()
            || self.sections.iter().any(|(stands, s)| *stands && *s != Section::Web)
            || self.directions.iter().filter(|d| d.z.abs() <= UPRIGHT).any(|d| self.webs.iter().any(|w| is(w.dot(d.truncate().normalize_or_zero()).abs())))
    }

    /// Whether two of them turn from each other by an angle that `is`.
    fn at(&self, is: impl Fn(f64) -> bool) -> bool {
        self.directions.iter().enumerate().any(|(k, a)| self.directions[..k].iter().any(|b| is(turn(*a, *b))))
    }

    fn in_plane(&self) -> bool {
        let Some(first) = self.directions.first() else { return true };
        let normal = self.directions.iter().map(|d| first.cross(*d)).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap_or_default().normalize_or_zero();
        self.directions.iter().all(|d| d.dot(normal).abs() <= PLANE)
    }

    /// Whether one of them (one that stands, for `upright`) has a section that `is`, or may have.
    fn section(&self, upright: bool, is: impl Fn(Section) -> bool) -> bool {
        self.sections.iter().any(|(stands, s)| (*stands || !upright) && (*s == Section::Unknown || is(*s)))
    }
}

/// The angle between two axes, whichever way each runs: 0 to 90 degrees, in radians.
fn turn(a: glam::DVec3, b: glam::DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b).abs())
}

impl Joint {
    /// What member `k` (the first is 0) does in it; none in a connector of one element.
    pub fn role(&self, k: usize) -> Option<Role> {
        if self.members == 1 {
            return None;
        }
        let first = k == 0;
        let of = |a: Role, b: Role| Some(if first { a } else { b });
        match self.place {
            // of two halved beams the first lies under the second, unless it is turned round
            Place::Line if self.form == Form::Lap && self.of == Material::Precast => Some(if first == self.on(Param::Flip) { Role::Carried } else { Role::Carries }),
            Place::Line | Place::Seam | Place::End => Some(Role::Stops),
            Place::Truss if self.form == Form::Node => Some(Role::Stops),
            Place::Base | Place::Top | Place::Bearing | Place::Stack => of(Role::Carries, Role::Carried),
            _ if matches!(self.form, Form::Seat | Form::Corbel | Form::Hanger | Form::Birdsmouth) => of(Role::Carries, Role::Carried),
            Place::ColumnFlange | Place::ColumnWeb | Place::BeamToBeam | Place::Knee | Place::Brace | Place::Truss => of(Role::RunsThrough, Role::Stops),
        }
    }

    /// Whether it is for the elements `picked`, or for some of them where there are more than it
    /// joins: else the first thing it asks for that they do not have.
    pub fn suits(&self, picked: &Picked) -> Result<(), Misfit> {
        let ask = |has: bool, why: Misfit| if has { Ok(()) } else { Err(why) };
        let n = usize::from(self.members);
        ask(picked.count >= if self.form == Form::Infill { 2 } else { n }, Misfit::Count)?;
        ask(picked.of.is_empty() || picked.of.contains(&self.of), Misfit::Material)?;
        let (upright, lying) = (picked.upright, picked.lying);
        match self.place {
            Place::End => ask(upright + lying > 0, Misfit::Member)?,
            Place::ColumnFlange | Place::ColumnWeb | Place::Knee => {
                ask(upright > 0, Misfit::Upright)?;
                ask(lying > 0, Misfit::Lying)?;
            }
            Place::BeamToBeam => {
                ask(lying > 1, Misfit::Lying)?;
                ask(picked.at(|t| t > ANGLE), Misfit::Angle)?;
            }
            Place::Line => {
                let most = if self.form == Form::Lap && self.of == Material::Precast { ON_EACH_OTHER } else { IN_LINE };
                ask(picked.in_line.is_some_and(|t| t <= most), Misfit::InLine)?;
            }
            Place::Brace => ask(picked.at(|t| SLANT.contains(&t)), Misfit::Slant)?,
            Place::Truss => {
                ask(upright + lying >= n, Misfit::Member)?;
                ask(picked.at(|t| t > ANGLE), Misfit::Angle)?;
                ask(picked.in_plane(), Misfit::Plane)?;
            }
            Place::Base => ask(upright > 0, Misfit::Upright)?,
            Place::Top => {
                ask(upright > 0, Misfit::Upright)?;
                ask(lying + 1 >= n, Misfit::Lying)?;
            }
            Place::Seam if n == 1 => ask(picked.laid > 0, Misfit::Laid)?,
            Place::Seam if matches!(self.form, Form::WallSeam | Form::WeldPlates) => ask(picked.walls + lying + picked.floors > 1, Misfit::Support)?,
            Place::Seam => ask(picked.floors > 0, Misfit::Floor)?,
            Place::Bearing if n == 1 => ask(picked.laid > 0, Misfit::Laid)?,
            Place::Bearing => {
                ask(picked.floors >= if self.form == Form::Infill { 1 } else { n - 1 }, Misfit::Floor)?;
                ask(picked.walls + lying > 0, Misfit::Support)?;
            }
            Place::Stack => {
                ask(picked.walls + lying > 1, Misfit::Support)?;
                ask(picked.floors + 2 >= n, Misfit::Floor)?;
            }
        }
        // the profile it is shaped for
        if self.of == Material::Steel {
            ask(self.place != Place::ColumnWeb || picked.section(true, |s| s == Section::Web), Misfit::Web)?;
            ask(self.place != Place::ColumnFlange || picked.at_column(|along| along >= ON_FLANGE), Misfit::FlangeSide)?;
            ask(self.place != Place::ColumnWeb || picked.at_column(|along| along <= ON_WEB), Misfit::WebSide)?;
            ask(!self.on(Param::Round) || picked.section(false, |s| s == Section::RoundTube), Misfit::Round)?;
            ask(!self.on(Param::Slotted) || picked.section(false, |s| matches!(s, Section::RoundTube | Section::Tube)), Misfit::Hollow)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn of(members: &[(DVec3, Section)]) -> Picked {
        let mut picked = Picked::default();
        members.iter().for_each(|(axis, section)| picked.member(*axis, *section));
        picked
    }

    fn suits(key: &str, picked: &Picked) -> Result<(), Misfit> {
        entry(key).unwrap().joint.suits(picked)
    }

    #[test]
    fn a_connector_says_which_members_it_is_for_by_number_material_angle_and_profile() {
        let (post, beam) = ((DVec3::Z, Section::Web), (DVec3::X, Section::Web));
        let slope = |degrees: f64| (DVec3::new(degrees.to_radians().cos(), 0.0, degrees.to_radians().sin()), Section::Web);
        let frame = of(&[post, beam]);
        assert_eq!(suits("steel.end-plate.flush", &frame), Ok(()));
        assert_eq!(suits("steel.beam.fin", &frame), Err(Misfit::Lying));
        assert_eq!(suits("steel.splice.flush", &frame), Err(Misfit::InLine));
        assert_eq!(suits("steel.gusset.single", &frame), Err(Misfit::Slant));
        assert_eq!(suits("steel.three.end-plate", &frame), Err(Misfit::Count));
        assert_eq!(suits("precast.hammer.two", &frame), Err(Misfit::Floor));
        // a rafter lies too, a brace is at a slant, and a plate on the head takes the beam
        assert_eq!(suits("steel.end-plate.flush", &of(&[post, slope(30.0)])), Ok(()));
        assert_eq!(suits("steel.gusset.single", &of(&[post, slope(45.0)])), Ok(()));
        assert_eq!(suits("steel.head.one", &frame), Ok(()));
        // two beams: square to each other, in one line, and 10 degrees apart
        let (square, line, bent) = (of(&[beam, (DVec3::Y, Section::Web)]), of(&[beam, (-DVec3::X, Section::Web)]), of(&[beam, slope(10.0)]));
        assert_eq!(suits("steel.beam.fin", &square), Ok(()));
        assert_eq!(suits("steel.end-plate.flush", &square), Err(Misfit::Upright));
        assert_eq!((suits("steel.beam.fin", &line), suits("steel.splice.flush", &line)), (Err(Misfit::Angle), Ok(())));
        assert_eq!((suits("steel.splice.flush", &bent), suits("precast.lap.beams", &bent)), (Err(Misfit::InLine), Ok(())));
        // what is made for a web or a tube
        let tube = of(&[(DVec3::Z, Section::RoundTube), beam]);
        assert_eq!((suits("steel.web.fin", &frame), suits("steel.web.fin", &tube)), (Ok(()), Err(Misfit::Web)));
        assert_eq!((suits("steel.cap.round", &of(&[beam])), suits("steel.cap.round", &tube)), (Err(Misfit::Round), Ok(())));
        assert_eq!(suits("steel.web.fin", &of(&[(DVec3::Z, Section::Unknown), beam])), Ok(()), "an outline may be any profile");
        // the side of the column the beam comes at, where it is said how its web runs
        let turned = |web: DVec3| {
            let mut picked = frame.clone();
            picked.web(web);
            picked
        };
        let (flange, web, skew) = (turned(DVec3::X), turned(DVec3::Y), turned(DVec3::new(1.0, 1.0, 0.0)));
        assert_eq!((suits("steel.end-plate.flush", &flange), suits("steel.web.fin", &flange)), (Ok(()), Err(Misfit::WebSide)));
        assert_eq!((suits("steel.end-plate.flush", &web), suits("steel.web.fin", &web)), (Err(Misfit::FlangeSide), Ok(())));
        assert_eq!((suits("steel.end-plate.flush", &skew), suits("steel.web.fin", &skew)), (Ok(()), Ok(())));
        // of another material, and of one not known
        let timber = Picked { of: vec![Material::Timber], ..frame.clone() };
        assert_eq!((suits("steel.end-plate.flush", &timber), suits("timber.bracket.post", &timber)), (Err(Misfit::Material), Ok(())));
        assert_eq!(suits("timber.bracket.post", &frame), Ok(()));
        // a node takes members in one plane
        let node = |last: DVec3| of(&[beam, slope(45.0), (DVec3::Z, Section::Web), (last, Section::Web)]);
        assert_eq!(suits("steel.four.node", &node(DVec3::new(1.0, 0.0, -1.0))), Ok(()));
        assert_eq!(suits("steel.four.node", &node(DVec3::Y)), Err(Misfit::Plane));
        // of more elements than it joins some have to do
        assert_eq!(suits("steel.splice.flush", &of(&[post, post, beam])), Ok(()));
    }

    #[test]
    fn every_member_of_a_connector_has_a_role_and_one_of_a_single_member_has_none() {
        let roles = |key: &str| (0..usize::from(entry(key).unwrap().joint.members)).map(|k| entry(key).unwrap().joint.role(k)).collect::<Vec<_>>();
        assert_eq!(roles("steel.cap.flush"), [None]);
        assert_eq!(roles("steel.three.end-plate"), [Some(Role::RunsThrough), Some(Role::Stops), Some(Role::Stops)]);
        assert_eq!(roles("steel.seat.plain"), [Some(Role::Carries), Some(Role::Carried)]);
        assert_eq!(roles("steel.foot.host"), [Some(Role::Carries), Some(Role::Carried)]);
        assert_eq!(roles("steel.splice.flush"), [Some(Role::Stops); 2]);
        assert_eq!(roles("precast.lap.beams"), [Some(Role::Carries), Some(Role::Carried)]);
        let turned = entry("precast.lap.beams").unwrap().joint.with(Param::Flip, 1.0);
        assert_eq!([turned.role(0), turned.role(1)], [Some(Role::Carried), Some(Role::Carries)]);
        for e in catalogue().iter().filter(|e| e.joint.members > 1) {
            assert!((0..usize::from(e.joint.members)).all(|k| e.joint.role(k).is_some()), "{}", e.key);
        }
    }
}
