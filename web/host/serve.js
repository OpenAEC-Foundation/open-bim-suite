// The other side of bridge.js, for the page that holds the frame: it answers the viewer with what
// `backend` does. `backend` has the members of `openaecHost` (docs/host.md) that this page offers:
// open, save, export, list, versions, settings, and permissions, initialFileId, language, theme.
// Whatever it allows here, its own server has to check who asks: a page can be changed by its user.
const MARK = "openaecHost";
const CALLS = ["open", "save", "export", "list", "versions"];

// Listens in `win` to the viewer in `frame`, served from `origin`. Gives what sends it to another
// file or preference, and what stops it.
export function serve(win, frame, origin, backend) {
  const post = (message) => frame.contentWindow?.postMessage({ [MARK]: 1, ...message }, origin);
  const run = async (name, args) => {
    const [first, second] = String(name).split(".");
    const of = first === "settings" ? backend.settings : backend;
    const what = first === "settings" ? second : first;
    const known = first === "settings" ? ["get", "set", "delete"].includes(second) : CALLS.includes(name);
    if (!known || typeof of?.[what] !== "function") throw Object.assign(new Error(`No ${name} here`), { code: "forbidden" });
    return of[what](...(Array.isArray(args) ? args : []));
  };
  const heard = async (event) => {
    if (event.source !== frame.contentWindow || event.origin !== origin) return;
    const said = event.data;
    if (!said || typeof said !== "object" || said[MARK] !== 1) return;
    if (said.hello) {
      const { language, theme, initialFileId, permissions } = backend;
      const can = [...CALLS.filter((name) => typeof backend[name] === "function"), ...(backend.settings ? ["settings"] : [])];
      post({ welcome: { language, theme, initialFileId, permissions, can } });
    } else if (said.call) {
      try {
        post({ id: said.id, ok: true, result: await run(said.call, said.args) });
      } catch (e) {
        post({ id: said.id, ok: false, error: { code: String(e?.code ?? ""), message: String(e?.message ?? e) } });
      }
    }
  };
  win.addEventListener("message", heard);
  return {
    open: (id, version) => post({ event: "open", detail: { id, version } }),
    preferences: (language, theme) => post({ event: "preferences", detail: { language, theme } }),
    stop: () => win.removeEventListener("message", heard),
  };
}
