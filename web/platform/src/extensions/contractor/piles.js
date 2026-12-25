// The piles of a project for the contractor: what the pile supplier specifies (the lines of the
// specification in its calculation: how many piles of which section and length), the piles as the
// structural models have them (read from the viewer), and the model of the piles as ordered: every
// pile of the models with the section and the length of the line it is ordered by, so the order
// stands at its place in 3D beside the design.

import { SCHEMA } from "../../schema.js";

/**
 * The lines of a pile specification in the text of a supplier's calculation: `28 220*220 18.50
 * 4 ø 9.3` is 28 piles of 220 x 220 mm, 18.50 m long, with 4 strands of 9.3 mm. A line may carry
 * an identification before the count.
 */
export function readSpecification(text) {
  const lines = [];
  let total = null;
  for (const raw of String(text).split(/\r?\n/)) {
    const line = raw.replace(/\s+/g, " ").trim();
    const all = /aantal palen\s*=\s*(\d+)/i.exec(line);
    if (all) total = Number(all[1]);
    const m = /^(?:(\S+)\s+)?(\d+)\s+(\d{3})\s*[*x]\s*(\d{3})\s+(\d+(?:[.,]\d+)?)\s+(\d+)\s*\S{0,2}\s*(\d+(?:[.,]\d+)?)/.exec(line);
    if (!m) continue;
    lines.push({ ident: m[1] ?? "", count: Number(m[2]), width: Number(m[3]), depth: Number(m[4]), length: Number(m[5].replace(",", ".")), strands: Number(m[6]), strand: Number(m[7].replace(",", ".")) });
  }
  return { lines, total };
}

/** The text of a PDF's first pages, a line per row of text (pdf.js, loaded when it is needed). */
export async function pdfText(url, pages = 3) {
  const pdfjs = await import("pdfjs-dist");
  const worker = await import("pdfjs-dist/build/pdf.worker.min.mjs?url");
  pdfjs.GlobalWorkerOptions.workerSrc = worker.default;
  const doc = await pdfjs.getDocument({ url }).promise;
  const out = [];
  for (let n = 1; n <= Math.min(pages, doc.numPages); n++) {
    const content = await (await doc.getPage(n)).getTextContent();
    // the items of a row share their height on the page
    const rows = new Map();
    for (const item of content.items) {
      if (!item.str?.trim()) continue;
      const y = Math.round(item.transform[5]);
      const key = [...rows.keys()].find((k) => Math.abs(k - y) <= 2) ?? y;
      if (!rows.has(key)) rows.set(key, []);
      rows.get(key).push(item);
    }
    for (const key of [...rows.keys()].sort((a, b) => b - a)) out.push(rows.get(key).sort((a, b) => a.transform[4] - b.transform[4]).map((i) => i.str).join(" "));
  }
  return out.join("\n");
}

/**
 * The piles among elements of the viewer (`find_elements` with details): what stands upright and
 * is long, by its bounds. Each with its type (its name without the number of the occurrence), the
 * middle of its head, the level of its head and of its toe, and its section (mm).
 */
export function pilesOf(elements) {
  const seen = new Set();
  const piles = [];
  for (const e of elements) {
    const b = e.bounds;
    if (!b?.size || seen.has(e.id)) continue;
    const [sx, sy, sz] = b.size;
    if (!(sz > 4 && sz > 6 * Math.max(sx, sy))) continue;
    seen.add(e.id);
    const name = String(e.properties?.Name ?? "");
    const type = name.replace(/:\d+$/, "").replace(/\.\d+$/, "").trim() || "Pile";
    piles.push({ id: e.id, name, type, tag: String(e.properties?.Tag ?? e.properties?.tag ?? ""), x: b.center[0], y: b.center[1], head: b.max[2], toe: b.min[2], section: Math.round(Math.max(sx, sy) * 100) * 10 });
  }
  return piles;
}

/** The pile types of the models, with how many there are of each and what they measure. */
export function typesOf(piles) {
  const types = new Map();
  for (const p of piles) {
    const t = types.get(p.type) ?? { type: p.type, count: 0, section: p.section, length: 0 };
    t.count += 1;
    t.length = Math.max(t.length, Math.round((p.head - p.toe) * 100) / 100);
    types.set(p.type, t);
  }
  return [...types.values()].sort((a, b) => b.count - a.count);
}

/**
 * A first match of the model's pile types to the lines of the specification: a type goes to the
 * line with the same number of piles, where there is exactly one, else to the only line of its
 * section. The rest is left to the user.
 */
export function proposeMatch(types, lines) {
  const match = {};
  for (const t of types) {
    const same = lines.map((l, k) => [l, k]).filter(([l]) => l.count === t.count);
    // else the only line of its section
    const section = lines.map((l, k) => [l, k]).filter(([l]) => l.width === t.section);
    if (same.length === 1) match[t.type] = same[0][1];
    else if (section.length === 1) match[t.type] = section[0][1];
  }
  return match;
}

/**
 * The order of driving: the piles in rows across the shorter side of their field, each row the
 * other way than the one before (a snake), so the rig never crosses the field empty.
 */
export function drivingOrder(piles, rowHeight = 3) {
  if (piles.length === 0) return [];
  const xs = piles.map((p) => p.x), ys = piles.map((p) => p.y);
  const alongX = Math.max(...xs) - Math.min(...xs) >= Math.max(...ys) - Math.min(...ys);
  const u = (p) => (alongX ? p.x : p.y), v = (p) => (alongX ? p.y : p.x);
  const v0 = Math.min(...piles.map(v));
  const rows = new Map();
  for (const p of piles) {
    const row = Math.floor((v(p) - v0) / rowHeight);
    if (!rows.has(row)) rows.set(row, []);
    rows.get(row).push(p);
  }
  const order = [];
  [...rows.keys()].sort((a, b) => a - b).forEach((row, k) => {
    const list = rows.get(row).sort((a, b) => u(a) - u(b));
    order.push(...(k % 2 ? list.reverse() : list));
  });
  return order;
}

const uuid = () => (crypto.randomUUID ? crypto.randomUUID() : `x-${Date.now()}-${Math.round(Math.random() * 1e9)}`);
const ifc = (code) => ({ code, uri: `https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3/class/${code}` });
const r3 = (v) => Math.round(v * 1000) / 1000;

/** A box from (x0, y0, z0) to (x1, y1, z1) as a mesh of triangles. */
function box(x0, y0, z0, x1, y1, z1) {
  const points = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]].map((p) => p.map(r3));
  return { points, faceVertexIndices: [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7] };
}

/**
 * The model of the piles as ordered (IFCX): every pile of the models that has a line of the
 * specification, at its place, its head where the model has it, with the section and the length
 * it is ordered by. Its colour says how the order compares with the design: as designed, longer,
 * shorter, or another section. With an order of driving each pile has its number in it, and a
 * thin line on the ground runs from pile to pile.
 */
export function orderedModel({ piles, lines, match, order, title }) {
  const data = [];
  const root = uuid(), project = uuid(), site = uuid();
  const colours = { same: [0.35, 0.65, 0.35], longer: [0.25, 0.45, 0.85], shorter: [0.9, 0.35, 0.2], section: [0.95, 0.7, 0.15], route: [0.1, 0.1, 0.1] };
  const material = Object.fromEntries(Object.keys(colours).map((k) => [k, uuid()]));
  for (const [key, rgb] of Object.entries(colours)) data.push({ path: material[key], attributes: { "bsi::ifc::presentation::diffuseColor": rgb } });
  const children = {};
  const sequence = new Map((order ?? []).map((p, k) => [p.id, k + 1]));
  const counts = { same: 0, longer: 0, shorter: 0, section: 0, unmatched: 0 };
  for (const p of piles) {
    const line = lines[match[p.type]];
    if (!line) {
      counts.unmatched += 1;
      continue;
    }
    const designed = p.head - p.toe;
    const state = line.width !== p.section ? "section" : Math.abs(line.length - designed) < 0.05 ? "same" : line.length > designed ? "longer" : "shorter";
    counts[state] += 1;
    const half = line.width / 2000, halfDepth = line.depth / 2000;
    const path = uuid();
    const number = sequence.get(p.id);
    children[`Pile_${String(Object.keys(children).length + 1).padStart(3, "0")}`] = path;
    data.push({
      path,
      inherits: { material: material[state] },
      attributes: {
        "bsi::ifc::class": ifc("IfcPile"),
        "bsi::ifc::prop::Name": `${p.tag ? `${p.tag} · ` : ""}${line.width}x${line.depth} L=${line.length.toFixed(2)} m`,
        "openaec::contractor::pile": {
          tag: p.tag, designType: p.type, orderedSection: `${line.width}x${line.depth}`, orderedLength: line.length, strands: `${line.strands} x ${line.strand}`,
          headLevel: r3(p.head), orderedToeLevel: r3(p.head - line.length), designSection: p.section, designLength: r3(designed), designToeLevel: r3(p.toe),
          comparedWithDesign: { same: "as designed", longer: `${(line.length - designed).toFixed(2)} m longer`, shorter: `${(designed - line.length).toFixed(2)} m shorter`, section: `section ${line.width} mm, designed ${p.section} mm` }[state],
          ...(number ? { drivingOrder: number } : {}),
        },
        "usd::usdgeom::mesh": box(p.x - half, p.y - halfDepth, p.head - line.length, p.x + half, p.y + halfDepth, p.head),
      },
    });
  }
  // the route of the rig: a thin strip from pile to pile, on the level of the heads
  if (order?.length > 1) {
    const routed = order.filter((p) => lines[match[p.type]]);
    const points = [], faces = [];
    for (let k = 0; k + 1 < routed.length; k++) {
      const a = routed[k], b = routed[k + 1];
      const dx = b.x - a.x, dy = b.y - a.y, length = Math.hypot(dx, dy) || 1;
      const nx = (-dy / length) * 0.06, ny = (dx / length) * 0.06, z = Math.max(a.head, b.head) + 0.05;
      const at = points.length;
      points.push([a.x + nx, a.y + ny, z], [a.x - nx, a.y - ny, z], [b.x - nx, b.y - ny, z], [b.x + nx, b.y + ny, z]);
      faces.push(at, at + 1, at + 2, at, at + 2, at + 3);
    }
    const route = uuid();
    children.Driving_route = route;
    data.push({ path: route, inherits: { material: material.route }, attributes: { "bsi::ifc::class": ifc("IfcAnnotation"), "bsi::ifc::prop::Name": "Order of driving", "usd::usdgeom::mesh": { points: points.map((p) => p.map(r3)), faceVertexIndices: faces } } });
  }
  data.unshift(
    { path: root, children: { Project: project } },
    { path: project, children: { Site: site }, attributes: { "bsi::ifc::class": ifc("IfcProject"), "bsi::ifc::prop::Name": title } },
    { path: site, children, attributes: { "bsi::ifc::class": ifc("IfcSite"), "bsi::ifc::prop::Name": "Piles as ordered" } },
  );
  const ifcx = { header: { id: uuid(), ifcxVersion: "ifcx_alpha", dataVersion: "1.0.0", author: "Open BIM Platform", timestamp: new Date().toISOString() }, imports: [{ uri: SCHEMA }], schemas: {}, data };
  return { ifcx, counts };
}
