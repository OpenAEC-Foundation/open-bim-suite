# Base elements: one element, a class and a type

**Status:** 2026-12-03.

`bim-core` stands apart from the app: another program can use it without a window, as
`cargo run -p bim-core --example house -- house.obj` does (`crates/bim-core/examples/house.rs`).

The Modeller builds everything from the base elements of `bim-core`:

| Base element | Definition | Forms and roles |
| --- | --- | --- |
| planar | `PlanarDef` | `Wall`, `Slab` (with `SlabRole`: floor, roof, ceiling), `Stair` |
| linear | `LinearDef` | `LinearKind`: beam, column, member, duct, pipe, cable tray, pile, reinforcing bar |
| point | `PointDef` | `PointRole`: object, equipment, terminals; doors and windows are points with an opening; an opening (`OpeningKind::Void`, `IfcOpeningElement`) is an element of its own, with a draft, and can follow a door or a window (`crates/bim-core/src/void.rs`) |
| system | `SystemDef` | curtain wall, frame, timber frame, panelised floor |
| connection | `ConnectionDef` | where elements meet: butt, mitre, cut, end plate, fittings |

## The rule

- A wall, a floor, a roof and a ceiling without a system are the same planar element. They differ
  in their IFC class (`IfcWall`, `IfcSlab`, `IfcRoof`, `IfcCovering`), which `Element::class`
  works out in one place from the shape; no code of a tool or a panel branches on the class where
  the planar element serves.
- A beam, a column, a duct, a pipe, a cable tray, a pile and a reinforcing bar are the same
  linear element in another kind. Placing, selecting, grips, edit mode, typed lengths and joins
  work on `Shape::Linear`, whatever its kind.
- `Element::linear_kind()` is the single place the kind is read from an element. It follows
  the data the file already has, in this order: a pile or a reinforcing bar (the element's
  `LinearData`, see below), a run of a service (the `role` of the `LinearDef`), and otherwise a
  column, a beam or a member by the way the axis runs. What a kind has and may do is a method of
  `LinearKind` (`takes_grade`, `takes_fall`, `may_carry_reinforcement`, `may_register_as_pile`,
  `has_grips`, `is_service`, `ifc_class`, ...). A row of the properties pane, a field of the
  placing strip or a command that only some linear elements have asks the kind, never the IFC
  class and never `role` or the data of a kind itself.
- The IFC class of a linear element is the output vocabulary of its kind (`LinearKind::ifc_class`).
  It is written to exports and matched by the rules of a user (validator, annotations,
  templates, layers); it is not read to decide what an element may do.
- The library names the type of a kind with its own role (`bim_library::LinearRole`: it also has
  mullion and skirting, and no reinforcing bar). The two meet in `LinearKind::library_role`,
  `From<bim_library::LinearRole> for LinearKind` and `LinearRole::of_library`; no caller maps
  between them by hand. The names written in files stay as they were: the kernel's role in
  snake_case, the library's in kebab-case (pinned by tests).
- Connections of linear elements work in one way, whatever the kind. `LinearKind::join_rules(other)`
  is the one rule table: what an end meeting an end, an end meeting a side and two ends in one
  line with different profiles become (`Make`: bend, tee, transition for two of one service kind;
  mitre or butt for every other pair). `Model::update_joins` asks it and has no branch of its
  own. `LinearKind::runs_with` says which kinds make one connected run (the three structural
  kinds make a frame, a service kind only its own), so `Model::network` answers for a frame of
  beams and columns as for a run of ducts, and `select_network` selects either. A fitting keeps
  the stored `role` it was written with (file format unchanged); the code reads the kind.
  `LinearKind::has_risers` says which kinds get a vertical run of their own profile where a run
  starts above or below the end of another or over a connector (services); `vertical_run` makes
  it for any kind.
- How elements meet has one vocabulary: `bim_library::meeting::Meeting` (butt, mitre, butt to
  profile, bend, tee, transition, cap, coupling), in the lowest crate that needs it. Its key word
  (`Meeting::id`: the type keys `steel.butt-to-profile`, `services.bend.duct`), its English
  name as data (`Meeting::english`: the exported "Kind" property) and its names in the four
  languages (`Meeting::name`, `Meeting::named_for` for a fitting of a run: "Bocht kanaal") are
  written there and nowhere else. What carries the payload of a meeting stays what it is: the
  library's `Recipe`, the kernel's `ConnectionKind` and `join::JoinKind` (a plate's sizes, a
  fitting's radius and run); each answers `meeting()` with what it is, and `is_fitting` follows
  from that. The style a service type takes for its fittings (`BendStyle`, `TeeStyle`,
  `TransitionStyle`: elbow, saddle, concentric, ...) is another thing and is named so. The
  words files hold (the serde forms of `ConnectionKind`, `JoinKind`, `Recipe`, the type keys,
  the fittings of a service type) are pinned by `crates/bim-core/tests/stored_names.rs` and
  `crates/bim-library/tests/stored_names.rs`; the conversions between recipe and connection
  stay in `suite-library`'s `connections.rs`, where the library meets the file.
  What still spells a meeting out: interface labels of the choices in the properties pane and the
  commands (`Stomp`, `Verstek`: a short Dutch word where `Meeting::name` is the full rule name),
  and the interface word of a fitting made automatically (`Bocht`, `T-stuk`, `Verloop`).
- One tool places every linear kind: `ModelTool::Linear(kind)`. The ribbon keeps a command (id,
  name, icon, alias) for each of column, beam, duct, round duct, pipe and cable tray
  (`ModelTool::LINEAR`); each starts the one tool with its kind preset, and the right pane has a
  Kind choice that switches the kind while the tool stays on. A round duct is a duct with a round
  section (`Settings::round`), not a tool of its own. What differs between the kinds when they
  are placed is data: `reference(kind)` says how the clicks become the axis (stands on its level
  from one click, its top at a height, its centre at a height with a rise), the capabilities of
  the kind say which rows show (`takes_fall`, `takes_grade`, `is_round`) and `Settings::default_for`
  its usual size. `tool_shape` has one path for them. What still differs by kind is only
  the profile family: a type or a steel profile for a member, a sheet profile for a service.
- Equipment and terminals are point elements with a `PointRole`.
- The class is a property that can be changed afterwards, without the element being made again:
  `Shape::with_slab_role` (floor, roof, ceiling; the Kind row of a selected slab).

## The data of a kind

What a kind has beside the line and the profile is one value of the element, `Element::kind_data`
(`bim_core::LinearData`, in `kind_data.rs`): `None` for most kinds, `Pile(PileInfo)` (the issued
number, the mark, and the type, cone resistance profile and driving zone with its lock) and
`Bar(BarInfo)` (the leg of a hairpin). Code asks the element: `Element::pile()`,
`pile_number()`, `pile_mark()`, `pile_data()`, `bar()`, `hairpin_leg()`, and changes it through
`kind_data.pile_mut()` and `kind_data.pile_data_mut()`; it does not read optional fields beside the
definition. The data says the kind (`LinearData::kind`), so there is no flag beside it that can
disagree: a pile has no bar flag. Not part of it, because they belong to another element than the
linear one: the driving zone's own values on a slab (`Element::zone`) and the bar areas of a wall
or slab (`reinforcement_areas`); the reinforcement of a concrete member (`reinforcement`,
`nets`, `extras`) is one for every kind that carries it.

In files nothing changes: `LinearData` is flattened into the element and written as the loose
fields earlier versions hold (`pile_number`, `pile_mark`, `pile`, `reinforcing_bar`,
`hairpin_leg`), and read from them, under `openaec::obs::modelElement` and the legacy
`openaec::element` alike (pinned by `crates/bim-core/tests/old_forms.rs` and a literal file in the
export tests of `suite-domain`). A pile has a number or a `pile`, a bar `reinforcing_bar` or a
`hairpin_leg`, a pile before a bar as the kind always followed them. Three forms that no version
wrote and that never meant anything change on a read and write: a `pile_mark` with neither number
nor type is dropped; the bar fields of a pile are dropped; `hairpin_leg` without
`reinforcing_bar` reads as a bar. A pile with neither number nor type is written with an empty
`pile`, so it stays a pile.

What still branches by kind, and why: the structural plan draws a beam, a column and a pile each
in its own way (`structure.rs`: how they look is the kind's, not data of the element); a column
that ends below its level counts as a pile there (`LinearKind::is_pile_candidate`); the commands
and rows only some kinds have ask a capability of the kind (`may_register_as_pile`,
`may_carry_reinforcement`, `takes_grade`), as the rule says. The registration of a pile has one path
(`Message::DesignatePiles`); the one for reinforcing bars, which no control sent, is gone.

### What an element may say beside its definition

Optional, none of it for most elements, and told from the kind by a capability, never by a class:

| Field of `Element` | Says |
| --- | --- |
| `bow` | How far the axis of a wall bows between its ends (`bowed.rs`): its openings are counted along the arc. |
| `laid` | How a run of a building service is laid (`model/laid.rs`): rigid, flexible (one smooth curve that goes on straight from what its ends are on, without bends or transitions) or provisional (a line, without fittings). `Model::run_length` gives the length along the curve. |
| `insulation`, `lining` | What lies round a run and against the inside of a duct (`model/insulation.rs`); a fitting takes both from its runs. |
| `fire_stop` | What closes a sleeve or an opening round the runs through it (`fire_stop.rs`): a part of the penetration, over its whole depth or so far from each face. |

What a join along a line does is on the connection (`ConnectionDef::line`, a `LineJoin`): the edge
finish, a bevel, a gap or how far the one goes into the other (`rebate`), which layers run through
and which stop (`core`), and a profile along the edge. A connection made of steps holds those of its
library type with it (`ConnectionDef::steps`): blocks, rods and bolts placed from the member that
runs through and the one that stops, of any kind, so a new type of that sort needs no code.

## The type of an element

One selector at the top of the right pane types whatever is selected (`type_select`): a
modelled element, a mark of a drawing, a grid line. The types come from providers, one per kind
of type; nothing in the view branches on the kind of element. An element holds its type as
follows, and an optional reference is written only when it is set, so a file without it reads as
it always did:

| Element | Type | Held as |
| --- | --- | --- |
| wall, floor, roof, ceiling | build-up | `PlanarDef::build_up` (the id, with a copy of the layers) |
| system | system type | `SystemDef::system_type` |
| beam, column, member, pile | linear type or steel profile | the profile's designation |
| duct, pipe, cable tray | service type | `Element::service_type` |
| door, window, object, stair | object type | `Element::object_type` |
| dimension | dimension style of the document | the style's place among the document's |

The linear element is one element with a `LinearKind`: a member and a run of a service go through
the same provider, which asks `Element::linear_kind` and `LinearKind::carrier` for the family of
types it takes. What a type gives (a wall's thickness, a door's size) is a value of the element
that is shown and not typed in (`type_defined`).

### Types of annotations

A text, a drawn line, a section mark and a grid line each have named types in the document,
kept like the dimension styles (`document/annotation_types.rs`), not in the library. The first
type of each kind is the standard type ("Standard"); it cannot be removed or renamed. A mark
holds the type's name and also the type's values, so the drawing code is unchanged. A mark
without a type name (a file of an earlier version) takes the type whose values it has, and is
"Own" when none matches, so an old document reads and looks as before.

| Mark | Type holds | Provider |
| --- | --- | --- |
| text (a level mark is a text with a flag) | size, typeface, alignment | `type_marks::Texts` |
| drawn line | a line style of the drawing standard | `type_marks::Lines` |
| section mark | kind, depth looked, scale | `type_marks::Sections` |
| grid line | bubble radius, extension past the ends | `type_marks::Grids` |

"Own" marks get Make type (a type named "Own N") and every type can be duplicated, edited
(its fields are in the selector's block), renamed and deleted. Each of these is one step of the
normal undo history together with the marks that followed (`Step::annotations`).

### A project type follows the general library

A type taken from the general library keeps a link (`bim-library/src/link.rs`): the source
library, the id in it and the state taken (a fingerprint of the type without its id). It is kept
in `Library::links` and written as `openaec::links`; a file without the attribute reads as before
and its types stay as they are (the selector offers "Link to library type" where a library type
is exactly the same).

- While a link is in sync a change in the general library reaches the project type and the
  elements follow through type-follow, as one undo step.
- The change arrives when a project is opened and on "Update from library". The general library
  is read-only inside the app, so there is no live case and no server.
- A linked type is not edited silently: an edit that changes a linked type is refused with a
  message, until the explicit "Break link". Then the type is "Project-specific". "Restore link"
  takes the library's version again.
- Doors, windows, objects, stairs and service types follow like build-ups do. A door or window
  re-typed takes the difference of the sill height of the two types.

## A new kind of element is asked for

1. First try a base element with a class and a type from the library: a role, a build-up, a
   profile or a system type.
2. Only when the geometry is not one of the five (not a profile along a line, a layered plate, a
   point with a size, a pattern on a line, a relation) does a new base element come into
   question, and then in `bim-core` with its own tests, never as code of one tool.
3. Every tool, panel, schedule and export reads the base element and its class; none keeps a list
   of its own per class.

## The IFCX attributes of a modelled element

A modelled element is a node with its `bsi::ifc::class`, its mesh and these attributes:

| Attribute | Holds |
| --- | --- |
| `openaec::obs::modelElement` | The suite's own definitions: the element's and those of the connections it is the primary member of. The suite rebuilds the element from this alone. |
| `openaec::wallDefinition` | A wall's axis (`start`, `end`, in the plan), `base`, `height` and `thickness`, in metres (`unit`), in the project's frame (`frame`). Its `kind` is `straight`, or `arc` with the `bulge` of the axis: the tangent of a quarter of the arc's angle, above zero where it bows to the right of its way. What is turned out of its upright place has a `tilt`: the `turn` (a quaternion, x y z w) about the origin and the `shift` after it that bring the definition to its place. |
| `openaec::slabDefinition` | A slab's `role` (`floor`, `roof`, `ceiling`, `ramp`), its `outline` and `holes` in the plan (rings of points; `bulges` where edges of the outline are arcs), its `top` and `thickness`, and the `slope` it has, with `unit`, `frame` and `tilt` as a wall. |
| `openaec::opening` | On the node of an opening: the paths of what it is cut in (`host`) and of what stands in it (`fills`). The size is beside it in `bsi::ifc::prop::Width`, `Depth` and `Height`, from the zero of its placement: along the host, through it, up. In a wall along an arc it stands square to the arc at its middle, in a tilted wall it is tilted with it, and through a sloping floor it reaches from the lowest of the underside to the highest of the top there. Such a node has `openaec::derived` and is not read as an element, unless it is an opening element itself. |
| `openaec::derived` | On a node the suite makes from the others and does not read back: `opening` (the hole a door makes), `space`, and `part`: a plate, a bolt, an anchor or a weld under the node of its connection, with its own class and predefined type, its mesh, its material and, for a bolt, `NominalDiameter`, `NominalLength`, `Grade`, `Standard`, `Nuts`, `Washers` and `Weight`. The node of the connection then has no mesh itself. |
| `openaec::materialLayerSetUsage` | How a wall or slab with a build-up uses its layer set: `layerSet` (the path of its node), `reference` (`axis` for a wall, `top` for a slab), `direction` (`right-to-left` along the axis, exterior on the right; `downward`), `offset` and `thickness`. |
| `openaec::materialLayers` | On a node of its own: an ordered set of layers (`material`: the path of the material's node, `thicknessM`, `cavity`). Elements of the same build-up and layers share one node. |
| `openaec::materialLayerSet` | On an element: the path of the node of its layer set. An element read from an IFC file has this alone, with its set in `openaec::materialLayers`. |

`openaec::element` is the name `openaec::obs::modelElement` replaces. It is still read (the new
name wins where a layer holds both, so a file of an earlier version and a layer over it compose),
and never written. IFCX Explorer uses the same name for a description of an element; a value that
is not a modelled element is ignored by the suite and the node is drawn from its mesh. The file's
`schemas` stays empty: the suite writes no schema entries for these attributes.

The names and forms are those of the shared schema (github.com/OpenAEC-Foundation/ifcx-schema). Every
file names its release in `imports`, before `data`; the release is set in `bim_library::schema`,
`bim_docs::register` and `web/platform/src/schema.js`, which a test keeps the same. A class has its
`uri`, a length or volume is a number in metres or cubic metres, and an empty field is left out.
Files with the names and forms of before are still read: `openaec::project`, `openaec::profile`,
`openaec::links` of a library, and a length as text with its unit.

Every file also has the release in its header (`openaecSchema`).

What a project has beside its elements is in nodes of their own, so that a model read from another
format and saved as IFCX loses none of it (`export/ifcx_beside.rs`, `export/ifcx_surface.rs`):

| Attribute | Holds |
| --- | --- |
| `openaec::obs::anchor` | The point of the world (`[x, y, z]`, metres) that what the suite wrote is relative to. The placement of the project, or of each element in a file of another program, brings it there. |
| `openaec::obs::information`, `phases`, `phasing`, `spaces`, `schedules`, `savedViews`, `drawnAs` | The information of the model with its georeference, its phases and what is made and goes in each, its spaces, schedules, views, and how these draw the elements. Elements are named by the paths of their nodes. |
| `openaec::obs::analysisModel` | A structural analysis model: `sam-json`, with the zero it is relative to. |
| `openaec::obs::texturing`, `image` | What the points of a mesh show of images, and an image (PNG). |
| `openaec::obs::splats` | The splats of the points of a cloud. |
| `openaec::properties` | The property sets and quantities of an element read from an IFC file, by the name of the set and of the property, as they read (with their unit). |
| `openaec::ifc4::element` | Of an element read from an IFC file with a class of a classification: its `globalId` and its `classifications`, each with `system`, `code` and `name`, and the location of the class as `uri`. |
| `openaec::elementType` | The path of the node of an element's type: of a modelled element in the library, of one read from an IFC file a node with the class of the type (`IfcWallType`), its name and its `PredefinedType`. |
| `openaec::obs::readSheet`, `readDrawing`, `readDrawingParts` | The sheets a read file brought with it (those of a Revit file) and the drawings on them, as they were read. |

Other attributes the suite writes, kept under their names until the owner names them:
`openaec::derived`, `openaec::grid`, `openaec::rooms`, `openaec::options`, `openaec::option`,
`openaec::variant`, the library's (`openaec::material`, `openaec::buildup`,
`openaec::lineartype`, `o3v::profile`, `openaec::systemtype`, `openaec::classification`,
`openaec::drawingset`, `openaec::viewtemplate`, `openaec::detail`), the drawing standard's
(`openaec::drawing::*`), `openaec::housestyle`, the document register's `openaec::document::*`
and the drawings' `o3v::*`. `openaec::buildup` is a reusable layer set as `openaec::materialLayers`
is; whether it becomes that name is for the owner to say. Piles, driving zones and reinforcement
travel inside `openaec::obs::modelElement` and as `bsi::ifc::prop::*` properties.

## Left open

- The library's build-up role `Roof` is exported as an `IfcSlab` with the predefined type `ROOF`,
  while an element made a roof has the class `IfcRoof`. Which of the two the export should write
  for a roof is for the owner to say.
