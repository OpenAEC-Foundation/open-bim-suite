import React from "react";
import { ROLES } from "./store.js";

// Who may do what: three levels. Kept on this computer for the proof; on the platform the users
// and their rights are those of the environment it runs in.
export default function Admin({ users, setUsers, current, onNote }) {
  const set = (id, patch) => setUsers((all) => all.map((u) => (u.id === id ? { ...u, ...patch } : u)));
  const managers = users.filter((u) => u.role === "beheerder").length;
  return (
    <section className="sheet">
      <h1>Admin</h1>
      <p className="lead">Who may do what on the platform. There are three levels; a higher level may do all a lower one may.</p>
      <ul className="roles">
        {ROLES.map((r) => (
          <li key={r.id}>
            <strong>{r.name}</strong>
            <span>{r.may}</span>
          </li>
        ))}
      </ul>
      <h2>Users</h2>
      <table className="users">
        <thead>
          <tr>
            <th>Name</th>
            <th>Level</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {users.map((u) => {
            const last = u.role === "beheerder" && managers === 1;
            return (
              <tr key={u.id}>
                <td>
                  <input value={u.name} onChange={(e) => set(u.id, { name: e.target.value })} aria-label="Name" />
                </td>
                <td>
                  <select value={u.role} disabled={last} title={last ? "One admin must remain" : ""} onChange={(e) => set(u.id, { role: e.target.value })}>
                    {ROLES.map((r) => (
                      <option key={r.id} value={r.id}>
                        {r.name}
                      </option>
                    ))}
                  </select>
                </td>
                <td>
                  <button disabled={last || u.id === current?.id} aria-label={`Remove ${u.name}`} onClick={() => onNote({ text: `${u.name} is taken off the platform. This cannot be undone.`, action: "Remove this user", run: () => setUsers((all) => all.filter((x) => x.id !== u.id)) })}>
                    Remove
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <button className="add" onClick={() => setUsers((all) => [...all, { id: `u${Date.now()}`, name: "New user", role: "kijker" }])}>
        Add user
      </button>
      <p className="lead small">Proof: the users are kept in this browser only. The link with the sign-in and the groups of the environment is not there yet.</p>
    </section>
  );
}
