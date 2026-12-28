# The house style of an office

A house style is one object: who the office is, its logo, its colours and typefaces, its sheet
formats with their margins, its title block, how it writes dimensions, the drawing standard it
draws by and the hatch standard it hatches by. It is edited on the Library page, under the source
Company, and saved in IFCX as a node with `openaec::housestyle`.

## What follows it

- Sheets have its formats, its frame, its title block and its logo. A project can have the frame of
  another office alone.
- Drawings write their dimensions as it says, in the pens, line styles and text styles of the
  drawing standard, and hatch by the hatch standard it names.
- Texts and labels on the drawings have its typeface for running text and the height of their text
  style; a change of either changes them in the same step. A height or a typeface given to a text
  type or a label type by hand stays, and a project that is opened keeps the letters it was saved with.
- Reports have its name, its logo, its colours and its typefaces.

## In a project and by itself

A project has one house style, in its own file, with its own drawing standard and its own library
beside it. There the style only names them (`standard`, `hatch_standard`).

Kept for all projects, or saved as a file, the style carries them whole under `carried`:

- `drawing`: the nodes of the drawing standard, as a project's file has them;
- `hatches`: the hatch standard and, by the key of the material, the hatch each material has under
  it.

A project that takes such a style takes them too, in one step to undo: its pens, line styles, text
styles and kinds of drawing are the office's, and the materials it has are hatched as the office
does. A material the project does not have is left out. A style without them, from before this,
leaves the hatches as they are and has the suite's own drawing standard.

The style of a project's file can be opened as well; it brings the drawing standard and the hatch
standard of that project.

The pane says that the project differs from the house style as soon as anything of it is
otherwise, the pens and the hatches included, and offers to go back or to keep it.

## The title block

The block is rows of cells: each row has a height in millimetres, each cell a field and a share of
the width. Rows are added, moved and removed, and a cell shows any of the fields. A change that
does not fit the smallest sheet format is refused. A frame with a stamp of its own shape has no
rows to set.

## The sample

Under the sample sheet stand the lines of the drawing standard at 1:50, the text styles at their
height, a dimension and the hatches of four usual materials, as the project draws them now.
