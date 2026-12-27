import React from "react";
import { TreeIcon } from "./ProjectTree.jsx";

// What the page has to say, over whatever tab shows: an error (a text, a list of them, or
// `{ text, action, run }` with what can be done about it) or what went well (`{ info }`). A screen reader reads both.
export default function Note({ note, onClose }) {
  const info = note?.info;
  const text = info ?? note?.text ?? note;
  return (
    <div className="page-note" role={info ? "status" : "alert"}>
      {text && (
        <div className={info ? "note info" : "note"} onKeyDown={(e) => e.key === "Escape" && onClose()}>
          {Array.isArray(text) ? <ul>{text.map((line, k) => <li key={k}>{line}</li>)}</ul> : <span>{text}</span>}
          {note.action && <button onClick={() => { onClose(); note.run(); }}>{note.action}</button>}
          <button className="x" onClick={onClose} aria-label="Close this message" title="Close"><TreeIcon name="close" /></button>
        </div>
      )}
    </div>
  );
}
