//! Recesses (hamerkop- en sleufsparingen) placed by themselves in a floor or a wall (see
//! `bim_core::recess`): what the right pane shows of one and takes typed, in millimetres.

use crate::element_props::ElementField;
use crate::transform::Map;
use crate::ModelTool;
use bim_core::{CastIn, CastInKind, Element, PointDef, Shape};
use glam::DVec3;
use openaec_ui::Language;

/// The kinds `tool` places on a face.
pub fn kinds(tool: ModelTool) -> &'static [CastInKind] {
    if tool == ModelTool::Recess { &CastInKind::RECESSES } else { &CastInKind::ALL }
}

/// Metres as millimetres, with a decimal where there is one.
pub fn mm(v: f64) -> String {
    let v = (v * 10_000.0).round() / 10.0;
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

/// The rows of a recess of `kind`.
pub fn rows(kind: CastInKind, l: Language) -> Vec<(ElementField, &'static str)> {
    use ElementField as F;
    let mut rows = vec![
        (F::RecessWidth, l.text("Breedte (mm)", "Width (mm)")),
        (F::RecessReach, l.text("Vanaf de rand (mm)", "In from the edge (mm)")),
        (F::RecessDepth, l.text("Diepte (mm)", "Depth (mm)")),
    ];
    if kind == CastInKind::Hammerhead {
        rows.extend([(F::RecessNeckWidth, l.text("Halsbreedte (mm)", "Neck width (mm)")), (F::RecessNeckLength, l.text("Halslengte (mm)", "Neck length (mm)"))]);
    }
    rows
}

/// Whether `field` is one of a recess alone.
pub fn is_field(field: ElementField) -> bool {
    use ElementField as F;
    matches!(field, F::RecessWidth | F::RecessReach | F::RecessDepth | F::RecessNeckWidth | F::RecessNeckLength)
}

fn of(e: &Element) -> Option<(&PointDef, &CastIn)> {
    match (&e.shape, &e.cast_in) {
        (Shape::Point(p), Some(c)) if c.kind.recess() => Some((p, c)),
        _ => None,
    }
}

/// What `field` of recess `e` shows; `None` for another field or element.
pub fn field_text(e: &Element, field: ElementField) -> Option<String> {
    let (p, c) = of(e)?;
    let neck = c.neck.unwrap_or_default();
    Some(mm(match field {
        ElementField::RecessWidth => p.size.x,
        ElementField::RecessReach => p.size.y,
        ElementField::RecessDepth => p.size.z,
        ElementField::RecessNeckWidth => neck.width,
        ElementField::RecessNeckLength => neck.length,
        _ => return None,
    }))
}

/// Recess `e` with `field` at `v` (metres); `None` for a value it cannot take.
pub fn with_field(e: &Element, field: ElementField, v: f64) -> Option<Element> {
    of(e).filter(|_| v > 0.0 && v.is_finite())?;
    let mut changed = e.clone();
    let (Shape::Point(p), Some(c)) = (&mut changed.shape, &mut changed.cast_in) else { return None };
    let mut neck = c.neck.unwrap_or_default();
    match field {
        ElementField::RecessWidth => p.size.x = v,
        ElementField::RecessReach => p.size.y = v,
        ElementField::RecessDepth => p.size.z = v,
        ElementField::RecessNeckWidth => neck.width = v,
        ElementField::RecessNeckLength => neck.length = v,
        _ => return None,
    }
    if c.kind == CastInKind::Hammerhead {
        // the head stays behind its neck, and as wide as it at least
        if neck.length >= p.size.y - 1e-6 || neck.width > p.size.x + 1e-9 {
            return None;
        }
        c.neck = Some(neck);
    }
    c.designation = c.kind.designation(p.size);
    Some(changed)
}

/// The way recess `was` reaches in once `map` has been applied to it; `None` for what is no recess.
pub(crate) fn inward(was: &PointDef, cast: &CastIn, map: &Map) -> Option<DVec3> {
    let way = bim_core::recess::inward(was, cast).filter(|_| cast.kind.recess())?;
    (map.point(was.at + way) - map.point(was.at)).try_normalize()
}
