import { TreeIcon } from "./ProjectTree.jsx";
import React, { useEffect, useRef, useState } from "react";
import { readBcf } from "./bcf.js";
import { broughtIn, fromBcf, readIssues, withIssues } from "./remarks.js";

// The BCF reports of the project in the project pane: every BCF file among its documents, with
// its topics. A topic shows its picture, what it says and its comments, and goes to its place in
// the model: the camera of its viewpoint, with the elements it is about selected.

const STATUS_CLASS = (status) => (/closed|resolved|done|opgelost|gesloten/i.test(status) ? "ok" : /progress|active|bezig/i.test(status) ? "busy" : "open");

export default function BcfReports({ project, run, ready, title, folded, filter, editable, keep, onNote, onSaid, onShow }) {
  const files = project.links.filter((l) => /[.]bcf(zip)?$/i.test(l.url) && (!filter || filter(l.label)));
  const [open, setOpen] = useState(null);
  const [topics, setTopics] = useState({});
  const [picked, setPicked] = useState(null);
  // the pictures of the topics are given back when they are not shown any more
  const pictures = useRef([]);
  useEffect(() => {
    setOpen(null);
    setTopics({});
    setPicked(null);
    return () => pictures.current.splice(0).forEach((url) => URL.revokeObjectURL(url));
  }, [project.id]);
  if (files.length === 0) return null;
  const read = async (file) => {
    setOpen(open === file.url ? null : file.url);
    if (topics[file.url]) return;
    try {
      const answer = await fetch(file.url);
      if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
      const list = await readBcf(await answer.arrayBuffer());
      pictures.current.push(...list.map((t) => t.picture).filter(Boolean));
      setTopics((all) => ({ ...all, [file.url]: list }));
    } catch (e) {
      onNote(`The BCF file could not be read: ${e.message ?? e}`);
    }
  };
  // the topics of a file as remarks of the project, to answer and to follow
  const take = async (file, list) => {
    const { issues, added, updated } = broughtIn(readIssues(project.source), fromBcf(list));
    if (added + updated > 0 && !(await keep(withIssues(project.source, issues), { label: `the topics of ${file.label}` }))) return;
    onSaid(added + updated > 0 ? `In the remarks beside the model: ${added} new, ${updated} brought up to date.` : "These topics are in the remarks as they are.");
  };
  const goTo = async (file, topic) => {
    // (two files may have the same topic)
    const key = `${file.url}#${topic.guid}`;
    setPicked(picked === key ? null : key);
    if (!ready || !topic.viewpoint) return;
    onShow?.();
    const ids = [];
    for (const guid of topic.viewpoint.components.slice(0, 40)) {
      const found = await run("find_elements", { text: guid, limit: 2 }).catch(() => null);
      ids.push(...(found?.elements ?? []).map((e) => e.id));
    }
    if (ids.length > 0) await run("select", { ids }).catch(() => null);
    const { eye, direction } = topic.viewpoint;
    if (eye?.every(Number.isFinite) && direction?.every(Number.isFinite)) await run("set_camera", { eye, target: eye.map((v, k) => v + direction[k] * 10) }).catch(() => null);
    else if (ids.length > 0) run("zoom_to", { target: "selection" });
  };
  return (
    <>
      <div className="left-panel-toolbar">{title ?? <span className="left-panel-title">BCF reports</span>}</div>
      <ul className={folded ? "bcf-files folded" : "bcf-files"}>
        {files.map((file) => {
          const list = topics[file.url];
          return (
            <li key={file.url} className={open === file.url ? "bcf-file open" : "bcf-file"}>
              <button className="bcf-name" onClick={() => read(file)} aria-expanded={open === file.url} title={file.label}>
                <TreeIcon name="arrow" />
                <span className="name">{file.label}</span>
                {list && <span className="count">{list.length}</span>}
              </button>
              {open === file.url && !list && <p className="hint">Reading…</p>}
              {open === file.url && list?.length > 0 && editable && (
                <button className="bar-action" onClick={() => take(file, list)} title="Takes these topics into the project as remarks. One that is there already gets its status and its new replies.">
                  Take into the remarks
                </button>
              )}
              {open === file.url && list && (
                <ul className="bcf-topics">
                  {list.length === 0 && <li className="hint">No topics in this file.</li>}
                  {list.map((t) => (
                    <li key={t.guid} className={picked === `${file.url}#${t.guid}` ? "bcf-topic on" : "bcf-topic"}>
                      <button onClick={() => goTo(file, t)} title={t.viewpoint ? "Goes to this topic in the model" : t.title}>
                        <span className={`bcf-status ${STATUS_CLASS(t.status)}`} title={t.status || "No status"} />
                        <span className="name">{t.title || "(no title)"}</span>
                      </button>
                      {picked === `${file.url}#${t.guid}` && (
                        <div className="bcf-body">
                          {t.picture && <img src={t.picture} alt="" />}
                          <p className="bcf-facts">{[t.status, t.type, t.priority, t.date, t.author].filter(Boolean).join(" · ")}</p>
                          {t.description && <p>{t.description}</p>}
                          {t.comments.map((c, k) => (
                            <p key={k} className="bcf-comment">
                              <strong>{[c.author, c.date].filter(Boolean).join(" · ")}</strong> {c.text}
                            </p>
                          ))}
                          {t.viewpoint && <p className="bcf-facts">{t.viewpoint.components.length} elements</p>}
                        </div>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </li>
          );
        })}
      </ul>
    </>
  );
}
