import React, { useEffect, useMemo, useRef, useState } from "react";
import { withPlatform } from "../../project.js";
import { pdfText } from "../contractor/piles.js";
import { elementsOf } from "../planning4d/planning.js";
import { linesOf, modelQuantity, sum } from "./estimate.js";

// The extension Estimate: the cost estimate of the project over its model. The lines are read
// from the estimate (a PDF with text, a line of the print per line: chapter, number, description,
// quantity, unit, total); a line is linked to the elements it pays for by their ids or a part of
// their name. Beside the quantity of the estimate stands what the model has of those elements,
// so a line that counts more or less than the model shows. The pane beside the model lists the
// lines of the element that is selected. Kept in the project file (`openaec::platform.estimate`).

const saved = (project) => project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.estimate ?? { source: "", lines: [], links: {} };
const money = (v) => v.toLocaleString("nl-NL", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const figure = (v) => (v === null || v === undefined ? "" : v.toLocaleString("nl-NL", { maximumFractionDigits: 2 }));

/** Every element of the view as the links read it, with its properties for the quantities. */
async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset }))?.elements ?? [];
    for (const e of list) {
      const p = e.properties ?? {};
      all.push({ id: e.id, ids: [p.GlobalId, p.Tag, p.Id, e.id].filter((v) => v !== undefined && v !== "").map((v) => String(v).toLowerCase()), name: String(p.Name ?? p.name ?? "").toLowerCase(), globalId: String(p.GlobalId ?? p.Id ?? ""), properties: p });
    }
    if (list.length < 1000) break;
  }
  return all;
}

function Estimate({ project, editable, keep, run }) {
  const [state, setState] = useState(() => saved(project));
  const [changed, setChanged] = useState(false);
  const [note, setNote] = useState(null);
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState(null);
  const [only, setOnly] = useState("");
  const elements = useRef(null);
  useEffect(() => {
    setState(saved(project));
    setChanged(false);
  }, [project.id, project.source]);
  const set = (patch) => {
    setState((s) => ({ ...s, ...patch }));
    setChanged(true);
  };
  const files = project.links.filter((l) => /[.]pdf$/i.test(l.url) && /begroting|estimate|raming|calculatie/i.test(l.label));
  const read = async (url, label) => {
    setBusy(true);
    setNote(null);
    try {
      const lines = linesOf(await pdfText(url, 200));
      if (lines.length === 0) setNote(`No estimate lines in the text of ${label}: a scanned estimate has no text to read.`);
      else {
        set({ source: label, lines, links: Object.fromEntries(Object.entries(state.links).filter(([key]) => lines.some((l) => l.key === key))) });
        setNote(`${lines.length} lines read from ${label}: € ${money(sum(lines))}.`);
      }
    } catch (e) {
      setNote(`The estimate could not be read: ${e.message ?? e}`);
    }
    setBusy(false);
  };
  // what the model has of every line that is linked
  const count = async () => {
    setBusy(true);
    setNote(null);
    try {
      elements.current = await elementsShown(run);
      const byId = new Map(elements.current.map((e) => [e.id, e]));
      setFound(Object.fromEntries(state.lines.filter((l) => String(state.links[l.key] ?? "").trim()).map((l) => { const ids = elementsOf(state.links[l.key], elements.current); return [l.key, { ids, model: modelQuantity(l.unit, ids.map((id) => byId.get(id))) }]; })));
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    setBusy(false);
  };
  const show = async (key) => {
    const ids = found?.[key]?.ids ?? [];
    if (ids.length === 0) return setNote("Count the elements first, with the model of this line in the view.");
    await run("select", { ids: ids.slice(0, 20000) }).catch((e) => setNote(String(e.message ?? e)));
    run("zoom_to", { target: "selection" });
    setNote(`${ids.length} elements selected in the model: see them on the tab Model.`);
  };
  const takeSelection = async (key) => {
    const selection = (await run("get_state").catch(() => null))?.selection;
    const picked = new Set((selection?.elements ?? selection?.ids ?? (selection?.element !== undefined ? [selection.element] : [])).map(Number));
    if (picked.size === 0) return setNote("Nothing is selected in the model: select the elements of this line on the tab Model first.");
    elements.current ??= await elementsShown(run);
    const names = elements.current.filter((e) => picked.has(e.id)).map((e) => e.globalId || String(e.id));
    set({ links: { ...state.links, [key]: [...new Set([...String(state.links[key] ?? "").split(/[,;\n]/).map((w) => w.trim()).filter(Boolean), ...names])].join(", ") } });
  };
  const chapters = useMemo(() => [...new Map(state.lines.map((l) => [l.chapter, l.chapterName])).entries()], [state.lines]);
  const linkedLines = state.lines.filter((l) => String(state.links[l.key] ?? "").trim());
  const listed = state.lines.filter((l) => only === "" || (only === "linked" ? String(state.links[l.key] ?? "").trim() : String(l.chapter) === only));
  return (
    <section className="sheet estimate">
      <h1>Estimate</h1>
      <p className="lead">The cost estimate over the model. Each line is linked to the elements it pays for, by their ids or a part of their name; beside the quantity of the estimate stands what the model has of them.</p>
      {note && <p className="note">{note}</p>}
      <div className="pi-actions">
        <select value="" disabled={!editable || busy} onChange={(e) => e.target.value && read(e.target.value, e.target.selectedOptions[0].textContent)} aria-label="Estimate of the project">
          <option value="">{files.length ? "Read an estimate of the project (PDF)…" : "No estimate among the documents"}</option>
          {files.map((f) => (
            <option key={f.url} value={f.url}>
              {f.label}
            </option>
          ))}
        </select>
        <button className="add" disabled={busy || state.lines.length === 0} onClick={count} title="Finds the elements of every linked line in the models in the view, and what the model has of them">
          {busy ? "Reading…" : "Count the elements"}
        </button>
        {editable && (
          <button className="pi-save" disabled={!changed} onClick={() => { keep(withPlatform(project.source, { estimate: state })); setChanged(false); }}>
            Save in the project file
          </button>
        )}
        <span className="pi-state">{changed ? "Not saved yet" : ""}</span>
      </div>
      {state.lines.length > 0 && (
        <>
          <p className="lead small">
            {state.source}: {state.lines.length} lines, € {money(sum(state.lines))}. {linkedLines.length} lines linked to elements, € {money(sum(linkedLines))}.
          </p>
          <select value={only} onChange={(e) => setOnly(e.target.value)} aria-label="Chapter">
            <option value="">All chapters</option>
            <option value="linked">Linked lines only ({linkedLines.length})</option>
            {chapters.map(([no, name]) => (
              <option key={no} value={String(no)}>
                {String(no).padStart(2, "0")} {name}
              </option>
            ))}
          </select>
          <table className="users estimate-lines">
            <thead>
              <tr>
                <th>No.</th>
                <th>Line</th>
                <th>Quantity</th>
                <th>Total €</th>
                <th>Elements: ids or parts of names</th>
                <th>In the model</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {listed.map((l) => {
                const f = found?.[l.key];
                const differs = f && f.model !== null && l.quantity > 0 && Math.abs(f.model - l.quantity) / l.quantity > 0.1;
                return (
                  <tr key={l.key}>
                    <td>{l.key}</td>
                    <td>{l.text}</td>
                    <td className="num">
                      {figure(l.quantity)} {l.unit}
                    </td>
                    <td className="num">{money(l.total)}</td>
                    <td>
                      <input value={state.links[l.key] ?? ""} disabled={!editable} onChange={(e) => set({ links: { ...state.links, [l.key]: e.target.value } })} aria-label={`Elements of line ${l.key}`} />
                    </td>
                    <td className={differs ? "num differs" : "num"} title={differs ? "The model has more than a tenth more or less than the estimate counts" : ""}>
                      {f ? `${f.ids.length} el.${f.model !== null ? ` · ${figure(f.model)} ${l.unit}` : ""}` : ""}
                    </td>
                    <td>
                      <button onClick={() => show(l.key)} title="Selects the elements of this line in the model">
                        3D
                      </button>
                      <button disabled={!editable} onClick={() => takeSelection(l.key)} title="Adds the elements selected in the model to this line">
                        +
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}

/** The pane beside the model: the estimate lines of the element that is selected. */
function Costs({ project, run, ready, selection }) {
  const { lines, links } = saved(project);
  const [mine, setMine] = useState([]);
  const id = selection?.element ?? selection?.id;
  const p = selection?.properties;
  useEffect(() => {
    if (!p) return setMine([]);
    const element = [{ id: 0, ids: [p.GlobalId, p.Tag, p.Id].filter(Boolean).map((v) => String(v).toLowerCase()), name: String(p.Name ?? "").toLowerCase() }];
    setMine(lines.filter((l) => String(links[l.key] ?? "").trim() && elementsOf(links[l.key], element).length > 0));
  }, [id, p?.GlobalId, p?.Id, project.source]);
  if (lines.length === 0) return <p className="hint">No estimate yet: read one on the tab Estimate and link its lines to elements.</p>;
  return (
    <div className="gis-pane">
      <p className="picked">
        {lines.length} lines · € {money(sum(lines))}
      </p>
      {!p && <p className="hint">Select an element in the model to see the estimate lines it belongs to.</p>}
      {p && mine.length === 0 && <p className="hint">No line of the estimate is linked to this element.</p>}
      {mine.map((l) => (
        <div key={l.key} className="estimate-line">
          <strong>
            {l.key} {l.text}
          </strong>
          <span>
            {figure(l.quantity)} {l.unit} · € {money(l.total)}
          </span>
        </div>
      ))}
    </div>
  );
}

export default {
  id: "estimate",
  name: "Estimate",
  version: "0.1",
  publisher: "OpenAEC",
  description: "The cost estimate over the model: its lines linked to the elements they pay for, with what the model has of them beside what the estimate counts.",
  tabs: [{ id: "estimate", name: "Estimate", render: (props) => <Estimate {...props} /> }],
  panes: [{ id: "costs", name: "Costs", render: (props) => <Costs {...props} /> }],
};
