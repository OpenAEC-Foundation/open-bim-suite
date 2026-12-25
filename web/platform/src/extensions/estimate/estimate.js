// The cost estimate of a project over its model: the lines of the estimate (chapter, number,
// description, quantity, unit and total), each linked to the elements it pays for by their ids or
// a part of their name, with what the model has of them beside what the estimate counts.

import { quantitiesOf } from "../takeoff/takeoff.js";

const amount = (text) => Number(String(text).replace(/\s/g, "").replace(/\.(?=\d{3}\b)/g, "").replace(",", "."));
const UNITS = "stk|st|stuks|pst|m1|m2|m3|m|kg|ton|wk|hr|uur|dag|bvl|won|ltr|pp|ps";

/**
 * The lines of an estimate from its text, a line of the print per line: chapter, paragraph and
 * number, the description, the quantity with its unit, and the total (the last amount of the
 * line). A chapter is named by a line as `21. BETONWERK`.
 */
export function linesOf(text) {
  const lines = [];
  const chapters = {};
  const pattern = new RegExp(String.raw`^(\d{1,2}) (\d{1,2}) (\d{1,4}) (.+?) (-?\d[\d ]*,\d{2}) (${UNITS})\b(.*)$`, "i");
  for (const raw of String(text).split(/\r?\n/)) {
    const line = raw.trim();
    const chapter = /^(\d{2})\. ([A-ZÀ-Ý][A-ZÀ-Ý ,\-/&]+)$/.exec(line);
    if (chapter) { chapters[Number(chapter[1])] = chapter[2].trim(); continue; }
    const m = pattern.exec(line);
    if (!m) continue;
    const amounts = [...m[7].matchAll(/-?\s?\d[\d ]*,\d{2}/g)].map((a) => amount(a[0]));
    lines.push({ key: `${m[1]}.${m[2]}.${m[3]}`, chapter: Number(m[1]), text: m[4].trim(), quantity: amount(m[5]), unit: m[6].toLowerCase(), total: amounts.length ? amounts.at(-1) : 0 });
  }
  for (const line of lines) line.chapterName = chapters[line.chapter] ?? "";
  return lines;
}

/** What the model has of the elements of a line, in the unit of the line where it can say it. */
export function modelQuantity(unit, elements) {
  const u = String(unit).toLowerCase();
  if (elements.length === 0) return null;
  if (/^(st|stk|stuks)$/.test(u)) return elements.length;
  const sum = (what) => { let total = 0, known = 0; for (const e of elements) { const q = quantitiesOf(e.properties)[what]; if (q !== null) { total += q; known += 1; } } return known > 0 ? total : null; };
  if (u === "m1" || u === "m") return sum("length");
  if (u === "m2") return sum("area");
  if (u === "m3") return sum("volume");
  return null;
}

/** The elements of every line: `elements` are those of the view as the links read them. */
export function linked(lines, links, elements) {
  return Object.fromEntries(lines.map((l) => [l.key, ruleElements(links[l.key], elements)]));
}

/** The sum of the totals of lines. */
export const sum = (lines) => lines.reduce((s, l) => s + (l.total || 0), 0);

/**
 * The elements a rule names. A rule is a list of words split at commas; a word is an id or a part
 * of a name, or parts joined by `&` that must all hold, where a part that starts with `!` must
 * not be in the name: `ontwerpkozijn_67x139 & !bestaand`. `elements` are `{ id, ids, name }`.
 */
export function ruleElements(rule, elements) {
  const words = String(rule ?? "").split(/[,;\n]/).map((w) => w.split("&").map((p) => p.trim().toLowerCase()).filter(Boolean)).filter((w) => w.length);
  if (words.length === 0) return [];
  const holds = (e, part) => (part.startsWith("!") ? !e.name.includes(part.slice(1).trim()) : e.ids.includes(part) || e.name.includes(part));
  return elements.filter((e) => words.some((w) => w.every((part) => holds(e, part)))).map((e) => e.id);
}

import { PROJECT } from "../../schema.js";

const ESTIMATE = "openaec::estimate";
const LINKS = "openaec::links";
const LABEL = "openaec::label";
const ELEMENT = "/elements/";

/**
 * The estimate of a project file: its lines, the rule each is linked by (`links`), the elements
 * each pays for (`elements`: GlobalIds, a part of an assembly marked) and, for a line that pays
 * for no element of the model, what it does pay for (`scopes`). A line is a node with
 * `openaec::estimate` and its `costs` relations in `openaec::links`, one to each element; a line
 * without elements has one to the project.
 */
export function readEstimate(file) {
  const nodes = (file.data ?? []).filter((n) => n.attributes?.[ESTIMATE]);
  const old = file.data?.find((n) => n.attributes?.[PROJECT])?.attributes?.["openaec::platform"]?.estimate;
  if (nodes.length === 0) return { source: old?.source ?? "", lines: old?.lines ?? [], links: old?.links ?? {}, elements: {}, scopes: {} };
  const state = { source: "", lines: [], links: {}, elements: {}, scopes: {} };
  for (const n of nodes) {
    const e = n.attributes[ESTIMATE];
    state.source ||= e.source ?? "";
    state.lines.push({ key: e.number, chapter: e.chapter, chapterName: e.chapterName ?? "", text: n.attributes[LABEL] ?? "", quantity: e.quantity, unit: e.unit, total: e.total });
    if (e.match) state.links[e.number] = e.match;
    if (e.scope) state.scopes[e.number] = e.scope;
    const targets = (n.attributes[LINKS] ?? []).filter((l) => l.relation === "costs" && String(l.target).startsWith(ELEMENT));
    if (targets.length) state.elements[e.number] = targets.map((l) => ({ globalId: String(l.target).slice(ELEMENT.length), ...(l.part ? { part: true } : {}) }));
  }
  return state;
}

/** The project file with this estimate: a node a line under `/estimates`, hung under the project. */
export function withEstimate(file, state) {
  const data = (file.data ?? []).filter((n) => !n.attributes?.[ESTIMATE] && n.path !== "/estimates").map((n) => ({ ...n }));
  const k = data.findIndex((n) => n.attributes?.[PROJECT]);
  const root = { ...data[k], attributes: { ...data[k].attributes }, children: { ...(data[k].children ?? {}) } };
  if (root.attributes["openaec::platform"]) { const { estimate, ...rest } = root.attributes["openaec::platform"]; root.attributes["openaec::platform"] = rest; }
  delete root.children.Estimate;
  const children = {};
  for (const l of state.lines) {
    const path = `/estimates/${l.key}`;
    const elements = state.elements?.[l.key] ?? [];
    children[l.key] = path;
    data.push({
      path,
      attributes: {
        [LABEL]: l.text,
        [ESTIMATE]: { number: l.key, chapter: l.chapter, chapterName: l.chapterName ?? "", quantity: l.quantity, unit: l.unit, total: l.total, currency: "EUR", source: state.source ?? "", ...(String(state.links?.[l.key] ?? "").trim() ? { match: state.links[l.key] } : {}), ...(state.scopes?.[l.key] ? { scope: state.scopes[l.key] } : {}) },
        [LINKS]: elements.length ? elements.map((e) => ({ relation: "costs", target: ELEMENT + e.globalId, ...(e.part ? { part: true } : {}) })) : [{ relation: "costs", target: root.path }],
      },
    });
  }
  if (state.lines.length) { root.children.Estimate = "/estimates"; data.push({ path: "/estimates", attributes: { [LABEL]: state.source || "Estimate" }, children }); }
  if (Object.keys(root.children).length === 0) delete root.children;
  data[k] = root;
  return { ...file, data };
}

/** The lines an element belongs to: by its GlobalId among the elements of a line, else by the rule. */
export function linesOfElement(state, element) {
  return state.lines.filter((l) => (state.elements?.[l.key] ?? []).some((e) => e.globalId === element.globalId) || ruleElements(state.links?.[l.key], [element]).length > 0);
}
