// Makes the projects of the page from folders on this computer, for trying the platform with
// one's own project: every folder given is a project, every model file in it (.ifc, .ifcx) a
// model with one version (its date the file's), every other document (.pdf, .bcfzip) a link of
// the project. The files are copied into public/models/ and public/docs/, and the list is
// written to public/projects.local.json, which the page reads before projects.json. None of it
// is kept in the repository.
//
//   node local-projects.mjs "<project folder>" ["<more files or folders of the same project>" ...] [-- "<next project folder>" ...]
import { copyFileSync, mkdirSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { basename, dirname, extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const day = (file) => statSync(file).mtime.toISOString().slice(0, 10);
const files = (path) => (statSync(path).isDirectory() ? readdirSync(path).map((n) => join(path, n)).filter((f) => statSync(f).isFile()) : [path]);

// the arguments, a project per run between "--"
const runs = [[]];
for (const arg of process.argv.slice(2)) {
  if (arg === "--") runs.push([]);
  else runs.at(-1).push(arg);
}

const projects = [];
for (const run of runs.filter((r) => r.length > 0)) {
  const title = basename(run[0]);
  const id = slug(title);
  const number = title.match(/^\d+/)?.[0] ?? "";
  const name = title.replace(/^\d+\s*/, "") || title;
  const models = [];
  const links = [];
  for (const file of run.flatMap(files)) {
    const ext = extname(file).toLowerCase();
    const label = basename(file, extname(file));
    if (ext === ".ifc" || ext === ".ifcx") {
      const served = `models/${id}/${slug(label)}${ext}`;
      mkdirSync(dirname(join(here, "public", served)), { recursive: true });
      copyFileSync(file, join(here, "public", served));
      const megabytes = (statSync(file).size / 1e6).toFixed(1).replace(".", ",");
      models.push({ id: slug(label), name: label, discipline: `${ext.slice(1).toUpperCase()} · ${megabytes} MB`, versions: [{ version: "A", date: day(file), status: "Concept", file: `/${served}`, note: basename(file) }], links: [] });
    } else if (ext === ".pdf" || ext === ".bcfzip") {
      const served = `docs/${id}/${slug(label)}${ext}`;
      mkdirSync(dirname(join(here, "public", served)), { recursive: true });
      copyFileSync(file, join(here, "public", served));
      links.push({ label: `${label} (${ext.slice(1)})`, url: `/${served}` });
    }
  }
  models.sort((a, b) => a.name.localeCompare(b.name));
  projects.push({ id, number, name, client: "", models, links });
  console.log(`${title}: ${models.length} models, ${links.length} documents`);
}
writeFileSync(join(here, "public", "projects.local.json"), JSON.stringify({ projects }, null, 2));
