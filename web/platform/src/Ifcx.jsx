import React, { useEffect, useMemo, useRef, useState } from "react";
import { Group, Large, PageTools } from "./Ribbon.jsx";
import { indexGraph } from "./ifcxGraph.js";
import "./Ifcx.css";

const caption = (node) => node.name || node.alias || String(node.id);
const nodeKey = (node) => String(node.id);
const pretty = (v) => JSON.stringify(v, null, 2);
const children = (node) => node.out.filter((e) => e.kind !== "inherits");

function Structure({ graph, active, select, expanded, setExpanded }) {
  const [query, setQuery] = useState("");
  const ref = useRef(null);
  const filter = query.trim().toLowerCase();
  useEffect(() => {
    ref.current?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [active]);
  function row(node, parents = [], index = 0) {
    const links = filter || parents.includes(node) ? [] : children(node);
    const open = expanded.has(node);
    return (
      <React.Fragment key={index}>
        <div className="ix-row" style={{ paddingLeft: 5 + parents.length * 15 }} aria-current={node === active}>
          {links.length ? (
            <button aria-expanded={open} aria-label={`${open ? "Collapse" : "Expand"} ${caption(node)}`} onClick={() => {
              const next = new Set(expanded);
              if (open) next.delete(node);
              else next.add(node);
              setExpanded(next);
            }}>{open ? "▾" : "▸"}</button>
          ) : <span>•</span>}
          <button title={`${node.type} · ${caption(node)}`} onClick={() => select(node)}>
            <b>{node.type}</b> {caption(node)}
          </button>
        </div>
        {open && links.map(({ node: child }, i) => row(child, [...parents, node], i))}
      </React.Fragment>
    );
  }
  const roots = filter ? [...graph.nodes.values()].filter((n) => `${n.type} ${caption(n)} ${nodeKey(n)}`.toLowerCase().includes(filter)) : graph.roots;
  return (
    <section>
      <header>Structure <small>{graph.nodes.size}</small></header>
      <input type="search" placeholder="Find a node" aria-label="Find a node" value={query} onChange={(e) => setQuery(e.target.value)} />
      <div className="ix-scroll" ref={ref}>
        {roots.map((node, i) => row(node, [], i))}
        {!roots.length && <p>No matching nodes</p>}
      </div>
    </section>
  );
}

function Code({ text }) {
  const [page, setPage] = useState(0);
  const size = 8000;
  const pages = Math.ceil(text.length / size);
  const current = Math.max(0, Math.min(page, pages - 1));
  const part = text.slice(current * size, (current + 1) * size);
  return (
    <>
      {pages > 1 && <Pager current={current} pages={pages} set={setPage} />}
      <pre key={current}>{part.split(/("(?:[^"\\]|\\.)*"\s*:?|\b(?:true|false|null|-?\d+(?:\.\d+)?)\b)/g).map((token, i) => i % 2 ?
        <span key={i} className={token.endsWith(":") ? "ix-key" : token.startsWith('"') ? "ix-string" : "ix-number"}>{token}</span> : token)}</pre>
    </>
  );
}

function Pager({ current, pages, set }) {
  return (
    <div className="ix-pages">
      <button disabled={!current} aria-label="Previous page" onClick={() => set(current - 1)}>‹</button>
      {current + 1} / {pages}
      <button disabled={current >= pages - 1} aria-label="Next page" onClick={() => set(current + 1)}>›</button>
    </div>
  );
}

function Attributes({ node, open }) {
  const entries = Object.entries(node.attrs);
  return (
    <section>
      <header>Attributes <small>{entries.length}</small></header>
      <div className="ix-scroll ix-attrs">
        {node.model ? <button className="ix-open" onClick={open}>Open linked file ↗</button> : <div>{node.id}</div>}
        {entries.map(([key, value]) => (
          <div key={key}><h3>{key}</h3><Code text={pretty(value)} /></div>
        ))}
        {!entries.length && <p>No attributes on this node.</p>}
        {node.rows.length > 1 && <details><summary>Source entries ({node.rows.length})</summary><Code text={pretty(node.rows)} /></details>}
      </div>
    </section>
  );
}

function Graph({ node, select, open }) {
  const [page, setPage] = useState(0);
  const [zoom, setZoom] = useState(1);
  const [hover, setHover] = useState(-1);
  const canvas = useRef(null);
  const links = [...node.incoming.map((edge) => ({ ...edge, reverse: true })), ...node.out];
  const visible = links.slice(page * 10, page * 10 + 10);
  const height = Math.max(168, visible.length * 69 + 20);
  const mid = height / 2;
  const start = mid - (visible.length - 1) * 34.5;
  const scale = (delta) => setZoom((z) => Math.min(1.8, Math.max(.6, Math.round((z + delta) * 10) / 10)));
  return (
    <div className="ix-graph">
      <div className="ix-zoom">
        <button aria-label="Zoom out" disabled={zoom <= .6} onClick={() => scale(-.1)}>−</button>
        <button title="Reset zoom" onClick={() => setZoom(1)}>{Math.round(zoom * 100)}%</button>
        <button aria-label="Zoom in" disabled={zoom >= 1.8} onClick={() => scale(.1)}>+</button>
        {links.length > 10 && <Pager current={page} pages={Math.ceil(links.length / 10)} set={setPage} />}
      </div>
      <div className="ix-scroll" ref={canvas} onPointerDown={(e) => {
        if (e.target.closest("button") || e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
      }} onPointerMove={(e) => {
        if (e.currentTarget.hasPointerCapture(e.pointerId)) canvas.current.scrollBy(-e.movementX, -e.movementY);
      }}>
        <div className="ix-map" style={{ height, zoom }}>
          <svg width="100%" height={height} viewBox={`0 0 1000 ${height}`} preserveAspectRatio="none" aria-hidden="true">
            {visible.map((edge, i) => <path key={i} className={hover === i ? "highlight" : ""} vectorEffect="non-scaling-stroke" d={`M365,${mid} C448,${mid} 447,${start + i * 69} 540,${start + i * 69}`} />)}
          </svg>
          <div className="ix-focus">
            <b>{node.type}</b> {caption(node)}
            <small>{node.incoming.length} in · {node.out.length} out</small>
            {node.model && <button className="ix-open" onClick={open}>Open linked file ↗</button>}
          </div>
          <div className="ix-edges">
            {visible.map(({ node: target, kind, key, reverse }, i) => (
              <button key={i} onClick={() => select(target)} title={`${key ?? kind} · ${caption(target)}`} style={{ top: start + i * 69 }}
                onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(-1)} onFocus={() => setHover(i)} onBlur={() => setHover(-1)}>
                <small>{reverse ? "←" : "→"} {kind === "children" ? reverse ? "parent" : "child" : kind === "inherits" && reverse ? "inherited by" : kind} {key && kind !== "children" && `· ${key}`}</small>
                <span><strong>{target.type}</strong> {caption(target)}</span>
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

// For large linked files only parse IFCX. Other formats keep their native bytes for export.
function useFile(project, version) {
  const [result, setResult] = useState(null);
  const url = version?.file;
  useEffect(() => {
    if (!url) return;
    const controller = new AbortController();
    (async () => {
      const response = await fetch(url, { signal: controller.signal });
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const blob = await response.blob();
      const json = /\.ifcx$/i.test(url) ? JSON.parse(await blob.text()) : null;
      const preview = !json && /\.(ifc|geojson)$/i.test(url) ? await blob.slice(0, 64000).text() : null;
      if (!controller.signal.aborted) setResult({ url, json, preview, blob });
    })().catch((e) => {
      if (!controller.signal.aborted) setResult({ url, error: e.message });
    });
    return () => controller.abort();
  }, [url]);
  return useMemo(() => url ? result?.url === url ? result : null : { json: project.source }, [url, result, project.source]);
}

export default function Ifcx({ project, versionShown, shortName }) {
  const [modelId, setModelId] = useState("");
  const [graphView, setGraphView] = useState(false);
  if (!project) return <section className="sheet">Choose a project</section>;
  const model = project.models.find((m) => m.id === modelId);
  const version = model && versionShown(model);
  return <Inspector key={version?.file ?? project.file} {...{ project, model, version, setModelId, graphView, setGraphView, shortName }} />;
}

function Inspector({ project, model, version, setModelId, graphView, setGraphView, shortName }) {
  const file = useFile(project, version);
  const graph = useMemo(() => indexGraph(file?.json, project.models, shortName), [file?.json, project.models]);
  const [wide, setWide] = useState(false);
  const [picked, setPicked] = useState(null);
  const [expanded, setExpanded] = useState(null);
  const [message, setMessage] = useState("");
  const active = graph.nodes.get(picked) ?? graph.roots[0];
  const filename = (version?.path ?? project.file).split("/").pop();
  const format = filename.split(".").pop().toLowerCase();
  const source = file?.json ? "IFCX JSON" : format === "ifc" ? "IFC STEP" : format.toUpperCase();
  const graphOn = !!active && graphView;
  const text = useMemo(() => file?.json ? pretty(file.json) : file?.preview, [file]);
  const select = (node) => {
    setPicked(node.id);
    const next = new Set(expanded ?? graph.roots);
    const visited = new Set();
    let parent = node;
    while (parent && !visited.has(parent)) {
      visited.add(parent);
      parent = parent.incoming.find((e) => e.kind !== "inherits")?.node;
      if (parent) next.add(parent);
    }
    setExpanded(next);
  };
  const open = () => setModelId(active.model.id);
  function download() {
    const url = URL.createObjectURL(file.blob ?? new Blob([text], { type: "application/json" }));
    Object.assign(document.createElement("a"), { href: url, download: filename }).click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(file.json ? text : await file.blob.text());
      setMessage("Copied");
    } catch { setMessage("Clipboard unavailable"); }
  }
  return (
    <div className="ix">
      <PageTools>
        <Group name="IFCX">
          <Large icon="panel.model-tree" label="Project file" disabled={!model} onClick={() => setModelId("")} />
          <Large icon="view.report-json" label={source} on={!graphOn} disabled={!text} onClick={() => setGraphView(false)} />
          <Large icon="category.network" label="Graph view" on={graphOn} disabled={!active} onClick={() => setGraphView(true)} />
        </Group>
        <Group name="Structure">
          <Large icon="tree.expand" label="Expand" title="Expand the selected node" disabled={!active || !children(active).length || (expanded ?? new Set(graph.roots)).has(active)} onClick={() => { setWide(false); setExpanded(new Set(expanded ?? graph.roots).add(active)); }} />
          <Large icon="tree.collapse" label="Collapse all" disabled={!active} onClick={() => { setExpanded(new Set()); setPicked(null); }} />
        </Group>
        <Group name="File">
          <Large icon="file.download" label={`Export .${format}`} disabled={!file || !!file.error} onClick={download} />
          <Large icon="edit.copy" label={`Copy ${format === "ifc" ? "STEP" : format.toUpperCase()}`} disabled={!text} onClick={copy} />
        </Group>
      </PageTools>
      <div className="ix-toolbar">
        <select value={model?.id ?? ""} aria-label="Inspect file" onChange={(e) => setModelId(e.target.value)}>
          <option value="">{project.file.split("/").pop()}</option>
          {project.models.map((m) => <option key={m.id} value={m.id}>{shortName(m.name)} · {m.path.split(".").pop().toUpperCase()}</option>)}
        </select>
        <span role="status">{message || (file?.error ? `Cannot read file · ${file.error}` : !file ? "Loading…" : active ? `${graph.nodes.size} nodes · ${graph.count} links` : filename)}</span>
      </div>
      {file && !file.error && (
        <div className={active ? wide ? "ix-panels ix-wide" : "ix-panels" : "ix-panels ix-single"}>
          {active && <>
            <Structure {...{ graph, active, select, setExpanded }} expanded={expanded ?? new Set(graph.roots)} />
            <Attributes key={nodeKey(active)} node={active} open={open} />
          </>}
          <section>
            <header>
              <button aria-pressed={!graphOn} onClick={() => setGraphView(false)}>{source}</button>
              {active && <button aria-pressed={graphOn} onClick={() => setGraphView(true)}>Graph view</button>}
              {active && <button className="ix-max" onClick={() => setWide(!wide)}>{wide ? "Show details" : "Maximize"}</button>}
            </header>
            {graphOn ? <Graph key={nodeKey(active)} node={active} select={select} open={open} /> : (
              <div className="ix-scroll ix-source">
                {file.blob?.size > 64000 && !file.json && file.preview && <p>First 64 KB shown. Copy and export include the whole file.</p>}
                {text ? <Code text={text} /> : <p>No text preview for this file. Use Export to download the original.</p>}
              </div>
            )}
          </section>
        </div>
      )}
    </div>
  );
}
