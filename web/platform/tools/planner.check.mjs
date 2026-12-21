// The check of the storage Open Planner Studio gets of the page: node tools/planner.check.mjs
import { PLANNING_FILE, plannerCsv, plannerStorage, versionOf, workingDays } from "../src/planner.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
const bytes = (text) => new TextEncoder().encode(text);
const kept = new Map([["/p/a.ifc", bytes("one")], ["/p/list.csv", bytes("1;x")], ["/p/plan.pdf", bytes("%PDF")]]);
const storage = plannerStorage({
  files: async () => [...kept.keys()].filter((id) => PLANNING_FILE.test(id)).map((id) => ({ id, name: id.split("/").pop() })),
  read: async (id) => kept.get(id) ?? null,
  write: async (name, data, id) => { const at = id ?? `/p/${name}`; kept.set(at, data); return at; },
});
same((await storage.list()).map((f) => f.name), ["a.ifc", "list.csv"], "the planning files");
same((await storage.list({ extensions: ["ifc"] })).map((f) => f.id), ["/p/a.ifc"], "by extension");
const opened = await storage.open("/p/a.ifc");
same([opened.file.name, opened.file.version, new TextDecoder().decode(opened.data)], ["a.ifc", versionOf(bytes("one")), "one"], "opened");
if (versionOf(bytes("one")) === versionOf(bytes("two"))) throw new Error("other bytes, the same version");
// saved on the version that was read: a new version of the same file
const saved = await storage.save({ id: "/p/a.ifc", name: "a.ifc", data: new Blob(["two"]), baseVersion: opened.file.version });
same([saved.id, saved.version, new TextDecoder().decode(kept.get("/p/a.ifc"))], ["/p/a.ifc", versionOf(bytes("two")), "two"], "saved");
// saved on the old version again: refused, and the file stays
const refused = await storage.save({ id: "/p/a.ifc", name: "a.ifc", data: new Blob(["three"]), baseVersion: opened.file.version }).then(() => null, (e) => e.code);
same([refused, new TextDecoder().decode(kept.get("/p/a.ifc"))], ["conflict", "two"], "a conflict");
// without an id: a new file
const fresh = await storage.save({ name: "new.ifc", data: new Blob(["n"]) });
same([fresh.id, (await storage.versions(fresh.id)).length, (await storage.list()).length], ["/p/new.ifc", 1, 3], "a new file");
same(await storage.open("/p/gone.ifc").then(() => null, (e) => e.code), "not-found", "a file that is gone");
// a list of tasks as the CSV the planner reads whole: working days, names with a semicolon quoted
same([workingDays("2027-03-01", "2027-03-12"), workingDays("2027-03-06", "2027-03-07"), workingDays("2027-03-05", "2027-03-08")], [10, 1, 2], "working days");
same(plannerCsv([{ no: "1", name: "Heiwerk; palen", start: "2027-03-01", finish: "2027-03-12" }]), "WBS;Name;Duration;Start;Finish\r\n1;\"Heiwerk; palen\";10;2027-03-01;2027-03-12\r\n", "the CSV for the planner");
console.log("planner ok");
