import { Group, Large, PageTools } from "../../Ribbon.jsx";
import { SyncStatus } from "../../Supercloud.jsx";
import { overlay } from "../../supercloud.js";
import Catalogue from "./Catalogue.jsx";
import { appliesTo, catalogue } from "./catalogue.js";
import { readCommunication } from "../../remarks.js";
import React, { useEffect, useMemo, useState } from "react";
import { readOptions, withOptions } from "../../project.js";

// The extension Options, for serial housing: a project has house types (a terraced house, a corner
// house), each with its model and the options a buyer can choose on it (an extension at the back,
// a dormer), and build numbers, each of a type. Per build number the options chosen are ticked;
// the overview says which build number has which option and how often each is chosen. In a
// project kept with IFC-Git an option names the branch that holds its model.
//
// It is all kept in the project file: the build numbers as buildings of the project's site, each
// inheriting its house type (see `withOptions` in project.js).

const id = () => (crypto.randomUUID ? crypto.randomUUID() : `o-${Date.now()}-${Math.round(Math.random() * 1e6)}`);

function Options({ project, sync, editable, keep, discuss, openPdf }) {
  const [manage, setManage] = useState(false);
  const [state, setState] = useState(() => readOptions(project.source));
  const [changed, setChanged] = useState(false);
  const [range, setRange] = useState({ from: "1", to: "10", type: "" });
  const [filter, setFilter] = useState("");
  const [editId, setEditId] = useState("");
  useEffect(() => {
    setState(readOptions(project.source));
    setChanged(false);
  }, [project.id, project.source]);
  const { types, plots } = state;
  const set = (patch) => {
    setState((s) => ({ ...s, ...patch }));
    setChanged(true);
  };
  const setType = (type) => set({ types: types.map((t) => (t.id === type.id ? type : t)) });
  const setPlot = (plot) => set({ plots: plots.map((p) => (p.id === plot.id ? plot : p)) });
  const typeOf = (plot) => types.find((t) => t.id === plot.type);
  const gitFor = (type) => type.model ? project.models.find((m) => m.path === type.model)?.git : project.git;

  const addPlots = () => {
    const from = Number(range.from), to = Number(range.to);
    const type = range.type || types[0]?.id || "";
    if (!Number.isInteger(from) || !Number.isInteger(to) || to < from || to - from > 2000) return;
    const have = new Set(plots.map((p) => String(p.number)));
    const added = [];
    for (let n = from; n <= to; n++) if (!have.has(String(n))) added.push({ id: id(), number: String(n), type, options: [], x: 0, y: 0, rotation: 0 });
    set({ plots: [...plots, ...added].sort((a, b) => Number(a.number) - Number(b.number)) });
  };
  const toggle = (plot, option) => setPlot({ ...plot, options: plot.options.includes(option) ? plot.options.filter((o) => o !== option) : [...plot.options, option] });

  // the columns of the table: every option of every type, by type
  const columns = useMemo(() => types.flatMap((t) => t.options.map((o) => ({ type: t, option: o }))), [types]);
  const issues = useMemo(() => readCommunication(project.source), [project.source]);
  const live = useMemo(() => overlay(state, issues, sync), [state, issues, sync?.portal, sync?.archive]);
  const rows = useMemo(() => catalogue(live.types, plots, live.issues), [live, plots]);
  const count = (option) => plots.filter((p) => p.options.includes(option.id)).length;
  const byType = columns.length > 200;
  const shownPlots = plots.filter((p) => byType || !filter || p.type === filter);
  const editing = byType ? (types.find((t) => t.id === editId) ?? types[0]) : null;
  const matrix = editing ? columns.filter((c) => c.type === editing) : columns;
  const csv = () => {
    const cell = (v) => `"${String(v).replaceAll('"', '""')}"`;
    const head = ["Build number", "House type", ...columns.map((c) => `${c.type.name}: ${c.option.name}`)];
    const rows = plots.map((p) => [p.number, typeOf(p)?.name ?? "", ...columns.map((c) => (p.options.includes(c.option.id) ? "x" : ""))]);
    const text = [head, ...rows].map((r) => r.map(cell).join(";")).join("\r\n");
    const url = URL.createObjectURL(new Blob(["﻿", text], { type: "text/csv" }));
    Object.assign(document.createElement("a"), { href: url, download: `${project.number || project.id} options.csv` }).click();
    setTimeout(() => URL.revokeObjectURL(url), 500);
  };

  const save = async () => {
    await keep(withOptions(project.source, state));
    setChanged(false);
  };
  const addType = () => {
    const key = id();
    setEditId(key);
    set({ types: [...types, { id: key, name: "New house type", model: "", options: [] }] });
  };
  return (
    <section className="sheet options">
      <PageTools>
        <Group name="Options">
          <Large icon="project.option-set" label="Catalogue" on={!manage} onClick={() => setManage(false)} />
          <Large icon="ui.settings" label="Manage options" on={manage} onClick={() => setManage(true)} />
          {manage && <Large icon="project.option-set" label="Add type" disabled={!editable} onClick={addType} />}
          <Large icon="file.download" label="Export CSV" disabled={!plots.length} onClick={csv} />
          <Large icon="file.save" label="Save" disabled={!editable || !changed} title="Save in the project file" onClick={save} />
        </Group>
      </PageTools>
      <h1>Buyer options{changed && <small> · Unsaved changes</small>}</h1>
      <SyncStatus sync={sync} live={live} />
      {!manage ? <Catalogue issues={live.issues} choices={live.choices} sync={sync} openPdf={openPdf} project={project} rows={rows} plots={plots} types={live.types} discuss={discuss}
        disabled={changed} editable={editable} toggle={toggle} /> : <>
      <p className="lead">
        The house types of the project, the options that can be chosen on each, and per build number the options chosen. Kept in the project file: every build number is a building of the project's site that inherits its house type.
      </p>

      <h2>House types ({types.length})</h2>
      {editing && <label className="buyer-tools">Edit house type
        <select value={editing.id} onChange={(e) => setEditId(e.target.value)}>
          {types.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
        </select>
      </label>}
      {(editing ? [editing] : types).map((t) => (
        <div key={t.id} className="pi-party">
          <div className="opt-type">
            <label className="pi-field">
              <span>House type</span>
              <input value={t.name} disabled={!editable} onChange={(e) => setType({ ...t, name: e.target.value })} />
            </label>
            <label className="pi-field">
              <span>Model</span>
              <select value={t.model} disabled={!editable} onChange={(e) => setType({ ...t, model: e.target.value })}>
                <option value="">No model yet</option>
                {project.models.map((m) => (
                  <option key={m.id} value={m.path}>
                    {m.name}
                  </option>
                ))}
              </select>
            </label>
            <span className="opt-count">{plots.filter((p) => p.type === t.id).length} build numbers</span>
            {editable && (
              <button className="pi-remove" onClick={() => set({ types: types.filter((x) => x.id !== t.id), plots: plots.map((p) => (p.type === t.id ? { ...p, type: "", options: [] } : p)) })}>
                Remove
              </button>
            )}
          </div>
          {t.options.length > 0 && (
            <table className="users opt-options">
              <thead>
                <tr>
                  <th>Option</th>
                  <th>Group</th>
                  <th>Description</th>
                  <th>{gitFor(t)?.enabled ? "Branch (IFC-Git)" : "Branch"}</th>
                  <th>Chosen</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {t.options.map((o) => {
                  const git = gitFor(t);
                  const branches = git?.enabled ? (git.branches ?? []).map((b) => b.name) : [];
                  const setOption = (patch) => setType({ ...t, options: t.options.map((x) => (x.id === o.id ? { ...x, ...patch } : x)) });
                  return (
                    <tr key={o.id}>
                      <td>
                        <input value={o.name} disabled={!editable} onChange={(e) => setOption({ name: e.target.value })} aria-label="Option" />
                      </td>
                      <td>
                        <input value={o.group ?? ""} disabled={!editable} onChange={(e) => setOption({ group: e.target.value })} aria-label="Group" />
                      </td>
                      <td>
                        <input value={o.description ?? ""} disabled={!editable} onChange={(e) => setOption({ description: e.target.value })} aria-label="Description" />
                      </td>
                      <td>
                        {branches.length > 0 ? (
                          <select value={o.branch ?? ""} disabled={!editable} onChange={(e) => setOption({ branch: e.target.value })} aria-label="Branch">
                            <option value="">None</option>
                            {o.branch && !branches.includes(o.branch) && <option disabled value={o.branch}>{o.branch} (unavailable)</option>}
                            {branches.map((b) => (
                              <option key={b}>{b}</option>
                            ))}
                          </select>
                        ) : (
                          <span className="lead small">{git?.enabled ? "No branches yet" : t.model ? "IFC-Git is off" : "Select a model"}</span>
                        )}
                      </td>
                      <td>{count(o)}</td>
                      <td>
                        {editable && (
                          <button onClick={() => set({ types: types.map((x) => (x.id === t.id ? { ...t, options: t.options.filter((y) => y.id !== o.id) } : x)), plots: plots.map((p) => ({ ...p, options: p.options.filter((y) => y !== o.id) })) })}>
                            Remove
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
          {editable && (
            <div className="pi-add">
              <button onClick={() => setType({ ...t, options: [...t.options, { id: id(), name: "New option", group: "", description: "", branch: "" }] })}>Add option</button>
            </div>
          )}
        </div>
      ))}
      {editable && (
        <button className="add" onClick={addType}>
          Add house type
        </button>
      )}

      <h2>Build numbers ({plots.length})</h2>
      {editable && (
        <div className="opt-range">
          <span>Add build numbers</span>
          <input value={range.from} onChange={(e) => setRange({ ...range, from: e.target.value })} aria-label="From" />
          <span>to</span>
          <input value={range.to} onChange={(e) => setRange({ ...range, to: e.target.value })} aria-label="To" />
          <span>of type</span>
          <select value={range.type || types[0]?.id || ""} onChange={(e) => setRange({ ...range, type: e.target.value })} aria-label="House type">
            {types.length === 0 && <option value="">No house type yet</option>}
            {types.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
          <button className="add" disabled={types.length === 0} onClick={addPlots}>
            Add
          </button>
        </div>
      )}
      {plots.length > 0 && (
        <>
          <div className="opt-range">
            <span>Show</span>
            <select value={editing?.id || filter} onChange={(e) => editing ? setEditId(e.target.value) : setFilter(e.target.value)} aria-label="Show house type">
              {!editing && <option value="">All house types</option>}
              {types.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                </option>
              ))}
            </select>
            <button className="add" onClick={csv}>
              Export the overview (CSV)
            </button>
          </div>
          <div className="opt-scroll">
            <table className="users opt-matrix">
              <thead>
                <tr>
                  <th>No.</th>
                  <th>House type</th>
                  {matrix.map((c) => (
                    <th key={c.option.id} title={`${c.type.name}: ${c.option.name}${c.option.branch ? ` (branch ${c.option.branch})` : ""}`}>
                      <span className="opt-of">{c.type.name}</span>
                      {c.option.name}
                    </th>
                  ))}
                  <th>Chosen</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {shownPlots.filter((p) => !editing || p.type === editing.id).map((p) => (
                  <tr key={p.id}>
                    <td className="opt-no">{p.number}</td>
                    <td>
                      <select value={p.type} disabled={!editable} onChange={(e) => setPlot({ ...p, type: e.target.value, options: [] })} aria-label={`House type of build number ${p.number}`}>
                        <option value="">None</option>
                        {types.map((t) => (
                          <option key={t.id} value={t.id}>
                            {t.name}
                          </option>
                        ))}
                      </select>
                    </td>
                    {matrix.map((c) => (
                      <td key={c.option.id} className={appliesTo(c.type, c.option, p) ? "opt-cell" : "opt-cell off"}>
                        {appliesTo(c.type, c.option, p) && <input type="checkbox" checked={p.options.includes(c.option.id)} disabled={!editable} onChange={() => toggle(p, c.option.id)} aria-label={`${c.option.name} on build number ${p.number}`} />}
                      </td>
                    ))}
                    <td>{p.options.length}</td>
                    <td>{editable && <button onClick={() => set({ plots: plots.filter((x) => x.id !== p.id) })}>Remove</button>}</td>
                  </tr>
                ))}
              </tbody>
              <tfoot>
                <tr>
                  <th colSpan={2}>Times chosen</th>
                  {matrix.map((c) => (
                    <th key={c.option.id}>{count(c.option)}</th>
                  ))}
                  <th>{matrix.reduce((n, c) => n + count(c.option), 0)}</th>
                  <th />
                </tr>
              </tfoot>
            </table>
          </div>
        </>
      )}

      {plots.length > 0 && columns.length > 0 && (
        <>
          <h2>Overview: which build number has which option</h2>
          <table className="users">
            <thead>
              <tr>
                <th>House type</th>
                <th>Option</th>
                <th>Times</th>
                <th>Build numbers</th>
              </tr>
            </thead>
            <tbody>
              {matrix.map((c) => (
                <tr key={c.option.id}>
                  <td>{c.type.name}</td>
                  <td>{c.option.name}</td>
                  <td>{count(c.option)}</td>
                  <td>{plots.filter((p) => p.options.includes(c.option.id)).map((p) => p.number).join(", ") || "–"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}

      {editable && (
        <div className="pi-actions">
          <button
            className="pi-save"
            disabled={!changed}
            onClick={save}
          >
            Save in the project file
          </button>
          <span className="pi-state">{changed ? "Not saved yet" : ""}</span>
        </div>
      )}
      {!editable && <p className="lead small">Only a contributor or an admin changes the options.</p>}
      </>}
    </section>
  );
}

export default {
  id: "options",
  name: "Buyer options",
  version: "0.1",
  publisher: "OpenAEC",
  description: "Serial housing: house types with the options that can be chosen on them, the build numbers, the options chosen per build number and the overview of them.",
  tabs: [{ id: "options", name: "Buyer options", render: (props) => <Options {...props} /> }],
};
