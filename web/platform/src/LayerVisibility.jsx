import React, { useState } from "react";

function layerName(name) {
  const split = name.indexOf(" / ");
  return split < 0 ? name : name.slice(split + 3);
}

export default function LayerVisibility({ groups, disabled, onToggle, renderOpacity }) {
  const [search, setSearch] = useState("");
  const query = search.trim().toLowerCase();
  const matches = groups.map(({ model, items, name }) => ({
    model, items, name,
    rows: query ? items.filter((layer) => layerName(layer.name).toLowerCase().includes(query)) : items,
  })).filter(({ rows }) => rows.length);

  return (
    <div className="layer-visibility">
      <input type="search" className="layer-search" aria-label="Search layers" placeholder="Search layers"
        value={search} onChange={(e) => setSearch(e.target.value)} />
      {!groups.length ? <p className="hint">Turn on a model on the left to see its layers.</p>
        : !matches.length && <p className="hint">No matching layers.</p>}
      {matches.map(({ model, items, name, rows }) => {
        const shown = items.filter((layer) => layer.visible).length;
        return (
          <section key={model.index}>
            <label className="layer-heading" title={model.file}>
              <input type="checkbox" checked={shown === items.length} disabled={disabled}
                ref={(el) => { if (el) el.indeterminate = shown > 0 && shown < items.length; }}
                aria-label={`All layers of ${name}`}
                onChange={(e) => onToggle(items, e.target.checked)} />
              <span className="name">{name}</span>
              <span className="n" title="Visible layers / total layers">{shown}/{items.length}</span>
            </label>
            {renderOpacity?.(model, name)}
            <ul className="layers">
              {rows.map((layer) => (
                <li key={layer.index}>
                  <label title={layer.name}>
                    <input type="checkbox" checked={layer.visible} disabled={disabled}
                      aria-label={layerName(layer.name)} onChange={(e) => onToggle([layer], e.target.checked)} />
                    <span className="swatch" style={{ background: layer.color }} />
                    <span className="name">{layerName(layer.name)}</span>
                    <span className="n" title="Elements">{layer.elements}</span>
                  </label>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
