import { TreeIcon } from "./ProjectTree.jsx";
import React, { useEffect, useState } from "react";
import { readBcf } from "./bcf.js";

// The BCF reports of the project in the project pane: every BCF file among its documents, with
// its topics. A topic shows its picture, what it says and its comments, and goes to its place in
// the model: the camera of its viewpoint, with the elements it is about selected.

const STATUS_CLASS = (status) => (/closed|resolved|done|opgelost|gesloten/i.test(status) ? "ok" : /progress|active|bezig/i.test(status) ? "busy" : "open");

export default function BcfReports({ project, run, ready, title, folded, filter, onNote, onShow }) {
  const files = project.links.filter((l) => /[.]bcf(zip)?$/i.test(l.url) && (!filter || filter(l.label)));
  const [open, setOpen] = useState(null);
  const [topics, setTopics] = useState({});
  const [picked, setPicked] = useState(null);
  useEffect(() => {
    setOpen(null);
    setTopics({});
    setPicked(null);
  }, [project.id]);
  if (files.length === 0) return null;
  const read = async (file) => {
    setOpen(open === file.url ? null : file.url);
    if (topics[file.url]) return;
    try {
      const answer = await fetch(file.url);
      if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
      const list = await readBcf(await answer.arrayBuffer());
      setTopics((all) => ({ ...all, [file.url]: list }));
    } catch (e) {
      onNote(`The BCF file could not be read: ${e.message ?? e}`);
    }
  };
  const goTo = async (topic) => {
    setPicked(picked === topic.guid ? null : topic.guid);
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
              {open === file.url && list && (
                <ul className="bcf-topics">
                  {list.length === 0 && <li className="hint">No topics in this file.</li>}
                  {list.map((t) => (
                    <li key={t.guid} className={picked === t.guid ? "bcf-topic on" : "bcf-topic"}>
                      <button onClick={() => goTo(t)} title={t.viewpoint ? "Goes to this topic in the model" : t.title}>
                        <span className={`bcf-status ${STATUS_CLASS(t.status)}`} title={t.status || "No status"} />
                        <span className="name">{t.title || "(no title)"}</span>
                      </button>
                      {picked === t.guid && (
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
