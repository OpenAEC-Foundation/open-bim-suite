import React, { useEffect, useMemo, useState } from "react";
import { readBcf, writeBcf } from "./bcf.js";
import { download, pickedFile } from "./files.js";
import { STATUSES, broughtIn, fromBcf, fromMarkups, guid, merged, readIssues, replied, withIssues, worldOf } from "./remarks.js";

// The remarks of the project beside the model: what was written on its drawings (the markups of
// its PDFs, read into the project file) and at places in the model, each with its replies. A
// remark on a drawing that is laid in the model stands at its place on that drawing in 3D, as a
// pin with its number; one can also be put at the element that is selected. A reply is kept with
// its remark in the project file, the way BCF keeps the comments of a topic.

const STATUS_CLASS = { Open: "open", "In progress": "busy", Closed: "ok" };
const today = () => new Date().toISOString().slice(0, 10);

/** The markups of a PDF as its reader gives them: page, kind, place, text, author, date, replies. */
async function markupsOf(url) {
  const pdfjs = await import("pdfjs-dist");
  const worker = await import("pdfjs-dist/build/pdf.worker.min.mjs?url");
  pdfjs.GlobalWorkerOptions.workerSrc = worker.default;
  const doc = await pdfjs.getDocument({ url }).promise;
  const out = [];
  for (let n = 1; n <= doc.numPages; n += 1) {
    for (const a of await (await doc.getPage(n)).getAnnotations()) {
      if (a.subtype === "Link" || a.subtype === "Widget" || a.subtype === "Popup") continue;
      out.push({ page: n, kind: a.subtype, rect: a.rect, text: a.contentsObj?.str ?? a.contents ?? "", author: a.titleObj?.str ?? "", date: a.modificationDate ?? a.creationDate ?? "", id: a.id, replyTo: a.inReplyTo ?? null });
    }
  }
  doc.destroy();
  return out;
}

export default function Remarks({ project, editable, keep, run: send, ready, selection, user, onPdf, onNote, onSaid = onNote, pins = true, setPins = () => {} }) {
  // the viewer may not be there yet: then a command answers nothing
  const run = (cmd, args) => Promise.resolve(send(cmd, args));
  const [issues, setIssues] = useState(() => readIssues(project.source));
  const [open, setOpen] = useState(null);
  const [only, setOnly] = useState("");
  const [reply, setReply] = useState("");
  const [fresh, setFresh] = useState("");
  const [busy, setBusy] = useState(null);
  const [levels, setLevels] = useState(null);
  const [pinned, setPinned] = useState(0);
  useEffect(() => {
    setIssues(readIssues(project.source));
  }, [project.id, project.source]);
  useEffect(() => {
    setOpen(null);
    setOnly("");
    setLevels(null);
    // what was being written was for the other project
    setReply("");
    setFresh("");
  }, [project.id]);
  const save = (next, label = "a remark") => {
    setIssues(next);
    return keep(withIssues(project.source, next), { label });
  };
  // a document by its path in the project file, any of its versions and revisions
  const documents = useMemo(() => {
    const map = new Map();
    for (const l of project.links) for (const [path, url] of [[l.path, l.url], ...l.versions.map((v) => [v.path, v.url]), ...l.revisions.map((r) => [r.path, r.url])]) map.set(path, { label: l.label, url, link: l });
    return map;
  }, [project.links]);
  // how the drawing of a remark lies in the model, where it is laid: by any address of the document
  const placementOf = (issue) => {
    const d = documents.get(issue.document);
    if (!d) return null;
    const urls = new Set([d.url, d.link.url, ...d.link.versions.map((v) => v.url), ...d.link.revisions.map((r) => r.url)]);
    return project.drawings.find((p) => urls.has(p.file) && p.offset && (p.page ?? 1) === (issue.page ?? 1)) ?? null;
  };
  const elevationOf = (placement) => {
    if (!levels?.length) return 0;
    const level = levels.find((l) => l.path === placement.level || l.name === placement.level);
    return (level ?? levels.reduce((low, l) => (l.elevation < low.elevation ? l : low))).elevation ?? 0;
  };
  const placed = useMemo(() => issues.map((i) => { const p = placementOf(i); return worldOf(i, p, p ? elevationOf(p) : 0); }), [issues, project.drawings, levels, documents]);
  // the levels of the models in the view, for the height a drawing lies at
  useEffect(() => {
    if (!ready || levels !== null) return;
    run("underlays", { action: "list" }).then((a) => setLevels(a?.levels ?? [])).catch(() => setLevels([]));
  }, [ready, levels]);
  // the pins in the 3D view: every remark that has a place, the one that is open drawn larger
  useEffect(() => {
    if (!ready) return;
    const set = pins ? issues.map((i, k) => ({ i, k, at: placed[k] })).filter((r) => r.at && (only === "" || r.i.document === only)).map((r) => ({ at: r.at, number: String(r.k + 1), text: r.i.title, done: r.i.status === "Closed", open: r.i.guid === open })) : [];
    let current = true;
    run("remarks", set.length ? { set } : { clear: true }).then(() => {
      if (current) setPinned(set.length);
    }).catch((error) => {
      if (current) onNote(String(error.message ?? error));
    });
    return () => { current = false; };
  }, [ready, pins, issues, placed, open, only]);
  const goTo = (at, camera) => run("set_camera", camera && !at ? { eye: camera.eye, target: camera.eye.map((v, n) => v + camera.direction[n] * 10) } : { eye: [at[0] + 6, at[1] - 6, at[2] + 6], target: at }).catch(() => null);
  const pick = (issue, k) => {
    setReply("");
    setOpen(open === issue.guid ? null : issue.guid);
    if (open !== issue.guid && (placed[k] || issue.camera) && ready) goTo(placed[k], issue.camera);
  };
  const change = (id, patch) => save(issues.map((i) => (i.guid === id ? { ...i, ...patch } : i)));
  // the middle of what is selected, and the element it is
  const selected = async () => {
    const id = selection?.elements?.[0];
    if (id === undefined) return null;
    const b = (await run("get_element", { id }).catch(() => null))?.bounds;
    const [min, max] = [b?.min, b?.max];
    if (!min || !max) return null;
    const globalId = selection?.properties?.GlobalId ?? selection?.properties?.Id;
    return { world: min.map((v, n) => Math.round(((v + max[n]) / 2) * 1000) / 1000), elements: globalId ? [String(globalId)] : [] };
  };
  const place = async (issue) => {
    const at = await selected();
    if (!at) return onSaid("Select an element in the model first: the remark is put at its middle.");
    change(issue.guid, { world: at.world, elements: [...new Set([...issue.elements, ...at.elements])] });
  };
  const add = async () => {
    const text = fresh.trim();
    if (!text) return;
    const at = await selected();
    const issue = { guid: guid(), title: "", type: "Remark", status: "Open", author: user, date: today(), description: text, document: "", page: null, at: null, world: at?.world ?? null, source: { kind: "platform" }, elements: at?.elements ?? [], comments: [] };
    save([...issues, { ...issue, title: text.split(/\r?\n/)[0].slice(0, 70) }]);
    setFresh("");
    setOpen(issue.guid);
  };
  // reads the markups of documents into the project file: what is known already stays as it is
  const read = async (paths) => {
    let next = issues, found = 0, failed = 0;
    for (const [n, path] of paths.entries()) {
      setBusy(`Reading ${n + 1} of ${paths.length}…`);
      try {
        const more = fromMarkups(path, await markupsOf(documents.get(path).url));
        const before = next.length;
        next = merged(next, more);
        found += next.length - before;
      } catch {
        failed += 1;
      }
    }
    setBusy(null);
    if (found > 0 && !(await save(next, "the remarks read from documents"))) return;
    onSaid(`${found} new remarks read from ${paths.length} document${paths.length === 1 ? "" : "s"}${failed ? `; ${failed} could not be read` : ""}.`);
  };
  const takeBcf = async (file) => {
    try {
      const topics = await readBcf(await file.arrayBuffer());
      for (const t of topics) if (t.picture) URL.revokeObjectURL(t.picture);
      const { issues: next, added, updated } = broughtIn(issues, fromBcf(topics));
      if (added + updated > 0 && !(await save(next, `the topics of ${file.name}`))) return;
      onSaid(`${file.name}: ${added} new remarks, ${updated} brought up to date, ${topics.length} topics read.`);
    } catch (e) {
      onNote(`${file.name} could not be read: ${e.message ?? e}`);
    }
  };
  const pdfs = project.links.filter((l) => /[.]pdf$/i.test(l.path));
  const latest = (l) => l.revisions.at(-1)?.path ?? l.path;
  const withRemarks = [...new Set(issues.map((i) => i.document).filter(Boolean))];
  const listed = issues.map((i, k) => ({ i, k })).filter((r) => only === "" || r.i.document === only || (only === "model" && !r.i.document));
  const openCount = issues.filter((i) => i.status !== "Closed").length;
  return (
    <div className="remarks-pane">
      <p className="picked">
        {issues.length} remarks · {openCount} open{pins && pinned > 0 ? ` · ${pinned} in 3D` : ""}
      </p>
      <div className="remarks-actions">
        <label title="Pins every remark that has a place in the model: on its drawing where that is laid in 3D, or where it was put">
          <input type="checkbox" checked={pins} onChange={(e) => setPins(e.target.checked)} /> Show in 3D
        </label>
        <select value={only} onChange={(e) => setOnly(e.target.value)} aria-label="Remarks of a document">
          <option value="">All remarks</option>
          {issues.some((i) => !i.document) && <option value="model">In the model only</option>}
          {withRemarks.map((path) => (
            <option key={path} value={path}>
              {documents.get(path)?.label ?? path.split("/").pop()} ({issues.filter((i) => i.document === path).length})
            </option>
          ))}
        </select>
        {editable && (
          <select value="" disabled={busy !== null} onChange={(e) => e.target.value && read(e.target.value === "*" ? pdfs.map(latest) : [e.target.value])} aria-label="Read the remarks of a document" title="Reads what was written on a PDF (its markups) into the project file as remarks; what is known already stays">
            <option value="">{busy ?? "Read the remarks of…"}</option>
            <option value="*">All {pdfs.length} PDFs of the project</option>
            {pdfs.map((l) => (
              <option key={l.path} value={latest(l)}>
                {l.label}
              </option>
            ))}
          </select>
        )}
        <button
          className="add"
          disabled={issues.length === 0}
          title="Hands the remarks that are listed as a BCF file (bcfzip), for the checking and modelling programs that read BCF: each with its replies, its place in the model and its elements"
          onClick={() => {
            const listed = issues.map((i, k) => ({ ...i, at: placed[k] })).filter((i) => only === "" || (only === "model" ? !i.document : i.document === only));
            download(`${project.number || project.id} remarks.bcfzip`, writeBcf(listed, `${project.number} ${project.name}`.trim()), "application/octet-stream");
          }}
        >
          Download as BCF
        </button>
        {editable && (
          <label className="tree-link" title="Takes the topics of a BCF file (bcfzip) into the project as remarks. A topic that is here already gets its status and its new replies.">
            Read a BCF file…
            <input type="file" accept=".bcf,.bcfzip" aria-label="Read a BCF file" onChange={(e) => pickedFile(e, takeBcf)} />
          </label>
        )}
      </div>
      {editable && (
        <div className="remarks-new">
          <textarea value={fresh} rows={2} placeholder={selection?.elements?.length ? "A remark at the selected element…" : "A remark on the project (select an element to put it there)…"} onChange={(e) => setFresh(e.target.value)} aria-label="New remark" />
          <button className="add" disabled={!fresh.trim()} onClick={add}>
            Add
          </button>
        </div>
      )}
      {issues.length === 0 && <p className="hint">No remarks yet. Read them from the drawings that came in, or write one at an element of the model.</p>}
      <ul className="remarks">
        {listed.map(({ i, k }) => {
          const doc = documents.get(i.document);
          return (
            <li key={i.guid} className={open === i.guid ? "remark on" : "remark"}>
              <button onClick={() => pick(i, k)} aria-expanded={open === i.guid} title={placed[k] || i.camera ? "Goes to this remark in the model" : "This remark has no place in the model yet"}>
                <span className={`remark-no ${STATUS_CLASS[i.status] ?? "open"}${placed[k] ? " placed" : ""}`}>{k + 1}</span>
                <span className="name">{i.title || "(no text)"}</span>
                {i.comments.length > 0 && <span className="count">{i.comments.length}</span>}
              </button>
              {open === i.guid && (
                <div className="bcf-body">
                  <p className="bcf-facts">{[i.status, i.author, i.date, doc ? `${doc.label}${i.page ? ` · p. ${i.page}` : ""}` : i.document ? i.document.split("/").pop() : i.type === "Discussion" ? "Project discussion" : "in the model"].filter(Boolean).join(" · ")}</p>
                  <p>{i.description}</p>
                  {i.comments.map((c) => (
                    <p key={c.guid} className="bcf-comment">
                      <strong>{[c.author, c.date].filter(Boolean).join(" · ")}</strong> {c.comment}
                    </p>
                  ))}
                  {editable && (
                    <>
                      <textarea value={reply} rows={2} placeholder="Reply…" onChange={(e) => setReply(e.target.value)} aria-label="Reply to this remark" />
                      <div className="remark-row">
                        <button className="add" disabled={!reply.trim()} onClick={() => { save(replied(issues, i.guid, user, reply.trim(), today()), "a reply"); setReply(""); }}>
                          Reply
                        </button>
                        <select value={i.status} onChange={(e) => change(i.guid, { status: e.target.value })} aria-label="Status of this remark">
                          {STATUSES.map((s) => (
                            <option key={s}>{s}</option>
                          ))}
                        </select>
                      </div>
                    </>
                  )}
                  <div className="remark-row">
                    {(placed[k] || i.camera) && <button onClick={() => goTo(placed[k], i.camera)}>Go to</button>}
                    {editable && (
                      <button onClick={() => place(i)} title="Puts this remark at the middle of the element that is selected in the model">
                        {i.world ? "Move to the selection" : "Put at the selection"}
                      </button>
                    )}
                    {editable && i.world && (
                      <button onClick={() => change(i.guid, { world: null })} title="Takes this remark off the place it was put; on a drawing that is laid it stands on its drawing again">
                        Off its place
                      </button>
                    )}
                    {doc && /[.]pdf$/i.test(doc.url) && <button onClick={() => onPdf({ url: doc.url, label: doc.label })}>Open the drawing</button>}
                    {editable && i.source?.kind !== "pdf-markup" && (
                      <button className="x" onClick={() => save(issues.filter((o) => o.guid !== i.guid), "remove a remark")} aria-label="Remove this remark" title="Removes this remark with its replies">
                        ×
                      </button>
                    )}
                  </div>
                  {!placed[k] && <p className="bcf-facts">{i.document ? "This page of its document has no place in the model: lay it under Drawings in 3D and save its place, or put the remark at an element." : "No place in the model yet."}</p>}
                </div>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
