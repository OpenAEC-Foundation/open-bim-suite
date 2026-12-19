import React, { useEffect, useMemo, useRef, useState } from "react";
import { connect } from "./viewer.js";
import { DOCUMENT_PARTIES, readProject, readProjects, saveProject, withDocumentParty, withDocumentRevision, withPlacement, withPlatform, withReports } from "./project.js";
import { Extensions, readExtensions, BUILT_IN } from "./extensions.jsx";
import ProjectInfo from "./ProjectInfo.jsx";
import Reports from "./Reports.jsx";
import Procedures from "./Procedures.jsx";
import Drawings from "./Drawings.jsx";
import Analysis from "./Analysis.jsx";
import BcfReports from "./Bcf.jsx";
import Remarks from "./Remarks.jsx";
import Layers from "./Layers.jsx";
import { PLANNER_STUDIO, PLANNING_FILE, plannerCsv, plannerStorage } from "./planner.js";
import { tasksOf } from "./extensions/planning4d/planning.js";
import Schedules from "./Schedules.jsx";
import Views2d, { NO_DRAWING } from "./Views2d.jsx";
import { readIssues } from "./remarks.js";
import { readOptions, readSurfacePatterns } from "./project.js";
import PdfStudio, { opensInPdfStudio } from "./PdfStudio.jsx";
import { useStored, ROLES, PARTIES, DEFAULT_USERS, DEFAULT_CHECKS, STATUS, atLeast } from "./store.js";
import Admin from "./Admin.jsx";
import WorkViews, { NO_FILTERS } from "./WorkViews.jsx";
import { PILE_PLAN_STUDIO, download, loadPoints, subsurface } from "./PilePlan.js";
import Checking from "./Checking.jsx";
import Ifcx from "./Ifcx.jsx";
import Cpt, { cptOf, layerOf, cptFromModel, CptList, CptViewer } from "./Cpt.jsx";
import Ribbon, { Group, Large, Small, Tick, Column, Icon } from "./Ribbon.jsx";

// The BIM platform: the project is looked at, not changed. On the left the project and its
// models, in groups: several can show together (ours, the architect's, a supplier's), each with
// its party, its versions and their status; under them the views. In the middle the models in
// the viewer of the suite; on the right what the selected element is and what shows of each model.

// The themes of the Blueprint (design 0.4).
const THEMES = [["light", "Light"], ["dark", "Dark"], ["blueprint", "Blueprint"], ["high-contrast-dark", "High contrast dark"], ["high-contrast-light", "High contrast light"]];
const VIEWER = "/viewer/index.html?embed=1&product=platform";
const FILES = ".ifc,.ifcx,.ifczip,.rvt,.skp,.e57,.las,.laz,.ply,.samjson,.ifcfemresults,.geojson";
// The connections to be calculated, by the group their marker names (chosen from the forces of
// the analysis model): a word of the group, what it is, and the class of its dot (the colours the
// markers have in the model). The first group that fits takes the connection.
const CALC_KINDS = [
  ["momentvast", "Beam to column, fixed in the analysis model", "calc-fixed"],
  ["dwarskracht", "Beam to column, shear", "calc-moment"],
  ["met windverband", "Base plates with wind bracing", "calc-braced"],
  ["Voetplaat", "Base plates", "calc-unique"],
];
const calcKind = (name) => CALC_KINDS.find(([word]) => (name.split(" | ")[2] ?? "").includes(word))?.[0];
const nextLetter = (versions) => String.fromCharCode(65 + versions.length);
const Dot = ({ status }) => <span className={`dot ${STATUS[status] ?? "concept"}`} title={status} />;
const Status = ({ value }) => <span className={`status ${STATUS[value] ?? "concept"}`}>{value}</span>;

export default function App() {
  const [projects, setProjects] = useState(null);
  const [failed, setFailed] = useState(null);
  const [projectId, setProjectId] = useState(null);
  const [page, setPage] = useState("model");
  const [users, setUsers] = useStored("obp.users.en", DEFAULT_USERS);
  const [userId, setUserId] = useStored("obp.user", DEFAULT_USERS[0].id);
  const [parties, setParties] = useStored("obp.parties.en", {});
  const [views, setViews] = useStored("obp.views", {});
  const [groups, setGroups] = useStored("obp.groups", {});
  const [checks, setChecks] = useStored("obp.checks.en", { auto: true, list: DEFAULT_CHECKS });
  const [theme, setTheme] = useStored("obp.theme", "light");
  // the lists of the project pane that are folded away (models, views, drawings, documents)
  const [sections, setSections] = useStored("obp.sections", {});
  const fold = (id) => setSections((all) => ({ ...all, [id]: !all[id] }));
  const title = (id, name) => (
    <button className="left-panel-title fold-title" onClick={() => fold(id)} aria-expanded={!sections[id]} title={sections[id] ? `Show ${name.toLowerCase()}` : `Fold ${name.toLowerCase()} away`}>
      <span className="fold-mark">{sections[id] ? "▸" : "▾"}</span>
      {name}
    </button>
  );
  useEffect(() => {
    document.documentElement.dataset.oaTheme = theme;
    // the 3D view takes the background of the theme
    viewer.current?.run("set_display", { theme }).catch(() => {});
  }, [theme]);
  const user = users.find((u) => u.id === userId) ?? users[0];
  const role = user?.role ?? "kijker";
  const contributes = atLeast(role, "bijdrager");

  // of the project shown: which models show, the version of each, the one whose versions are open
  const [shown, setShown] = useState([]);
  const [versionOf, setVersionOf] = useState({});
  const [open, setOpen] = useState(null);
  const [folded, setFolded] = useState({});
  const [restart, setRestart] = useState(0);

  // the viewer: ready, the models it holds in its own order, their layers, the file's views
  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState(null);
  // what went well, said where an error would be said: no error
  const said = (text) => setNote(text ? { info: text } : null);
  const [selection, setSelection] = useState(null);
  // the 2D views and sheets of this session of the viewer, the one that shows and the tool that is on
  const [drawing, setDrawing] = useState(NO_DRAWING);
  const [noteText, setNoteText] = useState("");
  const [layers, setLayers] = useState([]);
  const [inViewer, setInViewer] = useState([]);
  // how see-through each model in the viewer is drawn, by its file: 1 is solid
  const [opacity, setOpacity] = useState({});
  const [fileViews, setFileViews] = useState([]);
  const [pane, setPane] = useState("properties");
  const [toCalc, setToCalc] = useState([]);
  // the extensions the platform offers; a project names the ones it uses
  const [extensions, setExtensions] = useState(BUILT_IN);
  useEffect(() => {
    readExtensions().then(setExtensions);
  }, []);
  // the place a model is being given, before it is saved: { [model id]: { x, y, z, turned } } as typed
  const [places, setPlaces] = useState({});
  const [newBranch, setNewBranch] = useState("");
  // what is looked for in the project pane: the models, views, drawings and documents whose name has it
  const [search, setSearch] = useState("");
  const hit = (text) => search.trim() === "" || String(text).toLowerCase().includes(search.trim().toLowerCase());
  // the screen of what shows in the view (the switches of the view and the layers of the models)
  // whether the remarks stand as pins in the 3D view
  const [pins, setPins] = useStored("obp.pins", true);
  // how wide the project pane is, dragged by its edge and kept
  const [leftWidth, setLeftWidth] = useStored("obp.left-width", 280);
  const [dragging, setDragging] = useState(false);
  // where the split between two tools lies, as a part of the page's width, dragged and kept
  const [splitAt, setSplitAt] = useStored("obp.split", 50);
  const workspace = useRef(null);
  const dragSplit = (down) => {
    down.preventDefault();
    setDragging(true);
    const move = (e) => {
      const box = workspace.current?.getBoundingClientRect();
      if (box?.width) setSplitAt(Math.min(Math.max(((e.clientX - box.left) / box.width) * 100, 20), 85));
    };
    const up = () => {
      setDragging(false);
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  const dragLeft = (down) => {
    down.preventDefault();
    setDragging(true);
    const move = (e) => setLeftWidth(Math.min(Math.max(e.clientX, 180), Math.round(window.innerWidth * 0.6)));
    const up = () => {
      setDragging(false);
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  // the analysis model among the models shown: what of its results is drawn, and what there is
  const [analysis, setAnalysis] = useState(null);
  const analyse = (change) => run("analysis", change).then((a) => setAnalysis(a?.models > 0 ? a : null)).catch((e) => setNote(String(e.message ?? e)));
  // the PDF of the project that is open in Open PDF Studio, over the page ({ url, label })
  const [pdf, setPdf] = useState(null);
  useEffect(() => setPdf(null), [projectId]);
  // the document shown over the view: the report of a CPT ({ label, url })
  const [report, setReport] = useState(null);
  // what shows beside the models: the grid lines and their dimensions, the levels in 3D, the
  // ground grid, edges
  const [display, setDisplay] = useState({ grid_lines: true, grid_dimensions: true, grid_extension: 2, levels_3d: false, grid: true, mode: "solid" });
  const [boxed, setBoxed] = useState(false);
  // the patterns of the materials on their surfaces: whether they are drawn, and what took one
  const [patterns, setPatterns] = useStored("obp.patterns", true);
  const [patterned, setPatterned] = useState(null);
  const frame = useRef(null);
  const viewer = useRef(null);
  const loaded = useRef([]);
  // what is asked of the models of the viewer goes one after the other: the models the page reads
  // ahead and the ones the user switches on are added in the order they are asked
  const turns = useRef(Promise.resolve());
  const inTurn = (work) => (turns.current = turns.current.then(work, work));
  // a model small enough to read ahead (megabytes, as its line says): the large ones wait until asked
  const AHEAD_MB = 5;
  const megabytes = (m) => {
    const said = /([\d.,]+)\s*MB/.exec(m.discipline ?? "")?.[1];
    return said ? Number(said.replace(",", ".")) : Infinity;
  };
  const show = (patch) => {
    setDisplay((d) => ({ ...d, ...patch }));
    viewer.current?.run("set_display", patch).catch(() => {});
  };

  useEffect(() => {
    // one's own projects when this computer has them (local-projects.mjs), else the sample one;
    // each is a project file of the suite (see project.js)
    readProjects("/projects")
      .catch(() => readProjects("/sample"))
      .then((list) => {
        setProjects(list);
        pickProject(list.find((p) => p.id === lastProject()) ?? list[0]);
      })
      .catch((e) => setFailed(String(e.message ?? e)));
  }, []);

  const project = useMemo(() => projects?.find((p) => p.id === projectId) ?? null, [projects, projectId]);
  const versionShown = (m) => m.versions.find((v) => v.version === versionOf[m.id]) ?? m.versions[0];
  const partyOf = (m) => parties[`${projectId}/${m.id}`] ?? (m.party && m.party !== "Onbekend" ? m.party : "Unknown");
  const projectGroups = groups[projectId] ?? [];
  const groupOf = (m) => projectGroups.find((g) => g.models.includes(m.id))?.id ?? "";

  // the project that was open the last time, on this computer
  const lastProject = () => {
    try {
      return localStorage.getItem("o3v.platform.project");
    } catch {
      return null;
    }
  };

  function pickProject(p) {
    if (!p) return;
    setProjectId(p.id);
    try {
      localStorage.setItem("o3v.platform.project", p.id);
    } catch {
      // no store: the first project next time
    }
    setShown(p.models[0] ? [p.models[0].id] : []);
    setVersionOf({});
    setOpen(null);
    setRestart((n) => n + 1);
  }

  // a command of the viewer; what it refuses is left to who asked, and to nobody when no one listens
  const run = (cmd, args) => {
    const answer = viewer.current?.run(cmd, args);
    answer?.catch(() => {});
    return answer;
  };
  // a model's name without the number and name of its project, which every model of it starts with
  const shortName = (name) => {
    const number = String(project?.number ?? "").trim();
    let short = number && name.startsWith(`${number} `) ? name.slice(number.length + 1) : name;
    const first = String(project?.name ?? "").split(/[\s·-]/)[0];
    const dash = short.indexOf(" - ");
    if (first && dash > 0 && short.slice(0, dash).toLowerCase().startsWith(first.toLowerCase())) short = short.slice(dash + 3);
    return short.trim() || name;
  };
  // keeps the project file (where the server keeps files; else it is handed to the user) and shows it
  const keep = async (file) => {
    if (!project) return;
    try {
      await saveProject(project.file, file);
    } catch {
      const url = URL.createObjectURL(new Blob([JSON.stringify(file, null, 2)], { type: "application/json" }));
      Object.assign(document.createElement("a"), { href: url, download: project.file.split("/").pop() }).click();
      setTimeout(() => URL.revokeObjectURL(url), 500);
    }
    setProjects((all) => all.map((p) => (p.id === project.id ? readProject(JSON.stringify(file), p.file) : p)));
  };
  // the project and how it is kept, as they are now: for what outlives a turn of the page (the
  // storage a tool beside the model saves through)
  const now = useRef({ project: null, keep: null });
  now.current = { project, keep };
  // Open Planner Studio beside the model, on a planning of the project (or an empty one). It opens
  // and saves through the page; a planning it saves is a document of the project, and its tasks
  // are those of the 4D planning at once, with the links of the tasks that are still there.
  const openPlanner = (fileUrl) => {
    if (!project) return;
    const folder = project.file.replace(/[.]project[.]ifcx$/, "");
    const nameOf = (url) => decodeURIComponent(String(url).split("/").pop());
    const planned = project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.planning4d ?? { source: "", tasks: [] };
    // a 4D planning that is no file of the planner (a list of tasks of another program) is
    // handed over as the list the planner reads whole, so its names and durations come along
    const listed = planned.tasks.length > 0 && !/[.]ifc$/i.test(planned.source) ? { id: "4d:tasks", name: `${planned.source.replace(/[.][a-z0-9]+$/i, "") || "Planning"}.csv` } : null;
    const opened = listed ? planned.source : fileUrl ? nameOf(fileUrl) : "";
    const storage = plannerStorage({
      files: async () => [...(listed ? [listed] : []), ...(now.current.project?.links ?? []).filter((l) => PLANNING_FILE.test(l.url)).map((l) => ({ id: l.url, name: nameOf(l.url) }))],
      read: async (id) => {
        if (listed && id === listed.id) return new TextEncoder().encode(plannerCsv(planned.tasks));
        const answer = await fetch(id, { cache: "no-store" });
        return answer.ok ? new Uint8Array(await answer.arrayBuffer()) : null;
      },
      write: async (name, bytes, given) => {
        // (the list of tasks is no file of the project: what is saved of it is a new file)
        const id = listed && given === listed.id ? undefined : given;
        const clean = id ? nameOf(id) : name.replace(/[\\/:*?"<>|]+/g, "_");
        const url = id ?? `${folder}/${encodeURIComponent(clean)}`;
        const answer = await fetch(url, { method: "PUT", body: bytes });
        if (!answer.ok) throw new Error(`The project's folder does not take this file (HTTP ${answer.status}); save the planning as IFC.`);
        const p = now.current.project;
        const platform = p.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"] ?? {};
        const patch = {};
        const path = `${folder.split("/").pop()}/${clean}`;
        if (!p.links.some((l) => nameOf(l.url) === clean)) patch.documents = [...(platform.documents ?? []), { label: clean.replace(/[.][a-z0-9]+$/i, ""), path, party: "" }];
        // the tasks of the 4D planning follow the file they were read from, and the one it was saved as
        const planning = platform.planning4d ?? { source: "", tasks: [], links: {} };
        let tasks = [];
        if (/[.](ifc|csv)$/i.test(clean) && ["", clean, opened].includes(planning.source)) {
          tasks = tasksOf(clean, new TextDecoder().decode(bytes));
          if (tasks.length > 0) patch.planning4d = { source: clean, tasks, links: Object.fromEntries(Object.entries(planning.links ?? {}).filter(([no]) => tasks.some((t) => t.no === no))) };
        }
        if (Object.keys(patch).length > 0) await now.current.keep(withPlatform(p.source, patch));
        said(`${clean} saved in the project${patch.planning4d ? `: ${tasks.length} tasks in the 4D planning` : ""}.`);
        return url;
      },
    });
    const first = listed?.id ?? fileUrl;
    window.openaecHost = { storage, ...(first ? { initialFileId: first } : {}) };
    setPdf(null);
    setReport({ label: "Open Planner Studio", url: PLANNER_STUDIO, tool: "planner", key: `${first ?? "new"}/${Date.now()}` });
    setPage("model");
  };
  // the page offers its storage only while the planner is open beside the model
  useEffect(() => {
    if (report?.tool !== "planner") delete window.openaecHost;
  }, [report]);
  // the planning the 4D planning was read from, when it is a document of the project
  const planningUrl = () => {
    const source = project?.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.planning4d?.source ?? "";
    return project?.links.find((l) => source !== "" && decodeURIComponent(l.url.split("/").pop()) === source)?.url ?? null;
  };
  // a report and the elements of the models it is about (a calculation of a pile cap and that
  // pile cap): linked by the GlobalId of the element, shown from either side
  const linkReport = async (reportId) => {
    const ids = selection?.elements ?? [];
    const found = [];
    for (const id of ids.slice(0, 200)) {
      const e = await run("get_element", { id }).catch(() => null);
      const globalId = e?.properties?.GlobalId ?? e?.properties?.Id;
      if (globalId) found.push({ globalId: String(globalId), name: String(e.properties.Name ?? "") });
    }
    if (found.length === 0) return setNote("The selected element has no GlobalId to link a report to.");
    const reports = project.reports.map((r) => (r.id === reportId ? { ...r, elements: [...(r.elements ?? []).filter((x) => !found.some((f) => f.globalId === x.globalId)), ...found] } : r));
    await keep(withReports(project.source, reports));
  };
  const unlinkReport = (reportId, globalId) => keep(withReports(project.source, project.reports.map((r) => (r.id === reportId ? { ...r, elements: (r.elements ?? []).filter((x) => x.globalId !== globalId) } : r))));
  const showElements = async (report) => {
    const ids = [];
    for (const e of report.elements ?? []) {
      const answer = await run("find_elements", { text: e.globalId, limit: 3 }).catch(() => null);
      ids.push(...(answer?.elements ?? []).map((x) => x.id));
    }
    if (ids.length === 0) return setNote("The elements of this report are not in the models shown: switch on the model they are in.");
    setPage("model");
    await run("select", { ids });
    run("zoom_to", { target: "selection" });
  };
  const openReport = (r) => {
    const folder = project.file.slice(0, project.file.lastIndexOf("/") + 1);
    const url = r.path ? folder + r.path.split("/").map(encodeURIComponent).join("/") : null;
    if (url && /[.]pdf$/i.test(r.path)) setPdf({ url, label: r.title });
    else if (url) window.open(url, "_blank", "noopener");
  };
  const selectedGlobalId = selection?.properties?.GlobalId ?? selection?.properties?.Id;
  const reportsOfSelection = selectedGlobalId ? (project?.reports ?? []).filter((r) => (r.elements ?? []).some((e) => e.globalId === String(selectedGlobalId))) : [];
  // a model stands where the project file says: moved and turned about its zero point
  const place = (m, placement) => {
    const at = loaded.current.indexOf(m.id);
    if (at < 0 || !placement) return Promise.resolve();
    return run("place_model", { action: "set", model: at, moved: placement.moved, turned: placement.turned }).catch((e) => setNote(String(e.message ?? e)));
  };
  const placeAll = (models) => Promise.all(models.filter((m) => m.placement).map((m) => place(m, m.placement)));
  const typed = (m) => places[m.id] ?? { x: String(m.placement?.moved?.[0] ?? 0), y: String(m.placement?.moved?.[1] ?? 0), z: String(m.placement?.moved?.[2] ?? 0), turned: String(m.placement?.turned ?? 0) };
  const placementOf = (m) => {
    const t = typed(m);
    const n = [t.x, t.y, t.z, t.turned].map((v) => Number(String(v).replace(",", ".")));
    return n.every(Number.isFinite) ? { moved: [n[0], n[1], n[2]], turned: n[3] } : null;
  };
  const refresh = async () => {
    try {
      const [l, m, v] = await Promise.all([run("list_layers", { limit: 2000 }), run("list_models"), run("list_views", { limit: 500 })]);
      setLayers(l?.layers ?? []);
      setInViewer(m?.models ?? []);
      setFileViews(v?.views ?? []);
      run("analysis", {}).then((a) => setAnalysis(a?.models > 0 ? a : null)).catch(() => setAnalysis(null));
      // the connections a model marks as to be calculated (their name says so)
      const marked = await run("find_elements", { text: "TE BEREKENEN", details: true, limit: 1000 }).catch(() => null);
      setToCalc((marked?.elements ?? []).map((e) => ({ id: e.id, name: String(e.properties?.Name ?? "") })).filter((e) => e.name.startsWith("TE BEREKENEN")));
    } catch {
      // no model yet
    }
  };
  // waits until the viewer holds `count` models (they load one after the other); a file the
  // viewer cannot open is told
  const settle = async (count, lists = true) => {
    for (let k = 0; k < 2400; k++) {
      // a small model is there within a few hundredths of a second: looked at often at first
      await new Promise((r) => setTimeout(r, k < 40 ? 25 : k < 100 ? 100 : 300));
      const state = await run("get_state").catch(() => null);
      if (state?.status === "error") {
        setNote(`The viewer cannot open this file in the browser: ${state.message}`);
        break;
      }
      const have = await run("list_models").catch(() => null);
      if (state && state.status !== "loading" && (have?.models?.length ?? 0) >= count) break;
    }
    if (lists) await refresh();
  };

  // the viewer in its frame: started again for another project or another version
  useEffect(() => {
    setReady(false);
    setSelection(null);
    setLayers([]);
    setInViewer([]);
    setFileViews([]);
    setBoxed(false);
    loaded.current = [];
    if (!frame.current || !project) return;
    const link = connect(frame.current, {
      onReady: async () => {
        setReady(true);
        // what shows beside the models, as the ticks of the ribbon stand
        link.run("set_display", { ...display, theme }).catch(() => {});
        const first = project.models.filter((m) => shown.includes(m.id));
        if (first.length === 0) return;
        setBusy(true);
        setNote(null);
        try {
          await link.run("open_urls", { urls: first.map((m) => versionShown(m).file) });
          loaded.current = first.map((m) => m.id);
          await settle(first.length);
          await Promise.all(first.filter((m) => m.placement).map((m, k) => link.run("place_model", { action: "set", model: loaded.current.indexOf(m.id), moved: m.placement.moved, turned: m.placement.turned }).catch(() => {})));
        } catch (e) {
          setNote(String(e.message ?? e));
        }
        setBusy(false);
        // the small models of the project are read ahead, switched off and at their places, all
        // in one go: switching one on then only shows it
        inTurn(async () => {
          const ahead = project.models.filter((m) => !loaded.current.includes(m.id) && megabytes(m) <= AHEAD_MB);
          if (ahead.length === 0 || viewer.current !== link) return;
          try {
            await link.run("open_urls", { urls: ahead.map((m) => versionShown(m).file), add: true, placed: ahead.map((m) => (m.placement ? { moved: m.placement.moved, turned: m.placement.turned } : null)), hidden: ahead.map(() => true) });
            loaded.current = [...loaded.current, ...ahead.map((m) => m.id)];
            await settle(loaded.current.length);
          } catch {
            // not read ahead: each is read when it is switched on
          }
        });
      },
      onSelection: setSelection,
    });
    viewer.current = link;
    return () => {
      link.close();
      viewer.current = null;
    };
  }, [projectId, restart]);

  // models switched on or off: added the first time, shown or hidden after that
  const setModels = (models, on) => {
    const ids = models.map((m) => m.id);
    setShown((now) => (on ? [...new Set([...now, ...ids])] : now.filter((id) => !ids.includes(id))));
    if (!ready) return Promise.resolve();
    return inTurn(() => switchModels(models, on));
  };
  // a model whose file was made anew (the construction aids, the equipment of the site): the
  // copy the viewer holds is switched off and the new file added in its place, switched on
  const made = useRef(0);
  const reloadModel = (path) =>
    inTurn(async () => {
      await new Promise((r) => setTimeout(r, 60));
      const m = (now.current.project?.models ?? []).find((x) => x.path === path);
      if (!m || !viewer.current) return;
      setBusy(true);
      try {
        const at = loaded.current.indexOf(m.id);
        if (at >= 0) {
          await run("set_model_visibility", { model: at, visible: false });
          loaded.current = loaded.current.map((id, k) => (k === at ? `stale-${(made.current += 1)}` : id));
        }
        const added = loaded.current.length > 0;
        const file = versionShown(m).file;
        await run("open_urls", { urls: [`${file}${file.includes("?") ? "&" : "?"}made=${Date.now()}`], add: added, ...(added ? { placed: [m.placement ? { moved: m.placement.moved, turned: m.placement.turned } : null] } : {}) });
        loaded.current = [...loaded.current, m.id];
        await settle(loaded.current.length, false);
        setShown((ids) => [...new Set([...ids, m.id])]);
        await refresh();
      } catch (e) {
        setNote(String(e.message ?? e));
      }
      setBusy(false);
    });
  const switchModels = async (models, on) => {
    setBusy(true);
    setNote(null);
    try {
      for (const m of models) {
        const at = loaded.current.indexOf(m.id);
        if (at >= 0) await run("set_model_visibility", { model: at, visible: on });
        else if (on) {
          // a model that is added comes with its place, so the scene is built once
          const added = loaded.current.length > 0;
          await run("open_urls", { urls: [versionShown(m).file], add: added, ...(added ? { placed: [m.placement ? { moved: m.placement.moved, turned: m.placement.turned } : null] } : {}) });
          loaded.current = [...loaded.current, m.id];
          // (the lists are read once, after the last of them)
          await settle(loaded.current.length, false);
          if (!added) await placeAll([m]);
        }
      }
      await refresh();
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    setBusy(false);
  };
  const pickVersion = (m, version) => {
    setVersionOf((v) => ({ ...v, [m.id]: version }));
    if (shown.includes(m.id)) setRestart((n) => n + 1);
  };

  // a model or a new version linked (a contributor's): the file stays in this session
  const link = (modelId, file) => {
    const url = URL.createObjectURL(file);
    const today = new Date().toISOString().slice(0, 10);
    setProjects((all) =>
      all.map((p) => {
        if (p.id !== projectId) return p;
        if (modelId) {
          return { ...p, models: p.models.map((m) => (m.id === modelId ? { ...m, versions: [{ version: nextLetter(m.versions), date: today, status: "Draft", file: url, note: file.name }, ...m.versions] } : m)) };
        }
        return { ...p, models: [...p.models, { id: `new-${Date.now()}`, name: file.name, discipline: "Linked in this session", versions: [{ version: "A", date: today, status: "Draft", file: url, note: file.name }], links: [] }] };
      }),
    );
    if (modelId && shown.includes(modelId)) {
      setVersionOf((v) => ({ ...v, [modelId]: undefined }));
      setRestart((n) => n + 1);
    }
  };

  // the groups of the project's models, made and filled here
  const editGroups = (change) => setGroups((all) => ({ ...all, [projectId]: change(all[projectId] ?? []) }));
  const addGroup = () => editGroups((list) => [...list, { id: `g${Date.now()}`, name: `Group ${list.length + 1}`, models: [] }]);
  const moveTo = (m, groupId) => editGroups((list) => list.map((g) => ({ ...g, models: g.id === groupId ? [...new Set([...g.models, m.id])] : g.models.filter((id) => id !== m.id) })));

  const properties = selection?.properties ? Object.entries(selection.properties).filter(([, value]) => !/^\s*[\[{]/.test(String(value))) : [];
  const count = selection?.elements?.length ?? 0;
  // the surface patterns of the project's materials go to the viewer once its models are in
  const surfacePatterns = useMemo(() => (project ? readSurfacePatterns(project.source) : {}), [project?.source]);
  const modelsIn = inViewer.map((m) => m.file).join("|");
  useEffect(() => {
    if (!ready || modelsIn === "") return setPatterned(null);
    const has = Object.keys(surfacePatterns).length > 0;
    Promise.resolve(run("surface_patterns", has ? { set: surfacePatterns, on: patterns } : { clear: true }))
      .then((answer) => setPatterned(has ? answer ?? null : null))
      .catch(() => setPatterned(null));
  }, [ready, modelsIn, surfacePatterns, patterns]);
  // what shows in the viewer: a floor plan, a section, a sheet, or the 3D model (no tool marks that)
  const onPlan = drawing.shown?.kind === "plan";
  // what a tag says: one of the label types of the viewer (the first without a choice)
  const [tagType, setTagType] = useState("");
  // (a viewer of before it said so tags what it can)
  const taggable = drawing.taggable !== false;
  const in2d = onPlan || drawing.shown?.kind === "section";
  const onSheet = drawing.shown?.kind === "sheet";
  const drawTool = (tool) =>
    Promise.resolve(run("drawings", { action: "tool", tool, ...(tool === "text" ? { text: noteText } : {}), ...(tool.startsWith("tag") && tagType ? { tag_type: tagType } : {}) }))
      .then((answer) => answer?.shown && setDrawing(answer))
      .catch((e) => setNote(String(e.message ?? e)));
  const remarkCount = useMemo(() => (project ? readIssues(project.source).filter((i) => i.status !== "Closed").length : 0), [project?.source]);
  // a CPT of a subsurface model: selected, its properties say it is one, and a click there
  // opens its graph; the graph closes with the selection
  // a layer of a CPT counts as its CPT: the test is read from the subsurface model's own file
  const picked = useMemo(() => cptOf(selection), [selection]);
  const layer = useMemo(() => (picked ? null : layerOf(selection)), [selection, picked]);
  const [ofLayer, setOfLayer] = useState(null);
  useEffect(() => {
    let live = true;
    setOfLayer(null);
    if (!layer || !project) return undefined;
    (async () => {
      const files = project.models.filter((m) => /[.]ifcx$/i.test(versionShown(m).file)).sort((a, b) => shown.includes(b.id) - shown.includes(a.id)).map((m) => versionShown(m).file);
      const from = String(selection?.properties?.SourceModel ?? "");
      const first = files.filter((f) => from && decodeURIComponent(f).includes(from));
      for (const file of [...first, ...files.filter((f) => !first.includes(f))]) {
        const found = await cptFromModel(file, layer.cptId);
        if (!live) return;
        if (found) return setOfLayer({ ...found, layer });
      }
    })();
    return () => {
      live = false;
    };
  }, [layer?.cptId, layer?.top, projectId]);
  const cpt = picked ?? ofLayer;
  // the graph comes with the selection and goes with it
  useEffect(() => {
    // a CPT shows its graph among its properties
    setPane((now) => (cpt || now === "cpt" ? "properties" : now));
    if (!cpt) setReport(null);
  }, [cpt?.id]);
  // a document of a model lies beside it: in the folder of the subsurface model shown
  const beside = (path) => {
    const model = project?.models.find((m) => shown.includes(m.id) && /[.]ifcx$/i.test(versionShown(m).file)) ?? project?.models.find((m) => /[.]ifcx$/i.test(versionShown(m).file));
    const file = model ? versionShown(model).file : "/";
    return file.slice(0, file.lastIndexOf("/") + 1) + encodeURIComponent(path);
  };
  // what Open Pile Plan Studio reads, made from the project and handed over as a file
  const pilePlanFile = async (what) => {
    setNote(null);
    try {
      const files = (project?.models ?? []).filter((m) => shown.includes(m.id) && /[.]ifcx$/i.test(m.path)).map((m) => versionShown(m).file);
      const made = what === "load points" ? await loadPoints(run) : (await subsurface(files))[what === "CPTs" ? "cpts" : "advice"];
      if (made.count === 0) return setNote(what === "load points" ? "No piles with a design load in the view: switch on the model of the piles." : `No ${what} in the subsurface models in the view: switch on the subsurface model.`);
      download(`${project.number || project.id} ${what}.csv`, made.text);
    } catch (e) {
      setNote(String(e.message ?? e));
    }
  };
  const ownViews = views[projectId] ?? [];
  // the filters of the view: the kinds of work and the parties that are switched off
  const [filters, setFilters] = useState(NO_FILTERS);
  const saveView = async () => {
    const state = await run("get_state").catch(() => null);
    if (!state?.camera) return;
    setViews((all) => ({ ...all, [projectId]: [...ownViews, { name: `View ${ownViews.length + 1}`, eye: state.camera.eye, target: state.camera.target, by: user.name, filters }] }));
  };
  const modelOfLayer = (index) => {
    const entry = inViewer.find((m) => index >= m.first_layer && index < m.first_layer + m.layers);
    const id = entry ? loaded.current[entry.index] : null;
    return project?.models.find((m) => m.id === id)?.name ?? entry?.file ?? "";
  };
  const layerGroups = useMemo(() => {
    const byModel = new Map();
    for (const layer of layers) {
      const key = modelOfLayer(layer.index);
      if (!byModel.has(key)) byModel.set(key, []);
      byModel.get(key).push(layer);
    }
    return [...byModel.entries()];
  }, [layers, inViewer, project]);
  // the layers of the models that are switched on (a model read ahead has none to show yet)
  const layersShown = useMemo(() => layerGroups.filter(([, list]) => inViewer.find((m) => list[0].index >= m.first_layer && list[0].index < m.first_layer + m.layers)?.visible !== false), [layerGroups, inViewer]);
  const toggleLayer = async (layer) => {
    await run("set_layer_visibility", { layers: [layer.index], visible: !layer.visible }).catch(() => {});
    refresh();
  };

  // one model: a line with a tick, its name, the version shown (and how many there are) and the
  // status; a click on the name opens its party, its group and its versions
  const modelLine = (m) => {
    if (!hit(m.name)) return null;
    const v = versionShown(m);
    const many = m.versions.length > 1;
    return (
      <li key={m.id} className={open === m.id ? "model open" : "model"}>
        <div className="model-row">
          <input type="checkbox" checked={shown.includes(m.id)} disabled={busy} onChange={() => setModels([m], !shown.includes(m.id))} aria-label={`Show ${m.name}`} />
          <button className="model-name" onClick={() => setOpen(open === m.id ? null : m.id)} title={`${m.name} · ${partyOf(m)} · ${m.discipline}`}>
            {shortName(m.name)}
          </button>
          <span className={many ? "version-chip many" : "version-chip"} title={many ? `Version ${v.version} of ${m.versions.length}` : `Version ${v.version}`}>
            {v.version}
            {many ? `/${m.versions.length}` : ""}
          </span>
          <Dot status={v.status} />
        </div>
        {open === m.id && (
          <div className="model-body">
            <div className="model-facts">
              {m.discipline}
              {v.date ? ` · ${v.date}` : ""}
            </div>
            <label className="field">
              <span>Party</span>
              <select value={partyOf(m)} disabled={!contributes} onChange={(e) => setParties((all) => ({ ...all, [`${projectId}/${m.id}`]: e.target.value }))}>
                {PARTIES.map((p) => (
                  <option key={p}>{p}</option>
                ))}
              </select>
            </label>
            <label className="field">
              <span>Group</span>
              <select value={groupOf(m)} disabled={!contributes} onChange={(e) => moveTo(m, e.target.value)}>
                <option value="">No group</option>
                {projectGroups.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.name}
                  </option>
                ))}
              </select>
            </label>
            <label className="see-through" title="Draws this model see-through, so that what lies in or under it shows: the piles and CPTs in the ground of a foundation advice, a subsurface under a building">
              <span>See-through</span>
              <input
                type="range"
                min="0.1"
                max="1"
                step="0.05"
                disabled={!shown.includes(m.id) || busy}
                value={opacity[m.id] ?? 1}
                onChange={(e) => {
                  const value = Number(e.target.value);
                  setOpacity((o) => ({ ...o, [m.id]: value }));
                  const at = loaded.current.indexOf(m.id);
                  if (at >= 0) run("model_opacity", { model: at, opacity: value }).catch(() => {});
                }}
                aria-label={`How see-through ${m.name} is`}
              />
              <span className="n">{Math.round((opacity[m.id] ?? 1) * 100)}%</span>
            </label>
            {/[.]ifcx$/i.test(m.path) && (
              <label className="see-through" title="Draws only the ground of this subsurface model see-through: its CPTs with their soil layers and its piles stay solid">
                <span>Ground only</span>
                <input
                  type="range"
                  min="0.05"
                  max="1"
                  step="0.05"
                  disabled={!shown.includes(m.id) || busy}
                  value={opacity[`ground:${m.id}`] ?? 1}
                  onChange={(e) => {
                    const value = Number(e.target.value);
                    setOpacity((o) => ({ ...o, [`ground:${m.id}`]: value }));
                    const at = loaded.current.indexOf(m.id);
                    if (at >= 0) run("model_opacity", { model: at, opacity: value, layer: "/ ifcgeo" }).catch(() => {});
                  }}
                  aria-label={`How see-through the ground of ${m.name} is`}
                />
                <span className="n">{Math.round((opacity[`ground:${m.id}`] ?? 1) * 100)}%</span>
              </label>
            )}
            <h3>Versions ({m.versions.length})</h3>
            <ul className="versions">
              {m.versions.map((x) => (
                <li key={x.version}>
                  <button className={x.version === v.version ? "version on" : "version"} onClick={() => pickVersion(m, x.version)}>
                    <span className="letter">{x.version}</span>
                    <span className="what">
                      {x.date} {x.note}
                    </span>
                    <Status value={x.status} />
                  </button>
                </li>
              ))}
            </ul>
            <h3>Place</h3>
            <div className="place" title="Where the model stands in the project: moved in metres and turned in degrees (anticlockwise from above, about its zero point). A model without a place of its own stands as its file has it.">
              {[["x", "X"], ["y", "Y"], ["z", "Z"], ["turned", "Turn"]].map(([key, label]) => (
                <label key={key}>
                  <span>{label}</span>
                  <input value={typed(m)[key]} disabled={!contributes} onChange={(e) => setPlaces((all) => ({ ...all, [m.id]: { ...typed(m), [key]: e.target.value } }))} aria-label={`${label} of ${m.name}`} />
                </label>
              ))}
            </div>
            {contributes && (
              <div className="place-actions">
                <button disabled={!placementOf(m) || !shown.includes(m.id) || busy} onClick={() => place(m, placementOf(m))} title="Shows the model at this place, without saving it">
                  Show here
                </button>
                <button
                  disabled={!placementOf(m)}
                  onClick={async () => {
                    const placement = placementOf(m);
                    await place(m, placement);
                    await keep(withPlacement(project.source, m.path, placement));
                    setPlaces((all) => ({ ...all, [m.id]: undefined }));
                  }}
                  title="Keeps this place in the project file"
                >
                  Save place
                </button>
              </div>
            )}
            {contributes && (
              <label className="upload">
                Link new version…
                <input type="file" accept={FILES} onChange={(e) => e.target.files[0] && link(m.id, e.target.files[0])} />
              </label>
            )}
          </div>
        )}
      </li>
    );
  };
  const grouped = new Set(projectGroups.flatMap((g) => g.models));
  const loose = project?.models.filter((m) => !grouped.has(m.id)) ?? [];

  // the tabs of the extensions this project uses
  const extensionTabs = extensions.filter((e) => project?.extensions.includes(e.id)).flatMap((e) => (e.tabs ?? []).map((t) => ({ ...t, page: `ext:${e.id}:${t.id}` })));
  const extensionTab = extensionTabs.find((t) => t.page === page);
  // the panes of the extensions: tabs of the right pane, beside the model
  const extensionPanes = extensions.filter((e) => project?.extensions.includes(e.id)).flatMap((e) => (e.panes ?? []).map((p) => ({ ...p, pane: `ext:${e.id}:${p.id}` })));
  // the options are a button of the first tab, not a tab of their own
  const optionsTab = extensionTabs.find((t) => t.page.startsWith("ext:options:"));
  // a second tool beside the model (a report, a CPT): the page is split in two, ribbon and all
  const split = Boolean(pdf && project) || (Boolean(report) && page === "model");
  const git = project?.git ?? { enabled: false, current: "main", branches: [] };
  const setGit = (patch) => keep(withPlatform(project.source, { git: { ...git, ...patch } }));

  return (
    <>
      <div className="titlebar">
        <div className="titlebar-left">
          <span className="titlebar-icon">
            <Icon id="project.folder" />
          </span>
          <span className="titlebar-app">Open BIM Platform</span>
        </div>
        <div className="titlebar-title">{project ? `${project.number} · ${project.name}` : ""}</div>
        <div className="titlebar-right">
          <label className="who" title="Theme">
            <select value={theme} onChange={(e) => setTheme(e.target.value)} aria-label="Theme">
              {THEMES.map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          <label className="who" title={`${ROLES.find((r) => r.id === role)?.name}: the user of this proof`}>
            <select value={user?.id} onChange={(e) => setUserId(e.target.value)} aria-label="User (proof)">
              {users.map((u) => (
                <option key={u.id} value={u.id}>
                  {u.name}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>
      <div className="workspace" ref={workspace}>
      <div className="tool-a" style={split ? { flex: `0 0 ${splitAt}%` } : undefined}>
      <Ribbon tab={page === "checking" ? "procedures" : page} onTab={setPage} tabs={[{ id: "model", name: "Model" }, { id: "project", name: "Project" }, { id: "schedules", name: "Schedules" }, { id: "procedures", name: "Procedures and checks" }, { id: "ifcx", name: "IFCX" }, ...extensionTabs.filter((t) => t !== optionsTab).map((t) => ({ id: t.page, name: t.name })), ...(atLeast(role, "beheerder") ? [{ id: "extensions", name: "Extensions" }, { id: "admin", name: "Admin" }] : [])]}>
        {page === "model" && (
          <>
            <Group name="Camera">
              <Large icon="view.fit" label="Fit" disabled={!ready} onClick={() => run("zoom_to", { target: "model" })} />
              <Column>
                <Small icon="view.isometric" label="3D" disabled={!ready} onClick={() => run("set_view", { preset: "iso" })} />
                <Small icon="view.top" label="Top" disabled={!ready} onClick={() => run("set_view", { preset: "top" })} />
                <Small icon="view.front" label="Front" disabled={!ready} onClick={() => run("set_view", { preset: "front" })} />
              </Column>
              <Large icon="view.fit-selection" label="To selection" disabled={!ready || count === 0} onClick={() => run("zoom_to", { target: "selection" })} />
            </Group>
            <Group name="Show">
              <Large
                icon="object.hide"
                label="Layers"
                title="What shows in the view, in the pane on the right: the remarks, the grids and their dimensions, the levels, and the layers of all models or of each"
                disabled={!ready}
                onClick={() => {
                  setPane("layers");
                  refresh();
                }}
              />
            </Group>
            <Group name="Selection">
              <Column>
                <Small icon="object.hide" label="Hide" disabled={!ready || count === 0} onClick={() => run("hide_elements")} />
                <Small icon="panel.element-visibility" label="Isolate" title="Draws everything but the selection faint, so it stands out while the rest stays in sight" disabled={!ready || count === 0} onClick={() => run("color_elements", { ghost: {} }).catch((e) => setNote(String(e.message ?? e)))} />
                <Small
                  icon="object.show"
                  label="Show all"
                  title="Shows what was hidden, and draws everything solid again"
                  disabled={!ready}
                  onClick={() => {
                    run("show_all_elements");
                    run("color_elements", { reset: true }).catch(() => {});
                  }}
                />
              </Column>
              <Large
                icon="section.box"
                label="Box around"
                title="Cuts the model with a section box around the selection"
                disabled={!ready || count === 0}
                onClick={() => {
                  run("section_box", { enabled: true, fit: "selection" });
                  setBoxed(true);
                }}
              />
            </Group>
            <Group name="Section">
              <Large
                icon="section.box"
                label="Section box"
                on={boxed}
                disabled={!ready}
                onClick={() => {
                  run("section_box", boxed ? { enabled: false } : { enabled: true, fit: count > 0 ? "selection" : "model" });
                  setBoxed(!boxed);
                }}
              />
            </Group>
            <Group name="Views">
              <Large icon="view.saved" label="Save view" disabled={!ready} onClick={saveView} />
            </Group>
            <Group name="Annotate">
              {[["dimension", "draw.dimension", "Dimension", "Two clicks in a 2D view or on a sheet put a dimension between them", in2d || onSheet], ["tag", "panel.tags", "Tag", "A click on an element of a floor plan puts its tag by it", onPlan && taggable], ["tag_all", "panel.tags", "Tag all", "A click on an element of a floor plan tags every element of its kind in the view", onPlan && taggable], ["text", "draw.text", "Text", "A click in a 2D view or on a sheet writes the text typed under 2D views and sheets", in2d || onSheet], ["coordinate", "draw.coordinate", "Coordinate", "A click on a floor plan writes the x and y of that point in the model", onPlan], ["level", "resource.level", "Level mark", "A click in a section writes the height there", in2d && !onPlan]].map(([tool, icon, label, hint, fits]) => (
                <Small key={tool} icon={icon} label={drawing.tool === tool ? `${label} ✓` : label} title={fits ? hint : onPlan && tool.startsWith("tag") ? "Nothing to tag: no model is shown." : `${hint}. Open such a view first, under 2D views and sheets: the 3D model takes no ${label.toLowerCase()}.`} disabled={!ready || !contributes || !fits} onClick={() => drawTool(drawing.tool === tool ? "none" : tool)} />
              ))}
            </Group>
            <Group name="Tools">
              {project?.extensions.includes("planning4d") && <Large icon="resource.level" label="Planner" title="Opens Open Planner Studio beside the model, on the planning of the 4D planning (an empty one without). What it saves goes into the project, and its tasks are those of the 4D planning at once." disabled={!project} onClick={() => openPlanner(planningUrl())} />}
              <Large icon="pile.columns" label="Pile plan" title="Opens Open Pile Plan Studio beside the model, with the load points, CPTs and foundation advice of this project to read into it" disabled={!project} onClick={() => setReport({ label: "Open Pile Plan Studio", url: PILE_PLAN_STUDIO, tool: "pileplan" })} />
            </Group>
            {optionsTab && (
              <Group name="Project">
                <Large icon="ui.settings" label="Options" title="The options of the project: what can be chosen per build number" onClick={() => setPage(optionsTab.page)} />
              </Group>
            )}
          </>
        )}
        {(page === "procedures" || page === "checking") && (
          <Group name="Show">
            <Large icon="validation.workspace" label="Procedures" title="The procedures and work packages of the project" on={page === "procedures"} onClick={() => setPage("procedures")} />
            <Large icon="ifc.compare-files" label="Checks" title="The checks of the models: clashes and rules" on={page === "checking"} onClick={() => setPage("checking")} />
          </Group>
        )}
        {page === "checking" && (
          <Group name="Checking">
            <Large icon="ifc.validate" label="Check now" title="The checking service is not connected yet" disabled onClick={() => {}} />
          </Group>
        )}
        {page === "admin" && (
          <Group name="Users">
            <Large icon="team.add" label="Add user" onClick={() => setUsers((all) => [...all, { id: `u${Date.now()}`, name: "New user", role: "kijker" }])} />
          </Group>
        )}
      </Ribbon>

      <div className="content">
        <aside className={dragging ? "left-panel platform-left no-transition" : "left-panel platform-left"} style={{ width: leftWidth }}>
          <div className="left-panel-toolbar">
            <span className="left-panel-title">Project</span>
          </div>
          <div className="left-panel-body">
            {failed && <p className="error">The projects could not be loaded: {failed}</p>}
            <div className="pane-search">
              <input type="search" value={search} placeholder="Search models, views, drawings, documents" onChange={(e) => setSearch(e.target.value)} aria-label="Search in the project" />
              {search && (
                <button onClick={() => setSearch("")} title="Clear the search">
                  ×
                </button>
              )}
            </div>
            <label className="project-pick">
              <select value={projectId ?? ""} onChange={(e) => pickProject(projects.find((p) => p.id === e.target.value))} aria-label="Project">
                {(projects ?? []).map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.number ? `${p.number} · ` : ""}
                    {p.name}
                  </option>
                ))}
              </select>
              {project && (
                <span className="project-file" title="The project file: an IFCX file that records the linked models and the other files">
                  {project.file.split("/").pop()}
                </span>
              )}
            </label>
            {project && (git.enabled || atLeast(role, "beheerder")) && (
              <div className="git">
                <label className="git-on" title="An IFC-Git project keeps its models in branches: an option or a variant is a branch of the project">
                  <input type="checkbox" checked={git.enabled} disabled={!atLeast(role, "beheerder")} onChange={(e) => setGit({ enabled: e.target.checked, current: git.current || "main", branches: git.branches.length ? git.branches : [{ name: "main", from: "", note: "" }] })} />
                  <span>IFC-Git project</span>
                </label>
                {git.enabled && (
                  <>
                    <label className="field">
                      <span>Branch</span>
                      <select value={git.current} onChange={(e) => setGit({ current: e.target.value })} aria-label="Branch">
                        {git.branches.map((b) => (
                          <option key={b.name} value={b.name}>
                            {b.name}
                            {b.from ? ` (from ${b.from})` : ""}
                          </option>
                        ))}
                      </select>
                    </label>
                    {contributes && (
                      <div className="git-new">
                        <input value={newBranch} placeholder="New branch" onChange={(e) => setNewBranch(e.target.value)} aria-label="Name of the new branch" />
                        <button
                          disabled={!/^[A-Za-z0-9][A-Za-z0-9._/-]*$/.test(newBranch) || git.branches.some((b) => b.name === newBranch)}
                          onClick={() => {
                            setGit({ branches: [...git.branches, { name: newBranch, from: git.current, note: "" }], current: newBranch });
                            setNewBranch("");
                          }}
                          title={`Makes a branch from ${git.current}`}
                        >
                          + Branch
                        </button>
                        {(() => {
                          // a branch goes when nothing hangs on it: no branch made from it, no option that names it
                          const children = git.branches.filter((b) => b.from === git.current).map((b) => b.name);
                          const options = readOptions(project.source).types.flatMap((ty) => ty.options.filter((o) => o.branch === git.current).map((o) => o.name));
                          const why = git.current === "main" ? "The branch main stays" : children.length ? `${children.join(", ")} was made from this branch` : options.length ? `The option ${options.join(", ")} names this branch` : "";
                          return (
                            <button disabled={why !== ""} title={why || `Removes the branch ${git.current}; ${git.branches.find((b) => b.name === git.current)?.from || "main"} shows again`} onClick={() => setGit({ branches: git.branches.filter((b) => b.name !== git.current), current: git.branches.find((b) => b.name === git.current)?.from || "main" })}>
                              Remove
                            </button>
                          );
                        })()}
                      </div>
                    )}
                  </>
                )}
              </div>
            )}

            {project && (
              <>
                <div className="left-panel-toolbar">
                  {title("models", "Models")}
                  {contributes && (
                    <button className="bar-action" onClick={addGroup} title="Make a group to put models under">
                      + Group
                    </button>
                  )}
                </div>
                <ul className={sections.models ? "models folded" : "models"}>
                  {projectGroups.map((g) => {
                    const members = project.models.filter((m) => g.models.includes(m.id));
                    if (search.trim() !== "" && !members.some((m) => hit(m.name))) return null;
                    const on = members.filter((m) => shown.includes(m.id)).length;
                    return (
                      <li key={g.id} className="group">
                        <div className="group-row">
                          <button className={folded[g.id] ? "fold" : "fold open"} onClick={() => setFolded((f) => ({ ...f, [g.id]: !f[g.id] }))} aria-label="Fold">
                            ▸
                          </button>
                          <input
                            type="checkbox"
                            checked={members.length > 0 && on === members.length}
                            ref={(el) => el && (el.indeterminate = on > 0 && on < members.length)}
                            disabled={busy || members.length === 0}
                            onChange={() => setModels(members, on !== members.length)}
                            aria-label={`Show ${g.name}`}
                          />
                          {contributes ? (
                            <input className="group-name" value={g.name} onChange={(e) => editGroups((list) => list.map((x) => (x.id === g.id ? { ...x, name: e.target.value } : x)))} aria-label="Group name" />
                          ) : (
                            <span className="group-name">{g.name}</span>
                          )}
                          <span className="n">{members.length}</span>
                          {contributes && (
                            <button className="x" title="Remove the group (its models stay)" onClick={() => editGroups((list) => list.filter((x) => x.id !== g.id))}>
                              ×
                            </button>
                          )}
                        </div>
                        {!folded[g.id] && <ul>{members.map(modelLine)}</ul>}
                      </li>
                    );
                  })}
                  {/* the models in no group, by whose they are: the architect's, the engineer's, a supplier's */}
                  {[...new Set(loose.map(partyOf))].sort((x, y) => (x === "Unknown") - (y === "Unknown") || x.localeCompare(y)).map((party) => {
                    // while searching: the models that are found, and no party without one
                    const list = loose.filter((m) => partyOf(m) === party && hit(m.name));
                    if (list.length === 0) return null;
                    const key = `models:${party}`;
                    return (
                      <React.Fragment key={key}>
                        <li className="model-party">
                          <button className="doc-party" onClick={() => fold(key)} aria-expanded={!sections[key]}>
                            <span className="fold-mark">{sections[key] ? "▸" : "▾"}</span>
                            {party === "Unknown" ? "Not sorted yet" : party} ({list.length})
                          </button>
                        </li>
                        {!sections[key] && list.map(modelLine)}
                      </React.Fragment>
                    );
                  })}
                </ul>
                {contributes && (
                  <label className="upload">
                    Link model…
                    <input type="file" accept={FILES} onChange={(e) => e.target.files[0] && link(null, e.target.files[0])} />
                  </label>
                )}

                <Views2d project={project} keep={keep} run={run} ready={ready && !busy} loaded={inViewer.length > 0} session={`${projectId}/${restart}/${inViewer.map((m) => m.file).join("|")}`} editable={contributes} drawing={drawing} setDrawing={setDrawing} text={noteText} setText={setNoteText} tagType={tagType} setTagType={(type) => { setTagType(type); if (drawing.tool?.startsWith("tag")) run("drawings", { action: "tool", tool: drawing.tool, tag_type: type })?.catch(() => {}); }} selection={selection} title={title("views2d", "2D views and sheets")} folded={Boolean(sections.views2d)} onNote={setNote} onSaid={said} onShow={() => setPage("model")} />
                <div className="left-panel-toolbar">
                  {title("views", "Views")}
                  <button className="bar-action" disabled={!ready} onClick={saveView} title="Keep how the view looks now">
                    + View
                  </button>
                </div>
                <ul className={sections.views ? "viewlist folded" : "viewlist"}>
                  {ownViews.map((v, k) => hit(v.name) && (
                    <li key={`own${k}`}>
                      <button
                        onClick={() => {
                          run("set_camera", { eye: v.eye, target: v.target });
                          setFilters(v.filters ?? NO_FILTERS);
                        }}
                        title={v.filters && v.filters.works.length + v.filters.parties.length + (v.filters.colour ? 1 : 0) > 0 ? `The camera with its filters: ${v.filters.works.length} kinds of work and ${v.filters.parties.length} parties switched off` : "The camera of this view, with everything shown"}
                      >
                        {v.name}
                      </button>
                      <span className="by">{v.filters && v.filters.works.length + v.filters.parties.length + (v.filters.colour ? 1 : 0) > 0 ? "filtered · " : ""}{v.by}</span>
                      <button className="x" title="Remove the view" onClick={() => setViews((all) => ({ ...all, [projectId]: ownViews.filter((_, i) => i !== k) }))}>
                        ×
                      </button>
                    </li>
                  ))}
                  {fileViews.map((v) => hit(v.name) && (
                    <li key={`file${v.index}`}>
                      <button onClick={() => run("apply_view", { view: v.index })}>{v.name}</button>
                      <span className="by">{v.kind}</span>
                    </li>
                  ))}
                </ul>

                {/* the reports of the project: opened from here, kept on their own sheet */}
                <div className="left-panel-toolbar">
                  {title("reports", `Reports (${project.reports.length})`)}
                  <button className="bar-action" onClick={() => setPage(page === "reports" ? "model" : "reports")} title="The sheet of the reports: add one, set what it is, link it">
                    {page === "reports" ? "Close" : "Manage"}
                  </button>
                </div>
                <ul className={sections.reports ? "links folded" : "links"}>
                  {project.reports.length === 0 && <li className="hint">No reports yet.</li>}
                  {project.reports.filter((r) => hit(r.title)).map((r) => (
                    <li key={r.id}>
                      <a
                        href="#"
                        onClick={(e) => {
                          e.preventDefault();
                          openReport(r);
                        }}
                        title={[r.kind, r.program, r.status, r.date].filter(Boolean).join(" · ")}
                      >
                        {r.title}
                      </a>
                      {(r.elements ?? []).length > 0 && (
                        <button className="in-pdf" onClick={() => showElements(r)} title="Shows the elements of the models this report is about">
                          3D
                        </button>
                      )}
                    </li>
                  ))}
                </ul>
                <BcfReports project={project} run={run} ready={ready && !busy} title={title("bcf", "BCF reports")} folded={sections.bcf} filter={hit} onNote={setNote} onSaid={said} onShow={() => setPage("model")} />
                <Drawings project={project} run={run} ready={ready && !busy} session={`${projectId}/${restart}`} editable={contributes} keep={keep} onNote={setNote} onSaid={said} filter={hit} title={title("drawings", "Drawings in 3D")} folded={Boolean(sections.drawings)} onPdf={setPdf} onBox={setBoxed} />
                {project.links?.length > 0 && (
                  <>
                    <div className="left-panel-toolbar">
                      {title("documents", "Documents")}
                    </div>
                    {/* the documents by whose they are: a part per party, each folding on its own */}
                    {!sections.documents &&
                      [...DOCUMENT_PARTIES, ""].map((party) => {
                        const list = project.links.filter((l) => hit(l.label) && (DOCUMENT_PARTIES.includes(l.party) ? l.party : "") === party);
                        if (list.length === 0) return null;
                        const key = `documents:${party || "unsorted"}`;
                        return (
                          <React.Fragment key={key}>
                            <button className="doc-party" onClick={() => fold(key)} aria-expanded={!sections[key]}>
                              <span className="fold-mark">{sections[key] ? "▸" : "▾"}</span>
                              {party === "Other" ? "Other documents" : party || "Not sorted yet"} ({list.length})
                            </button>
                            <ul className={sections[key] ? "links folded" : "links"}>
                              {list.map((l) => (
                                <li key={l.url}>
                                  <a href={l.url} target="_blank" rel="noreferrer" title={l.label}>
                                    {l.label}
                                  </a>
                                  {l.versions.length > 1 && (
                                    <select className="doc-rev" value="" onChange={(e) => e.target.value && (opensInPdfStudio(e.target.value) ? setPdf({ url: e.target.value, label: `${l.label} · ${e.target.selectedOptions[0].dataset.date}` }) : window.open(e.target.value, "_blank", "noopener"))} aria-label={`Versions of ${l.label}`} title="The versions of this document, by the day they were sent or came in">
                                      <option value="">{l.versions.length} versions</option>
                                      {[...l.versions].reverse().map((v, k) => (
                                        <option key={`${v.url}|${k}`} value={v.url} data-date={v.date}>
                                          {v.date}{v.sending ? ` · ${v.sending.replace(/^\d+ \d\d-\d\d-\d{4} ?/, "")}` : ""}
                                        </option>
                                      ))}
                                    </select>
                                  )}
                                  {l.revisions.length > 0 && (
                                    <select className="doc-rev" value="" onChange={(e) => e.target.value && setPdf({ url: e.target.value, label: `${l.label}${e.target.selectedOptions[0].dataset.rev ? ` · rev ${e.target.selectedOptions[0].dataset.rev}` : ""}` })} aria-label={`Revisions of ${l.label}`} title="The revisions of this document: the document with the remarks put on it, each kept beside the one before">
                                      <option value="">rev {l.revisions.at(-1).rev}</option>
                                      <option value={l.url}>As it came</option>
                                      {l.revisions.map((r) => (
                                        <option key={r.path} value={r.url} data-rev={r.rev}>
                                          rev {r.rev} · {r.date}{r.by ? ` · ${r.by}` : ""}
                                        </option>
                                      ))}
                                    </select>
                                  )}
                                  {opensInPdfStudio(l.url) && (
                                    <button className="in-pdf" onClick={() => setPdf(l.revisions.length ? { url: l.revisions.at(-1).url, label: `${l.label} · rev ${l.revisions.at(-1).rev}` } : { url: l.url, label: l.label })} title="Open this PDF in Open PDF Studio: measure and put remarks on it. Saving keeps it as the next revision; the file as it came stays">
                                      PDF Studio
                                    </button>
                                  )}
                                  {contributes && (
                                    <select className="doc-move" value={party} onChange={(e) => keep(withDocumentParty(project.source, l.path, e.target.value))} aria-label={`Whose ${l.label} is`} title="Whose this document is">
                                      <option value="">–</option>
                                      {DOCUMENT_PARTIES.map((p) => (
                                        <option key={p}>{p}</option>
                                      ))}
                                    </select>
                                  )}
                                </li>
                              ))}
                            </ul>
                          </React.Fragment>
                        );
                      })}
                    <ul className="links folded">
                      {project.links.map((l) => (
                        <li key={l.url}>
                          <a href={l.url} target="_blank" rel="noreferrer">
                            {l.label}
                          </a>
                          {opensInPdfStudio(l.url) && (
                            <button className="in-pdf" onClick={() => setPdf({ url: l.url, label: l.label })} title="Open this PDF in Open PDF Studio: measure, mark up and save">
                              PDF Studio
                            </button>
                          )}
                        </li>
                      ))}
                    </ul>
                  </>
                )}
              </>
            )}
          </div>
        </aside>

        <div className={dragging ? "pane-resize on" : "pane-resize"} onMouseDown={dragLeft} onDoubleClick={() => setLeftWidth(280)} title="Drag to make the project pane wider or narrower; double click for its own width" role="separator" aria-orientation="vertical" />
        {/* while the edge is dragged the frames must not take the pointer */}
        {dragging && <div className="drag-shield" />}
        {/* the viewer stays in the page under the other tabs, so it keeps what it shows */}
        <main className="main-view view" hidden={page !== "model"}>
          {project ? <iframe ref={frame} key={`${projectId}/${restart}`} src={VIEWER} title="Model" allow="fullscreen" /> : <div className="empty">Choose a project</div>}
          {note && (
            <div className={note.info ? "note info" : "note"} onClick={() => setNote(null)} title="Click to close">
              {note.info ?? note}
            </div>
          )}
        </main>

        {page === "model" && (
          <aside className={`right-panel platform-right${pane === "properties" && cpt ? " wide" : ""}`}>
            <nav className="tabs">
              <button className={pane === "properties" ? "on" : ""} onClick={() => setPane("properties")}>
                Properties
              </button>
              <button
                className={pane === "layers" ? "on" : ""}
                onClick={() => {
                  setPane("layers");
                  refresh();
                }}
              >
                Layers
              </button>
              <button className={pane === "filters" ? "on" : ""} onClick={() => setPane("filters")} title="What of the models shows: by kind of work and by party, and the colours of a value">
                Filters{filters.works.length + filters.parties.length + (filters.colour ? 1 : 0) > 0 ? " •" : ""}
              </button>
              <button className={pane === "remarks" ? "on" : ""} onClick={() => setPane("remarks")} title="What was written on the drawings and at places in the model, with the replies">
                Remarks{remarkCount > 0 ? ` (${remarkCount})` : ""}
              </button>
              {extensionPanes.map((p) => (
                <button key={p.pane} className={pane === p.pane ? "on" : ""} onClick={() => setPane(p.pane)}>
                  {p.name}
                </button>
              ))}
              {analysis && (
                <button className={pane === "analysis" ? "on" : ""} onClick={() => setPane("analysis")}>
                  Analysis
                </button>
              )}
              {toCalc.length > 0 && (
                <button className={pane === "calc" ? "on" : ""} onClick={() => setPane("calc")}>
                  To calculate ({toCalc.length})
                </button>
              )}
            </nav>
            {/* the filters stay in the page under the other tabs, so they keep what they show */}
            <ul className="viewlist filters" hidden={pane !== "filters"}>
              <WorkViews run={run} ready={ready && !busy} shown={inViewer.map((m) => m.file).join("|")} hit={hit} off={filters} setOff={setFilters} parties={Object.fromEntries((project?.models ?? []).filter((m) => shown.includes(m.id)).map((m) => [decodeURIComponent(versionShown(m).file.split("/").pop()), partyOf(m)]))} />
            </ul>
            {/* the remarks stay in the page under the other tabs, so their pins stay in the 3D view */}
            {project && (
              <div hidden={pane !== "remarks"}>
                <Remarks project={project} editable={contributes} keep={keep} run={run} ready={ready && !busy} selection={selection} user={user?.name ?? ""} onPdf={setPdf} onNote={setNote} onSaid={said} pins={pins} setPins={setPins} />
              </div>
            )}
            {extensionPanes.map((p) => pane === p.pane && project && <React.Fragment key={p.pane}>{p.render({ project, editable: contributes, keep, run, ready: ready && !busy, selection, reloadModel })}</React.Fragment>)}
            {pane === "analysis" && analysis && <Analysis analysis={analysis} set={analyse} />}
            {pane === "calc" && (
              <div className="calc">
                {CALC_KINDS.map(([prefix, title, cls]) => {
                  const list = toCalc.filter((e) => calcKind(e.name) === prefix);
                  if (list.length === 0) return null;
                  return (
                    <section key={prefix}>
                      <h3>
                        <span className={`dot ${cls}`} /> {title} ({list.length})
                      </h3>
                      <ul>
                        {list.map((e) => {
                          const parts = e.name.split(" | ");
                          return (
                            <li key={e.id}>
                              <button
                                title={e.name}
                                className={selection?.elements?.includes(e.id) ? "on" : ""}
                                onClick={async () => {
                                  await run("select", { ids: [e.id] });
                                  run("zoom_to", { target: "selection" });
                                }}
                              >
                                <span className="code">{parts[1]}</span>
                                <span className="what">{parts.slice(3).join(" · ")}</span>
                              </button>
                            </li>
                          );
                        })}
                      </ul>
                    </section>
                  );
                })}
              </div>
            )}
            {pane === "properties" &&
              (count === 0 ? (
                <>
                  <p className="hint">Click an element in the model to see what it is.</p>
                  <CptList files={(project?.models ?? []).filter((m) => shown.includes(m.id) && /[.]ifcx$/i.test(m.path)).map((m) => versionShown(m).file)} run={run} ready={ready && !busy} />
                </>
              ) : (
                <>
                  <p className="picked">
                    {count === 1 ? "1 element selected" : `${count} elements selected`}
                    {selection.layer ? ` · ${selection.layer}` : ""}
                  </p>
                  {cpt && <Cpt cpt={cpt} onReport={(r) => setReport({ label: r.label, url: beside(r.path) })} onView={() => setReport({ label: `CPT ${cpt.name}`, cpt })} />}
                  {(reportsOfSelection.length > 0 || (contributes && project?.reports.length > 0 && selectedGlobalId)) && (
                    <div className="el-reports">
                      {reportsOfSelection.map((r) => (
                        <div key={r.id} className="el-report">
                          <button onClick={() => openReport(r)} title={[r.kind, r.program].filter(Boolean).join(" · ")}>
                            {r.title}
                          </button>
                          {contributes && (
                            <button className="x" onClick={() => unlinkReport(r.id, String(selectedGlobalId))} title="Take this element off the report">
                              ×
                            </button>
                          )}
                        </div>
                      ))}
                      {contributes && project.reports.some((r) => !reportsOfSelection.includes(r)) && (
                        <select value="" onChange={(e) => e.target.value && linkReport(e.target.value)} aria-label="Link a report or calculation to what is selected">
                          <option value="">Link a report or calculation…</option>
                          {project.reports.filter((r) => !reportsOfSelection.includes(r)).map((r) => (
                            <option key={r.id} value={r.id}>
                              {r.title}
                            </option>
                          ))}
                        </select>
                      )}
                    </div>
                  )}
                  <dl className="properties">
                    {properties.map(([key, value]) => (
                      <React.Fragment key={key}>
                        <dt>{key}</dt>
                        <dd>{value}</dd>
                      </React.Fragment>
                    ))}
                  </dl>
                </>
              ))}
            {pane === "layers" && (
              <Layers groups={layersShown} nameOf={shortName} inViewer={inViewer} run={run} refresh={refresh} ready={ready} display={display} show={show} patterns={patterns} setPatterns={setPatterns} patternCount={patterned?.patterned?.length ?? null} hasPatterns={Object.keys(surfacePatterns).length > 0} pins={pins} setPins={setPins} remarks={remarkCount} opacity={opacity} setOpacity={setOpacity} />
            )}
          </aside>
        )}

        {page === "project" && (
          <ProjectInfo
            project={project}
            editable={atLeast(role, "beheerder")}
            onSaved={(file) => setProjects((all) => all.map((p) => (p.id === project.id ? readProject(JSON.stringify(file), p.file) : p)))}
          />
        )}
        {extensionTab && project && extensionTab.render({ project, editable: contributes, keep, run, role, openPlanner, reloadModel })}
        {page === "extensions" && <Extensions project={project} extensions={extensions} editable={atLeast(role, "beheerder")} onInstall={(id, on) => keep(withPlatform(project.source, { extensions: on ? [...new Set([...project.extensions, id])] : project.extensions.filter((x) => x !== id) }))} />}
        {page === "reports" && project && <Reports project={project} editable={contributes} keep={keep} onPdf={setPdf} onShow={showElements} />}
        {page === "procedures" && project && <Procedures project={project} editable={contributes} keep={keep} />}
        {page === "ifcx" && <Ifcx project={project} />}
        {project && <Schedules active={page === "schedules"} project={project} editable={contributes} keep={keep} run={run} ready={ready && !busy} shownModels={inViewer.filter((m) => m.visible !== false).map((m) => m.file).join("|")} onShow={() => setPage("model")} />}
        {page === "checking" && <Checking project={project} role={role} checks={checks} setChecks={setChecks} partyOf={partyOf} run={run} ready={ready && !busy} keep={keep} onShow={() => setPage("model")} />}
        {page === "admin" && <Admin users={users} setUsers={setUsers} current={user} />}
      </div>

      </div>
      {split && (
        <>
          <div className={dragging ? "pane-resize tool-split on" : "pane-resize tool-split"} onMouseDown={dragSplit} onDoubleClick={() => setSplitAt(50)} title="Drag to give the model or the other tool more of the page; double click for half each" role="separator" aria-orientation="vertical" />
          <div className="tool-b">
            {pdf && project ? (
              <PdfStudio file={pdf} files={project.links} editable={contributes} by={user.name} onRevision={(path, revision) => keep(withDocumentRevision(project.source, path, revision))} onClose={() => setPdf(null)} onNote={setNote} onSaid={said} />
            ) : (
            <>
            <Ribbon tab="tool" onTab={() => {}} tabs={[{ id: "tool", name: report.label }]}>
              <Group name="Document">
                {report.url && <Large icon="file.open" label="Open in a tab" onClick={() => window.open(report.url, "_blank", "noopener")} />}
                <Large icon="ui.close" label="Close" title="Closes this tool; the model takes the whole page again" onClick={() => setReport(null)} />
              </Group>
              {report.tool === "pileplan" && (
                <Group name="From this project">
                  <Column>
                    <Small icon="file.import" label="Load points" title="The piles in the view with their design load, as the CSV Open Pile Plan Studio reads (ID, X, Y, FEd)" disabled={!ready} onClick={() => pilePlanFile("load points")} />
                    <Small icon="file.import" label="CPTs" title="The CPTs of the subsurface models in the view, at their place in the model (ID, X, Y)" disabled={!project} onClick={() => pilePlanFile("CPTs")} />
                    <Small icon="file.import" label="Foundation advice" title="The pile calculations of the subsurface models in the view (CPT, toe level, pile size, Rc;net;d)" disabled={!project} onClick={() => pilePlanFile("foundation advice")} />
                  </Column>
                </Group>
              )}
            </Ribbon>
            <div className="tool-body">{report.cpt ? <CptViewer cpt={report.cpt} /> : <iframe key={report.key ?? report.url} src={report.url} title={report.label} allow="clipboard-read; clipboard-write; fullscreen" />}</div>
            </>
            )}
          </div>
        </>
      )}
      {dragging && <div className="drag-shield" />}
      </div>

      <div className="status-bar">
        <div className="status-bar-left">
          <div className="status-item">
            <span className="status-item-label">{note && !note.info ? "Error" : busy ? "Loading…" : ready ? "Ready" : "The viewer starts…"}</span>
          </div>
          <div className="status-separator" />
          <div className="status-item">
            <span className="status-item-label">Models shown:</span>
            <span className="status-item-value">{shown.length}</span>
          </div>
          <div className="status-separator" />
          <div className="status-item">
            <span className="status-item-label">Selected:</span>
            <span className="status-item-value">{count}</span>
          </div>
        </div>
        <div className="status-bar-right">
          <div className="status-item">
            <span className="status-item-label">View only</span>
          </div>
        </div>
      </div>
    </>
  );
}
