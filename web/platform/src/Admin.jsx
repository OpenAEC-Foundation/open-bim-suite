import React from "react";
import { ROLES } from "./store.js";

// Who may do what: three levels. Kept on this computer for the proof; on the platform the users
// and their rights are those of the environment it runs in.
export default function Admin({ users, setUsers, current }) {
  const set = (id, patch) => setUsers((all) => all.map((u) => (u.id === id ? { ...u, ...patch } : u)));
  const managers = users.filter((u) => u.role === "beheerder").length;
  return (
    <section className="sheet main-sheet">
      <h1>Beheer</h1>
      <p className="lead">Wie mag wat op het platform. Er zijn drie niveaus; een hoger niveau mag alles van de lagere.</p>
      <ul className="roles">
        {ROLES.map((r) => (
          <li key={r.id}>
            <strong>{r.name}</strong>
            <span>{r.may}</span>
          </li>
        ))}
      </ul>
      <h2>Gebruikers</h2>
      <table className="users">
        <thead>
          <tr>
            <th>Naam</th>
            <th>Niveau</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {users.map((u) => {
            const last = u.role === "beheerder" && managers === 1;
            return (
              <tr key={u.id}>
                <td>
                  <input value={u.name} onChange={(e) => set(u.id, { name: e.target.value })} aria-label="Naam" />
                </td>
                <td>
                  <select value={u.role} disabled={last} title={last ? "Er moet één beheerder blijven" : ""} onChange={(e) => set(u.id, { role: e.target.value })}>
                    {ROLES.map((r) => (
                      <option key={r.id} value={r.id}>{r.name}</option>
                    ))}
                  </select>
                </td>
                <td>
                  <button disabled={last || u.id === current?.id} onClick={() => setUsers((all) => all.filter((x) => x.id !== u.id))}>Verwijderen</button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <button className="add" onClick={() => setUsers((all) => [...all, { id: `u${Date.now()}`, name: "Nieuwe gebruiker", role: "kijker" }])}>Gebruiker toevoegen</button>
      <p className="lead small">Proef: de gebruikers staan alleen in deze browser. De koppeling met de aanmelding en de groepen van de omgeving is er nog niet.</p>
    </section>
  );
}
