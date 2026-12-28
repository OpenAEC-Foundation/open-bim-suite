# What there is, and where it runs

One table per question: which program for which computer, what each can do, and what is not there.
Checked against the build of 28 December 2026 (`.github/workflows/release.yml`,
`.github/workflows/build.yml`); a release says in its own notes whether its files were signed.

## Programs and computers

Releases have a calendar version, `YYYY.W.N` (year, week, number). A release whose files could not all
be signed is published as a pre-release; there are no other channels.

| | Windows x64 | macOS 11 and later, Apple silicon and Intel | Linux x86_64 | Linux arm64 | Browser |
| --- | --- | --- | --- | --- | --- |
| The suite, with a window | installer, `.zip` | `.dmg` (one for both) | `.deb`, `.rpm`, `.AppImage`, `.tar.gz` | the same | [the web app](https://open-3d-viewer.open-aec.com), with WebGPU or WebGL2 |
| One product alone (Viewer, Modeller, Validator, Collaborator, BIM platform) | installer each | – | – | – | `?product=` |
| `suite-cli`, the command line and MCP server | with the suite | with the suite | with the suite | with the suite | – |
| `open-bim-headless`, the service | `.zip` | – | `.tar.gz`, image | `.tar.gz`, image | – |
| `open-bim-platform`, the BIM platform on a server | `.zip` | – | `.tar.gz` | `.tar.gz` | – |

The image is `ghcr.io/openaec-foundation/open-bim-headless:<version>`, for amd64 and arm64. On Android
the web app is installed from Chrome or as an APK.

## What each can do

| | Window | Browser | `suite-cli` | `open-bim-headless` |
| --- | :-: | :-: | :-: | :-: |
| Open models and drawings | ✓ | ✓, but not Revit, Vertex BD and BTL | ✓ | ✓ |
| Model, make drawings and sheets, check | ✓ | ✓ | ✓ | ✓ |
| Write IFCX, IFC, PDF, DXF, DWG | ✓ | ✓ | ✓ | ✓ |
| Every command by its name (`group.name`) | ✓, from outside | ✓, from the page around it ([host.md](host.md)) | ✓ | ✓ |
| HTTP API with an OpenAPI description | with `suite-cli serve --app` | – | `serve` | ✓ ([api.md](api.md)) |
| MCP for an AI assistant | through `suite-cli mcp` | – | `mcp`, over standard in and out | `POST /mcp` |
| Vertex BD and BTL | ✓, not on Linux arm64 | – | the same | the same |

Which formats are read and written is in the [README](../README.md#interoperability).

## Using a part of it in a program of your own

| Way | For | What holds |
| --- | --- | --- |
| The HTTP API of `open-bim-headless` | any language | the names and inputs of the commands, in `GET /v1/openapi.json`; errors as described in [api.md](api.md) |
| MCP | AI assistants | two tools, `suite_command_search` and `suite_command_run` ([headless.md](headless.md#for-an-ai-assistant)) |
| The web app in a page | web pages | `window.openaecHost` ([host.md](host.md)) |
| A plug-in | a button and a panel in the suite | [architecture/plugins.md](architecture/plugins.md) |
| The Rust crates | Rust programs | nothing is promised between releases: name the tag you build on |

The crates that need no window are `bim-core` (the geometry and the elements), `bim-library`,
`bim-projection` (drawings of a model), `bim-structural`, `bim-validator-core`, `bim-bcf`, `bim-gis`,
`bim-civil` and `bim-nl`. They are not on crates.io.
[`examples/kernel`](../examples/kernel) is a program outside the suite that uses `bim-core`; it is
built and tested with every change.

There is no native library (`.dll`, `.so`) with a C interface of the suite itself. `vertex.dll` beside
the program is a reader the suite loads, not an interface to it. A program that is not written in Rust
uses the HTTP API.

## The interface

The window is drawn with `openaec-ui`, the Rust version of the OpenAEC Style Repo (now part of
[OpenAEC Blueprint](https://github.com/OpenAEC-Foundation/OpenAEC-Blueprint)): its tokens, its widgets
and its themes. The copy in `vendor/openaec-ui` and what was changed in it are in
[vendor/UPSTREAM.md](../vendor/UPSTREAM.md). A test counts what is drawn without those widgets
(`src/shell/tests/design.rs`), so that number only goes down.

## How it is tested

| What | Where |
| --- | --- |
| Tests of every crate, the web build | `build.yml`, on every change; again before a release |
| The Windows installer: it installs, and the command line it brings starts | `release.yml` |
| The Linux AppImage without a graphics card: it draws a model, opens and saves over MCP | `release.yml`, x86_64 and arm64 |
| The service, the command line and the image | `release.yml`, x86_64 and arm64 |
| The bundle for macOS: its signature, and that the command line in it starts | `release.yml` |

Not tested here: a computer that never had a developer's tools on it, and a service in a cloud of a
provider. There is no deployment definition for one either; the image listens on one port, takes its
key from `API_KEY_SHA256` and answers `GET /v1/health` without a key.
