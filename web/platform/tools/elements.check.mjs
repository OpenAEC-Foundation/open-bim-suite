// The elements of the models, a page at a time: node tools/elements.check.mjs
import assert from "node:assert/strict";
import { elementsFound, elementsShown } from "../src/elements.js";

// a viewer that answers with a thousand at most, whatever is asked
const viewer = (count) => {
  const asked = [];
  const run = async (command, args) => {
    asked.push([command, args]);
    const from = args.offset ?? 0;
    return { elements: Array.from({ length: Math.max(0, Math.min(args.limit, 1000, count - from)) }, (_, k) => ({ id: from + k })) };
  };
  return { asked, run };
};
for (const [count, calls] of [[0, 1], [1, 1], [999, 1], [1000, 2], [3200, 4]]) {
  const { asked, run } = viewer(count);
  const got = await elementsFound(run, { text: "IfcPile" });
  assert.deepEqual([got.length, new Set(got.map((e) => e.id)).size, asked.length], [count, count, calls]);
  assert.ok(asked.every(([command, a]) => command === "find_elements" && a.text === "IfcPile" && a.details && !("shown" in a)));
}
const { asked, run } = viewer(3);
assert.equal((await elementsShown(run)).length, 3);
assert.equal(asked[0][1].shown, true);
assert.deepEqual(await elementsFound(async () => null), []);
console.log("elements ok");
