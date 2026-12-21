// Open Pile Plan Studio beside the model, with what it reads made from the project: the load
// points (the piles of a pile model with their design load), the CPTs (of the subsurface models,
// at their place in the model) and the foundation advice (the pile calculations of the subsurface
// models: per CPT, toe level and pile size the net design resistance). Each as a CSV in the order
// of columns Open Pile Plan Studio reads: `ID, X, Y, FEd` (mm, kN), `ID, X, Y` (mm) and
// `CPT ID, pile tip level, pile size, Rc;net;d` (m NAP, mm, kN).

export const PILE_PLAN_STUDIO = "https://pile-plan-studio.open-aec.com/";

const csv = (header, rows) => [header, ...rows].map((r) => r.join(",")).join("\r\n") + "\r\n";
const mm = (m) => Math.round(m * 1000);

/** The load points: every element of the view that is a pile with a number and a design load. */
export async function loadPoints(run) {
  const rows = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset, shown: true }))?.elements ?? [];
    for (const e of list) {
      const p = e.properties ?? {};
      const [number, load] = [p["openaec::pile::number"], Number(p["openaec::pile::designLoadKn"])];
      if (number === undefined || !Number.isFinite(load) || !e.bounds?.center) continue;
      rows.push([String(number), mm(e.bounds.center[0]), mm(e.bounds.center[1]), load]);
    }
    if (list.length < 1000) break;
  }
  rows.sort((a, b) => a[0].localeCompare(b[0], undefined, { numeric: true }));
  return { count: rows.length, text: csv(["ID", "X", "Y", "FEd"], rows) };
}

/** The CPTs and the foundation advice of subsurface models (their files). */
export async function subsurface(files) {
  const cpts = [], advice = [];
  for (const file of files) {
    const doc = await fetch(file).then((r) => (r.ok ? r.json() : null)).catch(() => null);
    if (!doc?.data) continue;
    // where the site lies in the model: the RD coordinates of the model's origin and its turn
    const placed = doc.data.find((n) => n.attributes?.["openaec::placement"])?.attributes["openaec::placement"];
    const angle = ((placed?.rotationDeg ?? 0) * Math.PI) / 180;
    const at = (x, y) => {
      if (!placed) return [x, y];
      const [dx, dy] = [x - placed.originX, y - placed.originY];
      return [dx * Math.cos(angle) + dy * Math.sin(angle), -dx * Math.sin(angle) + dy * Math.cos(angle)];
    };
    for (const node of doc.data) {
      const a = node.attributes ?? {};
      const cpt = a["ogs::cpt"];
      if (cpt && Number.isFinite(Number(cpt.xRd)) && Number.isFinite(Number(cpt.yRd))) {
        const [x, y] = at(Number(cpt.xRd), Number(cpt.yRd));
        cpts.push([String(cpt.id), mm(x), mm(y)]);
      }
      const pile = a["ogs::pile"];
      if (pile && Number(pile.rcNetDKn) > 0) advice.push([String(pile.cptId), Number(pile.toeNap).toFixed(2), Math.round(Number(pile.diameterMm)), Math.round(Number(pile.rcNetDKn))]);
    }
  }
  const order = (a, b) => a[0].localeCompare(b[0], undefined, { numeric: true }) || Number(b[1]) - Number(a[1]);
  // one resistance per CPT, level and size: the lowest where a model has more
  const lowest = new Map();
  for (const row of advice) {
    const key = row.slice(0, 3).join("|");
    if (!lowest.has(key) || row[3] < lowest.get(key)[3]) lowest.set(key, row);
  }
  return {
    cpts: { count: cpts.length, text: csv(["ID", "X", "Y"], cpts.sort(order)) },
    advice: { count: lowest.size, text: csv(["CPT ID", "Pile tip level", "Pile size", "Rc;net;d"], [...lowest.values()].sort(order)) },
  };
}

/** Hands a text to the user as a file. */
export function download(name, text) {
  const url = URL.createObjectURL(new Blob([text], { type: "text/csv" }));
  Object.assign(document.createElement("a"), { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 5000);
}
