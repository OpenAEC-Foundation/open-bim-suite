import React, { useState } from "react";
import { COLOURS } from "./compare.js";

const MOST = 200;
const KINDS = [["added", "New"], ["removed", "Gone"], ["changed", "Changed"]];

/** What differs between two versions of a model, beside the view that shows it in colour. */
export default function Compare({ outcome, busy, onShow, onClose }) {
  const [kind, setKind] = useState(KINDS.find(([k]) => outcome[k].length > 0)?.[0] ?? "changed");
  const list = outcome[kind];
  return (
    <section className="compare" aria-label="Two versions compared">
      <h3>{outcome.name}</h3>
      <p className="hint">
        Version {outcome.after} against version {outcome.before}. Unchanged: {outcome.same}{outcome.unmatched > 0 ? `; without a GlobalId to know them by: ${outcome.unmatched}` : ""}.
      </p>
      <ul className="versions">
        {KINDS.map(([k, name]) => (
          <li key={k}>
            <button className={kind === k ? "version on" : "version"} aria-pressed={kind === k} onClick={() => setKind(k)}>
              <span className="swatch" style={{ background: `rgb(${COLOURS[k].join(" ")})` }} />
              <span className="what">{name}</span>
              <span className="n">{outcome[k].length}</span>
            </button>
          </li>
        ))}
      </ul>
      {list.length === 0 ? <p className="hint">None.</p> : (
        <ul className="versions differences">
          {list.slice(0, MOST).map((e) => (
            <li key={e.globalId}>
              <button className="version" disabled={busy} onClick={() => onShow(e)} title={e.what.length > 0 ? `Differs in: ${e.what.join(", ")}` : "Shows this element"}>
                <span className="what">
                  {e.name}
                  <small>{[e.type, e.what.slice(0, 3).join(", ") + (e.what.length > 3 ? ` and ${e.what.length - 3} more` : "")].filter(Boolean).join(" · ")}</small>
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {list.length > MOST && <p className="hint">The first {MOST} of {list.length}.</p>}
      <p className="hint">Compared by properties and outer size; a change of shape within the same size is not seen.</p>
      <button className="bar-action" disabled={busy} onClick={onClose}>
        Close the comparison
      </button>
    </section>
  );
}
