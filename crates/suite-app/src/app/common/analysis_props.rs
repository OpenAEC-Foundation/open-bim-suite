//! The two sections a structural analysis model adds to the right pane's Properties tab.
//!
//! - **Visibility**: what of the model itself shows: its nodes, its members' lines, the solids of
//!   its profiles, its supports, the loads of a load case, and the figures beside the lines.
//! - **Results**: what was computed: of which load case or combination, which internal force,
//!   the deformed shape (as lines or with the profiles), the reactions, the scale as a number to
//!   type, and how the lines of the forces are drawn.
//!
//! The ribbon's switches step through the same choices; here each is chosen at once. All of it
//! belongs to the model: switched off in the models list, nothing of it is drawn.

use crate::app::{App, Message, Palette};
use crate::structural::diagrams::{Change, DeformedAs, Envelope, Force, Part, ReactionsAs, Style, Values};
use bim_structural::{AnalysisModel, ResultFor};
use iced::widget::text::Wrapping;
use openaec_ui::design::a11y::menu::pick_list;
use iced::widget::{checkbox, column, container, row, slider, text, text_input};
use iced::{Center, Element, Length};
use openaec_ui::Language;

/// A choice of a list: what picking it changes, and its wording.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice(pub Change, pub String);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

/// A result set as the list names it: what it is of, then its name.
pub(crate) fn set_name(doc: &AnalysisModel, at: usize, l: Language) -> String {
    let set = &doc.results[at];
    let kind = match &set.for_ {
        ResultFor::Case(_) => l.text("Geval", "Case"),
        ResultFor::Combination(_) => l.text("Combinatie", "Combination"),
        ResultFor::Envelope(_) => l.text("Omhullende", "Envelope"),
    };
    format!("{kind}: {}", set.name)
}

pub(crate) fn force_name(force: Force, l: Language) -> &'static str {
    match force {
        Force::N => l.text("Normaalkracht N", "Axial force N"),
        Force::Vy => l.text("Dwarskracht Vy", "Shear force Vy"),
        Force::Vz => l.text("Dwarskracht Vz", "Shear force Vz"),
        Force::Mx => l.text("Wringing Mx", "Torsion Mx"),
        Force::My => l.text("Moment My", "Moment My"),
        Force::Mz => l.text("Moment Mz", "Moment Mz"),
    }
}

impl App {
    /// The text in the scale field: what is being typed, else the scale in use.
    pub fn analysis_scale_text(&self) -> String {
        self.analysis_scale.clone().unwrap_or_else(|| {
            let scale = if self.analysis.scale > 0.0 { self.analysis.scale } else { 1.0 };
            format!("{scale:.2}").trim_end_matches('0').trim_end_matches('.').to_string()
        })
    }

    /// Takes what is typed in the scale field; a number (with a point or a comma) is drawn at once.
    pub fn type_analysis_scale(&mut self, typed: String) -> Option<Change> {
        let scale = typed.trim().replace(',', ".").parse::<f32>().ok().filter(|s| s.is_finite() && *s > 0.0);
        self.analysis_scale = Some(typed);
        scale.map(Change::ScaleTo)
    }

    /// The Visibility and the Results section, for a model with a structural analysis model.
    pub fn analysis_properties(&self, p: Palette, l: Language) -> Option<(Element<'static, Message>, Element<'static, Message>)> {
        let model = self.model.as_ref()?;
        let doc = &model.structural.first()?.doc;
        let shown = &self.analysis;
        let label = |k: &str| text(k.to_string()).size(12).color(p.text_secondary).wrapping(Wrapping::WordOrGlyph).width(Length::FillPortion(2));
        let pick = |k: &str, choices: Vec<Choice>, picked: Option<Choice>| -> Element<'_, Message> {
            row![label(k), pick_list(choices, picked, |c: Choice| Message::Analysis(c.0)).text_size(12).padding([2, 6]).width(Length::FillPortion(3))].spacing(8).align_y(Center).into()
        };
        let tick = |k: &str, on: bool, to: fn(bool) -> Message| -> Element<'_, Message> { checkbox(on).label(k.to_string()).on_toggle(to).size(14).text_size(12).into() };

        // what of the model shows
        let mut visibility = column![
            tick(l.text("Knopen", "Nodes"), !shown.hide_nodes, |on| Message::Analysis(Change::NodesOn(on))),
            tick(l.text("Staven", "Members"), !shown.hide_members, |on| Message::Analysis(Change::MembersOn(on))),
        ]
        .spacing(5);
        if !model.layers.is_empty() {
            visibility = visibility.push(tick(l.text("Profielen", "Profiles"), self.visible.iter().any(|v| *v), Message::AllLayers));
        }
        visibility = visibility
            .push(tick(l.text("Opleggingen", "Supports"), shown.supports, |on| Message::Analysis(Change::SupportsOn(on))))
            .push(tick(l.text("Waarden", "Values"), !shown.hide_values, |on| Message::Analysis(Change::ValuesOn(on))));
        if !doc.load_cases.is_empty() {
            let none = Choice(Change::CaseAt(None), l.text("Geen", "None").to_string());
            let mut cases = vec![none.clone()];
            cases.extend(doc.load_cases.iter().enumerate().map(|(k, c)| Choice(Change::CaseAt(Some(k)), c.name.clone())));
            let picked = shown.loads.and_then(|k| cases.get(k + 1).cloned()).unwrap_or(none);
            visibility = visibility.push(pick(l.text("Belastingen van", "Loads of"), cases, Some(picked)));
        }

        // how large each kind of thing is drawn: a slider from a tenth to ten times, in powers
        let slide = |k: &str, at: f32, range: std::ops::RangeInclusive<f32>, step: f32, written: String, to: Box<dyn Fn(f32) -> Message>| -> Element<'_, Message> {
            row![label(k), slider(range, at, to).step(step).width(Length::FillPortion(2)), text(written).size(12).color(p.text_secondary).width(Length::FillPortion(1))].spacing(8).align_y(Center).into()
        };
        for (part, name) in [
            (Part::Forces, l.text("Grootte krachtlijnen", "Size of force lines")),
            (Part::Deformed, l.text("Grootte vervorming", "Size of deformation")),
            (Part::Loads, l.text("Grootte belastingen", "Size of loads")),
            (Part::Reactions, l.text("Grootte reacties", "Size of reactions")),
            (Part::Symbols, l.text("Grootte symbolen", "Size of symbols")),
        ] {
            let size = shown.size(part) as f32;
            visibility = visibility.push(slide(name, size.log10(), -1.0..=1.0, 0.05, format!("× {size:.2}"), Box::new(move |v| Message::Analysis(Change::Size(part, 10f32.powf(v))))));
        }

        // what was computed
        let mut results = column![].spacing(5);
        if !doc.results.is_empty() {
            let sets: Vec<Choice> = (0..doc.results.len()).map(|k| Choice(Change::SetAt(k), set_name(doc, k, l))).collect();
            let picked = sets.get(shown.set.min(sets.len() - 1)).cloned();
            results = results.push(pick(l.text("Resultaten van", "Results of"), sets, picked));
        }
        if doc.results.len() > 1 {
            let kinds = [
                (Envelope::Off, l.text("Geen: alleen deze resultaten", "None: these results alone")),
                (Envelope::All, l.text("Alle combinaties", "All combinations")),
                (Envelope::Uls, l.text("Combinaties UGT", "ULS combinations")),
                (Envelope::Sls, l.text("Combinaties BGT", "SLS combinations")),
            ];
            let kinds: Vec<Choice> = kinds.into_iter().map(|(e, name)| Choice(Change::Envelope(e), name.to_string())).collect();
            let picked = kinds.iter().find(|c| c.0 == Change::Envelope(shown.envelope)).cloned();
            results = results.push(pick(l.text("Omhullende van", "Envelope of"), kinds, picked));
        }
        let no_force = Choice(Change::ForceIs(None), l.text("Geen", "None").to_string());
        let mut forces = vec![no_force.clone()];
        forces.extend(Force::ALL.into_iter().map(|f| Choice(Change::ForceIs(Some(f)), force_name(f, l).to_string())));
        let picked = forces.iter().find(|c| c.0 == Change::ForceIs(shown.force)).cloned().unwrap_or(no_force);
        results = results
            .push(pick(l.text("Snedekracht", "Internal force"), forces, Some(picked)))
            .push(tick(l.text("Vervorming", "Deformed shape"), shown.deformed, |on| Message::Analysis(Change::DeformedOn(on))));
        let ways = vec![Choice(Change::DeformedAs(DeformedAs::Profiles), l.text("Profielen in 3D", "Profiles in 3D").to_string()), Choice(Change::DeformedAs(DeformedAs::Lines), l.text("Alleen lijnen", "Lines only").to_string())];
        let picked = ways.iter().find(|c| c.0 == Change::DeformedAs(shown.deformed_as)).cloned();
        results = results
            .push(pick(l.text("Vervormd als", "Deformed as"), ways, picked))
            .push(tick(l.text("Reacties", "Reactions"), shown.reactions, |on| Message::Analysis(Change::ReactionsOn(on))));
        let ways = vec![Choice(Change::ReactionsAs(ReactionsAs::Resultant), l.text("Resultante", "Resultant").to_string()), Choice(Change::ReactionsAs(ReactionsAs::Components), l.text("Per richting X, Y, Z", "Along X, Y, Z").to_string())];
        let picked = ways.iter().find(|c| c.0 == Change::ReactionsAs(shown.reactions_as)).cloned();
        results = results
            .push(pick(l.text("Reacties als", "Reactions as"), ways, picked))
            .push(
                row![
                    label(l.text("Schaal", "Scale")),
                    text_input("1", &self.analysis_scale_text()).on_input(Message::AnalysisScale).on_submit(Message::AnalysisScaleDone).size(12).padding([2, 6]).width(Length::FillPortion(3)),
                ]
                .spacing(8)
                .align_y(Center),
            );
        let styles = vec![Choice(Change::Style(Style::Strokes), l.text("Lijn met strepen", "Line with strokes").to_string()), Choice(Change::Style(Style::Outline), l.text("Alleen de lijn", "Line only").to_string())];
        let picked = styles.iter().find(|c| c.0 == Change::Style(shown.style)).cloned();
        results = results.push(pick(l.text("Krachtlijnen", "Force lines"), styles, picked));
        let values = vec![Choice(Change::Values(Values::Model), l.text("Grootste van het model", "Largest of the model").to_string()), Choice(Change::Values(Values::Members), l.text("Grootste per staaf", "Largest per member").to_string())];
        let picked = values.iter().find(|c| c.0 == Change::Values(shown.values)).cloned();
        results = results.push(pick(l.text("Waarden bij", "Values at"), values, picked));
        // the plates: in the colours of a value over their mesh, with what the colours stand for
        if let Some(mesh) = doc.results.get(shown.set).and_then(|r| r.inline.as_ref()).and_then(|r| r.surface_mesh.as_ref()) {
            results = results.push(tick(l.text("Platen in kleur", "Plates in colour"), shown.plates, |on| Message::Analysis(Change::PlatesOn(on))));
            let values: Vec<Choice> = crate::structural::diagrams::plate_values(mesh)
                .into_iter()
                .enumerate()
                .map(|(k, name)| Choice(Change::PlateValue(k as u8), if k == 0 { l.text("Verplaatsing u", "Displacement u").to_string() } else { name.replace(" top", &format!(" {}", l.text("boven", "top"))).replace(" bottom", &format!(" {}", l.text("onder", "bottom"))) }))
                .collect();
            let picked = values.get(usize::from(shown.plate_value)).or(values.first()).cloned();
            results = results.push(pick(l.text("Plaatwaarde", "Plate value"), values, picked)).push(tick(l.text("Net van de platen", "Mesh of the plates"), shown.plate_mesh, |on| Message::Analysis(Change::PlateMeshOn(on))));
            if shown.plates {
                let (from, to) = shown.colours();
                results = results
                    .push(slide(l.text("Kleur vanaf", "Colour from"), from, 0.0..=1.0, 0.01, format!("{:.0} %", from * 100.0), Box::new(|v| Message::Analysis(Change::ColourFrom(v)))))
                    .push(slide(l.text("Kleur tot", "Colour to"), to, 0.0..=1.0, 0.01, format!("{:.0} %", to * 100.0), Box::new(|v| Message::Analysis(Change::ColourTo(v)))))
                    .push(slide(l.text("Kleurstappen", "Colour steps"), f32::from(shown.bands), 0.0..=12.0, 1.0, if shown.bands == 0 { l.text("vloeiend", "smooth").to_string() } else { shown.bands.to_string() }, Box::new(|v| Message::Analysis(Change::Bands(v.round() as u8)))));
                let value = crate::structural::diagrams::plate_value(mesh, shown.plate_value);
                let (low, high) = value.range();
                const STEPS: usize = 7;
                let mut legend = column![].spacing(0);
                for k in (0..STEPS).rev() {
                    let t = k as f64 / (STEPS - 1) as f64;
                    let c = crate::structural::diagrams::scale_colour(shown.on_scale(t));
                    let swatch = container(text("")).width(22).height(16).style(move |_| container::Style { background: Some(iced::Color::from_rgb8(c[0], c[1], c[2]).into()), ..container::Style::default() });
                    legend = legend.push(row![swatch, text(value.written(low + (high - low) * t)).size(12).color(p.text_secondary)].spacing(8).align_y(Center));
                }
                results = results.push(legend);
            }
        }
        Some((visibility.into(), results.into()))
    }
}
