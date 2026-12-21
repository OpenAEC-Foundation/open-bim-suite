import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

// Pointer capture keeps a drag inside the app, including in an embedded webview.
// The sheet canvas lives in a separate frame, so only pass its local coordinates.
export function SheetViewButton({ item, kind, enabled, frame, sheet, onOpen, onPlace }) {
  const start = useRef(null);
  const dragged = useRef(false);
  const [drag, setDrag] = useState(null);
  const cancel = () => {
    start.current = null;
    setDrag(null);
  };
  useEffect(() => {
    if (!drag) return;
    const escape = (e) => { if (e.key === "Escape") cancel(); };
    window.addEventListener("keydown", escape);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keydown", escape);
      window.removeEventListener("blur", cancel);
    };
  }, [!!drag]);
  const target = (x, y) => {
    const hit = document.elementFromPoint(x, y);
    const row = hit?.closest("[data-sheet]");
    if (row) return { sheet: row.dataset.sheet, row };
    const rect = frame.current?.getBoundingClientRect();
    if (sheet && rect && (hit === frame.current || hit?.classList.contains("sheet-drop-zone"))) {
      return { sheet, screen: [x - rect.left, y - rect.top, rect.width, rect.height] };
    }
    return null;
  };
  useEffect(() => {
    const row = drag?.target?.row;
    if (!row) return;
    row.classList.add("drop-here");
    return () => row.classList.remove("drop-here");
  }, [drag?.target?.row]);
  const rect = drag && sheet && frame.current?.getBoundingClientRect();
  return (
    <button className="view-source" data-movable={enabled} title={enabled ? "Click to open or drag onto a sheet" : `Open ${kind}`}
      onClick={(e) => { if (!dragged.current || !e.detail) onOpen(); }}
      onPointerDown={(e) => {
        if (e.button !== 0 || !e.isPrimary) return;
        dragged.current = false;
        if (!enabled) return;
        start.current = { x: e.clientX, y: e.clientY, id: e.pointerId };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        const origin = start.current;
        if (!origin || origin.id !== e.pointerId) return;
        const { clientX: x, clientY: y } = e;
        if (!dragged.current && Math.hypot(x - origin.x, y - origin.y) < 5) return;
        dragged.current = true;
        setDrag({ x, y, target: target(x, y) });
      }}
      onLostPointerCapture={cancel} onPointerCancel={cancel}
      onPointerUp={(e) => {
        if (start.current?.id !== e.pointerId) return;
        const drop = dragged.current && enabled && target(e.clientX, e.clientY);
        cancel();
        if (drop) onPlace(drop.sheet, item.path, drop.screen);
      }}>
      {item.name}
      {drag && createPortal(<>
        {rect?.width > 0 && <div className="sheet-drop-zone" aria-hidden="true"
          style={{ left: rect.left, top: rect.top, width: rect.width, height: rect.height }} />}
        <div className={drag.target ? "view-ghost valid" : "view-ghost"} aria-hidden="true"
          style={{ left: drag.x, top: drag.y }}>
          {drag.target?.screen && <span className="drop-center" />}
          {drag.target ? item.name : "Drop on a sheet"}
        </div>
      </>, document.body)}
    </button>
  );
}

export function ViewFormat({ format, disabled, change }) {
  const select = (key, label, values, unit, hint) => {
    const current = Number(format[key].toFixed(3));
    return (
      <label title={hint}>{label}
        <select aria-label={hint} value={current} disabled={disabled}
          onChange={(e) => change({ [key]: Number(e.target.value) })}>
          {[...new Set([...values, current])].sort((a, b) => a - b).map((value) =>
            <option key={value} value={value}>{unit ? value + " mm" : "1:" + value}</option>)}
        </select>
      </label>
    );
  };
  const pens = [0.1, 0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1, 1.4];
  return <div className="view-format">
    <div>
      {select("scale", "Scale", [1, 2, 5, 10, 20, 25, 50, 75, 100, 150, 200, 250, 500, 1000], false, "View scale including placed copies")}
      {select("text_mm", "Text", [1.8, 2.5, 3.5, 5, 7, 10], true, "New text height")}
    </div>
    <div>
      {select("cut_mm", "Cut", pens, true, "Cut line weight")}
      {select("beyond_mm", "Beyond", pens, true, "Projection line weight")}
    </div>
    <div>
      {[["hatched", "Hatching"], ["grids", "Grids"]].map(([key, label]) =>
        <label key={key}><input type="checkbox" disabled={disabled} checked={format[key]}
          onChange={(e) => change({ [key]: e.target.checked })} />{label}</label>)}
    </div>
  </div>;
}
