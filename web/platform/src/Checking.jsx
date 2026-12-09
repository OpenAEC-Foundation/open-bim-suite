import React from "react";
import { atLeast } from "./store.js";

// The checking procedure of a project: which checks run on its models, and whether they run by
// themselves when a new version is linked. The checks themselves run on the server, which the
// proof does not have yet: the procedure is kept, nothing is checked.
export default function Checking({ project, role, checks, setChecks, partyOf }) {
  const edit = atLeast(role, "beheerder");
  const toggle = (id) => setChecks((c) => ({ ...c, list: c.list.map((x) => (x.id === id ? { ...x, on: !x.on } : x)) }));
  return (
    <section className="sheet">
      <h1>Checking</h1>
      <p className="lead">The procedure by which the models of {project ? `${project.number} ${project.name}` : "the project"} are checked.</p>
      <h2>Procedure</h2>
      <label className="check">
        <input type="checkbox" checked={checks.auto} disabled={!edit} onChange={() => setChecks((c) => ({ ...c, auto: !c.auto }))} />
        Run by itself as soon as a new version of a model is linked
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
      <h2>Results</h2>
      <p className="lead">
        No checks have run yet. The checks (clashes and rules) run in the desktop suite; the browser does not have them. On the platform the server runs them, and that service is not connected yet.
      </p>
    </section>
  );
}
