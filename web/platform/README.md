# Open BIM Platform (proof)

A web page in React around the viewer of the suite. The page is the interface: the projects, the
models of a project with their versions, status and links, and the properties of what is selected.
The model itself is drawn by the suite built for the web, in a frame, started with `?embed=1` so it
shows the view alone. The platform only looks: nothing in it changes a model.

## How the two talk

The page posts commands to the frame and the viewer answers them (`src/viewer.js`, and
`listen_for_page` in `src/platform/web.rs` of the suite). The commands are those of the suite's
remote control: `select`, `set_view`, `zoom_to`, `get_element`, `find_elements` and the rest. The
viewer tells the page when it is ready and when the selection changes.

## Run it

    web/platform/build-viewer.sh        # the viewer into public/viewer/, sample models into public/models/
    cd web/platform && npm install && npm run dev

The page is on http://localhost:5180. The projects of the proof are in `public/projects.json`; on
the platform they come from the server.

## Tools beside the model

A tool of the suite of its own runs in a frame beside the model, from `public/tools/` (not in the
repository: built from the tool's own repository).

- **Open Planner Studio** for the 4D planning, in `public/tools/planner-studio/`: its build for a
  site with base `/tools/planner-studio/` (`vite build --mode platform --base /tools/planner-studio/`
  in its repository, then copy `dist-platform/`). The page gives it its storage
  (`window.openaecHost`, see `src/planner.js`): it opens and saves the planning files among the
  documents of the project, and a planning it saves is taken over as the tasks of the 4D planning.

## PDF reports

For the full editor, run the following command in the web client of Open PDF Studio.
Use an absolute path to the dedicated generated folder in this checkout.

    npm run build:hosted -- --base /tools/pdf-studio/ --outDir <checkout>/web/platform/public/tools/pdf-studio

Then run `npm run build` in `web/platform`. Include `dist/tools/pdf-studio/` with the
platform files in the local installer. Without the editor, reports open in the built-in
read-only PDF preview. Project documents belong in the local project folder.
