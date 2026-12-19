// The schedules of a project: tables of the elements of the models in the view. On the left the
// schedules of the project, new ones from a template; beside them the one that is picked: what
// it lists in four steps (elements, filters, sorting and grouping, columns) and under those its
// table, worked out from the models as they show now. A row or a group shows its elements in the
// model. The schedules are kept in the project file; the table goes out as a CSV.
import React, { useEffect, useMemo, useState } from "react";
import { withPlatform } from "./project.js";
import { FIELDS, OPS, TEMPLATES, build, fieldOf, found, fromTemplate, propertyField, recordOf, shown, toCsv, withDefaults } from "./schedules.js";

const kept = (project) => (project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.schedules ?? []).map(withDefaults);
const STEPS = [["elements", "Elements"], ["filters", "Filters"], ["sorting", "Sorting and grouping"], ["columns", "Columns"]];

async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset, shown: true }))?.elements ?? [];
    all.push(...list);
    if (list.length < 1000) break;
  }
  return all;
}

export default function Schedules({ project, editable, keep, run, ready, shownModels, active = true, onShow }) {
  const [schedules, setSchedules] = useState(() => kept(project));
  const [picked, setPicked] = useState(() => kept(project)[0]?.id ?? null);
  const [changed, setChanged] = useState(false);
  const [records, setRecords] = useState(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState(null);
  const [step, setStep] = useState("elements");
  const [open, setOpen] = useState(true);
  useEffect(() => {
    const list = kept(project);
    setSchedules(list);
    setPicked(list[0]?.id ?? null);
    setChanged(false);
    setRecords(null);
  }, [project.id]);
  // the elements of the models that show: read when the page opens and when other models show
  const read = async () => {
    if (!ready) return;
    setBusy(true);
    setNote(null);
    try {
      setRecords((await elementsShown(run)).map(recordOf));
    } catch (e) {
      setNote(`The elements could not be read: ${e.message ?? e}`);
    }
    setBusy(false);
  };
  // (the page stays under the other tabs, so what is not saved yet is kept; it reads the models
  // only while it shows, and again when other models show)
  const [stale, setStale] = useState(true);
  useEffect(() => setStale(true), [ready, shownModels]);
  useEffect(() => {
    if (!active || !stale || !ready) return;
    setStale(false);
    read();
  }, [active, stale, ready]);

  const schedule = schedules.find((s) => s.id === picked) ?? null;
  const has = useMemo(() => found(records ?? []), [records]);
  const table = useMemo(() => (schedule && records ? build(records, schedule) : null), [schedule, records]);
  const change = (patch) => {
    setSchedules((all) => all.map((s) => (s.id === picked ? { ...s, ...patch } : s)));
    setChanged(true);
  };
  const add = (template) => {
    const made = fromTemplate(template, schedules);
    setSchedules((all) => [...all, made]);
    setPicked(made.id);
    setChanged(true);
    setOpen(true);
  };
  const remove = (id) => {
    setSchedules((all) => all.filter((s) => s.id !== id));
    if (picked === id) setPicked(schedules.find((s) => s.id !== id)?.id ?? null);
    setChanged(true);
  };
  const save = () => {
    keep(withPlatform(project.source, { schedules }));
    setChanged(false);
  };
  const csv = () => {
    const url = URL.createObjectURL(new Blob(["\ufeff" + toCsv(table)], { type: "text/csv;charset=utf-8" }));
    Object.assign(document.createElement("a"), { href: url, download: `${project.number || project.id} ${schedule.name}.csv` }).click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  };
  const show = async (ids) => {
    if (ids.length === 0) return;
    onShow?.();
    try {
      await run("select", { ids: ids.slice(0, 5000) });
      await run("zoom_to", { target: "selection" });
    } catch (e) {
      setNote(String(e.message ?? e));
    }
  };
  // every column there is to choose: the fixed ones, then the properties the elements have
  const columns = useMemo(() => [...FIELDS, ...has.properties.map(propertyField)], [has]);
  const fieldPick = (value, onChange, name, none) => (
    <select value={value ?? ""} disabled={!editable} onChange={(e) => onChange(e.target.value)} aria-label={name}>
      {none && <option value="">{none}</option>}
      <optgroup label="Of every element">
        {FIELDS.map((f) => (
          <option key={f.key} value={f.key}>
            {f.label}
          </option>
        ))}
      </optgroup>
      {has.properties.length > 0 && (
        <optgroup label="Properties">
          {has.properties.map((p) => (
            <option key={p} value={`p:${p}`}>
              {p}
            </option>
          ))}
        </optgroup>
      )}
    </select>
  );
  const moved = (list, at, by) => {
    const to = at + by;
    if (to < 0 || to >= list.length) return list;
    const out = [...list];
    [out[at], out[to]] = [out[to], out[at]];
    return out;
  };

  return (
    <section className="sheet schedules" hidden={!active}>
      <aside className="schedules-list">
        <h1>Schedules</h1>
        <p className="lead">Tables of the elements of the models in the view. Kept in the project file.</p>
        <ul>
          {schedules.map((s) => (
            <li key={s.id} className={s.id === picked ? "on" : ""}>
              <button onClick={() => setPicked(s.id)}>{s.name}</button>
              {editable && (
                <button className="x" title={`Remove the schedule ${s.name}`} onClick={() => remove(s.id)}>
                  ×
                </button>
              )}
            </li>
          ))}
        </ul>
        {schedules.length === 0 && <p className="hint">No schedules yet. Start one from a template.</p>}
        {editable && (
          <select value="" onChange={(e) => e.target.value && add(e.target.value)} aria-label="New schedule from a template">
            <option value="">+ New schedule…</option>
            {TEMPLATES.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        )}
        {editable && (
          <div className="pi-actions">
            <button className="pi-save" disabled={!changed} onClick={save}>
              Save in the project file
            </button>
          </div>
        )}
        {changed && <p className="pi-state">Not saved yet</p>}
      </aside>

      <div className="schedule-main">
        {!schedule && <p className="hint">Pick a schedule on the left, or start one from a template.</p>}
        {schedule && (
          <>
            <header className="schedule-head">
              <input className="schedule-name" value={schedule.name} disabled={!editable} onChange={(e) => change({ name: e.target.value })} aria-label="Name of the schedule" />
              <span className="schedule-facts">{busy ? "Reading the models…" : table ? `${table.count} elements · ${table.rows} rows` : "No model read yet"}</span>
              <button className="add" disabled={!ready || busy} onClick={read} title="Reads the elements of the models that show again">
                Read again
              </button>
              <button className="add" disabled={!table || table.rows === 0} onClick={csv} title="Hands the table as a CSV file, with its groups and totals">
                Download CSV
              </button>
              <button className="add" onClick={() => setOpen(!open)} aria-expanded={open} title="What the schedule lists: its elements, filters, sorting and columns">
                {open ? "Hide settings" : "Settings"}
              </button>
            </header>
            {note && <p className="note">{note}</p>}

            {open && (
              <div className="schedule-settings">
                <nav className="schedule-steps">
                  {STEPS.map(([id, name], k) => (
                    <button key={id} className={step === id ? "on" : ""} onClick={() => setStep(id)}>
                      {k + 1}. {name}
                    </button>
                  ))}
                </nav>
                {step === "elements" && (
                  <div className="schedule-step">
                    <p className="lead small">The classes the schedule lists. Without a tick it lists every element of the models in the view.</p>
                    <div className="schedule-classes">
                      {[...new Set([...has.classes.map(([name]) => name), ...schedule.classes])].sort().map((name) => (
                        <label key={name} className={has.classes.some(([c]) => c === name) ? "" : "absent"} title={has.classes.some(([c]) => c === name) ? name : `${name}: not in the models in the view`}>
                          <input type="checkbox" checked={schedule.classes.includes(name)} disabled={!editable} onChange={(e) => change({ classes: e.target.checked ? [...schedule.classes, name] : schedule.classes.filter((c) => c !== name) })} />
                          <span>{name}</span>
                          <span className="n">{has.classes.find(([c]) => c === name)?.[1] ?? 0}</span>
                        </label>
                      ))}
                    </div>
                    <label className="schedule-tick">
                      <input type="checkbox" checked={schedule.itemize} disabled={!editable} onChange={(e) => change({ itemize: e.target.checked })} />
                      A row for every element (else the elements that say the same share a row)
                    </label>
                  </div>
                )}
                {step === "filters" && (
                  <div className="schedule-step">
                    <p className="lead small">An element is listed when it passes every filter.</p>
                    {schedule.filters.map((f, k) => (
                      <div key={k} className="schedule-line">
                        {fieldPick(f.field, (field) => change({ filters: schedule.filters.map((x, n) => (n === k ? { ...x, field } : x)) }), "Column of the filter")}
                        <select value={f.op} disabled={!editable} onChange={(e) => change({ filters: schedule.filters.map((x, n) => (n === k ? { ...x, op: e.target.value } : x)) })} aria-label="Comparison">
                          {OPS.map((op) => (
                            <option key={op} value={op}>
                              {op === "has" ? "has a value" : op === "none" ? "has no value" : op}
                            </option>
                          ))}
                        </select>
                        {!["has", "none"].includes(f.op) && <input value={f.value ?? ""} disabled={!editable} placeholder="value" onChange={(e) => change({ filters: schedule.filters.map((x, n) => (n === k ? { ...x, value: e.target.value } : x)) })} aria-label="Value of the filter" />}
                        {editable && (
                          <button className="x" title="Remove this filter" onClick={() => change({ filters: schedule.filters.filter((_, n) => n !== k) })}>
                            ×
                          </button>
                        )}
                      </div>
                    ))}
                    {editable && (
                      <button className="add" onClick={() => change({ filters: [...schedule.filters, { field: "type", op: "contains", value: "" }] })}>
                        Add filter
                      </button>
                    )}
                  </div>
                )}
                {step === "sorting" && (
                  <div className="schedule-step">
                    <p className="lead small">The rows are sorted by the first level, then the next. The first level that groups makes the groups of the table, each with its subtotal.</p>
                    {schedule.sort.map((level, k) => (
                      <div key={k} className="schedule-line">
                        {fieldPick(level.field, (field) => change({ sort: schedule.sort.map((x, n) => (n === k ? { ...x, field } : x)) }), "Column to sort by")}
                        <select value={level.dir ?? "asc"} disabled={!editable} onChange={(e) => change({ sort: schedule.sort.map((x, n) => (n === k ? { ...x, dir: e.target.value } : x)) })} aria-label="Direction">
                          <option value="asc">Ascending</option>
                          <option value="desc">Descending</option>
                        </select>
                        <label className="schedule-tick">
                          <input type="checkbox" checked={Boolean(level.group)} disabled={!editable} onChange={(e) => change({ sort: schedule.sort.map((x, n) => (n === k ? { ...x, group: e.target.checked } : x)) })} />
                          Group, with subtotals
                        </label>
                        {editable && (
                          <button className="x" title="Remove this level" onClick={() => change({ sort: schedule.sort.filter((_, n) => n !== k) })}>
                            ×
                          </button>
                        )}
                      </div>
                    ))}
                    {editable && (
                      <button className="add" onClick={() => change({ sort: [...schedule.sort, { field: schedule.fields[0] ?? "class", dir: "asc" }] })}>
                        Add level
                      </button>
                    )}
                  </div>
                )}
                {step === "columns" && (
                  <div className="schedule-step">
                    <p className="lead small">The columns of the table, in their order. A column can have a heading of its own; a number its decimals.</p>
                    {schedule.fields.map((key, k) => {
                      const field = fieldOf(key, columns);
                      const format = schedule.format[key] ?? {};
                      const set = (patch) => change({ format: { ...schedule.format, [key]: { ...format, ...patch } } });
                      return (
                        <div key={key} className="schedule-line">
                          <span className="schedule-column">{field.label}</span>
                          <input value={format.heading ?? ""} disabled={!editable} placeholder={`Heading: ${field.label}`} onChange={(e) => set({ heading: e.target.value })} aria-label={`Heading of ${field.label}`} />
                          {field.numeric && <input className="short" type="number" min="0" max="6" value={format.decimals ?? field.decimals ?? 2} disabled={!editable} onChange={(e) => set({ decimals: Math.max(0, Math.min(6, Number(e.target.value) || 0)) })} aria-label={`Decimals of ${field.label}`} title="Decimals" />}
                          {editable && (
                            <>
                              <button disabled={k === 0} title="Earlier in the table" onClick={() => change({ fields: moved(schedule.fields, k, -1) })}>
                                ↑
                              </button>
                              <button disabled={k === schedule.fields.length - 1} title="Later in the table" onClick={() => change({ fields: moved(schedule.fields, k, 1) })}>
                                ↓
                              </button>
                              <button className="x" disabled={schedule.fields.length === 1} title="Take this column out of the table" onClick={() => change({ fields: schedule.fields.filter((f) => f !== key) })}>
                                ×
                              </button>
                            </>
                          )}
                        </div>
                      );
                    })}
                    {editable && (
                      <select value="" onChange={(e) => e.target.value && change({ fields: [...schedule.fields, e.target.value] })} aria-label="Add a column">
                        <option value="">+ Add a column…</option>
                        <optgroup label="Of every element">
                          {FIELDS.filter((f) => !schedule.fields.includes(f.key)).map((f) => (
                            <option key={f.key} value={f.key}>
                              {f.label}
                            </option>
                          ))}
                        </optgroup>
                        {has.properties.length > 0 && (
                          <optgroup label="Properties">
                            {has.properties.filter((p) => !schedule.fields.includes(`p:${p}`)).map((p) => (
                              <option key={p} value={`p:${p}`}>
                                {p}
                              </option>
                            ))}
                          </optgroup>
                        )}
                      </select>
                    )}
                  </div>
                )}
              </div>
            )}

            {table && (
              <div className="schedule-table">
                <table>
                  <thead>
                    <tr>
                      {table.columns.map((c) => (
                        <th key={c.key} className={c.numeric ? "num" : ""}>
                          {c.label}
                          {c.unit ? <small> {c.unit}</small> : null}
                        </th>
                      ))}
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {table.rows === 0 && (
                      <tr>
                        <td colSpan={table.columns.length + 1} className="none">
                          {records?.length ? "No element of the models in the view is listed: look at the classes and the filters." : "No elements: switch on a model on the tab Model."}
                        </td>
                      </tr>
                    )}
                    {table.groups.map((g) => (
                      <React.Fragment key={g.key}>
                        {table.grouped && (
                          <tr className="group">
                            <td colSpan={table.columns.length}>
                              {table.grouped}: {g.label}
                            </td>
                            <td>
                              <button onClick={() => show(g.ids)} title="Selects the elements of this group in the model">
                                3D
                              </button>
                            </td>
                          </tr>
                        )}
                        {g.rows.map((row, k) => (
                          <tr key={k}>
                            {table.columns.map((c) => (
                              <td key={c.key} className={c.numeric ? "num" : ""}>
                                {shown(row.cells[c.key], c)}
                              </td>
                            ))}
                            <td>
                              <button onClick={() => show(row.ids)} title={`Selects the ${row.ids.length === 1 ? "element" : `${row.ids.length} elements`} of this row in the model`}>
                                3D
                              </button>
                            </td>
                          </tr>
                        ))}
                        {table.grouped && (
                          <tr className="subtotal">
                            {table.columns.map((c, k) => (
                              <td key={c.key} className={c.numeric ? "num" : ""}>
                                {c.numeric ? shown(g.subtotal[c.key], c) : k === 0 ? "Subtotal" : ""}
                              </td>
                            ))}
                            <td />
                          </tr>
                        )}
                      </React.Fragment>
                    ))}
                  </tbody>
                  {table.rows > 0 && (
                    <tfoot>
                      <tr>
                        {table.columns.map((c, k) => (
                          <td key={c.key} className={c.numeric ? "num" : ""}>
                            {c.numeric ? shown(table.total[c.key], c) : k === 0 ? "Total" : ""}
                          </td>
                        ))}
                        <td />
                      </tr>
                    </tfoot>
                  )}
                </table>
              </div>
            )}
          </>
        )}
      </div>
    </section>
  );
}
