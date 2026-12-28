# Hatches and the standards they follow

How a material is hatched in a drawing, where that shows, and what is not verified.

## Standards

A library has one or more hatch standards (`bim_library::standard`), and one of them is chosen: every
drawing of the project hatches by that one. A house style can name one, and the project follows it.

| Key | Name | What a material gets under it |
| --- | --- | --- |
| `openaec` | NEN 47 in colour | the sign of its kind of material on a colour, and more kinds under one sign |
| `nen47` | NEN 47 | the same signs in black on the paper |
| `iso128` | ISO 128 | a pattern by its hatch kind |
| `din1356` | DIN 1356 | a pattern by its hatch kind |
| `ansi` | ANSI | a pattern by its hatch kind |

The first two are in every library. The other three are offered and are held once one is chosen. An
office adds its own as a copy of the chosen one and changes the hatches of its materials there.

## A material under a standard

A material has, per standard:

- the hatch of a cut through it and the hatch of a face of it that is seen: one of the catalogue
  (103 tiles), or lines of its own (the colour behind them, their colour, angle and spacing, double
  lines, crossed lines);
- the scale from which the hatch is drawn (1 : n), or every scale;
- what a smaller drawing shows: the fill, or nothing.

A material that names nothing gets the hatch of its own sign in the standard's set, else the pattern
of the standard for its hatch kind. An element that is of no material of the library is hatched by
its kind, read from its properties or the name of its layer, after the chosen standard as well.

## Where it is drawn

- **A cut**: floor plans, sections, details and workshop drawings on the screen, their views on
  sheets, PDF, SVG, DXF and DWG, and the cut faces in the 3D view.
- **A face seen**: sections and elevations, behind what stands before it.
- **The material editor** shows both, and the Library's page shows the hatches.

A hatch is sized in the model, for a drawing at 1 : 50; lines that would come closer than 0.7 mm on
paper are thinned out. Its filled areas (lead, gravel, water) are drawn as areas and its dots (sand,
sealant) as short dashes as long as the dot is wide. A very large face gets a coarser hatch.

Not drawn yet:

- a face seen from above, on a floor plan or a roof plan;
- the filled areas and the dots of a hatch on a face seen: its lines alone are;
- a curved line of a hatch, such as the wave of water: of that sign the filled areas alone are drawn.

## Not verified against the standards

No pattern in the suite was compared with the figures of the standard whose name it carries. None of
them may be presented as that standard's own figure until someone with the standard has checked it.

| Patterns | Where they are from | State |
| --- | --- | --- |
| the 23 signs of NEN 47 with marks | the hatch patterns of the INB template of the OpenAEC Foundation, for 1 : 50 (LGPL-3.0) | as that template draws them, not checked against NEN 47 |
| the signs 5, 18, 19 and 24 as a solid fill | the materials sheet of Project Ocondat's workbook (LGPL-3.0) | the tone is the suite's reading, not checked |
| the coloured set and its kinds of material (species of wood, boards, insulation, stone, ground) | the same template; the colours are its own | no standard has these: they are the suite's |
| the patterns by hatch kind of NEN 47, ISO 128, DIN 1356 and ANSI | drawn by the suite, schematic | not checked; nine kinds each |

Checking one takes the standard itself: compare the angle, the spacing, the line widths and what is
filled, note the edition and the figure here, and take the row out of this table.
