import React, { useState } from "react";

// The analysis model in the view: which of its results are drawn. The result set (a load case or
// a combination), the internal force whose line is drawn along the members, the deformed shape,
// the reactions and the supports, the loads of a load case, and how large it all is drawn; and
// the combinations with the load cases and factors they are made of. The viewer draws them: the
// page tells it what (`analysis`) and shows what there is.

const FORCES = [["N", "Normal force"], ["Vy", "Shear force in y"], ["Vz", "Shear force in z"], ["Mx", "Torsion"], ["My", "Bending moment about y"], ["Mz", "Bending moment about z"]];
const label = (x) => [x.number, x.name].filter(Boolean).join(" ");

export default function Analysis({ analysis, set }) {
  const [open, setOpen] = useState(false);
  const [find, setFind] = useState("");
  const shown = analysis.shown;
  const tick = (key, text) => (
    <label className="an-tick">
      <input type="checkbox" checked={Boolean(shown[key])} onChange={(e) => set({ [key]: e.target.checked })} />
      <span>{text}</span>
    </label>
  );
  const combinations = analysis.combinations.filter((c) => !find || label(c).toLowerCase().includes(find.toLowerCase()));
  return (
    <div className="analysis">
      <p className="picked">{analysis.name || "Analysis model"}{analysis.models > 1 ? ` (the first of ${analysis.models})` : ""}</p>
      <label className="field">
        <span>Results</span>
        <select value={shown.set} onChange={(e) => set({ set: Number(e.target.value) })} aria-label="Result set">
          {analysis.sets.length === 0 && <option value={0}>No results in this model</option>}
          {analysis.sets.map((s, k) => (
            <option key={k} value={k}>
              {label(s)}
            </option>
          ))}
        </select>
      </label>
      {analysis.sets.length > 1 && (
        <label className="field">
          <span>Envelope of</span>
          <select value={shown.envelope ?? "none"} onChange={(e) => set({ envelope: e.target.value })} aria-label="Envelope of combinations" title="The highest and the lowest line of the internal force, and the largest reactions, over these combinations">
            <option value="none">None: these results alone</option>
            <option value="all">All combinations</option>
            <option value="uls">ULS combinations</option>
            <option value="sls">SLS combinations</option>
          </select>
        </label>
      )}
      <div className="an-forces" role="group" aria-label="Internal force">
        {FORCES.map(([force, title]) => (
          <button key={force} className={shown.force === force ? "on" : ""} title={title} onClick={() => set({ force: shown.force === force ? "none" : force })}>
            {force}
          </button>
        ))}
      </div>
      {tick("deformed", "Deformed shape")}
      {tick("reactions", "Reactions")}
      {tick("supports", "Supports and hinges")}
      <label className="field">
        <span>Loads</span>
        <select value={shown.case ?? ""} onChange={(e) => set({ case: e.target.value === "" ? null : Number(e.target.value) })} aria-label="Loads of a load case">
          <option value="">None</option>
          {analysis.cases.map((c, k) => (
            <option key={k} value={k}>
              {label(c)}
            </option>
          ))}
        </select>
      </label>
      <div className="an-scale">
        <span>Scale</span>
        <button onClick={() => set({ scale: shown.scale / 1.5 })} title="Smaller">−</button>
        <span className="an-value">{Number(shown.scale).toFixed(2)}</span>
        <button onClick={() => set({ scale: shown.scale * 1.5 })} title="Larger">+</button>
        <button onClick={() => set({ scale: 1 })}>1</button>
      </div>
      <button className="an-open" onClick={() => setOpen(!open)}>
        {open ? "▾" : "▸"} Combinations ({analysis.combinations.length}) and load cases ({analysis.cases.length})
      </button>
      {open && (
        <>
          <input className="an-find" value={find} placeholder="Find a combination" onChange={(e) => setFind(e.target.value)} aria-label="Find a combination" />
          <ul className="an-list">
            {combinations.map((c, k) => (
              <li key={k}>
                <strong>{label(c)}</strong> <span className="an-purpose">{c.purpose}</span>
                <div>{c.terms.map((t) => `${Number(t.factor).toFixed(2)} × ${t.of}`).join(" + ")}</div>
              </li>
            ))}
          </ul>
          <ul className="an-list">
            {analysis.cases.map((c, k) => (
              <li key={k}>
                <strong>{label(c)}</strong> <span className="an-purpose">{c.source}</span>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}
