//! A length typed while a tool draws: after the first click of a wall, a beam, a curtain wall or
//! a grid line, digits type how long it becomes, in millimetres, and Enter places its end that
//! far from the first point, the way the cursor points. Backspace takes a digit back, Esc drops
//! what was typed. Beside the cursor the length and the angle of what is being drawn show, or
//! what is typed.

use crate::ext::modeller::*;
use crate::app::App;
use crate::snaps;
use glam::DVec3;

/// The characters a length is typed with (a simple sum: `+ - * /` and brackets), and a `<` that
/// starts its angle (with a `-` for a negative one).
const DIGITS: &str = "0123456789.,<-+*/()";

/// The value of a simple sum typed as a distance: numbers (a point or a comma for the decimals),
/// `+ - * /`, brackets and a minus in front. `None` when it is no whole sum.
pub fn evaluate(text: &str) -> Option<f64> {
    fn sum(t: &[u8], at: &mut usize) -> Option<f64> {
        let mut v = product(t, at)?;
        while let Some(&c) = t.get(*at).filter(|c| matches!(c, b'+' | b'-')) {
            *at += 1;
            let w = product(t, at)?;
            v = if c == b'+' { v + w } else { v - w };
        }
        Some(v)
    }
    fn product(t: &[u8], at: &mut usize) -> Option<f64> {
        let mut v = factor(t, at)?;
        while let Some(&c) = t.get(*at).filter(|c| matches!(c, b'*' | b'/')) {
            *at += 1;
            let w = factor(t, at)?;
            v = if c == b'*' { v * w } else { v / w };
        }
        Some(v)
    }
    fn factor(t: &[u8], at: &mut usize) -> Option<f64> {
        match *t.get(*at)? {
            b'-' => {
                *at += 1;
                factor(t, at).map(|v| -v)
            }
            b'(' => {
                *at += 1;
                let v = sum(t, at)?;
                (*t.get(*at)? == b')').then(|| *at += 1)?;
                Some(v)
            }
            _ => {
                let from = *at;
                while t.get(*at).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'.' | b',')) {
                    *at += 1;
                }
                crate::document::typed_number(std::str::from_utf8(&t[from..*at]).ok()?)
            }
        }
    }
    let text: Vec<u8> = text.bytes().filter(|c| *c != b' ').collect();
    let mut at = 0;
    let v = sum(&text, &mut at)?;
    (at == text.len() && v.is_finite()).then_some(v)
}

/// Whether `text` is a sum and not just a number: it has an operator or a bracket.
fn is_sum(text: &str) -> bool {
    text.trim_start_matches('-').contains(['+', '-', '*', '/', '(', ')'])
}

#[easy_ext::ext(TypedLengthExt)]
pub impl App {
    /// A tool has its first point and waits for the next: a length can be typed.
    fn tool_drawing(&self) -> bool {
        let tool = self.modeller.grid_tool || self.modeller.tool.is_some_and(|(t, _)| !t.opens() && t.clicks() > 1);
        // a copy of grid lines takes its distances at once, with or without a click; so do a copy,
        // a rotation and a scaling of something selected, from its middle, and a move its axis
        self.grid_copying() || self.types_from_middle() || self.transform_typing().is_some() || self.array_counting() || self.scale_typing() || (tool && !self.modeller.points.is_empty())
    }

    /// Whether elements are being turned in the 3D view, where the axis is to choose. (On a drawing
    /// they turn in its plane, and grid lines stay upright.)
    fn turns_in_3d(&self) -> bool {
        self.shown_view().is_none() && self.modeller.transform.as_ref().is_some_and(|t| t.kind == crate::transform::TransformKind::Rotate && t.grids.is_empty() && t.origin.is_none())
    }

    /// The move, copy or rotation under way that has its first point and takes a typed distance
    /// (a rotation: an angle).
    fn transform_typing(&self) -> Option<crate::transform::TransformKind> {
        use crate::transform::TransformKind::*;
        let t = self.modeller.transform.as_ref().filter(|t| !t.points.is_empty() && !(t.kind == Copy && !t.grids.is_empty() && t.elements.is_empty() && t.drawn.is_none()))?;
        // an array types as the move or the rotation its points are of, until they are all in:
        // then it is its number that is typed
        match t.kind {
            Array if t.points.len() < 2 => return Some(Move),
            ArrayRadial if t.points.len() < 3 => return Some(Rotate),
            Array | ArrayRadial => return None,
            _ => {}
        }
        matches!(t.kind, Move | Copy | Rotate | Stretch).then_some(t.kind)
    }

    /// The point a typed distance is counted from: the last point of a tool, the base point of a
    /// move or copy; none for a rotation, whose typing is an angle about its centre.
    fn typed_anchor(&self) -> Option<DVec3> {
        match self.transform_typing() {
            Some(crate::transform::TransformKind::Rotate) => None,
            Some(_) => self.modeller.transform.as_ref()?.points.first().copied(),
            None => self.modeller.points.last().copied(),
        }
    }

    /// A character typed while a tool draws. False when it is none of a length's, or no tool
    /// draws.
    fn tool_digit(&mut self, c: char) -> bool {
        // typed before a base point or a centre is clicked, it counts from the middle (a move
        // waits for its base point: G is the one that goes at once)
        if self.types_from_middle() {
            let is = |kind: crate::transform::TransformKind| self.modeller.transform.as_ref().is_some_and(|t| t.kind == kind);
            let (moving, scaling) = (is(crate::transform::TransformKind::Move), is(crate::transform::TransformKind::Scale));
            if moving || !(c.is_ascii_digit() || matches!(c, '.' | ',') || (!scaling && matches!(c, '-' | '('))) {
                return false;
            }
            self.type_from_middle();
        }
        // the factor of a scaling: a number, with a point or a comma for its decimals
        if self.scale_typing() {
            let typed = &self.modeller.length_typed;
            let fits = typed.len() < 8 && (c.is_ascii_digit() || ((c == '.' || c == ',') && !typed.contains(['.', ','])));
            if fits {
                self.modeller.length_typed.push(c);
            }
            return fits;
        }
        // the number of an array: digits only
        if self.array_counting() {
            let fits = c.is_ascii_digit() && self.modeller.length_typed.len() < 3;
            if fits {
                self.modeller.length_typed.push(c);
            }
            return fits;
        }
        // distances are told apart by a comma, a semicolon or a space, and a count by a star
        if !self.tool_drawing() || !(DIGITS.contains(c) || (self.grid_copying() && ";* ".contains(c))) {
            return false;
        }
        // an angle follows a `<` (typed once, not in a copy of grid lines), and may be negative: a
        // `-` only right after the `<`
        let typed = &self.modeller.length_typed;
        let turning = self.transform_typing() == Some(crate::transform::TransformKind::Rotate);
        if (c == '<' && (typed.contains('<') || self.grid_copying() || turning)) || (c == '-' && typed.contains('<') && !typed.ends_with('<')) {
            return false;
        }
        // a minus in front goes the other way: a rotation turns back, a distance runs away from
        // the cursor
        if c == '-' && typed.is_empty() && !self.grid_copying() {
            self.modeller.length_typed.push(c);
            return true;
        }
        // the sum of a distance: none in the angle or in a copy of grid lines (which has its own
        // `3*5400`); an operator comes after a number or a bracket, a bracket closes only what
        // was opened
        if "+-*/()".contains(c) && !(self.grid_copying() && c == '*') && !(c == '-' && typed.ends_with('<')) {
            let last = typed.chars().last();
            let after_number = last.is_some_and(|l| l.is_ascii_digit() || l == '.' || l == ',' || l == ')');
            let open = typed.matches('(').count() > typed.matches(')').count();
            let fits = !typed.contains('<')
                && !self.grid_copying()
                && match c {
                    '(' => last.is_none_or(|l| "+-*/(".contains(l)),
                    ')' => open && after_number,
                    _ => after_number,
                };
            if !fits {
                return false;
            }
        }
        self.modeller.length_typed.push(c);
        true
    }

    /// Tab: from the distance on to the angle, which is typed after a `<`. False when no tool
    /// draws or the typing is of a copy of grid lines, which has no angle.
    fn tool_tab(&mut self) -> bool {
        // in an array Tab says how its points are read: to the second, or to the last
        if self.modeller.transform.as_ref().is_some_and(|t| t.kind.arrays()) && (self.array_counting() || self.modeller.length_typed.is_empty()) {
            self.modeller.array_last = !self.modeller.array_last;
            return true;
        }
        if !self.tool_drawing() || self.grid_copying() || self.types_from_middle() || self.scale_typing() || self.transform_typing() == Some(crate::transform::TransformKind::Rotate) {
            return false;
        }
        if !self.modeller.length_typed.contains('<') {
            self.modeller.length_typed.push('<');
        }
        true
    }

    /// Backspace: the last character typed goes. False when nothing is typed.
    fn tool_backspace(&mut self) -> bool {
        self.modeller.length_typed.pop().is_some()
    }

    /// The length typed, in metres, and the angle typed after a `<`, in degrees (counted as the
    /// angle setting says).
    fn typed_parts(&self) -> (Option<f64>, Option<f64>) {
        let (length, angle) = match self.modeller.length_typed.split_once('<') {
            Some((l, a)) => (l, Some(a)),
            None => (self.modeller.length_typed.as_str(), None),
        };
        let length = evaluate(length).filter(|v| *v != 0.0).map(|mm| mm / 1000.0);
        (length, angle.and_then(snaps::parse_angle))
    }

    /// X or Y typed while a tool draws: the line is held to that axis from the last point until
    /// the same key (or the click) lets it go. While something is turned in 3D, X, Y or Z is the
    /// axis it turns about; while something is scaled, X or Y is the one axis it is scaled along.
    fn tool_axis(&mut self, c: char) {
        if self.turns_in_3d() {
            let axis = match c.to_ascii_lowercase() {
                'x' => Some(DVec3::X),
                'y' => Some(DVec3::Y),
                _ => None,
            };
            if let Some(t) = self.modeller.transform.as_mut() {
                t.upright = if t.upright == axis { None } else { axis };
                // the points after the centre were of the other plane
                t.points.truncate(1);
            }
            return;
        }
        let axis = match c.to_ascii_lowercase() {
            'x' => snaps::AxisHold::X,
            'y' => snaps::AxisHold::Y,
            _ => return,
        };
        use crate::transform::TransformKind;
        match self.modeller.transform.as_mut() {
            Some(t) if t.kind == TransformKind::Scale => {
                let along = if axis == snaps::AxisHold::X { glam::DVec2::X } else { glam::DVec2::Y };
                t.along = if t.along == Some(along) { None } else { Some(along) };
                return;
            }
            // (a turn on a drawing has no axis to choose)
            Some(t) if t.kind == TransformKind::Rotate && t.points.is_empty() => return,
            _ => {}
        }
        if self.tool_drawing() {
            self.modeller.axis_hold = if self.modeller.axis_hold == Some(axis) { None } else { Some(axis) };
        }
    }

    /// Keep the snapped pointer as the direction while the preview follows each digit.
    fn drawing_end(&self, cursor: Option<DVec3>) -> Option<DVec3> {
        self.typed_end().or(cursor)
    }

    /// Enter: the end goes the typed length from the first point, the way the cursor points
    /// (along x when the cursor is on the first point). False when nothing is typed.
    fn tool_enter(&mut self) -> bool {
        if self.array_counting() {
            self.finish_array();
            return true;
        }
        if self.scale_typing() {
            if self.modeller.length_typed.is_empty() { return false; }
            self.scale_by_typed();
            return true;
        }
        if self.modeller.length_typed.is_empty() || !self.tool_drawing() {
            return false;
        }
        if self.grid_copying() {
            return self.copy_grids_typed();
        }
        if self.transform_typing().is_some() {
            return self.transform_typed();
        }
        let first = *self.modeller.points.last().unwrap();
        let Some(end) = self.typed_end() else { return true };
        self.modeller.length_typed.clear();
        if self.modeller.grid_tool {
            // the third point of a curved one: what is typed is how far it bows out
            if !self.grid_rise_typed(first.distance(end)) {
                self.grid_end(end);
            }
        } else if let Some((tool, name)) = self.modeller.tool {
            // (drawn in a section it stands on the level at or under its first point)
            let (_, _, level) = if self.upright_shown().is_some() { self.plane_under(self.modeller.points.first().map_or(end.z, |p| p.z)) } else { self.work_plane() };
            self.model_point(tool, name, level, end);
        }
        true
    }

    /// The two axes a typed length and its angle are counted in: east and north, and on a section
    /// or an elevation along the drawing and up it.
    fn typed_axes(&self) -> (DVec3, DVec3) {
        self.upright_shown().map_or((DVec3::X, DVec3::Y), |s| (glam::DVec2::from(s.axes().0).extend(0.0), DVec3::Z))
    }

    /// The direction of the last segment drawn, which angles can be counted from; none for a move
    /// or a copy, whose way says nothing of what was drawn before it.
    fn drawn_heading(&self) -> Option<f64> {
        self.modeller.last_heading.filter(|_| self.modeller.transform.is_none())
    }

    /// From `first` to the cursor, along the two axes of [`Self::typed_axes`]. (A wall and a
    /// system stand on their level: drawn in a section they only run along it.)
    fn typed_toward(&self, first: DVec3) -> Option<glam::DVec2> {
        let (u, v) = self.typed_axes();
        let d = self.modeller.cursor? - first;
        let stands = v == DVec3::Z && self.modeller.transform.is_none() && self.modeller.tool.is_some_and(|(t, _)| t.linear_kind().is_none());
        Some(glam::DVec2::new(d.dot(u), if stands { 0.0 } else { d.dot(v) }))
    }

    /// Where the end of what is drawn lies when a length or an angle is typed: that far from the
    /// last point, the way the typed angle or else the cursor points (along x when the cursor is
    /// on the point), and with a minus in front the other way. `None` when nothing usable is
    /// typed. The preview and Enter both use it.
    fn typed_end(&self) -> Option<DVec3> {
        if self.modeller.length_typed.is_empty() || !self.tool_drawing() || self.grid_copying() {
            return None;
        }
        let (length, angle) = self.typed_parts();
        let first = self.typed_anchor()?;
        let toward = self.typed_toward(first);
        // a typed angle gives the way, else the axis X or Y holds it to, else the cursor does
        let way = match angle {
            Some(a) => {
                let radians = self.modeller.angles.direction(a, self.drawn_heading()).to_radians();
                glam::DVec2::new(radians.cos(), radians.sin())
            }
            None => {
                let held = self.modeller.axis_hold.filter(|_| self.modeller.transform.is_some()).map(|axis| if axis == snaps::AxisHold::X { glam::DVec2::X } else { glam::DVec2::Y });
                match (held, toward.filter(|d| d.length() > 1e-9)) {
                    // (the side of the first point the cursor is on)
                    (Some(axis), d) => axis * if d.is_some_and(|d| d.dot(axis) < 0.0) { -1.0 } else { 1.0 },
                    (None, Some(d)) => d.normalize(),
                    (None, None) => glam::DVec2::X,
                }
            }
        };
        // with only an angle typed the line is as long as the cursor is far
        let length = length.or_else(|| toward.map(|d| d.length()).filter(|l| *l > 1e-9 && angle.is_some()))?;
        let (u, v) = self.typed_axes();
        Some(first + u * (way.x * length) + v * (way.y * length))
    }

    /// What shows beside the cursor while a tool draws: what is typed, else how long and at what
    /// angle the element under way is.
    fn tool_readout(&self) -> Option<String> {
        if self.array_counting() {
            return (!self.modeller.length_typed.is_empty()).then(|| format!("{}×", self.modeller.length_typed));
        }
        if self.scale_typing() {
            let along = match self.modeller.transform.as_ref().and_then(|t| t.along) {
                Some(a) if a == glam::DVec2::X => "X ",
                Some(_) => "Y ",
                None => "",
            };
            return (!self.modeller.length_typed.is_empty() || !along.is_empty()).then(|| format!("{along}× {}", self.modeller.length_typed).trim_end().to_string());
        }
        if !self.tool_drawing() {
            return None;
        }
        if self.transform_typing() == Some(crate::transform::TransformKind::Rotate) {
            return (!self.modeller.length_typed.is_empty()).then(|| format!("{}°", self.modeller.length_typed));
        }
        if !self.modeller.length_typed.is_empty() {
            let (length, angle) = self.modeller.length_typed.split_once('<').map_or((self.modeller.length_typed.as_str(), None), |(l, a)| (l, Some(a)));
            // a sum shows its value: `3*50 = 150`
            let length = match evaluate(length).filter(|_| is_sum(length)) {
                Some(v) => format!("{length} = {}", (v * 1000.0).round() / 1000.0),
                None => length.to_string(),
            };
            return Some(match angle {
                Some(a) if length.is_empty() => format!("<{a}°"),
                Some(a) => format!("{length} mm  <{a}°"),
                None => format!("{length} mm"),
            });
        }
        let first: DVec3 = self.typed_anchor()?;
        let d = self.typed_toward(first)?;
        let shown = self.modeller.angles.shown(d.y.atan2(d.x).to_degrees(), self.drawn_heading());
        Some(format!("{:.0} mm  {:.1}°", d.length() * 1000.0, shown))
    }
}
