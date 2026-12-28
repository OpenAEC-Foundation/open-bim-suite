# The web app in another environment

The web app runs on its own: it opens files from the user's computer and gives them back as
downloads. A place that keeps files (a workplace, a common data environment) can put itself around
it: the app then opens its files from there and stores them there. The app knows nothing of that
place, its accounts or its addresses. It only looks for one object, `window.openaecHost`.

| How it stands | What to do |
| --- | --- |
| Served by the environment itself, in a frame or not | Set `window.openaecHost` before the app starts, or later and send `openaec-host-ready`. |
| Served from another address, in a frame | [The bridge](#from-another-address): the same object, over messages. |
| In a sandboxed frame without `allow-same-origin` | [The build for a workplace](#the-build-for-a-workplace). |

## `window.openaecHost`

Only `open` and `save` are needed. What is not there, the app does not offer or does as without an
environment.

```ts
interface FileRef { id: string; name: string; version?: string | number }

interface Host {
  open(id: string, version?: string | number): Promise<FileRef & { readOnly?: boolean; bytes: ArrayBuffer | Uint8Array }>;
  save(bytes: Uint8Array, options: { id?: string; name?: string; expectedVersion?: string | number }): Promise<FileRef>;
  export?(bytes: Uint8Array, about: { name: string; kind: string; mime: string; source: FileRef | null }): Promise<{ name?: string } | void>;

  initialFileId?: string;                                        // the file the page was opened for
  permissions?: { save?: boolean; saveAs?: boolean; export?: boolean }; // what is left out is allowed
  language?: string; theme?: string;                             // "nl", "en", ..; "light", "dark". Also: taal, thema
}
```

- **Loading.** At the start the app opens `initialFileId`. Later the page around it opens another
  file, or an older version, with the event `openaec-host-open`, whose `detail` is `{ id, version }`.
- **Saving** (Ctrl+S) makes the next version: `save(bytes, { id, name, expectedVersion })`, with the
  version the app opened or stored last. When someone else stored one meanwhile, the environment
  refuses with the code `conflict`, or stores a copy and answers with its name; the app shows that
  name and goes on with that file.
- **Saving under another name**, and the first save of a model that did not come from the
  environment: `save(bytes, { name })`, a new file, which is the open one from then on. An answer
  with an empty `id` means that the environment had no place for it and gave it as a download.
- **A file that is read only** (`readOnly`), or one without `permissions.save`, is never overwritten:
  a save makes a new file, "house - copy.ifcx". Without `saveAs` too, Save is not offered.
- **Exports.** What is made of the model goes to `export`, or is a download where the environment has
  none. With `permissions.export` false neither happens.

| `kind` | What |
| --- | --- |
| `model` | IFC, STEP, and a library (IFCX). The project itself, an `.ifcx`, goes through `save`. |
| `sheet` | A drawing, a sheet or a booklet: PDF, DWG, DXF, SVG, IFCX drawing. |
| `schedule` | A schedule (`.xlsx`), a bending schedule (`.abs`). |
| `image`, `settings` | A picture; the shortcuts of the user. |
| `issues`, `report` | BCF and the reports of the Collaborator. The web app does not make these yet: the Collaborator is in the desktop app only. The names are reserved for them. |

An environment refuses by rejecting with an error that has a `code`: `conflict`, `read_only`,
`forbidden`, `kind_not_allowed`, `too_large` or `not_found`. The app says it in the user's language.
Any other error is shown by its `message`.

Another language or theme: the event `openaec-host-preferences`, with the new values in `detail` or
on the object. All events are sent on the `window` of the app.

### Rights are the server's

`permissions` and `readOnly` tell the app what not to offer. They protect nothing: a user can change
any page. The server behind `open`, `save` and `export` has to check on every request who asks and
what they may do. The app sends it no key and knows none.

## From another address

A page on another address cannot set an object in the frame. `web/host/bridge.js` makes the object
there and passes every call to the page around it; `web/host/serve.js` answers them there:

```js
import { serve } from "./serve.js";
const link = serve(window, frame, "https://viewer.example.org", {
  initialFileId: "a1", language: "en", permissions: { export: false },
  open: async (id, version) => …, save: async (bytes, options) => …,
});
link.open("b2", 3);              // another file or version
```

Whoever serves the viewer names the sites that may do this, in the page of the viewer:

```html
<meta name="openaec-host-origins" content="https://cde.example.com" />
<script type="module" src="./bridge.js"></script>
```

- Without a name there is no bridge. A name is a whole origin: no `*`, no path, no `http` but that of
  the own computer.
- Both sides look at the window a message comes from and at its origin, and send to that origin
  only. Another site that puts the viewer in a frame gets no answer.
- Only the calls above are passed on.
- The same list says which sites may steer a viewer that is started with `?embed=1` by commands.
  Its own site always may; before, any page that held the frame could.
- Also send `Content-Security-Policy: frame-ancestors https://cde.example.com` with the viewer, so
  that no other site can show it at all.

## The build for a workplace

A workplace that does not trust its apps gives them a frame with `sandbox="allow-scripts
allow-modals"`. Such a page has no origin: no storage, no service worker, no other window, and
often no script in the page itself and no network beyond its own files.

```sh
node web/host/build.mjs                                   # needs trunk; writes target/workplace
node web/host/build.mjs --host-origin https://cde.example.com   # with the bridge
node web/host/build.mjs --check DIR                       # only looks at a build
```

It builds with relative addresses, leaves out what is of the public site only (what stands between
`<!-- site -->` marks in `index.html`: the service worker, the offer to install), moves the scripts
into files, and then checks the result. It fails when a script stands in the page, an address is
not relative, a file is missing, or a script uses a service worker, `window.open`, storage or
cookies. The settings of the user are not kept in such a frame. A link the app would open in
another window is shown as its address.

The server has to send the files with `Access-Control-Allow-Origin: *` (a frame without an origin is
another origin to its own files) and allow `'wasm-unsafe-eval'` for scripts.

`node --test` in `web/host` tests the bridge, both ways, and the check.

## What is not there yet

- The commands of the suite for the assistant of a workplace (`window.__OPDS_APP__`): the command
  layer is in the desktop app and in `open-bim-headless` ([headless.md](headless.md)) only.
- `list` and `versions`: the page around the app shows its files and versions, and opens one with
  `openaec-host-open`.
