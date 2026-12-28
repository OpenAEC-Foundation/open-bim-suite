// `window.openaecHost` (docs/host.md) for a viewer in a frame of another site: every call goes to
// the page around it as a message, and its answer comes back the same way. The page that serves the
// viewer names the sites that may do this, in <meta name="openaec-host-origins" content="https://…">;
// without that nothing happens. What another window or another site sends is not read.
const MARK = "openaecHost";
const CALLS = ["open", "save", "export", "list", "versions"];
const SETTINGS = ["get", "set", "delete"];

// The sites a list names: whole origins only, so no name can stand for more than itself.
export function origins(list) {
  return String(list ?? "").split(/[\s,]+/).filter(Boolean).filter((one) => {
    try {
      const url = new URL(one);
      return url.origin === one && !one.includes("*") && (url.protocol === "https:" || ["localhost", "127.0.0.1"].includes(url.hostname));
    } catch {
      return false;
    }
  });
}

// Waits in `win` for the page around it to say it is an environment, and puts `openaecHost` there.
export function connect(win, allowed) {
  if (win.openaecHost || win.parent === win || !allowed.length) return;
  let from = null;
  let last = 0;
  const asked = new Map();
  const call = (name, args) => new Promise((resolve, reject) => {
    const id = ++last;
    asked.set(id, { resolve, reject });
    win.parent.postMessage({ [MARK]: 1, id, call: name, args }, from);
  });
  const announce = (event, detail) => win.dispatchEvent(new win.CustomEvent(`openaec-host-${event}`, { detail }));
  win.addEventListener("message", (event) => {
    if (event.source !== win.parent || !allowed.includes(event.origin) || (from && event.origin !== from)) return;
    const said = event.data;
    if (!said || typeof said !== "object" || said[MARK] !== 1) return;
    if (said.welcome && !from) {
      from = event.origin;
      const { taal, thema, language, theme, initialFileId, permissions, can = [] } = said.welcome;
      const host = { taal, thema, language, theme, initialFileId, permissions };
      for (const name of CALLS) if (can.includes(name)) host[name] = (...args) => call(name, args);
      if (can.includes("settings")) host.settings = Object.fromEntries(SETTINGS.map((name) => [name, (...args) => call(`settings.${name}`, args)]));
      win.openaecHost = host;
      announce("ready");
    } else if (from && asked.has(said.id)) {
      const { resolve, reject } = asked.get(said.id);
      asked.delete(said.id);
      if (said.ok) resolve(said.result);
      else reject(Object.assign(new Error(String(said.error?.message ?? "refused")), { code: String(said.error?.code ?? "") }));
    } else if (from && said.event === "open") {
      announce("open", said.detail);
    } else if (from && said.event === "preferences") {
      announce("preferences", said.detail);
    }
  });
  // only the site it is meant for gets to read this
  for (const origin of allowed) win.parent.postMessage({ [MARK]: 1, hello: 1 }, origin);
}

if (typeof window !== "undefined" && typeof document !== "undefined") {
  connect(window, origins(document.querySelector("meta[name=openaec-host-origins]")?.content));
}
