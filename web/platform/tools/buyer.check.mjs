import assert from "node:assert/strict";
import { readOptions, withOptions } from "../src/project.js";
import { readCommunication, withCommunication, readIssues, replied } from "../src/remarks.js";
import { catalogue, appliesTo, filterTopics } from "../src/extensions/options/catalogue.js";
import { importMail } from "../src/mail.js";

const project = { data: [{ path: "project", attributes: { "openaec::project": { models: [] } } }] };
const plots = ["01", "02"].map((number) => ({ number, id: "p" + number, type: "a", options: [] }));
const types = [{ id: "a", name: "Type A", options: [{ id: "k", name: "Kitchen", document: "offer.ifc", plots: ["p01"] }] }];
const buyer = { option: "k", plot: "p01" };
const mail = (id, extra, text) => new Blob([
  "From: Example <test@example.invalid>\r\nSubject: Offer\r\nMessage-ID: <" + id + ">\r\n" + extra +
  "Content-Type: text/plain; charset=utf-8\r\n\r\n" + text,
]);
const files = [
  mail("two", "Date: Wed, 10 Jun 2026 10:00:00 +0000\r\nIn-Reply-To: <one>\r\n", "Question"),
  mail("one", "Date: Tue, 9 Jun 2026 10:00:00 +0000\r\n", "Specification"),
];
const imported = await importMail([], files, buyer);
assert.equal(imported.added, 2);
assert.equal(imported.next.length, 1);
const [thread] = imported.next;
assert.equal(thread.comments.length, 1);
const issues = replied(imported.next, thread.guid, "Author", "Clarification", "2026-06-11");
const file = withOptions(withCommunication(project, issues), { plots, types });
assert.equal(readIssues(file).length, 0);
const saved = readCommunication(JSON.parse(JSON.stringify(file)));
assert.equal((await importMail(saved, files, buyer)).duplicates, 2);
assert.deepEqual(saved[0].buyer, buyer);
assert.equal(filterTopics(saved, { ...buyer, query: "clarification" }).length, 1);
assert.equal(filterTopics(saved, { plot: "p02", query: "" }).length, 0);
const multi = [{ ...saved[0], buyer: { plots: ["p01", "p02"] } }];
assert.equal(filterTopics(multi, { plot: "p02" }).length, 1);
assert.equal(filterTopics(multi, { plot: "p03" }).length, 0);
const data = readOptions(file);
const [row] = catalogue(data.types, data.plots, saved);
assert.equal(row.option.document, "offer.ifc");
assert.equal(row.topics, 1);
assert.deepEqual(row.chosen, []);
assert(appliesTo(row.type, row.option, data.plots[0]));
assert(!appliesTo(row.type, row.option, data.plots[1]));
console.log("Buyer catalogue and communication checks passed");
