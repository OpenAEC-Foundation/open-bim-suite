//! The commands of the Modeller.

use super::*;

impl Studio {
    /// The Select tool, and the connections of what is selected.
    pub(super) fn connect_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("model.new", l.text("Nieuw model", "New model"), go(Message::NewModel(l.text("Niveau 0", "Level 0")))).icon(small("object.add"), large("object.add")),
            // the Select tool of the Modeller: on when no other tool is
            Command::new("model.select", l.text("Selecteren", "Select"), go(Message::SelectTool))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .mode(app.selecting())
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.butt", if app.selected_node_kind().is_some() {l.text("Knoop", "Join node")} else {l.text("Stomp", "Butt")}, go(Message::Connect(bim_core::ConnectionKind::Butt, l.text("Verbinding", "Connection"))))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_joinable() || app.selected_node_kind().is_some()),
            Command::new("model.butt-profile", l.text("Stomp op profiel", "Butt to profile"), go(Message::Connect(bim_core::ConnectionKind::ButtToProfile, l.text("Verbinding", "Connection"))))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_node_kind().map_or_else(|| app.selected_linear()==2, |k| k.is_member())),
            Command::new("model.apart", l.text("Los", "Apart"), go(Message::Connect(bim_core::ConnectionKind::Apart, l.text("Verbinding", "Connection"))))
                .icon(small("edit.clear-all"), large("edit.clear-all"))
                .enabled(app.selected_joinable()),
            Command::new("model.connector", l.text("Verbinder", "Connector"), go(Message::Connector(crate::app::kinds::modeller::connectors::ConnectorMessage::Open(!app.modeller.connectors.open))))
                .icon(small("construction.library"), large("construction.library"))
                .mode(app.modeller.connectors.open)
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.connect-frame", l.text("Verbind skelet", "Connect frame"), go(Message::ConnectFrame))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.modeller.model.len() > 1),
            Command::new("model.end-plate", l.text("Kopplaat", "End plate"), go(Message::Connect(bim_core::ConnectionKind::EndPlate(bim_core::join::EndPlate::default()), l.text("Kopplaat", "End plate"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_node_kind().map_or_else(|| app.selected_linear()==2, |k| k.is_member())),
            Command::new("model.fin-plate", l.text("Lip", "Fin plate"), go(Message::Connect(bim_core::ConnectionKind::FinPlate(bim_core::join::FinPlate::default()), l.text("Lip", "Fin plate"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_node_kind().map_or_else(|| app.selected_linear()==2, |k| k.is_member())),
            Command::new("model.splice", l.text("Stuik", "Splice"), go(Message::Connect(bim_core::ConnectionKind::Splice(bim_core::join::EndPlate::default()), l.text("Stuik", "Splice"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_linear() == 2),
            Command::new("model.base-plate", l.text("Voetplaat", "Base plate"), go(Message::Connect(bim_core::ConnectionKind::BasePlate(bim_core::join::BasePlate::default()), l.text("Voetplaat", "Base plate"))))
                .icon(small("frame.combination"), large("frame.combination"))
                .enabled(app.selected_linear() == 2),
        ]);
    }

    /// The reinforcement tools.
    pub(super) fn rebar_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        let hairpins = match app.hairpin_wall() {
            Some(wall) => Message::Reinforcement(crate::app::reinforcement::Action::Hairpins(wall)),
            None => Message::RebarTool(crate::app::rebar::RebarTool::Hairpins),
        };
        list.extend([
            // the Reinforcement tool: a click gives a member its bars, a slab or a wall its nets
            Command::new("model.rebar", l.text("Wapening", "Reinforcement"), go(Message::RebarTool(crate::app::rebar::RebarTool::Usual)))
                .icon(small("mesh.surface"), large("mesh.surface"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Usual))
                .enabled(app.modeller.shown.is_some()),
            // over a stretch or along a line, with two clicks
            Command::new("model.rebar-stirrups", l.text("Beugels", "Stirrups"), go(Message::RebarTool(crate::app::rebar::RebarTool::Stirrups)))
                .icon(small("mesh.closed"), large("mesh.closed"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Stirrups))
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.rebar-extra", l.text("Bijleg", "Extra bars"), go(Message::RebarTool(crate::app::rebar::RebarTool::Bars)))
                .icon(small("draw.line"), large("draw.line"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Bars))
                .enabled(app.modeller.shown.is_some()),
            Command::new("model.rebar-hairpins", l.text("Haarspelden", "Hairpins"), go(hairpins))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Hairpins))
                .enabled(app.modeller.shown.is_some()),
            // nets over a part of a slab, drawn on it
            Command::new("model.rebar-area", l.text("Vlakwapening", "Area reinforcement"), go(Message::RebarTool(crate::app::rebar::RebarTool::Area)))
                .icon(small("draw.filled-area"), large("draw.filled-area"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Area))
                .enabled(app.modeller.shown.is_some()),
            // the concrete cover of a face: a click on it gives it the cover chosen
            Command::new("model.rebar-cover", l.text("Dekking", "Cover"), go(Message::RebarTool(crate::app::rebar::RebarTool::Cover)))
                .icon(small("mesh.surface"), large("mesh.surface"))
                .mode(app.modeller.rebar_tool == Some(crate::app::rebar::RebarTool::Cover))
                .enabled(app.modeller.shown.is_some()),
            // a hairpin area drawn on the face of the wall selected (its areas are picked in the view)
            Command::new("model.rebar-hairpin-area", l.text("Haarspeldgebied", "Hairpin area"), go(Message::Reinforcement(crate::app::modeller::reinforcement::Action::Hairpins(app.hairpin_wall().unwrap_or(bim_core::ElementId(0))))))
                .icon(small("draw.filled-area"), large("draw.filled-area"))
                .enabled(app.hairpin_wall().is_some())
                .detail(l.text("Tekent een haarspeldgebied op het vlak van de geselecteerde wand", "Draws a hairpin area on the face of the selected wall")),
        ]);
    }

    /// Cutting and joining, groups, numbers and deleting.
    pub(super) fn join_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let go = |m: Message| Msg::App(m);
        list.extend([
            Command::new("model.cut", l.text("Uitsparen", "Cut"), go(Message::Connect(bim_core::ConnectionKind::Cut, l.text("Uitsparing", "Cut-out"))))
                .icon(small("edit.cut"), large("edit.cut"))
                .enabled(app.selected_bodies() == 2),
            Command::new("model.join-again", l.text("Opnieuw verbinden", "Join again"), go(Message::JoinAgain))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_linear() > 0 || !app.selected_faces().is_empty())
                .detail(l.text("Verbindt de geselecteerde staven met alles waar ze op aansluiten, en wanden, vloeren en daken met alles waar ze in steken", "Joins the selected members with all they meet, and walls, floors and roofs with all they stand into")),
            Command::new("model.mitre", l.text("Verstek", "Mitre"), go(Message::Connect(bim_core::ConnectionKind::Mitre, l.text("Verbinding", "Connection"))))
                .icon(small("draw.l-shape"), large("draw.l-shape"))
                .enabled(app.selected_linear() == 2),
            // a wall and a slab, or two slabs, joined along the line they meet at
            Command::new("model.join-planes", l.text("Vlakken", "Planes"), go(Message::JoinPlanes(l.text("Verbinding", "Connection"))))
                .icon(small("draw.l-shape"), large("draw.l-shape"))
                .enabled(app.selected_planars()),
            // two elements with faces in one plane: the second follows the first
            Command::new("model.keep-flush", l.text("Gelijk houden", "Keep flush"), go(Message::TieSelected))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.tie_wanted().is_some()),
            // three or more walls meeting at one point: one runs through, or all are mitred
            Command::new("model.walls-through", l.text("Eén loopt door", "One runs through"), go(Message::JoinWallsThrough(l.text("Verbinding", "Connection"))))
                .icon(small("grid.end-couple"), large("grid.end-couple"))
                .enabled(app.selected_wall_node()),
            Command::new("model.walls-mitre", l.text("Alles verstek", "All mitred"), go(Message::JoinWallsMitre(l.text("Verbinding", "Connection"))))
                .icon(small("draw.l-shape"), large("draw.l-shape"))
                .enabled(app.selected_wall_node()),
            Command::new("model.edit", l.text("Bewerken", "Edit"), go(Message::EditMode))
                .icon(small("object.edit"), large("object.edit"))
                .toggle(app.modeller.edit.is_some() || app.modeller.sketch.is_some())
                .enabled(app.wants_tab()),
            Command::new("model.group", l.text("Groeperen", "Group"), go(Message::ModelKey(crate::app::modeller::keys::ModelKey::Group, l)))
                .icon(small("section.fit-selection"), large("section.fit-selection"))
                .detail(l.text("Maakt van de geselecteerde elementen één groep: samen te selecteren, verplaatsen en kopiëren.", "Makes the selected elements one group: picked, moved and copied as one."))
                .enabled(app.selected_modelled().len() > 1),
            Command::new("model.ungroup", l.text("Groep opheffen", "Ungroup"), go(Message::ModelKey(crate::app::modeller::keys::ModelKey::Ungroup, l)))
                .icon(small("section.reset-box"), large("section.reset-box"))
                .detail(l.text("Heft de groep van de selectie op; de elementen blijven staan.", "Takes the group of the selection apart; its elements stay."))
                .enabled(app.selected_modelled().iter().any(|id| app.modeller.model.group_of(*id).is_some())),
            Command::new("model.number", l.text("Nummeren", "Number"), go(Message::Explorer(crate::app::kinds::modeller::explorer::ExplorerMessage::Numbering(crate::app::kinds::modeller::numbering::NumberingMessage::Open(None)))))
                .icon(small("data.table"), large("data.table"))
                .detail(l.text("Geeft de selectie, of alle elementen, een nummer in de volgorde waarin ze in het gebouw staan.", "Gives the selection, or every element, a number in the order they stand in the building."))
                .toggle(app.modeller.numbering.is_some())
                .enabled(!app.modeller.model.is_empty()),
            Command::new("model.delete", l.text("Verwijderen", "Delete"), go(Message::DeletePicked))
                .icon(small("edit.delete"), large("edit.delete"))
                .enabled(!app.selected_modelled().is_empty() || !app.picked_modelled_grids().is_empty() || app.mark_pick.is_some()),
        ]);
    }

    /// Roofs, ramps and ceilings.
    pub(super) fn roof_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        // a roof by its footprint: the Slab tool making a roof, in its sketch
        let roofing = app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && !s.stair) && app.modeller.placement.of(crate::app::modeller::ModelTool::Slab).role == bim_core::SlabRole::Roof && !app.roof_system_on();
        list.push(Command::new("model.roof", l.text("Dak", "Roof"), go(Message::RoofTool(l.text("Dak", "Roof")))).icon(small("curtain.new"), large("curtain.new")).mode(roofing).enabled(loaded));
        let ceiling = app.modeller.sketch.as_ref().is_some_and(|s| s.new.is_some() && !s.stair) && app.modeller.placement.of(crate::app::modeller::ModelTool::Slab).role == bim_core::SlabRole::Ceiling;
        {
            use crate::app::kinds::modeller::base::PathKind;
            let on = |kind: PathKind| app.modeller.path.as_ref().is_some_and(|p| p.kind == kind);
            list.push(
                Command::new("model.railing", l.text("Leuning", "Railing"), go(Message::PathTool(PathKind::Railing)))
                    .icon(small("drawing.plan"), large("drawing.plan"))
                    .detail(l.text("Klik de punten van het pad: tussen elke twee komt een balustrade van het leuningtype uit de bibliotheek. Enter of Esc beëindigt het pad.", "Click the points of the path: between every two comes a balustrade of the library's railing type. Enter or Esc ends the path."))
                    .toggle(on(PathKind::Railing))
                    .enabled(loaded),
            );
            list.push(
                Command::new("model.ramp-landings", l.text("Hellingbaan met bordessen", "Ramp with landings"), go(Message::PathTool(PathKind::Ramp)))
                    .icon(small("drawing.plan"), large("drawing.plan"))
                    .detail(l.text("Klik het pad van de hellingbaan: elk stuk is een baan, elk knikpunt een bordes. Enter of nog een klik op het laatste punt maakt haar; de stijging naar het volgende niveau wordt over de banen verdeeld.", "Click the path of the ramp: every stretch is a run, every turn a landing. Enter or one more click on the last point makes it; the rise to the next level is shared out over the runs."))
                    .toggle(on(PathKind::Ramp))
                    .enabled(loaded),
            );
            list.push(
                Command::new("model.wall-sweep", l.text("Wandprofiel", "Wall sweep"), go(Message::PathTool(PathKind::Sweep)))
                    .icon(small("transform.offset"), large("transform.offset"))
                    .detail(l.text("Klik op de zijde van een wand: daar komt een profiel langs de hele wand, 900 mm boven de voet. Hoogte en doorsnede staan daarna bij zijn eigenschappen.", "Click on the side of a wall: a profile comes there along the whole wall, 900 mm above its base. Its height and section are among its properties afterwards."))
                    .toggle(on(PathKind::Sweep))
                    .enabled(loaded),
            );
            list.push(
                Command::new("model.wall-reveal", l.text("Wandgroef", "Wall reveal"), go(Message::PathTool(PathKind::Reveal)))
                    .icon(small("edit.cut"), large("edit.cut"))
                    .detail(l.text("Klik op de zijde van een wand: daar komt een groef in de wand over zijn hele lengte, 900 mm boven de voet.", "Click on the side of a wall: a groove comes there in the wall over its whole length, 900 mm above its base."))
                    .toggle(on(PathKind::Reveal))
                    .enabled(loaded),
            );
        }
        list.push(
            Command::new("model.ramp", l.text("Hellingbaan", "Ramp"), go(Message::RampTool))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Klik het onderste en het bovenste eind: de hellingbaan stijgt van dit niveau naar het volgende. De helling staat in de balk boven het aanzicht.", "Click the lower and the upper end: the ramp rises from this level to the next. Its slope shows in the bar over the view."))
                .toggle(app.modeller.ramp.is_some())
                .enabled(loaded),
        );
        list.push(
            Command::new("model.ceiling", l.text("Plafond", "Ceiling"), go(Message::CeilingTool(l.text("Plafond", "Ceiling"))))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Schetst een plafond zoals een vloer; het ligt op de plafondhoogte boven het niveau.", "Sketches a ceiling as a floor is sketched; it lies at the ceiling height above the level."))
                .mode(ceiling)
                .enabled(loaded),
        );
        list.push(
            Command::new("model.ceiling-room", l.text("Automatisch plafond", "Automatic ceiling"), go(Message::CeilingRoomTool))
                .icon(small("drawing.plan"), large("drawing.plan"))
                .detail(l.text("Klik in een ruimte: het plafond volgt de wanden eromheen.", "Click in a room: the ceiling follows the walls around it."))
                .toggle(app.modeller.ceiling_room)
                .enabled(loaded),
        );
        list.push(
            Command::new("model.skirting", l.text("Plinten", "Skirting boards"), go(Message::Skirting))
                .icon(small("draw.line"), large("draw.line"))
                .detail(l.text("Legt plinten in de gekozen ruimte, of langs de gekozen wanden: in verstek in de hoeken, onderbroken bij deuren.", "Lays skirting boards in the room selected, or along the walls selected: mitred in the corners, stopped at doors."))
                .enabled(app.takes_skirting()),
        );
    }

    /// The grid of curtain walls, splitting, matching types, and what is selected moved, copied,
    /// turned and mirrored.
    pub(super) fn change_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        // the grid of curtain walls: a line added or taken away, a bay's panel
        list.extend(crate::app::modeller::curtain::CurtainTool::ALL.map(|tool| {
            Command::new(tool.id(), tool.label(l), go(Message::CurtainTool(tool))).icon(small(tool.icon()), large(tool.icon())).mode(app.modeller.curtain == Some(tool)).enabled(loaded)
        }));
        list.push(
            Command::new("model.split", l.text("Splitsen", "Split"), go(Message::SplitTool))
                .icon(small("edit.cut"), large("edit.cut"))
                .detail(l.text("Knipt een wand, ligger, kolom of getekende lijn in tweeën waar je klikt; elk deel houdt wat het geheel had.", "Cuts a wall, a beam, a column or a drawn line in two where you click; each part keeps what the whole had."))
                .toggle(app.modeller.split)
                .enabled(loaded),
        );
        list.push(
            Command::new("model.match-type", l.text("Type overnemen", "Match type"), go(Message::MatchType))
                .icon(small("construction.types"), large("construction.types"))
                .detail(l.text("Geeft het type van het ene onderdeel aan de onderdelen van dezelfde soort die je daarna aanklikt.", "Gives the type of one element to the elements of the same sort that you click after it."))
                .toggle(app.modeller.matching.is_some())
                .enabled(loaded),
        );
        // move, copy, turn and mirror what is selected
        list.extend(crate::app::transform::TransformKind::ALL.map(|kind| {
            Command::new(kind.id(), kind.label(l), go(Message::Transform(kind)))
                .icon(small(kind.icon()), large(kind.icon()))
                .toggle(app.modeller.transform.as_ref().is_some_and(|t| t.kind == kind))
                .enabled(if app.editing_mesh() {
                    kind == crate::app::transform::TransformKind::Move && app.mesh_selection_count() > 0 && !app.edit_follows_cursor()
                } else if kind == crate::app::transform::TransformKind::Stretch {
                    // (it takes what a box over the plan says)
                    app.shown_drawing().is_some_and(|v| app.document.plan(&v).is_some())
                } else {
                    !app.selected_modelled().is_empty() || app.modeller.transform.is_some() || app.drawn_picked().is_some() || (kind != crate::app::transform::TransformKind::Align && !app.picked_modelled_grids().is_empty())
                        // a dimension, a text or a section line on a drawing; a level; what a file brought
                        || match kind {
                            crate::app::transform::TransformKind::Move | crate::app::transform::TransformKind::Rotate => app.mark_to_transform().is_some() || app.can_edit_mesh(),
                            crate::app::transform::TransformKind::Copy => app.picked_level_now().is_some() || app.can_edit_mesh(),
                            _ => false,
                        }
                })
        }));
        // the Edit tools of the Draw tab, on the line or shape picked on a floor plan
        list.push(
            Command::new("edit.offset", l.text("Offset", "Offset"), go(Message::OffsetTool))
                .icon(small("transform.offset"), large("transform.offset"))
                .toggle(app.modeller.offset.is_some())
                .enabled(app.drawn_picked().is_some() || app.run_picked().is_some() || app.modeller.offset.is_some()),
        );
        let on_plan = app.shown_drawing().is_some_and(|v| app.document.plan(&v).is_some());
        list.extend(crate::app::drawn_edit::PairKind::ALL.map(|kind| {
            Command::new(kind.id(), kind.label(l), go(Message::PairEdit(kind)))
                .icon(small(kind.icon()), large(kind.icon()))
                .toggle(app.modeller.pair_edit.as_ref().is_some_and(|e| e.kind == kind))
                .enabled(on_plan)
        }));
        list.push(Command::new("edit.explode", l.text("Exploderen", "Explode"), go(Message::ExplodeDrawn)).icon(small("transform.explode"), large("transform.explode")).enabled(app.shape_picked()));
        list.push(
            Command::new("edit.join-lines", l.text("Samenvoegen", "Join"), go(Message::JoinDrawn))
                .icon(small("draw.polyline"), large("draw.polyline"))
                .detail(l.text("Maakt van de gekozen lijnen die op elkaar aansluiten één lijn of polylijn.", "Makes one line or polyline of the picked lines that meet."))
                .enabled(app.lines_picked().len() > 1),
        );
        // what is picked on the drawing cut, copied, pasted, kept together; its texts searched
        use crate::app::drawings::clip_edit::{ClipEdit, FindEvent};
        let edit = |e: ClipEdit| go(Message::ClipEdit(e));
        let copy = app.can_copy_drawn();
        let more = app.lines_picked().len() > 1;
        let some = app.has_selection() || app.mark_pick.is_some() || !app.picked_modelled_grids().is_empty();
        list.extend([
            Command::new("edit.select-all", l.text("Alles selecteren", "Select all"), edit(ClipEdit::SelectAll))
                .icon(small("view.fit-selection"), large("view.fit-selection"))
                .detail(l.text("Selecteert alles wat de weergave toont: elementen, stramienen, lijnen, teksten en maten.", "Selects all the view shows: elements, grid lines, lines, texts and dimensions."))
                .enabled(loaded),
            Command::new("edit.deselect", l.text("Deselecteren", "Deselect"), edit(ClipEdit::Deselect)).icon(small("section.clear"), large("section.clear")).enabled(some),
            Command::new("edit.cut", l.text("Knippen", "Cut to clipboard"), edit(ClipEdit::Cut)).icon(small("edit.cut"), large("edit.cut")).shortcut(Shortcut::ctrl('x')).enabled(copy),
            Command::new("edit.copy", l.text("Kopiëren", "Copy"), edit(ClipEdit::Copy)).icon(small("sketch.copy"), large("sketch.copy")).shortcut(Shortcut::ctrl('c')).enabled(copy),
            Command::new("edit.paste", l.text("Plakken", "Paste"), edit(ClipEdit::Paste))
                .icon(small("edit.paste"), large("edit.paste"))
                .detail(l.text("Legt wat gekopieerd is op de tekening die openstaat: op een andere tekening op dezelfde plek, op dezelfde ernaast.", "Lays what was copied on the drawing shown: on another drawing in the same place, on the same one beside it."))
                .shortcut(Shortcut::ctrl('v'))
                .enabled(app.can_paste_drawn()),
            Command::new("edit.group-lines", l.text("Lijnen groeperen", "Group lines"), edit(ClipEdit::Group))
                .icon(small("section.fit-selection"), large("section.fit-selection"))
                .detail(l.text("Houdt de gekozen lijnen en vormen bij elkaar tot ze weer los gemaakt worden.", "Keeps the picked lines and shapes together until they are made loose again."))
                .enabled(more),
            Command::new("edit.find-text", l.text("Zoeken en vervangen", "Find and replace"), edit(ClipEdit::Find(FindEvent::Open)))
                .icon(small("edit.find-text"), large("edit.find-text"))
                .detail(l.text("Zoekt in de teksten op de tekeningen en vervangt wat gevonden is.", "Searches the texts on the drawings and replaces what is found."))
                .enabled(loaded)
                .dialog(),
        ]);
    }

    /// The tools that place elements, the building systems, and the stair and drawing dialogs.
    pub(super) fn tool_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        for tool in crate::app::modeller::ModelTool::ALL.into_iter().chain(crate::app::modeller::ModelTool::OPENINGS).chain(crate::app::modeller::ModelTool::VOIDS).chain(crate::app::modeller::ModelTool::APPLIANCES).chain(crate::app::modeller::ModelTool::CAST_INS) {
            let curtain = tool == crate::app::modeller::ModelTool::System;
            let on = app.modeller.tool.is_some_and(|t| t.0 == tool) && (!curtain || app.system_group() == bim_library::SystemGroup::CurtainWall);
            let action=if curtain {
                go(Message::SystemTool(bim_library::SystemGroup::CurtainWall, tool.label(l)))
            } else if tool == crate::app::modeller::ModelTool::Stair && super::design_studio::present("stair") {
                Msg::DesignStudio("stair")
            } else {go(Message::ModelTool(Some((tool, tool.label(l)))))};
            list.push(Command::new(tool.id(), tool.label(l),action).icon(small(tool.icon()), large(tool.icon())).mode(on).enabled(loaded));
        }
        // the building systems: the generator of the curtain wall with the types of one group
        list.extend(crate::app::modeller::SystemPreset::ALL.map(|p| {
            use crate::app::modeller::ModelTool;
            let on = app.system_tool_on(p.group);
            Command::new(p.id, p.label(l), go(Message::SystemTool(p.group, ModelTool::System.label(l))))
                .icon(small(p.icon), large(p.icon))
                .mode(on)
                .enabled(loaded && app.library.system_types_of(p.group).next().is_some())
        }));
        {
            list.push(Command::new("project.trace", l.text("Referentie overnemen", "Trace reference"), go(Message::TraceDialog))
                .icon(small("file.import"), large("file.import")).enabled(loaded).dialog());
            list.push(Command::new("project.register", l.text("Tekeningenlijst inlezen", "Import drawing set"), go(Message::DrawingSetDialog))
                .icon(small("file.import"), large("file.import")).enabled(loaded).dialog());
            let stair=crate::app::modeller::ModelTool::Stair;
            list.push(Command::new("studio.quick-stair",l.text("Eenvoudige trap","Basic stair"),go(Message::ModelTool(Some((stair,stair.label(l)))))).icon(small(stair.icon()),large(stair.icon())).enabled(loaded));
            use crate::app::modeller::stair_studio::Action;
            for (id, label, action, icon, enabled) in [
                ("stair.place", l.text("Steektrap plaatsen", "Place straight stair"), Action::Place, "file.open", loaded),
                ("stair.detail", l.text("Detailmodel toevoegen", "Add stair detail"), Action::Detail, "file.import", loaded && !cfg!(target_arch = "wasm32")),
                ("stair.export", l.text("Steektrap exporteren", "Export straight stair"), Action::Export, "file.save-as", app.stair_project().is_some()),
            ] {
                list.push(Command::new(id, label, go(Message::StairDialog(action, l))).icon(small(icon), large(icon)).enabled(enabled).dialog());
            }
        }
    }

    /// The one linear tool by its kinds, and the opening tool used last.
    pub(super) fn linear_commands(&self, list: &mut Vec<Command<Msg>>) {
        let l = self.l();
        let app = &self.app;
        let loaded = self.app.model.is_some();
        let go = |m: Message| Msg::App(m);
        // the one linear tool, started as the kind of each command
        for preset in crate::app::modeller::ModelTool::LINEAR {
            let tool = crate::app::modeller::ModelTool::Linear(preset.kind);
            let on = app.modeller.tool.is_some_and(|t| t.0 == tool) && (!preset.kind.has_section_choice() || app.modeller.placement.of(tool).round == preset.round);
            list.push(Command::new(preset.id, preset.label(l), go(Message::LinearTool(preset.kind, preset.round))).icon(small(preset.icon), large(preset.icon)).mode(on).enabled(loaded));
        }
        // Quick place keeps the most recently used opening tool.
        {
            let frame = app.modeller.placement.frame;
            let on = app.modeller.tool.is_some_and(|t| crate::app::modeller::ModelTool::OPENINGS.contains(&t.0));
            let quick=go(Message::ModelTool(Some((frame, frame.label(l)))));
            list.push(Command::new("studio.quick-frame",l.text("Eenvoudig kozijn","Basic frame"),quick.clone()).icon(small(frame.icon()),large(frame.icon())).enabled(loaded));
            list.push(
                Command::new("model.frame", l.text("Kozijn", "Frame"), if super::design_studio::present("frame") { Msg::DesignStudio("frame") } else { quick })
                    .icon(small(frame.icon()), large(frame.icon()))
                    .mode(on)
                    .enabled(loaded),
            );
        }
    }
}
