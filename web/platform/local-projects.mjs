// Makes projects of the platform from folders on this computer, for trying the page with one's
// own project: every folder given is a project, every model or point cloud file in it (.ifc,
// .ifcx, .rvt, .e57, .laz, ...) a model with one version (its date the file's), every other
// document (.pdf, .bcfzip) a file of the project. The files are copied into public/projects/,
// and each project is written there as a project file of the suite (<name>.project.ifcx, see
// src/project.js), with an index.json that names them. The page reads public/projects/ before
// its own samples. None of it is kept in the repository.
//
//   node local-projects.mjs "<project folder>" ["<more files or folders of the same project>" ...] [-- "<next project folder>" ...]
import { PROJECT, current } from "./src/schema.js";
import { copyFileSync, mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { randomUUID } from "node:crypto";

const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "public", "projects");
// what the viewer opens as a model or a point cloud, and the largest file a page can take in
const MODELS = [".ifc", ".ifcx", ".ifczip", ".rvt", ".skp", ".e57", ".las", ".laz", ".ply"];
const LIMIT = 1.5e9;
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const day = (file) => statSync(file).mtime.toISOString().slice(0, 10);
const files = (path) => (statSync(path).isDirectory() ? readdirSync(path).map((n) => join(path, n)).filter((f) => statSync(f).isFile()) : [path]);

// the arguments, a project per run between "--"
const runs = [[]];
for (const arg of process.argv.slice(2)) {
  if (arg === "--") runs.push([]);
  else runs.at(-1).push(arg);
}

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const names = [];
for (const run of runs.filter((r) => r.length > 0)) {
  const title = basename(run[0]);
  const id = slug(title);
  const linked = [];
  const described = [];
  const documents = [];
  for (const file of run.flatMap(files).sort()) {
    const ext = extname(file).toLowerCase();
    const label = basename(file, extname(file));
    const model = MODELS.includes(ext);
    if (!model && ext !== ".pdf" && ext !== ".bcfzip") continue;
    // a file the browser cannot hold is left out, and said
    if (model && statSync(file).size > LIMIT) {
      console.log(`  left out, over ${LIMIT / 1e9} GB: ${basename(file)}`);
      continue;
    }
    const path = `${id}/${slug(label)}${ext}`;
    mkdirSync(dirname(join(out, path)), { recursive: true });
    copyFileSync(file, join(out, path));
    if (model) {
      const megabytes = (statSync(file).size / 1e6).toFixed(1).replace(".", ",");
      linked.push({ path, visible: true, discipline: `${ext.slice(1).toUpperCase()} · ${megabytes} MB` });
      described.push({ path, name: label, versions: [{ version: "A", date: day(file), status: "Draft", path, note: basename(file) }] });
    } else {
      documents.push({ label: `${label} (${ext.slice(1)})`, path });
    }
  }
  const project = current({
    data: [{
      path: randomUUID(),
      attributes: {
        [PROJECT]: { version: 1, models: linked },
        "openaec::platform": { version: 1, number: title.match(/^\d+/)?.[0] ?? "", name: title.replace(/^\d+\s*/, "") || title, models: described, documents },
      },
    }],
    header: { id: "", ifcxVersion: "ifcx_alpha", dataVersion: "1.0.0", author: "Open BIM Platform", timestamp: new Date().toISOString() },
  });
  writeFileSync(join(out, `${id}.project.ifcx`), JSON.stringify(project, null, 2));
  names.push(`${id}.project.ifcx`);
  console.log(`${title}: ${linked.length} models, ${documents.length} documents`);
}
writeFileSync(join(out, "index.json"), JSON.stringify({ projects: names }, null, 2));
