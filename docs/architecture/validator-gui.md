# Validator GUI tests

The local API and the MCP server accept the same `ui_controls`, `ui_select`, `ui_press`,
`ui_type` and `ui_key` arguments. The widget tree is laid out at the active
window size. A click dispatches the widget's messages to the running app.
Use the names returned by `ui_controls` in the current language, or an index
from the latest response. A click can also specify a role and a zero-based
`nth` when the same name occurs more than once.

## Run on Windows

Build the suite and its MCP executable. Pass their directory as the first
argument. The optional second argument is an IFC file. The default is
`test-models/ifc-wall-opening.ifc`.

```powershell
cargo build --locked --bin open-3d-viewer --bin open-3d-viewer-mcp
python scripts/validator_gui.py target/debug
python scripts/validator_gui.py target/debug --api
python scripts/suite_gui.py target/debug --output audit
python scripts/validator_headless.py target/debug
```

`validator_gui.py` opens a private English Validator window, loads the IFC and both IDS
files, checks duplicate and malformed imports, verifies five report formats,
compares each specification with the headless result, tests IFC optimization
and reopens BCF, rule sets and classifications. It closes its own window. The script prints the output directory. Set
`--output` to choose a new directory. No project data is uploaded.

## File buttons

Pass `file_path` to `ui_press` to supply the answer to the file picker.
The application still handles the normal button and file selection events.
Omitting the path keeps the native picker. Only the picker is substituted
during unattended tests. For example, with the English Validator active and
a model already loaded, send these arguments to successive `ui_press` calls.

```json
{"role":"Button","name":"Load IDS","file_path":"C:/checks/delivery.ids"}
{"role":"Button","name":"Check model"}
```

Wait for `ui_controls` to return `validator.running == false` and check
`validator.checked_models` before exporting. Use `validator.models` to wait
for an added model, `validator.ids` to verify attachments, and
`validator.notice` to inspect feedback including rejected imports.

```json
{"role":"Button","name":"Excel","file_path":"C:/checks/results.xlsx"}
```

The model open/add buttons and the Validator's IDS, rule set, BCF and report
file buttons accept a path. Existing output files require `overwrite: true`.
The selected export button determines the required extension. After a PDF
request wait for `validator.reporting` to clear. An answered click confirms
dispatch. Check the completion notice and the file for the export result.
Classification import/export, the project logo, sharing folder and the IFC
optimizer accept paths too. The optimizer always requires a new file.

## Dropdowns and GUI coverage

Use `ui_select` with these arguments to inspect a menu, preview its action
or apply a choice. Options and indices follow the current display order.
A label must match exactly ignoring case. Use `option_index` when two labels
are the same. Read `ui_controls` again after a choice to see `selected_index`
and `value`. Indices can change when a panel opens or a list is reordered.
Include the exact `name` with an `index` to reject a stale index if its label changes.

```json
{"name":"Rule set"}
{"name":"Rule set","option_index":1,"dry_run":true}
{"name":"Rule set","option":"NL BIM Basis ILS"}
```

The widget operation selects through the same callback that the open menu
uses. The native popup itself is not opened. A dry run captures messages on
a temporary widget tree and does not apply them to the live model.

`suite_gui.py` opens a test project, visits Validator panels, loads rules,
runs checks and clashes, creates an issue and a work package, and switches
products through the top menu. It probes the available ribbon tabs and
controls with dry runs. It tests every option of encountered Validator
menus and the last choice in other products. Use `--validator-only` for
a shorter run that includes a local clash fixture and the settings panel.
`controls.json` separates disabled, empty, failed and responding controls.
Repeated persistent controls are counted once per product. A successful
probe establishes dispatch. Other files, selections, overlays and embedded
web content can expose additional controls. Use the separate export test
to verify report contents and compare the results with headless checks.

## Test commands that need a selection, a result or an active tool

Run these scenarios from the repository root with the desktop Suite and MCP
executables in the same folder. Use a new output directory for each run.

```powershell
python scripts/suite_context_gui.py target/debug validator --output checks
python scripts/suite_context_gui.py target/debug views --output views
python scripts/suite_context_gui.py target/debug cloud,structure --output data
python scripts/suite_context_gui.py target/debug modeller --output drawings
python scripts/suite_context_gui.py target/debug documents,location --launch-external --output project
```

Each command opens an isolated English window and writes the product, control,
dispatch mode and widget message to `context.json`. The test stops on an
unexpected disabled control, missing action or failed assertion. The Viewer
must reject New and Save as merged model. Inspecting the message confirms
dispatch. The scenarios also verify specific results such as classification
membership, measurement clearing, file contents and model counts.

The Validator connects to a temporary loopback BCF service. The location
scenario queries public services for Delft and loads a map, surroundings and
terrain. Omit `location` when offline. With `--launch-external`, Docs opens a
generated text file in its associated application and reveals it in the file
manager. Without that flag those two actions use dry runs.

Use `file_path` on Project folder to choose a directory. Point cloud exports
accept the same formats as their save dialogs. Export straight stair expects
an `.oss.json` path and Booklet as PDF expects a `.pdf` path. For Grid axis,
send two `place_model_point` calls in the Modeller's 3D view. The second
reply contains `grid_created: true` after the grid line is created.

## Run without a window

Use the suite executable or the dedicated Validator build. The headless
process does not start the renderer or connect to a running project.
Multiple IDS files and multiple reports share one check. The PDF contains
the report data without viewport pictures. Output paths must be new.

```powershell
.\open-3d-viewer.exe model.ifc --headless --language en --ids a.ids --ids b.ids --check result.json --check result.pdf --issues issues.bcf
.\open-3d-viewer.exe model.ifc --optimize-ifc small.ifc
.\open-3d-viewer.exe model.ifc --optimize-ifc delivery.ifczip
```

Read the JSON summary from standard output. Exit code 0 means no error-level failures
or a successful optimization, 1 means at least one error-level failure,
and 2 indicates a request or processing error. Use the JSON report to
distinguish skipped or inapplicable specifications from passed ones.

The same requests work through `validate_ifc` and `optimize_ifc` in the
local API and MCP. The stdio server runs the adjacent suite executable
(or `O3V_VIEWER`) without a GUI. The API uses an isolated model on a worker.
Read `total`, `passed`, `failed` and `not_checkable` even when the tool call succeeds.
The `failed` count includes both `errors` and `warnings`. Only errors trigger exit code 1.

```json
{"path":"C:/checks/model.ifc","language":"en","ids":["C:/checks/a.ids"],"reports":["C:/checks/result.json","C:/checks/result.xlsx"]}
{"path":"C:/checks/model.ifc","output":"C:/checks/delivery.ifczip"}
```

In the Validator, select one source model in a federation and press
**Optimize IFC**. The input is the original file on disk. A compact
IFC removes redundant STEP whitespace and preserves entity numbers,
references, literals and comments. Already compact sources may barely
shrink. IFCZIP packs the original bytes, including any digital signature.
Neither mode simplifies geometry or merges model elements.

## End-to-end GUI workflows

Run each workflow in a fresh English window with an empty output directory.
Use a new directory name on each run. The script starts the Suite, connects
its stdio MCP server, and checks application state and file contents. A
successful run writes `passed.txt`. Python needs `openpyxl` and `PyMuPDF`
to inspect the spreadsheet and PDF exports.

```powershell
python scripts/suite_workflows.py target/debug C:/checks/frame.ifc --add C:/checks/building.ifc --workflow validator --output C:/checks/run1
python scripts/suite_workflows.py target/debug C:/checks/frame.ifc --add C:/checks/building.ifc --workflow coordination --output C:/checks/run2
python scripts/suite_workflows.py target/debug C:/checks/frame.ifc --workflow operations --output C:/checks/run3
python scripts/suite_workflows.py target/debug --workflow design --output C:/checks/run4
```

| Workflow | Inputs and expected result |
| --- | --- |
| `validator` | Load both bundled IDS files. Use models with a selectable BIM-ILS-3.4 finding and a BIM-ILS-3.3 finding without geometry in the first model. Reconcile CSV and Excel with JSON, inspect HTML and PDF, and round-trip edited BCF issues before rechecking. |
| `coordination` | Use two overlapping models with at least two clashes and an added element. Check decisions, comparison selection, clipping planes, BCF restoration and repeated issue generation. |
| `operations` | Use a real IFC with named elements and GlobalIds. Reattach a Docs folder and reopen an FM project. Both links must select the original object. |
| `design` | Draw joined beams, a wall, a grid and a plan annotation. Save and reopen the IFCX, inspect relations and isolate the wall in View. |
| `library` | Save a custom material before drawing, reopen it over a conflicting edit, and verify a grade-only change on disk. |
| `analysis` | Inspect an analytical frame and switch result sets and loads. Record the moment and field views as PNGs. |
| `survey` | Compare all 14,400 exported survey points, inspect a DXF section and reopen the terrain OBJ with its original extents. |
| `location` | Search for Delft and load map, surroundings and terrain from online data services. |
| `planner` | Use Windows, network access, Node and `--browser-mcp <path-to-@playwright/mcp/cli.js>`. Suite MCP opens and refreshes the tab. Browser MCP attaches to its embedded page on a temporary loopback port to exercise task creation, undo and redo in the sample schedule. The web profile is disposable. |

The tests use real GUI state, including the current English labels, bundled rule
counts and the Planner sample data. Adjust those expectations if the inputs
change. Reports, issue files and screenshots can contain project information.
Keep the output outside the checkout.

## Project regression checks

Run each workflow with a fresh output directory. The two inputs used for these
checks are the CLT and general IFC exports of project 2880, in that order.
The federation and classification checks also accept zipped copies.

```powershell
foreach ($workflow in 'federation','metadata','classification','gis','walls') {
    python scripts/project_workflows.py target/debug $clt --add $general --workflow $workflow --output (Join-Path $results $workflow)
    if ($LASTEXITCODE) { throw "Workflow failed in $workflow" }
}
```

- **Federation** edits all nine origin fields in Validator. Pass
  `{"name":"Model moved (m) X","text":"21.735","submit":true}` to
  `ui_type` to submit with Enter while that field still has focus. View stays
  read-only. Reopening must preserve two separate placements of the same
  source, visibility, issue and classification. Replacing or removing one
  placement must leave its neighbours and source files intact.
- **Metadata** selects a single linked object in Validator. In **Properties**
  under **Project metadata**, enter a name and a value, then press **Apply**
  or Enter in the value field. Use **File → Save as federated project** to
  persist the fields in the project IFCX. Replace the existing link when a
  revision arrives. Removing and adding a link creates a separate placement.
  Each placement has its own fields keyed by stable object identity. The
  project retains unmatched records in case the object returns. Duplicate
  identifiers cannot receive metadata. View displays the fields read-only.
  MCP exposes these fields under `project_metadata` in `get_element` and
  `get_state.selection`. The test renumbers a wall and reuses its old
  number for another identity, then verifies edits, removal and reopening.
- **Classification** loads the NL-SfB example and the bundled IDS. In Checks,
  use `ui_select` on **Findings by class**. This narrows the displayed
  findings. Totals, issue creation and exports still cover the whole check.
  Rechecking resets the filter. The test verifies the selected element and
  source for each wall class, an empty class and both exported reports.
- **GIS** requires network access. The test loads a map and refreshes the
  surroundings twice. In `get_state`, `model.fit_bounds` is the box used by
  Fit while `model.bounds` includes hidden sources. The test hides then
  removes the GIS layers and checks that both original sources remain.
- **Walls** draws two crossing walls in an empty model, changes their shared
  height, edits an imported wall and checks volumes and node paths after
  saving under different filenames. This workflow ignores the IFC inputs.

For coordination files, run the following separately in a disposable English
window. The memory check needs the Python package `psutil`.

```powershell
python scripts/project_workflows.py target/debug $smc --workflow coverage --output (Join-Path $results 'coverage')
python scripts/project_workflows.py target/debug $smc --workflow progressive --output (Join-Path $results 'progressive')
python scripts/project_workflows.py target/debug $smc --workflow large --output (Join-Path $results 'memory')
```

The **coverage** check starts a fresh process. For first-open timings run it
three times with separate output directories and the same model. Each
`open.json` contains the elapsed seconds from Open to the first loaded GUI
state and the model's own load time. Compare the element, triangle and layer
counts before comparing timings. No converted model is saved for reuse.
The loader prints the time spent inflating the input, decoding, building
meshes and releasing the decoded data. Inflation and decoding overlap, so
use the combined read time when computing totals.

The check compares the count shown in Validator with
`get_state.model.geometry_coverage`. Each source has its own counts for loaded
models, total models with geometry and omissions caused by the memory or
triangle limit. A layer count can include separate space layers and cannot
serve as a model count. For a partial-load test, set `O3V_SMC_TRIANGLES` for
the test process to a budget that fits some of the source models.

The **progressive** check needs a large SMC federation. It opens a fresh
window, waits for real surface samples, zooms and orbits during loading and
checks that the camera survives subsequent samples and the final handoff.
It saves the preview, the resulting view, the fitted overview, layer inventory
and timings. The first frame time measures the first preview reported by
the window. The navigation measurement includes the MCP round trip.
Use `get_state.model.preview` to distinguish a temporary scene from a
finished load. Only the finished scene reports geometry coverage.

Pass `--max-open-seconds 8` with `--workflow progressive` to enforce the
opening time from pressing Open until the window reports the finished
scene. The timer includes navigation during loading. The check saves
`open.json`, the layer inventory and screenshots before failing a missed
deadline. Use a federation with distinct source names so that split GPU
layers can be counted once per source. Use a fresh output directory per run.

By default, federations above the triangle budget share detail across their
sources. The loader clusters surface vertices within individual elements.
Fine details and openings may be lost. Object identifiers, properties and
pick ranges remain per element. Check `simplified_elements` before using
geometric results. A count of all source models does not establish full
geometric accuracy. Use `O3V_SMC_MODELS` with comma-separated source
name fragments to inspect selected models at their original detail. An
explicit `O3V_SMC_TRIANGLES` keeps full-detail loading up to the requested
budget and reports excluded models.

The **large** check opens and closes the same project tab three times in a
single application process. It records elapsed seconds and memory after
loading and closing in `memory.json`. Compare the three measurements after
closing. They measure private memory on Windows and resident memory on
platforms where the private counter is unavailable. The measurements are
samples after a short settling period, so they exclude transient peaks.
