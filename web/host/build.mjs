// Builds the web app for a workplace: `node web/host/build.mjs` (docs/host.md).
//   --out DIR            where it goes (target/workplace)
//   --host-origin URL    a site of another address that may be its environment; may be given more often
//   --from DIR           a `trunk build --public-url ./` that is there already, instead of building
//   --check DIR          only looks whether a build can run in the frame
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { problems, workplace } from "./workplace.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../..");

export function read(folder) {
  const files = {};
  const walk = (at) => {
    for (const name of readdirSync(at)) {
      const path = join(at, name);
      if (statSync(path).isDirectory()) walk(path);
      else files[relative(folder, path).replaceAll("\\", "/")] = /\.(html|m?js)$/.test(name) ? readFileSync(path, "utf8") : null;
    }
  };
  walk(folder);
  return files;
}

// Turns the build of trunk in `from` into one for a workplace in `out`.
export function make(from, out, hosts = []) {
  if (!existsSync(join(from, "index.html"))) throw new Error(`No web build in ${from}`);
  // (only a folder this script made is emptied)
  if (existsSync(out) && readdirSync(out).length && !existsSync(join(out, "workplace.json"))) throw new Error(`${out} holds something else`);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  cpSync(from, out, { recursive: true });
  for (const name of ["sw.js", "manifest.webmanifest"]) rmSync(join(out, name), { force: true });
  const { page, files } = workplace(readFileSync(join(from, "index.html"), "utf8"), hosts);
  writeFileSync(join(out, "index.html"), page);
  for (const [name, text] of Object.entries(files)) writeFileSync(join(out, name), text);
  if (hosts.length) cpSync(join(here, "bridge.js"), join(out, "bridge.js"));
  writeFileSync(join(out, "workplace.json"), `${JSON.stringify({ hosts })}\n`);
  return problems(read(out));
}

function main(args) {
  const all = (name) => args.flatMap((a, i) => (a === name ? [args[i + 1]] : []));
  const [check] = all("--check");
  const out = resolve(all("--out")[0] ?? join(root, "target/workplace"));
  let from = all("--from")[0];
  let found;
  if (check) {
    found = problems(read(resolve(check)));
  } else {
    if (!from) {
      from = join(root, "target/workplace-trunk");
      const built = spawnSync("trunk", ["build", "--release", "--locked", "--public-url", "./", "--dist", from], { cwd: root, stdio: "inherit" });
      if (built.status !== 0) process.exit(built.status ?? 1);
    }
    found = make(resolve(from), out, all("--host-origin"));
  }
  for (const one of found) console.error(one);
  if (found.length) process.exit(1);
  console.log(check ? `${check}: runs in the frame of a workplace` : `Written to ${out}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
