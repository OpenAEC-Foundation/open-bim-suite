import React, { useEffect, useRef, useState } from "react";

// A CPT (cone penetration test) of a subsurface model: what Open Geotechniek Studio writes on a
// borehole of its export to the platform. The viewer gives the attributes of the selected element
// flat, an object's fields as `name::field`: the test itself (`ogs::cpt::*`), its measured series
// (`ogs::cpt::qc::depth`, `ogs::cpt::qc::value`, the same for the friction ratio `rf`) and the
// report that comes with it (`openaec::document::path`, a file beside the model).

const list = (text) => {
  try {
    const values = JSON.parse(text ?? "[]");
    return Array.isArray(values) ? values.map(Number) : [];
  } catch {
    return [];
  }
};
const number = (text) => (text === undefined || text === "" ? null : Number(text));

/** The CPT of a selection, or null when what is selected is no CPT. */
export function cptOf(selection) {
  const p = selection?.properties;
  if (!p || p["ogs::cpt::id"] === undefined) return null;
  const series = (name) => ({ depth: list(p[`ogs::cpt::${name}::depth`]), value: list(p[`ogs::cpt::${name}::value`]) });
  return {
    id: String(p["ogs::cpt::id"]),
    name: String(p.Name ?? p["ogs::cpt::id"]),
    date: String(p["ogs::cpt::date"] ?? ""),
    by: String(p["ogs::cpt::equipment"] ?? ""),
    x: number(p["ogs::cpt::xRd"]),
    y: number(p["ogs::cpt::yRd"]),
    ground: number(p["ogs::cpt::groundLevelNap"]) ?? 0,
    depth: number(p["ogs::cpt::finalDepth"]) ?? 0,
    qc: series("qc"),
    rf: series("rf"),
    report: p["openaec::document::path"] ? { label: String(p["openaec::document::label"] ?? "CPT report"), path: String(p["openaec::document::path"]) } : null,
  };
}

/** The layer of a CPT that is selected: a piece of its column in the subsurface model. */
export function layerOf(selection) {
  const p = selection?.properties;
  if (!p || p["ogs::cpt::layer::cptId"] === undefined) return null;
  return { cptId: String(p["ogs::cpt::layer::cptId"]), soil: String(p["ogs::cpt::layer::soil"] ?? p.Name ?? ""), top: number(p["ogs::cpt::layer::topNap"]), bottom: number(p["ogs::cpt::layer::bottomNap"]) };
}

// the subsurface models read so far, by address
const read = new Map();
/** The CPT with this id out of a subsurface model file, or null when the file has none. */
export async function cptFromModel(url, cptId) {
  if (!read.has(url)) read.set(url, fetch(url).then((r) => (r.ok ? r.json() : null)).catch(() => null));
  const model = await read.get(url);
  const node = model?.data?.find((n) => n.attributes?.["ogs::cpt"] && String(n.attributes["ogs::cpt"].id) === String(cptId));
  if (!node) return null;
  const a = node.attributes, c = a["ogs::cpt"], doc = a["openaec::document"];
  const series = (s) => ({ depth: (s?.depth ?? []).map(Number), value: (s?.value ?? []).map(Number) });
  return {
    id: String(c.id),
    name: String(a["bsi::ifc::prop::Name"] ?? a["bsi::ifc::prop::name"] ?? c.id),
    date: String(c.date ?? ""),
    by: String(c.equipment ?? ""),
    x: c.xRd ?? null,
    y: c.yRd ?? null,
    ground: c.groundLevelNap ?? 0,
    depth: c.finalDepth ?? 0,
    qc: series(a["ogs::cpt::qc"]),
    rf: series(a["ogs::cpt::rf"]),
    report: doc?.path ? { label: String(doc.label ?? "CPT report"), path: String(doc.path) } : null,
  };
}

const fixed = (v, digits = 2) => (v === null || !Number.isFinite(v) ? "–" : v.toFixed(digits));

/** The cone resistance (from the left) and the friction ratio (from the right) against the level. */
function Chart({ cpt }) {
  const W = 276, H = 560, left = 34, right = 8, top = 30, bottom = 8;
  const width = W - left - right, height = H - top - bottom;
  const deepest = Math.max(cpt.depth, ...cpt.qc.depth, 1);
  const y = (depth) => top + (depth / deepest) * height;
  const qcMax = 30, rfMax = 10;
  const line = (series, x) => series.depth.map((d, i) => `${i === 0 ? "M" : "L"}${x(series.value[i]).toFixed(1)},${y(d).toFixed(1)}`).join("");
  const qcX = (v) => left + (Math.min(Math.max(v, 0), qcMax) / qcMax) * width;
  // the friction ratio is drawn from the right, over the right third
  const rfX = (v) => left + width - (Math.min(Math.max(v, 0), rfMax) / rfMax) * (width / 3);
  // a line every metre of level, a number every five
  const first = Math.ceil(cpt.ground - deepest), last = Math.floor(cpt.ground);
  const levels = [];
  for (let nap = last; nap >= first; nap--) levels.push(nap);
  return (
    <svg className="cpt-chart" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`Cone resistance and friction ratio of ${cpt.name}`}>
      <text x={left} y={10} className="qc">qc [MPa]</text>
      <text x={W - right} y={10} textAnchor="end" className="rf">Rf [%]</text>
      {[0, 10, 20].map((v) => (
        <g key={v}>
          <line x1={qcX(v)} y1={top} x2={qcX(v)} y2={H - bottom} className="grid" />
          <text x={qcX(v)} y={24} textAnchor={v === 0 ? "start" : "middle"} className="qc">{v}</text>
        </g>
      ))}
      {[5, 10].map((v) => (
        <text key={v} x={rfX(v)} y={24} textAnchor="middle" className="rf">{v}</text>
      ))}
      {levels.map((nap) => (
        <g key={nap}>
          <line x1={left} y1={y(cpt.ground - nap)} x2={W - right} y2={y(cpt.ground - nap)} className={nap % 5 === 0 ? "grid strong" : "grid"} />
          {nap % 5 === 0 && <text x={left - 4} y={y(cpt.ground - nap) + 3} textAnchor="end">{nap}</text>}
        </g>
      ))}
      {cpt.layer && cpt.layer.top !== null && cpt.layer.bottom !== null && (
        <rect x={left} y={y(cpt.ground - cpt.layer.top)} width={width} height={Math.max(2, y(cpt.ground - cpt.layer.bottom) - y(cpt.ground - cpt.layer.top))} className="picked-layer" />
      )}
      <rect x={left} y={top} width={width} height={height} className="frame" />
      <path d={line(cpt.rf, rfX)} className="rf" />
      <path d={line(cpt.qc, qcX)} className="qc" />
    </svg>
  );
}

/** The pane of a CPT: what it is, its graph, and the way to its report. */
/** The CPTs of a subsurface model (its file): their ids and names, in the order of their names. */
export async function cptsOfModel(url) {
  const text = await fetch(url).then((r) => (r.ok ? r.json() : null)).catch(() => null);
  return (text?.data ?? [])
    .filter((n) => n.attributes?.["ogs::cpt"])
    .map((n) => ({ id: String(n.attributes["ogs::cpt"].id ?? ""), name: String(n.attributes["bsi::ifc::prop::Name"] ?? n.attributes["bsi::ifc::prop::name"] ?? n.attributes["ogs::cpt"].id ?? "") }))
    .sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
}

/**
 * The CPTs of the subsurface models that are shown, to pick one without finding it in the ground:
 * picking selects it in the view, and its graph shows among its properties.
 */
export function CptList({ files, run, ready }) {
  const [cpts, setCpts] = useState([]);
  const cache = useRef(new Map());
  const key = files.join("|");
  useEffect(() => {
    let live = true;
    // Only keep the small list of names, never the full model JSON.
    const lists = files.map((file) => {
      if (!cache.current.has(file)) {
        cache.current.set(file, cptsOfModel(file).then((list) => list.map((c) => ({ ...c, file }))));
      }
      return cache.current.get(file);
    });
    Promise.all(lists).then((all) => live && setCpts(all.flat()));
    return () => {
      live = false;
    };
  }, [key]);
  if (cpts.length === 0) return null;
  const pick = async (cpt) => {
    const answer = await run("find_elements", { text: cpt.name, details: true, limit: 200 }).catch(() => null);
    const element = (answer?.elements ?? []).find((e) => String(e.properties?.["ogs::cpt::id"] ?? "") === cpt.id);
    if (!element) return;
    await run("select", { ids: [element.id] }).catch(() => null);
    await run("zoom_to", { target: "selection" }).catch(() => null);
  };
  return (
    <div className="cpt-list">
      <h3>CPTs ({cpts.length})</h3>
      <div className="cpt-picks">
        {cpts.map((c) => (
          <button key={`${c.file}/${c.id}`} disabled={!ready} onClick={() => pick(c)} title={`Select CPT ${c.name} and show its graph`}>
            {c.name}
          </button>
        ))}
      </div>
    </div>
  );
}

export default function Cpt({ cpt, onReport, onView }) {
  return (
    <div className="cpt">
      <p className="picked">CPT {cpt.name}</p>
      <dl className="properties">
        <dt>Date</dt>
        <dd>{cpt.date || "–"}</dd>
        <dt>By</dt>
        <dd>{cpt.by || "–"}</dd>
        <dt>Ground level</dt>
        <dd>NAP {cpt.ground >= 0 ? "+" : ""}{fixed(cpt.ground)} m</dd>
        <dt>Depth</dt>
        <dd>{fixed(cpt.depth)} m</dd>
        <dt>RD x, y</dt>
        <dd>{fixed(cpt.x)}, {fixed(cpt.y)}</dd>
        {cpt.layer && (
          <>
            <dt>Picked layer</dt>
            <dd>{cpt.layer.soil || "–"}, NAP {fixed(cpt.layer.top)} to {fixed(cpt.layer.bottom)} m</dd>
          </>
        )}
      </dl>
      <button className="cpt-report" onClick={onView} title="The graph over the view, to zoom in and read values">
        View the CPT
      </button>
      {cpt.report && (
        <button className="cpt-report" onClick={() => onReport(cpt.report)}>
          Open the CPT report
        </button>
      )}
      <p className="hint">Level in m NAP</p>
      <Chart cpt={cpt} />
    </div>
  );
}

// The CPT to work in, over the view: the cone resistance and the friction ratio against the
// level, the whole width of the view. The wheel zooms on the level under the pointer, a drag moves
// along it, a double click shows all again. Under the pointer the level, the depth and what was
// measured there are read; a click keeps that reading in the list beside the graph.
export function CptViewer({ cpt }) {
  const deepest = Math.max(cpt.depth, ...cpt.qc.depth, 1);
  const [range, setRange] = React.useState([0, deepest]);
  const [at, setAt] = React.useState(null);
  const [kept, setKept] = React.useState([]);
  const [size, setSize] = React.useState([900, 600]);
  const box = React.useRef(null);
  const drag = React.useRef(null);
  React.useEffect(() => {
    setRange([0, deepest]);
    setKept([]);
    setAt(null);
  }, [cpt.id]);
  React.useEffect(() => {
    if (!box.current) return undefined;
    const watch = new ResizeObserver(([entry]) => setSize([Math.max(300, entry.contentRect.width), Math.max(240, entry.contentRect.height)]));
    watch.observe(box.current);
    return () => watch.disconnect();
  }, []);
  const [W, H] = size;
  const left = 52, right = 16, top = 34, bottom = 14;
  const width = W - left - right, height = H - top - bottom;
  const [d0, d1] = range;
  const y = (depth) => top + ((depth - d0) / (d1 - d0)) * height;
  const depthAt = (py) => d0 + ((py - top) / height) * (d1 - d0);
  // the cone resistance runs to the next ten above the largest in sight (30 MPa at the least)
  const inSight = (series) => series.value.filter((_, i) => series.depth[i] >= d0 && series.depth[i] <= d1);
  const qcMax = Math.max(30, Math.ceil(Math.max(0, ...inSight(cpt.qc)) / 10) * 10);
  const rfMax = 10;
  const qcX = (v) => left + (Math.min(Math.max(v, 0), qcMax) / qcMax) * width;
  const rfX = (v) => left + width - (Math.min(Math.max(v, 0), rfMax) / rfMax) * (width / 4);
  const line = (series, x) => {
    let d = "";
    for (let i = 0; i < series.depth.length; i++) {
      const depth = series.depth[i];
      if (depth < d0 - 0.5 || depth > d1 + 0.5) continue;
      d += `${d ? "L" : "M"}${x(series.value[i]).toFixed(1)},${y(depth).toFixed(1)}`;
    }
    return d;
  };
  // the value of a series at a depth: that of the nearest sample
  const valueAt = (series, depth) => {
    if (series.depth.length === 0) return null;
    let lo = 0, hi = series.depth.length - 1;
    while (hi - lo > 1) {
      const mid = (lo + hi) >> 1;
      if (series.depth[mid] < depth) lo = mid;
      else hi = mid;
    }
    const i = Math.abs(series.depth[lo] - depth) <= Math.abs(series.depth[hi] - depth) ? lo : hi;
    return Math.abs(series.depth[i] - depth) > 0.25 ? null : series.value[i];
  };
  const reading = (depth) => ({ depth, nap: cpt.ground - depth, qc: valueAt(cpt.qc, depth), rf: valueAt(cpt.rf, depth) });
  const clamp = (a, b) => {
    const span = Math.min(Math.max(b - a, 0.5), deepest);
    const start = Math.min(Math.max(a, 0), deepest - span);
    return [start, start + span];
  };
  const pointer = (e) => {
    const r = box.current.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  };
  const onWheel = (e) => {
    const [, py] = pointer(e);
    const about = depthAt(py);
    const factor = e.deltaY < 0 ? 0.8 : 1.25;
    setRange(clamp(about - (about - d0) * factor, about + (d1 - about) * factor));
  };
  const onMove = (e) => {
    const [, py] = pointer(e);
    if (drag.current) {
      const moved = ((drag.current.y - py) / height) * (drag.current.range[1] - drag.current.range[0]);
      if (Math.abs(drag.current.y - py) > 3) drag.current.moved = true;
      setRange(clamp(drag.current.range[0] + moved, drag.current.range[1] + moved));
    }
    const depth = depthAt(py);
    setAt(depth >= d0 && depth <= d1 && depth <= deepest ? reading(depth) : null);
  };
  // the lines of level: a step that gives some ten of them in sight
  const span = d1 - d0;
  const step = [0.1, 0.2, 0.5, 1, 2, 5].find((s) => span / s <= 14) ?? 10;
  const levels = [];
  for (let nap = Math.floor((cpt.ground - d0) / step) * step; nap >= cpt.ground - d1; nap -= step) levels.push(Math.round(nap * 10) / 10);
  const number = (v, digits = 2) => (v === null || v === undefined || !Number.isFinite(v) ? "–" : v.toFixed(digits));
  return (
    <div className="cpt-viewer">
      <div
        className="cpt-viewer-graph"
        ref={box}
        onWheel={onWheel}
        onMouseMove={onMove}
        onMouseLeave={() => {
          setAt(null);
          drag.current = null;
        }}
        onMouseDown={(e) => {
          drag.current = { y: pointer(e)[1], range, moved: false };
        }}
        onMouseUp={() => {
          if (drag.current && !drag.current.moved && at) setKept((list) => [...list, at]);
          drag.current = null;
        }}
        onDoubleClick={() => setRange([0, deepest])}
      >
        <svg className="cpt-chart large" width={W} height={H} role="img" aria-label={`Cone resistance and friction ratio of ${cpt.name}`}>
          <text x={left} y={12} className="qc">qc [MPa]</text>
          <text x={W - right} y={12} textAnchor="end" className="rf">Rf [%]</text>
          <text x={4} y={12}>m NAP</text>
          {Array.from({ length: qcMax / 10 }, (_, k) => k * 10).map((v) => (
            <g key={v}>
              <line x1={qcX(v)} y1={top} x2={qcX(v)} y2={H - bottom} className="grid" />
              <text x={qcX(v)} y={28} textAnchor={v === 0 ? "start" : "middle"} className="qc">{v}</text>
            </g>
          ))}
          {[5, 10].map((v) => (
            <text key={v} x={rfX(v)} y={28} textAnchor="middle" className="rf">{v}</text>
          ))}
          {levels.map((nap) => (
            <g key={nap}>
              <line x1={left} y1={y(cpt.ground - nap)} x2={W - right} y2={y(cpt.ground - nap)} className="grid" />
              <text x={left - 6} y={y(cpt.ground - nap) + 3} textAnchor="end">{nap.toFixed(step < 1 ? 1 : 0)}</text>
            </g>
          ))}
          <clipPath id="cpt-clip">
            <rect x={left} y={top} width={width} height={height} />
          </clipPath>
          <g clipPath="url(#cpt-clip)">
            <path d={line(cpt.rf, rfX)} className="rf" />
            <path d={line(cpt.qc, qcX)} className="qc" />
            {kept.map((k, i) => (
              <line key={i} x1={left} y1={y(k.depth)} x2={W - right} y2={y(k.depth)} className="kept" />
            ))}
            {at && <line x1={left} y1={y(at.depth)} x2={W - right} y2={y(at.depth)} className="cursor" />}
            {at && at.qc !== null && <circle cx={qcX(at.qc)} cy={y(at.depth)} r={3} className="qc-dot" />}
          </g>
          <rect x={left} y={top} width={width} height={height} className="frame" />
        </svg>
      </div>
      <aside className="cpt-viewer-side">
        <h3>Under the pointer</h3>
        <dl className="properties">
          <dt>Level</dt>
          <dd>{at ? `NAP ${at.nap >= 0 ? "+" : ""}${number(at.nap)} m` : "–"}</dd>
          <dt>Depth</dt>
          <dd>{at ? `${number(at.depth)} m` : "–"}</dd>
          <dt>qc</dt>
          <dd>{at ? `${number(at.qc)} MPa` : "–"}</dd>
          <dt>Rf</dt>
          <dd>{at ? `${number(at.rf, 1)} %` : "–"}</dd>
        </dl>
        <h3>Kept readings ({kept.length})</h3>
        {kept.length === 0 && <p className="hint">Click in the graph to keep a reading.</p>}
        {kept.length > 0 && (
          <table className="cpt-kept">
            <thead>
              <tr>
                <th>m NAP</th>
                <th>qc</th>
                <th>Rf</th>
              </tr>
            </thead>
            <tbody>
              {kept.map((k, i) => (
                <tr key={i}>
                  <td>{number(k.nap)}</td>
                  <td>{number(k.qc)}</td>
                  <td>{number(k.rf, 1)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        {kept.length > 0 && <button onClick={() => setKept([])}>Clear</button>}
        <p className="hint">Wheel: zoom on the level. Drag: move. Double click: all of it.</p>
      </aside>
    </div>
  );
}
