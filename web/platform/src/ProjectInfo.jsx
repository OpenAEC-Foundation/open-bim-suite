import { Group, Large, PageTools } from "./Ribbon.jsx";
import React from "react";
import { ACTOR_ROLES, readDetails, withDetails } from "./project.js";
import { DraftTools, useDraft } from "./useDraft.jsx";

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

export default function ProjectInfo(props) {
  return props.project ? <Details {...props} /> : <section className="sheet"><p className="lead">Choose a project.</p></section>;
}

function Details({ project, editable, keep }) {
  const draft = useDraft(project, "Project", readDetails);
  const details = draft.value;
  const set = (patch) => draft.set((d) => ({ ...d, ...patch }));
  const count = (list) => list.reduce((n, a) => n + (a.kind === "person" ? 1 : 0) + count(a.members), 0);
  const save = () => draft.save((value) => keep(withDetails(project.source, value), { label: "the details of the project" }));
  const addParty = () => set({ parties: [...details.parties, organisation()] });
  return (
    <section className="sheet project-info">
      <PageTools>
        <Group name="Details">
          <Large icon="team.add" label="Add party" disabled={!editable} onClick={addParty} />
        </Group>
      </PageTools>
      <DraftTools draft={draft} editable={editable} onSave={save} />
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
          <button className="pi-save" disabled={!draft.changed} onClick={save}>
            Save in the project file
          </button>
          <span className="pi-state">{draft.changed ? "Not saved yet" : ""}</span>
        </div>
      )}
      {!editable && <p className="lead small">Only an admin changes the project's details.</p>}
    </section>
  );
}
