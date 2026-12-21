// The link with the viewer in its frame: the suite built for the web, started with `?embed=1`.
// Commands are those of the suite's remote control (select, set_view, zoom_to, get_element, ...);
// each is posted to the frame as JSON text and answered by its id. The viewer tells of itself when
// it is ready and when what is selected changes.
import { werkplek } from "./werkplek.js";

// In the werkplek the viewer may fetch nothing itself: it asks this page for the bytes of a model
// (`files=page`), which reads them as every other fetch of the page.
export const VIEWER = `./viewer/index.html?embed=1&product=platform${werkplek ? "&files=page" : ""}`;
// a page in a sandboxed frame has no origin of its own ("null"), nor has its viewer; its address
// still names the site (location.origin), its origin (self.origin) does not
const TARGET = typeof self === "undefined" || self.origin === "null" ? "*" : self.origin;

// A file the viewer asks for, given to it with its bytes handed over.
async function serve(frame, { want, url }) {
  let answer;
  try {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const bytes = await response.arrayBuffer();
    answer = [{ o3v: 1, file: want, bytes }, [bytes]];
  } catch (e) {
    answer = [{ o3v: 1, file: want, error: String(e?.message ?? e) }, []];
  }
  frame.contentWindow?.postMessage(answer[0], TARGET, answer[1]);
}

// open_urls acknowledges the queue, not the result of reading the file.
// Only reserve a checkbox's model index when the viewer has actually added it.
export async function openLink(link, file, index) {
  await link.run("open_urls", { urls: [file], add: index > 0 });
  const until = Date.now() + 180000;
  let idle = 0;
  while (Date.now() < until) {
    await new Promise((resolve) => setTimeout(resolve, 150));
    const state = await link.run("get_state");
    if (state.status === "error") throw new Error(state.message || "Could not read the file");
    if (state.status === "loading") {
      idle = 0;
      continue;
    }
    const { models } = await link.run("list_models");
    // A project with authored geometry can produce a source and an extra
    // geometry entry in one load. Both belong to the same project checkbox.
    const added = models.slice(index);
    if (added.length && added.every((m, i) => m.index === index + i)) return added.map((m) => m.index);
    if (++idle >= 10) throw new Error("The viewer did not add a separate model");
  }
  throw new Error("Timed out opening the model");
}

// The native and embedded viewers cap each page at 200 layers.
export async function listLayers(link) {
  const layers = [];
  for (;;) {
    const page = await link.run("list_layers", { offset: layers.length, limit: 200 });
    if (!page.layers.length && page.truncated) throw new Error("Incomplete layer list");
    layers.push(...page.layers);
    if (!page.truncated) return layers;
  }
}

// Indices belong to the viewer. Keep separate entries even when their file
// names coincide, and leave switched-off models under the project tree's control.
export function groupLayers(models, layers) {
  const byIndex = new Map(layers.map((layer) => [layer.index, layer]));
  return models.filter((model) => model.visible).map((model) => {
    const items = [];
    for (let i = model.first_layer; i < model.first_layer + model.layers; i++) {
      if (byIndex.has(i)) items.push(byIndex.get(i));
    }
    return { model, items };
  }).filter(({ items }) => items.length);
}

export function linkIndices(owners, id) {
  return owners.flatMap((owner, index) => owner === id ? [index] : []);
}

// Check the actual state after each group change, including partial failures.
export async function showLink(link, owners, id, visible) {
  const indices = linkIndices(owners, id);
  if (!indices.length) throw new Error("The model is not loaded");
  let models;
  for (const model of indices) {
    ({ models } = await link.run("set_model_visibility", { model, visible }));
  }
  if (indices.some((index) => models?.[index]?.visible !== visible)) {
    throw new Error("Model visibility was not applied");
  }
}

export function shownLinks(owners, models) {
  return [...new Set(models.filter((m) => m.visible).map((m) => owners[m.index]).filter((id) => id != null))];
}

export function connect(frame, { onReady, onSelection }) {
  let next = 1;
  const waiting = new Map();

  const listen = (event) => {
    if (event.source !== frame.contentWindow || typeof event.data !== "string") return;
    let message;
    try {
      message = JSON.parse(event.data);
    } catch {
      return;
    }
    if (!message || message.o3v !== 1) return;
    // the viewer asks for the bytes of a file (`files=page`): the answer is an object, its bytes handed over
    if (message.want != null) return serve(frame, message);
    if (message.event === "ready") onReady?.();
    else if (message.event === "selection") onSelection?.(message.selection);
    else if (waiting.has(message.id)) {
      const { resolve, reject } = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.ok) resolve(message.result);
      else reject(new Error(message.error));
    }
  };
  window.addEventListener("message", listen);

  return {
    /** Runs a command of the viewer; resolves with its answer. */
    run(cmd, args = {}) {
      const id = next++;
      return new Promise((resolve, reject) => {
        waiting.set(id, { resolve, reject });
        frame.contentWindow?.postMessage(JSON.stringify({ o3v: 1, id, cmd, args }), TARGET);
      });
    },
    close() {
      window.removeEventListener("message", listen);
      // who still waits for an answer hears that none comes: the viewer is gone
      for (const { reject } of waiting.values()) reject(new Error("the viewer was restarted"));
      waiting.clear();
    },
  };
}
