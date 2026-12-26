import { Group, Large, PageTools } from "./Ribbon.jsx";
import React, { useState } from "react";
import ServerChecks from "./ServerChecks.jsx";
import { writeBcf } from "./bcf.js";
import { download, putFile } from "./files.js";
import { ofClashes } from "./findings.js";
import { broughtIn, readIssues, withIssues } from "./remarks.js";
import { atLeast } from "./store.js";
import { withReports } from "./project.js";

// Checking the models of a project. The procedure says which checks belong to the project; the
// clash check runs on the models that show: every element of one model against every element of
// another. The page finds the pairs whose boxes reach into each other; the viewer then says of
// each pair whether the elements themselves do, from their triangles, and how deep. A clash is a
// pair that runs through each other by more than the tolerance. A member in a wall, a floor or a
// roof is told apart from the rest: that is where a structure is let into the building, to be
// looked at but seldom a fault. The outcome is kept as a report of the project, with the elements
// it names, so it opens from the model again.

const id = () => (crypto.randomUUID ? crypto.randomUUID() : `k-${Date.now()}-${Math.round(Math.random() * 1e6)}`);

/**
 * Every element of the models shown, with its box and the model it is of, read a thousand at a
 * time. Where one model shows alone its elements do not say whose they are: they are `alone`'s.
 */
async function elementsShown(run, alone) {
  const all = [];
  for (let offset = 0; offset < 200000; offset += 1000) {
    const answer = await run("find_elements", { details: true, limit: 1000, offset, shown: true });
    const list = answer?.elements ?? [];
    all.push(...list.filter((e) => e.bounds?.min).map((e) => ({ id: e.id, name: String(e.properties?.Name ?? ""), type: String(e.properties?.IfcType ?? e.properties?.category ?? ""), globalId: String(e.properties?.GlobalId ?? ""), model: String(e.properties?.SourceModel ?? alone), min: e.bounds.min, max: e.bounds.max })));
    if (list.length < 1000) break;
  }
  return all;
}

/** The pairs of `a` and `b` whose boxes reach into each other by more than `tolerance` (m) on every axis. */
export function boxClashes(a, b, tolerance, most = 20000) {
  const sorted = [...b].sort((p, q) => p.min[0] - q.min[0]);
  const pairs = [];
  for (const one of a) {
    for (const other of sorted) {
      if (other.min[0] > one.max[0] - tolerance) break;
      const reach = [0, 1, 2].map((k) => Math.min(one.max[k], other.max[k]) - Math.max(one.min[k], other.min[k]));
      if (reach.every((r) => r > tolerance) && (one.globalId === "" || one.globalId !== other.globalId)) pairs.push({ a: one, b: other, reach, depth: Math.min(...reach), volume: reach[0] * reach[1] * reach[2] });
    }
  }
  pairs.sort((p, q) => q.depth - p.depth);
  return { total: pairs.length, pairs: pairs.slice(0, most) };
}

/** What a clash is of: a member let into a wall, a floor or a roof, or two things in each other's way. */
const LET_IN = /wall|slab|roof|covering|curtain/i;
export const kindOf = (pair) => (LET_IN.test(pair.a.type) || LET_IN.test(pair.b.type) ? "In a wall, floor or roof" : "Hard clash");
// more than these is a report, not a list of things to do
const MOST_REMARKS = 200;
const KINDS = ["Hard clash", "In a wall, floor or roof"];

/**
 * Of the pairs whose boxes meet, those whose elements really run through each other by more than
 * the tolerance, as the viewer reads it from their triangles. A viewer that cannot say leaves the
 * pairs as they are, and `exact` false.
 */
async function proven(run, pairs, tolerance) {
  const out = [];
  for (let k = 0; k < pairs.length; k += 500) {
    const part = pairs.slice(k, k + 500);
    const answer = await run("clash_pairs", { pairs: part.map((p) => [p.a.id, p.b.id]) }).catch(() => null);
    if (!answer?.pairs) return { exact: false, pairs };
    answer.pairs.forEach((met, i) => {
      if ((met.crossing || met.inside) && met.depth > tolerance) out.push({ ...part[i], depth: met.depth, inside: met.inside, at: met.at });
    });
  }
  out.sort((p, q) => q.depth - p.depth);
  return { exact: true, pairs: out };
}

const mm = (v) => `${Math.round(v * 1000)} mm`;
const escape = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

export default function Checking({ project, role, checks, setChecks, partyOf, run, ready, keep, onShow, user = "", showElements }) {
  const edit = atLeast(role, "beheerder");
  const may = atLeast(role, "bijdrager");
  const toggle = (checkId) => setChecks((c) => ({ ...c, list: c.list.map((x) => (x.id === checkId ? { ...x, on: !x.on } : x)) }));
  const [models, setModels] = useState(null);
  const [pick, setPick] = useState({ a: "", b: "", tolerance: "10", skipMarkers: true });
  const [outcome, setOutcome] = useState(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState(null);
  const [kind, setKind] = useState("Hard clash");

  const readModels = async () => {
    const answer = await run("list_models").catch(() => null);
    const names = (answer?.models ?? []).filter((m) => m.visible !== false).map((m) => m.file ?? m.name).filter(Boolean);
    setModels(names);
    setPick((p) => ({ ...p, a: names.includes(p.a) ? p.a : names[0] ?? "", b: names.includes(p.b) ? p.b : names[1] ?? names[0] ?? "" }));
  };
  const check = async () => {
    setBusy(true);
    setNote(null);
    setOutcome(null);
    try {
      const tolerance = Math.max(0, Number(String(pick.tolerance).replace(",", ".")) || 0) / 1000;
      const real = (e) => !pick.skipMarkers || !/proxy|annotation|grid|space|opening/i.test(e.type);
      const shown = (await elementsShown(run, models.length === 1 ? models[0] : "")).filter(real);
      const a = shown.filter((e) => e.model === pick.a);
      const b = pick.a === pick.b ? a : shown.filter((e) => e.model === pick.b);
      if (a.length === 0 || b.length === 0) setNote(`No elements found of ${a.length === 0 ? pick.a : pick.b}: the models of what shows are ${[...new Set(shown.map((e) => e.model))].join(", ") || "not known"}.`);
      const found = boxClashes(a, b, tolerance);
      // a model against itself: each pair once
      const boxes = pick.a === pick.b ? found.pairs.filter((p) => p.a.id < p.b.id) : found.pairs;
      const shapes = await proven(run, boxes, tolerance);
      const pairs = shapes.pairs.map((p) => ({ ...p, kind: kindOf(p) }));
      setOutcome({ a: pick.a, b: pick.b, tolerance, counted: [a.length, b.length], boxes: boxes.length, exact: shapes.exact, total: pairs.length, pairs, date: new Date().toISOString().slice(0, 10) });
      setKind(pairs.some((p) => p.kind === KINDS[0]) ? KINDS[0] : pairs.length ? KINDS[1] : KINDS[0]);
    } catch (e) {
      setNote(`The check could not run: ${e?.message ?? "the viewer does not answer"}`);
    }
    setBusy(false);
  };
  const show = async (pair) => {
    await run("select", { ids: [pair.a.id, pair.b.id] });
    onShow();
    // once the view is back on the page: it has no size while a sheet lies over it
    setTimeout(() => run("zoom_to", { target: "selection" }), 400);
  };
  // the clashes that are listed, as remarks of the project or as a BCF file for another program
  const listed = (outcome?.pairs ?? []).filter((p) => p.kind === kind);
  const asRemarks = () => ofClashes(outcome, listed.slice(0, MOST_REMARKS), user, new Date().toISOString().slice(0, 10));
  const remarks = async () => {
    const { issues, added, updated } = broughtIn(readIssues(project.source), asRemarks());
    if (added + updated === 0) return setNote("These clashes are in the remarks as they are.");
    if (await keep(withIssues(project.source, issues), { label: "the remarks of a check" })) setNote(`In the remarks beside the model: ${added} new, ${updated} brought up to date${listed.length > MOST_REMARKS ? `; the ${MOST_REMARKS} deepest of ${listed.length}` : ""}.`);
  };
  const bcf = () => download(`${project.number || project.id} clashes ${outcome.date}.bcfzip`, writeBcf(asRemarks().map((i) => ({ ...i, at: i.world })), `${project.number} ${project.name}`.trim()), "application/octet-stream");
  // the outcome as a page of its own in the folder of the project, and as a report of the project
  const save = async () => {
    setBusy(true);
    try {
      const row = (p, k) => `<tr><td>${k + 1}</td><td>${escape(p.a.name)}<br><small>${escape(p.a.type)} ${escape(p.a.globalId)}</small></td><td>${escape(p.b.name)}<br><small>${escape(p.b.type)} ${escape(p.b.globalId)}</small></td><td>${mm(p.depth)}</td><td>${p.reach.map(mm).join(" × ")}</td></tr>`;
      const table = (name) => {
        const list = outcome.pairs.filter((p) => p.kind === name);
        return `<h2>${name} (${list.length})</h2>${list.length ? `<table><thead><tr><th>#</th><th>${escape(outcome.a)}</th><th>${escape(outcome.b)}</th><th>Depth</th><th>Boxes overlap x × y × z</th></tr></thead><tbody>${list.map(row).join("")}</tbody></table>` : "<p>None.</p>"}`;
      };
      const how = outcome.exact ? `Of ${outcome.boxes} pairs whose boxes meet, ${outcome.total} run through each other by more than the tolerance, read from the triangles of the elements.` : "Found by the boxes around the elements only: a pair is a possible clash, to be looked at in the model.";
      const html = `<!doctype html><html lang="en"><meta charset="utf-8"><title>Clash check ${escape(project.number)} ${escape(project.name)}</title><style>body{font:13px/1.4 system-ui,sans-serif;margin:24px;color:#222}h1{font-size:20px}h2{font-size:15px;margin-top:24px}table{border-collapse:collapse;width:100%}th,td{border-bottom:1px solid #ddd;padding:4px 8px;text-align:left;vertical-align:top}th{background:#f4f4f4}small{color:#777}</style><h1>Clash check · ${escape(project.number)} ${escape(project.name)}</h1><p>${escape(outcome.a)} (${outcome.counted[0]} elements) against ${escape(outcome.b)} (${outcome.counted[1]} elements), ${outcome.date}. Tolerance ${mm(outcome.tolerance)}.</p><p>${how}</p>${KINDS.map(table).join("")}</html>`;
      const { path } = await putFile(project, `Clash check ${outcome.date}.html`, html, { type: "text/html" });
      const seen = new Set();
      const hard = outcome.pairs.filter((p) => p.kind === KINDS[0]);
      const elements = (hard.length ? hard : outcome.pairs).slice(0, 150).flatMap((p) => [p.a, p.b]).filter((e) => e.globalId && !seen.has(e.globalId) && seen.add(e.globalId)).map((e) => ({ globalId: e.globalId, name: e.name }));
      const report = { id: id(), title: `Clash check ${outcome.a} × ${outcome.b}`, kind: "Model check", program: "Open BIM Suite", status: "Draft", date: outcome.date, path, elements };
      if (await keep(withReports(project.source, [...project.reports, report]), { label: "the report of a check" })) setNote(`Saved as a report of the project: ${report.title} (${hard.length} hard clashes, ${outcome.total - hard.length} in a wall, floor or roof).`);
    } catch (e) {
      setNote(`The report could not be saved: ${e.message ?? e}`);
    }
    setBusy(false);
  };

  return (
    <section className="sheet options checking">
      <PageTools>
        <Group name="Clash check">
          <Large icon="panel.model-tree" label="Read models" disabled={!ready || busy} onClick={readModels} />
          <Large icon="ifc.validate" label="Run check" disabled={!ready || busy || !pick.a || !pick.b} onClick={check} />
          <Large icon="report.generate" label="Save report" disabled={!may || busy || !outcome?.pairs.length || !project} onClick={save} />
        </Group>
      </PageTools>
      <h1>Checking</h1>
      <p className="lead">The models of {project ? `${project.number} ${project.name}` : "the project"} checked against each other, and the procedure they are checked by.</p>

      <h2>Clash check</h2>
      <p className="lead">Every element of one model against every element of another, of the models that show in the view. A clash is a pair that runs through each other by more than the tolerance, read from the shapes themselves.</p>
      <div className="opt-range">
        <button className="add" disabled={!ready || busy} onClick={readModels}>
          {models ? "Read the models shown again" : "Read the models shown"}
        </button>
        {models && models.length === 0 && <span>No model shows in the view.</span>}
        {models && models.length > 0 && (
          <>
            <select value={pick.a} onChange={(e) => setPick({ ...pick, a: e.target.value })} aria-label="First model">
              {models.map((m) => (
                <option key={m}>{m}</option>
              ))}
            </select>
            <span>against</span>
            <select value={pick.b} onChange={(e) => setPick({ ...pick, b: e.target.value })} aria-label="Second model">
              {models.map((m) => (
                <option key={m}>{m}</option>
              ))}
            </select>
            <span>tolerance</span>
            <input value={pick.tolerance} onChange={(e) => setPick({ ...pick, tolerance: e.target.value })} aria-label="Tolerance in millimetres" />
            <span>mm</span>
            <label className="con-tick">
              <input type="checkbox" checked={pick.skipMarkers} onChange={(e) => setPick({ ...pick, skipMarkers: e.target.checked })} />
              <span>Leave out markers, grids, spaces and openings</span>
            </label>
            <button className="pi-save" disabled={busy || !pick.a || !pick.b} onClick={check}>
              {busy ? "Checking…" : "Run the check"}
            </button>
          </>
        )}
      </div>
      {note && <p className="lead" role="status">{note}</p>}
      {outcome && (
        <>
          <p className="lead">
            <strong>{outcome.exact ? `${outcome.total} clashes` : `${outcome.total} possible clashes`}</strong> between {outcome.a} ({outcome.counted[0]} elements) and {outcome.b} ({outcome.counted[1]} elements), deeper than {mm(outcome.tolerance)}.{" "}
            {outcome.exact ? `The boxes of ${outcome.boxes} pairs meet; these are the pairs whose shapes run through each other.` : "This viewer cannot read the shapes: found by the boxes around the elements only."}
          </p>
          <div className="platform-right-tabs tabs clash-kinds">
            {KINDS.map((name) => (
              <button key={name} aria-pressed={kind === name} className={kind === name ? "on" : ""} onClick={() => setKind(name)}>
                {name} ({outcome.pairs.filter((p) => p.kind === name).length})
              </button>
            ))}
          </div>
          {may && outcome.pairs.length > 0 && (
            <div className="pi-actions">
              <button className="pi-save" disabled={busy} onClick={save}>
                Save as a report of the project
              </button>
              <button className="add" disabled={busy || listed.length === 0} onClick={remarks} title="A remark for each clash that is listed, at its place in the model with its two elements">
                Take into the remarks
              </button>
              <button className="add" disabled={listed.length === 0} onClick={bcf} title="The clashes that are listed as a BCF file (bcfzip), for the programs that read BCF">
                Download as BCF
              </button>
            </div>
          )}
          <div className="opt-scroll">
            <table className="users opt-matrix">
              <thead>
                <tr>
                  <th>#</th>
                  <th>{outcome.a}</th>
                  <th>{outcome.b}</th>
                  <th>Depth</th>
                  <th>Boxes overlap x × y × z</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {listed.slice(0, 500).map((p, k) => (
                  <tr key={`${p.a.id}/${p.b.id}`}>
                    <td>{k + 1}</td>
                    <td>
                      {p.a.name} <span className="lead small">{p.a.type}</span>
                    </td>
                    <td>
                      {p.b.name} <span className="lead small">{p.b.type}</span>
                    </td>
                    <td>{p.inside ? `inside · ${mm(p.depth)}` : mm(p.depth)}</td>
                    <td>{p.reach.map(mm).join(" × ")}</td>
                    <td>
                      <button onClick={() => show(p)}>Show</button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {listed.length > 500 && <p className="lead small">The 500 deepest of {listed.length}; the report has them all.</p>}
        </>
      )}

      {project && <ServerChecks key={project.id} project={project} may={may} user={user} keep={keep} showElements={showElements} />}

      <h2>Procedure</h2>
      <label className="check">
        <input type="checkbox" checked={checks.auto} disabled={!edit} onChange={() => setChecks((c) => ({ ...c, auto: !c.auto }))} />
        Check a model by the rules as soon as it, or a new version of it, is linked
      </label>
      <ul className="checks">
        {checks.list.map((c) => (
          <li key={c.id}>
            <label className="check">
              <input type="checkbox" checked={c.on} disabled={!edit} onChange={() => toggle(c.id)} />
              {c.name}
            </label>
          </li>
        ))}
      </ul>
      {!edit && <p className="lead small">Only an admin sets the procedure.</p>}
      <p className="lead small">The check by rules begins by itself where the server does checks. The list says what the project agreed to check; it is kept in this browser.</p>
      <h2>Models in the check</h2>
      <table className="users">
        <thead>
          <tr>
            <th>Model</th>
            <th>Party</th>
            <th>Version</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>
          {(project?.models ?? []).map((m) => (
            <tr key={m.id}>
              <td>{m.name}</td>
              <td>{partyOf(m)}</td>
              <td>
                {m.versions[0].version} · {m.versions[0].date}
              </td>
              <td>{m.versions[0].status}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
