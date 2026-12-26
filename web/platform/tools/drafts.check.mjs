// What is typed on a sheet is undone step by step, and stays when the project file changes.
import assert from "node:assert/strict";
import { edited, fieldOf, isChanged, newDraft, rebased, redone, sent, undone } from "../src/drafts.js";
import { newHistory } from "../src/history.js";

const saved = [{ id: "a", title: "One" }, { id: "b", title: "Two" }];
const titled = (list, id, title) => list.map((x) => (x.id === id ? { ...x, title } : x));

assert.equal(fieldOf(saved, titled(saved, "a", "On")), "/0/title");
assert.equal(fieldOf(saved, saved.slice(1)), null);

// typing without a pause is one step; another field, a pause or a removal is the next one
let d = newDraft(saved);
assert.ok(!isChanged(d));
for (const [k, title] of ["O", "On", "One more"].entries()) d = edited(d, titled(d.value, "a", title), k * 200);
assert.equal(d.past.length, 1);
d = edited(d, titled(d.value, "a", "One more time"), 5000);
assert.equal(d.past.length, 2);
d = edited(d, d.value.filter((x) => x.id !== "b"), 5100);
assert.equal(d.past.length, 3);
d = undone(d);
assert.deepEqual(d.value.map((x) => x.title), ["One more time", "Two"], "what was removed is back");
assert.deepEqual(redone(d).value.map((x) => x.title), ["One more time"]);
d = undone(undone(d));
assert.deepEqual(d.value, saved);
assert.ok(!isChanged(d));
assert.equal(undone(d), d, "nothing left to undo");

// the project file changes under the draft: what was typed stays, on what is new
d = edited(newDraft(saved), titled(saved, "a", "Mine"), 0);
d = rebased(d, [...titled(saved, "b", "Theirs"), { id: "c", title: "New" }]);
assert.deepEqual(d.value.map((x) => x.title), ["Mine", "Theirs", "New"]);
assert.ok(isChanged(d));
assert.deepEqual(undone(d).value.map((x) => x.title), ["One", "Theirs", "New"], "the step back leaves the other change");

// saved: nothing is left to save, also when the project file writes a field a little otherwise
d = edited(newDraft(saved), titled(saved, "a", "Kept"), 0);
d = rebased(sent(d), titled(saved, "a", "Kept").map((x) => ({ ...x, status: "Draft" })));
assert.ok(!isChanged(d));
assert.equal(d.value[0].status, "Draft");
assert.equal(undone(d).value[0].title, "One", "a saved change can still be taken back");
// typed on while it was being saved: that is still to be saved
d = edited(newDraft(saved), titled(saved, "a", "First"), 0);
d = edited(sent(d), titled(d.value, "a", "Second"), 9000);
d = rebased(d, titled(saved, "a", "First"));
assert.equal(d.value[0].title, "Second");
assert.ok(isChanged(d));

// the steps of the page
{
  const done = [];
  const history = newHistory(2);
  for (const n of [1, 2, 3]) history.did(`step ${n}`, () => done.push(-n), () => done.push(n));
  assert.deepEqual(history.next(), { undo: "step 3", redo: null });
  assert.equal(await history.undo(), "step 3");
  assert.equal(await history.undo(), "step 2");
  assert.equal(await history.undo(), null, "the oldest are let go");
  assert.equal(await history.redo(), "step 2");
  history.did("other", () => {}, () => {});
  assert.deepEqual(history.next(), { undo: "other", redo: null });
  assert.deepEqual(done, [-3, -2, 2]);
}
console.log("drafts: ok");
