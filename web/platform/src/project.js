// A project of the platform is a project file of the suite (`.project.ifcx`): an IFCX file whose
// first node holds the project. `o3v::project` is what the suite itself keeps and opens: the
// models linked, each with its path, its party and its discipline. `openaec::platform` is what the
// platform adds: the project's number and name, the versions of each model with their status, and
// the other files of the project. Paths are from the project file's folder.

import { PROJECT, current } from "./schema.js";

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

/** What the platform's entry of a project file holds. */
export const readPlatform = (file) => (file.data ?? []).find((n) => n.attributes?.[PROJECT])?.attributes?.[PLATFORM] ?? {};

/** The details of a project file as `withDetails` writes them. */
export function readDetails(file) {
  const { number = "", name = "", client = "", location = "", description = "" } = readPlatform(file);
  return { number, name, client, location, description, parties: readParties(file) };
}

/** The project file with these fields of the platform's entry set (`extensions`, `git`, ...). */
export function withPlatform(file, patch) {
  const data = (file.data ?? []).map((n) => (n.attributes?.[PROJECT] ? { ...n, attributes: { ...n.attributes, [PLATFORM]: { ...(n.attributes[PLATFORM] ?? {}), ...patch } } } : n));
  return { ...file, data };
}

/** The project file with a model linked (once: linked again, its date and note are renewed). */
export function withModel(file, path, name, discipline, party, note) {
  const today = new Date().toISOString().slice(0, 10);
  const data = (file.data ?? []).map((n) => {
    const linked = n.attributes?.[PROJECT];
    if (!linked) return n;
    const platform = n.attributes[PLATFORM] ?? {};
    const models = [...(linked.models ?? []).filter((m) => m.path !== path), { path, visible: true, discipline, party }];
    const existing = platform.models?.find((m) => m.path === path);
    const described = [...(platform.models ?? (linked.models ?? []).map((m) => ({ path: m.path }))).filter((m) => m.path !== path), { ...existing, path, name, versions: [{ version: "A", date: today, status: "Draft", path, note }] }];
    return { ...n, attributes: { ...n.attributes, [PROJECT]: { ...linked, models }, [PLATFORM]: { ...platform, models: described } } };
  });
  return { ...file, data };
}

const described = (attributes) => attributes[PLATFORM]?.models ?? (attributes[PROJECT].models ?? []).map((m) => ({ path: m.path }));
/** The versions of a model as the project file has them; a model that only is linked is its first. */
const versionsOf = (m) => m.versions ?? [{ version: "A", date: "", status: "Draft", path: m.path, note: "" }];
const rootOf = (file) => file.data.find((n) => n.attributes?.[PROJECT]).attributes;

/**
 * The project file with a new version of a model: `{ path, date, note }`. The model stays the one
 * it is, known by the path it first had, with its party, its place and what refers to it; the
 * suite opens the new file (`o3v::project`), the platform shows it first.
 */
export function withModelVersion(file, path, { path: next, date, note = "" }) {
  const root = rootOf(file);
  const model = described(root).find((m) => m.path === path);
  if (!model) return file;
  const versions = versionsOf(model);
  const paths = new Set([path, ...versions.map((v) => v.path)]);
  const models = described(root).map((m) => (m === model || m.path === path ? { ...m, versions: [{ version: revisionLetter(versions.length), date, status: "Draft", path: next, note }, ...versions] } : m));
  const data = file.data.map((n) => (n.attributes?.[PROJECT] ? { ...n, attributes: { ...n.attributes, [PROJECT]: { ...n.attributes[PROJECT], models: (n.attributes[PROJECT].models ?? []).map((m) => (paths.has(m.path) ? { ...m, path: next } : m)) }, [PLATFORM]: { ...(n.attributes[PLATFORM] ?? {}), models } } } : n));
  return { ...file, data };
}

/** The project file with a version of a model given a status (Draft, For review, Final, Superseded). */
export function withVersionStatus(file, path, version, status) {
  const models = described(rootOf(file)).map((m) => (m.path === path ? { ...m, versions: versionsOf(m).map((v) => (v.version === version ? { ...v, status } : v)) } : m));
  return withPlatform(file, { models });
}

/**
 * The project file that knows of a file the page put in the project's folder. The server lists
 * what it has seen there (`folder`): a file that is not in the list is one somebody put there, and
 * becomes a model of its own.
 */
export function withKnownFile(file, name) {
  const { folder } = readPlatform(file);
  return Array.isArray(folder) && !folder.includes(name) ? withPlatform(file, { folder: [...folder, name] }) : file;
}

/**
 * A revision of a document: the document with remarks on it, saved beside the one it was made
 * from. The document keeps its revisions in order (`revisions: [{ rev, date, by, path, note }]`);
 * the file it started as stays as it is.
 */
export function withDocumentRevision(file, path, revision) {
  const platform = file.data.find((n) => n.attributes?.[PROJECT])?.attributes?.[PLATFORM] ?? {};
  return withPlatform(file, { documents: (platform.documents ?? []).map((d) => (d.path === path ? { ...d, revisions: [...(d.revisions ?? []).filter((r) => r.path !== revision.path), revision] } : d)) });
}

/** The letter of the revision after `count` others: A, B, ... Z, AA. */
export const revisionLetter = (count) => (count >= 26 ? revisionLetter(Math.floor(count / 26) - 1) : "") + String.fromCharCode(65 + (count % 26));

/** Whose a document or a model is: the parts the project's documents are listed under. */
export const DOCUMENT_PARTIES = ["Architect", "Structural engineer", "MEP engineer", "Geotechnical engineer", "Contractor", "Supplier", "Authority", "Other"];

/** The project file with these fields of a document set: its `party`, its `status`, the `elements` it is about. */
export const withDocument = (file, path, patch) => withPlatform(file, { documents: (readPlatform(file).documents ?? []).map((d) => (d.path === path ? { ...d, ...patch } : d)) });

/** Legacy project settings remain the default until a model has its own settings. */
export function withModelGit(file, path, git) {
  return withPlatform(file, { models: described(rootOf(file)).map((model) => model.path === path ? { ...model, git } : model) });
}

/** The project file with the place of one of its models: moved [x, y, z] in metres, turned in degrees. */
export function withPlacement(file, path, placement) {
  return withPlatform(file, { models: described(rootOf(file)).map((m) => (m.path === path ? { ...m, placement } : m)) });
}

const SITE = "openaec::options::site";
const TYPE = "openaec::options::type";
const PLOT = "openaec::options::plot";
const ifc = (code) => ({ code, uri: `https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3/class/${code}` });

/**
 * The house types and the build numbers of a project of serial housing, as the project file has
 * them: a type with its model and the options that can be chosen on it, a build number with its
 * type and the options chosen.
 */
export function readOptions(file) {
  const nodes = file.data ?? [];
  const types = nodes.filter((n) => n.attributes?.[TYPE]).map((n) => ({ id: n.path, name: n.attributes[NAME] ?? "", model: n.attributes[TYPE].model ?? "", options: n.attributes[TYPE].options ?? [] }));
  const plots = nodes.filter((n) => n.attributes?.[PLOT]).map((n) => ({ id: n.path, ...n.attributes[PLOT] }));
  plots.sort((a, b) => String(a.number).localeCompare(String(b.number), undefined, { numeric: true }));
  return { types, plots };
}

/**
 * The project file with these house types and build numbers. The project gets a site (IfcSite)
 * under it; each build number is a building (IfcBuilding) of that site that inherits its house
 * type, so it has the type's model and options, and says which of the options are chosen and
 * where it stands. The types are nodes under the project.
 */
export function withOptions(file, { types, plots }) {
  const data = (file.data ?? []).filter((n) => !n.attributes?.[TYPE] && !n.attributes?.[PLOT] && !n.attributes?.[SITE]).map((n) => ({ ...n }));
  const root = data.find((n) => n.attributes?.[PROJECT]);
  const children = Object.fromEntries(Object.entries(root.children ?? {}).filter(([key]) => key !== "Site" && !key.startsWith("Type_")));
  const safe = (text) => String(text).replace(/[^A-Za-z0-9]+/g, "_").replace(/^_|_$/g, "") || "unnamed";
  types.forEach((t, k) => {
    children[`Type_${k + 1}_${safe(t.name)}`] = t.id;
    data.push({ path: t.id, attributes: { [NAME]: t.name, [TYPE]: { model: t.model ?? "", options: t.options ?? [] } } });
  });
  if (plots.length) {
    const site = (file.data ?? []).find((n) => n.attributes?.[SITE])?.path ?? crypto.randomUUID();
    children.Site = site;
    data.push({ path: site, children: Object.fromEntries(plots.map((p) => [`Bnr_${safe(p.number)}`, p.id])), attributes: { [CLASS]: ifc("IfcSite"), [NAME]: "Site", [SITE]: { plots: plots.length } } });
    for (const p of plots) {
      const node = { path: p.id, attributes: { [CLASS]: ifc("IfcBuilding"), [NAME]: `Build number ${p.number}`, [PLOT]: { number: String(p.number), type: p.type ?? "", options: p.options ?? [], x: p.x ?? 0, y: p.y ?? 0, rotation: p.rotation ?? 0 } } };
      if (p.type && types.some((t) => t.id === p.type)) node.inherits = { type: p.type };
      data.push(node);
    }
  }
  if (Object.keys(children).length) root.children = children;
  else delete root.children;
  return { ...file, data };
}

const REPORT = "openaec::report";
/** What a report is, and the programs of the house a report comes from. */
export const REPORT_KINDS = ["Structural calculation", "Analysis (FEM) calculation", "Geotechnical advice", "Pile plan", "CPT report", "Cost estimate", "Energy calculation", "Model check", "Planning", "4D planning", "BLVC plan", "Health and safety plan (V&G)", "Other"];
/** The tool of the suite a program is, and its web version where it has one: a report opens there. */
export const REPORT_TOOLS = {
  "Open CalcSheet Studio": { tool: "calcsheet", url: null },
  "Open FEM Studio": { tool: "fem", url: null },
  "Open Geotechniek Studio": { tool: "geotechnics", url: "https://open-geotechniek-studio.open-aec.com/" },
  "Open Calc Studio": { tool: "calc", url: "https://open-calc-studio.open-aec.com/" },
  "Open Energy Studio": { tool: "energy", url: "https://open-energy-studio.open-aec.com/" },
  "Open Planner Studio": { tool: "planner", url: "https://open-planner-studio.open-aec.com/" },
  "Open Pile Plan Studio": { tool: "pileplan", url: "https://pile-plan-studio.open-aec.com/" },
};
export const REPORT_PROGRAMS = ["Open CalcSheet Studio", "Open FEM Studio", "Open Geotechniek Studio", "Open Calc Studio", "Open Energy Studio", "Open Office Studio", "Open Planner Studio", "Open Pile Plan Studio", "Open BIM Suite", "Other"];

/** The reports of a project file. */
export function readReports(file) {
  return (file.data ?? []).filter((n) => n.attributes?.[REPORT]).map((n) => ({ id: n.path, title: n.attributes[NAME] ?? "", ...n.attributes[REPORT] }));
}

/**
 * The project file with these reports: a node each under the project (an IfcDocumentInformation
 * with its title and `openaec::report`: kind, program, status, date and the path of its file from
 * the project file's folder).
 */
export function withReports(file, reports) {
  const data = (file.data ?? []).filter((n) => !n.attributes?.[REPORT]).map((n) => ({ ...n }));
  const root = data.find((n) => n.attributes?.[PROJECT]);
  const children = Object.fromEntries(Object.entries(root.children ?? {}).filter(([key]) => !key.startsWith("Report_")));
  reports.forEach((r, k) => {
    children[`Report_${k + 1}_${String(r.title).replace(/[^A-Za-z0-9]+/g, "_").replace(/^_|_$/g, "") || "unnamed"}`] = r.id;
    data.push({ path: r.id, attributes: { [CLASS]: ifc("IfcDocumentInformation"), [NAME]: r.title ?? "", [REPORT]: { kind: r.kind ?? "Other", program: r.program ?? "", status: r.status ?? "Draft", date: r.date ?? "", path: r.path ?? "", elements: r.elements ?? [] } } });
  });
  if (Object.keys(children).length) root.children = children;
  else delete root.children;
  return { ...file, data };
}

const PROCEDURE = "openaec::procedure";
const PACKAGE = "openaec::workpackage";

/** The procedures (workflows of steps) and the work packages of a project file. */
export function readProcedures(file) {
  const nodes = file.data ?? [];
  return {
    procedures: nodes.filter((n) => n.attributes?.[PROCEDURE]).map((n) => ({ id: n.path, name: n.attributes[NAME] ?? "", purpose: n.attributes[PROCEDURE].purpose ?? "", steps: n.attributes[PROCEDURE].steps ?? [] })),
    packages: nodes.filter((n) => n.attributes?.[PACKAGE]).map((n) => ({ id: n.path, name: n.attributes[NAME] ?? "", ...n.attributes[PACKAGE] })),
  };
}

/**
 * The project file with these procedures and work packages: a node each under the project. A
 * procedure (an IfcProcedure) holds its steps in order, each with who does it and what it comes
 * to; a work package (an IfcWorkPlan) names its procedure and the step it stands at, who has it,
 * its status, when it is due and what it is about (models, reports and documents of the project).
 */
export function withProcedures(file, { procedures, packages }) {
  const data = (file.data ?? []).filter((n) => !n.attributes?.[PROCEDURE] && !n.attributes?.[PACKAGE]).map((n) => ({ ...n }));
  const root = data.find((n) => n.attributes?.[PROJECT]);
  const children = Object.fromEntries(Object.entries(root.children ?? {}).filter(([key]) => !key.startsWith("Procedure_") && !key.startsWith("WorkPackage_")));
  const safe = (text) => String(text).replace(/[^A-Za-z0-9]+/g, "_").replace(/^_|_$/g, "") || "unnamed";
  procedures.forEach((p, k) => {
    children[`Procedure_${k + 1}_${safe(p.name)}`] = p.id;
    data.push({ path: p.id, attributes: { [CLASS]: ifc("IfcProcedure"), [NAME]: p.name ?? "", [PROCEDURE]: { purpose: p.purpose ?? "", steps: p.steps ?? [] } } });
  });
  packages.forEach((w, k) => {
    children[`WorkPackage_${k + 1}_${safe(w.name)}`] = w.id;
    data.push({ path: w.id, attributes: { [CLASS]: ifc("IfcWorkPlan"), [NAME]: w.name ?? "", [PACKAGE]: { procedure: w.procedure ?? "", step: w.step ?? "", party: w.party ?? "", status: w.status ?? "Not started", due: w.due ?? "", about: w.about ?? [] } } });
  });
  if (Object.keys(children).length) root.children = children;
  else delete root.children;
  return { ...file, data };
}

/** The project of a project file's text, as the page shows it; `base` is the file's address. */
export const readProject = (text, base) => projectOf(current(JSON.parse(text)), base);

/**
 * A project read again, with what the page added to it in this session: the models and versions
 * that were linked from this computer and are not in the project file.
 */
export function withSession(project, before) {
  const linked = (v) => v.file.startsWith("blob:");
  const known = new Map(before.models.map((m) => [m.id, m]));
  const models = project.models.map((m) => ({ ...m, versions: [...(known.get(m.id)?.versions ?? []).filter(linked), ...m.versions] }));
  return { ...project, models: [...models, ...before.models.filter((m) => !m.path)] };
}

/** The project of a project file, as the page shows it; `base` is the file's address. */
export function projectOf(file, base) {
  const node = (file.data ?? []).find((n) => n.attributes?.[PROJECT]);
  if (!node) throw new Error("not a project file (o3v::project is missing)");
  const project = node.attributes[PROJECT];
  const platform = node.attributes[PLATFORM] ?? {};
  const url = (path) => new URL(path, new URL(base, window.location.href)).pathname;
  const linked = new Map((project.models ?? []).map((m) => [m.path, m]));
  const models = described(node.attributes).map((m) => {
    // (the suite links the newest version, the model is known by its first)
    const source = linked.get(m.path) ?? versionsOf(m).map((v) => linked.get(v.path)).find(Boolean) ?? {};
    const name = m.name ?? m.path.split("/").pop();
    // (two people may have added a version at once: the older of the two says so)
    const letters = versionsOf(m).map((v) => v.version);
    const versions = versionsOf(m).map((v, k) => ({ ...v, version: letters.indexOf(v.version) === k ? v.version : `${v.version}·${k + 1}`, file: url(v.path) }));
    return { id: slug(m.path), path: m.path, name, visible: source.visible, discipline: source.discipline ?? "", party: source.party || "Unknown", versions, links: [], placement: m.placement ?? null, git: m.git ?? platform.git ?? null };
  });
  const id = slug(base.split("/").pop().replace(/\.project\.ifcx$/, ""));
  return { id, file: base, source: file, number: platform.number ?? "", name: platform.name || id, client: platform.client ?? "", location: platform.location ?? "", description: platform.description ?? "", parties: readParties(file), reports: readReports(file), drawings: platform.drawings ?? [], extensions: platform.extensions ?? [], git: platform.git ?? { enabled: false, current: "main", branches: [] }, models, links: (platform.documents ?? []).map((d) => ({ label: d.label, url: url(d.path), path: d.path, party: d.party ?? "", revisions: (d.revisions ?? []).map((r) => ({ ...r, url: url(r.path) })), versions: (d.versions ?? []).map((v) => ({ ...v, url: url(v.path) })), number: d.number ?? "", kind: d.kind ?? "", status: d.status ?? "", elements: d.elements ?? [] })) };
}

// A project with no visibility settings predates saved model ticks.
export function initiallyShown(models) {
  const saved = models.some((m) => typeof m.visible === "boolean");
  return (saved ? models.filter((m) => m.visible === true) : models.slice(0, 1)).map((m) => m.id);
}

/**
 * The projects of a folder: its index names the project files. One that cannot be read does not
 * keep the others back: it is named in `broken`, with the reason.
 */
export async function readProjects(folder) {
  const index = await fetch(`${folder}/index.json`).then((r) => (r.ok ? r.json() : Promise.reject(new Error(`HTTP ${r.status}`))));
  const broken = [];
  const projects = (await Promise.all(index.projects.map(async (name) => {
    try {
      const answer = await fetch(`${folder}/${name}`);
      if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
      return readProject(await answer.text(), `${folder}/${name}`);
    } catch (e) {
      broken.push({ name, reason: String(e.message ?? e) });
      return null;
    }
  }))).filter(Boolean);
  if (index.projects.length === 0) throw new Error("there are no projects");
  return { projects, broken };
}

export { PROJECT, PLATFORM };

/**
 * The patterns the materials of a project show on their surfaces (the joints of brickwork, the
 * boards of a cladding), by the name of the material, as its modelling program has them: the
 * colour of the lines and the grids of parallel lines in metres on the surface. A pattern sized
 * on paper is a drawing's hatch, not one of the model: left out.
 */
export function readSurfacePatterns(file) {
  const all = (file.data ?? []).find((n) => n.attributes?.[PROJECT])?.attributes?.[PLATFORM]?.surfacePatterns ?? {};
  return Object.fromEntries(Object.entries(all).filter(([, p]) => !p.onPaper && p.grids?.length));
}
