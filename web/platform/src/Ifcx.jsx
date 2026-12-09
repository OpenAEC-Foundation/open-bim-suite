import React, { useEffect, useState } from "react";

// The project as its IFCX file has it: the file, its nodes and their attributes as a tree, and
// under the models the project links each model itself: an IFCX model opens to its own nodes, any
// other file shows what it is.

const isObject = (v) => v !== null && typeof v === "object";
const short = (v) => (typeof v === "string" ? `"${v.length > 70 ? `${v.slice(0, 70)}…` : v}"` : String(v));

function Value({ name, value, open: startsOpen = false, children }) {
  const [open, setOpen] = useState(startsOpen);
  const nested = isObject(value) || children;
  const count = Array.isArray(value) ? `[${value.length}]` : isObject(value) ? `{${Object.keys(value).length}}` : "";
  return (
    <li className="tree-node">
      <div className="tree-row">
        {nested ? (
          <button className={open ? "fold open" : "fold"} onClick={() => setOpen(!open)} aria-label="Fold">
            ▸
          </button>
        ) : (
          <span className="fold" />
        )}
        <span className="tree-key">{name}</span>
        {isObject(value) ? <span className="tree-count">{count}</span> : value !== undefined && <span className="tree-value">{short(value)}</span>}
      </div>
      {open && nested && (
        <ul>
          {isObject(value) && Object.entries(value).map(([k, v]) => <Value key={k} name={Array.isArray(value) ? `[${k}]` : k} value={v} />)}
          {children}
        </ul>
      )}
    </li>
  );
}

// A linked model under the project: an IFCX file is read and shown by its nodes; another file by
// its name and size.
function Linked({ model, base }) {
  const [open, setOpen] = useState(false);
  const [file, setFile] = useState(null);
  const url = new URL(model.path, new URL(base, window.location.href)).pathname;
  const ifcx = /\.ifcx$/i.test(model.path);
  useEffect(() => {
    if (!open || file) return;
    if (ifcx) {
      fetch(url)
        .then((r) => r.json())
        .then((json) => setFile({ json }))
        .catch((e) => setFile({ note: String(e.message ?? e) }));
    } else {
      fetch(url, { method: "HEAD" })
        .then((r) => setFile({ note: `${model.path.split(".").pop().toUpperCase()} file, ${(Number(r.headers.get("content-length") ?? 0) / 1e6).toFixed(1)} MB: not an IFCX file, so it has no nodes to show here` }))
        .catch((e) => setFile({ note: String(e.message ?? e) }));
    }
  }, [open]);
  const nodes = file?.json?.data ?? [];
  return (
    <li className="tree-node linked">
      <div className="tree-row">
        <button className={open ? "fold open" : "fold"} onClick={() => setOpen(!open)} aria-label="Fold">
          ▸
        </button>
        <span className="tree-key">{model.path.split("/").pop()}</span>
        <span className="tree-count">linked model{model.party ? ` · ${model.party}` : ""}{model.discipline ? ` · ${model.discipline}` : ""}</span>
      </div>
      {open && (
        <ul>
          {!file && <li className="tree-note">Reading…</li>}
          {file?.note && <li className="tree-note">{file.note}</li>}
          {file?.json && (
            <>
              <Value name="header" value={file.json.header} />
              <Value name={`data (${nodes.length} nodes)`} value={undefined}>
                {nodes.slice(0, 400).map((node, k) => (
                  <Value key={k} name={node.path ?? `[${k}]`} value={{ ...(node.children ? { children: node.children } : {}), ...(node.inherits ? { inherits: node.inherits } : {}), ...(node.attributes ? { attributes: node.attributes } : {}) }} />
                ))}
                {nodes.length > 400 && <li className="tree-note">… and {nodes.length - 400} more nodes</li>}
              </Value>
            </>
          )}
        </ul>
      )}
    </li>
  );
}

export default function Ifcx({ project }) {
  const [file, setFile] = useState(null);
  useEffect(() => {
    setFile(null);
    if (!project) return;
    fetch(project.file)
      .then((r) => r.json())
      .then(setFile)
      .catch(() => setFile({}));
  }, [project?.file]);
  if (!project) return <section className="sheet">Choose a project</section>;
  const name = project.file.split("/").pop();
  return (
    <section className="sheet">
      <h1>IFCX</h1>
      <p className="lead">The project as its IFCX file holds it. The models it links are nested under it; an IFCX model opens to its own nodes.</p>
      {file && (
        <ul className="tree">
          <Value name={name} value={undefined} open>
            <Value name="header" value={file.header} />
            {(file.data ?? []).map((node, k) => {
              const linked = node.attributes?.["openaec::project"];
              const others = Object.entries(node.attributes ?? {}).filter(([key]) => key !== "openaec::project");
              return (
                <Value key={k} name={`node ${node.path}`} value={undefined} open>
                  {linked && (
                    <Value name="openaec::project" value={undefined} open>
                      <Value name="version" value={linked.version} />
                      <Value name={`models (${linked.models?.length ?? 0})`} value={undefined} open>
                        {(linked.models ?? []).map((model) => (
                          <Linked key={model.path} model={model} base={project.file} />
                        ))}
                      </Value>
                    </Value>
                  )}
                  {others.map(([key, value]) => (
                    <Value key={key} name={key} value={value} />
                  ))}
                </Value>
              );
            })}
            <Value name="imports" value={file.imports} />
            <Value name="schemas" value={file.schemas} />
          </Value>
        </ul>
      )}
    </section>
  );
}
