// The layers of the view, in the right pane: what shows and what does not. First what is drawn
// over the models (the remarks, the grids, their dimensions, the levels, the surface patterns),
// then the layers of all models together (a layer of one name in several models is one line),
// then each model with its own layers. A tick that stands for several things shows a dash when
// only some of them show.
import React, { useMemo, useState } from "react";

const short = (name) => (name.includes(" / ") ? name.split(" / ").slice(1).join(" / ") : name);

function Tri({ list, onChange, label }) {
  const on = list.filter((l) => l.visible).length;
  return <input type="checkbox" checked={list.length > 0 && on === list.length} ref={(el) => el && (el.indeterminate = on > 0 && on < list.length)} disabled={list.length === 0} onChange={() => onChange(on !== list.length)} aria-label={label} />;
}

export default function Layers({ groups, nameOf = (name) => name, inViewer, run, refresh, ready, display, show, patterns, setPatterns, patternCount, hasPatterns, pins, setPins, remarks, opacity, setOpacity }) {
  const [find, setFind] = useState("");
  const [folded, setFolded] = useState({});
  const wanted = find.trim().toLowerCase();
  const hit = (layer) => wanted === "" || short(layer.name).toLowerCase().includes(wanted);
  const set = async (list, visible) => {
    if (list.length === 0) return;
    await Promise.resolve(run("set_layer_visibility", { layers: list.map((l) => l.index), visible })).catch(() => {});
    refresh();
  };
  // the layers of one name, whichever model they are in
  const across = useMemo(() => {
    const byName = new Map();
    for (const [, list] of groups) for (const layer of list) byName.set(short(layer.name), [...(byName.get(short(layer.name)) ?? []), layer]);
    return [...byName.entries()].sort((a, b) => a[0].localeCompare(b[0], undefined, { numeric: true }));
  }, [groups]);
  const all = groups.flatMap(([, list]) => list);
  const fold = (key) => setFolded((f) => ({ ...f, [key]: !f[key] }));
  const head = (key, title, list, extra) => (
    <header className="layers-head">
      <button className="fold-mark" onClick={() => fold(key)} aria-expanded={!folded[key]} aria-label={folded[key] ? `Unfold ${title}` : `Fold ${title}`}>
        {folded[key] ? "▸" : "▾"}
      </button>
      {list && <Tri list={list} onChange={(visible) => set(list, visible)} label={`Everything of ${title}`} />}
      <span className="layers-title" title={title}>
        {title}
      </span>
      {extra}
    </header>
  );
  const line = (key, name, list) => (
    <li key={key}>
      <label title={list.length > 1 ? `${name}: in ${list.length} models` : name}>
        <Tri list={list} onChange={(visible) => set(list, visible)} label={name} />
        <span className="swatch" style={{ background: list[0].color }} />
        <span className="name">{name}</span>
        <span className="n">{list.reduce((n, l) => n + (l.elements ?? 0), 0)}</span>
      </label>
    </li>
  );
  const tick = (label, checked, onChange, disabled = false, count = null) => (
    <li>
      <label className={disabled ? "off" : ""}>
        <input type="checkbox" checked={checked} disabled={!ready || disabled} onChange={(e) => onChange(e.target.checked)} />
        <span className="name">{label}</span>
        {count !== null && <span className="n">{count}</span>}
      </label>
    </li>
  );
  return (
    <div className="layers-pane">
      <section>
        {head("view", "In the view")}
        {!folded.view && (
          <ul>
            {tick("Remarks and issues", pins, setPins, false, remarks)}
            {tick("Grid lines", display.grid_lines, (v) => show({ grid_lines: v }))}
            {tick("Grid dimensions", display.grid_dimensions, (v) => show({ grid_dimensions: v }))}
            {tick("Levels", display.levels_3d, (v) => show({ levels_3d: v }))}
            {tick("Ground grid", display.grid, (v) => show({ grid: v }))}
            {tick("Edges", display.mode === "edges", (v) => show({ mode: v ? "edges" : "solid" }))}
            {tick("Surface patterns", patterns, setPatterns, !hasPatterns, patternCount)}
            <li>
              <label title="How far the grid lines run past their ends to their bubbles (metres)">
                <span className="name indent">Grid extension</span>
                <input className="layers-number" type="number" min="0" max="50" step="0.5" value={display.grid_extension} disabled={!ready} onChange={(e) => show({ grid_extension: Math.max(0, Number(e.target.value) || 0) })} aria-label="Grid extension in metres" />
                <span className="n">m</span>
              </label>
            </li>
          </ul>
        )}
      </section>
      {groups.length === 0 && <p className="hint">No model loaded yet.</p>}
      {groups.length > 0 && <input className="layers-find" type="search" value={find} placeholder="Find a layer" onChange={(e) => setFind(e.target.value)} aria-label="Find a layer" />}
      {groups.length > 1 && (
        <section>
          {head("all", "All models", all, <span className="n">{across.length}</span>)}
          {!folded.all && <ul>{across.filter(([name]) => wanted === "" || name.toLowerCase().includes(wanted)).map(([name, list]) => line(`all:${name}`, name, list))}</ul>}
        </section>
      )}
      {groups.map(([model, list]) => {
        const entry = inViewer.find((m) => list[0].index >= m.first_layer && list[0].index < m.first_layer + m.layers);
        const key = `model:${model}`;
        const shown = list.filter(hit);
        if (wanted !== "" && shown.length === 0) return null;
        const seeThrough = async (value) => {
          if (!entry) return;
          await Promise.resolve(run("model_opacity", { model: entry.index, opacity: value })).catch(() => {});
          refresh();
        };
        return (
          <section key={key}>
            {head(key, nameOf(model), list, <span className="n">{list.length}</span>)}
            {!folded[key] && (
              <>
                {entry && (
                  <label className="see-through" title="Draws the model see-through, so that what lies in or under it shows: a subsurface under a building">
                    <span>See-through</span>
                    <input
                      type="range"
                      min="0.1"
                      max="1"
                      step="0.05"
                      value={opacity[entry.file] ?? 1}
                      onChange={(e) => setOpacity((o) => ({ ...o, [entry.file]: Number(e.target.value) }))}
                      onPointerUp={(e) => seeThrough(Number(e.currentTarget.value))}
                      onKeyUp={(e) => seeThrough(Number(e.currentTarget.value))}
                      aria-label={`How solid ${model} is drawn`}
                    />
                    <span className="n">{Math.round((opacity[entry.file] ?? 1) * 100)}%</span>
                  </label>
                )}
                <ul>{shown.map((layer) => line(layer.index, short(layer.name), [layer]))}</ul>
              </>
            )}
          </section>
        );
      })}
    </div>
  );
}
