# The API of Open BIM Suite

`open-bim-headless` ([how to start it](headless.md)) gives other programs the commands of the suite
over HTTP and JSON, under the addresses every calculation service of the OpenAEC SuperCloud has.
A command does here what it does in the window: it is the same code.

The BIM platform has a server of its own, for projects, their versions and checks: see
[The server of the BIM platform](#the-server-of-the-bim-platform).

| Request | What |
| --- | --- |
| `GET /v1/health` | `{"status": "ok", "name": "Open BIM Suite", "version": "...", "api": "v1", "ifcx_schema": "..."}`; the last is the release of the shared schema IFCX is written by. No key needed. |
| `GET /v1/openapi.json` | The description in OpenAPI 3.1, made from the list of commands. No key needed. |
| `GET /v1/tools` | `{"tools": [{"name", "description", "inputSchema"}]}`: every command with what it takes. |
| `POST /v1/tools/<command>` | Runs a command. The body is its input as JSON, the answer what it gives. |
| `GET /v1/files`, `GET /v1/files/<path>` | What is in the work folder, or in a folder of it; a file as it is. |
| `PUT /v1/files/<path>` | Puts a file there, with the folders it stands in; `?overwrite=true` replaces one. |
| `DELETE /v1/files/<path>` | Takes a file, or an empty folder, away for good. |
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

To change a key without a moment in which clients are refused, give both, with a comma between:
the old and the new are taken until the program is started with the new one alone. It takes eight at
most. All keys may do the same; who may do what is for the server in front of it to hold.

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
(`--folder`); no command and no address reaches one outside it.

## As a service

Every release has an image for amd64 and arm64, with the number of the release as its tag. It is the
program of the release as it is, and keeps nothing: the work folder is `/tmp`, which goes with the
container, so the file system can be read-only.

```sh
docker run --rm --read-only --tmpfs /tmp --memory 1g --cpus 2 -p 127.0.0.1:8765:8765 \
  -e API_KEY_SHA256="$API_KEY_SHA256" ghcr.io/openaec-foundation/open-bim-headless:<release>
```

A request under `/v1` holds at most 2 MB, two are done at a time, and one that takes too long ends
for whoever asked; it keeps its place until the suite is done with it.
A larger file goes in with `PUT /v1/files/<path>`: 1 GB at most, or what `--max-file <MB>` says. The
service only calculates and reads: what it makes is in its answer or under `/v1/files`, and nowhere
else.

One service has one model open and one work folder, for whoever has a key of it. Environments that
may not see each other's files each have a service of their own. To keep the files, mount a volume
and name it: `-v models:/work` with `--folder /work` at the end; the user of the program (10001) has
to be able to write there.

## The commands most asked for

| Command | What |
| --- | --- |
| `file.new`, `file.open`, `file.save` | A new project, a file opened (IFC, IFCX and the other formats the suite reads), the project saved as IFCX or IFC. This is also how a file becomes one of another format. A save without a path goes into the IFCX file that is open: what others wrote in it stays, also since it was opened. |
| `document.inspect` | What is open: layers, elements, sizes. |
| `element.find`, `element.get` | Elements by class or property, and all there is to say of one. |
| `element.mesh` | The shape of one element, only read: `points` in metres, in the place where the element stands, and `triangles` of three indices into them. A page has 200 triangles (`limit`, at most 5,000) and its own points; `total` says how many there are, and while `truncated` is true the next page starts at `offset` + `returned`. |
| `ifc.validate` | An IFC held against an IDS, a rule set and the built-in checks, with a report in HTML, PDF, CSV, JSON or XLSX. |
| `check.run`, `clash.manage`, `takeoff.make` | The checks, the clash tests and the quantities of the open model. |
| `model.add`, `model.change`, `model.list` and the other `model.*` | Making and changing a model. |
| `model.rooms` | The rooms with what closes each in, as a calculation of the heat loss asks it: per wall what is behind it, its area, that of its openings and the thermal resistance of its layers; the ceiling and the floor the same, with how steep each part lies. |
| `energy.model` | The energy model of the rooms: per room what goes through its surfaces a degree of difference (W/K), by what is behind them, whether it is `complete` and what is `missing`. With `path` it is saved as IFCX for Open Heatloss Studio. |
| `drawing.manage`, `sheet.export` | Views on sheets, and the sheets as PDF, DXF or DWG. |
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
| 409 | `exists` | The file is there already, or the folder to delete is not empty. |
| 411 | `length_required` | The header `Content-Length` is missing. |
| 413 | `too_large` | The body is larger than 2 MB, or the file larger than the service takes. |
| 422 | `invalid_input` | The input is not right, or the command was refused. |
| 503 | `busy` | Two commands are being done already; ask again. |
| 504 | `timeout` | The command took longer than it may: a minute, and a quarter of an hour for opening, saving, modelling and checking. |

A larger file goes into the work folder first, with `PUT /v1/files/<name>`; a command then takes its
name.

## The older addresses

`/health`, `/api`, `/api/<command>`, `/api/run`, `/openapi.json` and `/files/<path>` stay as they are.
Their refusals have the three fields above as well, beside the `error` they always had.

## The server of the BIM platform

`open-bim-platform` ([how to start it](platform.md)) serves a folder of projects and the page that
shows them. The page uses the addresses below; so can another program, such as a document system or
a script. A person or an agent that only looks needs only the role `view`.

### Who may do what

Without users the person at this computer may do everything, and nobody else reaches the platform.
From the first user on, every request needs a key: `Authorization: Bearer <key>` from a program, or
the cookie a browser gets when somebody signs in. The server holds every address to a role:

| Role | May |
| --- | --- |
| `view` | Look at projects, files, versions, changes and checks. |
| `link` | Also save files and project files, set a status, put a version back and start checks. |
| `admin` | Also delete files, manage users, and change of a project file the number, the name, the client, the place, the description, the parties, the extensions and which models are kept in Git. |

### Projects and files

`<project>` is the name of the folder and `<file>` a file in it, both encoded (`1234%20School`).

| Request | Role | What |
| --- | --- | --- |
| `GET /projects/index.json` | view | `{"projects": ["1234 School.project.ifcx"]}`; 404 without projects. |
| `GET /projects/<project>.project.ifcx`, `GET /projects/<project>/<file>` | view | The project file, or a file, with its state in `ETag`. |
| `PUT` to the same addresses | link | Saves it whole or not at all: 204, with the new `ETag`. |
| `DELETE /projects/<project>/<file>` | admin | Takes a file away; it stays among its versions. |
| `GET /api/projects/<project>/files` | view | `{"files": [{"path", "label", "kind", "status", "size", "at", "by", "version"}]}`: the models, documents and reports the project names. `size` is null when the file is not there. |
| `POST /api/projects/<project>/status` | link | `{"path", "status"}` with `Draft`, `For review`, `Final` or `Superseded`; written in the project file. |

**Two people at once.** Send the `ETag` you read as `If-Match` with a `PUT` (or a `POST` that changes
something). When somebody saved in between, the answer is 412 and nothing is written: read the file
again, put your change in it and save that. `If-None-Match: *` saves only a file that is not there
yet. With `If-None-Match` and a known `ETag` a `GET` answers 304 without the file.

A project keeps models (`ifc`, `ifcx`, `ifczip`, `rvt`, `skp`, `e57`, `las`, `laz`, `ply`) and
documents (`pdf`, `dxf`, `dwg`, `ifccad`, `html`, `csv`, `json`, `geojson`, `samjson`, `bcfzip`), of
1.5 GB at most; a project file is 64 MB at most.

### Versions and changes

| Request | Role | What |
| --- | --- | --- |
| `GET /api/projects/<project>/files/<file>/versions` | view | `{"versions": [{"version", "at", "by", "size", "current"}]}`, the newest first. `by` is null for a file that was changed beside the platform. |
| `GET .../versions/<n>` | view | That version of the file. |
| `POST .../versions/<n>/restore` | link | Puts it back as the newest version. |
| `/api/projects/<project>/versions`, and the same below it | | The versions of the project file. |
| `GET /api/projects/<project>/changes?after=<n>&limit=<n>` | view | `{"last", "changes": [{"n", "at", "by", "what", "path", "version", "details"}]}`, the newest first. `what` is `saved`, `restored`, `found` (put in the folder), `status`, `deleted` or `checked`. Ask with `after` the last `n` you know. |

Of a file the last 20 versions are kept, 5 GB together at most. Of a project file the last 100: the
page saves it at every click, so of a series of saves by one person the state before it is kept, and
one every five minutes.

### Checks

The Validator checks a model of the project on the server, with the rules it has in the suite.

| Request | Role | What |
| --- | --- | --- |
| `POST /api/projects/<project>/checks` | link | `{"model": "1234 School/house.ifc", "rules": "Model quality"}`; `rules` may be left out. 202, with the check and its `id`. |
| `GET /api/projects/<project>/checks` | view | The checks, the newest first, without their results. |
| `GET .../checks/<id>` | view | `state` is `running`, `done` or `failed` (then `error` says why), with `total`, `passed`, `failed`, `errors`, `warnings`, `not_checkable` and `results`: each rule with its elements (200 at most; `more` says how many are left out). |
| `GET .../checks/<id>/report.json`, `GET .../checks/<id>/issues.bcfzip` | view | The whole report, and an issue for each rule that failed, as BCF. |

Two run at a time (503 for a third) and one takes a quarter of an hour at most. The suite does the
checks: `open-3d-viewer` beside the program, or the one `OPEN_BIM_PLATFORM_CHECKER` names. Without
it the answer is 501.

```sh
api() { curl -s -H "Authorization: Bearer $key" "http://127.0.0.1:8771/api/projects/1234%20School/$1" "${@:2}"; }
id=$(api checks -d '{"model": "1234 School/house.ifc"}' | jq -r .id)
api "checks/$id" | jq '{state, failed, total}'
api "checks/$id/issues.bcfzip" -o issues.bcfzip
```

### Users and the session

| Request | Role | What |
| --- | --- | --- |
| `GET /api/health` | anybody | `{"status": "ok", "name", "version"}`. |
| `GET /api/me` | view | `{"name", "role", "rights"}`; `rights` is false while there are no users. |
| `POST /api/session`, `DELETE /api/session` | anybody | Signs in with `{"key"}` (12 hours, in a cookie), and out. A browser gets a page that asks for the key. |
| `GET /api/users` | admin | `{"users": [{"name", "role"}]}`. |
| `POST /api/users` | admin | `{"name", "role"}`; 201 with the `key`, which is shown this once. The first user is an admin. |
| `PUT /api/users/<name>`, `DELETE /api/users/<name>` | admin | Another role (`{"role"}`), or off the list: out at once. One admin remains (409). |

Refusals have the three fields of [above](#when-something-is-wrong). Beside those statuses there are
400 (a wrong name or kind of file), 409 (it does not fit what is there), 412 (changed since you read
it), 501 (no suite for the checks) and 507 (the disk is full).
