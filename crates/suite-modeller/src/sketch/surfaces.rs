//! One profile editor for imported and native slabs. Only the active plane
//! participates in picking. All profiles are validated together at finish.
use super::*;
use crate::app::{
    kinds::modeller::sketch::{SurfaceEdit, SurfacePage},
    Message,
};
use bim_core::{
    surface::{Grade, Region, Surface},
    SlabRole,
};

pub(super) fn open(
    role: SlabRole,
    thickness: f64,
    segments: &[Segment],
    top: f64,
    rise: Option<(DVec2, DVec2)>,
    data: Option<&Surface>,
) -> SurfaceEdit {
    let origin = segments.first().map_or(DVec2::ZERO, |s| s.a);
    let mut grade = data.map_or_else(Grade::default, |d| d.base);
    let mut z = top;
    if let Some((a, g)) = rise {
        z += (origin - a).dot(g);
        grade.gradient = g;
        grade.normal = true;
    }
    let mut pages = vec![SurfacePage {
        origin,
        top: z,
        grade,
        detached: false,
        segments: segments.to_vec(),
        input: Default::default(),
    }];
    if let Some(data) = data {
        for r in &data.regions {
            let mut segments = Vec::new();
            for (j, ring) in std::iter::once(&r.outline).chain(&r.holes).enumerate() {
                for (i, p) in ring.iter().enumerate() {
                    let mut edge = Segment::line(origin + *p, origin + ring[(i + 1) % ring.len()]);
                    if j == 0 {
                        edge.bulge = r.bulges.get(i).copied().unwrap_or_default();
                    }
                    segments.push(edge);
                }
            }
            pages.push(SurfacePage {
                origin: origin + r.outline[0],
                top: z + r.offset,
                grade: r.grade,
                detached: r.detached,
                segments,
                input: Default::default(),
            });
        }
    }
    SurfaceEdit {
        role,
        thickness,
        active: 0,
        pages,
        changed: false,
        custom: data.is_some(),
    }
}

fn parse(i: usize, s: &str) -> Option<f64> {
    // (a length may have its unit behind it)
    crate::document::parse_elevation(s).filter(|v| i != 1 || *v > 0.)
}

pub(super) fn apply(sketch: &mut Sketch, action: SurfaceAction) {
    let Some(edit) = &mut sketch.surface else {
        return;
    };
    let page = &mut edit.pages[edit.active];
    match action {
        SurfaceAction::Value(i, s) => {
            if i >= 6 || (i >= 4 && page.grade.normal) {
                return;
            }
            let value = parse(i, &s);
            page.input[i] = Some(s);
            let Some(v) = value else { return };
            match i {
                0 => page.top = v,
                1 => page.grade.extra = v - edit.thickness,
                2 => page.grade.gradient.x = v / 100.,
                3 => page.grade.gradient.y = v / 100.,
                4 => page.grade.taper.x = v / 100.,
                _ => page.grade.taper.y = v / 100.,
            }
            edit.changed = true;
        }
        SurfaceAction::Normal => {
            if page.grade.taper != DVec2::ZERO || edit.pages.len() != 1 {
                return;
            }
            let g = &mut edit.pages[0].grade;
            g.normal = !g.normal;
            edit.changed = true;
        }
        action => {
            if sketch.moving.is_some() || sketch.held.is_some() {
                return;
            }
            if page.segments != sketch.segments {
                page.segments.clone_from(&sketch.segments);
                edit.changed = true;
            }
            let mut tool = SketchTool::Pick;
            match action {
                SurfaceAction::Select(i) if i < edit.pages.len() => edit.active = i,
                SurfaceAction::Remove if edit.active > 0 => {
                    edit.pages.remove(edit.active);
                    edit.active -= 1;
                    edit.changed = true;
                }
                SurfaceAction::Add if !edit.pages[0].grade.normal => {
                    let base = &edit.pages[0];
                    edit.pages.push(SurfacePage {
                        origin: base.origin,
                        top: base.top,
                        grade: base.grade,
                        segments: vec![],
                        detached: false,
                        input: Default::default(),
                    });
                    edit.active = edit.pages.len() - 1;
                    edit.changed = true;
                    tool = SketchTool::Rectangle;
                }
                _ => return,
            }
            sketch
                .segments
                .clone_from(&edit.pages[edit.active].segments);
            sketch.tool = tool;
            sketch.first = None;
            sketch.second = None;
            sketch.cursor = None;
            sketch.vertex = None;
            sketch.corners.clear();
            sketch.picked = None;
            sketch.pending = None;
            sketch.tracing = None;
            sketch.spline.clear();
            sketch.error = None;
        }
    }
    let page = &edit.pages[edit.active];
    sketch.top = page.top;
    sketch.rise =
        (page.grade.gradient != DVec2::ZERO).then_some((page.origin, page.grade.gradient));
}

pub(super) fn overlay(edit: &SurfaceEdit, lines: &mut Vec<[glam::Vec3; 2]>) {
    for (i, page) in edit.pages.iter().enumerate() {
        if i == edit.active {
            continue;
        }
        let up = |p: DVec2| {
            p.extend(page.top + (p - page.origin).dot(page.grade.gradient))
                .as_vec3()
        };
        for edge in &page.segments {
            for w in edge.chords().windows(2) {
                lines.push([up(w[0]), up(w[1])]);
            }
        }
    }
}

pub(super) fn resolve(
    sketch: &Sketch,
    edit: &SurfaceEdit,
) -> Result<(PlanarForm, Option<Box<Surface>>), (usize, Option<SketchError>)> {
    let mut surface = Surface::default();
    let mut main = None;
    let mut origin = DVec2::ZERO;
    let mut datum = 0.;
    for (i, page) in edit.pages.iter().enumerate() {
        if page
            .input
            .iter()
            .enumerate()
            .any(|(i, s)| s.as_ref().is_some_and(|s| parse(i, s).is_none()))
        {
            return Err((i, None));
        }
        let lines = if i == edit.active {
            &sketch.segments
        } else {
            &page.segments
        };
        let mut rings = loops(lines).map_err(|e| (i, Some(e)))?;
        let size = |ring: &Loop| {
            let (p, b) = apart(ring);
            area2(&bowed(&p, &b))
        };
        let largest = (0..rings.len())
            .max_by(|a, b| size(&rings[*a]).total_cmp(&size(&rings[*b])))
            .ok_or((i, Some(SketchError::Empty)))?;
        let (mut outline, mut bulges) = apart(&rings.remove(largest));
        if bulges.iter().all(|b| *b == 0.) {
            bulges.clear()
        }
        let mut holes: Vec<_> = rings
            .iter()
            .map(|r| {
                let (p, b) = apart(r);
                bowed(&p, &b)
            })
            .collect();
        // Rebase both plane equations when the first edge moves or is removed.
        let delta = outline[0] - page.origin;
        let mut grade = page.grade;
        grade.extra += delta.dot(grade.taper);
        let top = page.top + delta.dot(grade.gradient);
        if i == 0 {
            origin = outline[0];
            datum = top;
            surface.base = grade;
            main = Some(PlanarForm::Slab {
                outline,
                holes,
                top,
                bulges,
                role: edit.role,
                slope: None,
            });
        } else {
            for p in outline.iter_mut().chain(holes.iter_mut().flatten()) {
                *p -= origin;
            }
            surface.regions.push(Region {
                outline,
                holes,
                bulges,
                offset: top - datum,
                grade,
                detached: page.detached,
            });
        }
    }
    Ok((
        main.ok_or((0, Some(SketchError::Empty)))?,
        (surface != Surface::default()).then(|| Box::new(surface)),
    ))
}
pub(super) fn options(
    edit: &SurfaceEdit,
    p: crate::theme::Palette,
    l: Language,
) -> iced::Element<'static, Message> {
    use iced::widget::{button, column, container, row, text, text_input};
    use iced::Length::Fill;
    let page = &edit.pages[edit.active];
    let g = page.grade;
    let control = |name: &'static str, action: Option<SurfaceAction>| {
        button(text(name).size(12))
            .style(move |_, s| p.ribbon_button(false, s))
            .padding([3, 6])
            .on_press_maybe(action.map(Message::SurfaceEdit))
    };
    let name = if edit.active == 0 {
        l.text("Hoofdcontour", "Outline")
    } else if page.detached {
        l.text("Los vlak", "Island")
    } else {
        l.text("Deelvlak", "Region")
    };
    let mut panel = column![row![
        control("<", edit.active.checked_sub(1).map(SurfaceAction::Select)),
        text(format!(
            "{name}  {} / {}",
            edit.active + 1,
            edit.pages.len()
        ))
        .size(12)
        .width(Fill),
        control(
            ">",
            (edit.active + 1 < edit.pages.len()).then_some(SurfaceAction::Select(edit.active + 1))
        ),
    ]
    .align_y(iced::Center)
    .spacing(4)]
    .spacing(4);
    let fields = [
        (l.text("Bovenkant (mm)", "Top (mm)"), page.top),
        (l.text("Dikte (mm)", "Depth (mm)"), edit.thickness + g.extra),
        (l.text("Helling X (%)", "Slope X (%)"), g.gradient.x * 100.),
        (l.text("Helling Y (%)", "Slope Y (%)"), g.gradient.y * 100.),
        (
            l.text("Dikteverloop X (%)", "Taper X (%)"),
            g.taper.x * 100.,
        ),
        (
            l.text("Dikteverloop Y (%)", "Taper Y (%)"),
            g.taper.y * 100.,
        ),
    ];
    for (i, (label, value)) in fields
        .into_iter()
        .take(if g.normal { 4 } else { 6 })
        .enumerate()
    {
        let value = page.input[i].clone().unwrap_or_else(|| {
            format!("{value:.6}")
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string()
        });
        // the first two are lengths, the others slopes
        let length = i < 2;
        let value = if length { crate::element_props::shown_mm(&value) } else { value };
        let field = text_input("", &value)
            .size(12)
            .padding([2, 5])
            .width(84)
            .on_input(move |s| Message::SurfaceEdit(SurfaceAction::Value(i, if length { crate::element_props::typed_mm(&s) } else { s })));
        panel = panel.push(
            row![
                text(label).size(12).width(Fill).color(p.text_secondary),
                field
            ]
            .align_y(iced::Center),
        );
    }
    if edit.pages.len() == 1 {
        panel = panel.push(
            row![
                text(l.text("Dikterichting", "Depth axis"))
                    .size(12)
                    .width(Fill),
                control(
                    if g.normal {
                        l.text("Loodrecht", "Normal")
                    } else {
                        l.text("Verticaal", "Vertical")
                    },
                    (g.taper == DVec2::ZERO).then_some(SurfaceAction::Normal)
                )
            ]
            .align_y(iced::Center),
        );
    }
    if !g.normal {
        panel = panel.push(
            row![
                control(l.text("+ Deelvlak", "+ Region"), Some(SurfaceAction::Add)),
                control(
                    l.text("Verwijderen", "Remove"),
                    (edit.active > 0).then_some(SurfaceAction::Remove)
                )
            ]
            .spacing(6),
        );
    }
    if page
        .input
        .iter()
        .enumerate()
        .any(|(i, s)| s.as_ref().is_some_and(|s| parse(i, s).is_none()))
    {
        panel = panel
            .push(text(l.text("Controleer de invoer en dikte", "Check values and depth")).size(12));
    }
    container(panel).padding([4, 8]).into()
}
