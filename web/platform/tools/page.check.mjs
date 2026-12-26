// What every sheet and pane keeps to, read from their source: colours of the theme (a colour of
// its own does not go along to the dark and high-contrast themes) and a name on every button that
// shows only a sign. Run with `node tools/page.check.mjs`.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const src = resolve(dirname(fileURLToPath(import.meta.url)), "../src");
const files = readdirSync(src, { recursive: true }).map((f) => join(src, f));
const read = (ending) => files.filter((f) => f.endsWith(ending)).map((f) => ({ name: relative(src, f).replaceAll("\\", "/"), text: readFileSync(f, "utf8").replaceAll("\r\n", "\n") }));
const css = read(".css");
const jsx = read(".jsx");

const defined = new Set([...css, ...jsx].flatMap(({ text }) => [...text.matchAll(/(--[a-z][\w-]*)["']?\s*:/g)].map((m) => m[1])));
const unknown = css.flatMap(({ name, text }) => [...text.matchAll(/var\((--[a-z][\w-]*)\s*\)/g)].filter((m) => !defined.has(m[1])).map((m) => `${name}: ${m[1]}`));
assert.deepEqual([...new Set(unknown)], [], "every colour and size asked of the theme is one it has");

// the sheets of the page, not the Blueprint they are made with; the palette of the light theme and
// the colours the connections have in the models themselves are given as they are
const loose = css.filter(({ name }) => !name.startsWith("blueprint/")).flatMap(({ name, text }) => {
  let rule = "";
  return text.split("\n").flatMap((line, k) => {
    if (line.includes("{")) rule = line;
    return /#[0-9a-f]{3,8}\b/i.test(line.replace(/\/\*.*?\*\//g, "")) && !/data-oa-theme="light"|[.]calc-/.test(rule) ? [`${name}:${k + 1} ${line.trim().slice(0, 80)}`] : [];
  });
});
assert.deepEqual(loose, [], "no colour beside those of the theme");

const nameless = jsx.flatMap(({ name, text }) => text.split("\n").filter((line) => line.includes('className="x"') && !line.includes("aria-label")).map((line) => `${name}: ${line.trim().slice(0, 90)}`));
assert.deepEqual(nameless, [], "a button that shows only a cross says what it does");
console.log("page: ok");
