// The check of the 2D views in the project file: node tools/drawings2d.check.mjs
import { readDrawingNodes, sameNodes, withDrawingNodes } from "../src/drawings2d.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
const file = { data: [{ path: "/p", attributes: { "openaec::project": {} }, children: { Model: "/m" } }, { path: "/issues/1", attributes: { "openaec::issue": {} } }] };
const nodes = [{ path: "a", attributes: { "o3v::view::plan": { name: "Ground", dimensions: [[[0, 0], [2, 0]]] } } }, { path: "r", children: { "plan 1": "a" }, attributes: { "o3v::drawings": { version: 1 } } }];
const kept = withDrawingNodes(file, nodes);
same(readDrawingNodes(kept), nodes, "read back");
same(kept.data[0].children, { Model: "/m", Drawings: "r" }, "hung under the project");
same(kept.data.length, 4, "beside the other nodes");
const again = withDrawingNodes(kept, [nodes[1]]);
same([readDrawingNodes(again).length, again.data.length], [1, 3], "in the place of those it had");
same(withDrawingNodes(kept, []).data, file.data, "none left");
same([sameNodes(nodes, [{ attributes: { "o3v::view::plan": { dimensions: [[[0, 0], [2, 0]]], name: "Ground" } }, path: "a" }, nodes[1]]), sameNodes(nodes, [nodes[0]])], [true, false], "the same whatever the order of keys");
console.log("drawings2d ok");
