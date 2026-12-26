import React, { useRef, useState } from "react";
import { DOCUMENT_PARTIES } from "./project.js";
import { opensInPdfStudio } from "./files.js";
import { STATUS, STATUS_NAMES, statusName, useStored } from "./store.js";

const paths = {
  arrow: "M9 5l7 7-7 7",
  collapse: "M6 11l6-6 6 6M6 19l6-6 6 6",
  expand: "M6 5l6 6 6-6M6 13l6 6 6-6",
  panel: "M3 4h18v16H3zM9 4v16M16 9l-3 3 3 3",
  group: "M4 3h7v5H4zM7 8v11h5M7 12h5M12 10h8v4h-8zM12 17h8v4h-8z",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6",
  models: "M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10",
  views2d: "M3 3h18v18H3zM3 11h7V3M10 15v6M15 11h6",
  views: "M2 12Q12-3 22 12 12 27 2 12zM15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  drawings: "M3 5h18v14H3zM6 15l4-6 3 4 2-2 3 4z",
  bcf: "M3 4h18v13H9l-5 4v-4H3zM7 9h10M7 12h6",
  reports: "M5 3h14v18H5zM9 8h6M9 12h6M9 16h4",
  documents: "M2 6V4h8l2 3h10v13H2zM2 10h20",
  file: "M5 2h9l5 5v15H5zM13 2v6h6M8 12h8M8 16h6",
  dwg: "M5 2h9l5 5v15H5zM13 2v6h6M8 18l7-7v7z",
  close: "M6 6l12 12M18 6L6 18",
  undo: "M8 4L3 9l5 5M3 9h11a6 6 0 0 1 0 12h-4",
  redo: "M16 4l5 5-5 5M21 9H10a6 6 0 0 0 0 12h4",
  ellipsis: "M5 12h.2M12 12h.2M19 12h.2",
};

export function TreeIcon({ name }) {
  return (
    <svg className={'tree-icon tree-' + name} width="16" height="16" viewBox="0 0 24 24"
      fill="none" stroke="currentColor" strokeWidth={name === "ellipsis" ? 3.5 : 1.8}
      strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={paths[name]} />
    </svg>
  );
}

export function useProjectTree(links) {
  const [saved, save] = useStored("obp.sections", {});
  const [search, setQuery] = useState("");
  const [temporary, setTemporary] = useState({});
  const [narrow, setNarrow] = useStored("obp.project-collapsed", false);
  const [settings, setSettings] = useState(false);
  const [byParty, setByParty] = useStored("obp.group-by-party", false);
  const body = useRef(null);
  const query = search.trim().toLowerCase();
  const state = query ? temporary : saved;
  const update = query ? setTemporary : save;
  // Open the first populated document folder until the user chooses a layout.
  const firstParty = React.useMemo(() =>
    DOCUMENT_PARTIES.find((party) => links?.some((item) => item.party === party)) ?? "unsorted",
    [links]);
  const closed = (id) => {
    if (state[id] != null || state.all != null) return state[id] ?? state.all;
    if (query) return false;
    if (id.startsWith("documents:")) return id !== "documents:" + firstParty;
    return ["documents", "views2d", "drawings", "reports", "bcf"].includes(id);
  };
  const fold = (id) => update({ ...state, [id]: !closed(id) });
  const reset = (all) => {
    update({ all });
    if (body.current) body.current.scrollTop = 0;
  };
  const setSearch = (text) => {
    if (text.trim()) setSettings(false);
    setQuery(text);
    setTemporary({});
    if (body.current) body.current.scrollTop = 0;
  };
  const toggleSettings = () => {
    if (!settings && body.current) body.current.scrollTop = 0;
    setSettings(!settings);
  };
  return { body, settings, toggleSettings, byParty, setByParty, search, setSearch, closed, fold, reset, narrow, setNarrow };
}

export function TreeHeader({ tree }) {
  return (
    <div className="tree-top">
      <div className="tree-toolbar">
        <button className="tree-project" onClick={tree.toggleSettings} aria-expanded={tree.settings}
          aria-label="Project settings" title="Switch project or manage branches">
          Project <TreeIcon name="arrow" />
        </button>
        <span className="tree-spacer" />
        <button className="tree-collapse" onClick={() => tree.reset(true)} aria-label="Collapse all" title="Collapse all"><TreeIcon name="collapse" />Collapse all</button>
        <button onClick={() => tree.reset(false)} aria-label="Expand all" title="Expand all"><TreeIcon name="expand" /></button>
        <button onClick={() => tree.setNarrow(true)} aria-label="Hide project browser" title="Hide project browser"><TreeIcon name="panel" /></button>
      </div>
      <div className="tree-search">
        <TreeIcon name="search" />
        <input type="search" value={tree.search} placeholder="Search project" aria-label="Search in the project"
          onChange={(e) => tree.setSearch(e.target.value)} onKeyDown={(e) => { if (e.key === "Escape") tree.setSearch(""); }} />
      </div>
    </div>
  );
}

export function Branch({ tree, id, label, count, root = false }) {
  const collapsed = tree.closed(id);
  const toggle = () => tree.fold(id);
  return (
    <button className={root ? "left-panel-title fold-title" : "doc-party"}
      aria-expanded={!collapsed} onClick={toggle}
      onKeyDown={(e) => {
        if (e.key === (collapsed ? "ArrowRight" : "ArrowLeft")) {
          e.preventDefault();
          toggle();
        }
      }}>
      <TreeIcon name="arrow" />
      {root && <TreeIcon name={id} />}
      <span className="tree-caption">{label}</span>
      {count != null && <span className="tree-count">{count}</span>}
    </button>
  );
}

function DocumentRow({ item, party, onParty, onStatus, onShow, onPdf, active, projectNumber }) {
  const [more, setMore] = useState(false);
  const action = useRef(null);
  const { url, label, revisions, versions } = item;
  const pdf = opensInPdfStudio(url);
  const latest = revisions.at(-1);
  const ext = (item.path || url).split(/[?#]/)[0].split(".").pop().toLowerCase();
  const prefix = projectNumber + "-";
  const short = projectNumber && label.startsWith(prefix) ? label.slice(prefix.length) : label;
  const display = short.replace(/\s*\((pdf|dwg|dxf)\)$/i, "");
  const open = (e) => {
    if (!pdf || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    onPdf(latest ? { url: latest.url, label: label + " · rev " + latest.rev } : { url, label });
  };
  return (
    <li className="tree-document" onKeyDown={(e) => {
      if (e.key === "Escape" && more) { setMore(false); action.current?.focus(); }
    }}>
      <div className="tree-file-row">
        <a href={url} target="_blank" rel="noreferrer" onClick={open} aria-label={item.status ? `${label}, ${statusName(item.status)}` : label} title={label}
          aria-current={active ? "true" : undefined} data-format={ext}>
          <TreeIcon name={ext === "dwg" || ext === "dxf" ? "dwg" : "file"} />
          <span className="tree-caption">{display}</span>
          {item.status && <span className={`dot ${STATUS[item.status] ?? "concept"}`} title={statusName(item.status)} />}
          <span className="tree-format">{/^[a-z0-9]{1,5}$/.test(ext) && ext}</span>
        </a>
        <button className="tree-more" ref={action} aria-expanded={more} aria-label={"Options for " + label}
          onClick={() => setMore(!more)}><TreeIcon name="ellipsis" /></button>
      </div>
      {more && (
        <div className="tree-file-options">
          <strong>{label}</strong>
          <a href={url} target="_blank" rel="noreferrer">Open original in new tab ↗</a>
          {versions.length > 1 && (
            <label>Versions
              <select value="" onChange={(e) => {
                const value = e.target.value;
                if (!value) return;
                if (opensInPdfStudio(value)) onPdf({ url: value, label: label + " · " + e.target.selectedOptions[0].dataset.date });
                else window.open(value, "_blank", "noopener");
              }}>
                <option value="">{versions.length} versions</option>
                {[...versions].reverse().map((v, k) => (
                  <option key={k} value={v.url} data-date={v.date}>{v.date}{v.sending ? " · " + v.sending.replace(/^\d+ \d\d-\d\d-\d{4} ?/, "") : ""}</option>
                ))}
              </select>
            </label>
          )}
          {latest && (
            <label>Revisions
              <select value="" onChange={(e) => {
                const rev = e.target.selectedOptions[0].dataset.rev;
                if (e.target.value) onPdf({ url: e.target.value, label: rev ? label + " · rev " + rev : label });
              }}>
                <option value="">rev {latest.rev}</option>
                <option value={url}>Original</option>
                {revisions.map((r) => (
                  <option key={r.path} value={r.url} data-rev={r.rev}>rev {r.rev} · {r.date}{r.by ? " · " + r.by : ""}</option>
                ))}
              </select>
            </label>
          )}
          {onParty && (
            <label>Party
              <select value={party} onChange={(e) => onParty(item.path, e.target.value)}>
                <option value="">Not sorted yet</option>
                {DOCUMENT_PARTIES.map((p) => <option key={p}>{p}</option>)}
              </select>
            </label>
          )}
          {onStatus && (
            <label>Status
              <select value={statusName(item.status)} onChange={(e) => onStatus(item.path, e.target.value)}>
                <option value="">No status</option>
                {STATUS_NAMES.map((s) => <option key={s}>{s}</option>)}
              </select>
            </label>
          )}
          {item.elements.length > 0 && (
            <button onClick={() => onShow(item)} title={item.elements.map((e) => e.name || e.globalId).slice(0, 20).join(", ")}>
              Show its {item.elements.length === 1 ? "element" : `${item.elements.length} elements`} in 3D
            </button>
          )}
        </div>
      )}
    </li>
  );
}

export function Documents({ tree, items, onPdf, onParty, onStatus, onShow, selected, projectNumber }) {
  return (
    <section className="tree-documents">
      <div className="left-panel-toolbar">
        <Branch tree={tree} id="documents" label="Documents" count={items.length} root />
      </div>
      {!tree.closed("documents") && [...DOCUMENT_PARTIES, ""].map((party) => {
        const list = items.filter((l) => (DOCUMENT_PARTIES.includes(l.party) ? l.party : "") === party);
        if (!list.length) return null;
        const id = "documents:" + (party || "unsorted");
        return (
          <section className="tree-folder" key={id}>
            <Branch tree={tree} id={id} label={party === "Other" ? "Other documents" : party || "Not sorted yet"} count={list.length} />
            {!tree.closed(id) && (
              <ul>
                {list.map((item) => (
                  <DocumentRow projectNumber={projectNumber} key={item.url} item={item} party={party} onParty={onParty} onStatus={onStatus} onShow={onShow} onPdf={onPdf}
                    active={selected === item.url || item.revisions.some((r) => r.url === selected)} />
                ))}
              </ul>
            )}
          </section>
        );
      })}
    </section>
  );
}
