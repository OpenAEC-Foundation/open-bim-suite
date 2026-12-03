# Base elements: one element, a class and a type

**Status:** 2026-12-03.

The Modeller builds everything from the base elements of `bim-core`:

| Base element | Definition | Forms and roles |
| --- | --- | --- |
| planar | `PlanarDef` | `Wall`, `Slab` (with `SlabRole`: floor, roof, ceiling), `Stair` |
| linear | `LinearDef` | `LinearKind`: beam, column, member, duct, pipe, cable tray, pile, reinforcing bar |
| point | `PointDef` | `PointRole`: object, equipment, terminals; doors and windows are points with an opening |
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
  the fields the file already has, in this order: a pile (a pile number or a pile type), a
  reinforcing bar, a run of a service (the `role` of the `LinearDef`), and otherwise a column,
  a beam or a member by the way the axis runs. What a kind has and may do is a method of
  `LinearKind` (`takes_grade`, `takes_fall`, `may_carry_reinforcement`, `may_register_as_pile`,
  `has_grips`, `is_service`, `ifc_class`, ...). A row of the properties pane, a field of the
  placing strip or a command that only some linear elements have asks the kind, never the IFC
  class and never `role`, `reinforcing_bar` or the pile fields themselves.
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

## A new kind of element is asked for

1. First try a base element with a class and a type from the library: a role, a build-up, a
   profile or a system type.
2. Only when the geometry is not one of the five (not a profile along a line, a layered plate, a
   point with a size, a pattern on a line, a relation) does a new base element come into
   question, and then in `bim-core` with its own tests, never as code of one tool.
3. Every tool, panel, schedule and export reads the base element and its class; none keeps a list
   of its own per class.

## Left open

- The library's build-up role `Roof` is exported as an `IfcSlab` with the predefined type `ROOF`,
  while an element made a roof has the class `IfcRoof`. Which of the two the export should write
  for a roof is for the owner to say.
