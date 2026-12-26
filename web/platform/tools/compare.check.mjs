// Two versions of a model side by side: node tools/compare.check.mjs
import assert from "node:assert/strict";
import { apart, compared, sideBySide } from "../src/compare.js";

const element = (id, GlobalId, props = {}, box = [0, 0, 0, 1, 1, 1]) => ({ id, props: { GlobalId, Name: "Wall", IfcType: "IfcWall", ExpressId: String(id), ...props }, box });
const before = [element(1, "same"), element(2, "gone"), element(3, "moved"), element(4, "said", { Material: "C20/25" }), element(5, "")];
const after = [
  element(11, "same", { SourceModel: "b.ifc", Party: "Architect" }, [0.0004, 0, 0, 1, 1, 1]),
  element(13, "moved", {}, [0.01, 0, 0, 1.01, 1, 1]),
  element(14, "said", { Material: "C30/37", Fire: "60" }),
  element(16, "new"),
];
const d = compared(before, after);
assert.deepEqual([d.added.map((e) => e.id), d.removed.map((e) => e.id), d.same, d.unmatched], [[16], [2], 1, 1]);
assert.deepEqual(d.changed.map((e) => [e.id, e.what]), [[13, ["Place or size"]], [14, ["Material", "Fire"]]]);

// in a viewer with a third model, and with more elements than one answer holds
const asJson = (e, file) => ({ id: e.id, properties: { ...e.props, SourceModel: file }, bounds: { min: e.box.slice(0, 3), max: e.box.slice(3) } });
const many = Array.from({ length: 1500 }, (_, k) => element(100 + k, `m${k}`));
const all = [...many.map((e) => asJson(e, "other.ifc")), ...before.map((e) => asJson(e, "a.ifc")), ...after.map((e) => asJson(e, "a (2).ifc"))];
const viewer = (files) => {
  const calls = [];
  const run = async (cmd, args = {}) => {
    calls.push([cmd, args]);
    if (cmd === "list_models") return { models: files.map((file, index) => ({ index, file })) };
    if (cmd === "find_elements") return { truncated: args.offset + args.limit < all.length, elements: all.slice(args.offset, args.offset + args.limit) };
    // one element cannot be hidden: the viewer names it
    if (cmd === "hide_elements" && args.ids.includes(3)) throw new Error("3 is a structural section: only nodes can be hidden");
    return {};
  };
  return { run, calls };
};
const v = viewer(["other.ifc", "a (2).ifc", "a.ifc"]);
const shown = await sideBySide(v.run, 2, 1);
assert.deepEqual([shown.added.length, shown.removed.length, shown.changed.length], [1, 1, 2]);
assert.deepEqual(v.calls.filter(([c]) => c === "hide_elements").at(-1)[1].ids, [1, 4, 5], "of the older version only what is gone still shows");
const paint = v.calls.find(([c, args]) => c === "color_elements" && args.colors)[1];
assert.deepEqual([paint.colors.map((c) => c.ids), paint.ghost.keep], [[[16], [2], [13, 14]], [16, 2, 13, 14]]);
await apart(v.run);
assert.deepEqual(v.calls.slice(-2).map(([c]) => c), ["color_elements", "show_all_elements"]);

// two files of one name cannot be told apart, and that is said
await assert.rejects(sideBySide(viewer(["a.ifc", "a.ifc"]).run, 0, 1), /cannot be told apart/);
await assert.rejects(sideBySide(viewer(["other2.ifc", "x.ifc"]).run, 0, 1), /no GlobalId/);
console.log("compare: ok");
