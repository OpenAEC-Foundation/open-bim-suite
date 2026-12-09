import React from "react";
import { atLeast } from "./store.js";

// The checking procedure of a project: which checks run on its models, and whether they run by
// themselves when a new version is linked. The checks themselves run on the server, which the
// proof does not have yet: the procedure is kept, nothing is checked.
export default function Checking({ project, role, checks, setChecks, partyOf }) {
  const edit = atLeast(role, "beheerder");
  const toggle = (id) => setChecks((c) => ({ ...c, list: c.list.map((x) => (x.id === id ? { ...x, on: !x.on } : x)) }));
  return (
    <section className="sheet main-sheet">
      <h1>Controle</h1>
      <p className="lead">De procedure waarmee de modellen van {project ? `${project.number} ${project.name}` : "het project"} gecontroleerd worden.</p>
      <h2>Procedure</h2>
      <label className="check">
        <input type="checkbox" checked={checks.auto} disabled={!edit} onChange={() => setChecks((c) => ({ ...c, auto: !c.auto }))} />
        Automatisch uitvoeren zodra een nieuwe versie van een model gekoppeld wordt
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
      {!edit && <p className="lead small">Alleen een beheerder legt de procedure vast.</p>}
      <h2>Modellen in de controle</h2>
      <table className="users">
        <thead>
          <tr>
            <th>Model</th>
            <th>Partij</th>
            <th>Versie</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>
          {(project?.models ?? []).map((m) => (
            <tr key={m.id}>
              <td>{m.name}</td>
              <td>{partyOf(m)}</td>
              <td>{m.versions[0].version} · {m.versions[0].date}</td>
              <td>{m.versions[0].status}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <h2>Uitkomsten</h2>
      <p className="lead">Nog geen controles uitgevoerd. De controles (clashes en regels) draaien in de desktop-suite; in de browser zijn ze er niet. Op het platform voert de server ze uit, en die dienst is nog niet gekoppeld.</p>
      <button className="add" disabled title="De rekendienst is nog niet gekoppeld">Nu controleren</button>
    </section>
  );
}
