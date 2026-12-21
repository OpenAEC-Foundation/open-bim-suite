import { Group, Large, PageTools } from "../../Ribbon.jsx";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { pdfText } from "../contractor/piles.js";
import { linesOf, linesOfElement, modelQuantity, readEstimate, ruleElements, sum, withEstimate } from "./estimate.js";

// The extension Estimate: the cost estimate of the project over its model. The lines are read
// from the estimate (a PDF with text, a line of the print per line: chapter, number, description,
// quantity, unit, total). A line is linked to the elements it pays for: by a rule (ids or parts of
// names) and, once counted, by the GlobalId of every element, each a `costs` relation of the line
// in the project file. A line that pays for no element of the model says what it pays for, and is
// linked to the project. Beside the quantity of the estimate stands what the model has of those
// elements, so a line that counts more or less than the model shows. The pane beside the model
// lists the lines of the element that is selected.

const money = (v) => v.toLocaleString("nl-NL", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const figure = (v) => (v === null || v === undefined ? "" : v.toLocaleString("nl-NL", { maximumFractionDigits: 2 }));
const element = (id, p) => ({ id, ids: [p.GlobalId, p.Tag, p.Id, id].filter((v) => v !== undefined && v !== "").map((v) => String(v).toLowerCase()), name: String(p.Name ?? p.name ?? "").toLowerCase(), globalId: String(p.GlobalId ?? p.Id ?? ""), properties: p });

/** Every element of the view as the links read it, with its properties for the quantities. */
async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset, shown: true }))?.elements ?? [];
    // an opening carries the name of the wall or door it is cut for: it is not an element to pay for
    for (const e of list) if (!/^IfcOpeningElement$/i.test(e.properties?.IfcType ?? "")) all.push(element(e.id, e.properties ?? {}));
    if (list.length < 1000) break;
  }
  return all;
}

function Estimate({ project, editable, keep, run }) {
  const [state, setState] = useState(() => readEstimate(project.source));
  const [changed, setChanged] = useState(false);
  const [note, setNote] = useState(null);
  const [busy, setBusy] = useState(false);
  const [found, setFound] = useState(null);
  const [only, setOnly] = useState("");
  const elements = useRef(null);
  useEffect(() => {
    setState(readEstimate(project.source));
    setChanged(false);
  }, [project.id, project.source]);
  const set = (patch) => {
    setState((s) => ({ ...s, ...patch }));
    setChanged(true);
  };
  const files = project.links.filter((l) => /[.]pdf$/i.test(l.url) && /begroting|estimate|raming|calculatie/i.test(l.label));
  const kept = (map, lines) => Object.fromEntries(Object.entries(map ?? {}).filter(([key]) => lines.some((l) => l.key === key)));
  const read = async (url, label) => {
    setBusy(true);
    setNote(null);
    try {
      const lines = linesOf(await pdfText(url, 200));
      if (lines.length === 0) setNote(`No estimate lines in the text of ${label}: a scanned estimate has no text to read.`);
      else {
        set({ source: label, lines, links: kept(state.links, lines), elements: kept(state.elements, lines), scopes: kept(state.scopes, lines) });
        setNote(`${lines.length} lines read from ${label}: € ${money(sum(lines))}.`);
      }
    } catch (e) {
      setNote(`The estimate could not be read: ${e.message ?? e}`);
    }
    setBusy(false);
  };
  // The elements of every line in the models in the view: those it is linked to already, and
  // those its rule finds, which are linked from now on. With what the model has of them.
  const count = async () => {
    setBusy(true);
    setNote(null);
    try {
      elements.current = await elementsShown(run);
      const byId = new Map(elements.current.map((e) => [e.id, e]));
      const byGlobal = new Map(elements.current.filter((e) => e.globalId).map((e) => [e.globalId, e]));
      const next = { ...state.elements };
      const counted = {};
      let added = 0;
      for (const l of state.lines) {
        const linked = state.elements?.[l.key] ?? [];
        const known = new Set(linked.map((e) => e.globalId));
        const more = ruleElements(state.links[l.key], elements.current).map((id) => byId.get(id)).filter((e) => e.globalId && !known.has(e.globalId)).map((e) => ({ globalId: e.globalId }));
        const all = [...linked, ...more];
        if (all.length === 0) continue;
        if (more.length) { next[l.key] = all; added += more.length; }
        const ids = all.map((e) => byGlobal.get(e.globalId)?.id).filter((id) => id !== undefined);
        counted[l.key] = { ids, missing: all.length - ids.length, model: modelQuantity(l.unit, all.filter((e) => !e.part).map((e) => byGlobal.get(e.globalId)).filter(Boolean)) };
      }
      setFound(counted);
      if (added) set({ elements: next });
      setNote(`${Object.keys(counted).length} lines have elements in the models in the view${added ? `; ${added} elements newly linked by the rules: save to keep them` : ""}.`);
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
    const linked = state.elements?.[key] ?? [];
    const known = new Set(linked.map((e) => e.globalId));
    const more = elements.current.filter((e) => picked.has(e.id) && e.globalId && !known.has(e.globalId)).map((e) => ({ globalId: e.globalId }));
    set({ elements: { ...state.elements, [key]: [...linked, ...more] } });
    setNote(`${more.length} elements added to line ${key}.`);
  };
  const unlink = (key) => { const { [key]: gone, ...rest } = state.elements ?? {}; set({ elements: rest }); };
  const has = (l) => (state.elements?.[l.key]?.length ?? 0) > 0 || String(state.links[l.key] ?? "").trim() !== "";
  const chapters = useMemo(() => [...new Map(state.lines.map((l) => [l.chapter, l.chapterName])).entries()], [state.lines]);
  const linkedLines = state.lines.filter(has);
  const listed = state.lines.filter((l) => only === "" || (only === "linked" ? has(l) : only === "other" ? !has(l) : String(l.chapter) === only));
  const source = useRef(null);
  const save = () => { keep(withEstimate(project.source, state)); setChanged(false); };
  return (
    <section className="sheet estimate">
      <PageTools>
        <Group name="Estimate">
          <Large icon="file.open" label="Choose PDF" disabled={!editable || busy || !files.length} onClick={() => source.current.showPicker ? source.current.showPicker() : source.current.focus()} />
          <Large icon="report.calculation-block" label="Count elements" disabled={busy || !state.lines.length} onClick={count} />
          <Large icon="file.save" label="Save" disabled={!editable || !changed} title="Save in the project file" onClick={save} />
        </Group>
      </PageTools>
      <h1>Estimate</h1>
      <p className="lead">The cost estimate over the model. Each line is linked to the elements it pays for; beside the quantity of the estimate stands what the model has of them. A line that pays for nothing in the model says what it does pay for.</p>
      {note && <p className="note">{note}</p>}
      <div className="pi-actions">
        <select ref={source} value="" disabled={!editable || busy} onChange={(e) => e.target.value && read(e.target.value, e.target.selectedOptions[0].textContent)} aria-label="Estimate of the project">
          <option value="">{files.length ? "Read an estimate of the project (PDF)…" : "No estimate among the documents"}</option>
          {files.map((f) => (
            <option key={f.url} value={f.url}>
              {f.label}
            </option>
          ))}
        </select>
        <button className="add" disabled={busy || state.lines.length === 0} onClick={count} title="Finds the elements of every line in the models in the view, links what the rules find, and counts what the model has of them">
          {busy ? "Reading…" : "Count the elements"}
        </button>
        {editable && (
          <button className="pi-save" disabled={!changed} onClick={save}>
            Save in the project file
          </button>
        )}
        <span className="pi-state">{changed ? "Not saved yet" : ""}</span>
      </div>
      {state.lines.length > 0 && (
        <>
          <p className="lead small">
            {state.source}: {state.lines.length} lines, € {money(sum(state.lines))}. {linkedLines.length} lines linked to elements, € {money(sum(linkedLines))}; {state.lines.length - linkedLines.length} lines pay for no element of the model, € {money(sum(state.lines) - sum(linkedLines))}.
          </p>
          <select value={only} onChange={(e) => setOnly(e.target.value)} aria-label="Chapter">
            <option value="">All chapters</option>
            <option value="linked">Lines linked to elements ({linkedLines.length})</option>
            <option value="other">Lines without elements ({state.lines.length - linkedLines.length})</option>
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
                <th>Pays for: ids or parts of names</th>
                <th>In the model</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {listed.map((l) => {
                const f = found?.[l.key];
                const linked = state.elements?.[l.key] ?? [];
                const whole = linked.filter((e) => !e.part).length;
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
                      <div className="pays">
                      <input value={state.links[l.key] ?? ""} disabled={!editable} placeholder={has(l) ? "" : "no element of the model"} onChange={(e) => set({ links: { ...state.links, [l.key]: e.target.value } })} aria-label={`Elements of line ${l.key}`} />
                      {!has(l) && (
                        <input className="scope" value={state.scopes?.[l.key] ?? ""} disabled={!editable} placeholder="what it pays for" onChange={(e) => set({ scopes: { ...state.scopes, [l.key]: e.target.value } })} aria-label={`What line ${l.key} pays for`} />
                      )}
                      </div>
                    </td>
                    <td className={differs ? "num differs" : "num"} title={differs ? "The model has more than a tenth more or less than the estimate counts" : f?.missing ? `${f.missing} of the linked elements are not in the models in the view` : ""}>
                      {f ? `${f.ids.length} el.${f.model !== null ? ` · ${figure(f.model)} ${l.unit}` : ""}` : linked.length ? `${whole} linked${linked.length > whole ? ` · ${linked.length - whole} parts` : ""}` : ""}
                    </td>
                    <td>
                      <button onClick={() => show(l.key)} title="Selects the elements of this line in the model">
                        3D
                      </button>
                      <button disabled={!editable} onClick={() => takeSelection(l.key)} title="Links the elements selected in the model to this line">
                        +
                      </button>
                      <button disabled={!editable || linked.length === 0} onClick={() => unlink(l.key)} title="Takes the linked elements off this line; its rule stays">
                        ×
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
function Costs({ project, selection }) {
  const state = useMemo(() => readEstimate(project.source), [project.source]);
  const id = selection?.element ?? selection?.id;
  const p = selection?.properties;
  const mine = useMemo(() => (p ? linesOfElement(state, element(0, p)) : []), [id, p?.GlobalId, p?.Id, state]);
  if (state.lines.length === 0) return <p className="hint">No estimate yet: read one on the tab Estimate and link its lines to elements.</p>;
  return (
    <div className="gis-pane">
      <p className="picked">
        {state.lines.length} lines · € {money(sum(state.lines))}
      </p>
      {!p && <p className="hint">Select an element in the model to see the estimate lines it belongs to.</p>}
      {p && mine.length === 0 && <p className="hint">No line of the estimate is linked to this element.</p>}
      {p && mine.length > 0 && (
        <p className="picked">
          {mine.length} lines pay for this element · € {money(sum(mine))} over all their elements
        </p>
      )}
      {mine.map((l) => (
        <div key={l.key} className="estimate-line">
          <strong>
            {l.key} {l.text}
          </strong>
          <span>
            {figure(l.quantity)} {l.unit} · € {money(l.total)} · {(state.elements?.[l.key] ?? []).filter((e) => !e.part).length || "by rule"} el.
          </span>
        </div>
      ))}
    </div>
  );
}

export default {
  id: "estimate",
  name: "Estimate",
  version: "0.2",
  publisher: "OpenAEC",
  description: "The cost estimate over the model: every line linked to the elements it pays for, with what the model has of them beside what the estimate counts.",
  tabs: [{ id: "estimate", name: "Estimate", render: (props) => <Estimate {...props} /> }],
  panes: [{ id: "costs", name: "Costs", render: (props) => <Costs {...props} /> }],
};
