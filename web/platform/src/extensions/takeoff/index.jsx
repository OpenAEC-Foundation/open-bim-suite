import { Group, Large, PageTools } from "../../Ribbon.jsx";
import React, { useEffect, useState } from "react";
import { withPlatform } from "../../project.js";
import { measured, takeOff, toCsv } from "./takeoff.js";

// The extension Open Takeoff Studio: quantities taken off the 3D model. The elements of the
// models in the view are counted by class and type, with their lengths, areas and volumes; a
// line shows its elements in the model. Beside them stand lines of one's own: what was measured
// in the view (taken over from its measurements, which stay drawn in 3D) or typed in. The own
// lines are kept in the project file (`openaec::platform.takeoff`).

const saved = (project) => project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.takeoff ?? { own: [] };
const n = (v, digits = 2) => (v ? v.toLocaleString("en", { minimumFractionDigits: digits, maximumFractionDigits: digits }) : "");

async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset, shown: true }))?.elements ?? [];
    all.push(...list);
    if (list.length < 1000) break;
  }
  return all;
}

function Takeoff({ project, editable, keep, run }) {
  const [state, setState] = useState(() => saved(project));
  const [changed, setChanged] = useState(false);
  const [lines, setLines] = useState(null);
  const [find, setFind] = useState("");
  const [note, setNote] = useState(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    setState(saved(project));
    setChanged(false);
  }, [project.id, project.source]);
  const setOwn = (own) => {
    setState({ ...state, own });
    setChanged(true);
  };
  const read = async () => {
    setBusy(true);
    setNote(null);
    try {
      setLines(takeOff(await elementsShown(run)));
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    setBusy(false);
  };
  const show = async (line) => {
    await run("select", { ids: line.ids.slice(0, 20000) }).catch((e) => setNote(String(e.message ?? e)));
    run("zoom_to", { target: "selection" });
    setNote(`${line.count} elements selected in the model: see them on the tab Model.`);
  };
  // what was measured in the view, as lines of one's own
  const takeMeasurements = async () => {
    setNote(null);
    const labels = (await run("get_state").catch(() => null))?.measurements ?? [];
    const found = labels.map((label, k) => ({ label, ...(measured(label) ?? {}), k })).filter((m) => m.quantity !== undefined);
    if (found.length === 0) return setNote("No measurements in the view: measure in the model first (they stay drawn there).");
    setOwn([...state.own, ...found.map((m) => ({ id: `m${Date.now()}${m.k}`, name: `Measured ${m.k + 1}`, quantity: m.quantity, unit: m.unit, note: "Measured in the model" }))]);
    setNote(`${found.length} measurements taken over.`);
  };
  const download = () => {
    const url = URL.createObjectURL(new Blob([toCsv(lines ?? [], state.own)], { type: "text/csv" }));
    Object.assign(document.createElement("a"), { href: url, download: `${project.number || project.id} take-off.csv` }).click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  };
  const listed = (lines ?? []).filter((l) => !find || `${l.class} ${l.type}`.toLowerCase().includes(find.toLowerCase()));
  const save = () => { keep(withPlatform(project.source, { takeoff: state })); setChanged(false); };
  const addLine = () => setOwn([...state.own, { id: `o${Date.now()}`, name: "", quantity: 0, unit: "m", note: "" }]);
  return (
    <section className="sheet takeoff">
      <PageTools>
        <Group name="Quantities">
          <Large icon="report.calculation-block" label="Read model" disabled={busy} onClick={read} />
          <Large icon="list.item-add" label="Add line" disabled={!editable} onClick={addLine} />
          <Large icon="measure.distance" label="Measurements" disabled={!editable} onClick={takeMeasurements} />
        </Group>
        <Group name="Project">
          <Large icon="file.download" label="Export CSV" disabled={!lines && !state.own.length} onClick={download} />
          <Large icon="file.save" label="Save" disabled={!editable || !changed} title="Save in the project file" onClick={save} />
        </Group>
      </PageTools>
      <h1>Open Takeoff Studio</h1>
      <p className="lead">Quantities taken off the model: the elements of the models in the view by class and type, with their lengths, areas and volumes as the models say them. Add lines of your own for what the model does not hold: measured in the view, or typed in.</p>
      {note && <p className="note">{note}</p>}
      <div className="pi-actions">
        <button className="add" disabled={busy} onClick={read} title="Counts the elements of the models that are shown">
          {busy ? "Reading…" : lines ? "Read the model again" : "Take off the model"}
        </button>
        <input type="search" value={find} placeholder="Find a class or a type" onChange={(e) => setFind(e.target.value)} aria-label="Find in the take-off" />
        <button className="add" disabled={!lines && state.own.length === 0} onClick={download}>
          Download as CSV
        </button>
      </div>
      {lines && (
        <table className="users takeoff-lines">
          <thead>
            <tr>
              <th>Class</th>
              <th>Type</th>
              <th>Count</th>
              <th>Length m</th>
              <th>Area m²</th>
              <th>Volume m³</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {listed.slice(0, 500).map((l) => (
              <tr key={l.key}>
                <td>{l.class}</td>
                <td>{l.type}</td>
                <td className="num">{l.count}</td>
                <td className="num" title={l.fromBox ? `${l.fromBox} of them without a length in the model: the longest side of their box` : ""}>
                  {n(l.length)}
                  {l.fromBox ? " *" : ""}
                </td>
                <td className="num">{n(l.area)}</td>
                <td className="num">{n(l.volume, 3)}</td>
                <td>
                  <button onClick={() => show(l)} title="Selects these elements in the model">
                    3D
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {lines && <p className="lead small">{listed.length} lines of {lines.reduce((s, l) => s + l.count, 0)} elements. * a length taken from the element's box, where the model gives none.</p>}
      <h2>Own lines ({state.own.length})</h2>
      <div className="pi-actions">
        <button className="add" disabled={!editable} onClick={addLine}>
          Add a line
        </button>
        <button className="add" disabled={!editable} onClick={takeMeasurements} title="Takes over what was measured in the model; the measurements stay drawn in 3D">
          Take over measurements
        </button>
        {editable && (
          <button className="pi-save" disabled={!changed} onClick={save}>
            Save in the project file
          </button>
        )}
        <span className="pi-state">{changed ? "Not saved yet" : ""}</span>
      </div>
      {state.own.length > 0 && (
        <table className="users takeoff-own">
          <thead>
            <tr>
              <th>What</th>
              <th>Quantity</th>
              <th>Unit</th>
              <th>Note</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {state.own.map((o) => {
              const set = (patch) => setOwn(state.own.map((x) => (x.id === o.id ? { ...x, ...patch } : x)));
              return (
                <tr key={o.id}>
                  <td><input value={o.name} disabled={!editable} onChange={(e) => set({ name: e.target.value })} aria-label="What" /></td>
                  <td><input type="number" value={o.quantity} disabled={!editable} onChange={(e) => set({ quantity: Number(e.target.value) || 0 })} aria-label="Quantity" /></td>
                  <td>
                    <select value={o.unit} disabled={!editable} onChange={(e) => set({ unit: e.target.value })} aria-label="Unit">
                      {["m", "m²", "m³", "st", "kg"].map((u) => (
                        <option key={u}>{u}</option>
                      ))}
                    </select>
                  </td>
                  <td><input value={o.note ?? ""} disabled={!editable} onChange={(e) => set({ note: e.target.value })} aria-label="Note" /></td>
                  <td>
                    <button disabled={!editable} onClick={() => setOwn(state.own.filter((x) => x.id !== o.id))} title="Remove this line">
                      ×
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </section>
  );
}

export default {
  id: "takeoff",
  name: "Open Takeoff Studio",
  version: "0.1",
  publisher: "OpenAEC",
  description: "Quantities taken off the 3D model by class and type, with lines of one's own for what was measured in the view or typed in.",
  tabs: [{ id: "takeoff", name: "Takeoff", render: (props) => <Takeoff {...props} /> }],
};
