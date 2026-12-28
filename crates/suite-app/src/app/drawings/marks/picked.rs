//! The marks picked on a view: picking them, moving and removing them, their type and reference,
//! the text being typed, the crop of the view and a picture put on it.

use super::*;

impl App {
    /// The lines drawn on the view shown that are picked, each shape by its first line: the one
    /// picked by a click, and those a selection box took with it.
    pub fn lines_picked(&self) -> Vec<usize> {
        let (Some(view), Some(MarkPick::Line(first))) = (self.shown_view(), self.mark_pick) else { return Vec::new() };
        let own = self.document.view_lines(view).len();
        let mut picked: Vec<usize> = Vec::new();
        for k in std::iter::once(first).chain(self.more_marks.iter().copied()).filter(|k| *k < own) {
            let start = self.document.shape_of(view, k).0.start;
            if !picked.contains(&start) {
                picked.push(start);
            }
        }
        picked
    }

    /// Picks lines `lines` drawn on the view shown (none: lets a picked line go).
    pub fn set_lines_picked(&mut self, lines: Vec<usize>) {
        if lines.is_empty() {
            if matches!(self.mark_pick, Some(MarkPick::Line(_))) {
                self.mark_pick = None;
            }
            self.more_marks.clear();
            return;
        }
        self.mark_pick = Some(MarkPick::Line(lines[0]));
        self.more_marks = lines[1..].to_vec();
    }

    /// The dimensions and texts picked on the view shown: the one picked by a click, and those a
    /// selection box took.
    pub fn marks_picked(&self) -> Vec<MarkPick> {
        let (Some(view), Some(pick)) = (self.shown_view(), self.mark_pick) else { return Vec::new() };
        let dimensions = self.document.view_marks(view).map_or(0, |(d, _)| d.len());
        let notes = self.document.view_notes(view).map_or(0, |n| n.len());
        let mut picked = Vec::new();
        for mark in std::iter::once(pick).chain(self.boxed_marks.iter().copied()) {
            let there = match mark {
                MarkPick::Dimension(k) => k < dimensions,
                MarkPick::Note(k) => k < notes,
                _ => false,
            };
            if there && !picked.contains(&mark) {
                picked.push(mark);
            }
        }
        picked
    }

    /// Picks the lines, and the dimensions and texts, a selection box took.
    pub(crate) fn set_marks_picked(&mut self, lines: Vec<usize>, marks: Vec<MarkPick>) {
        if !matches!(self.mark_pick, Some(MarkPick::Section(_) | MarkPick::Image(_))) || !lines.is_empty() || !marks.is_empty() {
            self.mark_pick = marks.first().copied();
        }
        if !lines.is_empty() {
            self.set_lines_picked(lines);
        } else {
            self.more_marks.clear();
        }
        self.reference_target = None;
        self.modeller.dimension_value = None;
        self.modeller.dimension_type_name = None;
        // the field of a text shows the one picked
        if let (Some(MarkPick::Note(k)), Some(view)) = (self.mark_pick, self.shown_view()) {
            if let Some(note) = self.document.view_notes(view).and_then(|n| n.get(k)) {
                self.note_text = note.text.clone();
            }
        }
        self.boxed_marks = marks;
    }

    /// What can be changed of label `index` of floor plan `view`: its type, which way it stands, its
    /// leader, and the values of its element that are typed in the label.
    pub(super) fn label_rows(&self, view: &str, index: usize, p: Palette, l: Language) -> Element<'static, Message> {
        use crate::app::LabelChange as C;
        use crate::document::LabelField;
        let Some(label) = self.document.view_labels(view).get(index) else { return iced::widget::Column::new().into() };
        let path: Arc<str> = Arc::from(view);
        let hint = |t: &'static str| text(t).size(11).color(p.text_secondary);
        let send = |change: C| Message::ChangeLabel(path.clone(), index, change);
        let tool = |name: &'static str, on: bool, change: C| -> Element<'static, Message> {
            button(text(name).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(on, s)).on_press(send(change)).into()
        };
        let choices = |items: Vec<Element<'static, Message>>| Row::with_children(items).spacing(4).wrap();
        let names: Vec<String> = self.document.label_types().into_iter().map(|t| t.name).collect();
        let mine = names.iter().find(|n| **n == label.ty).cloned();
        let by_type = path.clone();
        let mut rows = iced::widget::Column::new().spacing(6).push(hint(l.text("Label", "Label"))).push(
            openaec_ui::design::a11y::menu::pick_list(names, mine, move |name| Message::ChangeLabel(by_type.clone(), index, C::Type(name))).text_size(12),
        );
        rows = rows.push(self.label_type_rows(&label.ty, p, l));
        for (field, value) in self.label_values(view, index) {
            let name = match field {
                LabelField::Name => l.text("Naam", "Name"),
                LabelField::Height => l.text("Hoogte (m)", "Height (m)"),
                LabelField::Grade => l.text("Sterkteklasse", "Strength class"),
                _ => l.text("Merk", "Mark"),
            };
            let typing = self.label_typed.as_ref().filter(|(v, k, f, _)| **v == *view && *k == index && *f == field).map(|(.., t)| t.clone());
            let shown = typing.unwrap_or(value);
            let (typed, given, done) = ((path.clone(), field.clone()), (path.clone(), field), shown.clone());
            rows = rows.push(hint(name)).push(crate::app::view_props::said_field(
                text_input("", &shown)
                    .on_input(move |t| Message::ChangeLabel(typed.0.clone(), index, C::Typing(typed.1.clone(), t)))
                    .on_submit(Message::ChangeLabel(given.0, index, C::Value(given.1, done)))
                    .size(12)
                    .padding([3, 6]),
                name,
                &shown,
            ));
        }
        use std::f64::consts::FRAC_PI_2;
        let turned = |angle: f64| label.angle.is_some_and(|a| (a - angle).abs() < 1e-6);
        rows = rows.push(hint(l.text("Stand", "Direction"))).push(choices(vec![
            tool(l.text("Volgens type", "By type"), label.angle.is_none(), C::Turn(None)),
            tool(l.text("Liggend", "Level"), turned(0.0), C::Turn(Some(0.0))),
            tool(l.text("Staand", "Upright"), turned(FRAC_PI_2), C::Turn(Some(FRAC_PI_2))),
        ]));
        rows = rows.push(hint(l.text("Aanwijslijn", "Leader"))).push(choices(vec![
            tool(l.text("Volgens type", "By type"), label.leader.is_none(), C::Leader(None)),
            tool(l.text("Met", "With"), label.leader == Some(true), C::Leader(Some(true))),
            tool(l.text("Zonder", "Without"), label.leader == Some(false), C::Leader(Some(false))),
        ]));
        rows.push(choices(vec![
            tool(l.text("Terug op zijn plek", "Back in place"), false, C::Home),
            tool(l.text("Label verwijderen", "Remove label"), false, C::Remove),
        ]))
        .into()
    }

    /// Removes the dimensions and texts picked on the view shown. False when none is.
    pub fn remove_marks_picked(&mut self) -> bool {
        // a label that is picked goes, and stays off when a rule placed it
        if let (Some(MarkPick::Note(k)), Some(view), None) = (self.mark_pick, self.shown_view().map(str::to_string), self.active_doc_sheet.as_ref()) {
            if let Some(index) = self.document.label_of_text(&view, k) {
                self.document.remove_label(&view, index);
                self.mark_pick = None;
                self.tag_plans();
                return true;
            }
        }
        let mut marks = self.marks_picked();
        let Some(view) = self.shown_view().map(str::to_string).filter(|_| !marks.is_empty() && self.active_doc_sheet.is_none()) else { return false };
        // from the last on, so the others keep their place
        marks.sort_unstable_by_key(|m| match m { MarkPick::Dimension(k) | MarkPick::Note(k) => std::cmp::Reverse(*k), _ => std::cmp::Reverse(0) });
        for mark in marks {
            match mark {
                MarkPick::Dimension(k) => { self.document.remove_dimension(&view, k); }
                MarkPick::Note(k) => { self.document.remove_note(&view, k); }
                _ => {}
            }
        }
        if !matches!(self.mark_pick, Some(MarkPick::Line(_))) {
            self.mark_pick = None;
        }
        self.boxed_marks.clear();
        true
    }

    /// What is drawn on the view shown that a selection box takes: the lines and shapes, each by
    /// its first line, and the dimensions and texts. Drawn to the right those that lie in it
    /// whole, to the left those it touches too.
    pub(crate) fn marks_in_box(&self, rect: (glam::Vec2, glam::Vec2), width: f32, height: f32) -> (Vec<usize>, Vec<MarkPick>) {
        let Some(marks) = self.marks_layer(self.theme.palette(), crate::app::standalone_language()) else { return Default::default() };
        let screen = marks.screen(Rectangle::new(Point::ORIGIN, Size::new(width.max(1.0), height.max(1.0))));
        let (lo, hi) = (rect.0.min(rect.1), rect.0.max(rect.1));
        let touching = rect.1.x < rect.0.x;
        let inside = |p: Point| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y;
        let corners = [Point::new(lo.x, lo.y), Point::new(hi.x, lo.y), Point::new(hi.x, hi.y), Point::new(lo.x, hi.y)];
        let crosses = |a: Point, b: Point, c: Point, d: Point| {
            let side = |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
            side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
        };
        let takes = |ends: &[(Point, Point)]| {
            let whole = !ends.is_empty() && ends.iter().all(|(a, b)| inside(*a) && inside(*b));
            whole || touching && ends.iter().any(|(a, b)| inside(*a) || inside(*b) || (0..4).any(|c| crosses(*a, *b, corners[c], corners[(c + 1) % 4])))
        };
        // (a view that is only looked at has nothing to pick)
        let mut drawn = Vec::new();
        for k in 0..marks.dimensions.len() {
            let mut lines: Vec<_> = marks.witness_lines(&screen, k).into_iter().flatten().map(|[a, b]| (a, b)).collect();
            lines.extend(marks.dimension_line(&screen, k));
            if takes(&lines) {
                drawn.push(MarkPick::Dimension(k));
            }
        }
        // the texts of its own: a tag goes with its element
        let texts = self.document.view_notes(&marks.view).map_or(0, |n| n.len());
        for k in 0..texts {
            let Some(b) = marks.note_box(&screen, k) else { continue };
            let c = [Point::new(b.x, b.y), Point::new(b.x + b.width, b.y), Point::new(b.x + b.width, b.y + b.height), Point::new(b.x, b.y + b.height)];
            if takes(&[(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])]) {
                drawn.push(MarkPick::Note(k));
            }
        }
        let own = marks.own_lines.min(marks.lines.len());
        let mut taken = Vec::new();
        let mut k = 0;
        while k < own {
            let run = marks.run_of(k);
            let ends: Vec<(Point, Point)> = marks.lines[run.start..run.end.min(own)].iter().filter_map(|g| marks.px(&screen, g[0]).zip(marks.px(&screen, g[1]))).collect();
            if (touching || ends.len() == run.len()) && takes(&ends) {
                taken.push(run.start);
            }
            k = run.end.max(k + 1);
        }
        (taken, drawn)
    }

    /// Removes the lines and shapes drawn on the view shown that are picked. False when none is.
    pub fn remove_lines_picked(&mut self) -> bool {
        let mut lines = self.lines_picked();
        let Some(view) = self.shown_view().map(str::to_string).filter(|_| !lines.is_empty() && self.active_doc_sheet.is_none()) else { return false };
        // from the last on, so the others keep their place
        lines.sort_unstable();
        for k in lines.into_iter().rev() {
            self.document.remove_view_line(&view, k);
        }
        self.mark_pick = None;
        self.more_marks.clear();
        true
    }

    pub fn reference_controls(&self, view: &str, index: usize, l: Language) -> Element<'static, Message> {
        use iced::widget::column;
        use openaec_ui::design::a11y::menu::pick_list;
        let path: Arc<str> = Arc::from(view);
        let target = (path.clone(), index);
        let armed = self.reference_target.as_ref() == Some(&target);
        let caption = if armed {
            l.text("Hulplijnen klaar", "Finish witness lines")
        } else {
            l.text("Hulplijnen bewerken", "Edit witness lines")
        };
        let mut controls = column![button(text(caption).size(12))
            .on_press(Message::ArmDimensionReference((!armed).then_some(target)))].spacing(4);
        if armed {
            controls = controls.push(text(l.text(
                "Klik een lijn of punt om een hulplijn toe te voegen, klik een hulplijn om hem weg te halen. Esc of Enter: klaar.",
                "Click a line or a point to add a witness line, click a witness line to take it away. Esc or Enter: done.",
            )).size(11));
        }
        if let Some(dimension) = self.document.view_marks(view).and_then(|(dims, _)| dims.get(index)) {
            // whether it follows the model, or stands where it was put
            if self.modeller.in_modeller {
                let held = dimension.holds_on();
                controls = controls.push(text(if held {
                    l.text("Vast aan het model: de meetpunten gaan mee met de elementen. Verplaatsen schuift de maatlijn.", "Fixed to the model: the points measured go with the elements. Move shifts the dimension line.")
                } else {
                    l.text("Los van het model: Verplaatsen neemt de hele maat mee.", "Loose from the model: Move takes the whole dimension along.")
                }).size(11));
                controls = controls.push(button(text(if held { l.text("Losmaken", "Release") } else { l.text("Vastmaken aan het model", "Fix to the model") }).size(12))
                    .on_press(Message::HoldDimension(path.clone(), index, !held)));
                // what it keeps as it is: the elements it holds on to move for it
                if held {
                    use crate::document::Keep;
                    let (equal, locked) = (dimension.keep() == Some(&Keep::Equal), matches!(dimension.keep(), Some(Keep::Locked(_))));
                    let check = |on: bool, label: &'static str, equal: bool| {
                        use openaec_ui::design::a11y::{node, Node, Role};
                        let path = path.clone();
                        node(iced::widget::checkbox(on).label(label).size(14).text_size(12).on_toggle(move |_| Message::KeepDimension(path.clone(), index, equal)), Node::new(Role::CheckBox, label).checked(on))
                    };
                    if dimension.references().count() > 2 {
                        controls = controls.push(check(equal, l.text("Gelijk verdelen (EQ)", "Divide equally (EQ)"), true));
                    }
                    controls = controls.push(check(locked, l.text("Vergrendeld: de maat blijft", "Locked: the dimension stays"), false));
                    if dimension.broken() {
                        controls = controls.push(text(l.text("De elementen kunnen deze maat niet volgen.", "The elements cannot follow this dimension.")).size(11));
                    }
                }
            }
            let choices: Vec<_> = dimension.references().enumerate().map(|(i, (at, _))| ReferenceChoice(i, at)).collect();
            if choices.len() > 2 {
                controls = controls.push(button(text(l.text("Totaalmaat buiten ketting", "Add outside overall dimension")).size(12))
                    .on_press(Message::AddChainTotal(path.clone(), index)));
                controls = controls.push(pick_list(choices, None::<ReferenceChoice>, move |r|
                    Message::RemoveDimensionReference(path.clone(), index, r.0))
                    .placeholder(l.text("Hulplijn verwijderen...", "Remove witness line...")).text_size(12));
            }
        }
        controls.into()
    }

    /// The type of dimension `index` of `view` in the pane: its name, the unit and the decimals of
    /// its figure, its end marks, its letters. A change counts for every dimension of the type.
    pub fn dimension_type_controls(&self, view: &str, index: usize, p: Palette, l: Language) -> Element<'static, Message> {
        use iced::widget::column;
        use openaec_ui::design::a11y::menu::pick_list;
        let Some(at) = self.document.view_marks(view).and_then(|(d, _)| d.get(index)).map(|d| d.style) else { return iced::widget::Space::new().into() };
        let style = self.document.dimension_style(at);
        let hint = |words: String| text(words).size(11).color(p.text_secondary);
        let line = |name: &'static str, field: Element<'static, Message>| -> Element<'static, Message> {
            iced::widget::row![container(text(name).size(12).color(p.text_secondary)).width(92), field].spacing(4).align_y(Center).into()
        };
        let ticks = [
            Said(Tick::Slash, l.text("Streepje", "Slash")),
            Said(Tick::Arrow, l.text("Pijl", "Arrow")),
            Said(Tick::Dot, l.text("Stip", "Dot")),
            Said(Tick::Ring, l.text("Ring", "Ring")),
            Said(Tick::None, l.text("Geen eindteken", "No end mark")),
        ];
        let units = DimensionUnit::ALL.map(|u| Said(u, u.key()));
        let decimals: Vec<Said<u8>> = ["0", "1", "2", "3"].into_iter().zip(0..).map(|(word, n)| Said(n, word)).collect();
        let reads = [Said(false, l.text("Horizontaal", "Horizontal")), Said(true, l.text("Langs de maatlijn", "Along the line"))];
        let face = style.font_family.as_deref().and_then(|f| DIMENSION_FACES.into_iter().find(|k| *k == f));
        // the standard type keeps its name: a dimension that names no type has it
        let name: Element<'static, Message> = if at == 0 {
            text(style.name.clone()).size(12).into()
        } else {
            let now = self.modeller.dimension_type_name.as_ref().unwrap_or(&style.name);
            crate::app::view_props::said_field(text_input("", now).on_input(Message::DimensionTypeName).on_submit(Message::DimensionTypeNameApply).size(12).padding([3, 6]), l.text("Naam", "Name"), now).into()
        };
        let step = |word: &'static str, edit: LookEdit| button(text(word).size(12)).padding([3, 8]).style(move |_, s| p.ribbon_button(false, s)).on_press(Message::DimensionLook(edit));
        let height = style.font_size_pt.map_or_else(|| crate::document::millimetres_text(style.size, 1), |pt| format!("{pt:.1} pt"));
        column![
            hint(l.text("Maattype (geldt voor alle maten van dit type)", "Dimension type (counts for every dimension of this type)").to_string()),
            line(l.text("Naam", "Name"), name),
            line(l.text("Eenheid", "Unit"), pick_list(units.to_vec(), units.into_iter().find(|u| u.0 == style.unit), |u| Message::DimensionLook(LookEdit::Unit(u.0))).text_size(12).into()),
            line(l.text("Decimalen", "Decimals"), pick_list(decimals.clone(), decimals.into_iter().find(|d| d.0 == style.decimals), |d| Message::DimensionLook(LookEdit::Decimals(d.0))).text_size(12).into()),
            line(l.text("Eindteken", "End mark"), pick_list(ticks.to_vec(), ticks.into_iter().find(|t| t.0 == style.tick), |t| Message::DimensionLook(LookEdit::Tick(t.0))).text_size(12).into()),
            line(l.text("Lettertype", "Typeface"), pick_list(DIMENSION_FACES.to_vec(), face, |f| Message::DimensionLook(LookEdit::Font(f))).placeholder(l.text("Standaard", "Default")).text_size(12).into()),
            line(l.text("Letterhoogte", "Text height"), iced::widget::row![step("A−", LookEdit::Smaller), text(height).size(12), step("A+", LookEdit::Larger)].spacing(6).align_y(Center).into()),
            line(l.text("Cijfers", "Figures"), pick_list(reads.to_vec(), reads.into_iter().find(|r| r.0 == style.aligned_text), |r| Message::DimensionLook(LookEdit::Aligned(r.0))).text_size(12).into()),
            self.dimension_size_rows(style, p, l),
        ].spacing(6).into()
    }

    /// Enter in the name of the picked dimension's type: the type is called that, unless another
    /// is.
    pub fn apply_dimension_type_name(&mut self) {
        let Some(name) = self.modeller.dimension_type_name.take() else { return };
        let Some((view, k)) = self.picked_dimension() else { return };
        if let Some(at) = self.document.view_marks(&view).and_then(|(d, _)| d.get(k)).map(|d| d.style) {
            self.document.rename_dimension_style(at, &name);
        }
    }

    /// Moves what is picked on the view with `pick`: all a selection box took, when that is among it.
    pub fn shift_marks(&mut self, view: &str, pick: MarkPick, d: [f64; 2]) {
        self.shift_mark(view, pick, d);
        let others = self.marks_picked();
        if others.contains(&pick) || matches!(pick, MarkPick::Line(_)) {
            for other in others.into_iter().filter(|m| *m != pick) {
                self.shift_mark(view, other, d);
            }
            if !matches!(pick, MarkPick::Line(_)) {
                if let Some(first) = self.lines_picked().first().copied() {
                    self.shift_mark(view, MarkPick::Line(first), d);
                }
            }
        }
    }

    pub fn shift_mark(&mut self, view: &str, pick: MarkPick, d: [f64; 2]) {
        if !d.iter().all(|v| v.is_finite()) { return; }
        let translate = |q: [f64; 2]| [q[0]+d[0],q[1]+d[1]];
        match pick {
            MarkPick::Line(k) => {
                let mut picked = self.lines_picked();
                if picked.is_empty() { picked.push(k); }
                for index in picked {
                    let run = self.document.shape_of(view,index).0;
                    self.document.map_view_lines(view,run,false,&translate);
                }
            }
            MarkPick::Dimension(k) => {
                if let Some(dim) = self.document.dimension_mut(view,k) { dim.shift(d); }
            }
            MarkPick::Note(k) => {
                let Some(notes) = self.document.view_notes(view) else { return };
                if let Some(n) = notes.get(k) {
                    self.document.move_note(view, k, translate(n.at));
                } else if let Some(tag) = self.document.view_tags(view).get(k - notes.len()) {
                    if self.document.move_view_tag(view, k, translate(tag.at)) { self.tag_plans(); }
                }
            }
            MarkPick::Section(_) => {}
            MarkPick::Sign(k) => {
                if let Some(sign) = self.document.view_signs(view).get(k).map(|s| crate::signs::edit::mapped(s, &translate)) {
                    self.document.set_sign(view, k, sign);
                }
            }
            MarkPick::Fill(k) => {
                if let Some(mut fill) = self.document.own_fills(view).get(k).cloned() {
                    fill.loops.iter_mut().flatten().for_each(|q| *q = translate(*q));
                    self.document.set_fill(view, k, Some(fill));
                }
            }
            MarkPick::Crop => {
                if let Some((lo, hi)) = self.document.crop_region(view) {
                    if self.document.set_crop_region(view, (translate(lo), translate(hi))) {
                        self.tag_plans();
                        self.fit_plan_section(view);
                    }
                }
            }
            MarkPick::Image(k) => {
                if let Some([lo, hi]) = self.document.view_images(view).get(k).map(|i| i.bounds) {
                    self.document.place_view_image(view, k, [translate(lo), translate(hi)]);
                }
            }
        }
    }

    /// Picks a dimension or text of the view shown; a picked text's wording can then be edited.
    pub fn pick_mark(&mut self, pick: Option<MarkPick>) {
        if pick.is_some() {
            self.sel.set(None);
            self.selection_changed();
        }
        self.reference_target = None;
        self.mark_pick = pick;
        self.note_edit = self.note_edit.filter(|k| pick == Some(MarkPick::Note(*k)));
        if pick.is_some() {
            self.let_go_level();
        }
        self.more_marks.clear();
        self.boxed_marks.clear();
        self.modeller.dimension_value = None;
        self.modeller.mark_typed = None;
        self.modeller.dimension_typed = None;
        self.modeller.figure_typed = None;
        self.modeller.dimension_type_name = None;
        if let (Some(MarkPick::Note(k)), Some(view)) = (pick, self.shown_view()) {
            if let Some(note) = self.document.view_notes(view).and_then(|n| n.get(k)) {
                self.note_text = note.text.clone();
            }
        }
    }

    /// Types into text `k` of the view shown where it stands: it is picked, and a field over it
    /// holds its wording, all of it selected. A tag says what its element says, so it has none.
    pub fn edit_note(&mut self, k: usize) -> iced::Task<Message> {
        self.pick_mark(Some(MarkPick::Note(k)));
        let own = self.shown_view().and_then(|view| self.document.view_notes(view)).is_some_and(|n| n.get(k).is_some_and(|n| !n.level));
        if !own || !self.annotates {
            return iced::Task::none();
        }
        self.note_edit = Some(k);
        iced::widget::operation::focus(NOTE_FIELD).chain(iced::widget::operation::select_all(NOTE_FIELD))
    }

    /// The field over the text typed into where it stands: as wide as the text and a little more.
    pub fn note_edit_field(&self, p: Palette, l: Language) -> Option<Element<'_, Message>> {
        let k = self.note_edit.filter(|k| self.mark_pick == Some(MarkPick::Note(*k)))?;
        let marks = self.marks_layer(p, l)?;
        let (w, h) = (self.viewport_size.0.max(1.0), self.viewport_size.1.max(1.0));
        let screen = marks.screen(Rectangle::new(Point::ORIGIN, iced::Size::new(w, h)));
        let on = marks.note_box(&screen, k)?;
        let size = on.height.clamp(12.0, 28.0);
        let width = (on.width + 4.0 * size).clamp(140.0, (w - 8.0).max(140.0));
        let left = (on.x - 6.0).clamp(0.0, (w - width).max(0.0));
        let top = (on.y + (on.height - size) / 2.0 - 5.0).clamp(0.0, (h - size - 12.0).max(0.0));
        let field = text_input(l.text("Tekst", "Text"), &self.note_text)
            .id(NOTE_FIELD)
            .on_input(Message::NoteText)
            .on_submit(Message::NoteEditDone)
            .size(size)
            .padding([4, 6])
            .width(width);
        Some(container(field).padding(iced::Padding { top, left, ..iced::Padding::ZERO }).into())
    }

    /// The crop of the view shown, if it has one.
    pub fn shown_crop(&self) -> Option<([f64; 2], [f64; 2])> {
        self.document.view_marks(self.shown_view()?).and_then(|(_, crop)| crop)
    }

    /// The frame of the crop of the view shown: what it is cropped to, or the frame it keeps
    /// while it shows all there is.
    pub fn shown_crop_region(&self) -> Option<([f64; 2], [f64; 2])> {
        self.document.crop_region(self.shown_view()?)
    }

    /// Crops the view shown, or shows all of it again. Its frame stays with the view either
    /// way: cropped anew it has the crop it had. A view never cropped gets a frame about all it
    /// draws, to drag in from there; its frame then stands to be seen.
    pub fn toggle_crop_view(&mut self) {
        self.crop_view_shown(self.shown_crop().is_none());
    }

    /// The same, to what is asked: cropped (`on`) or all of it.
    pub fn crop_view_shown(&mut self, on: bool) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        // about what its cut draws; a plan not cut yet: about the model
        let drawn = self.cuts.get(&view).and_then(|c| c.extent).map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
        let model = || {
            self.document.plan(&view)?;
            let b = crate::app::SectionBox::around(&self.world_bounds()?);
            Some(([f64::from(b.min.x), f64::from(b.min.y)], [f64::from(b.max.x), f64::from(b.max.y)]))
        };
        let about = drawn.or_else(model).map(|(lo, hi)| (lo.map(|v| v - CROP_MARGIN), hi.map(|v| v + CROP_MARGIN)));
        let first = on && self.document.crop_region(&view).is_none();
        if self.document.crop_view(&view, on, about) {
            self.crop_shown |= first;
            self.tag_plans();
            self.fit_plan_section(&view);
        }
    }

    /// Asks for an image (PNG or JPEG) to lay on the floor plan shown, or for a drawing (DWG,
    /// DXF, PDF) to lay under its level.
    pub fn insert_image(&mut self) -> iced::Task<Message> {
        let Some(view) = self.shown_view().filter(|v| self.document.plan(v).is_some()).map(Arc::<str>::from) else { return iced::Task::none() };
        let level: Arc<str> = self.document.plan(&view).map(|p| Arc::from(p.level.as_str())).unwrap_or_else(|| Arc::from(""));
        let dialog = crate::app::dialog_titled("Insert").add_filter("PNG, JPEG, PDF, DWG, DXF", &["png", "jpg", "jpeg", "pdf", "dwg", "dxf"]);
        crate::app::ask(
            dialog,
            move |dialog| async move {
                let file = dialog.pick_file().await?;
                let name = file.file_name();
                let bytes = file.read().await;
                let lower = name.to_ascii_lowercase();
                Some(if [".png", ".jpg", ".jpeg"].iter().any(|e| lower.ends_with(e)) {
                    Message::ImageRead(view, bytes)
                } else {
                    // a drawing: its lines under the level of the plan, as from the Levels tab
                    Message::UnderlayRead(level, name.clone(), crate::underlay::read(&name, &bytes))
                })
            },
            std::convert::identity,
        )
        .and_then(iced::Task::done)
    }

    /// Lays the image read on `view`: in the middle of what the view shows, as large as it is on
    /// paper at 96 dots an inch at the view's scale, and picked, to move and size from there.
    pub fn image_read(&mut self, view: &str, bytes: Vec<u8>) {
        let middle = [f64::from(self.camera.target.x), f64::from(self.camera.target.y)];
        // its bounds are given once its pixels are known
        let image = match crate::raster::PlacedImage::new(bytes, [[0.0, 0.0], [1.0, 1.0]]) {
            Ok(image) => image,
            Err(e) => {
                self.status = crate::app::Status::Error(e);
                return;
            }
        };
        let scale = self.document.view_scale(view).unwrap_or(crate::document::SHEET_SCALE);
        let per_pixel = 0.0254 / 96.0 * scale;
        let (w, h) = (f64::from(image.pixels[0]) * per_pixel, f64::from(image.pixels[1]) * per_pixel);
        let bounds = [[middle[0] - w / 2.0, middle[1] - h / 2.0], [middle[0] + w / 2.0, middle[1] + h / 2.0]];
        let Some(k) = self.document.add_view_image(view, image) else { return };
        self.document.place_view_image(view, k, bounds);
        if self.shown_view() == Some(view) {
            self.pick_mark(Some(MarkPick::Image(k)));
        }
    }

    /// Removes what is picked on the view shown.
    pub fn remove_mark(&mut self) {
        let Some(view) = self.shown_view().map(str::to_string) else { return };
        match self.mark_pick.take() {
            Some(MarkPick::Dimension(k)) => {
                self.document.remove_dimension(&view, k);
            }
            Some(MarkPick::Note(k)) => {
                self.document.remove_note(&view, k);
            }
            Some(MarkPick::Line(k)) => {
                self.document.remove_view_line(&view, k);
            }
            Some(MarkPick::Image(k)) => {
                self.document.remove_view_image(&view, k);
            }
            Some(MarkPick::Sign(k)) => {
                self.document.remove_sign(&view, k);
            }
            Some(MarkPick::Fill(k)) => {
                self.document.set_fill(&view, k, None);
            }
            // (the view shows all again, and cropped anew it has this crop)
            Some(MarkPick::Crop) => {
                if self.shown_crop().is_some() {
                    self.toggle_crop_view();
                }
            }
            // a section is removed with its own button, not with Delete over its mark
            Some(pick @ MarkPick::Section(_)) => self.mark_pick = Some(pick),
            None => {}
        }
    }
}
