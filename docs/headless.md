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

Every request but `/health` carries `Authorization: Bearer <token>`.

| Request | What |
| --- | --- |
| `GET /health` | Whether it runs, and its version. |
| `GET /api`, `GET /openapi.json` | Every command with what it takes. |
| `POST /api/<command>` | Runs one command; the body holds its parameters as JSON. |
| `POST /api/run` | Runs a list: `{"commands": [{"id": "model.add", "as": "walls", "params": {...}}]}`. |
| `GET /files/<path>`, `PUT /files/<path>` | A file out of the work folder or into it (`?overwrite=true` replaces one). |
| `POST /mcp` | The same commands for an AI agent, over MCP. |

A command that is refused answers with status 422 and `{"error": "..."}`. `model.*` commands that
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

## Without a graphics card

Modelling, drawings and files need no graphics adapter. A picture (`app.screenshot`) does; on Linux
Mesa's software renderer will do (`mesa-vulkan-drivers`).
