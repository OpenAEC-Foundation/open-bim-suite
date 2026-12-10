import React, { useEffect, useState } from "react";

// The 2D views and the sheets of the project in the project pane: a floor plan of a level, a
// section through the model, and sheets with views on them. A view opens in the place of the 3D
// model; "3D model" brings that back. The tools that mark a drawing (dimension, tag, text,
// coordinate, level mark) are in the ribbon and only work while a 2D view shows. The views are
// those of this session of the viewer.

export const NO_DRAWING = { levels: [], plans: [], sections: [], sheets: [], shown: { kind: "3d" }, tool: "none", tag_types: [] };

export default function Views2d({ run: send, ready, session, editable, drawing, setDrawing, text, setText, selection, title, folded, onNote, onShow }) {
  const [busy, setBusy] = useState(false);
  // the viewer may not be there yet: then a command answers nothing
  const ask = async (args) => {
    setBusy(true);
    try {
      const answer = await Promise.resolve(send("drawings", args));
      if (answer?.shown) setDrawing(answer);
      return answer ?? null;
    } catch (e) {
      onNote(String(e.message ?? e));
      return null;
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    // listed again when the models in the viewer change: the levels come with the models
    if (ready) ask({ action: "list" });
    else setDrawing(NO_DRAWING);
  }, [ready, session]);
  const open = async (name) => {
    onShow?.();
    await ask({ action: "open", name });
  };
  // a section through the middle of what is selected, else of the model: along its length or across
  const cut = async (across) => {
    const id = selection?.elements?.[0];
    const bounds = id !== undefined ? (await Promise.resolve(send("get_element", { id })).catch(() => null))?.bounds : (await Promise.resolve(send("get_state")).catch(() => null))?.model?.bounds;
    const [min, max] = [bounds?.min, bounds?.max];
    if (!min || !max) return onNote("No model to cut yet: load a model, or select an element to cut through.");
    const mid = [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2];
    // the longer side of the model is its length; a section runs a metre past both ends
    const long = max[0] - min[0] >= max[1] - min[1] ? 0 : 1;
    const axis = across ? 1 - long : long;
    const from = [...mid], to = [...mid];
    from[axis] = min[axis] - 1;
    to[axis] = max[axis] + 1;
    onShow?.();
    await ask({ action: "new_section", from, to });
  };
  const shown = drawing.shown ?? { kind: "3d" };
  const views = [...drawing.plans.map((p) => ({ ...p, kind: "plan" })), ...drawing.sections.map((s) => ({ ...s, kind: "section" }))];
  const row = (item, kind) => (
    <li key={item.path} className={shown.path === item.path ? "on" : ""}>
      <button onClick={() => open(item.path)} title={`Shows this ${kind} in the place of the 3D model`}>
        {item.name}
      </button>
      <span className="by">{kind}</span>
      {editable && (
        <button className="x" title={`Remove this ${kind}`} onClick={() => ask({ action: "remove", name: item.path })}>
          ×
        </button>
      )}
    </li>
  );
  return (
    <>
      <div className="left-panel-toolbar">
        {title ?? <span className="left-panel-title">2D views and sheets</span>}
        {shown.kind !== "3d" && (
          <button className="bar-action" onClick={() => ask({ action: "show_3d" })} title="Back to the 3D model">
            3D model
          </button>
        )}
      </div>
      <div className={folded ? "views2d folded" : "views2d"}>
        {editable && (
          <div className="views2d-new">
            <select value="" disabled={!ready || busy} onChange={(e) => { if (e.target.value) { onShow?.(); ask({ action: "new_plan", level: e.target.value }); } }} aria-label="New floor plan of a level" title="Makes a floor plan of a level and shows it">
              <option value="">{drawing.levels.length ? "+ Plan of…" : "+ Plan (no levels in the model)"}</option>
              {drawing.levels.map((l) => (
                <option key={l.path} value={l.path}>
                  {l.name}
                </option>
              ))}
            </select>
            <select value="" disabled={!ready || busy} onChange={(e) => e.target.value && cut(e.target.value === "across")} aria-label="New section" title="Makes a section through the middle of the selected element, else of the model">
              <option value="">+ Section…</option>
              <option value="along">Lengthwise</option>
              <option value="across">Crosswise</option>
            </select>
            <button className="add" disabled={!ready || busy} onClick={() => { onShow?.(); ask({ action: "new_sheet", name: `Sheet ${drawing.sheets.length + 1}` }); }} title="Makes an empty sheet to put views on">
              + Sheet
            </button>
          </div>
        )}
        {views.length + drawing.sheets.length === 0 && <p className="hint">No 2D views yet. Make a floor plan of a level or a section; dimensions, tags, texts and coordinates are put on those, not on the 3D model.</p>}
        <ul className="viewlist">
          {drawing.plans.map((p) => row(p, "plan"))}
          {drawing.sections.map((s) => row(s, "section"))}
        </ul>
        {drawing.sheets.length > 0 && (
          <ul className="viewlist sheets">
            {drawing.sheets.map((s) => (
              <li key={s.path} className={shown.path === s.path ? "on sheet" : "sheet"}>
                <button onClick={() => open(s.path)} title="Shows this sheet">
                  {s.name}
                </button>
                <span className="by">
                  {s.views.length} view{s.views.length === 1 ? "" : "s"}
                </span>
                {editable && (
                  <button className="x" title="Remove this sheet" onClick={() => ask({ action: "remove", name: s.path })}>
                    ×
                  </button>
                )}
                {editable && views.length > 0 && (
                  <select className="place-view" value="" disabled={busy} onChange={(e) => e.target.value && ask({ action: "place", sheet: s.path, view: e.target.value })} aria-label={`Put a view on ${s.name}`} title="Puts a view on this sheet and lays its views out">
                    <option value="">Put a view on it…</option>
                    {views.map((v) => (
                      <option key={v.path} value={v.path}>
                        {v.name}
                      </option>
                    ))}
                  </select>
                )}
              </li>
            ))}
          </ul>
        )}
        {shown.kind !== "3d" && (
          <label className="views2d-text" title="What the Text tool of the ribbon writes at a click in the view">
            <span>Text to place</span>
            <input value={text} onChange={(e) => setText(e.target.value)} placeholder="Text" aria-label="Text to place in the view" />
          </label>
        )}
      </div>
    </>
  );
}
