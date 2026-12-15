import { Group, Large, PageTools } from "./Ribbon.jsx";
import React, { useEffect, useState } from "react";
import { REPORT_KINDS, REPORT_PROGRAMS, REPORT_TOOLS, withReports } from "./project.js";
import { STATUS } from "./store.js";

// The reports of the project: the structural calculation, an analysis (FEM) calculation, the
// geotechnical advice, the report of a check, each with what it is, the program it was made
// with, its status, its date and its file. They are kept in the project file (IFCX), a node each
// under the project; the files lie in the project's folder. A report opens beside the list.

const id = () => (crypto.randomUUID ? crypto.randomUUID() : `r-${Date.now()}-${Math.round(Math.random() * 1e6)}`);
const today = () => new Date().toISOString().slice(0, 10);
const STATES = Object.keys(STATUS);

export default function Reports({ project, editable, keep, onPdf, onShow }) {
  const uploadInput = React.useRef(null);
  const [reports, setReports] = useState(project.reports);
  const [changed, setChanged] = useState(false);
  const [open, setOpen] = useState(null);
  const [note, setNote] = useState(null);
  useEffect(() => {
    setReports(project.reports);
    setChanged(false);
  }, [project.id, project.source]);
  const set = (list) => {
    setReports(list);
    setChanged(true);
  };
  const setReport = (report) => set(reports.map((r) => (r.id === report.id ? report : r)));
  const folder = project.file.replace(/[.]project[.]ifcx$/, "");
  const urlOf = (report) => (report.path ? `${folder.slice(0, folder.lastIndexOf("/") + 1)}${report.path.split("/").map(encodeURIComponent).join("/")}` : null);
  // a document the project already has, not yet among the reports
  const loose = project.links.filter((l) => /[.]pdf$/i.test(l.url) && !reports.some((r) => urlOf(r) === l.url || decodeURI(urlOf(r) ?? "") === decodeURI(l.url)));
  const add = (title, path) => set([...reports, { id: id(), title, kind: "Other", program: "", status: "Draft", date: today(), path }]);

  // a file from this computer: put in the project's folder (where the server keeps files)
  const upload = async (file) => {
    setNote(null);
    const name = file.name.replace(/[\\/:*?"<>|]+/g, "_");
    const projectId = folder.split("/").pop();
    try {
      const answer = await fetch(`${folder}/${encodeURIComponent(name)}`, { method: "PUT", headers: { "Content-Type": "application/pdf" }, body: file });
      if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
      add(name.replace(/[.]pdf$/i, ""), `${projectId}/${name}`);
    } catch (e) {
      setNote(`This server does not keep files, so the report could not be added (${e.message}).`);
    }
  };

  // the tool a report was made with: in the suite it opens beside the platform, on the web in a tab
  const inSuite = typeof window.ipc?.postMessage === "function";
  const toolOf = (report) => REPORT_TOOLS[report.program] ?? null;
  const openTool = (report) => {
    const tool = toolOf(report);
    if (!tool) return;
    if (inSuite) window.ipc.postMessage(JSON.stringify({ o3v: "tool", tool: tool.tool, beside: true }));
    else if (tool.url) window.open(tool.url, "_blank", "noopener");
  };
  const shown = reports.find((r) => r.id === open);
  const save = async () => {
    await keep(withReports(project.source, reports));
    setChanged(false);
  };
  return (
    <section className="sheet reports">
      <div className="reports-list">
        <PageTools>
          <Group name="Reports">
            <Large icon="report.appendix-add" label="Add PDF" disabled={!editable} onClick={() => uploadInput.current?.click()} />
            <Large icon="file.save" label="Save" disabled={!editable || !changed} title="Save in the project file" onClick={save} />
          </Group>
        </PageTools>
        <h1>Reports</h1>
        <p className="lead">The reports of the project: calculations, advice and checks, each with the program it was made with. Kept in the project file (IFCX); the files lie in the project's folder.</p>
        <table className="users">
          <thead>
            <tr>
              <th>Report</th>
              <th>Kind</th>
              <th>Made with</th>
              <th>Status</th>
              <th>Date</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {reports.length === 0 && (
              <tr>
                <td colSpan={6}>No reports yet.</td>
              </tr>
            )}
            {reports.map((r) => (
              <tr key={r.id} className={open === r.id ? "on" : ""}>
                <td>
                  <input value={r.title} disabled={!editable} onChange={(e) => setReport({ ...r, title: e.target.value })} aria-label="Title" />
                </td>
                <td>
                  <select value={r.kind} disabled={!editable} onChange={(e) => setReport({ ...r, kind: e.target.value })} aria-label="Kind">
                    {REPORT_KINDS.map((k) => (
                      <option key={k}>{k}</option>
                    ))}
                  </select>
                </td>
                <td>
                  <select value={r.program} disabled={!editable} onChange={(e) => setReport({ ...r, program: e.target.value })} aria-label="Made with">
                    <option value="">Unknown</option>
                    {REPORT_PROGRAMS.map((k) => (
                      <option key={k}>{k}</option>
                    ))}
                  </select>
                </td>
                <td>
                  <select value={r.status} disabled={!editable} onChange={(e) => setReport({ ...r, status: e.target.value })} aria-label="Status">
                    {[...new Set([r.status, ...STATES])].map((k) => (
                      <option key={k}>{k}</option>
                    ))}
                  </select>
                </td>
                <td>
                  <input type="date" value={r.date} disabled={!editable} onChange={(e) => setReport({ ...r, date: e.target.value })} aria-label="Date" />
                </td>
                <td className="reports-actions">
                  <button disabled={!r.path} onClick={() => setOpen(open === r.id ? null : r.id)}>
                    {open === r.id ? "Close" : "Open"}
                  </button>
                  {onShow && (r.elements ?? []).length > 0 && (
                    <button onClick={() => onShow(r)} title="Shows the elements of the models this report is about">
                      In the model ({r.elements.length})
                    </button>
                  )}
                  {onPdf && r.path && /[.]pdf$/i.test(r.path) && (
                    <button onClick={() => onPdf({ url: urlOf(r), label: r.title })} title="Open this report in Open PDF Studio">
                      PDF Studio
                    </button>
                  )}
                  {toolOf(r) && (inSuite || toolOf(r).url) && (
                    <button onClick={() => openTool(r)} title={inSuite ? `Shows ${r.program} beside the platform` : `Opens ${r.program} in a tab`}>
                      Open tool
                    </button>
                  )}
                  {editable && <button onClick={() => set(reports.filter((x) => x.id !== r.id))}>Remove</button>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {editable && (
          <div className="pi-actions">
            <label className="add">
              Add a report (PDF)…
              <input ref={uploadInput} type="file" accept=".pdf" hidden onChange={(e) => e.target.files[0] && upload(e.target.files[0])} />
            </label>
            {loose.length > 0 && (
              <select
                value=""
                onChange={(e) => {
                  const link = loose.find((l) => l.url === e.target.value);
                  if (link) add(link.label.replace(/ [(]pdf[)]$/, ""), decodeURI(link.url).slice(decodeURI(folder).lastIndexOf("/") + 1));
                }}
                aria-label="Add a document of the project"
              >
                <option value="">Add a document of the project…</option>
                {loose.map((l) => (
                  <option key={l.url} value={l.url}>
                    {l.label}
                  </option>
                ))}
              </select>
            )}
            <button
              className="pi-save"
              disabled={!changed}
              onClick={save}
            >
              Save in the project file
            </button>
            <span className="pi-state">{note ?? (changed ? "Not saved yet" : "")}</span>
          </div>
        )}
      </div>
      {shown && urlOf(shown) && (
        <div className="reports-view">
          <header>
            <span>{shown.title}</span>
            <a href={urlOf(shown)} target="_blank" rel="noreferrer">
              Open in a tab
            </a>
          </header>
          <iframe src={urlOf(shown)} title={shown.title} />
        </div>
      )}
    </section>
  );
}
