# The stock of the Dutch library

What the libraries of the suite hold today, and what an office that draws a Dutch house or a
small utility building still misses. Written for issue 307. The numbers are counted by
`bim_library::ils::stock` (run `cargo test -p bim-library print_the_stock -- --ignored
--nocapture` to print them again).

## What the libraries hold

| | General library | Dutch library |
|---|---|---|
| Materials | 96 | 140 |
| Wall build-ups | 21 | 63 |
| Floor build-ups | 13 | 48 |
| Roof build-ups | 4 | 12 |
| Ceiling build-ups | 2 | 6 |
| Columns | 11 | 24 |
| Beams | 15 | 42 |
| Piles | 20 | 2 |
| Members, mullions, skirting boards | 2 | 22 |
| System types (frames, stud walls, curtain walls, cladding, floors, ceilings, roofs) | 94 | 0 |
| Object types (doors, windows, stairs, fittings, terminals) | 21 | 35 |
| Connection types (the connectors of the catalogue with them) | 231 | 0 |
| Service types and their covers | 20 and 12 | 0 |
| 2D components of Ocondat | 0 | 1,307 (1,296 with their drawing) |

The Dutch library is the INB template's types, the types of Project Ocondat, and the usual
layered build-ups, timber members, doors, windows and stairs (`bim_library::dutch`). These last are the suite's own
examples in sizes that are commonly made, of no maker: a start to change, not a specification. The
general library is the suite's own start.

## What a delivery still lacks (BIM basis ILS)

Of every build-up, linear type and system type, in both libraries:

| | Has it |
|---|---|
| The right IFC class and predefined type | all, by rule from the type's role |
| A name | all, by rule from the layers or the profile, in Dutch and English |
| A material | all |
| An NL-SfB code | all, of two digits by rule; **none has four digits** |
| Whether it bears | columns, beams and piles by their role, and most system types by their group; the layered walls, floors and roofs of `bim_library::dutch` say so themselves; the build-ups of the general library, of the INB template and of Ocondat do not (a code of two digits does not say it), nor a timber frame, a steel frame or masonry. Of a ceiling it is not asked |
| Whether it is external | all, from the code (21 and 27 are external) |
| A fire rating | **none** |

So no type of either library is complete for a delivery yet. The editors of a build-up, a linear
type and a system type now show what each lacks, and take the three properties; the editor of a
door, a window, a stair and a railing takes whether it is external and its fire rating.

## What a Dutch house and a small utility building still miss

- **Ceilings**: a suspended ceiling of tiles in a grid is a system type of the general library;
  the Dutch library has boards on battens and between profiles.
- **Roofs**: the battens of a tiled roof are the room they take, not battens with their distances.
- **Doors, windows and frames**: a door and a window are of a size over their frame; a frame of
  several parts with sections of its own is a frame system of the general library.
- **Stairs**: a type gives the width of a stair and says its risers; the stair in the model has its
  own number of them.
- **Timber profiles**: rafters, purlins, battens and studs are members that say what they do
  (`MemberKind`, IFC's `RAFTER`, `PURLIN` and `STUD`; IFC has none for a batten). Their sizes are
  those of Ocondat's table; which size serves for what is the suite's own example, not a
  calculation. The thinner tiling and counter battens are not in that table, so they are not here.
- **Codes of four digits and fire ratings**: on nothing yet. They are an office's to give; a rule
  could propose the third and fourth digit from a build-up's layers.
- **Property sets**: written are `LoadBearing`, `IsExternal`, `FireRating`, the mark of a
  type as `Reference` (in an IFC file, where it has one), and the width and height of doors and
  windows.

## Sources

Every part taken over names its source and its licence in its data file: Project Ocondat
(LGPL-3.0) for materials, types, timber classes, steel profiles and 2D components; the INB
template; NEN 47 for the hatches. The issue names another open source whose name did not come
through; it is still to be asked.
