# The API of Open BIM Suite

`open-bim-headless` ([how to start it](headless.md)) gives other programs the commands of the suite
over HTTP and JSON, under the addresses every calculation service of the OpenAEC SuperCloud has.
A command does here what it does in the window: it is the same code.

| Request | What |
| --- | --- |
| `GET /v1/health` | `{"status": "ok", "name": "Open BIM Suite", "version": "..."}`. No key needed. |
| `GET /v1/openapi.json` | The description in OpenAPI 3.1, made from the list of commands. No key needed. |
| `GET /v1/tools` | `{"tools": [{"name", "description", "inputSchema"}]}`: every command with what it takes. |
| `POST /v1/tools/<command>` | Runs a command. The body is its input as JSON, the answer what it gives. |
| `POST /mcp` | The same commands for an AI agent, over MCP; several in one request go this way too. |

## The key

Every other request carries `Authorization: Bearer <key>`. Without one of your own the program makes
a new key at every start and puts it in the first line it prints:
`{"url": "http://127.0.0.1:8765", "folder": "...", "key": "..."}`.

For a key of your own, set its SHA-256 in `API_KEY_SHA256`: the program then never knows the key
itself, and does not print it.

```sh
key=$(openssl rand -hex 32)
export API_KEY_SHA256=$(printf %s "$key" | sha256sum | cut -d' ' -f1)
open-bim-headless --folder ./work --port 8765
```

It listens on this computer only (`127.0.0.1`), unless `--host` says otherwise. The connection is not
encrypted: outside your own computer, put it behind a server that speaks HTTPS.

## An example

```sh
curl -s http://127.0.0.1:8765/v1/health

api() { curl -s -H "Authorization: Bearer $key" -H "Content-Type: application/json" "http://127.0.0.1:8765/v1/tools/$1" -d "$2"; }

# what is in a model?
api file.open '{"path": "house.ifc"}'
api document.inspect '{}'

# a wall of ten metres in a new project, and the project as a file
api file.new '{"level": "Ground"}'
api model.add '{"kind": "wall", "width": 0.3, "at": [0, 0, 10, 0]}'
api file.save '{"path": "wall.ifcx"}'
```

Lengths are metres and angles degrees, x east, y north, z up. Files are in the work folder
(`--folder`); no command reaches one outside it.

## As a service

Every release has an image for amd64 and arm64, with the number of the release as its tag. It is the
program of the release as it is, and keeps nothing: the work folder is `/tmp`, which goes with the
container, so the file system can be read-only.

```sh
docker run --rm --read-only --tmpfs /tmp --memory 1g --cpus 2 -p 127.0.0.1:8765:8765 \
  -e API_KEY_SHA256="$API_KEY_SHA256" ghcr.io/openaec-foundation/open-bim-headless:<release>
```

A request under `/v1` holds at most 2 MB, two are done at a time, and one that takes too long ends.
A larger file goes in with `PUT /files/<path>` ([headless.md](headless.md)). The service only
calculates and reads: what it makes is in its answer or under `/files`, and nowhere else.

## The commands most asked for

| Command | What |
| --- | --- |
| `file.new`, `file.open`, `file.save` | A new project, a file opened (IFC, IFCX and the other formats the suite reads), the project saved as IFCX or IFC. This is also how a file becomes one of another format. |
| `document.inspect` | What is open: layers, elements, sizes. |
| `find_elements`, `get_element` | Elements by class or property, and all there is to say of one. |
| `validate_ifc` | An IFC held against an IDS, a rule set and the built-in checks, with a report in HTML, PDF, CSV, JSON or XLSX. |
| `collab_check`, `collab_clashes`, `collab_takeoff` | The checks, the clash tests and the quantities of the open model. |
| `model.add`, `model.change`, `model.list` and the other `model.*` | Making and changing a model. |
| `drawings`, `export_sheets` | Views on sheets, and the sheets as PDF, DXF or DWG. |
| `document.preview` | A picture of the project: the drawing or sheet that is open, else the model; this one needs a graphics adapter. |

`GET /v1/tools` has them all, with their input. Over MCP, `suite_command_search` finds them: without
input it gives only the names, with `search` the commands that fit (the best first, at most `max`,
20 when left out, with `total` when there are more), and when none fits the `groups` there are.

## When something is wrong

Every refusal has the same shape: `error_code` for a program, `melding` with what is wrong, and
`remedie` with what to do about it.

```json
{"error_code": "invalid_input", "melding": "...", "remedie": "Correct the input; GET /v1/tools says what each command takes."}
```

| Status | `error_code` | When |
| --- | --- | --- |
| 401 | `unauthorized` | No key, or a wrong one. |
| 403 | `forbidden` | A request from a page in a browser. |
| 404 | `not_found` | There is no such command or address. |
| 405 | `method_not_allowed` | `GET` where `POST` is meant, or the other way round. |
| 411 | `length_required` | The header `Content-Length` is missing. |
| 413 | `too_large` | The body is larger than 2 MB. |
| 422 | `invalid_input` | The input is not right, or the command was refused. |
| 503 | `busy` | Two commands are being done already; ask again. |
| 504 | `timeout` | The command took longer than it may: a minute, and a quarter of an hour for opening, saving, modelling and checking. |

A larger file goes into the work folder first, with `PUT /files/<name>` ([more](headless.md)); a
command then takes its name.

## The older addresses

`/health`, `/api`, `/api/<command>`, `/api/run`, `/openapi.json` and `/files/<path>` stay as they are.
Their refusals have the three fields above as well, beside the `error` they always had.
