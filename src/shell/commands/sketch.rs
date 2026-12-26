//! The commands of the sketch and of free modelling.

use super::*;

impl Studio {
    /// The sketch that is open: its drawing tools, and how it ends.
    pub(super) fn sketch_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        // the sketch that is open: its drawing tools, and how it ends (their two letters, Tab and
        // Esc do the same); on the Sketch tab of the ribbon while it lasts, not over the view
        let sketch_tool = app.modeller.sketch.as_ref().map(|s| s.tool);
        let sketching = sketch_tool.is_some();
        let stair_sketch = app.modeller.sketch.as_ref().is_some_and(|s| s.stair);
        use suite_modeller::sketch::SketchTool;
        let sketch_tools: [(&'static str, &str, &str, SketchTool, &'static str); 11] = [
            ("sketch.pick", l.text("Kiezen", "Pick"), l.text("Kiest een lijn van de schets; slepen verplaatst een punt", "Picks a line of the sketch; dragging moves a point"), SketchTool::Pick, "view.fit-selection"),
            ("sketch.line", l.text("Lijn (LI)", "Line (LI)"), l.text("Tekent lijnen door de punten te klikken", "Draws lines by clicking the points"), SketchTool::Line, "draw.line"),
            ("sketch.rectangle", l.text("Rechthoek (RC)", "Rectangle (RC)"), l.text("Tekent een rechthoek met twee hoeken", "Draws a rectangle from two corners"), SketchTool::Rectangle, "draw.rectangle"),
            ("sketch.circle", l.text("Cirkel (CI)", "Circle (CI)"), l.text("Tekent een cirkel met middelpunt en een punt erop", "Draws a circle from its centre and a point on it"), SketchTool::Circle, "draw.circle"),
            ("sketch.arc", l.text("Boog (AR)", "Arc (AR)"), l.text("Tekent een boog met begin, eind en een punt erop", "Draws an arc from its start, its end and a point on it"), SketchTool::Arc, "draw.arc"),
            ("sketch.ellipse", l.text("Ellips (EL)", "Ellipse (EL)"), l.text("Tekent een ellips met middelpunt, het eind van een as en een punt dat de andere halve as geeft", "Draws an ellipse from its centre, the end of an axis and a point that gives the other half axis"), SketchTool::Ellipse, "draw.ellipse"),
            ("sketch.spline", l.text("Spline (SP)", "Spline (SP)"), l.text("Tekent een vloeiende kromme door de punten die je klikt; Enter of de rechtermuisknop eindigt hem, een klik op het eerste punt sluit hem", "Draws a smooth curve through the points you click; Enter or the right button ends it, a click on the first point closes it"), SketchTool::Spline, "sketch.spline"),
            ("sketch.trace", l.text("Overnemen (PK)", "Pick lines (PK)"), l.text("Neemt een wandzijde, vloerrand, balk of stramienlijn over als lijn", "Takes a side of a wall, an edge of a floor, a beam or a grid line over as a line"), SketchTool::Trace, "draw.polyline"),
            ("sketch.trim", l.text("Trimmen (TR)", "Trim (TR)"), l.text("Haalt het aangeklikte stuk van een lijn weg", "Takes away the stretch of a line that is clicked"), SketchTool::Trim, "transform.trim"),
            ("sketch.copy", l.text("Kopiëren (CO)", "Copy (CO)"), l.text("Kopieert de gekozen lijn: kies de lijn, het basispunt en het doelpunt", "Copies the picked line: pick the line, the base point and the destination point"), SketchTool::Copy, "sketch.copy"),
            ("sketch.path", l.text("Looplijn (LP)", "Climb line (LP)"), l.text("Tekent de lijn waarlangs de trap klimt, vanaf de voet", "Draws the line the stair climbs along, from its foot"), SketchTool::Path, "draw.polyline"),
        ];
        list.extend(sketch_tools.into_iter().map(|(id, label, detail, tool, icon)| {
            Command::new(id, label, go(Message::SketchTool(tool))).icon(small(icon), large(icon)).mode(sketch_tool == Some(tool)).enabled(sketching && (tool != SketchTool::Path || stair_sketch)).detail(detail)
        }));
        list.push(
            Command::new("sketch.finish", l.text("Klaar (Tab)", "Finish (Tab)"), go(Message::EditMode))
                .icon(small("object.edit"), large("object.edit"))
                .enabled(sketching)
                .detail(l.text("Maakt van de schets het element; Enter en Tab doen hetzelfde", "Makes the element of the sketch; Enter and Tab do the same")),
        );
        list.push(
            Command::new("sketch.cancel", l.text("Annuleren (Esc)", "Cancel (Esc)"), go(Message::SketchCancel))
                .icon(small("window.close"), large("window.close"))
                .enabled(sketching)
                .detail(l.text("Sluit de schets zonder iets te maken of te veranderen", "Closes the sketch without making or changing anything")),
        );
        // the floor, roof or zone selected: its outline opens as a sketch, as Tab opens it
        let sketchable = !sketching && app.has_sketch_selection();
        list.push(
            Command::new("sketch.edit", l.text("Schets bewerken", "Edit sketch"), go(Message::SketchEdit))
                .icon(small("object.edit"), large("object.edit"))
                .enabled(sketchable)
                .detail(l.text("Opent de omtrek van het geselecteerde element als schets: lijnen kiezen, tekenen, trimmen, een gat of ellips toevoegen. Klaar maakt het element opnieuw.", "Opens the outline of the selected element as a sketch: pick, draw and trim lines, add a hole or an ellipse. Finish rebuilds the element.")),
        );
    }

    /// Free modelling, and the driving zones of piles.
    pub(super) fn free_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        use suite_modeller::sketch::SketchTool;
        let sketch_tool = app.modeller.sketch.as_ref().map(|s| s.tool);
        let sketching = sketch_tool.is_some();
        // free modelling: a face drawn on the work plane, and pushed up or down
        let body = app.modeller.sketch.as_ref().is_some_and(|s| s.body);
        for (id, label, tool, icon) in [
            ("free.line", l.text("Lijn", "Line"), SketchTool::Line, "draw.line"),
            ("free.rectangle", l.text("Vlak", "Face"), SketchTool::Rectangle, "draw.rectangle"),
            ("free.circle", l.text("Cirkel", "Circle"), SketchTool::Circle, "draw.circle"),
            ("free.arc", l.text("Boog", "Arc"), SketchTool::Arc, "draw.arc"),
        ] {
            list.push(Command::new(id, label, go(Message::BodyTool(tool))).icon(small(icon), large(icon)).mode(body && sketch_tool == Some(tool)).enabled(loaded && (body || !sketching)).detail(l.text("Tekent een gesloten vlak op het werkvlak. Klaar (Tab) maakt er een vorm van, die je meteen omhoog trekt.", "Draws a closed face on the work plane. Finish (Tab) makes it a body, which you pull up at once.")));
        }
        list.push(
            Command::new("free.push", l.text("Duwen/trekken", "Push/pull"), go(Message::PushPull))
                .icon(small("transform.extend"), large("transform.extend"))
                .mode(app.edit_follows_cursor())
                .enabled(!app.selected_modelled().is_empty())
                .detail(l.text("Trekt de gekozen vorm of kolom omhoog of omlaag: klik waar hij eindigt of typ de afstand", "Pulls the selected body or column up or down: click where it ends or type the distance")),
        );
        // a driving zone by its outline: the piles driven in it take its values
        let zoning = app.modeller.sketch.as_ref().is_some_and(|s| s.zone);
        list.push(
            Command::new("model.zone", l.text("Heizone", "Driving zone"), go(Message::ZoneTool))
                .icon(small("draw.filled-area"), large("draw.filled-area"))
                .mode(zoning)
                .enabled(loaded)
                .detail(l.text("Tekent de omtrek van een heizone. De palen die erin geheid worden, krijgen de kop- en puntniveaus en de sondering van de zone.", "Draws the outline of a driving zone. The piles driven in it take the zone's head and tip level and its sounding.")),
        );
        // the piles selected with a driving zone are driven in it
        list.push(
            Command::new("model.assign-zone", l.text("Aan zone toewijzen", "Assign to zone"), go(Message::AssignToZone))
                .icon(small("pile.columns"), large("pile.columns"))
                .enabled(loaded && app.can_assign_to_zone())
                .detail(l.text("Wijst de geselecteerde palen toe aan de geselecteerde heizone. Ze houden hun eigen waarden totdat ze aan de zone vergrendeld worden.", "Assigns the selected piles to the selected driving zone. They keep their own values until they are locked to the zone.")),
        );
    }
}
