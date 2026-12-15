import { Group, Large, PageTools } from "../../Ribbon.jsx";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { withPlatform } from "../../project.js";
import { addDays, daysBetween, elementsOf, span, stateOn, tasksOf } from "./planning.js";

// The extension 4D planning: the planning of the project over its model. The tasks come from
// the planning file (IFC as Open Planner Studio saves it, or a CSV: number, name, start, finish);
// a task is linked to elements by their ids (GlobalId, tag, number) or by a part of their name,
// typed in or taken from the selection. On a day of the planning the model shows what is built
// by then, what is being built (in colour) and not what comes later.
//
// The tab keeps the tasks and their links (`openaec::platform.planning4d` in the project file);
// the pane beside the model has the day, as a slider that can play.

const saved = (project) => project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.planning4d ?? { source: "", tasks: [], links: {} };
const BUSY = [34, 160, 80];

/** Every element of the view as the links read it: its ids and its name, in small letters. */
async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset }))?.elements ?? [];
    for (const e of list) {
      const p = e.properties ?? {};
      const ids = [p.GlobalId, p.Tag, p.tag, p.Id, p.ExpressId, p["openaec::pile::number"], e.id].filter((v) => v !== undefined && v !== "").map((v) => String(v).toLowerCase());
      all.push({ id: e.id, ids, name: String(p.Name ?? p.name ?? "").toLowerCase(), globalId: String(p.GlobalId ?? p.Id ?? "") });
    }
    if (list.length < 1000) break;
  }
  return all;
}

function Planning({ project, editable, keep, run }) {
  const [state, setState] = useState(() => saved(project));
  const [changed, setChanged] = useState(false);
  const [note, setNote] = useState(null);
  const [counts, setCounts] = useState(null);
  useEffect(() => {
    setState(saved(project));
    setChanged(false);
  }, [project.id, project.source]);
  const set = (patch) => {
    setState((s) => ({ ...s, ...patch }));
    setChanged(true);
  };
  const files = project.links.filter((l) => /[.](ifc|csv)$/i.test(l.url));
  const read = async (name, content) => {
    const tasks = tasksOf(name, content);
    if (tasks.length === 0) return setNote(`No tasks with a start and a finish in ${name}.`);
    // the links of tasks that are still there stay
    set({ source: name, tasks, links: Object.fromEntries(Object.entries(state.links).filter(([no]) => tasks.some((t) => t.no === no))) });
    setNote(`${tasks.length} tasks read from ${name}.`);
  };
  const fromProject = async (url) => {
    setNote(null);
    try {
      const answer = await fetch(url);
      if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
      await read(decodeURIComponent(url.split("/").pop()), await answer.text());
    } catch (e) {
      setNote(`The planning could not be read: ${e.message ?? e}`);
    }
  };
  const link = (no, text) => set({ links: { ...state.links, [no]: text } });
  // the selection in the view, added to a task by the ids of its elements
  const takeSelection = async (no) => {
    setNote(null);
    try {
      const selection = (await run("get_state"))?.selection;
      const picked = new Set((selection?.elements ?? selection?.ids ?? (selection?.element !== undefined ? [selection.element] : [])).map(Number));
      if (picked.size === 0) return setNote("Nothing is selected in the model: select the elements of this task on the tab Model first.");
      const names = (await elementsShown(run)).filter((e) => picked.has(e.id)).map((e) => e.globalId || String(e.id));
      link(no, [...new Set([...String(state.links[no] ?? "").split(/[,;\n]/).map((w) => w.trim()).filter(Boolean), ...names])].join(", "));
    } catch (e) {
      setNote(String(e.message ?? e));
    }
  };
  const count = async () => {
    setNote(null);
    try {
      const elements = await elementsShown(run);
      setCounts(Object.fromEntries(state.tasks.map((t) => [t.no, elementsOf(state.links[t.no], elements).length])));
    } catch (e) {
      setNote(String(e.message ?? e));
    }
  };
  const save = () => {
    keep(withPlatform(project.source, { planning4d: state }));
    setChanged(false);
  };
  const upload = React.useRef(null);
  const days = span(state.tasks);
  return (
    <section className="sheet planning4d">
      <PageTools>
        <Group name="Planning">
          <Large icon="file.import" label="Import file" disabled={!editable} title="Open a schedule (IFC or CSV)" onClick={() => upload.current?.click()} />
          <Large icon="report.calculation-block" label="Count elements" disabled={!state.tasks.length} onClick={count} />
          <Large icon="file.save" label="Save" disabled={!editable || !changed} title="Save in the project file" onClick={save} />
        </Group>
      </PageTools>
      <h1>4D planning</h1>
      <p className="lead">The planning of the project over its model. Each task is linked to the elements it builds: by their ids (GlobalId, tag, number) or by a part of their name. On the tab Model the pane 4D then shows the model as it stands on a day of the planning.</p>
      {note && <p className="note">{note}</p>}
      <h2>The planning</h2>
      <div className="p4-source">
        <label className="field">
          <span>From the project</span>
          <select value="" disabled={!editable} onChange={(e) => e.target.value && fromProject(e.target.value)} aria-label="Planning file of the project">
            <option value="">{files.length ? "Choose a planning file (IFC or CSV)…" : "No IFC or CSV among the documents"}</option>
            {files.map((f) => (
              <option key={f.url} value={f.url}>
                {f.label}
              </option>
            ))}
          </select>
        </label>
        <label className="upload">
          From this computer (IFC of Open Planner Studio, or CSV)…
          <input ref={upload} type="file" accept=".ifc,.csv" disabled={!editable} onChange={(e) => e.target.files[0] && e.target.files[0].text().then((text) => read(e.target.files[0].name, text))} />
        </label>
      </div>
      {state.tasks.length > 0 && (
        <>
          <p className="lead small">
            {state.source}: {state.tasks.length} tasks, from {days.from} to {days.to}.
          </p>
          <div className="pi-actions">
            <button className="add" onClick={count} title="Counts the elements of the models in the view that each task is linked to">
              Count the elements
            </button>
            {editable && (
              <button className="pi-save" disabled={!changed} onClick={save}>
                Save in the project file
              </button>
            )}
            <span className="pi-state">{changed ? "Not saved yet" : ""}</span>
          </div>
          <table className="users p4-tasks">
            <thead>
              <tr>
                <th>No.</th>
                <th>Task</th>
                <th>Start</th>
                <th>Finish</th>
                <th>Elements: ids or parts of names, with commas between</th>
                <th>In the view</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {state.tasks.map((t) => (
                <tr key={t.no}>
                  <td>{t.no}</td>
                  <td>{t.name}</td>
                  <td>{t.start}</td>
                  <td>{t.finish}</td>
                  <td>
                    <input value={state.links[t.no] ?? ""} disabled={!editable} onChange={(e) => link(t.no, e.target.value)} aria-label={`Elements of task ${t.no}`} placeholder="Paal, 1yXSvwKHj2CQUiJHT82Zq_, …" />
                  </td>
                  <td>{counts ? counts[t.no] : ""}</td>
                  <td>
                    <button disabled={!editable} onClick={() => takeSelection(t.no)} title="Adds the elements that are selected in the model to this task">
                      Take selection
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}

/** The pane beside the model: the day of the planning, and the model as it stands then. */
function Day({ project, run, ready }) {
  const { tasks, links } = saved(project);
  const days = useMemo(() => span(tasks), [project.source]);
  const length = days ? daysBetween(days.from, days.to) : 0;
  const [at, setAt] = useState(null);
  const [playing, setPlaying] = useState(false);
  const [shown, setShown] = useState(null);
  const elements = useRef(null);
  const busy = useRef(false);
  const linked = tasks.filter((t) => String(links[t.no] ?? "").trim()).length;
  // the model as it stands on a day: what comes later hidden, what is being built in colour
  const show = async (n) => {
    if (busy.current || !days) return;
    busy.current = true;
    try {
      elements.current ??= await elementsShown(run);
      const state = stateOn(addDays(days.from, n), tasks, links, elements.current);
      await run("show_all_elements");
      if (state.later.length > 0) await run("hide_elements", { ids: state.later }).catch(() => null);
      await run("color_elements", state.busy.length > 0 ? { colors: [{ ids: state.busy, color: BUSY }] } : { reset: true }).catch(() => null);
      await run("select", { clear: true }).catch(() => null);
      setShown({ n, built: state.built.length, busy: state.busy.length, later: state.later.length });
    } finally {
      busy.current = false;
    }
  };
  const stop = async () => {
    setPlaying(false);
    setAt(null);
    setShown(null);
    await run("show_all_elements").catch(() => null);
    await run("color_elements", { reset: true }).catch(() => null);
  };
  useEffect(() => {
    if (at !== null && ready) show(at);
  }, [at, ready]);
  // playing: a week further every second, to the last day
  useEffect(() => {
    if (!playing) return undefined;
    const timer = setInterval(() => setAt((n) => (n === null ? 0 : n >= length ? (setPlaying(false), n) : Math.min(n + 7, length))), 1000);
    return () => clearInterval(timer);
  }, [playing, length]);
  if (!days) return <p className="hint">No planning yet: read one on the tab 4D planning and link its tasks to elements.</p>;
  const date = at === null ? null : addDays(days.from, at);
  const running = date ? tasks.filter((t) => t.start <= date && date < t.finish && !t.milestone) : [];
  return (
    <div className="p4-day">
      <p className="picked">
        {tasks.length} tasks, {linked} linked to elements
      </p>
      <label className="field">
        <span>Day</span>
        <input type="range" min="0" max={length} step="1" value={at ?? 0} disabled={!ready} onChange={(e) => setAt(Number(e.target.value))} aria-label="Day of the planning" />
      </label>
      <p className="p4-date">{date ?? `${days.from} to ${days.to}`}</p>
      <div className="place-actions">
        <button disabled={!ready} onClick={() => (playing ? setPlaying(false) : (at === null || at >= length ? setAt(0) : null, setPlaying(true)))}>{playing ? "Pause" : "Play"}</button>
        <button disabled={!ready || at === null} onClick={stop} title="Shows the whole model again, in its own colours">
          Show all
        </button>
      </div>
      {shown && (
        <p className="lead small">
          Built {shown.built} · being built {shown.busy} · later {shown.later}
        </p>
      )}
      {running.length > 0 && (
        <ul className="p4-running">
          {running.slice(0, 12).map((t) => (
            <li key={t.no}>
              <strong>{t.no}</strong> {t.name}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

export default {
  id: "planning4d",
  name: "4D planning",
  version: "0.1",
  publisher: "OpenAEC",
  description: "The planning over the model: tasks from the planning file linked to elements by their ids or names, and the model as it stands on a day, built up over time.",
  tabs: [{ id: "planning", name: "4D planning", render: (props) => <Planning {...props} /> }],
  panes: [{ id: "day", name: "4D", render: (props) => <Day {...props} /> }],
};
