import { Group, Large, PageTools } from "./Ribbon.jsx";
import React, { useEffect, useState } from "react";
import { ACTOR_ROLES, saveProject, withDetails } from "./project.js";

// What the project is and who works on it: its number, its name, its client and its place, and
// the parties: each an organisation with its role, its address and the people of it, each with
// what they do and how to reach them, so they can be told when something new is there. A party
// can hold parties of its own (a contractor its subcontractors). It is all kept in the project
// file (IFCX): the parties as actors, nested as they are here.

const id = () => (crypto.randomUUID ? crypto.randomUUID() : `a-${Date.now()}-${Math.round(Math.random() * 1e6)}`);
const organisation = () => ({ id: id(), kind: "organization", role: "Other", name: "", email: "", phone: "", address: "", members: [] });
const person = () => ({ id: id(), kind: "person", role: "", name: "", email: "", phone: "", address: "", members: [] });

function Field({ label, value, onChange, disabled, type = "text", wide }) {
  return (
    <label className={wide ? "pi-field wide" : "pi-field"}>
      <span>{label}</span>
      <input type={type} value={value ?? ""} disabled={disabled} onChange={(e) => onChange(e.target.value)} />
    </label>
  );
}

// One actor: an organisation with its people and the parties under it, or a person.
function Actor({ actor, onChange, onRemove, editable, depth = 0 }) {
  const set = (patch) => onChange({ ...actor, ...patch });
  const setMember = (member) => set({ members: actor.members.map((m) => (m.id === member.id ? member : m)) });
  const removeMember = (member) => set({ members: actor.members.filter((m) => m.id !== member.id) });
  if (actor.kind === "person") {
    return (
      <div className="pi-person">
        <Field label="Name" value={actor.name} disabled={!editable} onChange={(name) => set({ name })} />
        <Field label="Does" value={actor.role} disabled={!editable} onChange={(role) => set({ role })} />
        <Field label="E-mail" type="email" value={actor.email} disabled={!editable} onChange={(email) => set({ email })} />
        <Field label="Phone" value={actor.phone} disabled={!editable} onChange={(phone) => set({ phone })} />
        {editable && (
          <button className="pi-remove" onClick={onRemove} title="Remove this person">
            Remove
          </button>
        )}
      </div>
    );
  }
  const people = actor.members.filter((m) => m.kind === "person");
  const parties = actor.members.filter((m) => m.kind !== "person");
  return (
    <section className={depth ? "pi-party nested" : "pi-party"}>
      <div className="pi-party-head">
        <label className="pi-field">
          <span>Role</span>
          <select value={ACTOR_ROLES.includes(actor.role) ? actor.role : "Other"} disabled={!editable} onChange={(e) => set({ role: e.target.value })}>
            {ACTOR_ROLES.map((r) => (
              <option key={r}>{r}</option>
            ))}
          </select>
        </label>
        <Field label="Organisation" value={actor.name} disabled={!editable} onChange={(name) => set({ name })} wide />
        <Field label="E-mail" type="email" value={actor.email} disabled={!editable} onChange={(email) => set({ email })} />
        <Field label="Phone" value={actor.phone} disabled={!editable} onChange={(phone) => set({ phone })} />
        <Field label="Address" value={actor.address} disabled={!editable} onChange={(address) => set({ address })} wide />
        {editable && (
          <button className="pi-remove" onClick={onRemove} title="Remove this party, its people and the parties under it">
            Remove
          </button>
        )}
      </div>
      {people.length > 0 && (
        <div className="pi-people">
          {people.map((m) => (
            <Actor key={m.id} actor={m} editable={editable} onChange={setMember} onRemove={() => removeMember(m)} depth={depth + 1} />
          ))}
        </div>
      )}
      {parties.map((m) => (
        <Actor key={m.id} actor={m} editable={editable} onChange={setMember} onRemove={() => removeMember(m)} depth={depth + 1} />
      ))}
      {editable && (
        <div className="pi-add">
          <button onClick={() => set({ members: [...actor.members, person()] })}>Add person</button>
          <button onClick={() => set({ members: [...actor.members, organisation()] })}>Add party under this one</button>
        </div>
      )}
    </section>
  );
}

export default function ProjectInfo({ project, editable, onSaved }) {
  const [details, setDetails] = useState(null);
  const [state, setState] = useState(null);
  useEffect(() => {
    setDetails(project ? { number: project.number, name: project.name, client: project.client, location: project.location, description: project.description, parties: project.parties } : null);
    setState(null);
  }, [project?.id, project?.source]);
  if (!project || !details) return <section className="sheet"><p className="lead">Choose a project.</p></section>;
  const set = (patch) => {
    setDetails((d) => ({ ...d, ...patch }));
    setState("changed");
  };
  const count = (list) => list.reduce((n, a) => n + (a.kind === "person" ? 1 : 0) + count(a.members), 0);
  const save = async () => {
    const file = withDetails(project.source, details);
    setState("saving");
    try {
      await saveProject(project.file, file);
      setState("saved");
    } catch (e) {
      // no server that keeps the file: it is handed to the user, and shows until the page is loaded again
      const url = URL.createObjectURL(new Blob([JSON.stringify(file, null, 2)], { type: "application/json" }));
      Object.assign(document.createElement("a"), { href: url, download: project.file.split("/").pop() }).click();
      setTimeout(() => URL.revokeObjectURL(url), 500);
      setState(`downloaded: ${e.message}`);
    }
    onSaved(file);
  };
  const addParty = () => set({ parties: [...details.parties, organisation()] });
  return (
    <section className="sheet project-info">
      <PageTools>
        <Group name="Details">
          <Large icon="team.add" label="Add party" disabled={!editable} onClick={addParty} />
          <Large icon="file.save" label="Save" disabled={!editable || state !== "changed"} onClick={save} />
        </Group>
      </PageTools>
      <h1>Project</h1>
      <p className="lead">What the project is and who works on it. Kept in the project file (IFCX): the parties as actors, each with its people.</p>
      <div className="pi-grid">
        <Field label="Number" value={details.number} disabled={!editable} onChange={(number) => set({ number })} />
        <Field label="Name" value={details.name} disabled={!editable} onChange={(name) => set({ name })} wide />
        <Field label="Client" value={details.client} disabled={!editable} onChange={(client) => set({ client })} wide />
        <Field label="Location" value={details.location} disabled={!editable} onChange={(location) => set({ location })} wide />
        <Field label="Description" value={details.description} disabled={!editable} onChange={(description) => set({ description })} wide />
      </div>
      <h2>
        Parties ({details.parties.length}, {count(details.parties)} people)
      </h2>
      {details.parties.length === 0 && <p className="lead small">No parties yet.</p>}
      {details.parties.map((party) => (
        <Actor
          key={party.id}
          actor={party}
          editable={editable}
          onChange={(changed) => set({ parties: details.parties.map((p) => (p.id === changed.id ? changed : p)) })}
          onRemove={() => set({ parties: details.parties.filter((p) => p.id !== party.id) })}
        />
      ))}
      {editable && (
        <div className="pi-actions">
          <button className="add" onClick={addParty}>
            Add party
          </button>
          <button className="pi-save" disabled={state !== "changed"} onClick={save}>
            Save in the project file
          </button>
          <span className="pi-state">
            {state === "changed" && "Not saved yet"}
            {state === "saving" && "Saving…"}
            {state === "saved" && "Saved in the project file"}
            {state?.startsWith("downloaded") && "This server does not keep files: the project file was downloaded instead"}
          </span>
        </div>
      )}
      {!editable && <p className="lead small">Only an admin changes the project's details.</p>}
    </section>
  );
}
