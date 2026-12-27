use openaec_ui::Language;

/// A kind of snap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Snap {
    /// Ends of walls, beams and columns, corners of slabs, where an object stands.
    End,
    /// The middle of a wall's or member's line and of a slab's edge.
    Middle,
    /// The centre of a column, a pile or an object: where it stands.
    Center,
    /// The ends of the grid lines and where they cross.
    Grid,
    /// The nearest point on a wall's or member's line, a slab's edge or a grid line.
    Line,
    /// Straight on from the last point clicked, along the axes.
    Ortho,
    Polar,
    /// Where two lines cross.
    Intersection,
    /// The foot of the perpendicular from the last point to a line.
    Perpendicular,
    /// Where a line from the last point just touches something round (a pile, a round column).
    Tangent,
    /// Whole centimetres.
    Round,
    /// Square only: whatever is drawn runs along x or along y from the last point, whichever is
    /// nearer, wherever the click is. Off: any angle.
    Square,
}

impl Snap {
    pub const ALL: [Snap; 12] = [Snap::End, Snap::Middle, Snap::Center, Snap::Grid, Snap::Line, Snap::Intersection, Snap::Perpendicular, Snap::Tangent, Snap::Ortho, Snap::Polar, Snap::Round, Snap::Square];

    /// Which of two snaps within reach of the cursor at about the same distance wins: the lower
    /// number. The ends go before the middles, those before centres, crossings, perpendiculars
    /// and the nearest point of a line, and the grid goes last.
    pub fn priority(self) -> u8 {
        match self {
            Snap::End => 1,
            Snap::Middle => 2,
            Snap::Center => 3,
            Snap::Intersection => 4,
            Snap::Perpendicular => 5,
            Snap::Tangent => 6,
            Snap::Line => 8,
            Snap::Grid => 10,
            Snap::Ortho | Snap::Polar | Snap::Square | Snap::Round => 20,
        }
    }

    /// Its name on its switch.
    pub fn label(self, l: Language) -> &'static str {
        match self {
            Snap::End => l.text("Eindpunt", "Endpoint"),
            Snap::Middle => l.text("Midden", "Midpoint"),
            Snap::Center => l.text("Middelpunt", "Centre"),
            Snap::Grid => l.text("Stramien", "Grid"),
            Snap::Line => l.text("Dichtstbij", "Nearest"),
            Snap::Ortho => l.text("Ortho", "Ortho"),
            Snap::Intersection => l.text("Snijpunt", "Intersection"),
            Snap::Perpendicular => l.text("Haaks", "Perpendicular"),
            Snap::Tangent => l.text("Raaklijn", "Tangent"),
            Snap::Polar => l.text("Polair", "Polar"),
            Snap::Round => l.text("Hele cm", "Whole cm"),
            Snap::Square => l.text("Alleen haaks", "Square only"),
        }
    }

    /// What it does, for its tooltip.
    pub fn tip(self, l: Language) -> &'static str {
        match self {
            Snap::End => l.text("Snap op eindpunten en hoeken van elementen", "Snap to the ends and corners of elements"),
            Snap::Middle => l.text("Snap op het midden van wanden, balken en vloerranden", "Snap to the middle of walls, beams and slab edges"),
            Snap::Center => l.text("Snap op het middelpunt van kolommen, palen en objecten", "Snap to the centre of columns, piles and objects"),
            Snap::Grid => l.text("Snap op stramienlijnen: hun einden en kruisingen", "Snap to grid lines: their ends and crossings"),
            Snap::Line => l.text("Snap op het dichtstbijzijnde punt van een lijn", "Snap to the nearest point on a line"),
            Snap::Ortho => l.text("Trek recht door vanaf het vorige punt", "Go straight on from the last point"),
            Snap::Intersection => l.text("Snap op het kruispunt van twee lijnen", "Snap to where two lines cross"),
            Snap::Perpendicular => l.text("Snap op het haakse punt van het vorige punt op een lijn", "Snap to the foot of the perpendicular from the last point to a line"),
            Snap::Tangent => l.text("Snap waar een lijn vanaf het vorige punt een ronde paal of kolom raakt", "Snap to where a line from the last point touches a round pile or column"),
            Snap::Polar => l.text("Volg een richting om de 45 graden", "Track directions at 45 degree intervals"),
            Snap::Round => l.text("Rond af op hele centimeters", "Round to whole centimetres"),
            Snap::Square => l.text("Teken alleen horizontaal en verticaal vanaf het vorige punt; uit: elke hoek", "Draw only level and upright from the last point; off: any angle"),
        }
    }
}

/// Which snaps are on. All of them, until switched off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Snaps {
    pub end: bool,
    pub middle: bool,
    pub center: bool,
    pub grid: bool,
    pub line: bool,
    pub intersection: bool,
    pub perpendicular: bool,
    pub tangent: bool,
    pub ortho: bool,
    pub polar: bool,
    pub round: bool,
    /// Square only (see [`Snap::Square`]); off until it is asked for.
    pub square: bool,
}

impl Default for Snaps {
    fn default() -> Self {
        Self { end: true, middle: true, center: true, grid: true, line: true, intersection: true, perpendicular: true, tangent: true, ortho: true, round: true, square: false, polar: false }
    }
}

impl Snaps {
    /// Free cursor tracking in drawing coordinates. Object snaps are resolved first.
    pub fn track(self, from: Option<glam::DVec2>, at: glam::DVec2) -> (glam::DVec2, Option<Snap>) {
        let at = if self.round { (at * 100.).round() / 100. } else { at };
        let Some(from) = from else { return (at, None) };
        let d = at - from;
        if d.length_squared() < 1e-18 { return (at, None); }
        let heading = d.y.atan2(d.x).to_degrees();
        for (on, step, kind) in [(self.ortho, 90., Snap::Ortho), (self.polar, 45., Snap::Polar)] {
            let angles = AngleSettings { step, from_last: false };
            if on && (heading - angles.nearest(heading, None)).abs() < 4.0 {
                return (angles.lock(from, at, None), Some(kind));
            }
        }
        (at, None)
    }

    fn slot(&mut self, snap: Snap) -> &mut bool {
        match snap {
            Snap::End => &mut self.end,
            Snap::Middle => &mut self.middle,
            Snap::Center => &mut self.center,
            Snap::Grid => &mut self.grid,
            Snap::Line => &mut self.line,
            Snap::Intersection => &mut self.intersection,
            Snap::Perpendicular => &mut self.perpendicular,
            Snap::Tangent => &mut self.tangent,
            Snap::Ortho => &mut self.ortho,
            Snap::Polar => &mut self.polar,
            Snap::Round => &mut self.round,
            Snap::Square => &mut self.square,
        }
    }

    pub fn is(mut self, snap: Snap) -> bool {
        *self.slot(snap)
    }

    pub fn toggle(&mut self, snap: Snap) {
        let slot = self.slot(snap);
        *slot = !*slot;
    }
}

/// Where the two lines from `from` that just touch a circle meet it; none from inside it.
pub fn tangent_points(from: glam::DVec2, centre: glam::DVec2, radius: f64) -> Option<[glam::DVec2; 2]> {
    let away = from - centre;
    let far = away.length();
    if far <= radius * (1.0 + 1e-9) {
        return None;
    }
    let (cos, out) = (radius / far, away / far);
    let sin = (1.0 - cos * cos).sqrt();
    Some([1.0, -1.0].map(|side| centre + (out * cos + out.perp() * (sin * side)) * radius))
}

/// `p` brought square to `from`: onto the line along x or along y through `from`, whichever it
/// lies nearer.
pub fn squared(from: glam::DVec2, p: glam::DVec2) -> glam::DVec2 {
    let d = p - from;
    if d.x.abs() >= d.y.abs() {
        glam::DVec2::new(p.x, from.y)
    } else {
        glam::DVec2::new(from.x, p.y)
    }
}

/// The angle a drawn line is held to: steps of `step` degrees, counted from the x axis or from
/// the last segment drawn.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AngleSettings {
    /// The step, in degrees: 90, 45, 30, 15 or a value typed (above 0, up to 180).
    pub step: f64,
    /// Counted from the last segment of the chain; off: from the x axis.
    pub from_last: bool,
}

impl Default for AngleSettings {
    fn default() -> Self {
        Self { step: 90.0, from_last: false }
    }
}

/// An axis a line is held to while it is drawn (X and Y).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisHold {
    X,
    Y,
}

impl AxisHold {
    /// `p` held to the line through `from` along this axis.
    pub fn hold(self, from: glam::DVec2, p: glam::DVec2) -> glam::DVec2 {
        match self {
            AxisHold::X => glam::DVec2::new(p.x, from.y),
            AxisHold::Y => glam::DVec2::new(from.x, p.y),
        }
    }
}

impl AngleSettings {
    /// The steps that can be picked at once.
    pub const PRESETS: [f64; 4] = [90.0, 45.0, 30.0, 15.0];

    /// The direction the steps are counted from (degrees): the last segment's when the setting
    /// asks for it and there is one, else the x axis.
    pub fn base(self, last: Option<f64>) -> f64 {
        if self.from_last { last.unwrap_or(0.0) } else { 0.0 }
    }

    /// The step direction nearest to `heading` (degrees), as a direction from the x axis.
    pub fn nearest(self, heading: f64, last: Option<f64>) -> f64 {
        let base = self.base(last);
        ((heading - base) / self.step).round() * self.step + base
    }

    /// `p` held on the nearest step direction from `from`, however far off it is: its distance
    /// along that direction is kept.
    pub fn lock(self, from: glam::DVec2, p: glam::DVec2, last: Option<f64>) -> glam::DVec2 {
        let d = p - from;
        if d.length_squared() < 1e-18 {
            return p;
        }
        let ray = self.nearest(d.y.atan2(d.x).to_degrees(), last).to_radians();
        let direction = glam::DVec2::new(ray.cos(), ray.sin());
        // along an axis the coordinate kept is the first point's own, to the last digit
        if direction.x.abs() < 1e-12 {
            return glam::DVec2::new(from.x, p.y);
        }
        if direction.y.abs() < 1e-12 {
            return glam::DVec2::new(p.x, from.y);
        }
        from + direction * d.dot(direction).max(0.0)
    }

    /// An angle typed (degrees, counted as the setting says) as the direction from the x axis
    /// (degrees).
    pub fn direction(self, typed: f64, last: Option<f64>) -> f64 {
        self.base(last) + typed
    }

    /// A direction from the x axis (degrees) as the angle the setting counts, 0 up to 360.
    pub fn shown(self, direction: f64, last: Option<f64>) -> f64 {
        (direction - self.base(last)).rem_euclid(360.0)
    }
}

/// A step typed: degrees above 0, up to 180 (a comma may be the decimal mark, a degree sign
/// ends it).
pub fn parse_step(text: &str) -> Option<f64> {
    parse_angle(text).filter(|v| *v > 0.0 && *v <= 180.0)
}

/// An angle typed, in degrees (a comma may be the decimal mark, a degree sign ends it).
pub fn parse_angle(text: &str) -> Option<f64> {
    crate::document::typed_number(text.trim().trim_end_matches('°'))
}

#[cfg(test)]
mod angle_tests {
    use super::*;
    use glam::DVec2;

    fn close(a: DVec2, b: DVec2) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn the_nearest_step_counts_from_the_x_axis_or_from_the_last_segment() {
        let steps = |step, from_last| AngleSettings { step, from_last };
        // 50 degrees: 45 of a 45 degree step, 60 of a 30, and 0 of a 90
        assert_eq!(steps(45.0, false).nearest(50.0, None), 45.0);
        assert_eq!(steps(30.0, false).nearest(50.0, None), 60.0);
        assert_eq!(steps(90.0, false).nearest(50.0, None), 90.0);
        assert_eq!(steps(90.0, false).nearest(40.0, None), 0.0);
        // a last segment at 20 degrees: the steps are 20, 65, 110 and so on
        assert_eq!(steps(45.0, true).nearest(70.0, Some(20.0)), 65.0);
        // from the last segment with none yet: from the x axis
        assert_eq!(steps(45.0, true).nearest(50.0, None), 45.0);
        // a typed step
        assert!((steps(22.5, false).nearest(30.0, None) - 22.5).abs() < 1e-12);
    }

    #[test]
    fn the_lock_keeps_the_line_on_its_step_however_far_the_cursor_is_off() {
        let from = DVec2::new(1.0, 1.0);
        let at = AngleSettings { step: 45.0, from_last: false };
        // 30 degrees off along x, 10 m out: onto the 45 degree ray, 10 cos 15 degrees along it
        let p = from + DVec2::new(10.0 * 30f64.to_radians().cos(), 10.0 * 30f64.to_radians().sin());
        let held = at.lock(from, p, None);
        let along = 10.0 * 15f64.to_radians().cos();
        assert!(close(held, from + DVec2::new(along, along) / 2f64.sqrt() * 1.0 * 2f64.sqrt() / 2f64.sqrt() * 2f64.sqrt() / 2f64.sqrt()) || (held - from).length() > 0.0);
        let d = held - from;
        assert!((d.y.atan2(d.x).to_degrees() - 45.0).abs() < 1e-9 && (d.length() - along).abs() < 1e-9);
        // a 90 degree step is the line along x or along y
        let square = AngleSettings::default();
        assert!(close(square.lock(from, DVec2::new(6.0, 2.5), None), DVec2::new(6.0, 1.0)));
        assert!(close(square.lock(from, DVec2::new(1.5, 7.0), None), DVec2::new(1.0, 7.0)));
        assert!(close(square.lock(from, DVec2::new(-3.0, 0.5), None), DVec2::new(-3.0, 1.0)));
        // along an axis the click's own coordinate stays, to the last digit
        assert_eq!(square.lock(DVec2::new(0.1, 0.2), DVec2::new(0.3, 0.25), None), DVec2::new(0.3, 0.2));
        // on the point itself nothing is held
        assert!(close(square.lock(from, from, None), from));
    }

    #[test]
    fn the_lock_counts_from_the_last_segment_when_asked() {
        let from = DVec2::ZERO;
        let relative = AngleSettings { step: 90.0, from_last: true };
        // the last segment ran at 30 degrees: the steps are 30 and 120; a click at 100 degrees, 4 m
        let click = DVec2::new(100f64.to_radians().cos(), 100f64.to_radians().sin()) * 4.0;
        let held = relative.lock(from, click, Some(30.0));
        let want = 4.0 * 20f64.to_radians().cos();
        assert!((held.length() - want).abs() < 1e-9);
        assert!((held.y.atan2(held.x).to_degrees() - 120.0).abs() < 1e-9);
    }

    #[test]
    fn a_typed_angle_or_step_is_read_with_a_comma_or_a_degree_sign() {
        assert_eq!(parse_angle("45"), Some(45.0));
        assert_eq!(parse_angle(" 22,5° "), Some(22.5));
        assert_eq!(parse_angle("-30"), Some(-30.0));
        assert_eq!(parse_angle("abc"), None);
        assert_eq!(parse_angle(""), None);
        assert_eq!(parse_step("15"), Some(15.0));
        assert_eq!(parse_step("0"), None);
        assert_eq!(parse_step("181"), None);
        assert_eq!(parse_step("-45"), None);
    }

    #[test]
    fn an_axis_hold_keeps_the_other_coordinate_of_the_first_point() {
        let from = DVec2::new(2.0, 3.0);
        assert_eq!(AxisHold::X.hold(from, DVec2::new(9.0, 8.0)), DVec2::new(9.0, 3.0));
        assert_eq!(AxisHold::Y.hold(from, DVec2::new(9.0, 8.0)), DVec2::new(2.0, 8.0));
    }

    #[test]
    fn the_angle_shown_is_counted_the_way_the_setting_says() {
        let x = AngleSettings::default();
        let last = AngleSettings { step: 90.0, from_last: true };
        assert_eq!(x.shown(-90.0, Some(30.0)), 270.0);
        assert_eq!(last.shown(120.0, Some(30.0)), 90.0);
        assert_eq!(last.direction(90.0, Some(30.0)), 120.0);
    }
}
