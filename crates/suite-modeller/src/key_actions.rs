//! What the Modeller's keys do (see [`super::keys`]): each the command of the ribbon it stands for.

use crate::ext::modeller::*;
use super::keys::ModelKey;
use super::ModelTool;
use crate::transform::TransformKind;
use crate::app::{App, Message};
use openaec_ui::Language;

#[easy_ext::ext(ModelKeyExt)]
pub impl ModelKey {
    /// What it does, as the ribbon names it.
    fn label(self, l: Language) -> &'static str {
        match self {
            ModelKey::Select => l.text("Selecteren", "Select"),
            ModelKey::Wall => ModelTool::Wall.label(l),
            ModelKey::Slab => ModelTool::Slab.label(l),
            ModelKey::Column => ModelTool::Linear(bim_core::LinearKind::Column).label(l),
            ModelKey::Beam => ModelTool::Linear(bim_core::LinearKind::Beam).label(l),
            ModelKey::System => ModelTool::System.label(l),
            ModelKey::Object => ModelTool::Point.label(l),
            ModelKey::CastIn => ModelTool::CastIn.label(l),
            ModelKey::Door => ModelTool::Door.label(l),
            ModelKey::Window => ModelTool::Window.label(l),
            ModelKey::Grid => l.text("Stramien", "Grid"),
            ModelKey::Section => l.text("Doorsnede", "Section"),
            ModelKey::Dimension => l.text("Maatvoering", "Dimension"),
            ModelKey::Text => l.text("Tekst", "Text"),
            ModelKey::DrawLine => l.text("Lijn", "Line"),
            ModelKey::DrawRectangle => l.text("Rechthoek", "Rectangle"),
            ModelKey::DrawCircle => l.text("Cirkel", "Circle"),
            ModelKey::DrawPolyline => l.text("Polylijn", "Polyline"),
            ModelKey::DrawArc => l.text("Boog", "Arc"),
            ModelKey::DrawEllipse => l.text("Ellips", "Ellipse"),
            ModelKey::CreateSimilar => l.text("Vergelijkbaar maken", "Create Similar"),
            ModelKey::SelectInstances => l.text("Alle exemplaren selecteren", "Select all instances"),
            ModelKey::MatchType => l.text("Type overnemen", "Match type"),
            ModelKey::Grab => l.text("Pakken: de selectie volgt de muis", "Grab: the selection follows the mouse"),
            ModelKey::Move => TransformKind::Move.label(l),
            ModelKey::Copy => TransformKind::Copy.label(l),
            ModelKey::Rotate => TransformKind::Rotate.label(l),
            ModelKey::Mirror => TransformKind::Mirror.label(l),
            ModelKey::Align => TransformKind::Align.label(l),
            ModelKey::Array => TransformKind::Array.label(l),
            ModelKey::ArrayRadial => TransformKind::ArrayRadial.label(l),
            ModelKey::Scale => TransformKind::Scale.label(l),
            ModelKey::Split => l.text("Splitsen", "Split"),
            ModelKey::Delete => l.text("Verwijderen", "Delete"),
            ModelKey::LevelUp => l.text("Niveau hoger", "Level up"),
            ModelKey::LevelDown => l.text("Niveau lager", "Level down"),
            ModelKey::ZoomAll => l.text("Alles in beeld", "Zoom all"),
            ModelKey::LevelMark => l.text("Peilmaat", "Level mark"),
            ModelKey::Label => l.text("Label", "Label"),
            ModelKey::Trim => crate::app::drawn_edit::PairKind::Trim.label(l),
            ModelKey::Extend => crate::app::drawn_edit::PairKind::Extend.label(l),
            ModelKey::Offset => l.text("Offset", "Offset"),
            ModelKey::JoinMitre => l.text("Verstek verbinden", "Join with a mitre"),
            ModelKey::JoinLast => l.text("Verbinden met het laatst gebruikte type", "Join with the type last used"),
            ModelKey::Group => l.text("Groeperen", "Group"),
            ModelKey::Ungroup => l.text("Groep opheffen", "Ungroup"),
            ModelKey::Wireframe => l.text("Draadmodel", "Wireframe"),
            ModelKey::Shaded => l.text("Gearceerd", "Shaded"),
        }
    }
}

/// The id of the command on the ribbon the key `key` stands for; none for a key that is no
/// command of the ribbon (grab, the levels).
pub fn command_id(key: ModelKey) -> Option<&'static str> {
    Some(match key {
        ModelKey::Select => "model.select",
        ModelKey::Wall => "model.wall",
        ModelKey::Slab => "model.slab",
        ModelKey::Column => "model.column",
        ModelKey::Beam => "model.beam",
        ModelKey::System => "model.system",
        ModelKey::Object => "model.point",
        ModelKey::CastIn => "model.cast-in",
        ModelKey::Door => "model.door",
        ModelKey::Window => "model.window",
        ModelKey::Grid => "project.grid",
        ModelKey::Section => "annotate.section",
        ModelKey::Dimension => "annotate.dimension",
        ModelKey::Text => "annotate.text",
        ModelKey::DrawLine => "draw.line",
        ModelKey::DrawRectangle => "draw.rectangle",
        ModelKey::DrawCircle => "draw.circle",
        ModelKey::DrawPolyline => "draw.polyline",
        ModelKey::DrawArc => "draw.arc",
        ModelKey::DrawEllipse => "draw.ellipse",
        ModelKey::Move => "model.move",
        ModelKey::Copy => "model.copy",
        ModelKey::Rotate => "model.rotate",
        ModelKey::Mirror => "model.mirror",
        ModelKey::Align => "model.align",
        ModelKey::Array => "model.array",
        ModelKey::ArrayRadial => "model.array-radial",
        ModelKey::Scale => "model.scale",
        ModelKey::Split => "model.split",
        ModelKey::Delete => "model.delete",
        ModelKey::ZoomAll => "camera.fit",
        ModelKey::LevelMark => "annotate.level",
        ModelKey::Label => "annotate.label",
        ModelKey::Trim => "edit.trim",
        ModelKey::Extend => "edit.extend",
        ModelKey::Offset => "edit.offset",
        ModelKey::Wireframe => "view.wireframe",
        ModelKey::Shaded => "view.solid",
        ModelKey::Group => "model.group",
        ModelKey::Ungroup => "model.ungroup",
        ModelKey::SelectInstances => "selection.instances",
        ModelKey::MatchType => "model.match-type",
        ModelKey::CreateSimilar | ModelKey::Grab | ModelKey::LevelUp | ModelKey::LevelDown | ModelKey::JoinMitre | ModelKey::JoinLast => return None,
    })
}

/// The letters that give the ribbon command `id`, for its tooltip: its pairs, then its letter
/// alone ("WA, W"). None when no key gives it.
pub fn aliases_of(id: &str) -> Option<String> {
    let pairs = super::keys::PAIRS.iter().filter(|(_, k)| command_id(*k) == Some(id)).map(|(p, _)| p.to_ascii_uppercase());
    let pairs = pairs.chain(super::keys::COMMANDS.iter().filter(|(_, c)| *c == id).map(|(p, _)| p.to_ascii_uppercase()));
    let singles = super::keys::SINGLE.iter().filter(|(_, k)| command_id(*k) == Some(id)).map(|(c, _)| c.to_ascii_uppercase().to_string());
    let all: Vec<String> = pairs.chain(singles).collect();
    (!all.is_empty()).then(|| all.join(", "))
}

/// Whether the command a key gives is one Enter and Space run again: a tool or an edit, not a
/// move through the view or the selection.
pub fn repeatable(key: ModelKey) -> bool {
    !matches!(
        key,
        ModelKey::Select | ModelKey::Grab | ModelKey::LevelUp | ModelKey::LevelDown | ModelKey::ZoomAll | ModelKey::Delete | ModelKey::Wireframe | ModelKey::Shaded
    )
}

#[easy_ext::ext(KeyActionsExt)]
pub impl App {
    /// Keeps `message` as the command run last when it starts a tool or an edit of the Modeller.
    fn remember_command(&mut self, message: &Message) {
        let starts = match message {
            Message::ModelKey(key, _) => repeatable(*key),
            Message::ModelTool(Some(_)) | Message::LinearTool(..) | Message::GridTool | Message::Transform(_) | Message::DrawTool(Some(_)) | Message::OffsetTool | Message::PairEdit(_) | Message::LabelTool(Some(_)) | Message::SplitTool | Message::MatchType | Message::RampTool | Message::PathTool(_) => true,
            Message::DimensionTool(on) | Message::NoteTool(on) | Message::LevelTool(on) | Message::SectionTool(on) => *on,
            _ => false,
        };
        if starts && self.modeller.in_modeller {
            self.modeller.last_command = Some(message.clone());
        }
    }

    /// Enter or Space: the command run last, again. False (and nothing done) while a command is
    /// running, which they belong to, or when none was run yet.
    fn repeat_last_command(&mut self) -> bool {
        if !self.modeller.in_modeller || !self.selecting() {
            return false;
        }
        let Some(last) = self.modeller.last_command.clone() else { return false };
        let _ = self.update(last);
        true
    }

    /// F3: the snaps of objects (everything but Ortho, Polar, Round and Square only) all off, or
    /// back as they were; those switched since stay as they were put.
    fn toggle_snaps_master(&mut self) {
        use crate::snaps::Snap;
        let objects = |s: Snap| !matches!(s, Snap::Ortho | Snap::Polar | Snap::Round | Snap::Square);
        match self.modeller.snaps_saved.take() {
            None => {
                self.modeller.snaps_saved = Some(self.modeller.snaps);
                for snap in Snap::ALL.into_iter().filter(|s| objects(*s)) {
                    if self.modeller.snaps.is(snap) {
                        self.modeller.snaps.toggle(snap);
                    }
                }
            }
            Some(saved) => {
                for snap in Snap::ALL.into_iter().filter(|s| objects(*s)) {
                    if self.modeller.snaps.is(snap) != saved.is(snap) {
                        self.modeller.snaps.toggle(snap);
                    }
                }
            }
        }
    }

    /// Steps the level worked on to the next one up (or down); with a floor plan shown, that
    /// level's floor plan opens, made when it has none. At the highest (lowest) level nothing
    /// changes.
    fn step_level(&mut self, up: bool) {
        let (_, _, now) = self.work_plane();
        let levels = self.document.levels();
        let at = now.as_deref().and_then(|p| levels.iter().position(|l| l.path == p));
        let next = match (at, up) {
            (Some(i), true) => levels.get(i + 1),
            (Some(i), false) => i.checked_sub(1).and_then(|i| levels.get(i)),
            (None, _) => levels.first(),
        };
        let Some(next) = next.map(|l| l.path.clone()) else { return };
        self.modeller.level = Some(next.clone());
        let plan_shown = self.active_plan.as_deref().is_some_and(|p| self.document.plan(p).is_some());
        if plan_shown {
            let _ = self.update(Message::Browser(super::browser::BrowserMessage::Level(std::sync::Arc::from(next.as_str()))));
        }
    }

    /// The command of key `key`, in the interface language `l`.
    fn model_key(&mut self, key: ModelKey, l: Language) {
        if self.modeller.grid_edit.is_some() {
            if matches!(key, ModelKey::Grab | ModelKey::Move) { self.grid_edit_key('g'); }
            return;
        }
        let tool = |t: ModelTool| Some((t, t.label(l)));
        match key {
            ModelKey::Select => self.select_tool(),
            ModelKey::Wall => self.set_model_tool(tool(ModelTool::Wall)),
            ModelKey::Slab => self.start_model_tool(tool(ModelTool::Slab)),
            ModelKey::Column => self.set_model_tool(tool(ModelTool::Linear(bim_core::LinearKind::Column))),
            ModelKey::Beam => self.set_model_tool(tool(ModelTool::Linear(bim_core::LinearKind::Beam))),
            ModelKey::System => self.start_system_tool(bim_library::SystemGroup::CurtainWall, ModelTool::System.label(l)),
            ModelKey::Object => self.set_model_tool(tool(ModelTool::Point)),
            ModelKey::CastIn => self.set_model_tool(tool(ModelTool::CastIn)),
            ModelKey::Door => self.set_model_tool(tool(ModelTool::Door)),
            ModelKey::Window => self.set_model_tool(tool(ModelTool::Window)),
            // GR: the G before it grabbed the selection, which goes back where it was
            ModelKey::Grid => {
                self.drop_grab();
                if self.curtain_line_follows() { self.curtain_part_escape(); }
                if self.moving_imported() { self.edit_escape(); }
                self.toggle_grid_tool();
            }
            ModelKey::Trim => {
                if let Some(sketch) = &self.modeller.sketch {
                    if sketch.tool != super::sketch::SketchTool::Trim {
                        self.sketch_key('t');
                    }
                } else {
                    self.toggle_pair_edit(crate::app::drawn_edit::PairKind::Trim);
                }
            }
            ModelKey::Text => {
                let _ = self.update(Message::NoteTool(!self.note_tool));
            }
            ModelKey::CreateSimilar => self.create_similar(l),
            ModelKey::SelectInstances => self.select_instances(),
            ModelKey::MatchType => self.toggle_match_type(),
            ModelKey::DrawLine | ModelKey::DrawPolyline | ModelKey::DrawRectangle | ModelKey::DrawCircle | ModelKey::DrawArc | ModelKey::DrawEllipse => {
                use crate::app::drawings::marks::DrawKind;
                let kind = match key {
                    ModelKey::DrawLine => DrawKind::Line,
                    ModelKey::DrawPolyline => DrawKind::Polyline,
                    ModelKey::DrawRectangle => DrawKind::Rectangle,
                    ModelKey::DrawArc => DrawKind::Arc,
                    ModelKey::DrawEllipse => DrawKind::Ellipse,
                    _ => DrawKind::Circle,
                };
                let _ = self.update(Message::DrawTool(Some(kind)));
            }
            ModelKey::Section => {
                let _ = self.update(Message::SectionTool(!self.section_tool));
            }
            ModelKey::Dimension => {
                let _ = self.update(Message::DimensionTool(true));
            }
            ModelKey::Grab if self.modeller.edit.is_some() => self.edit_key('g'),
            // outside edit mode G grabs the selection, which follows the cursor at once
            ModelKey::Grab => {
                self.begin_grab_objects();
            }
            ModelKey::Move => self.begin_transform(TransformKind::Move),
            ModelKey::Copy => {
                if let Some(sketch) = self.modeller.sketch.as_mut() {
                    sketch.tool = super::sketch::SketchTool::Copy;
                    sketch.first = None;
                    sketch.second = None;
                    sketch.held = None;
                } else {
                    self.begin_transform(TransformKind::Copy);
                }
            }
            ModelKey::Rotate => self.begin_transform(TransformKind::Rotate),
            ModelKey::Scale => self.begin_transform(TransformKind::Scale),
            ModelKey::Split => self.toggle_split(),
            ModelKey::Mirror => self.begin_transform(TransformKind::Mirror),
            ModelKey::Align => self.begin_transform(TransformKind::Align),
            // nothing to make an array of: AR draws an arc on the view, as it did before
            ModelKey::Array if self.modeller.transform.is_none() && self.selected_modelled().is_empty() && self.picked_modelled_grids().is_empty() && self.drawn_picked().is_none() => {
                let _ = self.update(Message::DrawTool(Some(crate::app::drawings::marks::DrawKind::Arc)));
            }
            ModelKey::Array => self.begin_transform(TransformKind::Array),
            ModelKey::ArrayRadial => self.begin_transform(TransformKind::ArrayRadial),
            ModelKey::Delete => {
                let _ = self.update(Message::DeletePicked);
            }
            ModelKey::LevelUp => self.step_level(true),
            ModelKey::LevelDown => self.step_level(false),
            ModelKey::ZoomAll => {
                let _ = self.update(Message::Fit);
            }
            // what the view's own commands do, on the letters of the reference modeller
            ModelKey::Wireframe => {
                let _ = self.update(Message::Mode(suite_app::viewport::render::RenderMode::Wireframe));
            }
            ModelKey::Shaded => {
                let _ = self.update(Message::Mode(suite_app::viewport::render::RenderMode::Solid));
            }
            // the tools of the drawing shown: they work on a plan or a sheet, and do nothing else
            ModelKey::LevelMark => {
                if self.annotatable().0 {
                    let _ = self.update(Message::LevelTool(!(self.note_tool && self.level_tool)));
                }
            }
            ModelKey::Label => {
                if self.shown_drawing().is_some_and(|v| self.document.plan(&v).is_some()) {
                    let _ = self.update(Message::LabelTool(Some(false)));
                }
            }
            ModelKey::Extend => self.toggle_pair_edit(crate::app::drawn_edit::PairKind::Extend),
            ModelKey::Offset => self.toggle_offset(),
            ModelKey::JoinMitre => self.join_mitre_selected(l),
            ModelKey::JoinLast => self.join_as_last(l),
            ModelKey::Group => {
                crate::groups::GroupsExt::group_selected(self);
            }
            ModelKey::Ungroup => {
                crate::groups::GroupsExt::ungroup_selected(self);
            }
        }
    }
}

#[easy_ext::ext(JoinMitreExt)]
pub impl App {
    /// TW: the two walls or beams selected are joined with a mitre, by the kernel's own join. Not
    /// two of them, or not meeting: refused, and the banner says so.
    fn join_mitre_selected(&mut self, l: Language) {
        self.modeller.refusal = None;
        let picked = self.selected_bodies_in_order();
        let Some(made) = bim_core::ConnectionDef::of(bim_core::ConnectionKind::Mitre, &picked).filter(|_| picked.len() == 2) else {
            self.modeller.refusal = Some(bim_core::Refusal::WallJoin);
            return;
        };
        self.put_join(l.text("Verbinding", "Connection"), made);
    }

    /// JT: the connection selected, or the one of the two elements selected (made where they have
    /// none), gets the type last given to one of its sort: a fitting that of a fitting, a join of
    /// two walls that of walls.
    fn join_as_last(&mut self, l: Language) {
        use bim_library::connection::Between;
        self.modeller.refusal = None;
        let picked = self.selected_bodies_in_order();
        if let [a, b] = picked[..] {
            let between = |c: &bim_core::ConnectionDef| c.kind != bim_core::ConnectionKind::Cut && c.joins(a) && c.joins(b);
            let there = self.modeller.model.iter().find(|e| matches!(&e.shape, bim_core::Shape::Connection(c) if between(c))).map(|e| e.id);
            match there {
                Some(id) => self.select_modelled(id),
                None => self.put_join(l.text("Verbinding", "Connection"), bim_core::ConnectionDef::new(bim_core::ConnectionKind::Butt, a, b)),
            }
        }
        let Some(bim_core::Shape::Connection(now)) = self.defined().map(|e| e.shape.clone()) else { return };
        let planar = now.members().all(|id| self.modeller.model.get(id).is_some_and(|e| e.base() == bim_core::BaseKind::Planar));
        let fits = |id: &&String| {
            self.library.connection_type(id).is_some_and(|t| t.between == if planar { Between::Planars } else { Between::Members } && t.recipe.is_fitting() == now.kind.is_fitting())
        };
        if let Some(last) = self.connection_view.recent.iter().find(fits).cloned() {
            let _ = self.update(Message::JoinType(last));
        }
    }
}
