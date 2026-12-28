import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { make, read } from "../build.mjs";
import { problems, workplace } from "../workplace.mjs";

const source = readFileSync(fileURLToPath(new URL("../../../index.html", import.meta.url)), "utf8");
// what trunk makes of it with `--public-url ./`
const TRUNK = `<script type="module" nonce="x">
import init, * as bindings from './open-3d-viewer-1a2b.js';
const wasm = await init({ module_or_path: './open-3d-viewer-1a2b_bg.wasm' });
</script>`;
const built = source.replace(/[ \t]*<link data-trunk[\s\S]*?\/>\r?\n/g, "").replace("</head>", `  <link rel="modulepreload" href="./open-3d-viewer-1a2b.js" crossorigin="anonymous">${TRUNK}</head>`);
const BUNDLE = { "logo.svg": null, "open-3d-viewer-1a2b.js": "export default () => {}", "open-3d-viewer-1a2b_bg.wasm": null };

test("the page for a workplace runs in its frame, that of the site does not", () => {
  const { page, files } = workplace(built);
  assert.deepEqual(problems({ "index.html": page, ...files, ...BUNDLE }), []);
  assert.equal(Object.keys(files).length, 2);
  assert.match(files["start-1.js"], /open-3d-viewer-1a2b_bg\.wasm/);
  assert.match(page, /<script type="module" src="\.\/start-1\.js">/);
  const site = problems({ "index.html": built, ...BUNDLE }).join("\n");
  assert.match(site, /a script in the page itself/);
  assert.match(site, /a service worker/);
  assert.match(site, /storage of the browser/);
});

test("what a frame refuses is found", () => {
  const page = (body) => ({ "index.html": body });
  assert.deepEqual(problems({}), ["there is no index.html"]);
  assert.match(problems(page('<script src="/app.js"></script>'))[0], /not relative/);
  assert.match(problems(page('<link href="https://fonts.example.com/a.css">'))[0], /not relative/);
  assert.match(problems(page('<script src="./gone.js"></script>'))[0], /missing/);
  assert.match(problems(page('<button onclick="go()">'))[0], /attribute/);
  assert.match(problems({ ...page(""), "a.js": "window.open(url)" }).join(), /window\.open/);
  assert.match(problems({ ...page(""), "a.js": "import x from 'https://cdn.example.com/x.js'" }).join(), /another site/);
});

test("the sites that may be the environment are named in the page", () => {
  const { page } = workplace(built, ["https://cde.example.com"]);
  assert.match(page, /<meta name="openaec-host-origins" content="https:\/\/cde\.example\.com" \/>/);
  assert.ok(page.indexOf("bridge.js") < page.indexOf("start-1.js"), "before the app");
  assert.throws(() => workplace(built, ["https://*.example.com"]), /origin/);
  assert.throws(() => workplace(built, ["*"]), /origin/);
});

test("a build is made in its own folder", () => {
  const dir = mkdtempSync(join(tmpdir(), "workplace-"));
  try {
    const from = join(dir, "dist");
    mkdirSync(from);
    for (const [name, text] of Object.entries({ ...BUNDLE, "index.html": built, "sw.js": "x", "manifest.webmanifest": "{}" })) writeFileSync(join(from, name), text ?? "");
    const out = join(dir, "out");
    assert.deepEqual(make(from, out, ["https://cde.example.com"]), []);
    assert.deepEqual(make(from, out), [], "again, without them");
    const files = read(out);
    assert.ok(!("sw.js" in files) && !("bridge.js" in files) && "start-2.js" in files);
    writeFileSync(join(dir, "mine.txt"), "x");
    assert.throws(() => make(from, dir), /something else/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
