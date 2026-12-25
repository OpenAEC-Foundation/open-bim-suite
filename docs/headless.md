# Open BIM Suite without a window

`open-bim-headless` is the suite as a program without a window. A script, a web service or an AI
agent makes a model with it, lays the drawings on sheets and writes them out, over plain HTTP. It is
the same program as the window: a command does what it does there.

```sh
OPEN_BIM_TOKEN=choose-a-long-token open-bim-headless --folder ./work
```

Its first line on the standard output says where it listens:
`{"url":"http://127.0.0.1:8765","folder":"..."}`. Without `OPEN_BIM_TOKEN` it makes a token and puts
that in the same line.

Your own key can also be given by its SHA-256, in `API_KEY_SHA256`; the program then never knows the
key itself. [api.md](api.md) describes that, and the addresses under `/v1` that every OpenAEC service
has. The ones below are this program's own, and stay.

| Option | What |
| --- | --- |
| `FILE` | A model to open at the start. |
| `--folder DIR` | The work folder (the current one without it). Commands reach no file outside it. |
| `--port 8765`, `--host 127.0.0.1` | Where it listens; port 0 takes a free one. |
| `--product modeller` | The product that is open; the Viewer only reads. |
| `--language en\|nl`, `--size 1600x1000` | The language of names it gives, and the size of a picture. |

One process holds one project. For several at once, run one each on a port of its own. The
connection is not encrypted: outside your own computer, put it behind a server that speaks HTTPS.

## Requests

Every request but `/health`, `/v1/health` and `/v1/openapi.json` carries `Authorization: Bearer <token>`.

| Request | What |
| --- | --- |
| `GET /v1/health`, `GET /v1/openapi.json`, `GET /v1/tools`, `POST /v1/tools/<command>` | See [api.md](api.md). |
| `GET /health` | Whether it runs, and its version. |
| `GET /api`, `GET /openapi.json` | Every command with what it takes. |
| `POST /api/<command>` | Runs one command; the body holds its parameters as JSON. |
| `POST /api/run` | Runs a list: `{"commands": [{"id": "model.add", "as": "walls", "params": {...}}]}`. |
| `GET /files/<path>`, `PUT /files/<path>` | A file out of the work folder or into it (`?overwrite=true` replaces one). |
| `POST /mcp` | The same commands for an AI agent, over MCP. |

A command that is refused answers with status 422 and `{"error": "...", "error_code": "...", "melding": "...", "remedie": "..."}`. `model.*` commands that
follow one another in one list go into the model together: when one is refused, none is kept.

## A model with a drawing

```sh
api() { curl -sf -H "Authorization: Bearer $OPEN_BIM_TOKEN" -H "Content-Type: application/json" "http://127.0.0.1:8765/api/$1" -d "$2"; }

api file.new '{"level": "Ground"}'
api model.add '{"kind": "wall", "width": 0.3, "closed": true, "at": [[0,0],[10,0],[10,8],[0,8]]}'
api drawings '{"action": "new_sheet", "name": "Plans"}'
api drawings '{"action": "list"}'
api drawings '{"action": "place", "sheet": "Plans", "view": "Ground"}'
api export_sheets '{"action": "export", "format": "pdf", "path": "plans.pdf"}'
api file.save '{"path": "house.ifcx"}'
curl -sf -H "Authorization: Bearer $OPEN_BIM_TOKEN" http://127.0.0.1:8765/files/plans.pdf -o plans.pdf
```

Lengths are metres and angles degrees, x east, y north, z up.

## On the command line

`suite-cli` runs the same commands without a server in between.

```sh
suite-cli commands                       # the names of all commands
suite-cli commands --search clash        # those that fit, with what they take
suite-cli commands --json                # everything, for programs
suite-cli run --in house.ifcx --cmd 'model.add={"kind":"wall","level":"Ground","at":[[0,0],[8,0]]}' --out wall.ifcx
suite-cli run --script steps.txt --out house.ifcx
suite-cli run --in house.ifcx --cmd 'document.preview={"save_to":"house.png"}'
suite-cli send app.screenshot '{"save_to":"view.png"}'   # in the open app
suite-cli mcp                            # the MCP server for an AI agent
suite-cli serve --in house.ifcx          # this API; serve --app is that of the open app
```

`run` works without a window and starts an empty project when there is no `--in`. A script has one
command per line, as `ID` or `ID={JSON}`; lines that begin with `#` do not count. The result of each
command is one line of JSON. The exit status is 0 when all is done, 1 when a command failed and 2
when the call was wrong, and then nothing was run. An existing `--out` is replaced only with
`--overwrite`.

## What an AI agent may do

`suite-cli mcp`, `suite-cli send`, `suite-cli serve --app` and `open-3d-viewer-mcp` do what the user
chose in the app, in the settings under *Connect with AI*: whether an agent is let in, the folders it
may open from and write in, and whether a closed app is started, is worked without, or stays closed.
The choice is read for every command. It is in `agents.json` in the settings folder of the app; when
the OpenAEC launcher is there, `launcher/agents.json` beside that folder goes first. `run` and
`serve` are started by the user and not held to it.

## The buttons

Every button of the ribbon, every menu row and every shortcut has a fixed name, and `app.button`
presses it: `{"id": "view.wireframe"}`. Without `id` it gives all names, with `search` those that fit.
A button that asks for a file takes `file_path`; without a window it needs one.

## Without a graphics card

Modelling, drawings and files need no graphics adapter. A picture (`document.preview`) does; on Linux
Mesa's software renderer will do (`mesa-vulkan-drivers`).
