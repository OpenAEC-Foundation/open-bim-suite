import { Group, Large, PageTools } from "../../Ribbon.jsx";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { withPlatform } from "../../project.js";
import { CONDITIONS, conditionColour, nextMaintenance, openFaults, overdue, takeOver } from "./fm.js";

// The extension Open FM Studio: building management on the model, for after the building is
// handed over. The management objects (spaces and installations) are taken over from the models
// in the view and kept in the project file (`openaec::platform.fm`), each linked to its element by
// its GlobalId. The tab lists them, with their maintenance and the faults reported; the pane
// beside the model shows the object of the element that is selected, takes a fault on it, and
// colours the model by condition or by overdue maintenance.

const saved = (project) => project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.fm ?? { assets: [], faults: [] };
const today = () => new Date().toISOString().slice(0, 10);
const FAULT_STATES = ["Open", "In progress", "Solved"];

/** Every element of the view, with its properties. */
async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset, shown: true }))?.elements ?? [];
    all.push(...list);
    if (list.length < 1000) break;
  }
  return all;
}

function useFm(project, keep) {
  const [state, setState] = useState(() => saved(project));
  const [changed, setChanged] = useState(false);
  useEffect(() => {
    setState(saved(project));
    setChanged(false);
  }, [project.id, project.source]);
  const set = (patch) => {
    setState((s) => ({ ...s, ...patch }));
    setChanged(true);
  };
  const save = (next = state) => {
    keep(withPlatform(project.source, { fm: next }));
    setChanged(false);
  };
  return { state, set, save, changed };
}

function Management({ project, editable, keep, run }) {
  const { state, set, save, changed } = useFm(project, keep);
  const [note, setNote] = useState(null);
  const [busy, setBusy] = useState(false);
  const [kind, setKind] = useState("");
  const { assets, faults } = state;
  const setAsset = (globalId, patch) => set({ assets: assets.map((a) => (a.globalId === globalId ? { ...a, ...patch } : a)) });
  const take = async () => {
    setBusy(true);
    setNote(null);
    try {
      const next = takeOver(await elementsShown(run), assets);
      set({ assets: next });
      setNote(next.length === assets.length ? "No new spaces or installations in the models in the view." : `${next.length - assets.length} objects taken over from the models in the view.`);
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    setBusy(false);
  };
  const show = async (asset) => {
    const found = (await run("find_elements", { text: asset.globalId, limit: 3 }).catch(() => null))?.elements ?? [];
    if (found.length === 0) return setNote("This element is not in the models in the view: switch on the model it is in.");
    await run("select", { ids: found.map((e) => e.id) });
    run("zoom_to", { target: "selection" });
    setNote("Selected in the model: see it on the tab Model.");
  };
  const listed = assets.filter((a) => !kind || a.kind === kind);
  const now = today();
  return (
    <section className="sheet fm">
      <PageTools>
        <Group name="Assets">
          <Large icon="panel.model-tree" label="Read model" disabled={!editable || busy} onClick={take} />
          <Large icon="file.save" label="Save" disabled={!editable || !changed} onClick={() => save()} />
        </Group>
        <Group name="Show">
          <Large icon="view.list" label="All" on={kind === ""} onClick={() => setKind("")} />
          <Large icon="view.grid" label="Space" on={kind === "Space"} onClick={() => setKind("Space")} />
          <Large icon="ui.settings" label="Installation" on={kind === "Installation"} onClick={() => setKind("Installation")} />
        </Group>
      </PageTools>
      <h1>Open FM Studio</h1>
      <p className="lead">Building management on the model. The spaces and installations of the models are taken over as management objects, each linked to its element. Per object: its brand and type, how often it is maintained and when that was last done, its condition (NEN 2767, 1 to 6) and the faults reported on it.</p>
      {note && <p className="note">{note}</p>}
      <div className="pi-actions">
        <button className="add" disabled={!editable || busy} onClick={take} title="Reads the spaces and installations of the models in the view; what is kept already stays as it is">
          {busy ? "Reading…" : "Take over from the model"}
        </button>
        <select value={kind} onChange={(e) => setKind(e.target.value)} aria-label="Kind of object">
          <option value="">All kinds ({assets.length})</option>
          {["Space", "Installation"].map((k) => (
            <option key={k} value={k}>
              {k}s ({assets.filter((a) => a.kind === k).length})
            </option>
          ))}
        </select>
        {editable && (
          <button className="pi-save" disabled={!changed} onClick={() => save()}>
            Save in the project file
          </button>
        )}
        <span className="pi-state">{changed ? "Not saved yet" : ""}</span>
      </div>
      <p className="lead small">
        {assets.filter((a) => overdue(a, now)).length} with overdue maintenance · {openFaults(faults).length} open faults
      </p>
      {listed.length > 0 && (
        <table className="users fm-assets">
          <thead>
            <tr>
              <th>Object</th>
              <th>Kind</th>
              <th>Brand</th>
              <th>Type</th>
              <th>Serial no.</th>
              <th>Every (months)</th>
              <th>Last maintained</th>
              <th>Next</th>
              <th>Condition</th>
              <th>Faults</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {listed.slice(0, 400).map((a) => {
              const field = (key, width) => <input value={a[key] ?? ""} disabled={!editable} style={{ width }} onChange={(e) => setAsset(a.globalId, { [key]: e.target.value })} aria-label={`${key} of ${a.name}`} />;
              return (
                <tr key={a.globalId} className={overdue(a, now) ? "overdue" : ""}>
                  <td title={`${a.class} · ${a.model}`}>{a.name || a.class}</td>
                  <td>{a.kind}</td>
                  <td>{field("brand", 90)}</td>
                  <td>{field("type", 90)}</td>
                  <td>{field("serial", 80)}</td>
                  <td>
                    <input type="number" min="0" value={a.intervalMonths || ""} disabled={!editable} style={{ width: 56 }} onChange={(e) => setAsset(a.globalId, { intervalMonths: Number(e.target.value) || 0 })} aria-label={`Maintenance interval of ${a.name}`} />
                  </td>
                  <td>
                    <input type="date" value={a.last ?? ""} disabled={!editable} onChange={(e) => setAsset(a.globalId, { last: e.target.value })} aria-label={`Last maintenance of ${a.name}`} />
                  </td>
                  <td>{nextMaintenance(a)}</td>
                  <td>
                    <select value={a.condition || 0} disabled={!editable} onChange={(e) => setAsset(a.globalId, { condition: Number(e.target.value) })} aria-label={`Condition of ${a.name}`}>
                      <option value={0}>–</option>
                      {CONDITIONS.map(([score, name]) => (
                        <option key={score} value={score}>
                          {score} {name}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>{openFaults(faults, a.globalId).length || ""}</td>
                  <td>
                    <button onClick={() => show(a)} title="Selects the element of this object in the model">
                      3D
                    </button>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {listed.length > 400 && <p className="lead small">The first 400 of {listed.length} are listed; choose a kind to see fewer.</p>}
      {faults.length > 0 && (
        <>
          <h2>Faults reported ({faults.length})</h2>
          <table className="users">
            <thead>
              <tr>
                <th>Date</th>
                <th>On</th>
                <th>What</th>
                <th>By</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              {faults.map((f) => (
                <tr key={f.id}>
                  <td>{f.date}</td>
                  <td>{assets.find((a) => a.globalId === f.globalId)?.name ?? f.name}</td>
                  <td>{f.text}</td>
                  <td>{f.by}</td>
                  <td>
                    <select value={f.status} disabled={!editable} onChange={(e) => set({ faults: faults.map((x) => (x.id === f.id ? { ...x, status: e.target.value } : x)) })} aria-label="Status of the fault">
                      {FAULT_STATES.map((s) => (
                        <option key={s}>{s}</option>
                      ))}
                    </select>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}

/** The pane beside the model: the object of the selected element, a fault on it, and the colours. */
function Pane({ project, editable, keep, run, ready, selection }) {
  const { state, save } = useFm(project, keep);
  const [text, setText] = useState("");
  const [note, setNote] = useState(null);
  const ids = useRef(null);
  const globalId = String(selection?.properties?.GlobalId ?? selection?.properties?.Id ?? "");
  const asset = useMemo(() => state.assets.find((a) => a.globalId === globalId), [state, globalId]);
  const now = today();
  const patch = (change) => save({ ...state, assets: state.assets.map((a) => (a.globalId === globalId ? { ...a, ...change } : a)) });
  const report = () => {
    if (!text.trim() || !globalId) return;
    save({ ...state, faults: [...state.faults, { id: `f${Date.now()}`, globalId, name: String(selection?.properties?.Name ?? ""), date: now, text: text.trim(), by: "", status: "Open" }] });
    setText("");
  };
  // the elements of the view by their GlobalId, read once
  const colour = async (groups) => {
    setNote(null);
    try {
      ids.current ??= new Map((await elementsShown(run)).map((e) => [String(e.properties?.GlobalId ?? e.properties?.Id ?? ""), e.id]));
      const colors = groups.map(([list, color]) => ({ ids: list.map((a) => ids.current.get(a.globalId)).filter((id) => id !== undefined), color })).filter((g) => g.ids.length > 0);
      if (colors.length === 0) return setNote("Nothing to colour: no object in the view has this filled in.");
      await run("color_elements", { colors });
    } catch (e) {
      setNote(String(e.message ?? e));
    }
  };
  if (state.assets.length === 0) return <p className="hint">No management objects yet: take them over from the model on the tab Open FM Studio.</p>;
  return (
    <div className="fm-pane">
      <p className="picked">
        {state.assets.length} objects · {state.assets.filter((a) => overdue(a, now)).length} overdue · {openFaults(state.faults).length} open faults
      </p>
      <div className="place-actions">
        <button disabled={!ready} onClick={() => colour(CONDITIONS.map(([score]) => [state.assets.filter((a) => a.condition === score), conditionColour(score)]))} title="Colours the objects by their condition, from green (excellent) to red (very bad)">
          By condition
        </button>
        <button disabled={!ready} onClick={() => colour([[state.assets.filter((a) => overdue(a, now)), [200, 30, 30]], [state.assets.filter((a) => nextMaintenance(a) && !overdue(a, now)), [26, 150, 65]]])} title="Colours what is overdue red and what is maintained in time green">
          Overdue
        </button>
        <button disabled={!ready} onClick={() => run("color_elements", { reset: true }).catch(() => null)}>Clear</button>
      </div>
      {note && <p className="colour-error">{note}</p>}
      {!globalId && <p className="hint">Select a space or an installation in the model to see its management data.</p>}
      {globalId && !asset && <p className="hint">This element is not a management object.</p>}
      {asset && (
        <div className="fm-object">
          <h3>{asset.name || asset.class}</h3>
          <dl className="gis-place">
            <dt>Kind</dt>
            <dd>{asset.kind}</dd>
            <dt>Brand, type</dt>
            <dd>{[asset.brand, asset.type].filter(Boolean).join(" · ") || "–"}</dd>
            <dt>Serial no.</dt>
            <dd>{asset.serial || "–"}</dd>
            <dt>Next maintenance</dt>
            <dd className={overdue(asset, now) ? "overdue" : ""}>{nextMaintenance(asset) || "–"}</dd>
          </dl>
          <label className="field">
            <span>Condition</span>
            <select value={asset.condition || 0} disabled={!editable} onChange={(e) => patch({ condition: Number(e.target.value) })} aria-label="Condition">
              <option value={0}>–</option>
              {CONDITIONS.map(([score, name]) => (
                <option key={score} value={score}>
                  {score} {name}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>Maintained on</span>
            <input type="date" value={asset.last ?? ""} disabled={!editable} onChange={(e) => patch({ last: e.target.value })} aria-label="Last maintenance" />
          </label>
          {openFaults(state.faults, globalId).map((f) => (
            <p key={f.id} className="fm-fault">
              {f.date} · {f.status}: {f.text}
            </p>
          ))}
          {editable && (
            <div className="fm-report">
              <input value={text} placeholder="Report a fault on this object" onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.key === "Enter" && report()} aria-label="Fault to report" />
              <button disabled={!text.trim()} onClick={report}>
                Report
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

export default {
  id: "fm",
  name: "Open FM Studio",
  version: "0.1",
  publisher: "OpenAEC",
  description: "Building management on the model: spaces and installations as management objects linked to their elements, with maintenance, condition and faults, and the model coloured by them.",
  tabs: [{ id: "fm", name: "Open FM Studio", render: (props) => <Management {...props} /> }],
  panes: [{ id: "fm", name: "FM", render: (props) => <Pane {...props} /> }],
};
