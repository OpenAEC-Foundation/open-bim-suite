import React from "react";

// The edge between two parts of the page: dragged with the mouse, or moved with the arrow keys
// when it has the focus (Home and End to its ends, Enter to its own place).
export default function PaneEdge({ label, value, min, max, own, step, set, onMouseDown, className = "", unit = "px", hidden }) {
  const keys = (e) => {
    const to = { ArrowLeft: value - step, ArrowRight: value + step, Home: min, End: max, Enter: own }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    set(Math.min(Math.max(to, min), max));
  };
  const now = Math.round(Math.min(Math.max(value, min), max));
  return (
    <div className={`pane-resize ${className}`} hidden={hidden} role="separator" tabIndex={0} aria-orientation="vertical" aria-label={label}
      aria-valuenow={now} aria-valuemin={min} aria-valuemax={max} aria-valuetext={`${now} ${unit}`}
      onMouseDown={onMouseDown} onDoubleClick={() => set(own)} onKeyDown={keys}
      title={`${label}: drag it, or use the arrow keys; double click for its own place`} />
  );
}
