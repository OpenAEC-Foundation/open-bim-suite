// Run with node tools/models.check.mjs
import assert from "node:assert/strict";
import { initiallyShown, readProject, readProjects, withModelGit, withPlacement, withModel, withSession, PROJECT, PLATFORM } from "../src/project.js";
import { openLink, showLink, shownLinks, listLayers, groupLayers } from "../src/viewer.js";

globalThis.window = { location: { href: "http://localhost/" } };
const models = [{ path: "a.ifcx", visible: true }, { path: "b.ifcx", visible: false }, { path: "c.ifcx", visible: true }];
const attributes = { [PROJECT]: { models }, [PLATFORM]: { models: [...models].reverse().map(({ path }) => ({ path })) } };
const p = readProject(JSON.stringify({ data: [{ attributes }] }), "/sample.project.ifcx");
assert.deepEqual(initiallyShown(p.models), [p.models[0].id, p.models[2].id]);
assert.deepEqual(initiallyShown([{ id: "a", visible: false }]), []);
assert.deepEqual(initiallyShown([{ id: "a" }, { id: "b" }]), ["a"]);
assert.deepEqual(initiallyShown([]), []);

// Model overrides survive saves without changing another model or the legacy project default.
const legacy = { enabled: true, current: "main", branches: [{ name: "main" }] };
const own = { enabled: false, current: "east", branches: [...legacy.branches, { name: "east", from: "main" }] };
const parse = (file) => readProject(JSON.stringify(file), "/sample.project.ifcx");
for (const described of [attributes[PLATFORM].models, undefined]) {
  const file = { data: [{ attributes: { [PROJECT]: { models }, [PLATFORM]: { git: legacy, models: described } } }] };
  const changed = withModelGit(file, "b.ifcx", own);
  const updated = parse(withPlacement(changed, "b.ifcx", { x: 2 }));
  assert.deepEqual(updated.models.find((m) => m.path === "b.ifcx").git, own);
  assert.deepEqual(updated.models.find((m) => m.path === "a.ifcx").git, legacy);
  assert.deepEqual(updated.git, legacy);
  assert.deepEqual(parse(file).models.find((m) => m.path === "b.ifcx").git, legacy);
  const relinked = parse(withModel(changed, "b.ifcx", "B", "Structure", "Supplier", ""));
  assert.deepEqual(relinked.models.find((m) => m.path === "b.ifcx").git, own);
}

// a project read again keeps what was linked in the page itself, and takes the rest from the file
const before = { ...p, models: [...p.models.map((m) => (m.path === "a.ifcx" ? { ...m, versions: [{ version: "B", file: "blob:1" }, ...m.versions] } : m)), { id: "new-1", name: "mine.ifc", versions: [{ version: "A", file: "blob:2" }] }] };
const again = withSession({ ...p, models: p.models.filter((m) => m.path !== "b.ifcx") }, before);
assert.deepEqual(again.models.map((m) => [m.name, m.versions.map((v) => v.file)]), [["c.ifcx", ["/c.ifcx"]], ["a.ifcx", ["blob:1", "/a.ifcx"]], ["mine.ifc", ["blob:2"]]]);

// one project file that cannot be read does not keep the others back
const answers = { "/projects/index.json": { projects: ["a.project.ifcx", "b.project.ifcx", "c.project.ifcx"] }, "/projects/a.project.ifcx": { data: [{ attributes }] }, "/projects/b.project.ifcx": { data: [] } };
globalThis.fetch = async (url) => (answers[url] ? Response.json(answers[url]) : new Response("", { status: 404 }));
const list = await readProjects("/projects");
assert.deepEqual([list.projects.map((x) => x.id), list.broken.map((b) => b.name).sort()], [["a"], ["b.project.ifcx", "c.project.ifcx"]]);
answers["/projects/index.json"] = { projects: [] };
await assert.rejects(readProjects("/projects"), /no projects/);

const opened = [];
let loading = false;
const link = {
  async run(cmd, args) {
    if (cmd === "open_urls") {
      assert.equal(args.add, opened.length > 0);
      if (args.urls[0] === "missing") throw new Error("HTTP 404");
      if (args.urls[0] === "invalid") return;
      opened.push(args.urls[0]);
      loading = true;
    } else if (cmd === "get_state") {
      if (loading) {
        loading = false;
        return { status: "loading" };
      }
      return opened.length ? { status: "loaded" } : { status: "error", message: "Invalid file" };
    } else if (cmd === "list_models") {
      return { models: opened.map((file, index) => ({ index, file })) };
    } else throw new Error(cmd);
  },
};
await assert.rejects(openLink(link, "invalid", 0), /Invalid file/);
await openLink(link, "a.ifcx", 0);
await assert.rejects(openLink(link, "missing", 1), /404/);
await openLink(link, "b.ifcx", 1);
assert.deepEqual(opened, ["a.ifcx", "b.ifcx"]);

// A single project link may own multiple entries. Later links keep their indices.
const scene = [];
const grouped = {
  async run(cmd, args) {
    if (cmd === "open_urls") {
      const file = args.urls[0];
      for (const name of file === "parts" ? [file, "geometry"] : [file]) {
        scene.push({ index: scene.length, file: name, visible: true });
      }
    } else if (cmd === "set_model_visibility") {
      scene[args.model].visible = args.visible;
    } else if (cmd === "get_state") return { status: "loaded" };
    return { models: scene };
  },
};
const owners = [];
for (const id of ["parts", "context"]) {
  for (const index of await openLink(grouped, id, owners.length)) owners[index] = id;
}
assert.deepEqual(owners, ["parts", "parts", "context"]);
await showLink(grouped, owners, "parts", false);
assert.deepEqual(scene.map((m) => m.visible), [false, false, true]);
assert.deepEqual(shownLinks(owners, scene), ["context"]);
await showLink(grouped, owners, "context", false);
assert.deepEqual(shownLinks(owners, scene), []);
await showLink(grouped, owners, "parts", true);
assert.deepEqual(scene.map((m) => m.visible), [true, true, false]);

// A federated scene can span multiple pages with identically named entries.
const rows = Array.from({ length: 415 }, (_, index) => ({ index, name: "Roof", visible: index !== 200 }));
const pages = [];
const allLayers = await listLayers({
  async run(cmd, { offset, limit }) {
    assert.equal(cmd, "list_layers");
    pages.push(offset);
    const layers = rows.slice(offset, offset + Math.min(limit, 200));
    return { layers, truncated: offset + layers.length < rows.length };
  },
});
assert.deepEqual(pages, [0, 200, 400]);
assert.deepEqual(allLayers, rows);
const groups = groupLayers([
  { file: "a.ifc", index: 0, visible: true, first_layer: 0, layers: 201 },
  { file: "b.ifc", index: 1, visible: false, first_layer: 201, layers: 199 },
  { file: "a.ifc", index: 2, visible: true, first_layer: 400, layers: 15 },
], allLayers);
assert.deepEqual(groups.map(({ model }) => model.index), [0, 2]);
assert.deepEqual(groups[0].items, rows.slice(0, 201));
assert.deepEqual(groups[1].items, rows.slice(400));
await assert.rejects(listLayers({ run: async () => ({ layers: [], truncated: true }) }), /Incomplete/);
