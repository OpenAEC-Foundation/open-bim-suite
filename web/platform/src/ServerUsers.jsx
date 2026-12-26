import React, { useEffect, useState } from "react";
import { peopleOf } from "./server.js";
import { ROLES } from "./store.js";

// The users of the platform's server, for an admin who is signed in: the server holds everyone to
// their level, whatever the page shows.
export default function ServerUsers({ me, onNote }) {
  const [users, setUsers] = useState(null);
  const [name, setName] = useState("");
  const [role, setRole] = useState("kijker");
  const [key, setKey] = useState(null);
  const [busy, setBusy] = useState(false);
  // does it, says what goes wrong, and shows the list as the server has it by then
  const act = async (work) => {
    setBusy(true);
    try {
      await work?.();
    } catch (e) {
      onNote(String(e.message ?? e));
    }
    await peopleOf().list().then(setUsers).catch((e) => onNote(`The users could not be read: ${e.message ?? e}`));
    setBusy(false);
  };
  useEffect(() => {
    act();
  }, []);
  const add = (e) => {
    e.preventDefault();
    const wanted = name.trim();
    if (!wanted) return;
    act(async () => {
      setKey({ name: wanted, text: await peopleOf().add(wanted, role) });
      setName("");
    });
  };
  const level = (value, onChange, label, disabled) => (
    <select value={value} disabled={busy || disabled} onChange={(e) => onChange(e.target.value)} aria-label={label}>
      {ROLES.map((r) => (
        <option key={r.id} value={r.id}>
          {r.name}
        </option>
      ))}
    </select>
  );
  return (
    <section className="sheet">
      <h1>Admin</h1>
      <p className="lead">Who may do what on this platform. The server holds everyone to their level.</p>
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
          {(users ?? []).map((u) => (
            <tr key={u.id}>
              <td>
                {u.name}
                {u.name === me.name ? " (you)" : ""}
              </td>
              <td>{level(u.role, (next) => act(() => peopleOf().change(u.name, next)), `Level of ${u.name}`, u.name === me.name)}</td>
              <td>
                <button disabled={busy || u.name === me.name} aria-label={`Remove ${u.name}`} onClick={() => onNote({ text: `${u.name} can no longer sign in, and is out at once. This cannot be undone.`, action: "Remove this user", run: () => act(() => peopleOf().remove(u.name)) })}>
                  Remove
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <form className="opt-range" onSubmit={add}>
        <input value={name} onChange={(e) => setName(e.target.value)} placeholder="Name" aria-label="Name of the new user" />
        {level(role, setRole, "Level of the new user")}
        <button className="add" disabled={busy || !name.trim()}>
          Add user
        </button>
      </form>
      {key && (
        <p className="lead" role="status">
          The key {key.name} signs in with: <code>{key.text}</code>. Hand it over now: it is not shown again.
        </p>
      )}
    </section>
  );
}
