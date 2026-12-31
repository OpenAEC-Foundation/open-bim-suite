//! Access to the open project from the read-only Viewer.
use crate::app::ext::*;
use crate::app::{App, Message};

#[easy_ext::ext(ViewerExt)]
pub impl App {
    fn set_viewer_mode(&mut self, viewer: bool) {
        if viewer && self.annotates {
            self.drop_grab();
            self.select_tool();
            self.modeller.slab_drag = None;
            if let Some(mut sketch) = self.modeller.sketch.take() {
                sketch.held = None;
                self.modeller.parked_sketch = Some(sketch);
                self.update_units();
            }
            self.modeller.offset = None;
            self.modeller.pair_edit = None;
            self.modeller.matching = None;
            self.moving_model = None;
            self.draw_tool = None;
            self.dragging_view = None;
            self.reference_target = None;
        }
        self.annotates = !viewer;
    }
}

#[easy_ext::ext(MessageViewerExt)]
pub impl Message {
    /// Allow inspection and presentation. New authoring commands stay out of the Viewer by default.
    fn allowed_in_viewer(&self) -> bool {
        use Message::*;
        matches!(self,
            OpenDialog | OpenFolderDialog | AddDialog | Open(_) | Dropped(_) | Picked(_) | AddPicked(_) | AddSeveral(_) | CancelLoad | Loaded(_) |
            ModelVisible(..) | PickModel(_) | LookAtFiles | RereadModel(_) | ToggleFolder(_) | ViewOrder(_) | ProjectView(_) | Origin(crate::app::origin::Message::Map(..) | crate::app::origin::Message::Report(_) | crate::app::origin::Message::CopyReport(_)) |
            BuildFilmDialog | BuildFilmPicked(_) | BuildFilmDone(_) | RenderDialog | RenderPicked(_) | Saved(_) |
            Mode(_) | ToggleGrid | ToggleFlipUp | Theme(_) | Tab(_) | Preset(_) | Ortho(_) | Fit | NavigateSheet { .. } |
            ToggleLayersPanel | TogglePropertiesPanel | Layer(..) | AllLayers(_) | ToggleLayerGroup(_) | LayerGroup(..) |
            LayerFilter(_) | SideTab(_) | LayersQuery(_) | Navigate(_) | Cube(_) | ApplyView(_) | ToggleGrids |
            ToggleExplorer(_) | ToggleViewGroup(_) | ExplorerTab(_) | ElementTree(_) | OpenPlan(_) | OpenDocSheet(_) | ReleaseView(_) |
            Docs(crate::app::docs::DocsMessage::Close) | WalkKey { .. } | WalkStop | Modifiers(_) | KeyNavigation(_) | MouseButtons(_) | DrawingOnPaper(_) | PickOnSheet(_) | PickAllOnSheet(_) | PickMark(_) | PickUnder { .. } | DragDone |
            ToggleViewsIn3d | ToggleAmbient | ToggleSun | SunDay(_) | SunTime(_) | CloudColor(_) | Field(_) | ToggleCloudDepth | Analysis(_) | AnalysisScale(_) |
            AnalysisScaleDone | ToggleGridHeadsHidden | ToggleGridDims | ToggleCropShown | CropRegionShown(_) | ToggleLevels3d | ToggleZeroCubeNew | ToggleThinLines | ToggleFrontCut | ExportMenu(_) | ExportDrawing(_) | SheetExport(_) | SheetsExported(_) |
            Exported(_) | SelectTab(_) | TileViews(_) | WorkBeside | CloseTab(_) | OpenSheet(_) | OpenDraft(_) | PickDraft(_) | ShowSheet(_) | CloseSheet(_) |
            SheetView(_) | OpenSchedule(_) | ShowSchedule(_) | CloseSchedule(_) | ExportSchedules | ExportBars | ScheduleRow(..) |
            ScheduleScroll(_) | Schedules(..) | Drawings(..) | CutAhead(..) | CutFaces(..) | OpenIfc | CloseIfc | IfcView(_) | IfcCards(_) |
            IfcScroll(..) | IfcPick(_) | IfcToggle(_) | IfcRelation(_) | IfcQuery(_) | IfcNext(_) | ToggleSection | ResetSection |
            SectionToSelection | ToggleSectionFill | Section(_) | SectionSlider(..) | SectionTurn(_) | TogglePlane | FlipPlane |
            PlaneMove(_) | PlaneSlider(_) | ToggleExplode | ExplodeMode(_) | Explode(..) | ResetExplode | Measure(_) |
            MeasureFinish | MeasureEdges(_) | StructuralGrid(_) | MeasureDelete(_) | MeasureNote(_) | MeasureClear |
            MeasureLength(_) | MeasureArea(_) | MeasureVolume(_) | MeasureDecimals(..) | Undo | Redo | SelectWhere(..) |
            SelectLayerOfSelection | HideSelection | IsolateSelection | ShowAllElements | ToggleRevealHidden | UnhideSelection | ContextMenu(_) | CloseContextMenu |
            Escape | DropSelection | Pressed(_) | Tick | TakeShot | Shot(_) | Remote(_) | ShowWaiting | RemoteShot(_) | Crew(_) | ClearMeasurements |
            // a drawing the page around the viewer lays under the model
            UnderlayRead(..)
        )
    }

    /// Making and marking the 2D views and sheets of the window: what the command `drawings`
    /// allows in the read-only viewer too, once it was called.
    fn marks_a_drawing(&self) -> bool {
        use Message::*;
        matches!(self,
            NewPlan(_) | NewPlanOf(..) | RemovePlan(_) | NewDependentView | MakeIndependent(_) | NewSection(..) | NewIsometric(_) | IsometricFrom(..) | RemoveSection(_) | NewSheet(_) | RemoveSheet(_) | ArrangeSheet(_) |
            PlaceOnSheet(..) | MoveOnSheet(..) | DragOnSheet(..) | ShiftPicked(..) | MoveTitle(..) | SetTitleType(..) | DropOnSheet(..) | GrabView(_) | LetGoView | CropPlan(..) |
            DimensionTool(_) | AddDimension(..) | FlipDimension | ShiftDimensionLine(..) | MoveDimensionReference(..) | EndDimensionChain | DimensionValue(_) | DimensionValueApply |
            NoteTool(_) | NoteText(_) | AddNote(..) | MoveNote(..) | TurnNote(..) | LevelTool(_) | AddLevelMark(..) | SpotBasis(_) | LevelMarkBasis(..) | PickLevel(_) | LevelCopyText(_) | LevelCopyApply | LevelCopyAt(..) | LevelCopyCancel |
            LabelTool(_) | LabelType(_) | LabelAt(..)
        )
    }
}
