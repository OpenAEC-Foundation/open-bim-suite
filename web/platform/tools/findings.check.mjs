// What checks and BCF files bring into the remarks, and what the server is asked:
// node tools/findings.check.mjs
import assert from "node:assert/strict";
import { readZip, writeBcf } from "../src/bcf.js";
import { ofCheck, ofClashes } from "../src/findings.js";
import { broughtIn, fromBcf, readIssues, replied, withIssues } from "../src/remarks.js";
import { checkable, peopleOf, serverOf } from "../src/server.js";

const today = "2026-12-26";
const element = (id, globalId, name) => ({ id, globalId, name, type: "IfcBeam", min: [0, 0, 0], max: [2, 1, 1] });
const pair = { a: element(1, "g1", "Beam"), b: { ...element(2, "g2", "Duct"), min: [1, 0, 0], max: [3, 1, 1] }, depth: 0.052, at: [1.23456, 0.5, 0.5], reach: [1, 1, 1] };
const clashes = ofClashes({ a: "a.ifc", b: "b.ifc" }, [pair, { ...pair, at: undefined, b: { ...pair.b, globalId: "g3" } }], "Me", today);
assert.deepEqual(clashes.map((c) => [c.title, c.world, c.elements, c.status]), [["Beam × Duct", [1.235, 0.5, 0.5], ["g1", "g2"], "Open"], ["Beam × Duct", [1.5, 0.5, 0.5], ["g1", "g3"], "Open"]]);
assert.match(clashes[0].description, /52 mm/);

const check = { model: "p/a.ifc", results: [
  { name: "Storeys", code: "S1", status: "failed", severity: "error", applicable: 9, failed: 2, reasons: ["No storey"], findings: [{ global_id: "g1" }, { global_id: "g1" }, { global_id: "" }] },
  { name: "Names", status: "passed", severity: "error", applicable: 9, failed: 0, findings: [] },
  { name: "Units", status: "not_checkable", severity: "warning", applicable: 0, failed: 0, findings: [] },
] };
const rules = ofCheck(check, "Me", today);
assert.deepEqual(rules.map((r) => [r.title, r.type, r.elements]), [["S1 Storeys", "Error", ["g1"]]]);

// a second check of the same: no second remark; the replies stay, and what was closed is open again
let { issues, added } = broughtIn([], [...clashes, ...rules]);
assert.equal(added, 3);
issues = replied(issues, issues[2].guid, "Other", "Repaired", today).map((i, k) => (k === 2 ? { ...i, status: "Closed" } : i));
const file = withIssues({ data: [{ path: "/p", attributes: { "o3v::project": {} } }] }, issues);
const again = broughtIn(readIssues(file), [...ofClashes({ a: "a.ifc", b: "b.ifc" }, [{ ...pair, a: pair.b, b: pair.a }], "Me", today), ...ofCheck(check, "Me", "2026-12-27")]);
assert.deepEqual([again.issues.length, again.added], [3, 0], "a clash is known by its two elements, whichever comes first");
assert.deepEqual([again.issues[2].status, again.issues[2].comments.length, again.issues[2].guid], ["Open", 1, issues[2].guid]);
assert.equal(broughtIn(again.issues, ofCheck(check, "Me", today)).updated, 0, "the same twice changes nothing");

// a BCF file: new topics, and the status and the new replies of a known one
const topic = { guid: "t1", title: "Hole", status: "Active", type: "Issue", author: "B", date: today, description: "", viewpoint: { eye: [0, 0, 10], direction: [0, 0, -1], components: ["g9"] }, comments: [{ guid: "c1", author: "B", date: today, text: "Where?" }] };
const first = broughtIn(again.issues, fromBcf([topic]));
assert.deepEqual([first.added, first.issues[3].status, first.issues[3].camera], [1, "In progress", { eye: [0, 0, 10], direction: [0, 0, -1] }]);
const mine = replied(first.issues, "t1", "Me", "At the stairs", today);
const second = broughtIn(mine, fromBcf([{ ...topic, status: "Resolved", comments: [...topic.comments, { guid: "c2", author: "B", date: today, text: "Thanks" }] }]));
assert.deepEqual([second.added, second.updated, second.issues[3].status, second.issues[3].comments.map((c) => c.comment)], [0, 1, "Closed", ["Where?", "At the stairs", "Thanks"]]);
// and it goes out with the camera it came with, also one that looks straight down
const kept = readIssues(withIssues(file, second.issues))[3];
const view = new TextDecoder().decode((await readZip(writeBcf([kept]).buffer)).get("t1/viewpoint.bcfv"));
assert.ok(view.includes("<CameraViewPoint><X>0</X><Y>0</Y><Z>10</Z>") && view.includes("<CameraUpVector><X>0</X><Y>1</Y><Z>0</Z>") && !view.includes("NaN"));
// a zip cut off half way is said to be damaged
const whole = writeBcf([kept]);
const cut = new Uint8Array([...whole.slice(0, 40), ...whole.slice(200)]);
await assert.rejects(readZip(cut.buffer), /damaged/);

// the server: asked by the name of the project's folder; one without checks gives nothing
const asked = [];
const ask = (answer) => async (url, options) => { asked.push([options.method ?? "GET", url, options.body]); return answer(); };
const project = { file: "/projects/School North.project.ifcx", models: [{ name: "A", path: "x", versions: [{ version: "B", path: "School North/a.ifc" }] }, { name: "S", versions: [{ path: "School North/s.skp" }] }, { name: "L", versions: [{ file: "blob:1" }] }] };
assert.deepEqual(checkable(project), [{ name: "A", version: "B", path: "School North/a.ifc" }]);
assert.equal(serverOf({ file: "sample/x.project.ifcx" }), null);
assert.deepEqual(await serverOf(project, ask(() => Response.json({ checks: [{ id: "1" }] }))).checks(), [{ id: "1" }]);
assert.equal(await serverOf(project, ask(() => new Response("", { status: 404 }))).checks(), null);
assert.equal(await serverOf(project, ask(() => new Response("<html>", { headers: { "content-type": "text/html" } }))).checks(), null);
await serverOf(project, ask(() => Response.json({ id: "2" }, { status: 202 }))).start("School North/a.ifc");
assert.deepEqual(asked.at(-1), ["POST", "/api/projects/School%20North/checks", '{"model":"School North/a.ifc"}']);
await assert.rejects(serverOf(project, ask(() => Response.json({ melding: "2 checks are running already", remedie: "Try again later." }, { status: 503 }))).start("a"), /running already Try again later/);

// who is signed in: nobody where the server has no users, or is another kind of server
const me = (answer) => peopleOf(async () => answer).me();
assert.deepEqual(await me(Response.json({ name: "Ann", role: "link", rights: true })), { id: "me", name: "Ann", role: "bijdrager" });
assert.equal((await me(Response.json({ name: "Ann", role: "link", rights: true, gate: true }))).gate, true);
assert.equal(await me(Response.json({ name: "Me", role: "admin", rights: false })), null);
assert.equal(await me(new Response("<html>", { headers: { "content-type": "text/html" } })), null);
assert.equal(await me(new Response("", { status: 404 })), null);
const sent = [];
const people = peopleOf(async (url, o) => { sent.push([o.method, url, o.body]); return o.method === "DELETE" ? new Response(null, { status: 204 }) : Response.json({ key: "k", users: [{ name: "Ann", role: "view" }] }); });
assert.equal(await people.add("Bo", "beheerder"), "k");
await people.change("A/n", "kijker");
await people.remove("Ann");
assert.deepEqual(await people.list(), [{ id: "Ann", name: "Ann", role: "kijker" }]);
assert.deepEqual(sent.slice(0, 3), [["POST", "/api/users", '{"name":"Bo","role":"admin"}'], ["PUT", "/api/users/A%2Fn", '{"role":"view"}'], ["DELETE", "/api/users/Ann", undefined]]);
console.log("findings: ok");
