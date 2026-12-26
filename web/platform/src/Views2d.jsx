import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { SheetViewButton, ViewFormat } from "./SheetView.jsx";
import { readDrawingNodes, sameNodes, withDrawingNodes } from "./drawings2d.js";

// The 2D views and the sheets of the project in the project pane: a floor plan of a level, a
// section through the model, and sheets with views on them. A view opens in the place of the 3D
// model; "3D model" brings that back. The tools that mark a drawing (dimension, tag, text,
// coordinate, level mark) are in the ribbon and only work while a 2D view shows. The views, the
// sheets and what marks them are kept in the project file, as the nodes the viewer writes them
// in: read into the viewer once the models are there, written back when a view is made, placed
// or left, and with Save.

export const NO_DRAWING = { levels: [], plans: [], sections: [], sheets: [], shown: { kind: "3d" }, tool: "none", tag_types: [] };

const views2dCount = (d) => d.plans.length + d.sections.length + d.sheets.length;
const count = (answer) => (answer?.plans?.length ?? 0) + (answer?.sections?.length ?? 0) + (answer?.sheets?.length ?? 0);
const kept = (nodes) => nodes.filter((n) => ["o3v::view::plan", "o3v::view::section", "o3v::sheet"].some((key) => n.attributes?.[key])).length;

export default function Views2d({ returnToModel, frame, formatTarget, filter, project, keep, run: send, ready, loaded, session, editable, drawing, setDrawing, text, setText, tagType = "", setTagType, selection, title, folded, onNote, onSaid = onNote, onShow }) {
  const [busy, setBusy] = useState(false);
  const [writing, setWriting] = useState(false);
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
  // the session of the viewer the views of the project file were read into, and whether all came
  const read = useRef({ session: null, all: true });
  // the views the models bring themselves (their own file has them): not the project's to keep
  const own = useRef(new Set());
  useEffect(() => {
    // listed again when the models in the viewer change: the levels come with the models, and a
    // floor plan of the project file finds its level among them
    if (!ready) return setDrawing(NO_DRAWING);
    (async () => {
      const listed = await ask({ action: "list" });
      const nodes = readDrawingNodes(project.source);
      const mine = new Set(nodes.map((n) => n.path));
      const there = listed ? [...listed.plans, ...listed.sections, ...listed.sheets].map((v) => v.path) : [];
      own.current = new Set(there.filter((path) => !mine.has(path)));
      if (!listed || nodes.length === 0 || read.current.session === session || !loaded) return;
      // a floor plan finds its level among those of the models: without levels yet, wait for them
      if (nodes.some((n) => n.attributes?.["o3v::view::plan"]) && listed.levels.length === 0) return;
      // the viewer has views already (the models changed, not the viewer): those are the ones read
      const have = there.filter((path) => mine.has(path)).length;
      if (have > 0) return void (read.current = { session, all: have >= kept(nodes) });
      const taken = await ask({ action: "import", nodes });
      if (!taken) return;
      const came = count(taken) - there.length;
      read.current = { session, all: came >= kept(nodes) };
      if (!read.current.all) onNote(`${kept(nodes) - came} of the 2D views of the project file are not in the viewer: a floor plan needs the model of its level to show. They stay in the project file; nothing is saved over them in this session.`);
    })();
  }, [ready, session]);
  // writes the views of the viewer into the project file, where they differ from what it has
  const save = async (said) => {
    const nodes = readDrawingNodes(project.source);
    if (!editable) return;
    if (nodes.length > 0 && (read.current.session !== session || !read.current.all)) {
      if (said) onNote("Not saved: the 2D views of the project file are not all in the viewer yet. Show the models of their levels first.");
      return;
    }
    const answer = await Promise.resolve(send("drawings", { action: "export" })).catch(() => null);
    if (!answer?.nodes) return;
    const isOwn = (path) => own.current.has(path);
    const views = answer.nodes.filter((n) => !isOwn(n.path)).map((n) => (n.children ? { ...n, children: Object.fromEntries(Object.entries(n.children).filter(([, path]) => !isOwn(path))) } : n));
    if (sameNodes(views, nodes)) return said && onSaid("The 2D views are in the project file as they are.");
    // what is written now is what the viewer has: read for this session
    read.current = { session, all: true };
    // (the viewer has these views: taking them back here would not take them out of it)
    const saved = await keep(withDrawingNodes(project.source, kept(views) > 0 ? views : []), { undo: false });
    if (said && saved) onSaid(`Saved in the project file: ${kept(views)} ${kept(views) === 1 ? "2D view or sheet" : "2D views and sheets"}, with dimensions, tags and texts.`);
  };
  // the sheet or view that shows, written by the viewer and handed to the user as a file
  const write = async (format) => {
    const answer = await ask({ action: "write", format });
    const file = answer?.file;
    if (!file) return;
    const bytes = Uint8Array.from(atob(file.data), (c) => c.charCodeAt(0));
    const types = { pdf: "application/pdf", svg: "image/svg+xml", png: "image/png" };
    const url = URL.createObjectURL(new Blob([bytes], { type: types[file.format] ?? "application/octet-stream" }));
    Object.assign(document.createElement("a"), { href: url, download: file.name }).click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
    onSaid(`${file.name} written (${Math.max(1, Math.round(file.bytes / 1024))} kB): see your downloads.`);
  };
  // an action that changes the views, or leaves one that may have been marked: then saved
  const act = async (args) => {
    const answer = await ask(args);
    if (answer) await save(false);
    return answer;
  };
  // the viewer cannot take a view back, so its removal is asked first
  const remove = (kind, item) => onNote({ text: `The ${kind} ${item.name} goes out of the project with what is drawn on it. This cannot be undone.`, action: `Remove this ${kind}`, run: () => act({ action: "remove", name: item.path }) });
  const showModel = async () => {
    if (!ready || busy || writing) return false;
    onShow?.();
    const result = await act({ action: "show_3d" });
    return result?.shown?.kind === "3d";
  };
  React.useImperativeHandle(returnToModel, () => showModel);
  const open = async (name) => {
    onShow?.();
    await act({ action: "open", name });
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
    await act({ action: "new_section", from, to });
  };
  const shown = drawing.shown ?? { kind: "3d" };
  const views = [...drawing.plans.map((p) => ({ ...p, kind: "plan" })), ...drawing.sections.map((s) => ({ ...s, kind: "section" }))];
  const disabled = !editable || !ready || busy || writing;
  const change = async (args) => {
    if (disabled) return;
    setWriting(true);
    try {
      const result = await act(args);
      if (result && args.action === "place") {
        onShow?.();
        if (result.shown.path !== args.sheet) await ask({ action: "open", name: args.sheet });
      }
    } finally {
      setWriting(false);
    }
  };
  const place = (sheet, view, screen) => change({ action: "place", sheet, view, screen });
  const format = formatTarget && drawing.format && createPortal(
    <ViewFormat format={drawing.format} disabled={disabled}
      change={(patch) => change({ action: "format", view: shown.path, ...patch })} />,
    formatTarget,
  );
  if (filter && ![...views, ...drawing.sheets].some((item) => filter(item.name))) return format;
  const row = (item, kind) => (!filter || filter(item.name)) && (
    <li key={item.path} className={shown.path === item.path ? "on" : ""}>
      <SheetViewButton item={item} kind={kind} frame={frame} sheet={shown.kind === "sheet" ? shown.path : null}
        enabled={!disabled && drawing.sheets.length > 0} onOpen={() => open(item.path)} onPlace={place} />
      <span className="by">{kind}</span>
      {editable && (
        <button className="x" title={`Remove this ${kind}`} aria-label={`Remove the ${kind} ${item.name}`} onClick={() => remove(kind, item)}>
          ×
        </button>
      )}
    </li>
  );
  return (
    <>
      {format}
      <div className="left-panel-toolbar">
        {title ?? <span className="left-panel-title">2D views and sheets</span>}
        {editable && !folded && views2dCount(drawing) > 0 && (
          <button className="bar-action" disabled={busy} onClick={() => save(true)} title="Writes the 2D views, the sheets and their dimensions, tags and texts into the project file">
            Save
          </button>
        )}
        {shown.kind !== "3d" && (
          <button className="bar-action" onClick={showModel} title="Back to the 3D model">
            3D
          </button>
        )}
      </div>
      <div className={folded ? "views2d folded" : "views2d"}>
        {editable && !filter && (
          <div className="views2d-new">
            <select value="" disabled={!ready || busy} onChange={(e) => { if (e.target.value) { onShow?.(); act({ action: "new_plan", level: e.target.value }); } }} aria-label="New floor plan of a level" title="Makes a floor plan of a level and shows it">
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
            <button className="add" disabled={!ready || busy} onClick={() => { onShow?.(); act({ action: "new_sheet", name: `Sheet ${drawing.sheets.length + 1}` }); }} title="Makes an empty sheet to put views on">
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
            {drawing.sheets.map((s) => (!filter || filter(s.name)) && (
              <li key={s.path} data-sheet={s.path} className={shown.path === s.path ? "on sheet" : "sheet"}>
                <button onClick={() => open(s.path)} title="Shows this sheet">
                  {s.name}
                </button>
                <span className="by">
                  {s.views.length} view{s.views.length === 1 ? "" : "s"}
                </span>
                {editable && (
                  <button className="x" title="Remove this sheet" aria-label={`Remove the sheet ${s.name}`} onClick={() => remove("sheet", s)}>
                    ×
                  </button>
                )}
                {editable && views.length > 0 && (
                  <select className="place-view" value="" disabled={disabled} onChange={(e) => e.target.value && place(s.path, e.target.value)} aria-label={`Put a view on ${s.name}`} title="Puts a view on this sheet and lays its views out">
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
          <select className="views2d-export" value="" disabled={busy} onChange={(e) => e.target.value && write(e.target.value)} aria-label={`Export ${shown.name ?? "the drawing"}`} title="Writes the sheet or view that shows as a file, with its dimensions, tags and texts">
            <option value="">Export {shown.name ?? "this drawing"} as…</option>
            <option value="pdf">PDF</option>
            <option value="dwg">DWG</option>
            <option value="dxf">DXF</option>
            <option value="svg">SVG</option>
            <option value="png">PNG</option>
            <option value="ifccad">IFCCAD (IFCX drawing)</option>
          </select>
        )}
        {shown.kind === "plan" && (drawing.tag_types ?? []).length > 0 && setTagType && (
          <label className="views2d-text" title="What the Tag tools of the ribbon write by an element: a click on an element of the floor plan puts this by it. An element of a model that was read says what its properties and its shape say.">
            <span>A tag says</span>
            <select value={tagType || drawing.tag_types[0]} onChange={(e) => setTagType(e.target.value)} aria-label="What a tag says">
              {drawing.tag_types.map((type) => (
                <option key={type} value={type}>
                  {type}
                </option>
              ))}
            </select>
          </label>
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
