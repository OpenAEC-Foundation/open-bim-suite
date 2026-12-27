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

Where it cannot be made (the simple shape of a detailed object, a symbol for a fixture), it is
to be drawn by hand and kept with the item. That is not built yet.

## Where this comes from

The numbers are those of the BIMForum Level of Development Specification, where 200 is a generic
element of approximate size, 350 adds the interfaces to other elements and 500 is the element as
it was verified on site. The owner's use of them here is about what is shown: 500 is "everything
there is", not "checked on site". The suite does not record that an element was measured as
built.

Not yet compared with what the Dutch sector's own documents say of these levels.

## The level of a project

A project says the level its drawings show at (`Library::detail`, set in the material editor and
kept in the project's library file). At 200 what is cut through a material of the library is an
outline alone: no hatch and no fill. At 350 and 500 it is hatched as before. An element that is
not of a material of the library keeps the hatch of its layer.

## The level of a drawing

A drawing shows what its template asks (`ViewTemplate::level`: an outline is 200, one hatch and
the layers 350, all of it 500), and a rule of the template may ask another level of its own
elements. What the view says itself, for all or for one kind of element, stands over the template.
"All of it" is drawn as the layers are.

## Not yet

- The levels of a linear type, a system type and an object are shown in the Library. A drawing of
  the Modeller draws a member, a system and an object as it did, at every level.
- Views per level drawn by hand (3D, plan, section, elevation).
- How the kernel shows a wall at a level (issue 302, with Quint).
