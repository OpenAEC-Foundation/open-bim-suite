//! A sheet as its canvas draws it, and the workspace of a sheet or of the booklet.

use super::*;

impl App {
    /// The sheet shown, as its canvas draws it.
    pub fn paper_drawing(&self, p: Palette, l: Language) -> Option<PaperDrawing> {
        self.paper_drawing_of(self.active_doc_sheet.as_ref()?, p, l)
    }

    /// Sheet `path` as its canvas draws it, with the tools and picks of the sheet's tab.
    pub(crate) fn paper_drawing_of(&self, path: &str, p: Palette, l: Language) -> Option<PaperDrawing> {
        let sheet = self.document.sheet(path)?;
        let placed = sheet
            .views
            .iter()
            .map(|v| {
                let marks = self.document.view_marks(&v.plan);
                Placed {
                    name: self.document.view_name(&v.plan).unwrap_or_default().to_string(),
                    plan: Arc::from(v.plan.as_str()),
                    cut: self.cuts.get(&v.plan).filter(|_| !self.document.view_presentation(&v.plan)["legend"].is_object()).cloned(),
                    origin: self.document.view_origin(&v.plan),
                    fills: crate::drawing2d::view_polygons(&self.document, &v.plan),
                    image: self.document.plan(&v.plan).and_then(|p| p.orthophoto.as_ref()).and_then(|p| p.image.placed(marks.and_then(|(_, c)| c), |q| q))
                        .or_else(|| self.cuts.get(&v.plan)?.shade.as_ref()?.placed(marks.and_then(|(_, c)| c), |q| q)),
                    images: self.document.view_images(&v.plan).iter().filter_map(|i| i.placed(marks.and_then(|(_, c)| c), |q| q)).collect(),
                    dimensions: self.document.view_dimensions(&v.plan).to_vec(),
                    notes: self.document.view_notes(&v.plan).unwrap_or(&[]).iter().chain(self.document.view_tags(&v.plan)).cloned().collect(),
                    pens: self.document.detail_pens(&v.plan),
                    lines: self.document.view_lines(&v.plan).iter().chain(self.document.view_symbols(&v.plan)).copied().collect(),
                    crop: marks.and_then(|(_, c)| c),
                    art: crate::signs::art(&self.document, &v.plan, v.scale, &self.view_datums(&v.plan)),
                    marks_crop: self.document.marks_crop(&v.plan),
                    datums: if crate::signs::has_look(&self.document, &v.plan) { Vec::new() } else { self.view_datums(&v.plan) },
                    frame: if self.cuts.get(&v.plan).is_some_and(|c| crate::drawing::drawn(c).next().is_some()) { self.document.view_has_sheet_frame(&v.plan) } else { self.document.view_has_sheet_caption(&v.plan) },
                    caption: self.document.placed_view_has_title(v),
                    title: self.document.placed_caption(v),
                    title_type: self.document.view_title_type_of(v).clone(),
                    title_words: self.document.placed_title_words(v),
                    schedule: self.document.view_presentation(&v.plan)["schedule"].is_object(),
                    shapes: self.document.view_shapes(&v.plan).to_vec(),
                    is_plan: self.document.plan(&v.plan).is_some(),
                    clears_texts: self.document.clears_texts(&v.plan),
                    sections: crate::drawing2d::plan_sections(&self.document, &v.plan),
                    rules: self.view_rules_at(&v.plan, v.scale),
                }
            })
            .collect();
        let carrying = self.dragging_view.as_ref().and_then(|v| {
            let name = self.document.view_name(v)?.to_string();
            Some((v.clone(), name, self.cuts.get(&**v).and_then(|c| c.extent)))
        });
        Some(PaperDrawing {
            zoom: self.sheet_zoom,
            pan: self.sheet_pan,
            keys: LayerKeys { made: crate::drawing::Stamp::new(), ..LayerKeys::default() },
            block: crate::title_block::title_block(&self.document, sheet, &self.house),
            typing: self.title_typing.as_ref().filter(|(at, ..)| **at == *path).map(|(_, field, _)| *field),
            sheet: sheet.clone(),
            styles: self.document.dimension_styles().to_vec(),
            placed,
            palette: p,
            key: Arc::from(path),
            tool: self.dimension_tool,
            reference_pick: match (self.sheet_pick, &self.reference_target) {
                (Some(SheetPick::Dimension(i, k)), Some((path, index)))
                    if k == *index && sheet.views.get(i).is_some_and(|v| v.plan == path.as_ref()) => Some((i, k)),
                _ => None,
            },
            section_tool: self.section_tool,
            word: l.text("Doorsnede", "Section"),
            pick: self.sheet_pick,
            picks: if self.active_doc_sheet.as_deref() == Some(path) { self.picked_on_sheet() } else { Vec::new() },
            adds: self.modifiers.shift() || self.modifiers.command(),
            empty: l.text("niets gesneden", "nothing cut").to_string(),
            carrying,
            noting: self.note_tool.then(|| self.note_to_place(l)),
            booklet: false,
        })
    }

    /// Sheet `path` as a page of the booklet: whole, without the tools of a sheet's tab.
    pub fn booklet_page(&self, path: &str, p: Palette, l: Language) -> Option<PaperDrawing> {
        let mut drawing = self.paper_drawing_of(path, p, l)?;
        drawing.zoom = 1.0;
        drawing.pan = [0.0; 2];
        drawing.tool = false;
        drawing.section_tool = false;
        drawing.reference_pick = None;
        drawing.pick = None;
        drawing.picks.clear();
        drawing.carrying = None;
        drawing.noting = None;
        drawing.booklet = true;
        Some(drawing)
    }

    /// The workspace of a sheet's tab: the sheet alone. Everything of the sheet, and what a tool
    /// on waits for, is in the right pane (see [`App::sheet_properties`]) and in the ribbon.
    pub fn doc_sheet_workspace(&self, p: Palette, l: Language) -> Option<Element<'_, Message>> {
        if self.booklet.shown {
            return Some(self.booklet_workspace(p, l));
        }
        let path = self.active_doc_sheet.as_ref()?;
        self.document.sheet(path)?;
        let drawing = self.sheet_shown(path, p, l)?;
        let agents = self.crew_overlay().map(|o| canvas_widget(o).width(Fill).height(Fill));
        Some(iced::widget::stack![paper_canvas(drawing, p, Some(l).filter(|_| !self.crew.films_view()))].push(agents).into())
    }

    /// The sheet of the tab as it is drawn now: the drawing of the frame before when the sheet
    /// was only moved or zoomed since, else gathered from the document.
    pub fn sheet_shown(&self, path: &str, p: Palette, l: Language) -> Option<Arc<PaperDrawing>> {
        if self.crew.busy() {
            let mut drawing = self.paper_drawing(p, l)?;
            // what the agents still have to place
            let there: Vec<bool> = (0..drawing.placed.len()).map(|i| self.crew.placed_shown(path, i)).collect();
            let (mut a, mut b) = (there.iter(), there.iter());
            drawing.placed.retain(|_| a.next().copied().unwrap_or(true));
            drawing.sheet.views.retain(|_| b.next().copied().unwrap_or(true));
            return Some(Arc::new(drawing));
        }
        let kept = self.sheet_kept.take(l).filter(|d| {
            *d.key == *path && d.palette == p && self.document.sheet(path) == Some(&d.sheet)
                && d.placed.iter().all(|v| v.cut.as_ref().is_none_or(|cut| self.cuts.get(&*v.plan).is_some_and(|now| Arc::ptr_eq(cut, now))))
        });
        let kept = kept.and_then(|mut drawing| {
            // (the frame before is gone; were it not, the sheet is gathered anew)
            let shown = Arc::get_mut(&mut drawing)?;
            (shown.zoom, shown.pan) = (self.sheet_zoom, self.sheet_pan);
            Some(drawing)
        });
        let drawing = match kept {
            Some(drawing) => drawing,
            None => Arc::new(self.paper_drawing(p, l)?),
        };
        self.sheet_kept.keep(drawing.clone(), l);
        Some(drawing)
    }

    /// The booklet's tab: every sheet of the document under the one before, each with its title
    /// block to type into; the wheel scrolls through them.
    pub(crate) fn booklet_workspace(&self, p: Palette, l: Language) -> Element<'_, Message> {
        use iced::widget::{column, responsive, scrollable};
        let paths: Vec<String> = self.document.sheets().iter().map(|s| s.path.clone()).collect();
        if paths.is_empty() {
            return container(text(l.text("Nog geen tekenbladen", "No sheets yet")).size(13).color(p.text_muted)).center(Fill).into();
        }
        responsive(move |size| {
            let pages = paths.iter().filter_map(|path| {
                let drawing = self.booklet_page(path, p, l)?;
                let paper = drawing.sheet.paper;
                let width = f64::from(size.width - 24.0).max(200.0);
                let height = ((width - 2.0 * f64::from(MARGIN)) * paper[1] / paper[0] + 2.0 * f64::from(MARGIN)) as f32;
                Some(container(paper_canvas(Arc::new(drawing), p, None)).height(height).width(Fill).into())
            });
            scrollable(column(pages).spacing(12).padding([12, 0])).height(Fill).width(Fill).into()
        })
        .into()
    }
}
