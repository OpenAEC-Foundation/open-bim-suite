// What the page reads before it can show anything: the modules main.jsx reaches by plain imports.
// The pages under the other tabs, the extensions and the readers of PDFs and mails are not among
// them: each is read when it is opened. Run with `node tools/start.check.mjs`.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const src = resolve(dirname(fileURLToPath(import.meta.url)), "../src");
const seen = new Set();
const packages = new Set();
const walk = (file) => {
  if (seen.has(file)) return;
  seen.add(file);
  if (!/[.]jsx?$/.test(file)) return;
  // `import x from "y"`, `import "y"`, `export ... from "y"`; not `import("y")`
  for (const [, from] of readFileSync(file, "utf8").matchAll(/^(?:import|export)\s(?:[^"';]*?\sfrom\s+)?["']([^"']+)["']/gm)) {
    if (!from.startsWith(".")) packages.add(from);
    else {
      const found = ["", ".jsx", ".js", ".tsx", ".ts"].map((end) => resolve(dirname(file), from.replace(/[?].*$/, "")) + end).find((f) => existsSync(f));
      assert.ok(found, `${from} of ${relative(src, file)} is there`);
      walk(found);
    }
  }
};
walk(join(src, "main.jsx"));
const read = [...seen].map((f) => relative(src, f).replaceAll("\\", "/"));

for (const page of ["App.jsx", "ProjectTree.jsx", "viewer.js", "keeper.js"]) assert.ok(read.includes(page), `${page} is read at the start`);
const later = ["Admin", "Analysis", "Checking", "Communication", "Ifcx", "PdfStudio", "Procedures", "ProjectInfo", "Reports", "Schedules"];
for (const page of later) assert.ok(!read.includes(`${page}.jsx`), `${page} is read when it is opened, not at the start`);
assert.deepEqual(read.filter((f) => f.startsWith("extensions/") && !f.endsWith(".css")), [], "an extension is read when a project uses it");
assert.deepEqual([...packages].filter((p) => !/^react/.test(p)), [], "the readers of PDFs and mails are read when there is one to read");
console.log(`start: ok (${read.filter((f) => /[.]jsx?$/.test(f)).length} modules before the page shows)`);
