import React, { useMemo, useRef, useState } from "react";
import { SyncStatus } from "./Supercloud.jsx";
import { overlay } from "./supercloud.js";
import { Group, Large, PageTools } from "./Ribbon.jsx";
import { guid, readCommunication, replied, STATUSES, withCommunication } from "./remarks.js";
import { readOptions } from "./project.js";
import { appliesTo, catalogue, filterTopics } from "./extensions/options/catalogue.js";
import "./Communication.css";

export default function Communication({ project, sync, editable, keep, user, initial, openPdf }) {
  const local = useMemo(() => readCommunication(project.source), [project.source]);
  const live = useMemo(() => overlay(readOptions(project.source), local, sync), [project.source, local, sync?.portal, sync?.archive]);
  const { types, plots, issues } = live;
  const rows = useMemo(() => catalogue(types, plots, issues), [types, plots, issues]);
  const [plot, setPlot] = useState(initial.plot ?? "");
  const [option, setOption] = useState(initial.option ?? "");
  const [query, search] = useState("");
  const [status, filter] = useState("");
  const [kind, showKind] = useState("");
  const [id, select] = useState("");
  const [compose, write] = useState(false);
  const [saving, busy] = useState(false);
  const input = useRef(null);
  const [notice, notify] = useState("");
  const importFiles = async (e) => {
    const files = Array.from(e.target.files);
    e.target.value = "";
    if (!editable || saving || !files.length) return;
    busy(true);
    try {
      const { importMail } = await import("./mail.js");
      const { next, errors, added, duplicates } = await importMail(local, files, { plot, option });
      if (added) {
        if (!(await keep(withCommunication(project.source, next), { label: "imported messages" }))) return;
        search("");
        filter("");
        showKind("");
        write(false);
      }
      notify([added + " imported", duplicates + " duplicates", ...errors].join(" · "));
    } catch (error) { notify(error.message); }
    finally { busy(false); }
  };
  const topics = useMemo(() => filterTopics(kind ? issues.filter((i) => i.type === kind) : issues,
    { query, status, plot, option }).reverse(), [issues, query, status, plot, option, kind]);
  const current = topics.find((i) => i.guid === id) ?? topics[0];
  const forPlot = (row, value) => appliesTo(row.type, row.option, plots.find((p) => p.id === value));
  const label = (issue) => [
    plots.filter((p) => p.id === issue.buyer?.plot || issue.buyer?.plots?.includes(p.id)).map((p) => p.number).join(", "),
    rows.find((r) => r.option.id === issue.buyer?.option)?.option.name,
  ].filter(Boolean).join(" · ");
  const attachment = project.links.find((l) => l.path === current?.document);
  const submit = async (e) => {
    e.preventDefault();
    if (saving || !editable) return;
    const form = e.currentTarget;
    const data = new FormData(form);
    const description = String(data.get("message")).trim();
    const title = String(data.get("subject") ?? "").trim();
    if (!description || (compose && !title)) return;
    const date = new Date().toISOString();
    const thread = compose ? guid() : current.guid;
    const next = compose ? [...local, {
      guid: thread, title, type: "Discussion", author: user, date, description,
      buyer: { plot, option }, document: data.get("attachment") || "", comments: [],
    }] : replied(local, thread, user, description, date);
    busy(true);
    try {
      await keep(withCommunication(project.source, next), { label: "a message" });
      form.reset();
      select(thread);
      search("");
      filter("");
      showKind("");
      write(false);
    } finally { busy(false); }
  };
  return <section className="sheet buyer">
    <PageTools><Group name="Communication">
      <Large label="New discussion" icon="project.option-set" disabled={!editable || saving} onClick={() => write(true)} />
      <Large label="Import email" icon="file.open" disabled={!editable || saving}
        title="Import .eml text and attachment names into the selected build number and option" onClick={() => input.current.click()} />
      <Large label="All discussions" icon="report.table-block" onClick={() => { setPlot(""); setOption(""); search(""); filter(""); showKind(""); write(false); }} />
    </Group></PageTools>
    <h1>Communication</h1>
    <SyncStatus sync={sync} live={live} />
    <input type="file" ref={input} hidden multiple accept=".eml,message/rfc822" aria-label="Import email files" onChange={importFiles} />
    {notice && <p role="status">{notice}</p>}
    <div className="buyer-tools">
      <input type="search" value={query} onChange={(e) => search(e.target.value)} aria-label="Search communication" placeholder="Search messages and replies" />
      {plots.length > 0 && <select aria-label="Build number" value={plot} onChange={(e) => {
        setPlot(e.target.value);
        if (!rows.some((r) => r.option.id === option && forPlot(r, e.target.value))) setOption("");
      }}>
        <option value="">All build numbers</option>
        {plots.map((p) => <option value={p.id} key={p.id}>No. {p.number}</option>)}
      </select>}
      {rows.length > 0 && <select value={option} aria-label="Buyer option" onChange={(e) => setOption(e.target.value)}>
        <option value="">All options</option>
        {rows.filter((r) => forPlot(r, plot)).map((r) => <option key={r.option.id} value={r.option.id}>{[r.option.code, r.option.name, r.type.name].filter(Boolean).join(" · ")}</option>)}
      </select>}
      <select value={kind} aria-label="Message type" onChange={(e) => showKind(e.target.value)}>
        <option value="">All messages</option>
        {[...new Set(issues.map((i) => i.type))].map((k) => <option key={k}>{k}</option>)}
      </select>
      <select value={status} aria-label="Filter status" onChange={(e) => filter(e.target.value)}>
        <option value="">All statuses</option>
        {STATUSES.map((s) => <option key={s}>{s}</option>)}
      </select>
    </div>
    <div className="buyer-grid">
      <div className="buyer-list">
        <b>{topics.length} of {issues.length} discussions</b>
        {topics.map((i) => <button key={i.guid} aria-pressed={!compose && i === current} onClick={() => { select(i.guid); write(false); }}>
          <small>{[i.date.slice(0, 10), i.author, i.status].filter(Boolean).join(" · ")}</small>
          <strong>{i.title}</strong>
          <small>{[label(i), i.type, i.comments.length === 1 ? "1 reply" : i.comments.length + " replies"].filter(Boolean).join(" · ")}</small>
        </button>)}
        {!topics.length && <p>No discussions in this selection.</p>}
      </div>
      <article className="buyer-detail">
        {compose ? <><h2>New discussion</h2><p>{label({buyer: { plot, option }}) || "Project-wide"} · Saved in this project only</p></>
        : current ? <>
          <small>{[current.status, current.buyer?.byMention && "Mentioned build numbers", label(current)].filter(Boolean).join(" · ")}</small>
          <h2>{current.title}</h2>
          {!!current.source?.paths?.length && <details>
            <summary>Archive locations ({current.source.paths.length})</summary>
            {current.source.paths.map((path) => <p key={path}>{path}</p>)}
          </details>}
          {attachment && (/\.pdf$/i.test(attachment.path) ? <button onClick={() => openPdf({ ...attachment, page: current.page })}>{attachment.label}</button> :
            <a href={attachment.url} download>{attachment.label}</a>)}
          {[current, ...current.comments].map((c) => <div className="buyer-message" key={c.guid}>
            <strong>{c.author}</strong> <small>{c.date.includes("T") && Number.isFinite(Date.parse(c.date)) ? new Date(c.date).toLocaleString("en-GB") : c.date}</small>
            <p>{c.comment ?? c.description}</p>
          </div>)}
        </> : <><h2>No messages yet</h2>{editable && <button onClick={() => write(true)}>Start a discussion</button>}</>}
        {current?.cloud && !compose && <p>Supercloud · Read only</p>}
        {editable && (compose || (current && !current.cloud)) && <form key={compose ? "new" : current.guid} onSubmit={submit}>
          {compose && <>
            <input name="subject" required aria-label="Subject" placeholder="Subject" />
            <select name="attachment" aria-label="Project document">
              <option value="">No document attached</option>
              {project.links.map((link) => <option key={link.path} value={link.path}>{link.label}</option>)}
            </select>
          </>}
          <textarea name="message" aria-label="Message" required rows={4} placeholder={compose ? "Write a project message" : "Write a reply"} />
          <div className="buyer-tools">
            <button type="submit" className="primary" disabled={saving}>{compose ? "Save discussion" : sync ? "Save local reply" : "Save reply"}</button>
            {compose && <button type="button" disabled={saving} onClick={() => write(false)}>Cancel</button>}
          </div>
        </form>}
      </article>
    </div>
  </section>;
}
