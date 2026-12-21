// The surroundings of a project as one GeoJSON model in the coordinates of its building model,
// lying on the terrain: the large-scale topography (BGT) as coloured areas at the height of the
// national height model (AHN, ground level), the buildings of the register as blocks standing on
// it with their height from the 3D register, the parcels as lines over it.
//   node web/platform/tools/surroundings.mjs <originX> <originY> <rotationDeg> <levelNap> <radius> <out.geojson>
import { writeFileSync } from "node:fs";
import { inflateSync } from "node:zlib";
const [ox, oy, rot, level, radius] = process.argv.slice(2, 7).map(Number);
const out = process.argv[7];
const a = (rot * Math.PI) / 180, cos = Math.cos(a), sin = Math.sin(a);
const centre = [ox + 45 * cos - 15 * sin, oy + 45 * sin + 15 * cos];
const box = [Math.floor(centre[0] - radius), Math.floor(centre[1] - radius), Math.ceil(centre[0] + radius), Math.ceil(centre[1] + radius)];
const bbox = box.join(",");
const crs = encodeURIComponent("http://www.opengis.net/def/crs/EPSG/0/28992");
const r3 = (v) => Math.round(v * 1000) / 1000;

// ---- the height model: ground level, a value every two metres
const tiff = Buffer.from(await (await fetch(`https://service.pdok.nl/rws/ahn/wcs/v1_0?service=WCS&version=2.0.1&request=GetCoverage&coverageId=dtm_05m&format=image/tiff&subset=x(${box[0] - 4},${box[2] + 4})&subset=y(${box[1] - 4},${box[3] + 4})&scalefactor=0.25`)).arrayBuffer());
const le = tiff.toString("latin1", 0, 2) === "II";
const u16 = (o) => (le ? tiff.readUInt16LE(o) : tiff.readUInt16BE(o)), u32 = (o) => (le ? tiff.readUInt32LE(o) : tiff.readUInt32BE(o)), f64 = (o) => (le ? tiff.readDoubleLE(o) : tiff.readDoubleBE(o));
const tags = {};
{ const ifd = u32(4); for (let i = 0; i < u16(ifd); i++) { const o = ifd + 2 + i * 12; tags[u16(o)] = { type: u16(o + 2), count: u32(o + 4), at: o + 8 }; } }
const value = (t) => (tags[t].type === 3 ? u16(tags[t].at) : u32(tags[t].at));
const list = (t) => { const g = tags[t], size = g.type === 3 ? 2 : 4, base = g.count * size <= 4 ? g.at : u32(g.at); return Array.from({ length: g.count }, (_, i) => (size === 2 ? u16(base + i * 2) : u32(base + i * 4))); };
const [W, H, rowsPerStrip] = [value(256), value(257), value(278)];
if (value(259) !== 8 || value(258) !== 32 || value(317) !== 3) throw new Error("the height raster is not the deflate float raster expected");
const scale = [f64(u32(tags[33550].at)), f64(u32(tags[33550].at) + 8)], tie = [3, 4].map((k) => f64(u32(tags[33922].at) + k * 8));
const grid = new Float32Array(W * H);
const offsets = list(273), sizes = list(279);
for (let s = 0; s < offsets.length; s++) {
  const raw = inflateSync(tiff.subarray(offsets[s], offsets[s] + sizes[s]));
  const rows = Math.min(rowsPerStrip, H - s * rowsPerStrip);
  for (let r = 0; r < rows; r++) {
    const row = raw.subarray(r * W * 4, (r + 1) * W * 4);
    for (let i = 1; i < row.length; i++) row[i] = (row[i] + row[i - 1]) & 255;
    for (let i = 0; i < W; i++) grid[(s * rowsPerStrip + r) * W + i] = Buffer.from([row[i], row[W + i], row[2 * W + i], row[3 * W + i]]).readFloatBE(0);
  }
}
// where the model has no ground (water, under buildings): the mean of what lies around, spreading inward
const known = (v) => Number.isFinite(v) && v > -100 && v < 400;
let missing = 0; for (let i = 0; i < grid.length; i++) if (!known(grid[i])) { grid[i] = NaN; missing++; }
for (let pass = 0; pass < 400 && missing > 0; pass++) {
  const next = grid.slice();
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    if (!Number.isNaN(grid[y * W + x])) continue;
    let sum = 0, n = 0;
    for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) { const v = grid[(y + dy) * W + x + dx]; if (x + dx >= 0 && x + dx < W && y + dy >= 0 && y + dy < H && !Number.isNaN(v)) { sum += v; n++; } }
    if (n) { next[y * W + x] = sum / n; missing--; }
  }
  grid.set(next);
}
/** Ground level (NAP) at a point in RD, between the four values around it. */
const nap = (p) => {
  const fx = Math.min(W - 1.001, Math.max(0, (p[0] - tie[0]) / scale[0] - 0.5)), fy = Math.min(H - 1.001, Math.max(0, (tie[1] - p[1]) / scale[1] - 0.5));
  const x = Math.floor(fx), y = Math.floor(fy), u = fx - x, v = fy - y;
  return grid[y * W + x] * (1 - u) * (1 - v) + grid[y * W + x + 1] * u * (1 - v) + grid[(y + 1) * W + x] * (1 - u) * v + grid[(y + 1) * W + x + 1] * u * v;
};
const local = (p, z) => { const dx = p[0] - ox, dy = p[1] - oy; return [r3(dx * cos + dy * sin), r3(-dx * sin + dy * cos), r3(z - level)]; };
/** A ring with a point at most every `step` metres, so that it follows the ground. */
const dense = (ring, step = 4) => ring.flatMap((p, i) => {
  if (i + 1 >= ring.length) return [p];
  const q = ring[i + 1], n = Math.max(1, Math.ceil(Math.hypot(q[0] - p[0], q[1] - p[1]) / step));
  return Array.from({ length: n }, (_, k) => [p[0] + ((q[0] - p[0]) * k) / n, p[1] + ((q[1] - p[1]) * k) / n]);
});
const draped = (ring, lift) => dense(ring).map((q) => local(q, nap(q) + lift));

async function all(url, prefix, pages = 12) {
  const items = [];
  for (let k = 0; k < pages && url; k++) {
    const answer = await (await fetch(url)).json();
    items.push(...(answer.features ?? []));
    const next = (answer.links ?? []).find((l) => l.rel === "next")?.href;
    url = next && next.startsWith(prefix) ? next : null;
  }
  return items;
}
const features = [{ type: "Feature", geometry: { type: "Point", coordinates: local([ox, oy], nap([ox, oy])) }, properties: { name: "Model origin", source: "the zero of the building model", rd: `${ox} ${oy}`, groundNap: r3(nap([ox, oy])) } }];
const rings = (geometry) => (geometry.type === "Polygon" ? [geometry.coordinates] : geometry.type === "MultiPolygon" ? geometry.coordinates : []);
const BGT = [["wegdeel", "#8c8c8c", "Road"], ["ondersteunendwegdeel", "#b9b49f", "Roadside"], ["waterdeel", "#6fa8dc", "Water"], ["begroeidterreindeel", "#8fbf7a", "Vegetation"], ["onbegroeidterreindeel", "#d6cba3", "Bare ground"]];
const counts = {};
for (const [collection, fill, kind] of BGT) {
  const base = `https://api.pdok.nl/kadaster/bgt/ogc/v1/collections/${collection}/items`;
  const items = (await all(`${base}?f=json&limit=1000&bbox=${bbox}&bbox-crs=${crs}&crs=${crs}`, base)).filter((f) => f.properties.eind_registratie == null);
  counts[kind] = items.length;
  for (const item of items) for (const polygon of rings(item.geometry)) {
    const p = item.properties;
    const name = [p.functie, p.fysiek_voorkomen, p.type, p.plus_type].find((v) => v && v !== "waardeOnbekend") ?? kind;
    // water lies a little under its banks
    features.push({ type: "Feature", geometry: { type: "Polygon", coordinates: polygon.map((ring) => draped(ring, kind === "Water" ? -0.3 : 0)) }, properties: { name, kind, fill, source: "BGT (PDOK), height AHN", functie: p.functie ?? "", fysiek: p.fysiek_voorkomen ?? "", id: p.lokaal_id ?? "" } });
  }
}
// the buildings that stand, each on the ground at its place, with its height
const bagBase = "https://api.pdok.nl/kadaster/bag/ogc/v2/collections/pand/items";
const buildings = (await all(`${bagBase}?f=json&limit=1000&bbox=${bbox}&bbox-crs=${crs}&crs=${crs}`, bagBase)).filter((f) => /^Pand in gebruik/.test(f.properties.status ?? ""));
const heightBase = "https://api.3dbag.nl/collections/pand/items";
const heights = new Map();
for (const feature of await all(`${heightBase}?limit=100&bbox=${bbox}`, heightBase, 40)) for (const [id, object] of Object.entries(feature.CityObjects ?? {})) {
  const at = object.attributes ?? {};
  const roof = at.b3_h_dak_70p ?? at.b3_h_dak_max;
  if (typeof roof === "number" && typeof at.b3_h_maaiveld === "number" && roof - at.b3_h_maaiveld > 0.5) heights.set(id.split(".").pop(), Math.round((roof - at.b3_h_maaiveld) * 100) / 100);
}
let high = 0;
for (const item of buildings) for (const polygon of rings(item.geometry)) {
  const p = item.properties, height = heights.get(p.identificatie);
  if (height) high++;
  const ground = Math.min(...polygon[0].map(nap));
  features.push({ type: "Feature", geometry: { type: "Polygon", coordinates: polygon.map((ring) => ring.map((q) => local(q, ground + 0.02))) }, properties: { name: `Pand ${p.identificatie}`, kind: "Building", ...(height ? { height } : {}), fill: "#c9a27e", source: "BAG (PDOK), height 3D register, ground AHN", bouwjaar: p.bouwjaar ?? "", status: p.status ?? "", groundNap: r3(ground) } });
}
counts.Buildings = buildings.length;
counts["Buildings with a height"] = high;
const parcelBase = "https://api.pdok.nl/kadaster/brk-kadastrale-kaart/ogc/v1/collections/perceel/items";
const parcels = await all(`${parcelBase}?f=json&limit=1000&bbox=${bbox}&bbox-crs=${crs}&crs=${crs}`, parcelBase);
counts.Parcels = parcels.length;
for (const item of parcels) {
  const p = item.properties;
  const name = [p.akr_kadastrale_gemeente_code_waarde, p.sectie, p.perceelnummer].filter(Boolean).join(" ");
  features.push({ type: "Feature", geometry: { type: "MultiLineString", coordinates: rings(item.geometry).flat().map((ring) => draped(ring, 0.1)) }, properties: { name: `Perceel ${name}`, kind: "Parcel", stroke: "#b03a2e", source: "BRK Kadastrale kaart (PDOK), height AHN" } });
}
writeFileSync(out, JSON.stringify({ type: "FeatureCollection", crs: { type: "name", properties: { name: "Project metres (from EPSG:28992)" } }, features }));
let lo = Infinity, hi = -Infinity; for (const v of grid) { if (v < lo) lo = v; if (v > hi) hi = v; }
const under = []; for (let x = 5; x < 94; x += 15) for (let y = 3; y < 31; y += 12) under.push(nap([ox + x * cos - y * sin, oy + x * sin + y * cos]));
console.log(JSON.stringify({ out, features: features.length, counts, raster: [W, H], napRange: [r3(lo), r3(hi)], groundUnderHall: [r3(Math.min(...under)), r3(Math.max(...under))], unfilled: missing }));
