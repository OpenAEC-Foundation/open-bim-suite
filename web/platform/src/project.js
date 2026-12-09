// A project of the platform is a project file of the suite (`.project.ifcx`): an IFCX file whose
// first node holds the project. `openaec::project` is what the suite itself keeps and opens: the
// models linked, each with its path, its party and its discipline. `openaec::platform` is what the
// platform adds: the project's number and name, the versions of each model with their status, and
// the other files of the project. Paths are from the project file's folder.

const PROJECT = "openaec::project";
const PLATFORM = "openaec::platform";
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");

/** The project of a project file's text, as the page shows it; `base` is the file's address. */
export function readProject(text, base) {
  const file = JSON.parse(text);
  const node = (file.data ?? []).find((n) => n.attributes?.[PROJECT]);
  if (!node) throw new Error("geen projectbestand (openaec::project ontbreekt)");
  const project = node.attributes[PROJECT];
  const platform = node.attributes[PLATFORM] ?? {};
  const url = (path) => new URL(path, new URL(base, window.location.href)).pathname;
  const linked = new Map((project.models ?? []).map((m) => [m.path, m]));
  const described = platform.models ?? (project.models ?? []).map((m) => ({ path: m.path }));
  const models = described.map((m) => {
    const source = linked.get(m.path) ?? {};
    const name = m.name ?? m.path.split("/").pop();
    const versions = (m.versions ?? [{ version: "A", date: "", status: "Concept", path: m.path, note: "" }]).map((v) => ({ ...v, file: url(v.path) }));
    return { id: slug(m.path), name, discipline: source.discipline ?? "", party: source.party || "Onbekend", versions, links: [] };
  });
  const id = slug(base.split("/").pop().replace(/\.project\.ifcx$/, ""));
  return { id, file: base, number: platform.number ?? "", name: platform.name ?? id, client: platform.client ?? "", models, links: (platform.documents ?? []).map((d) => ({ label: d.label, url: url(d.path) })) };
}

/** The projects of a folder: its index names the project files. */
export async function readProjects(folder) {
  const index = await fetch(`${folder}/index.json`).then((r) => (r.ok ? r.json() : Promise.reject(new Error(`HTTP ${r.status}`))));
  return Promise.all(index.projects.map(async (name) => readProject(await fetch(`${folder}/${name}`).then((r) => r.text()), `${folder}/${name}`)));
}

export { PROJECT, PLATFORM };
