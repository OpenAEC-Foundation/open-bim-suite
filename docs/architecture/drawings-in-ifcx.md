# Drawings in the project file

**Status:** a comparison and a first trial, 2026-12-28. The suite still writes its views in
attributes of its own.

A view is kept in `.ifcx` as `o3v::view::plan`, `o3v::view::section` or `o3v::view::3d`, and a
sheet as `o3v::sheet` (`crates/suite-domain/src/document/ifcx.rs`). Another program finds the lines
there, but not which elements a line shows. The shared schema has definitions that say so:
`openaec::projection::*` for the view and what a line comes from, `ifccad::*` for the lines
themselves. Both are in release v2026.52.2 of the schema and not in v2026.52.1, the one the suite
names in `imports` (`bim_library::schema::RELEASE`).

## What can move, part by part

| Part | Can move now | The suite keeps beside it | Missing |
| --- | --- | --- | --- |
| Floor plan: level, cut, depth | `openaec::projection::view`, kind `downwardPlan` | Name, scale, crop, discipline, layers, phase, template, what is hidden, how it is drawn | Kinds for a ceiling plan (looks up) and for a plan of the foundation or the structure, that shows covered edges dashed |
| Section, elevation | The same, kinds `section` and `elevation` | The same, with its type and its mark in the plan | An isometric view and a horizontal detail along a line |
| A generated line | `ifccad::geom::lineSegment` with `openaec::projection::source` on the same path | Pen, halftone and the width by kind of drawing | A role for a covered edge (dashed); circles (bars cut across) are outside the trial of the schema |
| A line drawn by hand | An IFCCAD entity without `source` | Line type of the suite's own | Nothing for a straight line |
| Hatch of a cut face | `ifccad::hatch` | Which material it follows | `source` is described for lines alone |
| Dimension | `ifccad::dimension` for what is drawn | What its ends hold to (elements and their faces) | The tie between an end and an element |
| Text, tag, level mark | `ifccad::text`, `ifccad::mText` | A tag's element and the field it shows | The tie between a tag and its element |
| Sheet | `ifccad::layout` with `ifccad::viewport` | Number, title block, fields, revisions, the title of a view | A sheet's number and its revisions as shared terms |
| 3D view | Nothing | All of it | A definition of a camera with a section box that both know |

The suite makes the lines of a view when it shows it and does not keep them. In the shared
definitions they are kept. That makes the file larger and gives it lines that can be older than
the model; `sourceRevision` on the view is there to see that.

## The trial

`bim_projection::sources` gives every line of a plan, a section or an elevation its role and *all*
elements it comes from, and splits a line where they change. `cargo test -p bim-projection sources`
runs it alone.

`crates/suite-domain/src/drawing/projection_trial.rs` makes the example of the schema with it: a
wall with a column against it. As JSON, written and read again without projecting:

- the cut line between the two names both, the line seen beyond the cut the wall alone;
- from the wall both are found back, from the column the cut line;
- the view is in metres, the lines in millimetres;
- a line drawn by hand stays, with its place in the drawing order, when the wall grows and the plan
  is made again.

Not tried: a dimension that loses what it held to, the place and scale on a sheet, and an existing
project of `o3v::view::plan` turned into this. They belong to the change itself.

## Before the app writes it

1. `RELEASE` goes to a release that has the definitions (v2026.52.2 or later).
2. A line needs a path that stays when the plan is made again and the line did not change. The trial
   numbers them; the schema leaves this open.
3. The app and the reader hold `o3v::view::*` beside it until everything in the third column has a
   place, so an older file opens as it did. One of the two is written from the other, never both by
   hand.

## The projection as a library of its own

`crates/bim-projection` depends on `glam` alone and is built and tested without the app:
`cargo test -p bim-projection` (see [layout.md](layout.md)). Its tests hold cut lines, lines seen
beyond the cut, covered ones, elements that overlap and drawings with nothing on them. Whether it
and the library of Open BIM Drawing become one is a decision of both projects. What they would have
to agree on is small: triangles by element in, lines with a role and their elements out.
