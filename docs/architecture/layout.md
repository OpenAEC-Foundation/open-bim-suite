# Layout of the source tree

**Status:** 2026-12-26. The tree is split into crates by layer; the readers and the 3D view have their own.

## Layers

From the top of the window down to the data:

1. `src/platform/`: what differs per host. `desktop.rs`, `web.rs`, `host.rs`, `gpu.rs`, `bench.rs`,
   `managed.rs` and the window helpers.
2. `src/shell/`: the title bar, product switch, project tabs, Bestand, settings and the ribbon
   data, one file per concern. `plugins.rs` and `plugins/` are the programs of others on the ribbon
   ([plugins.md](plugins.md)).
3. `src/app/`: the application. `app.rs` is a short parent; the state, messages, tasks, project,
   update and selecting code live in the files beside it, and `view/` draws the window.
   - `common/`: panels every product shows (layers, views, schedules, grids, IFC tab, structural).
   - `drawings/`: plans, sheets, paper, element drawings, marks.
   - `modeller/`, `validator/`, `library/`, `pointcloud/`, `site/`, `docs/`, `fm/`: one folder per
     product or panel group. `library/mod.rs` is the Library; `library/explorer_tab.rs` its
     explorer tab; `validator/collab.rs` and `validator/collab/` hold the collaboration panel.
4. `crates/suite-app/`: the state, the messages and what every product shares; the crates of the
   products (`suite-modeller`, `suite-library`, ...) stand on it.
   `crates/suite-view3d/`: the 3D view (`view3d/`) and the interface library (`ui/`: theme, icons,
   languages) below it. They know nothing of the state.
   `crates/suite-read/`: the readers of every format but IFCX and IFC. Only the program itself
   builds on it; `suite_read::install()` adds them at start.
   `crates/suite-domain/`: everything below the interface, with no window code.
5. `crates/bim-*` and the reader crates: the kernel, library, validator, GIS, civil, structural
   and docs crates, and one reader per format family.

Beside these layers in `src/`: `remote/` (`mod.rs`, `link.rs`, `mcp.rs`, `ui_control.rs`,
`structural.rs`) and `collab/`.

## What `crates/suite-domain/src/` holds

- `scene/`: model, selection, history, units, element class, phasing, fields, cloud colour,
  align, drawn elements, pick, pattern.
- `document.rs` and `document/`: levels, plans, sections, sheets, dimensions, texts.
- `drawing/`: `projection.rs` (plans, sections and views of the model, made by `bim-projection`), `primitives.rs` (2D primitives), hatching, sheet
  layout, title block, element drawing, underlay, raster, typeface.
  The projection itself is tested in its own crate, on bodies made in the test: `cargo test -p
  bim-projection` (what is cut, seen, hidden or nothing at all). Its `sources.rs` says which elements
  each line comes from ([drawings-in-ifcx.md](drawings-in-ifcx.md)). The tests beside
  `projection.rs` are of the app: that a model, its layers and what a view hides reach it as they
  should.
- `export/`: IFC, IFCX (and `ifcx_structure.rs`), CAD, PDF, SVG, XLSX, report.
- `loaders/`: how a file is opened, and the readers of the suite's own files, IFCX and IFC.
- `structural/`: analysis display, diagrams, pick and solids.
- `view3d/`: section, caps, views3d, explode, camera.
- `managed.rs` and `frame_log.rs`.

## Compile time

One crate compiles as one piece, and what stands on it waits. So:

- What many build on is small, and what is large has little on top of it. A change in a reader
  compiles `suite-read` and the program, not the interface or the products.
- Two crates that do not need each other compile side by side: the readers beside the 3D view and
  the products.
- A new format goes into `suite-read`, a widget or a pass of the 3D view into `suite-view3d`.

## Rules

- Dependencies point downward only: platform -> shell -> app (common first, then each product)
  -> suite-domain -> the crates. The compiler holds `suite-domain` and the crates to this; inside
  `src/` it is the rule new code follows.
- The app crate re-exports the old paths (`crate::model`, `crate::loaders`, `crate::document`,
  `crate::drawing2d`, ...) from `suite-domain`, so code and documents that use them keep working.
