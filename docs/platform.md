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
`1234 School`, put the models (`.ifc`, `.ifcx`, `.skp`, point clouds, ...) and PDFs in it, and load
the page again. A number at the start of the name becomes the number of the project.

Beside the folder comes a file `1234 School.project.ifcx`, in which the page keeps the project: its
models, documents, sheets and remarks. Saved 3D views, groups of models and checks stay in the
browser, or in the window, they were made in. The models themselves are not changed. A file you put in the folder later
is in the project the next time the page loads. A model or a new version you add on the page with
**Link model** goes into the folder too. Without projects the page shows a sample.

The platform keeps the versions of what is saved through it, with who and when, a list of what
changed, and the checks it did. They are in the folder `.platform` beside your projects, so take that
along in a backup. What somebody else saved while you worked is not written over: a save on an older
state is refused.

| Setting | Meaning |
| --- | --- |
| `--projects DIR`, or `OPEN_BIM_PLATFORM_PROJECTS` | Another folder of projects |
| `--port N` | Another port than 8771 (without it a free one when 8771 is taken) |
| `--no-browser` | Do not open the browser |
| `--address https://bim.example.org` | The address others reach it by, see below |
| `--add-user NAME --role admin` | Adds a user (`view`, `link` or `admin`), prints the key and ends |
| `OPEN_BIM_PLATFORM_CHECKER` | The program of the suite that does the checks, when it is not beside this one |

The folder of projects from the environment works for the window on Windows as well.

## For more than one person

1. `open-bim-platform --add-user "Your name" --role admin` prints your key. Keep it: the platform does
   not. From now on everybody needs a key, also at this computer and in the window.
2. Add the others in the same way, with the role `view` (looks), `link` (also saves and checks) or
   `admin` (also manages). The server holds every request to it.
3. Let a web server on this computer that speaks HTTPS pass requests on to `http://127.0.0.1:8771`,
   and start with `--address https://bim.example.org --port 8771`. Without users it refuses to.

To go back to a platform without users, close it and take away `.platform/users.json` in the folder
of projects. Other programs can ask the same as the page: [api.md](api.md#the-server-of-the-bim-platform).

### Signing in with an account

A web server before the platform can sign people in instead, with the accounts they have already;
nobody then needs a key of the platform. Start the platform with `--gate`, and have that server send
every request with `Authorization: Basic`: the name or e-mail address of who asks, and as the password
the word in `OPEN_BIM_PLATFORM_GATE_KEY` (32 signs or more). Without that word a request is nobody's.

| Setting | Meaning |
| --- | --- |
| `--gate` | The web server before the platform says who asks |
| `--admin ann@example.org` | Makes this person an admin, unless the platform knows them already |
| `--newcomers view` | What others may whom that server lets in: `view` or `link`. Without it only the users an admin added get in |

Whoever may no longer come in is shut out at that server: taken off the list of users, they are a
newcomer again.

### In a container

`packaging/platform` has an image of the platform and a `compose.yaml` that puts a sign-in with OpenID
Connect before it. The projects are in the volume `/data`; keep a copy of all of it. Run one container
on a volume, never two.

## What it does not do

- It answers this computer alone: others reach it only through a web server on this computer, and
  only when it has users. Until then the levels of rights on the page protect nothing.
- A user has the same role in every project.
- Revit files open in the desktop app, not on the page: save them there as IFCX first.
- The planning and PDF tools of other programs are not included.
