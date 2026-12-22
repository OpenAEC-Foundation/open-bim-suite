// The check of the numbering: node tools/numbering.check.mjs
import { compared, kept, nextName, ordered, toCsv, usual, written } from "../src/extensions/numbering/numbering.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
same(ordered(usual().order, 0, "0-").map((o) => [o.axis, o.down]), [[0, true], [1, true], [2, false]], "the axes change places");
same(nextName([{ name: "Numbering 1" }, { name: "Doors" }]), "Numbering 2", "name");
const rules = [{ name: "A" }, { name: "B" }, { name: "C" }];
same(kept(rules, { name: "B2" }, "B").map((r) => r.name), ["A", "B2", "C"], "kept in its place");
same(kept(rules, { name: "D" }, null).map((r) => r.name), ["A", "B", "C", "D"], "kept as a new one");
const rows = [{ id: 1, globalId: "x", before: "", after: "Door-1" }, { id: 2, globalId: "y", before: "T7", after: "Door-2" }];
const marks = { y: "Door-9", z: "Door-1" };
const seen = compared(rows, marks);
same([seen.rows.map((r) => r.before), seen.doubles], [["", "Door-9"], ["Door-1"]], "compared");
same(written(marks, rows, false), { y: "Door-2", z: "Door-1", x: "Door-1" }, "written");
same(written(marks, rows, true), { x: "Door-1", y: "Door-2" }, "the others cleared");
if (!toCsv([{ ...rows[0], name: 'a;"b"' }]).includes('"a;""b"""')) throw new Error("csv");
console.log("numbering ok");
