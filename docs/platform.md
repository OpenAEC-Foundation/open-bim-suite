# The BIM platform on your own computer (alpha)

The BIM platform shows a project as on the web: its models with their versions, its documents and
drawings, and the 3D view of the suite between them.

## Start it

- **Windows, in a window of its own:** install `open-bim-platform_<version>_x64-setup.exe`. The
  installer of the whole suite has it too, as the product Platform.
- **In the browser, on Windows or Linux:** unpack `open-bim-platform_<version>_windows-x64.zip` or
  `_linux-x64.tar.gz` (ARM: `_linux-arm64.tar.gz`) and start `open-bim-platform`. The page opens in
  the browser; it needs WebGPU or WebGL2. The program runs until you close its window.

There is no download for macOS yet.

## Working in a project

- **Versions.** Open a model in the list: each version has a status, and **Compare** beside an older
  one shows in colour what is new, gone and changed since. Elements are compared by their properties
  and outer size.
- **Documents.** A document has a status and can be linked to the element that is selected; it shows
  among the properties of that element, and leads back to it.
- **Checks.** Procedures and checks finds clashes between the models shown and, where the suite stands
  beside the platform, checks an IFC model by rules. What is found can go into the remarks.
- **Remarks.** Written on a drawing or at a place in the model, with replies and a status. They go out
  as BCF, and a BCF file of somebody else is read into them.

What two people change in one project at the same time is brought together; the page says so when
both changed the same thing.

## Your projects

Every folder in `Documents/Open BIM Platform` is a project. Make a folder there, such as
`2044 School`, put the models (`.ifc`, `.ifcx`, `.skp`, point clouds, ...) and PDFs in it, and load
the page again. A number at the start of the name becomes the number of the project.

Beside the folder comes a file `2044 School.project.ifcx`, in which the page keeps the project: its
models, documents, sheets and remarks. Saved 3D views, groups of models and checks stay in the
browser, or in the window, they were made in. The models themselves are not changed. A file you put in the folder later
is in the project the next time the page loads. A model or a new version you add on the page with
**Link model** goes into the folder too. Without projects the page shows a sample.

| Setting | Meaning |
| --- | --- |
| `--projects DIR`, or `OPEN_BIM_PLATFORM_PROJECTS` | Another folder of projects |
| `--port N` | Another port than 8771 (without it a free one when 8771 is taken) |
| `--no-browser` | Do not open the browser |

The environment variable works for the window on Windows as well.

## What it does not do

- It answers this computer alone: nobody else on the network reaches it. There are no accounts; the
  three levels of rights on the page are a trial and protect nothing.
- Revit files open in the desktop app, not on the page: save them there as IFCX first.
- The planning and PDF tools of other programs are not included.
