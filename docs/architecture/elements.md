# Base elements: one element, a class and a type

**Status:** 2026-12-03.

The Modeller builds everything from the base elements of `bim-core`:

| Base element | Definition | Forms and roles |
| --- | --- | --- |
| planar | `PlanarDef` | `Wall`, `Slab` (with `SlabRole`: floor, roof, ceiling), `Stair` |
| linear | `LinearDef` | `LinearRole`: member (beam, column, brace), duct, pipe, cable tray |
| point | `PointDef` | `PointRole`: object, equipment, terminals; doors and windows are points with an opening |
| system | `SystemDef` | curtain wall, frame, timber frame, panelised floor |
| connection | `ConnectionDef` | where elements meet: butt, mitre, cut, end plate, fittings |

## The rule

- A wall, a floor, a roof and a ceiling without a system are the same planar element. They differ
  in their IFC class (`IfcWall`, `IfcSlab`, `IfcRoof`, `IfcCovering`), which `Element::class`
  works out in one place from the shape; no code of a tool or a panel branches on the class where
  the planar element serves.
- A beam, a column, a duct, a pipe and a cable tray are the same linear element in another role.
  Placing, selecting, grips, edit mode, typed lengths and joins work on `Shape::Linear`, whatever
  its role.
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
