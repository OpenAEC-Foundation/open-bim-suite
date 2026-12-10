// Open FM Studio: building management on the model. What it keeps is a list of management
// objects (spaces, installations, parts), each linked to an element of a model by its GlobalId,
// with what a building manager needs of it: brand, type, serial number, how often it is
// maintained and when that was last done, its condition, and the faults that were reported on it.

// the condition of a part as NEN 2767 scores it, from 1 (excellent) to 6 (very bad)
export const CONDITIONS = [[1, "Excellent"], [2, "Good"], [3, "Reasonable"], [4, "Moderate"], [5, "Bad"], [6, "Very bad"]];
const CONDITION_COLOURS = { 1: [26, 150, 65], 2: [140, 200, 90], 3: [230, 220, 90], 4: [250, 170, 70], 5: [230, 100, 50], 6: [200, 30, 30] };
export const conditionColour = (score) => CONDITION_COLOURS[score] ?? null;

/** What kind of management object an element is, by its class: a space, an installation, or null. */
export function kindOf(type) {
  const t = String(type ?? "").toLowerCase();
  if (/ifcspace|ifczone/.test(t)) return "Space";
  if (/pipe|duct|flow|cable|distribution|sanitary|lamp|light|outlet|energyconversion|boiler|pump|fan|valve|airterminal|unitary|transport|firesuppression|alarm|sensor|controller|electric/.test(t)) return "Installation";
  return null;
}

/** The first of the properties of an element whose name ends in one of these words. */
const property = (p, words) => {
  for (const [key, value] of Object.entries(p)) {
    const name = key.toLowerCase().split("::").pop().replace(/[\s_-]/g, "");
    if (words.includes(name) && String(value).trim()) return String(value).trim();
  }
  return "";
};

/**
 * The management objects of the elements of a view: every space and installation, with what the
 * model says of it. An object that is kept already (by its GlobalId) keeps what was filled in.
 */
export function takeOver(elements, kept = []) {
  const known = new Map(kept.map((a) => [a.globalId, a]));
  const out = [...kept];
  for (const e of elements) {
    const p = e.properties ?? {};
    const globalId = String(p.GlobalId ?? p.Id ?? "");
    const kind = kindOf(p.IfcType ?? p.category ?? p.Class);
    if (!globalId || !kind || known.has(globalId)) continue;
    const asset = {
      globalId, kind, name: String(p.Name ?? p.name ?? ""), class: String(p.IfcType ?? p.Class ?? ""), model: decodeURIComponent(String(p.SourceModel ?? "")),
      brand: property(p, ["manufacturer", "brand", "merk", "fabrikant"]), type: property(p, ["modellabel", "modelreference", "typename", "type"]), serial: property(p, ["serialnumber", "serienummer"]),
      intervalMonths: Number(property(p, ["maintenanceinterval", "onderhoudsinterval"])) || 0, last: "", condition: 0, note: "",
    };
    known.set(globalId, asset);
    out.push(asset);
  }
  return out;
}

/** The day an object is next maintained (its last time and its interval), or "" where that is not known. */
export function nextMaintenance(asset) {
  if (!asset.last || !(asset.intervalMonths > 0)) return "";
  const d = new Date(`${asset.last}T00:00:00Z`);
  d.setUTCMonth(d.getUTCMonth() + asset.intervalMonths);
  return d.toISOString().slice(0, 10);
}

/** Whether the maintenance of an object is overdue on `today`. */
export const overdue = (asset, today) => { const next = nextMaintenance(asset); return next !== "" && next < today; };

/** The faults that are still open, of an object or of all. */
export const openFaults = (faults, globalId) => faults.filter((f) => f.status !== "Solved" && (globalId === undefined || f.globalId === globalId));
