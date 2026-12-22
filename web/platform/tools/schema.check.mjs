// A project file is read under the name its project had before, and written by today's schema.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { PROJECT, SCHEMA, current, isProjectNode } from "../src/schema.js";

const old = { data: [{ path: "p", attributes: { "openaec::project": { version: 1, models: [] }, "openaec::platform": { name: "Example" } } }, { path: "x", attributes: { "openaec::issue": {} } }], header: { id: "" }, imports: [], schemas: {} };
const now = current(old);
assert.deepEqual(now.data[0].attributes, { [PROJECT]: { version: 1, models: [] }, "openaec::platform": { name: "Example" } });
assert.equal(now.data[1], old.data[1]);
assert.deepEqual(now.imports, [{ uri: SCHEMA }]);
assert.deepEqual(Object.keys(now), ["header", "imports", "schemas", "data"], "the release stands before the nodes");
assert.deepEqual(current(now), now, "a file of today stays as it is");
assert.deepEqual(current({ ...old, imports: [{ uri: "./base.ifcx" }] }).imports, [{ uri: "./base.ifcx" }]);
assert.ok(old.data.concat(now.data).filter(isProjectNode).length === 2);
// one release for the whole suite
const suite = readFileSync(new URL("../../../crates/bim-library/src/schema.rs", import.meta.url), "utf8");
assert.ok(SCHEMA.includes(`/v${/RELEASE: &str = "([^"]+)"/.exec(suite)[1]}/`));
console.log("schema: ok");
