//! The commands that annotate a drawing.

use super::*;

impl Studio {
    /// Dimensions, texts, marks and sections on the drawing shown, and the views made from it.
    pub(super) fn annotate_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        // dimensions, texts and sections in the floor plan or on the sheet shown
        let (annotatable, sections) = app.annotatable();
        let in_scene = app.modeller.in_modeller && app.can_walk();
        let dimension_on = if in_scene { app.measure.tool == Some(Tool::Dimension) } else { app.dimension_tool && annotatable };
        list.push(
            Command::new("annotate.dimension", l.text("Maatvoering", "Dimension"), go(Message::DimensionTool(!dimension_on)))
                .icon(small("draw.dimension"), large("draw.dimension"))
                .toggle(dimension_on)
                .enabled(annotatable || (in_scene && app.modeller.edit.is_none() && app.modeller.grid_edit.is_none() && app.modeller.sketch.is_none())),
        );
        // the standard dimensions of the drawing view shown
        let plan_shown = app.shown_drawing();
        list.push(
            Command::new(
                "annotate.standard-dimensions",
                l.text("Standaard maatvoering", "Standard dimensions"),
                plan_shown.clone().map_or(Msg::Dialog(None), |v| go(Message::StandardDimensions(v))),
            )
            .icon(small("draw.dimension"), large("draw.dimension"))
            .enabled(plan_shown.is_some()),
        );
        for kind in crate::app::DrawKind::ALL.into_iter().chain(crate::app::DrawKind::signs()) {
            let icon = kind.icon();
            let on = app.draw_tool == Some(kind);
            let drawable = app.shown_drawing().is_some();
            list.push(Command::new(kind.command(), kind.label(l), go(Message::DrawTool(Some(kind)))).icon(small(icon), large(icon)).toggle(on && drawable).enabled(drawable));
        }
        list.push(
            Command::new("annotate.component", l.text("2D-component", "2D component"), app.component_tool().map_or(Msg::Dialog(None), |kind| go(Message::DrawTool(Some(kind)))))
                .icon(small("draw.component"), large("draw.component"))
                .detail(l.text("Plaatst een 2D-component uit de bibliotheek op de tekening: kies hem rechts en klik waar hij komt.", "Places a 2D component of the library on the drawing: choose it on the right and click where it comes."))
                .toggle(matches!(app.draw_tool, Some(crate::app::DrawKind::Component(_))) && app.shown_drawing().is_some())
                .enabled(app.shown_drawing().is_some()),
        );
        {
            use crate::app::drawings::blocks::BlockMessage;
            let placing = matches!(app.draw_tool, Some(crate::app::DrawKind::Block(_)));
            list.push(
                Command::new("draw.block", l.text("Blok maken", "Make block"), go(Message::Block(BlockMessage::Begin)))
                    .icon(small("section.fit-selection"), large("section.fit-selection"))
                    .detail(l.text("Maakt van de gekozen lijnen en vormen een blok: klik daarna het basispunt. Dubbelklik op een blok om het in een eigen tabblad aan te passen; alle plaatsingen volgen.", "Makes a block of the lines and shapes picked: click its base point next. Double click on a block to change it in a tab of its own; every placement follows."))
                    .toggle(app.draw_tool == Some(crate::app::DrawKind::BlockBase))
                    .enabled(app.block_can_begin() || app.draw_tool == Some(crate::app::DrawKind::BlockBase)),
            );
            list.push(
                Command::new("draw.block-insert", l.text("Blok invoegen", "Insert block"), go(Message::Block(BlockMessage::Tool(None))))
                    .icon(small("view.saved"), large("view.saved"))
                    .detail(l.text("Plaatst een blok bij elke klik; kies rechts welk.", "Places a block at every click; choose which on the right."))
                    .toggle(placing)
                    .enabled(app.shown_drawing().is_some() && !app.document.blocks().is_empty()),
            );
        }
        list.push(
            Command::new("annotate.image", l.text("Afbeelding invoegen", "Insert image"), go(Message::InsertImage))
                .icon(small("view.saved"), large("view.saved"))
                .detail(l.text("Legt een PNG of JPEG op de plattegrond: sleep hem op zijn plek, een hoek maakt hem groter of kleiner. Een PDF, DWG of DXF komt als onderlegger op het niveau.", "Lays a PNG or JPEG on the floor plan: drag it into place, a corner sizes it. A PDF, DWG or DXF goes under the level as an underlay."))
                .enabled(app.shown_view().is_some_and(|v| app.document.plan(v).is_some())),
        );
        let level = app.shown_view().and_then(|v| app.document.plan(v)).map(|v| std::sync::Arc::<str>::from(v.level.as_str()));
        list.push(
            Command::new("annotate.underlay", l.text("Onderlegger", "Underlay"), level.clone().map_or(Msg::Dialog(None), |level| go(Message::AddUnderlay(level))))
                .icon(small("file.import"), large("file.import"))
                .detail(l.text("Legt een PDF, DWG of DXF onder de plattegrond, op zijn niveau.", "Lays a PDF, DWG or DXF under the floor plan, on its level."))
                .enabled(level.is_some())
                .dialog(),
        );
        list.push(
            Command::new("annotate.text", l.text("Tekst", "Text"), go(Message::NoteTool(!app.note_tool)))
                .icon(small("draw.text"), large("draw.text"))
                .toggle(app.note_tool && !app.level_tool && annotatable)
                .enabled(annotatable),
        );
        for (id, all, nl, en) in [("annotate.label", false, "Label", "Label"), ("annotate.label-all", true, "Label per soort", "Label all of a kind")] {
            list.push(
                Command::new(id, l.text(nl, en), go(Message::LabelTool(Some(all))))
                    .icon(small("draw.text"), large("draw.text"))
                    .toggle(app.label_tool == Some(all) && plan_shown.as_deref().is_some_and(|v| app.document.takes_labels(v)))
                    .enabled(plan_shown.as_deref().is_some_and(|v| app.document.takes_labels(v))),
            );
        }
        list.push(
            Command::new("annotate.level", l.text("Peilmaat", "Level mark"), go(Message::LevelTool(!(app.note_tool && app.level_tool))))
                .icon(small("resource.level"), large("resource.level"))
                .toggle(app.note_tool && app.level_tool && annotatable)
                .enabled(annotatable),
        );
        list.push(
            Command::new("project.isometric", l.text("Isometrie", "Isometric"), go(Message::NewIsometric(l.text("Isometrie", "Isometric")))).icon(small("view.isometric"), large("view.isometric")).enabled(loaded)
                .detail(l.text("Maakt een isometrie van het model, om op een blad te zetten", "Makes an isometric view of the model, to place on a sheet")),
        );
        list.push(
            Command::new("project.empty-view", l.text("Leeg aanzicht", "Empty view"), go(Message::NewEmptyView(l.text("Leeg aanzicht", "Empty view"), false))).icon(small("drawing.sheet-new"), large("drawing.sheet-new")).enabled(!app.document.levels().is_empty())
                .detail(l.text("Een weergave zonder model, om een renvooi of een toelichting op te tekenen.", "A view without the model, to draw a legend or a note on.")),
        );
        list.push(
            Command::new("schedule.own", l.text("Eigen staat", "Own schedule"), go(Message::OwnSchedule(crate::app::common::own_schedules::OwnScheduleMessage::New))).icon(small("panel.schedules"), large("panel.schedules")).enabled(loaded && !app.document.levels().is_empty())
                .detail(l.text("Een tabel van de elementen die je kiest, met eigen kolommen, formules, gelijke rijen samen en een totaal; hij kan op een blad en naar Excel.", "A table of the elements you choose, with columns of your own, formulas, equal rows grouped and a total; it goes on a sheet and to Excel.")),
        );
        list.push(
            Command::new("project.lap-table", l.text("Renvooi wapening", "Reinforcement legend"), go(Message::NewEmptyView(l.text("Renvooi wapening", "Reinforcement legend"), true))).icon(small("view.grid"), large("view.grid")).enabled(!app.document.levels().is_empty())
                .detail(l.text("De tabel met overlappingslengten; de lengten vul je zelf in.", "The table of lap lengths; you fill in the lengths yourself.")),
        );
        list.push(
            Command::new("annotate.section", l.text("Doorsnede", "Section"), go(Message::SectionTool(!app.section_tool)))
                .icon(small("drawing.section"), large("drawing.section"))
                .toggle(app.section_tool && !app.camera_tool && sections)
                .enabled(sections),
        );
        list.push(
            Command::new("annotate.camera", l.text("Camera", "Camera"), go(Message::CameraTool(!(app.camera_tool && app.section_tool))))
                .icon(small("view.isometric"), large("view.isometric"))
                .toggle(app.camera_tool && app.section_tool && sections)
                .enabled(sections)
                .detail(l.text("Een perspectief op ooghoogte: klik op de plattegrond waar je staat en waar je naar kijkt.", "A perspective at eye height: click on the floor plan where you stand and what you look at.")),
        );
        list.push(
            Command::new("project.dependent-view", l.text("Afhankelijke weergave", "Dependent view"), go(Message::NewDependentView))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .enabled(app.shown_view().is_some_and(|v| app.document.plan(v).is_some() || app.document.section(v).is_some()))
                .detail(l.text("Een deel van deze weergave met een eigen uitsnede; maten, teksten en uiterlijk blijven overal gelijk.", "A part of this view with a crop of its own; dimensions, texts and look stay the same on all.")),
        );
    }
}
