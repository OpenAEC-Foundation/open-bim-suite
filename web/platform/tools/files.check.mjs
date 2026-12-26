// The files the page puts in the folder of a project: node tools/files.check.mjs
import assert from "node:assert/strict";
import { fileName, folderOf, freeName, opensInPdfStudio, pickedFile, putFile } from "../src/files.js";

const project = { file: "/projects/School%20North.project.ifcx" };
assert.equal(folderOf(project), "/projects/School%20North");
const kept = new Map([["/projects/School%20North/model.ifc", "theirs"], ["/projects/School%20North/model%20(2).ifc", "theirs"]]);
const asked = [];
const server = (refuse) => async (url, { method, body, headers }) => {
  asked.push([method, url, headers?.Accept]);
  if (method === "HEAD") return new Response(null, { status: kept.has(url) ? 200 : 404 });
  if (refuse) return Response.json({ error_code: "too_large", melding: "The file is too large.", remedie: "Split the model." }, { status: 413 });
  kept.set(url, body);
  return new Response(null, { status: 204 });
};

// a file that is there is not written over: the new one gets a name of its own
const put = await putFile(project, "model.ifc", "mine", { ask: server() });
assert.deepEqual(put, { path: "School North/model (3).ifc", url: "/projects/School%20North/model%20(3).ifc", name: "model (3).ifc" });
assert.equal(kept.get("/projects/School%20North/model.ifc"), "theirs");
// (a server that gives its page for what it does not know is not asked for a page)
assert.ok(asked.filter(([method]) => method === "HEAD").every(([, , accept]) => accept === "application/octet-stream"));
// unless that is what is asked
assert.equal((await putFile(project, "model.ifc", "mine", { replace: true, ask: server() })).path, "School North/model.ifc");
assert.equal(kept.get("/projects/School%20North/model.ifc"), "mine");
// what the server says of a refusal is what the user reads
await assert.rejects(putFile(project, "big.ifc", "", { ask: server(true) }), /too large.*Split the model/);
// a server that says yes to every name does not keep the page asking
await assert.rejects(putFile(project, "a.ifc", "", { ask: async () => new Response(null, { status: 200 }) }), /too many files/);

assert.equal(fileName('a/b:c*d?"e".ifc'), "a_b_c_d_e_.ifc");
assert.equal(fileName("50% #2.ifc"), "50_ _2.ifc", "a name the page can follow as an address");
assert.equal(freeName("View", ["View 1", "View 3"]), "View 2");
assert.ok(opensInPdfStudio("/projects/a/b.pdf") && !opensInPdfStudio("https://example.org/projects/b.pdf"));
// the same file can be chosen again
const field = { files: ["f"], value: "C:\\f" };
let taken;
pickedFile({ target: field }, (file) => (taken = file));
assert.deepEqual([taken, field.value], ["f", ""]);
console.log("files: ok");
