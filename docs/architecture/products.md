# Four products from one code base

**Status:** proposal of 2026-11-09, built in small steps. The switch is in the app, and each
product builds on its own; per module the owner decides where it belongs (the questions at the end).

## Intent

Open BIM Suite is turning from a viewer into a modeller. The owner wants one code base
that is several products, each with its own build and its own interface:

- **Viewer**: open any BIM or CAD file, look at it, measure it, cut it, read its properties.
- **Modeller**: make a BIM model from the five base elements of `bim-core` (wall, slab, column,
  beam, curtain wall, object, connection), with levels, views and sheets.
- **BIM Validator**: where a team checks models together and agrees on what to change.
- **Pointcloud** (added 2026-11-16): open point clouds, look at them, measure and cut them, make
  meshes of them (terrain, surface, closed), export their points (LAS, LAZ, E57, PLY, XYZ, PTS,
  CSV; all, a share, or what lies in the section box) and their meshes (OBJ, PLY, STL, DXF, DWG,
  IFC), draw a slab at a face of the section box as DXF or DWG, and read what a file holds. These
  jobs are done by the library of Open Pointcloud Studio (`pointcloud-core`, LGPL-3.0-or-later,
  at the tag of a release and without its network feature), a dependency behind the feature
  `pointcloud` on the desktop; the interface of that app is not taken over. Every job reads the
  cloud's own file, not the thinned points of the view, and works in the coordinates of that
  file; a mesh is added to the project as a model over the cloud, in a copy moved to where the
  view draws the cloud. The code is `crates/suite-pointcloud/`.

Not three repositories, not three apps glued together: one `App`, one window, one project. The
switch at the top right of the window moves between the three; each shows its own ribbon, panels
and start screen over the same open project (models, document, selection, camera).

## The rule

A module is **shared** unless it serves one product only. Shared modules carry no product
feature and stay as they are. A module that serves one product moves behind that product's Cargo
feature when it is worth leaving out of the others (a dependency, size, a licence, a command the
other products should not offer). Until then the product decides only what its interface shows.

## Modules

| Module | Viewer | Modeller | Validator | Proposal |
| --- | :-: | :-: | :-: | --- |
| `vendor/openaec-ui`: window, tokens, widgets, icons, languages | ✓ | ✓ | ✓ | shared |
| `src/shell/`: title bar, product switch, project tabs, Bestand, settings | ✓ | ✓ | ✓ | shared; the ribbon and panels per product |
| `crates/suite-read/src/loaders/`, `crates/suite-domain/src/scene/model.rs`: every format to one mesh model | ✓ | ✓ | ✓ | shared |
| `src/view3d/viewport/`, `view_cube`, `selection`, `section`, `measure/`, `history` | ✓ | ✓ | ✓ | shared |
| `src/app/common/layers.rs`, properties, explorer (Model, Levels, Views) | ✓ | ✓ | ✓ | shared |
| `crates/suite-domain/src/document.rs`: levels, plans, sections, sheets, dimensions, texts (IfcX shape) | read | edit | read, annotate | shared document; editing belongs to the Modeller (question 3) |
| `src/app/common/views.rs`, `src/app/drawings/{paper,sheets}.rs`, `crates/suite-domain/src/drawing/{sheet_layout,cut,primitives}`, `export/{cad,pdf,svg}` | ✓ | ✓ | – | question 3: drawing production in the Viewer, the Modeller or both |
| `crates/suite-domain/src/export/{ifc,ifcx,ifcx_structure}.rs`, `src/app/common/ifc.rs` (IFC tab) | ✓ | ✓ | ✓ | shared |
| `src/app/common/{schedules,grids}.rs`, `src/app/drawings/marks.rs`, `src/view3d/annotations.rs` | ✓ | ✓ | ✓ | shared |
| `crates/bim-structural`, `crates/suite-domain/src/structural/`, `src/app/common/structural.rs` | show | show, later edit | show | shared |
| `crates/bim-core`, `crates/suite-modeller`: the kernel and the modelling tools | – | ✓ | – | **Modeller**; first module behind `modeller` |
| validator and BCF crates of the draft validator branch | – | – | ✓ | **Validator**, behind `validator` |
| `crates/suite-domain/src/view3d/explode.rs`: exploded view | ✓ | – | ✓ | shared |
| `crates/suite-library/`: Library, the libraries a project draws on (general, country, company, project) | – | – | – | **Library**, a product of its own on the switch in every build (alpha): a first setup that shows what each source holds in 2D and 3D |
| `crates/bim-docs`, `crates/suite-docs/`: Docs, the documents of the project folder (desktop) | link | link | link | **Docs**, a product of its own on the switch in every desktop build; the other products only list the documents of a selected element, and a click on one goes to Docs |
| `src/remote/mod.rs`, `src/remote/mcp.rs`, `open-3d-viewer-mcp` | ✓ | ✓ | ✓ | shared; tools per product later |
| `src/platform/{desktop,web,gpu,managed,bench}.rs`, `crates/suite-domain/src/managed.rs` | ✓ | ✓ | ✓ | shared platform code |

## Builds

Cargo features say which products a build holds; binaries say which product a build is.

| Build | Command | What it shows |
| --- | --- | --- |
| Studio (the app as released) | `cargo build --release` | all three, with the switch; starts in the product used last |
| Viewer only | `cargo build --release --no-default-features --features viewer` | the Viewer, no switch |
| Modeller | `cargo build --release --bin open-bim-modeller` | the Modeller only |
| BIM Validator | `cargo build --release --bin open-bim-validator` | the Validator only |
| Pointcloud | `cargo build --release --bin open-bim-pointcloud` | Pointcloud only |
| Web | `trunk build` | all three; `?product=modeller` starts in that product |

- Features `viewer`, `modeller` and `validator` are all on by default. A product binary needs
  its feature (`required-features`), so a build without it leaves the binary out.
- Cargo unifies features within one invocation, so a slim product build is a build of its own:
  `cargo build --release --no-default-features --features modeller --bin open-bim-modeller`. The
  draft validator branch learned the same: one invocation per product.
- A build without any product feature stops with a compile error that says so.
- Each product has its name (window title, About) and its id in the installer catalogue, so an
  update notice only offers that product. The Studio keeps the viewer's name and id
  (`open-3d-viewer`), so installed copies keep updating. Preferences stay shared: one family, one
  user. Remote control (MCP) goes to the program started last, as with two viewers today.
- CI checks the product binaries and each feature on its own (`cargo check` for wasm32, which
  checks only the app crate again), besides the tests of the default build.
- A release ships one program under one version number. On Windows the suite, the Viewer, the
  Modeller, the Validator, the Collaborator and the platform each have an installer: the same
  program in a folder of its own, started with `--product`.

Two pictures (in Dutch): [how the suite is put together](overzicht-opbouw.svg) and [how a release
is made](overzicht-releases.svg).

## Take-off and the Collaborator (2026-12-22)

Two products split off the Validator, each with its own place on the switch. They show parts of
the Validator's panel and share its state (`App::collab`): the same models, rule set, issues and
packages, whichever of the three is shown. No data moved; only what each product shows did.

- **Validator**: model quality. Its panel bar holds Checks, Clashes, Compare, Colours and
  Classification, and it opens on Checks. Ribbon: **Validate** (models, check, optimize IFC,
  clashes, rule set) and **View**.
- **Take-off**: the take-offs (the former *Takeoff* tab): the models and the take-off panel.
  Ribbon: **Take-off** (models, rule set) and **View**.
- **Collaborator**: working with the other parties. Its panel bar switches between Issues (BCF)
  and Work packages. Ribbon: **BCF** (the `bcf.*` commands) and **View**.

Switching products sets the panel's tab to one of the product's own (`Studio::set_product`). The
Collaborator's key is `collaborate`: `collaborator` was the Validator's earlier name, and
preferences or links with it still open the Validator. Both products are built where the
Validator's panel is (`validator`, not on the web), and `open-bim-validator` offers them beside
the Validator.

## What each product shows

| | Viewer | Modeller | BIM Validator |
| --- | --- | --- | --- |
| Ribbon | **Start**: file, display, show, IFC, camera, selection, section, measure, more | **Model**: planar, linear, system, point, openings (door, window), connection, modify. **Project**: levels, views, sheets, library. **Annotate**: dimensions and texts in the plan or sheet shown. **View**: the Viewer's display, camera, section and measure groups (see `docs/superpowers/specs/2026-11-10-modeller-ribbon-design.md`) | **Collaborate**: file (open, add), issues, check, comments, share. **View** |
| Left panel | Explorer: Model, Levels, Views | Explorer: Model, Levels, Views | The open models and the part chosen: Checks, Clashes, Compare, Colours or Classification |
| Right panel | Properties, Layers | Properties (the element's definition), Layers | Properties, Layers |
| Start screen | Open a model | New model, or open one | Open the project's models |

What is the same in all three: the title bar with the switch, project tabs, document tabs (3D,
plans, sections, sheets, schedules, IFC), the status bar, Bestand and the settings. Switching
keeps the project; it ends a modelling tool that was on.

## The BIM Validator: what it holds

Built and working on the desktop (the feature `validator`; not on the web yet). Its code is in
`crates/suite-validator` (the panel in `src/panel/`), its state and events in
`crates/suite-app/src/app/kinds/validator.rs`, the checks themselves in `crates/bim-validator-core`
and BCF in `crates/bim-bcf`.

1. **Federated models**: the discipline models of a project open together, each with its own
   visibility and origin; a model can be left out of a run.
2. **Checks**: against an `.ids` and against rule sets for model quality; per rule what passed,
   failed or could not be checked, the failed elements selected and coloured. A report goes out as
   PDF, HTML or CSV.
3. **Clashes**: tests between two sides chosen by model, layer, class or name: crossing, too
   close, and room that has to stay free; and a matrix between disciplines. A test only between
   models counts the models within one file too (a coordination file, a project package). A run
   keeps what it found for the next.
4. **Compare**: two versions of a model against each other.
5. **Colours and classification**: the model coloured by a property, and classes by rules.
6. **Issues (BCF)**, in the Collaborator: an issue on a selection with its viewpoint, comments,
   assignee, status, priority and due date; `.bcfzip` in and out; a failed check or a clash
   becomes an issue in one step. A project is shared through a folder or a BCF server.
7. **Take-offs**, in Take-off: the elements grouped by up to two properties with count, length,
   area and volume.

Not there yet: the Validator in the browser, and notes drawn in 3D or on a sheet.

## Questions for the owner

1. **Validator**: are these the right parts, and which comes first? Proposal: IDS checking and
   BCF issues, from the draft validator branch.
2. **Names**: working names are *Open BIM Suite* (the Studio and the Viewer), *Open BIM
   Modeller* and *Open BIM Validator*. Other names?
3. **Drawings**: sheets, dimensions and drawing export: Viewer, Modeller, or both?
4. **Installers**: publish the Modeller and the Validator as installers of their own now, or
   only the Studio with its switch until they are further?
5. **The draft validator branch**: move its validator and BCF crates into the Validator on
   this structure?

## Calls made in writing this

- One `App` and one window; the product is a property of the window shell (`Studio`), not of the
  project, so every project tab shows in the product chosen.
- The Viewer loses the Model tab; modelling is the Modeller's.
- Product names on the switch are names, the same in every language.
- Code moves behind features module by module, starting with `bim-core` and the modeller; the
  features so far decide which products a build offers, and leave the code where it is.
