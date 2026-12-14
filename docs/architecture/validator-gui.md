# Validator GUI tests

The local API and the MCP server accept the same `ui_controls`, `ui_press`,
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
```

Each run opens a private Dutch Validator window, loads the IFC and both IDS
files, checks duplicate and malformed imports, verifies five report formats,
then closes its own window. The script prints the output directory. Set
`--output` to choose a new directory. No project data is uploaded.

## File buttons

Pass `file_path` to `ui_press` to supply the answer to the file picker.
The application still handles the normal button and file selection events.
Omitting the path keeps the native picker. Only the picker is substituted
during unattended tests. For example, with the Dutch Validator active and
a model already loaded, send these arguments to successive `ui_press` calls.

```json
{"role":"Button","name":"IDS laden","file_path":"C:/checks/delivery.ids"}
{"role":"Button","name":"Model controleren"}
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
For a rule set dropdown, the existing `collab_rules` actions `list` and
`select` expose the choices and selection.
