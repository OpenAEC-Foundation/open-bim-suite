//! The tools that place the signs of a working drawing (`crate::signs`): what is set for one
//! stands in the right pane while it is on, its clicks put the sign down as it is set, and what it
//! will draw follows the pointer. A sign placed is one step to take back.
//!
//! With them come a detail made of a frame drawn round it, and a view that shows nothing of the
//! model, to draw a legend on.

use super::marks::{draw_art, DrawKind, MarkPick, ViewMarks};
use crate::app::{App, Message};
use crate::measure::hover::Screen;
use crate::signs::edit;
use crate::signs::place::{self, SignKind};
use iced::widget::canvas::{self, Frame, Path};
use iced::Color;
use openaec_ui::Language;
use serde_json::Value;

/// The scale a detail starts at.
const DETAIL_SCALE: f64 = 20.0;

pub(crate) fn label(sign: SignKind, l: Language) -> &'static str {
    match sign {
        SignKind::Leader => l.text("Tekst met leider", "Text with leader"),
        SignKind::Net => l.text("Netteken", "Net mark"),
        SignKind::Slab => l.text("Plaatteken", "Slab mark"),
        SignKind::Section => l.text("Doorsnedeteken", "Section mark"),
        SignKind::Callout => l.text("Detailkader", "Detail frame"),
        SignKind::Level => l.text("Peilteken", "Level sign"),
        SignKind::Bars => l.text("Staven in doorsnede", "Bars cut across"),
        SignKind::Pen => l.text("Lijn met dikte", "Line with width"),
        SignKind::Joint => l.text("Stortnaad", "Cast joint"),
        SignKind::Area => l.text("Kleurvlak", "Coloured area"),
        SignKind::Cloud => l.text("Wijzigingswolk", "Revision cloud"),
        SignKind::Angle => l.text("Hoekmaat", "Angular dimension"),
        SignKind::Radius => l.text("Straal of diameter", "Radius or diameter"),
        SignKind::ArcLength => l.text("Booglengte", "Arc length"),
        SignKind::Coordinate => l.text("Coördinaat", "Coordinate"),
        SignKind::Slope => l.text("Helling", "Slope"),
        SignKind::Repeat => l.text("Herhaaldetail", "Repeating detail"),
    }
}

pub(crate) fn command(sign: SignKind) -> &'static str {
    match sign {
        SignKind::Leader => "sign.leader",
        SignKind::Net => "sign.net",
        SignKind::Slab => "sign.slab",
        SignKind::Section => "sign.section",
        SignKind::Callout => "sign.callout",
        SignKind::Level => "sign.level",
        SignKind::Bars => "sign.bars",
        SignKind::Pen => "sign.pen",
        SignKind::Joint => "sign.joint",
        SignKind::Area => "sign.area",
        SignKind::Cloud => "sign.cloud",
        SignKind::Angle => "sign.angle",
        SignKind::Radius => "sign.radius",
        SignKind::ArcLength => "sign.arc-length",
        SignKind::Coordinate => "sign.coordinate",
        SignKind::Slope => "sign.slope",
        SignKind::Repeat => "sign.repeat",
    }
}

pub(crate) fn icon(sign: SignKind) -> &'static str {
    match sign {
        SignKind::Leader => "draw.text",
        SignKind::Net => "view.grid",
        SignKind::Slab => "draw.circle",
        SignKind::Section => "drawing.section",
        SignKind::Callout => "section.box",
        SignKind::Level => "resource.level",
        SignKind::Bars => "draw.coordinate",
        SignKind::Pen => "draw.line",
        SignKind::Joint => "draw.polyline",
        SignKind::Area => "draw.filled-area",
        SignKind::Cloud => "sign.cloud",
        SignKind::Angle => "measure.angle",
        SignKind::Radius => "sign.radius",
        SignKind::ArcLength => "draw.arc",
        SignKind::Coordinate => "draw.coordinate",
        SignKind::Slope => "sign.slope",
        SignKind::Repeat => "sign.repeat",
    }
}

pub(crate) fn hint(sign: SignKind, l: Language) -> &'static str {
    match sign {
        SignKind::Leader => l.text(
            "Klik waar de pijl naar wijst, dan een knik als je die wilt, dan waar de tekst begint. Enter of een klik op het laatste punt zet hem neer; één punt geeft een tekst zonder leider.",
            "Click what the arrow points at, then a bend if you want one, then where the text starts. Enter or a click on the last point puts it down; one point makes a text without a leader.",
        ),
        SignKind::Net => l.text("Klik twee hoeken van het veld en dan waar het teken staat. Zonder diagonaal is één klik genoeg.", "Click two corners of the field and then where the mark stands. Without a diagonal one click is enough."),
        SignKind::Slab => l.text("Klik waar het teken staat.", "Click where the mark stands."),
        SignKind::Section => l.text("Klik het eind van de doorsnedelijn en dan de kant waarheen de lijn loopt.", "Click the end of the section line and then the way the line runs."),
        SignKind::Callout => l.text("Klik twee tegenoverliggende hoeken van wat het detail toont.", "Click two opposite corners of what the detail shows."),
        SignKind::Level => l.text("Klik de hoogte die het teken noemt.", "Click the height the sign says."),
        SignKind::Bars => l.text("Klik de eerste staaf en het eind van de rij. Zonder afstand komt bij elke klik een staaf; Enter rondt af.", "Click the first bar and the end of the row. Without a spacing every click is a bar; Enter ends."),
        SignKind::Pen | SignKind::Joint => l.text("Klik de punten; Enter of een klik op het laatste punt beëindigt de lijn.", "Click the points; Enter or a click on the last point ends the line."),
        SignKind::Area => l.text("Klik de hoeken; Enter of een klik op het eerste punt sluit het vlak.", "Click the corners; Enter or a click on the first point closes the area."),
        SignKind::Cloud => l.text("Klik de punten rond wat gewijzigd is; Enter of een klik op het eerste punt sluit de wolk.", "Click the points round what was changed; Enter or a click on the first point closes the cloud."),
        SignKind::Angle => l.text("Klik een punt op de ene lijn, het snijpunt, een punt op de andere lijn en waar de maat staat.", "Click a point on the one line, where they cross, a point on the other line and where the dimension stands."),
        SignKind::Radius => l.text("Klik het middelpunt en een punt op de cirkel.", "Click the centre and a point on the circle."),
        SignKind::ArcLength => l.text("Klik het begin, een punt op de boog, het eind en waar de maat staat.", "Click the start, a point on the arc, the end and where the dimension stands."),
        SignKind::Coordinate => l.text("Klik het punt en waar de tekst staat.", "Click the point and where its text stands."),
        SignKind::Repeat => l.text("Klik de punten; het detail ligt links van de lijn. Enter of een klik op het laatste punt beëindigt haar.", "Click the points; the detail lies to the left of the line. Enter or a click on the last point ends it."),
        SignKind::Slope => l.text("Klik het hoge en het lage punt. In een doorsnede volgt de helling vanzelf; typ haar in een plattegrond.", "Click the high and the low point. In a section the slope follows by itself; type it on a plan."),
    }
}

impl App {
    /// The sign the tool `sign` places next, as it is set.
    pub fn sign_draft(&self, sign: SignKind) -> Value {
        self.modeller.sign_drafts.get(&sign).cloned().unwrap_or_else(|| sign.template())
    }

    /// The same as it shows on `view` while its tool is on, and the way the view it is of looks.
    pub(crate) fn sign_ready(&self, view: &str) -> Option<(Value, Option<[f64; 2]>)> {
        let Some(DrawKind::Sign(sign)) = self.draw_tool.filter(|_| self.annotates) else { return None };
        self.document.view_name(view)?;
        let draft = self.document.sign_on(view, self.worded(self.sign_draft(sign)));
        let looks = self.looks_of(&draft);
        Some((edit::resolved(&self.document, &draft), looks))
    }

    /// A text without words says so, as one of the Text tool does.
    fn worded(&self, mut draft: Value) -> Value {
        if draft["kind"] == "leader" && draft["text"].as_str().is_none_or(|t| t.trim().is_empty()) {
            draft["text"] = crate::app::standalone_language().text("Tekst", "Text").into();
        }
        draft
    }

    fn looks_of(&self, sign: &Value) -> Option<[f64; 2]> {
        Some(self.document.section(sign["view"].as_str()?)?.axes().1)
    }

    /// The clicks `points` of the tool `sign` on `view`: its sign stands there.
    pub fn add_sign_at(&mut self, view: &str, sign: SignKind, points: &[[f64; 2]]) {
        if !self.annotates {
            return;
        }
        let draft = self.worded(self.sign_draft(sign));
        let mm = self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE) / 1000.0;
        if points.len() < place::least(&draft) {
            return;
        }
        if let Some(placed) = place::placed(&draft, points, mm, self.looks_of(&draft)) {
            let at = self.document.add_sign(view, placed);
            // a detail frame makes its view as it is drawn, unless it was set to refer to a
            // view there is
            if let (SignKind::Callout, Some(k)) = (sign, at) {
                self.make_detail_of(view, k);
            }
        }
    }

    /// Typed or switched while a sign's tool is on: the next it places has it.
    pub(crate) fn type_draft(&mut self, sign: SignKind, field: edit::Field, typed: String) {
        if let Some(next) = edit::retyped(&self.sign_draft(sign), field, &typed) {
            self.modeller.sign_drafts.insert(sign, next);
        }
        self.modeller.mark_typed = Some((field, typed));
    }

    /// One leader more for the text picked.
    pub fn add_leader(&mut self) {
        let (Some(view), Some(MarkPick::Sign(k)), true) = (self.shown_view().map(str::to_string), self.mark_pick, self.annotates) else { return };
        let mm = self.document.view_scale(&view).unwrap_or(crate::document::SHEET_SCALE) / 1000.0;
        if let Some(sign) = self.document.view_signs(&view).get(k).and_then(|s| place::led(s, mm)) {
            self.document.set_sign(&view, k, sign);
        }
    }

    /// Makes a view of what the picked detail frame stands round, larger, and ties the frame to
    /// it; the view shown stays.
    pub fn make_detail(&mut self) {
        let (Some(view), Some(MarkPick::Sign(k)), true) = (self.shown_view().map(str::to_string), self.mark_pick, self.annotates) else { return };
        self.make_detail_of(&view, k);
    }

    /// The same of detail frame `k` of `view`, when it has no view yet. The frame and the crop
    /// of its view follow each other from then on (`Document::set_sign`, `Document::set_crop`).
    pub fn make_detail_of(&mut self, view: &str, k: usize) {
        let Some(sign) = self.document.view_signs(view).get(k).filter(|s| s["kind"] == "callout").cloned() else { return };
        if sign["view"].as_str().is_some_and(|of| self.document.view_name(of).is_some()) {
            return;
        }
        let Some(crop) = crate::signs::edit::frame(&sign) else { return };
        let word = crate::app::standalone_language().text("Detail", "Detail");
        let called = sign["text"].as_str().map(str::trim).filter(|t| !t.is_empty());
        let name = called.map_or_else(|| word.to_string(), |text| format!("{word} {text}"));
        let Some(path) = self.document.add_detail(view, &name, crop, DETAIL_SCALE) else { return };
        self.detail_made(view, &path);
        let mut tied = sign.clone();
        if called.is_none() {
            tied["text"] = self.document.view_name(&path).unwrap_or_default().into();
        }
        tied["view"] = path.into();
        self.document.set_sign(view, k, tied);
        self.tag_plans();
    }

    /// Makes and opens a view that shows nothing of the model, called `name`, at full size; with
    /// `laps` the table of lap lengths of reinforcement stands on it, its lengths to be filled in.
    pub fn new_empty_view(&mut self, name: &str, laps: bool) {
        let Some(level) = self.document.levels().first().map(|l| l.path.clone()) else { return };
        let Some(path) = self.document.add_empty_view(&level, name) else { return };
        if laps {
            // (it stands beside the title block: in the colours of whose frame that is)
            let colour = |key: &str, or| self.house.framed().colour(key).unwrap_or(or);
            let signs = crate::signs::legend::laps(colour("primary", [53, 14, 53]), colour("accent", [69, 182, 168]));
            for sign in signs {
                self.document.add_sign(&path, sign);
            }
            self.document.set_crop(&path, Some(crate::signs::legend::SIZE));
        }
        self.open_plan(&path);
    }
}

impl ViewMarks {
    /// How many clicks the tool that is on takes; none when it goes through as many as it gets,
    /// or none is on.
    pub(crate) fn takes(&self) -> Option<usize> {
        match (&self.sign_ready, self.drawing?) {
            (Some((sign, _)), DrawKind::Sign(_)) => place::clicks(sign),
            (_, kind) => kind.clicks(),
        }
    }

    /// Whether the tool that is on goes through its clicks until it is ended or closed.
    pub(crate) fn goes_through(&self) -> bool {
        self.drawing.is_some() && self.takes().is_none()
    }

    /// The points what goes through its clicks has at least.
    pub(crate) fn least_points(&self) -> usize {
        match (&self.sign_ready, self.drawing) {
            (Some((sign, _)), Some(DrawKind::Sign(_))) => place::least(sign),
            (_, Some(kind)) if kind.fills() => 3,
            _ => 2,
        }
    }

    /// Whether a click on its first point closes what is drawn.
    pub(crate) fn closes(&self) -> bool {
        !matches!(self.drawing, Some(DrawKind::Sign(SignKind::Leader | SignKind::Bars)))
    }

    /// What the tool that is on made with these clicks.
    pub(crate) fn drew(&self, kind: DrawKind, points: &[[f64; 2]]) -> canvas::Action<Message> {
        canvas::Action::publish(match kind {
            DrawKind::Sign(sign) => Message::AddSign(self.view.clone(), sign, points.to_vec()),
            DrawKind::BlockBase => Message::Block(super::blocks::BlockMessage::Make(self.view.clone(), points[0])),
            DrawKind::Block(n) => Message::Block(super::blocks::BlockMessage::Place(self.view.clone(), n, points[0])),
            _ => Message::AddShape(self.view.clone(), kind, kind.shape_lines(points)),
        })
        .and_capture()
    }

    /// The sign being placed, as it will be with the pointer at `aim`.
    pub(crate) fn draw_sign_ready(&self, frame: &mut Frame, screen: &Screen, clicked: &[[f64; 2]], aim: [f64; 2]) {
        let Some((sign, looks)) = &self.sign_ready else { return };
        let accent = self.palette.accent;
        let ink = [accent.r, accent.g, accent.b].map(|v| (v * 255.0).round() as u8);
        let mut points = clicked.to_vec();
        points.push(aim);
        if let Some(sign) = place::placed(sign, &points, self.scale / 1000.0, *looks) {
            let ops = edit::one(&crate::document::Document::default(), &sign, self.scale);
            // (over the drawing, not in place of it)
            let ops: Vec<_> = ops.into_iter().filter(|op| !matches!(op, crate::signs::Op::Mask(_))).collect();
            draw_art(frame, &edit::lit(&ops, ink), accent, Color::TRANSPARENT, &|q| self.px(screen, q), self.paper(screen, aim) / 1000.0);
        }
        for a in clicked.iter().filter_map(|q| self.px(screen, *q)) {
            frame.fill(&Path::circle(a, 3.0), accent);
        }
    }
}
