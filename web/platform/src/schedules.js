// Schedules: tables of the elements of the models in the view, as a project keeps them. A
// schedule says which elements it lists (their classes, and filters on what they say), which
// columns it has, how its rows are sorted and grouped, and whether every element has a row of its
// own or the elements that say the same share one. The table is worked out from the model each
// time, so it follows the model; the schedule itself is kept in the project file
// (`openaec::platform.schedules`).
import { quantitiesOf } from "./extensions/takeoff/takeoff.js";

/** The columns every element has. A numeric one is summed in subtotals and totals. */
export const FIELDS = [
  { key: "class", label: "Class" },
  { key: "type", label: "Type" },
  { key: "name", label: "Name" },
  { key: "material", label: "Material" },
  { key: "level", label: "Level" },
  { key: "model", label: "Model" },
  { key: "count", label: "Count", numeric: true, decimals: 0 },
  { key: "length", label: "Length", numeric: true, decimals: 2, unit: "m" },
  { key: "area", label: "Area", numeric: true, decimals: 2, unit: "m²" },
  { key: "volume", label: "Volume", numeric: true, decimals: 3, unit: "m³" },
];
/** A property of the elements as a column: `p:` and its name. */
export const propertyField = (name) => ({ key: `p:${name}`, label: name });
export const fieldOf = (key, fields = FIELDS) => fields.find((f) => f.key === key) ?? (key.startsWith("p:") ? propertyField(key.slice(2)) : { key, label: key });

/** The comparisons a filter knows. */
export const OPS = ["=", "!=", "contains", ">", ">=", "<", "<=", "has", "none"];
const number = (v) => (typeof v === "number" ? v : Number(String(v ?? "").replace(",", ".")));
const holds = (value, op, wanted) => {
  const text = String(value ?? "");
  switch (op) {
    case "=": return text.toLowerCase() === String(wanted ?? "").toLowerCase();
    case "!=": return text.toLowerCase() !== String(wanted ?? "").toLowerCase();
    case "contains": return text.toLowerCase().includes(String(wanted ?? "").toLowerCase());
    case ">": return number(value) > number(wanted);
    case ">=": return number(value) >= number(wanted);
    case "<": return number(value) < number(wanted);
    case "<=": return number(value) <= number(wanted);
    case "has": return text.trim() !== "";
    case "none": return text.trim() === "";
    default: return true;
  }
};

const first = (properties, names) => {
  for (const name of names) {
    const value = properties[name];
    if (value !== undefined && value !== null && String(value).trim() !== "") return String(value).trim();
  }
  return "";
};

/**
 * What a schedule reads of an element (as `find_elements` with details gives it): its class,
 * type, name, material, level and model, its quantities, and its properties by their names. An
 * element without a length of its own gets the longest side of its box.
 */
export function recordOf(element) {
  const p = element.properties ?? {};
  const q = quantitiesOf(p);
  return {
    id: element.id,
    class: String(p.IfcType ?? p.Class ?? p.Category ?? p.category ?? "").replace(/^.*\/ /, "") || "Unclassified",
    type: first(p, ["ObjectType", "Type", "type", "Family"]) || String(p.Name ?? "").split(":").slice(0, 2).join(":"),
    name: first(p, ["Name", "name"]),
    material: first(p, ["Material", "Materials", "material"]),
    level: first(p, ["Storey", "BuildingStorey", "Level", "level"]),
    model: first(p, ["SourceModel"]),
    count: 1,
    length: q.length ?? (element.bounds?.size ? Math.max(...element.bounds.size) : null),
    area: q.area,
    volume: q.volume,
    properties: p,
  };
}

/** What `record` says in column `key`. */
export const valueOf = (record, key) => (key.startsWith("p:") ? record.properties?.[key.slice(2)] ?? "" : record[key] ?? "");

/** The classes of the records with how many of each, and the names of their properties. */
export function found(records) {
  const classes = new Map();
  const properties = new Set();
  for (const r of records) {
    classes.set(r.class, (classes.get(r.class) ?? 0) + 1);
    for (const name of Object.keys(r.properties ?? {})) properties.add(name);
  }
  return { classes: [...classes.entries()].sort((a, b) => a[0].localeCompare(b[0])), properties: [...properties].sort((a, b) => a.localeCompare(b)) };
}

/** A schedule as it is kept, with what it lacks filled in. */
export function withDefaults(schedule) {
  return { id: schedule.id, name: schedule.name ?? "Schedule", classes: schedule.classes ?? [], fields: schedule.fields?.length ? schedule.fields : ["class", "type", "count"], filters: schedule.filters ?? [], sort: schedule.sort ?? [], itemize: schedule.itemize ?? false, format: schedule.format ?? {} };
}

const compare = (a, b) => (typeof a === "number" && typeof b === "number" ? a - b : String(a ?? "").localeCompare(String(b ?? ""), undefined, { numeric: true }));

/**
 * The table of a schedule over `records`:
 * - the elements of its classes (all without a choice) that pass all of its filters;
 * - a row per element, or with `itemize` off a row per set of elements that say the same in
 *   every column of words (their numbers summed);
 * - the rows sorted by its sort levels; the first level that groups makes the groups, each with
 *   a subtotal;
 * - `total`: the sums of the numeric columns over all rows, and `count`: the elements listed.
 */
export function build(records, schedule) {
  const s = withDefaults(schedule);
  const columns = s.fields.map((key) => {
    const field = fieldOf(key);
    const format = s.format[key] ?? {};
    return { ...field, label: format.heading?.trim() || field.label, decimals: format.decimals ?? field.decimals ?? 2 };
  });
  const listed = records.filter((r) => (s.classes.length === 0 || s.classes.includes(r.class)) && s.filters.every((f) => !f.field || holds(valueOf(r, f.field), f.op, f.value)));
  const words = columns.filter((c) => !c.numeric);
  const numbers = columns.filter((c) => c.numeric);
  const sum = (rows, key) => rows.reduce((n, r) => n + (Number(r.cells[key]) || 0), 0);
  let rows;
  if (s.itemize) {
    rows = listed.map((r) => ({ ids: [r.id], cells: Object.fromEntries(columns.map((c) => [c.key, valueOf(r, c.key)])) }));
  } else {
    const same = new Map();
    for (const r of listed) {
      const key = JSON.stringify(words.map((c) => String(valueOf(r, c.key))));
      if (!same.has(key)) same.set(key, { ids: [], cells: Object.fromEntries([...words.map((c) => [c.key, valueOf(r, c.key)]), ...numbers.map((c) => [c.key, 0])]) });
      const row = same.get(key);
      row.ids.push(r.id);
      for (const c of numbers) row.cells[c.key] += Number(valueOf(r, c.key)) || 0;
    }
    rows = [...same.values()];
  }
  // a sort level on a column the schedule does not show still sorts: its value is read of the first element
  const byId = new Map(listed.map((r) => [r.id, r]));
  const at = (row, key) => (key in row.cells ? row.cells[key] : valueOf(byId.get(row.ids[0]) ?? {}, key));
  const levels = s.sort.filter((l) => l.field);
  rows.sort((a, b) => {
    for (const level of levels) {
      const d = compare(at(a, level.field), at(b, level.field));
      if (d !== 0) return level.dir === "desc" ? -d : d;
    }
    return 0;
  });
  const total = Object.fromEntries(numbers.map((c) => [c.key, sum(rows, c.key)]));
  const grouping = levels.find((l) => l.group);
  const groups = [];
  if (grouping) {
    for (const row of rows) {
      const key = String(at(row, grouping.field) ?? "");
      if (groups.length === 0 || groups[groups.length - 1].key !== key) groups.push({ key, label: key || "(none)", rows: [] });
      groups[groups.length - 1].rows.push(row);
    }
    for (const g of groups) {
      g.subtotal = Object.fromEntries(numbers.map((c) => [c.key, sum(g.rows, c.key)]));
      g.ids = g.rows.flatMap((r) => r.ids);
    }
  } else {
    groups.push({ key: "", label: "", rows, subtotal: total, ids: rows.flatMap((r) => r.ids) });
  }
  return { columns, groups, grouped: grouping ? fieldOf(grouping.field).label : null, total, count: listed.length, rows: rows.length };
}

/** A number as a column writes it; words as they are. */
export function shown(value, column) {
  if (!column.numeric) return String(value ?? "");
  const n = Number(value);
  if (!Number.isFinite(n) || (n === 0 && column.key !== "count")) return "";
  return n.toLocaleString("en", { minimumFractionDigits: column.decimals, maximumFractionDigits: column.decimals });
}

/** The table as a CSV (semicolons, as a spreadsheet of this country reads it), with its groups and totals. */
export function toCsv(table) {
  const cell = (v) => (/[;"\n]/.test(String(v)) ? `"${String(v).replace(/"/g, '""')}"` : String(v));
  const figure = (v, c) => (c.numeric ? (Number(v) ? Number(v).toFixed(c.decimals) : "") : String(v ?? ""));
  const lines = [table.columns.map((c) => (c.unit ? `${c.label} ${c.unit}` : c.label))];
  for (const g of table.groups) {
    if (table.grouped) lines.push([`${table.grouped}: ${g.label}`]);
    for (const row of g.rows) lines.push(table.columns.map((c) => figure(row.cells[c.key], c)));
    if (table.grouped) lines.push(table.columns.map((c, k) => (c.numeric ? figure(g.subtotal[c.key], c) : k === 0 ? "Subtotal" : "")));
  }
  lines.push(table.columns.map((c, k) => (c.numeric ? figure(table.total[c.key], c) : k === 0 ? "Total" : "")));
  return lines.map((l) => l.map(cell).join(";")).join("\r\n") + "\r\n";
}

/** The schedules a project starts one from. */
export const TEMPLATES = [
  { id: "classes", name: "Elements by class", classes: [], fields: ["class", "count", "length", "area", "volume"], sort: [{ field: "class", dir: "asc" }], itemize: false },
  { id: "types", name: "Types by class", classes: [], fields: ["class", "type", "count", "length", "area", "volume"], sort: [{ field: "class", dir: "asc", group: true }, { field: "type", dir: "asc" }], itemize: false },
  { id: "walls", name: "Walls by type", classes: ["IfcWall", "IfcWallStandardCase", "IfcCurtainWall"], fields: ["type", "level", "count", "length", "area", "volume"], sort: [{ field: "type", dir: "asc", group: true }, { field: "level", dir: "asc" }], itemize: false },
  { id: "floors", name: "Floors and roofs", classes: ["IfcSlab", "IfcRoof", "IfcCovering"], fields: ["class", "type", "level", "count", "area", "volume"], sort: [{ field: "class", dir: "asc", group: true }, { field: "type", dir: "asc" }], itemize: false },
  { id: "openings", name: "Doors and windows", classes: ["IfcDoor", "IfcWindow"], fields: ["class", "type", "level", "count"], sort: [{ field: "class", dir: "asc", group: true }, { field: "type", dir: "asc" }], itemize: false },
  { id: "structure", name: "Beams, columns and piles", classes: ["IfcBeam", "IfcColumn", "IfcMember", "IfcPile", "IfcFooting"], fields: ["class", "type", "material", "count", "length", "volume"], sort: [{ field: "class", dir: "asc", group: true }, { field: "type", dir: "asc" }], itemize: false },
  { id: "models", name: "Elements by model", classes: [], fields: ["model", "class", "count"], sort: [{ field: "model", dir: "asc", group: true }, { field: "class", dir: "asc" }], itemize: false },
  { id: "list", name: "Every element", classes: [], fields: ["class", "type", "name", "level", "length", "area", "volume"], sort: [{ field: "class", dir: "asc" }, { field: "type", dir: "asc" }], itemize: true },
];

/** A schedule made from template `id`, named so no other of `existing` has its name. */
export function fromTemplate(id, existing = [], newId = `s${Date.now().toString(36)}`) {
  const template = TEMPLATES.find((t) => t.id === id) ?? TEMPLATES[0];
  let name = template.name;
  for (let n = 2; existing.some((s) => s.name === name); n += 1) name = `${template.name} ${n}`;
  return withDefaults({ ...JSON.parse(JSON.stringify(template)), id: newId, name });
}
