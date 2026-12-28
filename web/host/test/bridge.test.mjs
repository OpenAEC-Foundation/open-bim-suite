import assert from "node:assert/strict";
import test from "node:test";
import { connect, origins } from "../bridge.js";
import { serve } from "../serve.js";

const VIEWER = "https://viewer.example.org";
const CDE = "https://cde.example.com";

// A window that hears messages as a browser delivers them: with their sender and its origin, and
// only when they are addressed to it.
class Win extends EventTarget {
  constructor(origin) {
    super();
    this.origin = origin;
    this.parent = this;
    this.CustomEvent = CustomEvent;
  }
  from(sender) {
    return {
      postMessage: (data, target) => {
        if (target !== "*" && target !== this.origin) return;
        const event = new Event("message");
        Object.assign(event, { data: structuredClone(data), origin: sender.origin, source: sender.seen });
        queueMicrotask(() => this.dispatchEvent(event));
      },
    };
  }
}

function pair(backend, { allowed = [CDE], cde = CDE } = {}) {
  const page = new Win(cde);
  const viewer = new Win(VIEWER);
  // each knows the other by one object, as `parent` and `contentWindow` are
  page.seen = page.from(viewer);
  viewer.seen = viewer.from(page);
  viewer.parent = page.seen;
  const frame = { contentWindow: viewer.seen };
  const link = serve(page, frame, VIEWER, backend);
  const ready = new Promise((resolve) => viewer.addEventListener("openaec-host-ready", resolve));
  connect(viewer, allowed);
  return { page, viewer, link, ready };
}

const later = () => new Promise((resolve) => setTimeout(resolve, 20));

test("a file goes from the backend to the viewer and back as its next version", async () => {
  const store = new Map([["a1", { name: "house.ifcx", versions: [new Uint8Array([1, 2])] }]]);
  const { viewer, ready } = pair({
    initialFileId: "a1",
    language: "nl",
    permissions: { save: true, saveAs: false },
    open: async (id) => ({ id, name: store.get(id).name, version: store.get(id).versions.length, readOnly: false, bytes: store.get(id).versions.at(-1) }),
    save: async (bytes, { id, expectedVersion }) => {
      const file = store.get(id);
      if (expectedVersion !== file.versions.length) throw Object.assign(new Error("changed"), { code: "conflict" });
      file.versions.push(bytes);
      return { id, name: file.name, version: file.versions.length };
    },
  });
  await ready;
  const host = viewer.openaecHost;
  assert.deepEqual([host.initialFileId, host.language, host.permissions], ["a1", "nl", { save: true, saveAs: false }]);
  assert.equal(host.export, undefined, "what the backend does not do is not there");
  const file = await host.open("a1");
  assert.deepEqual([...file.bytes], [1, 2]);
  assert.deepEqual(await host.save(new Uint8Array([3]), { id: "a1", expectedVersion: file.version }), { id: "a1", name: "house.ifcx", version: 2 });
  await assert.rejects(host.save(new Uint8Array([4]), { id: "a1", expectedVersion: 1 }), (e) => e.code === "conflict");
  assert.equal(store.get("a1").versions.length, 2);
});

test("a site that is not named is no environment", async () => {
  const { viewer } = pair({ open: () => ({}) }, { cde: "https://elsewhere.example.com" });
  await later();
  assert.equal(viewer.openaecHost, undefined);
  const none = pair({ open: () => ({}) }, { allowed: [] });
  await later();
  assert.equal(none.viewer.openaecHost, undefined);
});

test("another window cannot pose as the page around the viewer", async () => {
  const { viewer } = pair({ open: () => ({}) }, { cde: "https://elsewhere.example.com" });
  const event = Object.assign(new Event("message"), { data: { openaecHost: 1, welcome: { can: ["open"] } }, origin: CDE, source: {} });
  viewer.dispatchEvent(event);
  assert.equal(viewer.openaecHost, undefined);
});

test("only the calls of the contract reach the backend", async () => {
  const { page, viewer, ready } = pair({ list: () => [], secret: () => "no", settings: { get: (key) => key } });
  await ready;
  const answers = [];
  viewer.addEventListener("message", (event) => answers.push(event.data));
  page.seen.postMessage({ openaecHost: 1, id: 900, call: "secret", args: [] }, CDE);
  page.seen.postMessage({ openaecHost: 1, id: 901, call: "settings.constructor", args: [] }, CDE);
  await later();
  assert.deepEqual(answers.map((a) => [a.id, a.ok, a.error?.code]), [[900, false, "forbidden"], [901, false, "forbidden"]]);
  assert.equal(await viewer.openaecHost.settings.get("a"), "a");
});

test("a kept setting comes back after a second start", async () => {
  const kept = new Map();
  const settings = { get: async (key) => kept.get(key), set: async (key, text) => void kept.set(key, text), delete: async (key) => void kept.delete(key) };
  const first = pair({ settings });
  await first.ready;
  assert.equal(await first.viewer.openaecHost.settings.get("a.preferences"), undefined, "none yet");
  await first.viewer.openaecHost.settings.set("a.preferences", '{"theme":"dark"}');
  first.link.stop();
  const second = pair({ settings });
  await second.ready;
  assert.equal(await second.viewer.openaecHost.settings.get("a.preferences"), '{"theme":"dark"}');
  // a page that keeps none has no settings to ask
  const none = pair({ open: () => ({}) });
  await none.ready;
  assert.equal(none.viewer.openaecHost.settings, undefined);
});

test("the page opens another file and changes the language", async () => {
  const { viewer, link, ready } = pair({ open: () => ({}) });
  await ready;
  const heard = [];
  for (const name of ["open", "preferences"]) viewer.addEventListener(`openaec-host-${name}`, (e) => heard.push([name, e.detail]));
  link.open("b2", 3);
  link.preferences("de", "dark");
  await later();
  assert.deepEqual(heard, [["open", { id: "b2", version: 3 }], ["preferences", { language: "de", theme: "dark" }]]);
});

test("an origin is a whole one", () => {
  assert.deepEqual(origins(`${CDE}, http://localhost:8080 https://*.example.com * http://cde.example.com https://cde.example.com/path javascript:1 null`), [CDE, "http://localhost:8080"]);
});
