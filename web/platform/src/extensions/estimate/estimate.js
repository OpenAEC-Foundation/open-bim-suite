// The cost estimate of a project over its model: the lines of the estimate (chapter, number,
// description, quantity, unit and total), each linked to the elements it pays for by their ids or
// a part of their name, with what the model has of them beside what the estimate counts.
import { elementsOf } from "../planning4d/planning.js";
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
  return Object.fromEntries(lines.map((l) => [l.key, elementsOf(links[l.key], elements)]));
}

/** The sum of the totals of lines. */
export const sum = (lines) => lines.reduce((s, l) => s + (l.total || 0), 0);
