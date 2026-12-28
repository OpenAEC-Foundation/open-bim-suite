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
| `--max-file MB` | The largest file a client may put there: 1024 at most, and without it. |
| `--port 8765`, `--host 127.0.0.1` | Where it listens; port 0 takes a free one. |
| `--product modeller` | The product that is open; the Viewer only reads. |
| `--language en\|nl`, `--size 1600x1000` | The language of names it gives, and the size of a picture. |

One process holds one project. For several at once, run one each on a port of its own. The
connection is not encrypted: outside your own computer, put it behind a server that speaks HTTPS.

The download for Windows needs nothing beside it to start. A build of your own with the GNU toolchain
does: take the `WebView2Loader.dll` that the build puts next to `open-bim-headless.exe` along when you
copy it to another folder. Without it Windows refuses to start the program.

## Requests

Every request but `/health`, `/v1/health` and `/v1/openapi.json` carries `Authorization: Bearer <token>`.

| Request | What |
| --- | --- |
| `GET /v1/health`, `GET /v1/openapi.json`, `GET /v1/tools`, `POST /v1/tools/<command>` | See [api.md](api.md). |
| `GET /health` | Whether it runs, and its version. |
| `GET /api`, `GET /openapi.json` | Every command with what it takes. |
| `POST /api/<command>` | Runs one command; the body holds its parameters as JSON. |
| `POST /api/run` | Runs a list: `{"commands": [{"id": "model.add", "as": "walls", "params": {...}}]}`. |
| `GET`, `PUT`, `DELETE /files/<path>` | A file out of the work folder, into it (`?overwrite=true` replaces one) or away; the same as under [`/v1/files`](api.md). |
| `POST /mcp` | The same commands for an AI agent, over MCP. |

A command that is refused answers with status 422 and `{"error": "...", "error_code": "...", "melding": "...", "remedie": "..."}`. `model.*` commands that
follow one another in one list go into the model together: when one is refused, none is kept.

## A model with a drawing

```sh
api() { curl -sf -H "Authorization: Bearer $OPEN_BIM_TOKEN" -H "Content-Type: application/json" "http://127.0.0.1:8765/api/$1" -d "$2"; }

api file.new '{"level": "Ground"}'
api model.add '{"kind": "wall", "width": 0.3, "closed": true, "at": [[0,0],[10,0],[10,8],[0,8]]}'
api drawing.manage '{"action": "new_sheet", "name": "Plans"}'
api drawing.manage '{"action": "list"}'
api drawing.manage '{"action": "place", "sheet": "Plans", "view": "Ground"}'
api sheet.export '{"action": "export", "format": "pdf", "path": "plans.pdf"}'
api file.save '{"path": "house.ifcx"}'
curl -sf -H "Authorization: Bearer $OPEN_BIM_TOKEN" http://127.0.0.1:8765/files/plans.pdf -o plans.pdf
```

Lengths are metres and angles degrees, x east, y north, z up.

## On the command line

`suite-cli` is the command line every OpenAEC tool has: the same commands as on the screen, for
scripts, for an AI assistant and for other programs.

```sh
suite-cli commands                       # the names of all commands
suite-cli commands --search clash        # those that fit, the best first, with what they take
suite-cli commands --json                # everything, for programs
suite-cli run --in house.ifcx --cmd 'model.add={"kind":"wall","level":"Ground","at":[[0,0],[8,0]]}' --out wall.ifcx
suite-cli run --script steps.txt --out house.ifcx
suite-cli run --in house.ifcx --cmd 'document.preview={"save_to":"house.png"}'
suite-cli send app.screenshot '{"save_to":"view.png"}'   # in the open app
suite-cli connect                        # for an AI assistant: connect yourself to the suite
suite-cli mcp                            # the MCP server for an AI assistant
suite-cli serve --in house.ifcx          # the API for other programs; serve --app is that of the open app
```

`run` works without a window and starts an empty project when there is no `--in`. A script has one
command per line, as `ID` or `ID={JSON}`; lines that begin with `#` do not count. The result of each
command is one line of JSON. The exit status is 0 when all is done, 1 when a command failed and 2
when the call was wrong, and then nothing was run. An existing `--out` is replaced only with
`--overwrite`.

A command has one fixed name, `group.name`: `file.open`, `model.add`, `element.find`,
`drawing.manage`, `clash.manage`. A parameter a command does not know is refused, with those it
takes, and so is a value of the wrong kind. A modelling command may have `"as": "walls"`; later ones
name what it made as `"$walls"` (all) or `"$walls.0"` (the first).

Every command is one step to take back (`edit.undo`), and one that is refused leaves the project as
it was. `model.run` takes a list of modelling commands, which go into the model together: they are
one step, and when one is refused none of them stays. Modelling commands given one by one are a step
each; what they made is shown once, when something else is asked or nothing follows for a moment, so
a row of them is not shown anew for each.

## For an AI assistant

Give an assistant the sentence the app shows in the settings under *Connect with AI*; it runs
`suite-cli connect` and is connected. `connect` knows Claude Code, Claude Desktop, Codex, Gemini CLI
and Cursor; for another it prints what goes in its settings.

An assistant sees two tools, as of every OpenAEC tool: `suite_command_search` finds commands (without
words only their names; with words those that fit, the best first, at most `max`) and
`suite_command_run` runs one or more, `[{"command": "file.open", "params": {...}}]`, until the first
that fails. A list with a mistake in it runs nothing.

It works in the open app, where the user sees it. While the app is closed it does what the user
chose: the app is started, the work goes on without a window, or the assistant is told to have the
app opened.

## What an AI assistant may do

`suite-cli mcp`, `suite-cli send` and `suite-cli serve --app` do what the user chose in the app, in
the settings under *Connect with AI*: whether an assistant is let in, the folders it may open from
and save to (the folder Documents when none is chosen), and what happens while the app is closed.
The choice is read for every command. It is in `agents.json` in the folder `OpenAEC/suite` of the
user's settings; when the OpenAEC launcher is there, `OpenAEC/launcher/agents.json` goes first.
`run` is started by the user and not held to it; `mcp --headless` and `serve` use only the folders
given with `--read-root` and `--write-root`.

## The API of the command line

`suite-cli serve` gives other programs the same commands over HTTP, on this computer only. The
first line it prints has the address and a new key, `{"url": "http://127.0.0.1:4711", "key": "…"}`;
with the SHA-256 of a key of your own in `API_KEY_SHA256` that key counts.

| Request | What |
|---------|------|
| `GET /v1/health` | Whether it runs, and its version; without a key. |
| `GET /v1/openapi.json` | The commands as an OpenAPI 3.1 description; without a key. |
| `GET /v1/tools` | The commands, each with what it takes. |
| `POST /v1/tools/<command>` | Runs one command; the body holds its parameters. |
| `POST /mcp` | The MCP server, with the two tools above. |

A refusal is `{"error_code", "melding", "remedie"}`: 401 without the right key, 404 for a command
that is not there, 422 for wrong parameters or a command that failed. `open-bim-headless`, above,
is the same suite as a service, with a work folder and files that go in and out.

## The buttons

Every button of the ribbon, every menu row and every shortcut is a command under its own name:
`view.wireframe`, `file.saveAs` (the button `file.save-as`). One that asks for a file in a window
takes `file_path`. `app.button` lists the buttons with their state (on, greyed) and presses one by
the name it has in the window.

## Without a graphics card

Modelling, drawings and files need no graphics adapter. A picture (`document.preview`) does; on Linux
Mesa's software renderer will do (`mesa-vulkan-drivers`).
