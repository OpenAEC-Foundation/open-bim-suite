// In the werkplek of an OpenAEC SuperCloud environment the page runs in a sandboxed frame: it has no
// server of its own and may fetch nothing but its own files. The projects are then in a folder of
// Storage the user chose, reached through the werkplek (`window.werkplekPlatform`, set by its
// bridge). Every fetch of /projects/ goes there, so the page reads and writes as on this computer:
//
// - GET  /projects/index.json   the project files at the top of the folder (`{projects: [...]}`)
// - GET  /projects/<path>       a file of the folder (`platform.lees`)
// - PUT  /projects/<path>       writes it, subfolders made where needed (`platform.schrijf`)

/** The werkplek's channel, or null outside the werkplek. */
export const werkplek = typeof window !== "undefined" ? window.werkplekPlatform ?? null : null;

/** The path in the folder of what is fetched (`a/b.ifc` for /projects/a/b.ifc), or null for another address. */
export function projectPad(input, basis) {
  let url;
  try {
    url = new URL(typeof input === "string" ? input : input instanceof URL ? input.href : input.url, basis);
  } catch {
    return null;
  }
  const at = url.pathname.indexOf("/projects/");
  if (at < 0) return null;
  const parts = url.pathname.slice(at + "/projects/".length).split("/").map((p) => {
    try {
      return decodeURIComponent(p);
    } catch {
      return null;
    }
  });
  if (!parts.length || parts.some((p) => !p || p === "." || p === ".." || p.includes("/"))) return null;
  return parts.join("/");
}

/** The index of the projects in the listing of the folder: its project files at the top. */
export function projectIndex(inhoud) {
  return { projects: inhoud.filter((f) => !f.pad.includes("/") && f.pad.endsWith(".project.ifcx")).map((f) => f.pad).sort() };
}

const status = (fout) => {
  const tekst = String(fout?.message ?? fout ?? "");
  if (/niet gevonden|not found|bestaat niet/i.test(tekst)) return 404;
  if (/geen (recht|toegang)|niet toegestaan|forbidden/i.test(tekst)) return 403;
  if (/te groot|too large/i.test(tekst)) return 413;
  return 502;
};

const antwoord = (body, code = 200, type) => new Response(body, { status: code, headers: type ? { "Content-Type": type } : {} });

/** A fetch that takes /projects/ to the werkplek's channel and leaves everything else to `eigen`. */
export function werkplekFetch(kanaal, eigen) {
  let inhoud = null;
  const lijst = () => (inhoud ??= kanaal.vraag("platform.inhoud", {}).catch((e) => {
    inhoud = null;
    throw e;
  }));
  return async (input, init = {}) => {
    const pad = projectPad(input, typeof document !== "undefined" ? document.baseURI : "http://localhost/");
    if (pad == null) return eigen(input, init);
    const vraag = typeof input === "object" && !(input instanceof URL) ? input : null;
    const methode = (init.method ?? vraag?.method ?? "GET").toUpperCase();
    try {
      if (methode === "GET" && pad === "index.json") {
        return antwoord(JSON.stringify(projectIndex((await lijst()).bestanden ?? [])), 200, "application/json");
      }
      if (methode === "GET" || methode === "HEAD") {
        const { bytes } = await kanaal.vraag("platform.lees", { pad });
        return antwoord(methode === "HEAD" ? null : bytes);
      }
      if (methode === "PUT") {
        const body = init.body ?? (vraag?.body ? await vraag.arrayBuffer() : new ArrayBuffer(0));
        const bytes = await new Response(body).arrayBuffer();
        await kanaal.vraag("platform.schrijf", { pad, bytes }, [bytes]);
        inhoud = null;
        return antwoord(null, 204);
      }
      return antwoord("method not allowed", 405);
    } catch (fout) {
      return antwoord(String(fout?.message ?? fout), status(fout));
    }
  };
}

if (werkplek) {
  const eigen = window.fetch.bind(window);
  window.fetch = werkplekFetch(werkplek, eigen);
  // The icons: a page with no origin of its own may not take symbols from another document
  // (<use href="icons/platform.svg#...">), so the sprite goes into the page (Ribbon.jsx).
  eigen(new URL("icons/platform.svg", document.baseURI))
    .then((r) => (r.ok ? r.text() : ""))
    .then((svg) => {
      const sprite = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement;
      if (sprite?.localName === "svg") document.body.prepend(document.importNode(sprite, true));
    })
    .catch(() => {});
}
