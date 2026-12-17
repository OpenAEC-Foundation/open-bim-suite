import React, { useEffect, useRef, useState } from "react";
import { CloudChoices } from "../../Supercloud.jsx";
import { connect, openLink } from "../../viewer.js";
import { appliesTo, filterTopics, matchesText } from "./catalogue.js";

function Preview({ file }) {
  const frame = useRef(null);
  const [message, setMessage] = useState("Loading 3D preview…");
  useEffect(() => {
    let active = true;
    const link = connect(frame.current, { onReady: async () => {
      try {
        await link.run("set_display", { model_origins: false, grid: false, grid_lines: false, levels_3d: false });
        await openLink(link, file, 0);
        await link.run("zoom_to", { target: "visible" });
        if (active) setMessage("");
      } catch (e) {
        if (active) setMessage(String(e.message ?? e));
      }
    } });
    return () => { active = false; link.close(); };
  }, [file]);
  return <div className="buyer-preview">
    {message && <p role="status">{message}</p>}
    <iframe ref={frame} title="Option preview" src="/viewer/index.html?embed=1&product=platform" />
  </div>;
}

export default function Catalogue({ issues, sync, choices, openPdf, project, rows, plots, types, discuss, disabled, toggle, editable }) {
  const [query, search] = useState("");
  const [number, choose] = useState("");
  const [group, filter] = useState("");
  const [typeId, showType] = useState("");
  const [selected, select] = useState("");
  const [recorded, onlyRecorded] = useState(false);
  const [limit, setLimit] = useState(60);
  const list = useRef(null);
  useEffect(() => {
    setLimit(60);
    select("");
    list.current?.scrollTo(0, 0);
  }, [number, typeId, group, query, recorded]);
  const plot = plots.find((p) => p.id === number);
  const submitted = new Set(choices.filter((c) => !plot || c.plot === plot.id).flatMap((c) => c.matches));
  const related = plot ? filterTopics(issues, { plot: plot.id, query: "" }) : [];
  const visible = rows.filter(({ type, option }) => appliesTo(type, option, plot)
    && (!recorded || (plot ? option.recorded?.[plot.id] : Object.keys(option.recorded ?? {}).length))
    && (!typeId || type.id === typeId) && (!group || option.group === group)
    && matchesText([type.name, option.name, option.code, option.description, option.group], query));
  const current = visible.find(({ option }) => option.id === selected) ?? visible[0];
  const option = current?.option;
  const source = sync && /^[a-f0-9]{20}\.(pdf|ifc)$/.test(option?.asset)
    ? { url: sync.base + option.asset, path: option.asset, label: option.name }
    : project.links.find((l) => l.path === option?.document);
  const records = plot ? plots.filter((p) => p === plot) : plots;
  const quantities = records.filter((p) => option?.recorded?.[p.id]).map((p) => p.number + " × " + option.recorded[p.id]);
  const model = source && /\.ifcx?$/i.test(source.path);
  const groups = [...new Set(rows.map((r) => r.option.group).filter(Boolean))].sort();
  const plotChoices = (row) => plots.filter((p) => appliesTo(row.type, row.option, p));
  return <>
    <div className="buyer-tools">
      {rows.some((r) => r.option.recorded) && <label title="Includes requests, offers and orders">
        <input type="checkbox" checked={recorded} onChange={(e) => onlyRecorded(e.target.checked)} /> On checklist
      </label>}
      <input type="search" placeholder="Search options" aria-label="Search options" value={query} onChange={(e) => search(e.target.value)} />
      <select aria-label="Build number" value={number} onChange={(e) => { choose(e.target.value); showType(""); filter(""); }}>
        <option value="">All build numbers</option>
        {plots.map((p) => <option key={p.id} value={p.id}>No. {p.number}</option>)}
      </select>
      {plot && <button type="button" className="plot-mail" disabled={disabled}
        onClick={() => discuss({ plot: plot.id })}>No. {plot.number} · Communication ({related.length})</button>}
      <select aria-label="Filter house type" disabled={!!plot} value={typeId} onChange={(e) => showType(e.target.value)}>
        <option value="">All house types</option>
        {types.map((t) => <option key={t.id} value={t.id}>{t.name}</option>)}
      </select>
      <select aria-label="Option group" value={group} onChange={(e) => filter(e.target.value)}>
        <option value="">All groups</option>
        {groups.map((g) => <option key={g}>{g}</option>)}
      </select>
    </div>
    <CloudChoices choices={choices} plot={plot} />
    <div className="buyer-grid">
      <div className="buyer-list" ref={list}>
        <b>{visible.length} of {rows.length} options</b>
        {visible.slice(0, limit).map((row) => <button key={row.option.id} aria-pressed={option === row.option} onClick={() => select(row.option.id)}>
          <small>{[row.option.group, row.type.name].filter(Boolean).join(" · ")}</small>
          <strong>{[row.option.code, row.option.name].filter(Boolean).join(" · ")}</strong>
          <small>{submitted.has(row.option.id) && "Supercloud choice · "}{plot ? (row.chosen.includes(plot.number) ? "Selected locally" : "No local selection") : row.chosen.length + " selected"} · {row.topics} {row.topics === 1 ? "discussion" : "discussions"}</small>
        </button>)}
        {visible.length > limit && <button onClick={() => setLimit(limit + 60)}>Show more options</button>}
        {!visible.length && <p>{rows.length ? "No matching options." : "Use Manage options to add house types and choices."}</p>}
      </div>
      {current && <article className="buyer-detail">
        <small>{[option.code, option.group].filter(Boolean).join(" · ")}</small>
        <h2>{option.name}</h2>
        {option.archived && <p>Archived · Missing from the latest list</p>}
        {submitted.has(option.id) && <p className="buyer-record">Included in a Supercloud choice</p>}
        <p>{option.description}</p>
        {!!quantities.length && <p className="buyer-record"><strong>Checklist · {quantities.join(", ")}</strong><br />
          Includes requests, offers and orders. Confirmation status is not specified.</p>}
        {option.price != null && <p>{option.price}</p>}
        <p>{current.type.name} · Build numbers · {plotChoices(current).map((p) => p.number).join(", ") || "Unassigned"}</p>
        <div className="buyer-tools">
          {plot && <label><input type="checkbox" disabled={!editable || option.archived} checked={plot.options.includes(option.id)} onChange={() => toggle(plot, option.id)} /> {sync ? "Local selection for" : "Selected for"} {plot.number}</label>}
          <button disabled={disabled} title={disabled ? "Save changes before opening discussions" : undefined}
            onClick={() => discuss({ option: option.id, plot: plot?.id || "" })}>Option discussion ({plot ? related.filter((i) => i.buyer?.option === option.id).length : current.topics})</button>
          {source && /[.]pdf$/i.test(source.path) && <button onClick={() => openPdf({ ...source, page: option.page })}>
            View source · page {option.page}
          </button>}
          {source && <a href={source.url} download>Download {source.path.split(".").pop().toUpperCase()}</a>}
        </div>
        {model && <Preview key={source.url} file={source.url} />}
      </article>}
    </div>
  </>;
}
