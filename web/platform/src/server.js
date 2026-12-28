// What the platform's own server does for a project besides keeping its files: it checks a model by
// rules, with the suite that stands beside it. A place that only keeps files (the SuperCloud, the
// development server) does not have it; then there is nothing to ask, and the page says so.

import { refusal } from "./keeper.js";
import { folderOf } from "./files.js";

/** What the server offers for a project, or null for a project that is not on a server (the sample). */
export function serverOf(project, ask = (...args) => fetch(...args)) {
  const [, name] = /^[/]projects[/]([^/]+)$/.exec(folderOf(project)) ?? [];
  if (!name) return null;
  const base = `/api/projects/${encodeURIComponent(decodeURIComponent(name))}`;
  // its answer as data; nothing when the server does not know the question
  const get = async (path, options) => {
    const answer = await ask(base + path, { cache: "no-store", ...options });
    const data = (answer.headers.get("content-type") ?? "").includes("json");
    if (answer.ok && data) return answer.json();
    if (answer.ok || [404, 405].includes(answer.status)) return null;
    throw new Error(await refusal(answer));
  };
  return {
    /** The checks that were done, the newest first, without what came out; null where none can be done. */
    checks: async () => (await get("/checks"))?.checks ?? null,
    /** One check with what came out of it. */
    check: (id) => get(`/checks/${encodeURIComponent(id)}`),
    /** Starts a check of a model, by its path in the project file. */
    start: (model) => get("/checks", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ model }) }),
    /** The address of a file a check wrote: `report.json` or `issues.bcfzip`. */
    file: (id, name) => `${base}/checks/${encodeURIComponent(id)}/${name}`,
  };
}

/** The models of a project a check by rules can read: the newest version of each, when it is an IFC file in the project's folder. */
export const checkable = (project) => project.models.map((m) => ({ name: m.name, version: m.versions[0]?.version, path: m.versions[0]?.path ?? "" })).filter((m) => /^[^/]+[/][^/]+[.]ifc(zip)?$/i.test(m.path) && !m.path.startsWith(".."));

const LEVELS = { view: "kijker", link: "bijdrager", admin: "beheerder" };
const roleOf = (level) => Object.keys(LEVELS).find((r) => LEVELS[r] === level);

/** The users of the platform's server: who is signed in, and for an admin who the others are. */
export function peopleOf(ask = (...args) => fetch(...args)) {
  const send = async (method, name, body) => {
    const answer = await ask(`/api/users${name ? `/${encodeURIComponent(name)}` : ""}`, { method, cache: "no-store", ...(body ? { headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) } : {}) });
    if (!answer.ok) throw new Error(await refusal(answer));
    return answer.status === 204 ? null : answer.json();
  };
  return {
    /** Who is signed in, or null where the server has no users (then the levels of the page are a trial). */
    me: async () => {
      const answer = await ask("/api/me", { cache: "no-store" });
      const said = answer.ok && (answer.headers.get("content-type") ?? "").includes("json") ? await answer.json() : null;
      return said?.rights === true && LEVELS[said.role] ? { id: "me", name: String(said.name), role: LEVELS[said.role], ...(said.gate === true && { gate: true }) } : null;
    },
    list: async () => (await send("GET")).users.map((u) => ({ id: u.name, name: u.name, role: LEVELS[u.role] })),
    /** Adds a user and gives the key they sign in with; the server says it this once. */
    add: async (name, level) => (await send("POST", null, { name, role: roleOf(level) })).key,
    change: (name, level) => send("PUT", name, { role: roleOf(level) }),
    remove: (name) => send("DELETE", name),
    signOut: () => ask("/api/session", { method: "DELETE" }),
  };
}
