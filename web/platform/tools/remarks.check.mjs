// The check of the remarks: node tools/remarks.check.mjs
import { dayOf, fromMarkups, merged, readIssues, replied, withIssues, worldOf } from "../src/remarks.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
same([dayOf("D:20241211093000+01'00'"), dayOf("2024-04-09T10:00"), dayOf("")], ["2024-12-11", "2024-04-09", ""], "days");
const markups = [
  { page: 1, kind: "FreeText", rect: [100, 200, 300, 240], text: "deur een kwartslag draaien", author: "N", date: "D:20240409", id: "5R" },
  { page: 1, kind: "Text", rect: [0, 0, 10, 10], text: "akkoord, deur draait nu naar de gang", author: "M", date: "D:20240412", id: "6R", replyTo: "5R" },
  { page: 1, kind: "Text", rect: [0, 0, 10, 10], text: "dank", author: "N", date: "D:20240413", id: "7R", replyTo: "6R" },
  { page: 1, kind: "Square", rect: [0, 0, 10, 10], text: "hekwerk", author: "AutoCAD SHX Text", id: "8R" },
  { page: 1, kind: "FreeText", rect: [0, 0, 10, 10], text: "04-11-2024", author: "G", id: "9R" },
  { page: 1, kind: "Line", rect: [0, 0, 10, 10], text: "", author: "N", id: "10R" },
  { page: 3, kind: "FreeText", rect: [10, 10, 30, 30], text: "maat ontbreekt", author: "M", date: "D:20230701", id: "5R2" },
];
const issues = fromMarkups("p/site.pdf", markups);
same(issues.map((i) => [i.title, i.author, i.date, i.page, i.at, i.source.markup, i.comments.map((c) => [c.author, c.date, c.comment])]), [["deur een kwartslag draaien", "N", "2024-04-09", 1, [200, 220], "1:5R", [["M", "2024-04-12", "akkoord, deur draait nu naar de gang"], ["N", "2024-04-13", "dank"]]], ["maat ontbreekt", "M", "2023-07-01", 3, [20, 20], "3:5R2", []]], "remarks of markups");
same(merged(issues, fromMarkups("p/site.pdf", markups)).length, 2, "read twice");
same(merged(issues, fromMarkups("p/other.pdf", markups)).length, 4, "another document");
const answered = replied(issues, issues[1].guid, "Me", "komt op de plattegrond", "2026-12-10");
same(answered[1].comments.map((c) => [c.author, c.comment]), [["Me", "komt op de plattegrond"]], "a reply");
const file = { data: [{ path: "/p", attributes: { "openaec::project": {} }, children: { Model: "/m" } }] };
const kept = withIssues(file, [{ ...answered[0], elements: ["0a$b"], world: [1, 2, 3], status: "Closed" }, answered[1]]);
const node = kept.data.find((n) => n.path === `/issues/${issues[0].guid}`);
same(node.attributes["openaec::links"], [{ relation: "remarks", target: "p/site.pdf" }, { relation: "concerns", target: "/elements/0a$b" }], "links");
same([node.attributes["openaec::issue"].comments.length, node.attributes["openaec::issue"].status, kept.data[0].children.Issues], [2, "Closed", "/issues"], "an issue with its comments");
const back = readIssues(kept);
same(back.map((i) => [i.guid, i.title, i.status, i.document, i.page, i.at, i.world, i.elements, i.comments.length]), [[issues[0].guid, "deur een kwartslag draaien", "Closed", "p/site.pdf", 1, [200, 220], [1, 2, 3], ["0a$b"], 2], [issues[1].guid, "maat ontbreekt", "Open", "p/site.pdf", 3, [20, 20], null, [], 1]], "read back");
same(withIssues(kept, back).data.length, kept.data.length, "written twice");
same(withIssues(kept, []).data, file.data, "none left");
// a page point of 7200 points is 2.54 m of paper: at 1:100 that is 254 m in the model
const flat = { scale: 100, offset: [10, 20], turned: [0, 0, 0], height: 0.5 };
same(worldOf({ at: [7200, 0], page: 1 }, flat, 3), [264, 20, 3.5], "flat on its level");
same(worldOf({ at: [0, 7200], page: 1 }, { ...flat, turned: [90, 0, 0] }, 0), [10, 20, 254.5], "upright: its own y up");
same(worldOf({ at: [7200, 0], page: 1 }, { ...flat, turned: [0, 0, 90] }, 0), [10, 274, 0.5], "turned a quarter");
same(worldOf({ at: [7200, 0], page: 2 }, { ...flat, page: 2 }, 3), [264, 20, 3.5], "a later page that is laid");
same([worldOf({ at: [1, 1], page: 2 }, flat), worldOf({ at: [1, 1], page: 1 }, null), worldOf({ at: [1, 1], page: 2, world: [7, 8, 9] }, null)], [null, null, [7, 8, 9]], "no place, or its own");
console.log("remarks ok");
