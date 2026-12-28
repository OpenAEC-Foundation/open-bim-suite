# Levels of detail

What LOD 200, 350 and 500 mean for an item of the library, so a level means the same for every
item. Written for issue 312.

Two things are called LOD in the suite, and they are two settings:

- **How far a type is worked out** (`bim_library::lod`, LOD 200, 300, 350, 400): what may be
  relied on. A type has it by rule: a build-up of the generic material is 200, one of real
  materials 300, a system with its members 350, a frame worked out to its boards 400.
- **How much of it is shown** (`bim_library::detail`, LOD 200, 350, 500): what a view draws and
  which data is filled in. This document is about this one.

A type can be shown at a lower level than it is worked out to, never at a higher one without
making something up (`Detail::up_to`).

## The three levels

| | LOD 200 | LOD 350 | LOD 500 |
|---|---|---|---|
| **What it is** | A design element | The element as it is built | Everything there is |
| **Drawn** | Its outline and no more: plain, black | Its layers, its parts, its joins to what is next to it | Every part, fixing and finish |
| **A material** | The paper, or a fill | Its hatch | Its hatch, with all that is known of it |
| **A build-up** | One band, as thick as its layers together | Its layers, each with its hatch | Its layers, each with its hatch and its data |
| **A linear type** | The box its profile fits in (a circle where it is round), without a fill | Its profile, in its material | Its profile, with its data |
| **A system type** | One band, as deep as it reaches across its face | Its face and its layers, each as deep as its deepest part, with a gap where two leave one | The same, with each layer's data |
| **Data of a linear type** | Its name, what it is, its size | And its material, its profile, its NL-SfB code where it has one of its own | And its key, the area and second moments of its profile, its material's grade |
| **Data of a system type** | Its name, its group, its depth | And its grid, its members, its panels, how many layers it has | And its key, its code, each layer with its material and depth |
| **An object** | The outline of its size | The frame, the leaves and the glass of a door or a window, the steps of a straight stair, the body of any other object with its connectors | The same, with its data |
| **Data of an object** | Its name, its group, its size | And its material, how high it hangs, its NL-SfB code, its connectors, whether it is external, its fire rating | And its key, its IFC class, its properties |
| **Data of a material** | Its name | And its hatch and its grade | And its colour, its key, the values of its strength class and their source |

## What is made and what is drawn

A lower level is made from a higher one where that can be done:

- The outline of a build-up at 200 is made from its layers: their thicknesses together.
- The box of a linear type at 200 is made from its profile: its width and its depth
  (`LinearType::at`).
- The band of a system type at 200 is made from its face and its layers: from the back of its
  deepest part inside to the front of its deepest part outside (`SystemType::at`).
- The outline of an object at 200 is made from its size (`ObjectType::at`). Its parts at 350 are
  those its type says: how many leaves of what width, how many risers. A generic object (one that is
  worked out to LOD 200 and no further) is its outline at every level, since nothing more is known
  of it; so is the run of a stair that turns.
- The data at a level is the data of the level above, less what that level adds.

Where it cannot be made, it is drawn by hand and kept with the item. An object type names the 2D
component a floor plan draws it by, and one for its front, its side and its back, which an elevation
and an upright section draw where they look straight at that side (*Drawn as*, in the pane of the
object). The suite has signs of its own (`crates/bim-library/src/signs.rs`): on a plan for a toilet, a
basin, a shower, a bath and a sink, and from the front and the side for the first three. A level of
detail can have another component: a view draws the one of the level it shows that kind of element
at. What stands before the object covers its component, and an object that is cut, or seen askew, is
drawn by its own shape. A simple shape of a detailed object, for the 3D view, is not built yet.

## Where this comes from

The numbers are those of the BIMForum Level of Development Specification, where 200 is a generic
element of approximate size, 350 adds the interfaces to other elements and 500 is the element as
it was verified on site. The owner's use of them here is about what is shown: 500 is "everything
there is", not "checked on site". The suite does not record that an element was measured as
built.

## Beside what a Dutch client asks

Compared with the BIM and CAD protocol of the Rijksvastgoedbedrijf (the national real estate agency),
[version 1.0 of 24 November 2022](https://www.tenderned.nl/papi/tenderned-rs-tns/v2/publicaties/311519/documenten/8545108/content),
which defines 200, 300 and 500:

| There | In the suite |
|---|---|
| **200**, the preliminary design: building elements with their approximate size, shape and place, and data | 200, both for how far a type is worked out and for what is shown. Data may be there; a view at 200 shows the name, the kind and the size |
| **300**, the final and the technical design: of real materials, with exact sizes, place and openings, but not to the smallest part | How far a type is worked out: 300, a build-up of real materials. It is shown at 350, with its layers |
| **500**, at the end of the construction: as detailed as 300, and changed to what was really built | Not the suite's 500. That one shows every part and fixing, and says nothing of what was checked on site |
| 350 and 400 are not in it | 350 is what is shown between a design and all there is; 400 is a frame worked out to its boards |

So a contract that asks for LOD 500 is not met by setting a view to 500: the model has to be brought
in line with the building, and how detailed it is may stay as it was at 300.

The European standard for agreeing on what information is needed (EN 17412-1, since 2024 replaced by
EN ISO 7817-1) was not read for this comparison.

## The level of a project

A project says the level its drawings show at (`Library::detail`, set in the material editor and
kept in the project's library file). At 200 what is cut through a material of the library is an
outline alone: no hatch and no fill. At 350 and 500 it is hatched as before. An element that is
not of a material of the library keeps the hatch of its layer.

## The level of a drawing

A drawing shows what its template asks (`ViewTemplate::level`: an outline is 200, one hatch and
the layers 350, all of it 500), and a rule of the template may ask another level of its own
elements. What the view says itself, for all or for one kind of element, stands over the template.

What a drawing of the Modeller shows at each level:

| | LOD 200 | LOD 350 | LOD 500 |
|---|---|---|---|
| **A wall, a floor, a roof** | Its outline in one tone | One hatch, or its layers | Its layers |
| **A beam, a column, a duct** | The box its profile fits in; what is round stays round | Its profile | Its profile |
| **An object** | The box round it. On a plan a door and a window keep their shape, for their sign stands in it | Its parts | Its parts |
| **A system** | One band, as deep as its layers reach together, with its openings, its gable and the slope of a roof | Its layers and its members | The same |
| **Fixings** (`IfcFastener`, `IfcMechanicalFastener`: bolts, screws) | No | No | Yes |

The band of a system lies on the outline of its face. At a corner the wall that runs through goes on to
the outside of the other. The box of a beam or an object is made of the element as it stands, with its mitres and its recesses in it. It lies the way
the element lies. Fixings are what tells 500 from 350 in a drawing: the starter templates show them
from 1:20, and a view that says its level itself follows the same rule. The plates and studs of an
element are its parts and show from 350.

## The level of a phase

A project is built in phases, and what is made in one may be worked out less far than the rest: the
building that is there to its outline, the new work to its layers. A phase says so itself (*Phase worked
out to*, in the pane of a view that stands in it), for every drawing. A drawing then shows no more of an
element than the phase it is made in says, and no more than the drawing asks. Phase and level stay two
settings: what a view says itself of its level stands over that of the phase, and a phase that says
nothing leaves it to the drawing.

## Not yet

- A wall of an opened IFC file at 200 is drawn as it is, with the layers the file gives it. A beam, a
  column, a door, a window and an appliance or a piece of furniture are boxes, a round member is a full
  cylinder; the way they lie is read from their faces. A door drawn with its leaf open stays as it is.
- How the kernel shows a wall at a level (issue 302, with Quint).
