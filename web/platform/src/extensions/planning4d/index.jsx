import { Group, Large, PageTools } from "../../Ribbon.jsx";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { withModel, withPlatform } from "../../project.js";
import { KINDS, MACHINES, onLevel, addDays, daysBetween, elementsOf, sequence as sequenceOf, sequenceFrom, span, stateOn, tasksOf } from "./planning.js";

// The extension 4D planning: the planning of the project over its model. The tasks come from
// the planning file (IFC as Open Planner Studio saves it, or a CSV: number, name, start, finish);
// a task is linked to elements by their ids (GlobalId, tag, number) or by a part of their name,
// typed in or taken from the selection. On a day of the planning the model shows what is built
// by then, what is being built (in colour) and not what comes later.
//
// The tab keeps the tasks and their links (`openaec::platform.planning4d` in the project file);
// the pane beside the model has the day, as a slider that can play.

const platformOf = (project) => project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"] ?? {};
const saved = (project) => ({ source: "", tasks: [], links: {}, kinds: {}, uses: {}, ...(platformOf(project).planning4d ?? {}) });
// the cages a project reinforces its footing beams with, until it says its own (mm): a beam takes
// the cage of its width, else the first
const CAGES = [
  { name: "A", width: 400, top: [4, 12], bottom: [4, 12], flank: [2, 8], stirrups: [8, 250] },
  { name: "B", width: 250, top: [3, 12], bottom: [3, 12], flank: [2, 8], stirrups: [8, 250] },
];
const cagesOf = (project) => platformOf(project).cages ?? CAGES;
const AIDS = "Construction aids.ifcx";
const EQUIPMENT = "Site equipment.ifcx";
// where the machines of the site stand, when the project put them elsewhere than in their rows
const equipmentOf = (project) => ({ ground: 0, places: {}, objects: [], ...(platformOf(project).equipment ?? {}) });
const folderOf = (project) => project.file.replace(/[.]project[.]ifcx$/, "");

/** Makes the machines of the site anew, as the model Site equipment of the project, each where `places` says. */
async function makeEquipment(project, run, known, places) {
  const made = await run("construction_aids", { aids: false, name: EQUIPMENT, piles: known.piles, footings: known.footings, machines: places, objects: equipmentOf(project).objects });
  const folder = folderOf(project);
  const answer = await fetch(`${folder}/${encodeURIComponent(EQUIPMENT)}`, { method: "PUT", body: made.text });
  if (!answer.ok) throw new Error(`the project's folder does not take the file (HTTP ${answer.status})`);
  return { made, path: `${folder.split("/").pop()}/${EQUIPMENT}`, megabytes: (made.text.length / 1048576).toFixed(1).replace(".", ",") };
}
// the words a model's piles and footings are known by (class, name or layer; a minus: not those)
const WORDS = { piles: "ifcpile, funderingspaal, -bestaand", footings: "ifcfooting, funderingsbalk, balk_beton, -bestaand" };
const wordsOf = (project) => ({ ...WORDS, ...(platformOf(project).aids ?? {}) });
const BUSY = [34, 160, 80];

/** Every element of the view as the links read it: its ids and its name, in small letters. */
async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const list = (await run("find_elements", { details: true, limit: 1000, offset, shown: true }))?.elements ?? [];
    for (const e of list) {
      const p = e.properties ?? {};
      const ids = [p.GlobalId, p.Tag, p.tag, p.Id, p.ExpressId, p["openaec::pile::number"], e.id].filter((v) => v !== undefined && v !== "").map((v) => String(v).toLowerCase());
      all.push({ id: e.id, ids, name: String(p.Name ?? p.name ?? "").toLowerCase(), cls: String(p.IfcType ?? p.Class ?? "").toLowerCase(), globalId: String(p.GlobalId ?? p.Id ?? "") });
    }
    if (list.length < 1000) break;
  }
  return all;
}

function Planning({ project, editable, keep, run, openPlanner, reloadModel }) {
  const [state, setState] = useState(() => saved(project));
  const [changed, setChanged] = useState(false);
  const [note, setNote] = useState(null);
  const [counts, setCounts] = useState(null);
  const [cages, setCages] = useState(() => cagesOf(project));
  const [known, setKnown] = useState(() => wordsOf(project));
  const [from, setFrom] = useState("");
  const [making, setMaking] = useState(false);
  useEffect(() => {
    setState(saved(project));
    setCages(cagesOf(project));
    setKnown(wordsOf(project));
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
    const kept = (of) => Object.fromEntries(Object.entries(of ?? {}).filter(([no]) => tasks.some((t) => t.no === no)));
    set({ source: name, tasks, links: kept(state.links), kinds: kept(state.kinds), uses: kept(state.uses) });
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
    keep(withPlatform(project.source, { planning4d: state, cages, aids: known }));
    setChanged(false);
  };
  const cage = (k, patch) => {
    setCages((all) => all.map((c, n) => (n === k ? { ...c, ...patch } : c)));
    setChanged(true);
  };
  const figure = (text) => Math.max(0, Math.round(Number(String(text).replace(",", ".")) || 0));
  // the aids of the foundation in sight, made by the viewer as a model and kept among the models
  const makeAids = async () => {
    setMaking(true);
    setNote(null);
    try {
      const made = await run("construction_aids", { cages, name: AIDS, piles: known.piles, footings: known.footings, equipment: false });
      const site = equipmentOf(project);
      const machines = await makeEquipment(project, run, known, site.places);
      const folder = folderOf(project);
      const answer = await fetch(`${folder}/${encodeURIComponent(AIDS)}`, { method: "PUT", body: made.text });
      if (!answer.ok) throw new Error(`the project's folder does not take the file (HTTP ${answer.status})`);
      const megabytes = (made.text.length / 1048576).toFixed(1).replace(".", ",");
      const withAids = withModel(project.source, `${folder.split("/").pop()}/${AIDS}`, "Construction aids", `IFCX · ${megabytes} MB · made from the foundation`, "Contractor", "made from the piles and footings in the view");
      await keep(withPlatform(withModel(withAids, machines.path, "Site equipment", `IFCX · ${machines.megabytes} MB · made beside the foundation`, "Contractor", "the machines of the site, beside the foundation in the view"), { planning4d: state, cages, aids: known, equipment: { ...site, ground: machines.made.ground ?? 0 } }));
      setChanged(false);
      await reloadModel?.(`${folder.split("/").pop()}/${AIDS}`);
      await reloadModel?.(machines.path);
      setNote(`Made from ${made.piles} piles and ${made.footings} footings: ${made.overlengths} pile overlengths, ${made.starters} sets of starter bars, ${made.cages} cages (${made.bars} bars), ${made.formworks} formworks; and ${machines.made.machines} machines of the site beside the foundation. The models Construction aids and Site equipment are among the models and switched on; the pane 4D beside the model puts a machine elsewhere.`);
    } catch (e) {
      setNote(`The construction aids could not be made: ${e.message ?? e}`);
    }
    setMaking(false);
  };
  // the steps of building, as a planning of its own from a first day
  const sequence = () => {
    const start = /^\d{4}-\d{2}-\d{2}$/.test(from) ? from : span(state.tasks)?.from ?? new Date().toISOString().slice(0, 10);
    set({ source: "Construction sequence", ...sequenceFrom(start, sequenceOf(known.piles, known.footings)) });
    setCounts(null);
    setNote("The construction sequence is set up: its steps one after the other, each linked to the classes of the model and to the construction aids, with the equipment it works with. Change the days in Open Planner Studio, the links here.");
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
        {openPlanner && (
          <button
            className="add"
            title="Opens Open Planner Studio beside the model, on this planning (an empty one without). What it saves goes into the project; its tasks are taken over here at once, with the links of the tasks that are still there."
            onClick={() => openPlanner(files.find((f) => decodeURIComponent(f.url.split("/").pop()) === state.source)?.url ?? null)}
          >
            {state.source ? "Edit in Open Planner Studio" : "New planning in Open Planner Studio"}
          </button>
        )}
        <label className="upload">
          From this computer (IFC of Open Planner Studio, or CSV)…
          <input ref={upload} type="file" accept=".ifc,.csv" disabled={!editable} onChange={(e) => e.target.files[0] && e.target.files[0].text().then((text) => read(e.target.files[0].name, text))} />
        </label>
      </div>
      <h2>Construction sequence</h2>
      <p className="lead small">
        The steps of building in their order: piling, cutting the pile heads, the reinforcement cages, the formwork, pouring, striking, the sewer, the floors, the walls and the roof, each with the equipment it works with: the pile rig, the trucks, the truck mixer and the pump, the crane. What a model does not have of them is made from its foundation: the length the piles are driven over their heads, their starter bars, the cage of every footing beam and the formwork around every footing.
      </p>
      <div className="p4-known">
        {[["piles", "Piles are known by"], ["footings", "Footings are known by"]].map(([key, label]) => (
          <label key={key} className="field" title="Words of the class, the name or the layer of an element, with commas between; a minus before a word: not those (the existing ones)">
            <span>{label}</span>
            <input value={known[key]} disabled={!editable} onChange={(e) => { setKnown((k) => ({ ...k, [key]: e.target.value })); setChanged(true); }} aria-label={label} />
          </label>
        ))}
      </div>
      <table className="users p4-cages">
        <thead>
          <tr>
            <th>Cage</th>
            <th title="The width of the beam it is for (mm); a beam of another width takes the first cage">Beam width</th>
            <th title="How many bars, and their diameter (mm)">Top</th>
            <th>Bottom</th>
            <th title="Along the flanks, both together">Flank</th>
            <th title="Diameter and spacing (mm)">Stirrups</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {cages.map((c, k) => (
            <tr key={k}>
              <td>
                <input value={c.name} disabled={!editable} onChange={(e) => cage(k, { name: e.target.value })} aria-label="Name of the cage" />
              </td>
              <td>
                <input value={c.width} disabled={!editable} onChange={(e) => cage(k, { width: figure(e.target.value) })} aria-label={`Beam width of cage ${c.name}`} />
              </td>
              {["top", "bottom", "flank"].map((part) => (
                <td key={part} className="p4-pair">
                  <input value={c[part][0]} disabled={!editable} onChange={(e) => cage(k, { [part]: [figure(e.target.value), c[part][1]] })} aria-label={`Bars at the ${part} of cage ${c.name}`} />
                  <span>ø</span>
                  <input value={c[part][1]} disabled={!editable} onChange={(e) => cage(k, { [part]: [c[part][0], figure(e.target.value)] })} aria-label={`Diameter at the ${part} of cage ${c.name}`} />
                </td>
              ))}
              <td className="p4-pair">
                <span>ø</span>
                <input value={c.stirrups[0]} disabled={!editable} onChange={(e) => cage(k, { stirrups: [figure(e.target.value), c.stirrups[1]] })} aria-label={`Stirrup diameter of cage ${c.name}`} />
                <span>-</span>
                <input value={c.stirrups[1]} disabled={!editable} onChange={(e) => cage(k, { stirrups: [c.stirrups[0], figure(e.target.value)] })} aria-label={`Stirrup spacing of cage ${c.name}`} />
              </td>
              <td>
                {editable && (
                  <button disabled={cages.length === 1} onClick={() => { setCages((all) => all.filter((_, n) => n !== k)); setChanged(true); }}>
                    Remove
                  </button>
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {editable && (
        <div className="pi-actions">
          <button className="add" onClick={() => { setCages((all) => [...all, { ...CAGES[0], name: String.fromCharCode(65 + all.length) }]); setChanged(true); }}>
            Add cage
          </button>
          <button className="add" disabled={making} onClick={makeAids} title="Makes the pile overlengths, the starter bars, the cages and the formwork of the piles and footings that show in the view, and the equipment of the site beside them (pile rig, excavator, trucks, truck mixer, concrete pump, mobile crane), as the model Construction aids of the project">
            {making ? "Making…" : "Make the construction aids"}
          </button>
          <label className="field">
            <span>First day</span>
            <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} aria-label="First day of the construction sequence" />
          </label>
          <button className="add" onClick={sequence} title={state.tasks.length > 0 ? "Puts the steps of the construction sequence in the place of the tasks there are now; saved only when you save" : "Sets up the steps of the construction sequence as the planning"}>
            {state.tasks.length > 0 ? "Replace the planning by the sequence" : "Set up the sequence"}
          </button>
        </div>
      )}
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
                <th title="Builds: its elements are there from this task on. Temporary: only while it runs (a truck, a crane). Removes: its elements go when it is done (the pile overlength, the formwork).">Does</th>
                <th>Elements: ids, classes or parts of names, with commas between</th>
                <th title="What the task works with: the pile rig, a truck, the crane. It stands on the site only while a task that uses it runs. By a part of its name, with commas between.">Works with</th>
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
                    <select value={state.kinds?.[t.no] ?? "build"} disabled={!editable} onChange={(e) => set({ kinds: { ...(state.kinds ?? {}), [t.no]: e.target.value } })} aria-label={`What task ${t.no} does`}>
                      {KINDS.map(([kind, name]) => (
                        <option key={kind} value={kind}>
                          {name}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td>
                    <input value={state.links[t.no] ?? ""} disabled={!editable} onChange={(e) => link(t.no, e.target.value)} aria-label={`Elements of task ${t.no}`} placeholder="Paal, 1yXSvwKHj2CQUiJHT82Zq_, …" />
                  </td>
                  <td>
                    <input value={state.uses?.[t.no] ?? ""} disabled={!editable} onChange={(e) => set({ uses: { ...(state.uses ?? {}), [t.no]: e.target.value } })} aria-label={`Equipment of task ${t.no}`} placeholder="Mobile crane, …" />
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
function Day({ project, run, ready, editable, keep, reloadModel }) {
  const { tasks, links, kinds, uses } = saved(project);
  const site = equipmentOf(project);
  const hasEquipment = (platformOf(project).models ?? []).some((m) => String(m.path).endsWith(EQUIPMENT));
  const [moving, setMoving] = useState(null);
  const [said, setSaid] = useState(null);
  const asked = useRef(0);
  // the machines made anew with `places`, kept in the project and shown in the place of the old
  const put = async (places) => {
    setSaid("Putting the machine there…");
    try {
      const made = await makeEquipment(project, run, wordsOf(project), places);
      await keep(withPlatform(project.source, { equipment: { ...site, ground: made.made.ground ?? site.ground, places } }));
      elements.current = null;
      await reloadModel?.(made.path);
      setSaid(null);
    } catch (e) {
      setSaid(`The machine could not be moved: ${e.message ?? e}`);
    }
  };
  // moving: the next click in the model says where the machine stands, on the level of the site
  const move = async (name) => {
    const turn = (asked.current += 1);
    setMoving(name);
    setSaid(null);
    const before = (await run("clicked").catch(() => null))?.n ?? 0;
    for (let k = 0; k < 600 && asked.current === turn; k++) {
      await new Promise((r) => setTimeout(r, 200));
      const click = await run("clicked").catch(() => null);
      if (!click || click.n === before) continue;
      const at = onLevel(click.origin, click.direction, site.ground);
      setMoving(null);
      if (!at) return setSaid("That click does not meet the ground: look at the site from above and click again.");
      return put({ ...site.places, [name]: { ...(site.places[name] ?? { turned: 0 }), at } });
    }
    if (asked.current === turn) setMoving(null);
  };
  const turn = (name) => put({ ...site.places, [name]: { ...(site.places[name] ?? {}), turned: (((site.places[name]?.turned ?? 0) + 90) % 360) } });
  const back = (name) => put(Object.fromEntries(Object.entries(site.places).filter(([n]) => n !== name)));
  const equipment = editable && hasEquipment && (
    <details className="p4-equipment">
      <summary>Site equipment</summary>
      <p className="lead small">{moving ? `Click in the model where the ${moving.toLowerCase()} must stand.` : said ?? "Move puts a machine where you click next in the model; Turn turns it a quarter."}</p>
      <ul>
        {MACHINES.map((name) => (
          <li key={name} className={moving === name ? "on" : ""}>
            <span>{name}</span>
            <button disabled={!ready} onClick={() => (moving === name ? (asked.current += 1, setMoving(null)) : move(name))}>{moving === name ? "Cancel" : "Move"}</button>
            <button disabled={!ready || Boolean(moving)} onClick={() => turn(name)} title="Turns the machine a quarter to the left">Turn</button>
            {site.places[name] && (
              <button disabled={!ready || Boolean(moving)} onClick={() => back(name)} title="Back to its place in the row beside the foundation">Reset</button>
            )}
          </li>
        ))}
      </ul>
    </details>
  );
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
      const state = stateOn(addDays(days.from, n), tasks, links, elements.current, kinds, uses);
      await run("show_all_elements");
      // what comes later is not there yet, what was only for a while or was removed not any more
      const away = [...state.later, ...state.gone];
      if (away.length > 0) await run("hide_elements", { ids: away }).catch(() => null);
      await run("color_elements", state.busy.length > 0 ? { colors: [{ ids: state.busy, color: BUSY }] } : { reset: true }).catch(() => null);
      await run("select", { clear: true }).catch(() => null);
      setShown({ n, built: state.built.length, busy: state.busy.length, later: state.later.length, machines: new Set(elements.current.filter((e) => state.used.includes(e.id)).map((e) => e.name)) });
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
  if (!days) return (
    <>
      <p className="hint">No planning yet: read one on the tab 4D planning and link its tasks to elements.</p>
      {equipment}
    </>
  );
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
      {shown?.machines?.size > 0 && (
        <p className="lead small" title="The equipment the running tasks work with">
          On site: {[...shown.machines].join(", ")}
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
      {equipment}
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
