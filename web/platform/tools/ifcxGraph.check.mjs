import assert from "node:assert/strict";
import { indexGraph } from "../src/ifcxGraph.js";

const models = ["a.ifcx", "b.ifcx", "c.ifc"].map((path) => ({ path, party: "A" }));
const file = { data: [
  { path: "root", children: { floor: "level" }, attributes: { "openaec::project": { models } } },
  { path: "level", attributes: { "bsi::ifc::class": { code: "IfcBuildingStorey" } } },
  { path: "level", attributes: { "bsi::ifc::prop::Name": "Ground" }, inherits: { material: "wood" } },
  { path: "wood" },
  { path: "a", children: { b: "b" } },
  { path: "b", children: { a: "a" } },
] };
const graph = indexGraph(file, models);
assert.deepEqual(graph.roots.map((n) => n.id), ["root", "wood", "a"]);
assert.equal(graph.nodes.size, 8);
assert.equal(graph.count, 7);
assert.deepEqual(graph.nodes.get("root").out.filter((e) => e.kind === "model").map((e) => e.node.model), models);
const level = graph.nodes.get("level");
assert.equal(level.rows.length, 2);
assert.equal(level.type, "IfcBuildingStorey");
assert.equal(level.name, "Ground");
assert.equal(level.incoming[0].node.id, "root");
assert.equal(graph.nodes.get("wood").incoming[0].node, level);
assert.doesNotThrow(() => JSON.stringify(file));
