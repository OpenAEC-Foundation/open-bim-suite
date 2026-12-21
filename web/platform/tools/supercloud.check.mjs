import assert from "node:assert/strict";
import { overlay } from "../src/supercloud.js";

const state = { types: [{ id: "type", options: [{ id: "line", group: "A · x", code: "DEMO.12", document: "old.pdf" }] }],
  plots: [{ id: "one", type: "type", number: "01", options: [] }, { id: "two", type: "type", number: "02", options: [] }] };
const archive = [
  { ext: ".pdf", asset: "new.pdf", value: { type: "type", phase: "A", options: [{ id: "moved", code: "DEMO.12", price: "15" }] } },
  { ext: ".xlsx", value: [{ type: "type", code: "DEMO.12", quantities: { "2": 1 } }] },
  { ext: ".msg", value: { guid: "old", title: "BNR 01", type: "Email", date: "0", source: { messageId: "a" } } },
];
const local = [{ guid: "old", source: { messageId: "a" }, comments: [{ guid: "note", comment: "Local" }] }];
const portal = { numbers: ["1", "2"], choices: [
  { number: "1", data: '{"opties":[{"code":"DEMO.12"}]}' }, { number: null, data: "DEMO.12" }],
  messages: [
    { guid: "chat", number: "2", type: "Chat", title: "Title", date: "1" },
    { guid: "reply", parent: "chat", number: "2", type: "Chat", date: "2" },
    { guid: "other", parent: "chat", number: "1", type: "Chat", date: "3" },
  ] };
const view = overlay(state, local, { portal, archive });
assert.equal(view.warnings, 1);
assert.deepEqual(view.choices[0].matches, ["line"]);
assert.deepEqual(view.choices[1].matches, []);
assert.deepEqual(view.plots[0].options, []);
assert.equal(view.types[0].options[0].price, "15");
assert.deepEqual(view.types[0].options[0].recorded, { two: 1 });
assert.equal(view.issues.length, 3);
assert.equal(view.issues[0].comments[0].comment, "Local");
assert.equal(view.issues[0].buyer.plot, "one");
assert.equal(view.issues[1].buyer.plot, "two");
assert.equal(view.issues[1].comments.length, 1);
assert.equal(view.issues[2].buyer.plot, "one");
assert.deepEqual(overlay(state, local, { portal, archive }), view);
assert.equal(state.types[0].options[0].price, undefined);
assert.equal(overlay(state, local, null).issues, local);
console.log("Supercloud overlay checks passed");