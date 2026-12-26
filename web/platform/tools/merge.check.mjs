// Two changes to one project file: both are kept, and what both changed is named.
import assert from "node:assert/strict";
import { conflictText, mergeProject, mergeValue, same } from "../src/merge.js";
import { readReports, withDetails, withDocument, withPlatform, withReports } from "../src/project.js";

const base = {
  header: { id: "" },
  imports: [],
  schemas: {},
  data: [{
    path: "p",
    attributes: {
      "o3v::project": { version: 1, models: [] },
      "openaec::platform": { number: "1", name: "Example", extensions: ["fm"], documents: [{ label: "A", path: "x/a.pdf", party: "" }, { label: "B", path: "x/b.pdf", party: "" }], planning4d: { tasks: [{ no: "1", name: "Piles" }, { no: "2", name: "Floor" }] } },
    },
  }],
};
const report = (id, title) => ({ id, title, kind: "Other", program: "", status: "Draft", date: "", path: "", elements: [] });
const platform = (file) => file.data[0].attributes["openaec::platform"];

assert.ok(same({ a: 1, b: [{ c: undefined }] }, { b: [{}], a: 1 }));
assert.ok(!same([1, 2], [2, 1]));
assert.ok(!same({}, []));

// what one pane saved is not lost to another that started from the same file
{
  const mine = withDocument(base, "x/a.pdf", { party: "Architect" });
  const theirs = withPlatform(withDocument(base, "x/b.pdf", { party: "Contractor" }), { estimate: { lines: [1] } });
  const { file, conflicts } = mergeProject(base, mine, theirs);
  assert.deepEqual(platform(file).documents.map((d) => d.party), ["Architect", "Contractor"]);
  assert.deepEqual(platform(file).estimate, { lines: [1] });
  assert.deepEqual(conflicts, []);
}
// a document each: both are there, the ones that were there first
{
  const add = (path) => withPlatform(base, { documents: [...platform(base).documents, { label: path, path, party: "" }] });
  const { file } = mergeProject(base, add("x/mine.pdf"), add("x/theirs.pdf"));
  assert.deepEqual(platform(file).documents.map((d) => d.path), ["x/a.pdf", "x/b.pdf", "x/theirs.pdf", "x/mine.pdf"]);
}
// a report each: both nodes stay, and both hang under the project though their names are one
{
  const { file, conflicts } = mergeProject(base, withReports(base, [report("r1", "Piles")]), withReports(base, [report("r2", "Piles")]));
  assert.deepEqual(readReports(file).map((r) => r.id).sort(), ["r1", "r2"]);
  assert.deepEqual(Object.values(file.data[0].children).sort(), ["r1", "r2"]);
  assert.deepEqual(conflicts, []);
}
// taken away here, left alone there: gone, also from under the project
{
  const two = withReports(base, [report("r1", "One"), report("r2", "Two")]);
  const [less, other] = [withReports(two, [report("r2", "Two")]), withPlatform(two, { number: "2" })];
  for (const [mine, theirs] of [[less, other], [other, less]]) {
    const { file } = mergeProject(two, mine, theirs);
    assert.deepEqual(readReports(file).map((r) => r.id), ["r2"]);
    assert.deepEqual(Object.values(file.data[0].children), ["r2"]);
    assert.equal(platform(file).number, "2");
  }
}
// taken away on one side and changed on the other: it stays, under the project too, and is named
{
  const one = withReports(base, [report("r1", "One")]);
  const changed = withReports(one, [{ ...report("r1", "One"), status: "Final" }]);
  for (const [mine, theirs] of [[withReports(one, []), changed], [changed, withReports(one, [])]]) {
    const { file, conflicts } = mergeProject(one, mine, theirs);
    assert.equal(readReports(file)[0].status, "Final");
    assert.deepEqual(Object.values(file.data[0].children), ["r1"]);
    assert.equal(conflicts.length, 1);
    assert.match(conflictText(conflicts, file), /^One \((yours|theirs) kept\)$/);
  }
}
// both changed the same field: this page's stands, and it says which field
{
  const { file, conflicts } = mergeProject(base, withDetails(base, { number: "1", name: "Mine" }), withDetails(base, { number: "1", name: "Theirs", client: "C" }));
  assert.equal(platform(file).name, "Mine");
  assert.equal(platform(file).client, "C");
  assert.equal(conflictText(conflicts, file), "name (yours kept)");
}
// an extension each; the order of a list one side changed is the order it gets
{
  const { file } = mergeProject(base, withPlatform(base, { extensions: ["fm", "gis"] }), withPlatform(base, { extensions: ["takeoff"] }));
  assert.deepEqual(platform(file).extensions, ["takeoff", "gis"]);
  const turned = { planning4d: { tasks: [{ no: "2", name: "Floor" }, { no: "1", name: "Piles" }] } };
  const renamed = { planning4d: { tasks: [{ no: "1", name: "Bored piles" }, { no: "2", name: "Floor" }] } };
  const both = mergeProject(base, withPlatform(base, turned), withPlatform(base, renamed)).file;
  assert.deepEqual(platform(both).planning4d.tasks, [{ no: "2", name: "Floor" }, { no: "1", name: "Bored piles" }]);
}
// a node told of twice stays told of twice
{
  const twice = { ...base, data: [...base.data, { path: "e", attributes: { a: 1 } }, { path: "e", attributes: { b: 1 } }] };
  const mine = { ...twice, data: twice.data.map((n) => (n.attributes.b ? { path: "e", attributes: { b: 2 } } : n)) };
  const { file } = mergeProject(twice, mine, withPlatform(twice, { number: "9" }));
  assert.deepEqual(file.data.slice(1), [{ path: "e", attributes: { a: 1 } }, { path: "e", attributes: { b: 2 } }]);
}
// nothing changed here: the file of the other as it is
assert.equal(mergeProject(base, structuredClone(base), withPlatform(base, { number: "3" })).conflicts.length, 0);
assert.deepEqual(mergeValue([{ id: 1, a: 1 }], [{ id: 1, a: 2 }], [{ id: 1, a: 1 }, { id: 2, a: 3 }]), [{ id: 1, a: 2 }, { id: 2, a: 3 }]);
console.log("merge: ok");
