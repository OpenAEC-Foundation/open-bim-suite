import { Group, Large, PageTools } from "./Ribbon.jsx";
import React, { useEffect, useState } from "react";
import { ACTOR_ROLES, readProcedures, withProcedures } from "./project.js";

// How the project works: its procedures and its work packages. A procedure is a workflow: steps
// in order, each with who does it (a role on the project) and what it comes to. A work package
// is a piece of work that follows a procedure: what it is, who has it, when it is due, the
// models and documents it is about, and the step it stands at. Both are kept in the project file
// (IFCX), a node each under the project.

const id = () => (crypto.randomUUID ? crypto.randomUUID() : `p-${Date.now()}-${Math.round(Math.random() * 1e6)}`);
const step = (name, role, result = "") => ({ id: id(), name, role, result });
// procedures a project can start from
const TEMPLATES = [
  { name: "Model exchange and check", steps: [["Deliver the model", "Other", "A new version of the model"], ["Check against the other models", "Structural engineer", "Issues (BCF)"], ["Answer the issues", "Other", "Issues answered"], ["Approve the version", "Architect", "Status Approved"]] },
  { name: "Drawing approval", steps: [["Send the drawing", "Steel supplier", "Drawing for review"], ["Review by the structural engineer", "Structural engineer", "Remarks or approval"], ["Review by the architect", "Architect", "Remarks or approval"], ["Final drawing", "Steel supplier", "Drawing for construction"]] },
  { name: "Change request", steps: [["Describe the change", "Contractor", "Change described"], ["Assess the consequences", "Structural engineer", "Consequences for structure, cost and planning"], ["Decide", "Client", "Change accepted or refused"], ["Carry the change through", "Other", "Models and drawings updated"]] },
];
const STATES = ["Not started", "In progress", "Waiting", "Done"];

export default function Procedures({ project, editable, keep }) {
  const [state, setState] = useState(() => readProcedures(project.source));
  const [changed, setChanged] = useState(false);
  useEffect(() => {
    setState(readProcedures(project.source));
    setChanged(false);
  }, [project.id, project.source]);
  const { procedures, packages } = state;
  const set = (patch) => {
    setState((s) => ({ ...s, ...patch }));
    setChanged(true);
  };
  const setProcedure = (p) => set({ procedures: procedures.map((x) => (x.id === p.id ? p : x)) });
  const setPackage = (p) => set({ packages: packages.map((x) => (x.id === p.id ? p : x)) });
  // the parties of the project by their role, and what a package can be about
  const parties = project.parties.map((p) => p.name).filter(Boolean);
  const subjects = [...project.models.map((m) => ({ key: `model:${m.path}`, label: m.name })), ...project.reports.map((r) => ({ key: `report:${r.id}`, label: r.title })), ...project.links.map((l) => ({ key: `document:${l.url}`, label: l.label }))];
  const label = (key) => subjects.find((s) => s.key === key)?.label ?? key;

  const addProcedure = () => set({ procedures: [...procedures, { id: id(), name: "New procedure", purpose: "", steps: [step("First step", "Other")] }] });
  const addPackage = () => set({ packages: [...packages, { id: id(), name: "New work package", procedure: procedures[0]?.id ?? "", step: procedures[0]?.steps[0]?.id ?? "", party: "", status: "Not started", due: "", about: [] }] });
  const save = async () => {
    await keep(withProcedures(project.source, state));
    setChanged(false);
  };
  return (
    <section className="sheet procedures">
      <PageTools>
        <Group name="Workflow">
          <Large icon="list.item-add" label="Add procedure" disabled={!editable} onClick={addProcedure} />
          <Large icon="budget.add-item" label="Add package" disabled={!editable} onClick={addPackage} />
          <Large icon="file.save" label="Save" disabled={!editable || !changed} title="Save in the project file" onClick={save} />
        </Group>
      </PageTools>
      <h1>Procedures</h1>
      <p className="lead">How the project works: the procedures (workflows of steps, each with who does it) and the work packages that follow them. Kept in the project file (IFCX).</p>

      <h2>Procedures ({procedures.length})</h2>
      {procedures.map((p) => (
        <div key={p.id} className="pi-party">
          <div className="opt-type">
            <label className="pi-field">
              <span>Procedure</span>
              <input value={p.name} disabled={!editable} onChange={(e) => setProcedure({ ...p, name: e.target.value })} />
            </label>
            <label className="pi-field">
              <span>What it is for</span>
              <input value={p.purpose ?? ""} disabled={!editable} onChange={(e) => setProcedure({ ...p, purpose: e.target.value })} />
            </label>
            <span className="opt-count">{packages.filter((w) => w.procedure === p.id).length} work packages</span>
            {editable && (
              <button className="pi-remove" onClick={() => set({ procedures: procedures.filter((x) => x.id !== p.id), packages: packages.map((w) => (w.procedure === p.id ? { ...w, procedure: "", step: "" } : w)) })}>
                Remove
              </button>
            )}
          </div>
          <table className="users opt-options">
            <thead>
              <tr>
                <th>#</th>
                <th>Step</th>
                <th>Who</th>
                <th>What it comes to</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {p.steps.map((s, k) => {
                const setStep = (patch) => setProcedure({ ...p, steps: p.steps.map((x) => (x.id === s.id ? { ...x, ...patch } : x)) });
                const move = (by) => {
                  const steps = [...p.steps];
                  const [one] = steps.splice(k, 1);
                  steps.splice(k + by, 0, one);
                  setProcedure({ ...p, steps });
                };
                return (
                  <tr key={s.id}>
                    <td>{k + 1}</td>
                    <td>
                      <input value={s.name} disabled={!editable} onChange={(e) => setStep({ name: e.target.value })} aria-label="Step" />
                    </td>
                    <td>
                      <select value={s.role} disabled={!editable} onChange={(e) => setStep({ role: e.target.value })} aria-label="Who">
                        {[...new Set([s.role, ...ACTOR_ROLES])].filter(Boolean).map((r) => (
                          <option key={r}>{r}</option>
                        ))}
                      </select>
                    </td>
                    <td>
                      <input value={s.result ?? ""} disabled={!editable} onChange={(e) => setStep({ result: e.target.value })} aria-label="What it comes to" />
                    </td>
                    <td className="reports-actions">
                      {editable && (
                        <>
                          <button disabled={k === 0} onClick={() => move(-1)} title="Earlier">↑</button>
                          <button disabled={k === p.steps.length - 1} onClick={() => move(1)} title="Later">↓</button>
                          <button onClick={() => setProcedure({ ...p, steps: p.steps.filter((x) => x.id !== s.id) })}>Remove</button>
                        </>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {editable && (
            <div className="pi-add">
              <button onClick={() => setProcedure({ ...p, steps: [...p.steps, step("New step", "Other")] })}>Add step</button>
            </div>
          )}
        </div>
      ))}
      {editable && (
        <div className="opt-range">
          <button className="add" onClick={addProcedure}>
            Add procedure
          </button>
          <span>or start from</span>
          {TEMPLATES.map((t) => (
            <button key={t.name} className="add" onClick={() => set({ procedures: [...procedures, { id: id(), name: t.name, purpose: "", steps: t.steps.map(([name, role, result]) => step(name, role, result)) }] })}>
              {t.name}
            </button>
          ))}
        </div>
      )}

      <h2>Work packages ({packages.length})</h2>
      {packages.length > 0 && (
        <table className="users wp-table">
          <thead>
            <tr>
              <th>Work package</th>
              <th>Procedure</th>
              <th>Stands at</th>
              <th>Who has it</th>
              <th>Status</th>
              <th>Due</th>
              <th>About</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {packages.map((w) => {
              const procedure = procedures.find((p) => p.id === w.procedure);
              const at = procedure?.steps.findIndex((s) => s.id === w.step) ?? -1;
              const next = procedure && at >= 0 && at < procedure.steps.length - 1 ? procedure.steps[at + 1] : null;
              return (
                <tr key={w.id}>
                  <td>
                    <input value={w.name} disabled={!editable} onChange={(e) => setPackage({ ...w, name: e.target.value })} aria-label="Work package" />
                  </td>
                  <td>
                    <select value={w.procedure} disabled={!editable} onChange={(e) => setPackage({ ...w, procedure: e.target.value, step: procedures.find((p) => p.id === e.target.value)?.steps[0]?.id ?? "" })} aria-label="Procedure">
                      <option value="">None</option>
                      {procedures.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <select value={w.step} disabled={!editable || !procedure} onChange={(e) => setPackage({ ...w, step: e.target.value })} aria-label="Stands at">
                      {(procedure?.steps ?? []).map((s, k) => (
                        <option key={s.id} value={s.id}>
                          {k + 1}. {s.name}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <select value={w.party ?? ""} disabled={!editable} onChange={(e) => setPackage({ ...w, party: e.target.value })} aria-label="Who has it">
                      <option value="">Nobody yet</option>
                      {[...new Set([w.party, ...parties])].filter(Boolean).map((p) => (
                        <option key={p}>{p}</option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <select value={w.status} disabled={!editable} onChange={(e) => setPackage({ ...w, status: e.target.value })} aria-label="Status">
                      {STATES.map((s) => (
                        <option key={s}>{s}</option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <input type="date" value={w.due ?? ""} disabled={!editable} onChange={(e) => setPackage({ ...w, due: e.target.value })} aria-label="Due" />
                  </td>
                  <td>
                    <div className="wp-about">
                      {(w.about ?? []).map((key) => (
                        <span key={key} className="wp-chip">
                          {label(key)}
                          {editable && (
                            <button onClick={() => setPackage({ ...w, about: w.about.filter((x) => x !== key) })} title="Take out of the work package">
                              ×
                            </button>
                          )}
                        </span>
                      ))}
                      {editable && (
                        <select value="" onChange={(e) => e.target.value && setPackage({ ...w, about: [...new Set([...(w.about ?? []), e.target.value])] })} aria-label="Add what it is about">
                          <option value="">Add…</option>
                          {subjects.filter((s) => !(w.about ?? []).includes(s.key)).map((s) => (
                            <option key={s.key} value={s.key}>
                              {s.label}
                            </option>
                          ))}
                        </select>
                      )}
                    </div>
                  </td>
                  <td className="reports-actions">
                    {editable && next && (
                      <button onClick={() => setPackage({ ...w, step: next.id, status: "In progress" })} title={`To the next step: ${next.name} (${next.role})`}>
                        Next step
                      </button>
                    )}
                    {editable && <button onClick={() => set({ packages: packages.filter((x) => x.id !== w.id) })}>Remove</button>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {editable && (
        <div className="pi-actions">
          <button className="add" onClick={addPackage}>
            Add work package
          </button>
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
    </section>
  );
}
