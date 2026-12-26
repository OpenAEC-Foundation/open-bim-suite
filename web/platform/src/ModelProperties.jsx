import React, { useState } from "react";
import { readOptions } from "./project.js";
import { STATUS_NAMES, statusName } from "./store.js";

export default function ModelProperties({ model, version, party, project, admin, contributes, onSave, onStatus }) {
  const [name, setName] = useState("");
  const [saving, setSaving] = useState(false);
  const git = model.git ?? {};
  const branches = git.branches?.length ? git.branches : [{ name: "main", from: "", note: "" }];
  const current = branches.find((b) => b.name === git.current) ?? branches[0];
  const save = async (patch) => {
    setSaving(true);
    try {
      await onSave({ ...git, branches, current: current.name, ...patch });
      setName("");
    } finally {
      setSaving(false);
    }
  };
  const removeReason = () => {
    if (current.name === "main") return "The main branch is protected";
    const child = branches.find((b) => b.from === current.name);
    if (child) return `Used by branch ${child.name}`;
    const option = readOptions(project.source).types.filter((type) => !type.model || type.model === model.path).flatMap((type) => type.options).find((o) => o.branch === current.name);
    return option ? `Used by option ${option.name}` : "";
  };
  const reason = git.enabled && contributes ? removeReason() : "";
  return (
    <section className="model-properties" aria-label="Model properties">
      <h3>{model.name}</h3>
      <dl className="properties">
        <dt>Party</dt><dd>{party}</dd>
        <dt>Discipline</dt><dd>{model.discipline || "–"}</dd>
        <dt>Version</dt><dd>{version.version}</dd>
        <dt>Status</dt><dd>
          {contributes && onStatus && !version.file.startsWith("blob:") ? (
            <select value={statusName(version.status)} onChange={(e) => onStatus(version.version, e.target.value)} aria-label={`Status of version ${version.version}`}>
              {STATUS_NAMES.map((s) => <option key={s}>{s}</option>)}
            </select>
          ) : statusName(version.status)}
        </dd>
      </dl>
      <div className="git">
        <label className="git-on">
          <input type="checkbox" checked={!!git.enabled} disabled={!admin || saving}
            onChange={(e) => save({ enabled: e.target.checked })} />
          IFC-Git
        </label>
        {!model.path && <small>Changes apply to this session only.</small>}
        {git.enabled && (
          <>
            <label className="field">
              <span>Branch</span>
              <select value={current.name} disabled={!contributes || saving} onChange={(e) => save({ current: e.target.value })}>
                {branches.map((b) => <option key={b.name} value={b.name}>{b.name}{b.from ? ` (from ${b.from})` : ""}</option>)}
              </select>
            </label>
            {contributes && (
              <div className="git-new">
                <input value={name} disabled={saving} placeholder="New branch" aria-label="Name of the new branch" onChange={(e) => setName(e.target.value)} />
                <button disabled={saving || !/^[A-Za-z0-9][A-Za-z0-9._/-]*$/.test(name) || branches.some((b) => b.name === name)}
                  title={`Create a branch from ${current.name}`}
                  onClick={() => save({ branches: [...branches, { name, from: current.name, note: "" }], current: name })}>
                  + Branch
                </button>
                <button disabled={saving || !!reason} title={reason || `Remove ${current.name}`}
                  onClick={() => save({ branches: branches.filter((b) => b !== current), current: current.from || "main" })}>
                  Remove
                </button>
              </div>
            )}
          </>
        )}
      </div>
    </section>
  );
}
