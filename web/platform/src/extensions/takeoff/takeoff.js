// Open Takeoff Studio: quantities taken off the model. The elements of the view are counted by
// class and type, with the lengths, areas and volumes the models say of them (their quantity
// sets) and, where a model says none, the length of the element's box. Beside them stand lines
// of one's own: quantities measured in the view or typed in.

/** A number a model wrote, with a point or a comma and maybe a unit; null when it is none. */
const number = (v) => {
  if (typeof v === "number") return Number.isFinite(v) ? v : null;
  const m = /^\s*(-?\d+(?:[.,]\d+)?(?:e-?\d+)?)\s*[a-zA-Z²³0-9]*\s*$/.exec(String(v ?? ""));
  return m ? Number(m[1].replace(",", ".")) : null;
};

// the names of the quantities, by their last part, in the order they are preferred
const NAMES = { length: ["length", "netlength", "grosslength", "lengte", "height", "hoogte"], area: ["netarea", "netsidearea", "netfloorarea", "grossarea", "grosssidearea", "grossfloorarea", "area", "oppervlakte"], volume: ["netvolume", "grossvolume", "volume"] };

/** The length (m), area (m2) and volume (m3) the properties of an element give; null where none. */
export function quantitiesOf(properties) {
  const out = { length: null, area: null, volume: null };
  const byName = new Map();
  for (const [key, value] of Object.entries(properties ?? {})) {
    const name = key.toLowerCase().split("::").pop().replace(/[\s_-]/g, "");
    const n = number(value);
    if (n !== null && !byName.has(name)) byName.set(name, n);
  }
  for (const what of Object.keys(NAMES)) {
    const name = NAMES[what].find((x) => byName.has(x));
    if (name) out[what] = byName.get(name);
  }
  return out;
}

/**
 * The elements counted by class and type: how many, and the sum of their lengths, areas and
 * volumes. An element without a length gets the longest side of its box, and the line says so.
 */
export function takeOff(elements) {
  const lines = new Map();
  for (const e of elements) {
    const p = e.properties ?? {};
    const cls = String(p.IfcType ?? p.Class ?? p.category ?? "").replace(/^.*\/ /, "") || "Unclassified";
    const type = String(p.ObjectType ?? p.Type ?? p.type ?? p.family ?? "").trim() || String(p.Name ?? "").split(":").slice(0, 2).join(":");
    const key = `${cls}|${type}`;
    if (!lines.has(key)) lines.set(key, { key, class: cls, type, count: 0, length: 0, area: 0, volume: 0, fromBox: 0, ids: [] });
    const line = lines.get(key);
    const q = quantitiesOf(p);
    line.count += 1;
    line.ids.push(e.id);
    if (q.length !== null) line.length += q.length;
    else if (e.bounds?.size) { line.length += Math.max(...e.bounds.size); line.fromBox += 1; }
    line.area += q.area ?? 0;
    line.volume += q.volume ?? 0;
  }
  return [...lines.values()].sort((a, b) => a.class.localeCompare(b.class) || a.type.localeCompare(b.type));
}

/** What a measurement of the view says, as a quantity: `12.50 m` is 12.5 metres. */
export function measured(label) {
  const m = /(-?\d+(?:[.,]\d+)?)\s*(mm|m²|m2|m³|m3|m|°)/.exec(String(label));
  if (!m) return null;
  const value = Number(m[1].replace(",", "."));
  return m[2] === "mm" ? { quantity: value / 1000, unit: "m" } : { quantity: value, unit: m[2].replace("m2", "m²").replace("m3", "m³") };
}

/** The lines as a CSV: the quantities of the model, then one's own. */
export function toCsv(lines, own) {
  const cell = (v) => (/[;"\n]/.test(String(v)) ? `"${String(v).replace(/"/g, '""')}"` : String(v));
  const n = (v) => (v ? v.toFixed(3) : "");
  const rows = [["Class", "Type", "Count", "Length m", "Area m2", "Volume m3"], ...lines.map((l) => [l.class, l.type, l.count, n(l.length), n(l.area), n(l.volume)]), [], ["Own lines", "", "Quantity", "Unit", "Note"], ...own.map((o) => [o.name, "", o.quantity, o.unit, o.note ?? ""])];
  return rows.map((r) => r.map(cell).join(";")).join("\r\n") + "\r\n";
}
