// A project of the platform is a project file of the suite (`.project.ifcx`): an IFCX file whose
// first node holds the project. `openaec::project` is what the suite itself keeps and opens: the
// models linked, each with its path, its party and its discipline. `openaec::platform` is what the
// platform adds: the project's number and name, the versions of each model with their status, and
// the other files of the project. Paths are from the project file's folder.

const PROJECT = "openaec::project";
const PLATFORM = "openaec::platform";
const ACTOR = "openaec::actor";
const CLASS = "bsi::ifc::class";
const NAME = "bsi::ifc::prop::Name";
/** What a party is on a project. */
export const ACTOR_ROLES = ["Client", "Architect", "Structural engineer", "Geotechnical engineer", "MEP engineer", "Building physics", "Contractor", "Subcontractor", "Steel supplier", "Concrete supplier", "Piling contractor", "Surveyor", "Authority", "Other"];
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

/** The parties of a project file: its actors, nested as its nodes are. */
export function readParties(file) {
  const nodes = new Map((file.data ?? []).map((n) => [n.path, n]));
  const actor = (path, seen) => {
    const node = nodes.get(path);
    const a = node?.attributes?.[ACTOR];
    if (!a || seen.has(path)) return null;
    const members = Object.values(node.children ?? {}).map((child) => actor(child, new Set([...seen, path]))).filter(Boolean);
    return { id: path, kind: a.kind === "person" ? "person" : "organization", role: a.role ?? "", name: node.attributes[NAME] ?? "", email: a.email ?? "", phone: a.phone ?? "", address: a.address ?? "", members };
  };
  const root = (file.data ?? []).find((n) => n.attributes?.[PROJECT]);
  return Object.values(root?.children ?? {}).map((path) => actor(path, new Set())).filter(Boolean);
}

/**
 * The project file with these details: the number, the name, the client, the place and the
 * description on the platform's entry, and the parties as actors under the project node: a node
 * each (an IfcActor with its name and `openaec::actor`: kind, role, e-mail, phone, address), its
 * people and the parties under it as its children.
 */
export function withDetails(file, details) {
  const data = (file.data ?? []).filter((n) => !n.attributes?.[ACTOR]).map((n) => ({ ...n }));
  const root = data.find((n) => n.attributes?.[PROJECT]);
  root.attributes = { ...root.attributes, [PLATFORM]: { ...(root.attributes[PLATFORM] ?? {}), number: details.number ?? "", name: details.name ?? "", client: details.client ?? "", location: details.location ?? "", description: details.description ?? "" } };
  const children = Object.fromEntries(Object.entries(root.children ?? {}).filter(([key]) => !key.startsWith("Actor_")));
  const key = (a, k) => `Actor_${k + 1}_${(a.name || a.role || a.kind).replace(/[^A-Za-z0-9]+/g, "_").replace(/^_|_$/g, "") || "unnamed"}`;
  const write = (a) => {
    const node = { path: a.id, attributes: { [CLASS]: { code: "IfcActor", uri: "https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3/class/IfcActor" }, [NAME]: a.name ?? "", [ACTOR]: { kind: a.kind, role: a.role ?? "", email: a.email ?? "", phone: a.phone ?? "", address: a.address ?? "" } } };
    if (a.members?.length) node.children = Object.fromEntries(a.members.map((m, k) => [key(m, k), m.id]));
    data.push(node);
    (a.members ?? []).forEach(write);
  };
  (details.parties ?? []).forEach((p, k) => {
    children[key(p, k)] = p.id;
    write(p);
  });
  if (Object.keys(children).length) root.children = children;
  else delete root.children;
  return { ...file, data };
}

/** Keeps the project file where it came from; fails where the server keeps no files. */
export async function saveProject(base, file) {
  const answer = await fetch(base, { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(file, null, 2) });
  if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
}

/** The project of a project file's text, as the page shows it; `base` is the file's address. */
export function readProject(text, base) {
  const file = JSON.parse(text);
  const node = (file.data ?? []).find((n) => n.attributes?.[PROJECT]);
  if (!node) throw new Error("not a project file (openaec::project is missing)");
  const project = node.attributes[PROJECT];
  const platform = node.attributes[PLATFORM] ?? {};
  const url = (path) => new URL(path, new URL(base, window.location.href)).pathname;
  const linked = new Map((project.models ?? []).map((m) => [m.path, m]));
  const described = platform.models ?? (project.models ?? []).map((m) => ({ path: m.path }));
  const models = described.map((m) => {
    const source = linked.get(m.path) ?? {};
    const name = m.name ?? m.path.split("/").pop();
    const versions = (m.versions ?? [{ version: "A", date: "", status: "Concept", path: m.path, note: "" }]).map((v) => ({ ...v, file: url(v.path) }));
    return { id: slug(m.path), name, discipline: source.discipline ?? "", party: source.party || "Unknown", versions, links: [] };
  });
  const id = slug(base.split("/").pop().replace(/\.project\.ifcx$/, ""));
  return { id, file: base, source: file, number: platform.number ?? "", name: platform.name ?? id, client: platform.client ?? "", location: platform.location ?? "", description: platform.description ?? "", parties: readParties(file), models, links: (platform.documents ?? []).map((d) => ({ label: d.label, url: url(d.path) })) };
}

/** The projects of a folder: its index names the project files. */
export async function readProjects(folder) {
  const index = await fetch(`${folder}/index.json`).then((r) => (r.ok ? r.json() : Promise.reject(new Error(`HTTP ${r.status}`))));
  return Promise.all(index.projects.map(async (name) => readProject(await fetch(`${folder}/${name}`).then((r) => r.text()), `${folder}/${name}`)));
}

export { PROJECT, PLATFORM };
