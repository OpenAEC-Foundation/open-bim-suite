import React from "react";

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
      <rect x={left} y={top} width={width} height={height} className="frame" />
      <path d={line(cpt.rf, rfX)} className="rf" />
      <path d={line(cpt.qc, qcX)} className="qc" />
    </svg>
  );
}

/** The pane of a CPT: what it is, its graph, and the way to its report. */
export default function Cpt({ cpt, onReport }) {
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
      </dl>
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
