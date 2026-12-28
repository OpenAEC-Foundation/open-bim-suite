# Plug-ins

**Status:** first version, 2026-12-28. Desktop only.

## What it is

A plug-in is a folder with a manifest, `plugin.json`, and a program. It adds a tab with commands to
the ribbon. Each command runs as a process of its own that works in the open window through the
commands every other program has ([api.md](../api.md)): it finds elements, reads their properties
and their shape (`element.mesh`), models, makes sheets and exports. A plug-in is written in any language, kept in a repository of its
own, and needs no build of the suite.

`examples/plugins/count/` is a whole one in Node.js, with its test.

## The choices

| Question | Choice | Why |
| --- | --- | --- |
| In the program or beside it? | A process beside it. | A library loaded into the app ties a plug-in to one compiler and one release, and takes the app down with it when it fails. |
| Which commands? | Those of the API, by their fixed names. | One list, with one description and one set of tests. What an assistant or a script can do, a plug-in can. |
| How do they reach the window? | The control port on this computer, a line of JSON for a command. | It is there. A plug-in needs no library: a socket and JSON are enough. |
| Is it held in? | No. It has the rights of the user. | A process can only be held in by the system, and differently on each. Saying it is held when it is not would be worse. The page in the settings says what it can do. |
| Who switches it on? | The person at the window, and nobody else. | See below. |

## What keeps the user in charge

- Installing copies the folder and does nothing more. Nothing of a plug-in runs before the user
  switches it on, and nothing runs at the start of the app: only a press on its button does.
- What is switched on is the manifest the user saw, by its SHA-256. When the manifest changes, or
  the plug-in is installed again or updated, it is off. The other files are not watched: who can write in the
  settings folder of the user has the rights of the user already.
- "Update" at a plug-in asks for the folder of its next version. Only a folder with the same `id`
  takes the place of the one there is; of any other the page says whose it is, and nothing changes.
- An assistant, a script or another plug-in that works the window (`ui.press` and the
  like) installs, updates, switches on and starts none. An assistant is held to the folders the user chose;
  through a plug-in it would not be.
- Every run has a token of its own, given in its environment, that ends with its process.
- It runs without a console window, and one run of a command at a time. The button shows that it
  runs, and stops it. Switching it off, removing it and closing the window stop it too. Programs it
  started itself go on, but without a way into the window.
- Where the environment manages the program (`OPENAEC_BEHEERD`), and where the commands are held to
  a work folder, there are no plug-ins.

There is no signature and no list to choose from: the user takes a plug-in from its maker, and
decides whether to trust that maker.

## The manifest

```json
{
  "id": "example.count",
  "name": "Count",
  "version": "1.0",
  "api": 1,
  "publisher": "Somebody",
  "description": { "en": "Counts the elements.", "nl": "Telt de elementen." },
  "run": ["node", "main.mjs"],
  "run_on": { "windows": ["./bin/count.exe"] },
  "products": ["modeller"],
  "tab": {
    "label": "Count",
    "groups": [
      {
        "label": "Elements",
        "commands": [
          { "id": "all", "label": "Count", "detail": "Says how many there are.", "icon": "panel.schedules", "large": true, "needs": "model" }
        ]
      }
    ]
  }
}
```

| Field | What |
| --- | --- |
| `id` | Lower case letters, digits, dashes and dots; the folder is named after it. Begin with a name of your own, so two makers do not meet. |
| `api` | 1. The number goes up when plug-ins made for the one before could no longer run; one for another number is refused with that said. |
| `run` | The program and its arguments. With a slash (`./bin/count`) it is a file of the plug-in, without one a program of the system. It runs in the folder of the plug-in; the id of the command comes last. |
| `run_on` | The same for `windows`, `linux` or `macos` alone. |
| `products` | On the ribbon of which products (`viewer`, `modeller`, `validator`, ...); left out: all. |
| `icon` | One of the suite's icons, by its name in `crates/suite-view3d/src/ui/b2.rs`; another name gives a plain one. |
| `large` | A large button; the others stand in columns of three. |
| `needs` | `model` or `selection`: the button is grey without it. |

A text is one string, or one for `en` and one for `nl`. Fields the suite does not know are passed
over. What does not hold is refused whole, and the page says why.

## A run

| Environment variable | What |
| --- | --- |
| `OPEN_BIM_SUITE_PORT` | The port on `127.0.0.1`. |
| `OPEN_BIM_SUITE_TOKEN` | The token of this run. |
| `OPEN_BIM_SUITE_COMMAND` | The id of the command, as in the last argument. |
| `OPEN_BIM_SUITE_LANGUAGE` | The language of the window (`en`, `nl`, ...). |
| `OPEN_BIM_SUITE_API` | 1. |

A command is one line, and so is its answer:

```json
{"token": "...", "command": "element.find", "params": {"text": "wall"}}
{"ok": true, "result": {"total": 12}}
{"ok": false, "error": "..."}
```

`suite-cli commands --json` lists the commands with what they take. They work on the project in
front. Every command that changes it is one step to take back; `model.run` makes one step of many.

The last line the program prints shows in the status bar. When it ends with another status than 0,
the last line of its error output shows as an error.

## Where it is

| What | Where |
| --- | --- |
| The manifest, and what is refused | `src/shell/plugins/manifest.rs` |
| Installing, updating, switching on, removing | `src/shell/plugins/store.rs`; in `plugins/` beside the preferences, `enabled.json` says what is on |
| The process | `src/shell/plugins/run.rs` |
| The ribbon, the commands and the page in the settings | `src/shell/plugins.rs` |
| The token and the port | `src/remote/pass.rs` |

`cargo test -p open-3d-viewer --lib plugins` runs the tests of all of them.

## Not there yet

- Word of a next version: the suite does not look for one. The user takes the folder from the maker.
- A pane or a dialog of the plug-in's own in the window. For now it shows a window or a page itself.
- Being told when the model or the selection changes: a run asks for what is so when it starts.
- Plug-ins in the web app: a page has no processes, and needs another agreement.
- The tab of a plug-in stays behind those of the product when tabs are dragged.
