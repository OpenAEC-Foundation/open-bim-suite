// Numbering: what the page keeps of it. The marks themselves are worked out by the viewer (its
// command `numbering`), by the same rules as in the Modeller; here is what a rule is made of,
// and the marks a project gave its elements, by their GlobalId.

export const FIELDS = [["class", "Class"], ["type", "Type"], ["level", "Level"], ["name", "Name"], ["material", "Material"], ["group", "Group"]];
export const WAYS = [
  ["0+", "Left to right (X)"], ["0-", "Right to left (X)"],
  ["1+", "Bottom to top (Y)"], ["1-", "Top to bottom (Y)"],
  ["2+", "Low to high (Z)"], ["2-", "High to low (Z)"],
];

/** The usual numbering: from the lowest storey up, as a plan is read, "Door-1". */
export const usual = (name = "Numbering 1") => ({
  name,
  classes: [],
  order: [{ axis: 2, down: false, tolerance: 1 }, { axis: 1, down: true, tolerance: 1 }, { axis: 0, down: false, tolerance: 0 }],
  place: "middle",
  parts: [{ kind: "value", field: "class" }, { kind: "text", text: "-" }, { kind: "counter", start: 1, step: 1, width: 1, digits: "number", per: ["class"] }],
});

/** A part of the kind picked: "text", "counter" or "value:<field>". */
export const partOf = (kind) =>
  kind === "text" ? { kind, text: "-" } : kind === "counter" ? { kind, start: 1, step: 1, width: 1, digits: "number", per: ["class"] } : { kind: "value", field: kind.slice("value:".length) };
export const kindOf = (part) => (part.kind === "value" ? `value:${part.field}` : part.kind);

/** The order with direction `way` ("1-") at place `k`; the axis that stood there changes places. */
export function ordered(order, k, way) {
  const axis = Number(way[0]);
  const next = order.map((o) => ({ ...o }));
  const other = next.findIndex((o) => o.axis === axis);
  if (other >= 0) [next[k], next[other]] = [next[other], next[k]];
  next[k] = { ...next[k], axis, down: way[1] === "-" };
  return next;
}

/** The name of a new numbering: the first "Numbering n" that is free. */
export function nextName(rules) {
  let n = 1;
  while (rules.some((r) => r.name === `Numbering ${n}`)) n += 1;
  return `Numbering ${n}`;
}

/** Rule `rule` kept among `rules`, in the place of the one that was called `was`. */
export function kept(rules, rule, was) {
  const at = rules.findIndex((r) => r.name === was);
  const others = rules.filter((r, k) => k !== at && r.name !== rule.name);
  return at < 0 ? [...others, rule] : [...others.slice(0, at), rule, ...others.slice(at)];
}

/**
 * The rows the viewer gave, with the mark the project gave before in the place of the file's;
 * and whether a mark occurs twice among them and the marks the project keeps of other elements.
 */
export function compared(rows, marks) {
  const list = rows.map((r) => ({ ...r, before: marks[r.globalId] ?? r.before }));
  const mine = new Set(list.map((r) => r.globalId).filter(Boolean));
  const seen = new Map();
  for (const mark of [...list.map((r) => r.after), ...Object.entries(marks).filter(([id]) => !mine.has(id)).map(([, m]) => m)]) seen.set(mark, (seen.get(mark) ?? 0) + 1);
  const doubles = [...new Set(list.map((r) => r.after))].filter((m) => m && seen.get(m) > 1).sort();
  return { rows: list, doubles };
}

/** The marks of the project with those of `rows` written in; `clear` takes the others away. */
export function written(marks, rows, clear) {
  const next = clear ? {} : { ...marks };
  for (const r of rows) {
    if (!r.globalId) continue;
    if (r.after) next[r.globalId] = r.after;
    else delete next[r.globalId];
  }
  return next;
}

const cell = (v) => (/[;"\n]/.test(String(v ?? "")) ? `"${String(v).replaceAll('"', '""')}"` : String(v ?? ""));
/** The numbers as a table for a spreadsheet. */
export const toCsv = (rows) => ["Number;Before;Class;Type;Level;Name;GlobalId", ...rows.map((r) => [r.after, r.before, r.class, r.type, r.level, r.name, r.globalId].map(cell).join(";"))].join("\r\n");
