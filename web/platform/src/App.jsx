import { Branch, Documents, TreeHeader, TreeIcon, useProjectTree } from "./ProjectTree.jsx";
import React, { useEffect, useMemo, useReducer, useRef, useState } from "react";
import { VIEWER, connect, openLink, linkIndices, showLink, shownLinks, listLayers, groupLayers } from "./viewer.js";
import LayerVisibility from "./LayerVisibility.jsx";
import { initiallyShown, projectOf, readProjects, revisionLetter, withDocument, withDocumentRevision, withKnownFile, withModel, withModelVersion, withPlacement, withPlatform, withReports, withSession, withVersionStatus } from "./project.js";
import { projectKeeper } from "./keeper.js";
import { conflictText } from "./merge.js";
import { newHistory } from "./history.js";
import { activeDraft, unsavedDrafts, useDrafts } from "./useDraft.jsx";
import { peopleOf, serverOf } from "./server.js";
import { werkplek } from "./werkplek.js";
import Compare from "./Compare.jsx";
import { apart, sideBySide } from "./compare.js";
import Note from "./Note.jsx";
import PaneEdge from "./PaneEdge.jsx";
import { BUILT_IN, readBuiltIn, readOwn } from "./extensions.jsx";
import { Safe, Wait, later, readAhead } from "./Later.jsx";
import { useSupercloud } from "./Supercloud.jsx";
import Drawings from "./Drawings.jsx";
import BcfReports from "./Bcf.jsx";
import Remarks from "./Remarks.jsx";
import { PLANNER_STUDIO, PLANNING_FILE, plannerCsv, plannerStorage } from "./planner.js";
import Views2d, { NO_DRAWING } from "./Views2d.jsx";
import { readIssues } from "./remarks.js";
import ModelProperties from "./ModelProperties.jsx";
import { withModelGit, readSurfacePatterns } from "./project.js";
import { useStored, ROLES, PARTIES, DEFAULT_USERS, DEFAULT_CHECKS, STATUS, statusName, atLeast } from "./store.js";
import WorkViews, { NO_FILTERS } from "./WorkViews.jsx";
import { PILE_PLAN_STUDIO, loadPoints, subsurface } from "./PilePlan.js";
import { download, freeName, opensInPdfStudio, pickedFile, putFile } from "./files.js";
import Cpt, { cptOf, layerOf, cptFromModel, CptList, CptViewer } from "./Cpt.jsx";
import Ribbon, { RibbonTarget, Group, Large, Small, Tick, Column, Icon } from "./Ribbon.jsx";

// The BIM platform: the project is looked at, not changed. On the left the project and its
// models, in groups: several can show together (ours, the architect's, a supplier's), each with
// its party, its versions and their status; under them the views. In the middle the models in
// the viewer of the suite; on the right what the selected element is and what shows of each model.

// the pages under the other tabs and the PDF tool: read when they are first opened
const Communication = later("Communication", () => import("./Communication.jsx"));
const Reports = later("Reports", () => import("./Reports.jsx"));
const Procedures = later("Procedures", () => import("./Procedures.jsx"));
const ProjectInfo = later("Project", () => import("./ProjectInfo.jsx"));
const Schedules = later("Schedules", () => import("./Schedules.jsx"));
const Checking = later("Checks", () => import("./Checking.jsx"));
const Ifcx = later("IFCX", () => import("./Ifcx.jsx"));
const Admin = later("Admin", () => import("./Admin.jsx"));
const ServerUsers = later("Admin", () => import("./ServerUsers.jsx"));
const Extensions = later("Extensions", () => import("./extensions.jsx").then((m) => ({ default: m.Extensions })));
const PdfStudio = later("Open PDF Studio", () => import("./PdfStudio.jsx"));
const Analysis = later("Analysis", () => import("./Analysis.jsx"));

// The themes of the Blueprint (design 0.4).
const THEMES = [["light", "Light"], ["dark", "Dark"], ["blueprint", "Blueprint"], ["high-contrast-dark", "High contrast dark"], ["high-contrast-light", "High contrast light"]];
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
// what an older version is known by in the view while it is compared
const COMPARED = "compared:";
const Dot = ({ status }) => <span className={`dot ${STATUS[status] ?? "concept"}`} title={statusName(status)} />;
const Status = ({ value }) => <span className={`status ${STATUS[value] ?? "concept"}`}>{statusName(value)}</span>;

export default function App() {
  const [projects, setProjects] = useState(null);
  const [failed, setFailed] = useState(null);
  const [projectId, setProjectId] = useState(null);
  const [ribbonTarget, setRibbonTarget] = useState(null);
  const [formatTarget, setFormatTarget] = useState(null);
  const [page, setPage] = useState("model");
  // the schedules stay in the page once they are opened, with the elements they read
  const [schedulesOpened, setSchedulesOpened] = useState(false);
  useEffect(() => {
    if (page === "schedules") setSchedulesOpened(true);
  }, [page]);
  const [discussion, setDiscussion] = useState({});
  const [viewerStarted, setViewerStarted] = useState(false);
  // A direct link to a discussion or an offer needs no site geometry.
  // Once opened, the site stays mounted to preserve its camera.
  useEffect(() => {
    if (projectId && page !== "communication" && page !== "ext:options:options") setViewerStarted(true);
  }, [projectId, page]);
  const discuss = (scope = {}) => {
    setDiscussion(scope);
    setPage("communication");
  };
  const [users, setUsers] = useStored("obp.users.en", DEFAULT_USERS);
  const [userId, setUserId] = useStored("obp.user", DEFAULT_USERS[0].id);
  // who is signed in, where the platform's server has users; the levels above are a trial then
  const [me, setMe] = useState(null);
  useEffect(() => {
    if (!werkplek) peopleOf().me().then(setMe).catch(() => {});
  }, []);
  const signOut = () => leaving(() => peopleOf().signOut().then(() => window.location.reload()).catch((e) => setNote(`You could not be signed out: ${e.message ?? e}`)));
  const [parties, setParties] = useStored("obp.parties.en", {});
  const [views, setViews] = useStored("obp.views", {});
  const [groups, setGroups] = useStored("obp.groups", {});
  const [checks, setChecks] = useStored("obp.checks.en", { auto: true, list: DEFAULT_CHECKS });
  const [theme, setTheme] = useStored("obp.theme", "light");
  const project = useMemo(() => projects?.find((p) => p.id === projectId) ?? null, [projects, projectId]);
  const sync = useSupercloud(project);
  const tree = useProjectTree(project?.links);
  const { closed, search } = tree;
  const title = (id, name, count) => <Branch tree={tree} id={id} label={name} count={count} root />;
  useEffect(() => {
    document.documentElement.dataset.oaTheme = theme;
    // the 3D view takes the background of the theme
    viewer.current?.run("set_display", { theme }).catch(() => {});
  }, [theme]);
  const user = me ?? users.find((u) => u.id === userId) ?? users[0];
  const role = user?.role ?? "kijker";
  const contributes = atLeast(role, "bijdrager");

  // of the project shown: which models show, the version of each, the one whose versions are open
  const [shown, setShown] = useState([]);
  const [versionOf, setVersionOf] = useState({});
  // two versions of a model side by side, and what differs
  const [comparison, setComparison] = useState(null);
  const [open, setOpen] = useState(null);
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
  const returnToModel = useRef(null);
  const [noteText, setNoteText] = useState("");
  const [layers, setLayers] = useState([]);
  const layerRead = useRef(0);
  const [inViewer, setInViewer] = useState([]);
  // how see-through each model in the viewer is drawn, by its file: 1 is solid
  const [opacity, setOpacity] = useState({});
  const [fileViews, setFileViews] = useState([]);
  const [pane, setPane] = useState("properties");
  const [issueMarkers, setIssueMarkers] = useStored("obp.issue-markers", true);
  const markerToggle = <Tick label="Issue markers" checked={issueMarkers} onChange={setIssueMarkers} />;
  const [toCalc, setToCalc] = useState([]);
  // the extensions the platform offers; a project names the ones it uses, and those are read
  const [builtIn, setBuiltIn] = useState([]);
  const [own, setOwn] = useState([]);
  useEffect(() => {
    readOwn().then(setOwn);
  }, []);
  const wanted = page === "extensions" ? Object.keys(BUILT_IN) : project?.extensions ?? [];
  useEffect(() => {
    let live = true;
    readBuiltIn(wanted).then((list) => live && setBuiltIn(list));
    return () => {
      live = false;
    };
  }, [wanted.join(" ")]);
  const extensions = useMemo(() => [...builtIn, ...own], [builtIn, own]);
  // the place a model is being given, before it is saved: { [model id]: { x, y, z, turned } } as typed
  const [places, setPlaces] = useState({});
  // what is looked for in the project pane: the models, views, drawings and documents whose name has it
  const terms = search.toLowerCase().split(/\s+/).filter(Boolean);
  const hit = (text) => {
    if (!terms.length) return true;
    const value = String(text).toLowerCase();
    return terms.every((term) => value.includes(term));
  };
  // the screen of what shows in the view (the switches of the view and the layers of the models)
  const [visibility, setVisibility] = useState(false);
  // how wide the project pane is, dragged by its edge and kept
  const [leftWidth, setLeftWidth] = useStored("obp.left-width", 306);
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
  // a tool beside the model that marks its title with a star has changes that are not saved: it
  // does not close, nor make place for another, before that was said
  const leaving = (then) => {
    let changed = false;
    try {
      changed = document.querySelector(".tool-b iframe")?.contentDocument?.title.startsWith("*") ?? false;
    } catch {
      // a tool of another site says nothing of itself
    }
    if (!changed) return then();
    return setNote({ text: `What was changed in ${pdf?.label ?? report?.label ?? "the tool beside the model"} is not saved yet.`, action: "Close it without saving", run: then });
  };
  const openPdf = (next) => (next?.url === pdf?.url && next?.page === pdf?.page ? undefined : leaving(() => setPdf(next)));
  const openTool = (next) => leaving(() => setReport(next));
  // the document shown over the view: the report of a CPT ({ label, url })
  const [report, setReport] = useState(null);
  // what shows beside the models: the grid lines and their dimensions, the levels in 3D, the
  // ground grid, edges
  const [display, setDisplay] = useState({ model_origins: false, grid_lines: true, grid_dimensions: true, grid_extension: 2, levels_3d: false, grid: true, mode: "solid" });
  const [boxed, setBoxed] = useState(false);
  // the patterns of the materials on their surfaces: whether they are drawn, and what took one
  const [patterns, setPatterns] = useStored("obp.patterns", true);
  const [patterned, setPatterned] = useState(null);
  const frame = useRef(null);
  const viewer = useRef(null);
  const loaded = useRef([]);
  const show = (patch) => {
    setDisplay((d) => ({ ...d, ...patch }));
    viewer.current?.run("set_display", patch).catch(() => {});
  };

  useEffect(() => {
    // one's own projects when this computer has them (local-projects.mjs), else the sample one;
    // each is a project file of the suite (see project.js)
    readProjects("/projects")
      .catch(() => readProjects("sample"))
      .then(({ projects: list, broken }) => {
        setProjects(list);
        const route = new URLSearchParams(location.search);
        const requested = list.find((p) => p.id === route.get("project"));
        pickProject(requested ?? list.find((p) => p.id === lastProject()) ?? list[0]);
        if (requested && route.get("tab") === "communication") setPage("communication");
        if (requested?.extensions.includes("options") && route.get("tab") === "options") setPage("ext:options:options");
        if (broken.length) setNote(`Not every project could be read: ${broken.map((b) => `${b.name} (${b.reason})`).join(", ")}.`);
      })
      .catch((e) => setFailed(String(e.message ?? e)));
  }, []);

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
    setDiscussion({});
    setPage("model");
    setProjectId(p.id);
    tree.setSearch("");
    try {
      localStorage.setItem("o3v.platform.project", p.id);
    } catch {
      // no store: the first project next time
    }
    setShown(initiallyShown(p.models));
    setVersionOf({});
    setOpen(null);
    // what was set for the models of the other project is not for these
    setFilters(NO_FILTERS);
    setOpacity({});
    setPlaces({});
    setToCalc([]);
    setAnalysis(null);
    setVisibility(false);
    setNote(null);
    // a document of the other project closes; a tool stays, with what is in it that is not saved
    setReport((r) => (r?.tool ? r : null));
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
  // the project files are kept one save after another, with what others changed (see keeper.js)
  const keeper = useRef(null);
  keeper.current ??= projectKeeper();
  // the steps back and forward of the page, per project
  const histories = useRef({});
  const historyOf = (id) => (histories.current[id] ??= newHistory());
  const [, stepped] = useReducer((n) => n + 1, 0);
  const did = (id, label, undo, redo) => {
    historyOf(id).did(label, undo, redo);
    stepped();
  };
  const showKept = (address, kept) => setProjects((all) => all.map((p) => (p.file === address ? { ...withSession(projectOf(kept.file, p.file), p), unsaved: !kept.saved } : p)));
  // writes a change of a project file, made from `base`; what the server refuses stays in the page
  const write = async (address, base, file) => {
    const kept = await keeper.current.keep(address, base, file);
    showKept(address, kept);
    if (!kept.saved) setNote({ text: `The project file is not saved: ${kept.reason}. The change stays in this page until it is closed, and goes along with the next save.`, action: "Download the project file", run: () => downloadProject(address) });
    else if (kept.conflicts.length) setNote({ info: `Changed by someone else at the same time: ${conflictText(kept.conflicts, kept.file)}.` });
    else if (kept.others) said("Someone else changed this project too: both changes are in it now.");
    return kept.saved;
  };
  // the project file as it is in the page, handed to the user
  const downloadProject = (address) => {
    const file = keeper.current.head(address) ?? projects.find((p) => p.file === address)?.source;
    if (file) download(address.split("/").pop(), JSON.stringify(file, null, 2), "application/json");
  };
  // how a project is kept: gives whether the server took it; one step to undo, named by `label`
  const keepOf = (p) => async (file, { label = "the last change", undo = true, undoTo = p?.source } = {}) => {
    if (!p) return false;
    const base = p.source;
    if (undo) did(p.id, label, () => write(p.file, file, undoTo), () => write(p.file, undoTo, file));
    return write(p.file, base, file);
  };
  const keep = keepOf(project);
  // the projects and how they are kept, as they are now: for what outlives a turn of the page (the
  // storage a tool beside the model saves through)
  const now = useRef({ projects: [], project: null, keepOf: null });
  now.current = { projects: projects ?? [], project, keepOf, ready };
  // what others changed shows when one comes back to the page
  useEffect(() => {
    let last = Date.now();
    const look = async () => {
      const { project: p } = now.current;
      if (document.visibilityState !== "visible" || !p || Date.now() - last < 15000) return;
      last = Date.now();
      const found = await keeper.current.look(p.file, p.source);
      if (found) showKept(p.file, { file: found.file, saved: !keeper.current.unsaved(p.file) });
    };
    window.addEventListener("focus", look);
    document.addEventListener("visibilitychange", look);
    return () => {
      window.removeEventListener("focus", look);
      document.removeEventListener("visibilitychange", look);
    };
  }, []);
  // leaving the page with something that is not saved is asked first
  useDrafts();
  const drafts = unsavedDrafts(projectId ?? "");
  const unsaved = Boolean(projects?.some((p) => p.unsaved)) || unsavedDrafts().length > 0;
  useEffect(() => {
    if (!unsaved) return undefined;
    const ask = (e) => e.preventDefault();
    window.addEventListener("beforeunload", ask);
    return () => window.removeEventListener("beforeunload", ask);
  }, [unsaved]);
  // a sheet that is being changed goes first with undo and redo, then what was done on the page
  const sheet = activeDraft();
  const next = projectId ? historyOf(projectId).next() : { undo: null, redo: null };
  const step = async (way) => {
    const draft = activeDraft();
    if (draft?.[way]) return draft[way]();
    const label = projectId ? await historyOf(projectId)[way]() : null;
    if (label) said(`${way === "undo" ? "Undone" : "Done again"}: ${label}.`);
    stepped();
  };
  const keys = useRef(null);
  keys.current = (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const key = e.key.toLowerCase();
    const way = key === "z" ? (e.shiftKey ? "redo" : "undo") : key === "y" ? "redo" : null;
    if (key === "s" && activeDraft()) {
      e.preventDefault();
      activeDraft().save();
    }
    // a field that is not of the sheet has the undo of its own text
    const typing = e.target.closest?.("textarea, input:not([type=checkbox]):not([type=range]):not([type=radio]), [contenteditable]");
    if (!way || (typing && !(activeDraft()?.[way] && typing.closest(".sheet")))) return;
    e.preventDefault();
    step(way);
  };
  useEffect(() => {
    const press = (e) => keys.current(e);
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, []);
  // Open Planner Studio beside the model, on a planning of the project (or an empty one). It opens
  // and saves through the page; a planning it saves is a document of the project, and its tasks
  // are those of the 4D planning at once, with the links of the tasks that are still there.
  const openPlanner = (fileUrl) => leaving(() => startPlanner(fileUrl));
  const startPlanner = (fileUrl) => {
    if (!project) return;
    const folder = project.file.replace(/[.]project[.]ifcx$/, "");
    // the planner stays with the project it was opened for, also when the page goes to another
    const ofPlanner = () => now.current.projects.find((p) => p.id === project.id);
    const nameOf = (url) => decodeURIComponent(String(url).split("/").pop());
    const planned = project.source.data.find((n) => n.attributes?.["o3v::project"])?.attributes?.["openaec::platform"]?.planning4d ?? { source: "", tasks: [] };
    // a 4D planning that is no file of the planner (a list of tasks of another program) is
    // handed over as the list the planner reads whole, so its names and durations come along
    const listed = planned.tasks.length > 0 && !/[.]ifc$/i.test(planned.source) ? { id: "4d:tasks", name: `${planned.source.replace(/[.][a-z0-9]+$/i, "") || "Planning"}.csv` } : null;
    const opened = listed ? planned.source : fileUrl ? nameOf(fileUrl) : "";
    const storage = plannerStorage({
      files: async () => [...(listed ? [listed] : []), ...(ofPlanner()?.links ?? []).filter((l) => PLANNING_FILE.test(l.url)).map((l) => ({ id: l.url, name: nameOf(l.url) }))],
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
        const p = ofPlanner();
        const platform = p.source.data.find((n) => n.attributes?.["o3v::project"])?.attributes?.["openaec::platform"] ?? {};
        const patch = {};
        const path = `${folder.split("/").pop()}/${clean}`;
        if (!p.links.some((l) => nameOf(l.url) === clean)) patch.documents = [...(platform.documents ?? []), { label: clean.replace(/[.][a-z0-9]+$/i, ""), path, party: "" }];
        // the tasks of the 4D planning follow the file they were read from, and the one it was saved as
        const planning = platform.planning4d ?? { source: "", tasks: [], links: {} };
        let tasks = [];
        if (/[.](ifc|csv)$/i.test(clean) && ["", clean, opened].includes(planning.source)) {
          const { tasksOf } = await import("./extensions/planning4d/planning.js");
          tasks = tasksOf(clean, new TextDecoder().decode(bytes));
          if (tasks.length > 0) patch.planning4d = { source: clean, tasks, links: Object.fromEntries(Object.entries(planning.links ?? {}).filter(([no]) => tasks.some((t) => t.no === no))) };
        }
        if (Object.keys(patch).length > 0 && !(await now.current.keepOf(p)(withPlatform(p.source, patch), { label: `${clean} in the project` }))) return url;
        said(`${clean} saved in the project${patch.planning4d ? `: ${tasks.length} tasks in the 4D planning` : ""}.`);
        return url;
      },
    });
    const first = listed?.id ?? fileUrl;
    window.openaecHost = { storage, ...(first ? { initialFileId: first } : {}) };
    setPdf(null);
    setReport({ label: `Open Planner Studio · ${project.name}`, url: PLANNER_STUDIO, tool: "planner", key: `${first ?? "new"}/${Date.now()}` });
    setPage("model");
  };
  // the page offers its storage only while the planner is open beside the model
  useEffect(() => {
    if (report?.tool !== "planner") delete window.openaecHost;
  }, [report]);
  // the planning the 4D planning was read from, when it is a document of the project
  const planningUrl = () => {
    const source = project?.source.data.find((n) => n.attributes?.["o3v::project"])?.attributes?.["openaec::platform"]?.planning4d?.source ?? "";
    return project?.links.find((l) => source !== "" && decodeURIComponent(l.url.split("/").pop()) === source)?.url ?? null;
  };
  // a report and the elements of the models it is about (a calculation of a pile cap and that
  // pile cap): linked by the GlobalId of the element, shown from either side
  const linkToSelection = async (what) => {
    const ids = selection?.elements ?? [];
    const found = [];
    for (const id of ids.slice(0, 200)) {
      const e = await run("get_element", { id }).catch(() => null);
      const globalId = e?.properties?.GlobalId ?? e?.properties?.Id;
      if (globalId) found.push({ globalId: String(globalId), name: String(e.properties.Name ?? "") });
    }
    if (found.length === 0) return setNote("The selected element has no GlobalId to link anything to.");
    const added = (elements = []) => [...elements.filter((x) => !found.some((f) => f.globalId === x.globalId)), ...found];
    await keep(withElements(what, added), { label: `link ${what.title ?? what.label}` });
  };
  // the project file with the elements of a report or of a document (what has a path as its name) changed
  const withElements = (what, change) => (what.id
    ? withReports(project.source, project.reports.map((r) => (r.id === what.id ? { ...r, elements: change(r.elements) } : r)))
    : withDocument(project.source, what.path, { elements: change(what.elements) }));
  const unlink = (what, globalId) => keep(withElements(what, (elements = []) => elements.filter((x) => x.globalId !== globalId)), { label: `take an element off ${what.title ?? what.label}` });
  const showElements = async (what) => {
    const ids = [];
    for (const e of what.elements ?? []) {
      const answer = await run("find_elements", { text: e.globalId, limit: 3 }).catch(() => null);
      ids.push(...(answer?.elements ?? []).map((x) => x.id));
    }
    if (ids.length === 0) return setNote("The elements it is about are not in the models shown: switch on the model they are in.");
    setPage("model");
    await run("select", { ids });
    run("zoom_to", { target: "selection" });
  };
  const openDocument = (d) => {
    const latest = d.revisions.at(-1);
    if (opensInPdfStudio(d.url)) openPdf(latest ? { url: latest.url, label: `${d.label} · rev ${latest.rev}` } : { url: d.url, label: d.label });
    else window.open(d.url, "_blank", "noopener");
  };
  const openReport = (r) => {
    const folder = project.file.slice(0, project.file.lastIndexOf("/") + 1);
    const url = r.path ? folder + r.path.split("/").map(encodeURIComponent).join("/") : null;
    if (url && /[.]pdf$/i.test(r.path)) openPdf({ url, label: r.title });
    else if (url) window.open(url, "_blank", "noopener");
  };
  const selectedGlobalId = selection?.properties?.GlobalId ?? selection?.properties?.Id;
  // the reports and the documents about what is selected, and those that are not
  const linkable = [...(project?.reports ?? []).map((r) => ({ what: r, key: r.id, title: r.title, about: [r.kind, r.program, r.status], open: () => openReport(r) })), ...(project?.links ?? []).map((d) => ({ what: d, key: d.path, title: d.label, about: ["Document", d.party, statusName(d.status)], open: () => openDocument(d) }))];
  const isLinked = (l) => Boolean(selectedGlobalId) && (l.what.elements ?? []).some((e) => e.globalId === String(selectedGlobalId));
  const linkedHere = linkable.filter(isLinked);
  // a model stands where the project file says: moved and turned about its zero point
  const place = (m, placement) => {
    if (!placement) return Promise.resolve();
    return Promise.all(linkIndices(loaded.current, m.id).map((model) =>
      run("place_model", { action: "set", model, moved: placement.moved, turned: placement.turned })
    )).catch((e) => setNote(String(e.message ?? e)));
  };
  // a model that is read again is drawn as see-through as it was set
  const seeThrough = (m) => {
    for (const [key, layer] of [[m.id, {}], [`ground:${m.id}`, { layer: "/ ifcgeo" }]]) {
      if (opacity[key] === undefined) continue;
      for (const model of linkIndices(loaded.current, m.id)) run("model_opacity", { model, opacity: opacity[key], ...layer });
    }
  };
  const typed = (m) => places[m.id] ?? { x: String(m.placement?.moved?.[0] ?? 0), y: String(m.placement?.moved?.[1] ?? 0), z: String(m.placement?.moved?.[2] ?? 0), turned: String(m.placement?.turned ?? 0) };
  const placementOf = (m) => {
    const t = typed(m);
    const n = [t.x, t.y, t.z, t.turned].map((v) => Number(String(v).replace(",", ".")));
    return n.every(Number.isFinite) ? { moved: [n[0], n[1], n[2]], turned: n[3] } : null;
  };
  const refreshLayers = async (link) => {
    const read = ++layerRead.current;
    const [list, { models }] = await Promise.all([listLayers(link), link.run("list_models")]);
    if (viewer.current !== link || read !== layerRead.current) return;
    if (models.length === loaded.current.length) setShown(shownLinks(loaded.current, models).filter((id) => !id.startsWith(COMPARED)));
    setLayers(list);
    setInViewer(models);
  };
  const refresh = async () => {
    const link = viewer.current;
    if (!link) return;
    try {
      const [, v] = await Promise.all([refreshLayers(link), link.run("list_views", { limit: 500 })]);
      if (viewer.current !== link) return;
      setFileViews(v?.views ?? []);
      run("analysis", {}).then((a) => setAnalysis(a?.models > 0 ? a : null)).catch(() => setAnalysis(null));
      // the connections a model marks as to be calculated (their name says so)
      const marked = await run("find_elements", { text: "TE BEREKENEN", details: true, limit: 1000 }).catch(() => null);
      setToCalc((marked?.elements ?? []).map((e) => ({ id: e.id, name: String(e.properties?.Name ?? "") })).filter((e) => e.name.startsWith("TE BEREKENEN")));
    } catch {
      // no model yet
    }
  };
  // Keep the index order of the frame. One failed link must not shift later
  // models onto the wrong rows or prevent the rest of a group from loading.
  // a model whose file was made anew (the construction aids, the equipment of the site): the
  // copy the viewer holds is switched off and the new file added in its place, switched on
  const made = useRef(0);
  const reloadModel = async (path, newest = false) => {
    await new Promise((r) => setTimeout(r, 60));
    const link = viewer.current;
    const m = (now.current.project?.models ?? []).find((x) => x.path === path);
    if (!m || !link) return;
    setBusy(true);
    try {
      if (loaded.current.includes(m.id)) {
        await showLink(link, loaded.current, m.id, false);
        loaded.current = loaded.current.map((id) => (id === m.id ? `stale-${(made.current += 1)}` : id));
      }
      const { file } = newest ? m.versions[0] : versionShown(m);
      const indices = await openLink(link, `${file}${file.includes("?") ? "&" : "?"}made=${Date.now()}`, loaded.current.length);
      for (const index of indices) loaded.current[index] = m.id;
      await place(m, m.placement);
      seeThrough(m);
      setShown((ids) => [...new Set([...ids, m.id])]);
      await refresh();
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    if (viewer.current === link) setBusy(false);
  };
  const setModels = async (models, on, link = viewer.current) => {
    if (!link) return;
    setBusy(true);
    setNote(null);
    const errors = [];
    try {
      for (const m of models) {
        if (viewer.current !== link) return;
        try {
          const at = loaded.current.indexOf(m.id);
          if (at >= 0) {
            await showLink(link, loaded.current, m.id, on);
          } else if (on) {
            const indices = await openLink(link, versionShown(m).file, loaded.current.length);
            if (viewer.current !== link) return;
            for (const index of indices) loaded.current[index] = m.id;
            await place(m, m.placement);
            seeThrough(m);
          }
          if (viewer.current !== link) return;
          setShown((now) => on ? [...new Set([...now, m.id])] : now.filter((id) => id !== m.id));
        } catch (e) {
          errors.push(`${shortName(m.name)}: ${e.message ?? e}`);
        }
      }
      if (viewer.current === link) await refresh();
    } finally {
      if (viewer.current === link) {
        if (errors.length) setNote(errors);
        setBusy(false);
      }
    }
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
    setComparison(null);
    if (!frame.current || !project) return;
    const link = connect(frame.current, {
      onReady: async () => {
        setReady(true);
        // what shows beside the models, as the ticks of the ribbon stand
        link.run("set_display", { ...display, theme }).catch(() => {});
        const first = project.models.filter((m) => shown.includes(m.id));
        setShown([]);
        await setModels(first, true, link);
        if (viewer.current === link) {
          const initial = await link.run("drawings", { action: "show_3d" }).catch(() => null);
          if (initial?.shown && viewer.current === link) setDrawing(initial);
        }
      },
      onSelection: (next) => {
        if (next?.elements?.length) setOpen(null);
        setSelection(next);
      },
    });
    viewer.current = link;
    return () => {
      link.close();
      viewer.current = null;
    };
  }, [projectId, restart, viewerStarted]);

  // the older version comes into the view beside the one that shows, and what differs in colour
  const compareWith = async (m, older) => {
    const link = viewer.current;
    if (!link) return;
    if (comparison) await closeComparison();
    if (!shown.includes(m.id)) await setModels([m], true);
    const newer = loaded.current.indexOf(m.id);
    if (viewer.current !== link || newer < 0) return;
    setBusy(true);
    const key = `${COMPARED}${m.id}/${older.version}`;
    try {
      // (a version that was compared before is still there, switched off)
      if (loaded.current.includes(key)) await showLink(link, loaded.current, key, true);
      else {
        const indices = await openLink(link, older.file, loaded.current.length);
        if (viewer.current !== link) return;
        for (const index of indices) loaded.current[index] = key;
      }
      await place({ id: key }, m.placement);
      const outcome = await sideBySide(link.run, loaded.current.indexOf(key), newer);
      if (viewer.current !== link) return;
      setComparison({ ...outcome, key, name: m.name, before: older.version, after: versionShown(m).version });
      setOpen(null);
      setPane("properties");
    } catch (e) {
      if (viewer.current !== link) return;
      setNote(`The versions could not be compared: ${e.message ?? e}.`);
      if (loaded.current.includes(key)) await showLink(link, loaded.current, key, false).catch(() => null);
      await apart(link.run).catch(() => null);
    }
    await refreshLayers(link).catch(() => null);
    if (viewer.current === link) setBusy(false);
  };
  const closeComparison = async () => {
    const link = viewer.current;
    const { key } = comparison;
    setComparison(null);
    if (!link) return;
    try {
      await showLink(link, loaded.current, key, false);
      await apart(link.run);
      await refreshLayers(link);
    } catch (e) {
      setNote(`The view could not be put back: ${e.message ?? e}.`);
    }
  };
  const showDifference = async (e) => {
    await run("select", { ids: [e.id] })?.catch(() => null);
    run("zoom_to", { target: "selection" })?.catch(() => null);
  };

  const pickVersion = (m, version) => {
    setVersionOf((v) => ({ ...v, [m.id]: version }));
    if (loaded.current.includes(m.id) && version !== versionShown(m).version) setRestart((n) => n + 1);
  };

  // a model or a new version linked (a contributor's): the file goes into the folder of the
  // project and the project file names it, so everyone has it
  const linkFile = async (m, file) => {
    const p = project;
    if (m && !m.path) return linkHere(m.id, file);
    said(`${file.name} goes into the project (${(file.size / 1e6).toFixed(1)} MB)…`);
    let put;
    try {
      put = await putFile(p, file.name, file);
    } catch (e) {
      linkHere(m?.id, file);
      return setNote(`${file.name} is linked in this page only, until it is closed: ${e.message ?? e}.`);
    }
    // (the project as it is by now: a large file takes a while)
    const after = now.current.projects.find((x) => x.id === p.id);
    const base = withKnownFile(after.source, put.name);
    const what = `${file.name.split(".").pop().toUpperCase()} · ${(file.size / 1e6).toFixed(1)} MB`;
    const next = m ? withModelVersion(base, m.path, { path: put.path, date: new Date().toISOString().slice(0, 10), note: file.name }) : withModel(base, put.path, put.name.replace(/[.][^.]+$/, ""), what, "Unknown", file.name);
    const kept = await now.current.keepOf(after)(next, { label: m ? `a new version of ${m.name}` : `link ${file.name}`, undoTo: base });
    if (!kept) return;
    said(m ? `${file.name} is the newest version of ${m.name}.` : `${file.name} is a model of the project.`);
    if (now.current.project?.id !== p.id) return;
    if (m) setVersionOf((v) => ({ ...v, [m.id]: undefined }));
    if (checks.auto && /[.]ifc(zip)?$/i.test(put.name)) {
      const begun = await serverOf(p)?.start(put.path).catch(() => null);
      if (begun) said(`${file.name} is in the project; its check by rules has begun, see Procedures and checks.`);
    }
    if (now.current.ready && (!m || loaded.current.includes(m.id))) await reloadModel(m?.path ?? put.path, true);
  };
  // where the server keeps no files: linked in this session
  const linkHere = (modelId, file) => {
    const url = URL.createObjectURL(file);
    const today = new Date().toISOString().slice(0, 10);
    setProjects((all) =>
      all.map((p) => {
        if (p.id !== projectId) return p;
        if (modelId) {
          return { ...p, models: p.models.map((m) => (m.id === modelId ? { ...m, versions: [{ version: revisionLetter(m.versions.length), date: today, status: "Draft", file: url, note: file.name }, ...m.versions] } : m)) };
        }
        return { ...p, models: [...p.models, { id: `new-${Date.now()}`, name: file.name, discipline: "Linked in this session", versions: [{ version: "A", date: today, status: "Draft", file: url, note: file.name }], links: [] }] };
      }),
    );
    if (modelId && loaded.current.includes(modelId)) {
      setVersionOf((v) => ({ ...v, [modelId]: undefined }));
      setRestart((n) => n + 1);
    }
  };

  // the groups of the project's models, made and filled here
  // (a step to undo when it has a label)
  const editGroups = (change, label) => {
    const [id, before] = [projectId, projectGroups];
    const after = change(before);
    const put = (list) => () => setGroups((all) => ({ ...all, [id]: list }));
    put(after)();
    if (label) did(id, label, put(before), put(after));
  };
  const addGroup = () => editGroups((list) => [...list, { id: `g${Date.now()}`, name: `Group ${list.length + 1}`, models: [] }], "a new group");
  const moveTo = (m, groupId) => editGroups((list) => list.map((g) => ({ ...g, models: g.id === groupId ? [...new Set([...g.models, m.id])] : g.models.filter((id) => id !== m.id) })), `the group of ${m.name}`);

  const properties = selection?.properties ? Object.entries(selection.properties).filter(([, value]) => !/^\s*[\[{]/.test(String(value))) : [];
  const count = selection?.elements?.length ?? 0;
  // the surface patterns of the project's materials go to the viewer once its models are in
  const surfacePatterns = useMemo(() => (project ? readSurfacePatterns(project.source) : {}), [project?.source]);
  const modelsIn = inViewer.map((m) => m.file).join("|");
  // the other pages are read once the models show, so the first of them does not wait on them
  const settled = Boolean(project) && (!viewerStarted || (ready && !busy));
  useEffect(() => {
    if (settled) readAhead();
  }, [settled]);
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
    if (!cpt) setReport((r) => (r?.tool ? r : null));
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
  const inModel = drawing.shown?.kind === "3d";
  // The model tab owns the live camera. Returning restores its position, zoom and section box.
  const navigate3d = async (command, args) => {
    if (!ready || busy) return;
    setPage("model");
    if (!inModel && !(await returnToModel.current?.())) return;
    if (command) run(command, args);
  };
  // the filters of the view: the kinds of work and the parties that are switched off
  const [filters, setFilters] = useState(NO_FILTERS);
  const saveView = async () => {
    const state = await run("get_state").catch(() => null);
    if (!state?.camera) return;
    editViews([...ownViews, { name: freeName("View", ownViews.map((v) => v.name)), eye: state.camera.eye, target: state.camera.target, by: user.name, filters }], "a saved view");
  };
  const editViews = (after, label) => {
    const [id, before] = [projectId, ownViews];
    const put = (list) => () => setViews((all) => ({ ...all, [id]: list }));
    put(after)();
    did(id, label, put(before), put(after));
  };
  const layerGroups = useMemo(() => groupLayers(inViewer, layers).map(({ model, items }) => {
    const id = loaded.current[model.index];
    const owner = project?.models.find((m) => m.id === id);
    const label = owner ? shortName(owner.name) : model.file;
    const name = owner && linkIndices(loaded.current, id).length > 1 ? `${label} · ${model.file}` : label;
    return { model, items, name };
  }), [layers, inViewer, project]);

  const toggleLayers = async (items, visible) => {
    const link = viewer.current;
    if (!link || busy) return;
    const indices = items.filter((layer) => layer.visible !== visible).map((layer) => layer.index);
    if (!indices.length) return;
    const changing = new Set(indices);
    ++layerRead.current;
    setBusy(true);
    setLayers(layers.map((l) => changing.has(l.index) ? { ...l, visible } : l));
    try {
      await link.run("set_layer_visibility", { layers: indices, visible });
    } catch (error) {
      if (viewer.current === link) {
        setLayers(layers);
        setNote(String(error.message ?? error));
      }
    } finally {
      if (viewer.current === link) {
        try {
          await refreshLayers(link);
        } catch (e) {
          if (viewer.current === link) setNote(String(e.message ?? e));
        }
      }
      if (viewer.current === link) setBusy(false);
    }
  };

  const openVisibility = () => {
    setVisibility(false);
    setPane("visibility");
    if (viewer.current && loaded.current.length && !busy) {
      refreshLayers(viewer.current).catch((e) => setNote(String(e.message ?? e)));
    }
  };

  // one model: a line with a tick, its name, the version shown (and how many there are) and the
  // status; a click on the name opens its party, its group and its versions
  const modelHit = (m) => !terms.length || hit([
    m.name, m.path, partyOf(m), m.discipline,
    projectGroups.find((g) => g.models.includes(m.id))?.name,
  ].join(" "));
  const modelLine = (m) => {
    if (!modelHit(m)) return null;
    const v = versionShown(m);
    const many = m.versions.length > 1;
    return (
      <li key={m.id} className={open === m.id ? "model open" : "model"}>
        <div className="model-row">
          <input type="checkbox" checked={shown.includes(m.id)} disabled={!ready || busy} onChange={() => setModels([m], !shown.includes(m.id))} aria-label={`Show ${m.name}`} />
          <button className="model-name" aria-expanded={open === m.id} onClick={() => {
            setOpen(open === m.id && pane === "properties" ? null : m.id);
            setPane("properties");
          }} title={`${m.name} · ${partyOf(m)} · ${m.discipline}`}>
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
                  for (const model of linkIndices(loaded.current, m.id)) {
                    run("model_opacity", { model, opacity: value })?.catch((err) => setNote(String(err.message ?? err)));
                  }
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
                    for (const model of linkIndices(loaded.current, m.id)) {
                      run("model_opacity", { model, opacity: value, layer: "/ ifcgeo" })?.catch((err) => setNote(String(err.message ?? err)));
                    }
                  }}
                  aria-label={`How see-through the ground of ${m.name} is`}
                />
                <span className="n">{Math.round((opacity[`ground:${m.id}`] ?? 1) * 100)}%</span>
              </label>
            )}
            <h3>Versions ({m.versions.length})</h3>
            <ul className="versions">
              {m.versions.map((x) => (
                <li key={x.version} className="with-compare">
                  <button className={x.version === v.version ? "version on" : "version"} disabled={!ready || busy} onClick={() => pickVersion(m, x.version)}>
                    <span className="letter">{x.version}</span>
                    <span className="what">
                      {x.date} {x.note}
                    </span>
                    <Status value={x.status} />
                  </button>
                  {x.version !== v.version && (
                    <button className="version-compare" disabled={!ready || busy} onClick={() => compareWith(m, x)} title={`Shows version ${v.version} with what differs from version ${x.version} in colour`} aria-label={`Compare with version ${x.version}`}>
                      Compare
                    </button>
                  )}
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
                    await keep(withPlacement(project.source, m.path, placement), { label: `the place of ${m.name}` });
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
                <input type="file" accept={FILES} onChange={(e) => pickedFile(e, (file) => linkFile(m, file))} />
              </label>
            )}
          </div>
        )}
      </li>
    );
  };
  const grouped = new Set(projectGroups.flatMap((g) => g.models));
  const loose = project?.models.filter((m) => !grouped.has(m.id)) ?? [];

  const searching = Boolean(search.trim());
  const modelHits = project?.models.filter(modelHit).length ?? 0;
  const reportHits = project?.reports.filter((r) => hit(r.title)).length ?? 0;
  const viewHits = [{ name: "3D View" }, ...ownViews, ...fileViews].filter((v) => hit(v.name)).length;
  const sheetHits = [...drawing.plans, ...drawing.sections, ...drawing.sheets].filter((v) => hit(v.name)).length;
  const links = project?.links ?? [];
  const documents = searching ? links.filter((l) => hit([l.label, l.party, l.path].join(" "))) : links;

  // the tabs of the extensions this project uses
  const extensionTabs = extensions.filter((e) => project?.extensions.includes(e.id)).flatMap((e) => (e.tabs ?? []).map((t) => ({ ...t, page: `ext:${e.id}:${t.id}` })));
  const extensionTab = extensionTabs.find((t) => t.page === page);
  // the panes of the extensions: tabs of the right pane, beside the model
  const extensionPanes = extensions.filter((e) => project?.extensions.includes(e.id)).flatMap((e) => (e.panes ?? []).map((p) => ({ ...p, pane: `ext:${e.id}:${p.id}` })));
  // the options are a button of the first tab, not a tab of their own
  const optionsTab = extensionTabs.find((t) => t.page.startsWith("ext:options:"));
  // a second tool beside the model (a report, a CPT): the page is split in two, ribbon and all
  const split = Boolean(pdf && project) || (Boolean(report) && page === "model");
  const activeModel = project?.models.find((model) => model.id === open);
  const saveModelGit = (git) => (activeModel.path
    ? keep(withModelGit(project.source, activeModel.path, git), { label: "the version control of a model" })
    : setProjects((all) => all.map((p) => (p.id === project.id ? { ...p, models: p.models.map((m) => (m.id === activeModel.id ? { ...m, git } : m)) } : p))));

  return (
    <>
      <div className="titlebar">
        <div className="titlebar-left">
          <span className="titlebar-icon">
            <Icon id="project.folder" />
          </span>
          <span className="titlebar-app">Open BIM Platform</span>
          <div className="titlebar-quick-access">
            {[["undo", "Undo", "Ctrl+Z"], ["redo", "Redo", "Ctrl+Y"]].map(([way, name, key]) => {
              const what = sheet?.[way] ? "the last change on this sheet" : next[way];
              return (
                <button key={way} className="titlebar-quick-btn" disabled={!what} aria-label={name} title={what ? `${name}: ${what} (${key})` : `Nothing to ${way}`} onClick={() => step(way)}>
                  <TreeIcon name={way} />
                </button>
              );
            })}
          </div>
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
          {me ? (
            <span className="who" title={ROLES.find((r) => r.id === role)?.may}>
              {me.name} · {ROLES.find((r) => r.id === role)?.name}
              {/* (who came in through a gate signs out there) */}
              {!me.gate && <button onClick={signOut}>Sign out</button>}
            </span>
          ) : (
            <label className="who" title={`${ROLES.find((r) => r.id === role)?.name}: the user of this proof`}>
              <select value={user?.id} onChange={(e) => setUserId(e.target.value)} aria-label="User (proof)">
                {users.map((u) => (
                  <option key={u.id} value={u.id}>
                    {u.name}
                  </option>
                ))}
              </select>
            </label>
          )}
        </div>
      </div>
      <div className="workspace" ref={workspace}>
      <div className="tool-a" style={split ? { flex: `0 0 ${splitAt}%` } : undefined}>
      <Ribbon toolsRef={setRibbonTarget} tab={page === "checking" ? "procedures" : page === "reports" ? "project" : page} onTab={(tab) => tab === "communication" ? discuss() : setPage(tab)} tabs={[{ id: "model", name: "Model" }, { id: "project", name: "Project" }, { id: "schedules", name: "Schedules" }, { id: "procedures", name: "Procedures and checks" }, { id: "ifcx", name: "IFCX" }, { id: "communication", name: "Communication" }, ...extensionTabs.map((t) => ({ id: t.page, name: t.name })), ...(atLeast(role, "beheerder") ? [{ id: "extensions", name: "Extensions" }, { id: "admin", name: "Admin" }] : [])]}>
        {page === "model" && (
          <>
            {in2d && drawing.format && <Group name="Format"><div ref={setFormatTarget} /></Group>}
            <Group name="Camera">
              <Large icon="view.fit" label="Fit" disabled={!ready} onClick={() => run("zoom_to", { target: "visible" })} />
              <Column>
                <Small icon="view.isometric" label="3D" disabled={!ready || busy} onClick={() => inModel ? navigate3d("set_view", { preset: "iso" }) : navigate3d()} />
                <Small icon="view.top" label="Top" disabled={!ready} onClick={() => navigate3d("set_view", { preset: "top" })} />
                <Small icon="view.front" label="Front" disabled={!ready} onClick={() => navigate3d("set_view", { preset: "front" })} />
              </Column>
              <Large icon="view.fit-selection" label="To selection" disabled={!ready || count === 0} onClick={() => run("zoom_to", { target: "selection" })} />
            </Group>
            <Group name="Show">
              <Large
                icon="object.hide"
                label="Visibility"
                title="What shows in the view: grid lines, dimensions, levels, the ground grid, edges, and the layers of each model"
                disabled={!ready}
                onClick={() => {
                  setVisibility((open) => !open);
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
              <Large icon="view.saved" label="Save view" disabled={!ready || busy || !inModel} onClick={saveView} />
            </Group>
            <Group name="Annotate">
              {[["dimension", "draw.dimension", "Dimension", "Two clicks in a 2D view or on a sheet put a dimension between them", in2d || onSheet], ["tag", "panel.tags", "Tag", "A click on an element of a floor plan puts its tag by it", onPlan && taggable], ["tag_all", "panel.tags", "Tag all", "A click on an element of a floor plan tags every element of its kind in the view", onPlan && taggable], ["text", "draw.text", "Text", "A click in a 2D view or on a sheet writes the text typed under 2D views and sheets", in2d || onSheet], ["coordinate", "draw.coordinate", "Coordinate", "A click on a floor plan writes the x and y of that point in the model", onPlan], ["level", "resource.level", "Level mark", "A click in a section writes the height there", in2d && !onPlan]].map(([tool, icon, label, hint, fits]) => (
                <Small key={tool} icon={icon} label={drawing.tool === tool ? `${label} ✓` : label} title={fits ? hint : onPlan && tool.startsWith("tag") ? "Nothing to tag: no model is shown." : `${hint}. Open such a view first, under 2D views and sheets: the 3D model takes no ${label.toLowerCase()}.`} disabled={!ready || !contributes || !fits} onClick={() => drawTool(drawing.tool === tool ? "none" : tool)} />
              ))}
            </Group>
            <Group name="Tools">
              <Large icon="pile.columns" label="Pile plan" title="Opens Open Pile Plan Studio beside the model, with the load points, CPTs and foundation advice of this project to read into it" disabled={!project} onClick={() => openTool({ label: "Open Pile Plan Studio", url: PILE_PLAN_STUDIO, tool: "pileplan" })} />
              {project?.extensions.includes("planning4d") && <Large icon="resource.level" label="Planner" title="Opens Open Planner Studio beside the model, on the planning of the 4D planning (an empty one without). What it saves goes into the project, and its tasks are those of the 4D planning at once." disabled={!project} onClick={() => openPlanner(planningUrl())} />}
            </Group>
            {optionsTab && (
              <Group name="Project">
                <Large icon="ui.settings" label="Buyer options" title="Browse options by build number" onClick={() => setPage(optionsTab.page)} />
              </Group>
            )}
          </>
        )}
        {page !== "model" && (
          <Group name="View">
            <Large icon="view.isometric" label="Back to model" title="Return to the model" onClick={() => setPage("model")} />
            <Large icon="panel.left" label="Browser" title="Toggle project browser" on={!tree.narrow} onClick={() => tree.setNarrow(!tree.narrow)} />
          </Group>
        )}
        {page === "project" && project && (
          <Group name="Project">
            <Large icon="report.table-block" label="Reports" onClick={() => setPage("reports")} />
            {optionsTab && <Large icon="project.option-set" label="Buyer options" onClick={() => setPage(optionsTab.page)} />}
          </Group>
        )}
        {(page === "procedures" || page === "checking") && (
          <Group name="Show">
            <Large icon="validation.workspace" label="Procedures" title="The procedures and work packages of the project" on={page === "procedures"} onClick={() => setPage("procedures")} />
            <Large icon="ifc.compare-files" label="Checks" title="The checks of the models: clashes and rules" on={page === "checking"} onClick={() => setPage("checking")} />
          </Group>
        )}
        {page === "admin" && !me && atLeast(role, "beheerder") && (
          <Group name="Users">
            <Large icon="team.add" label="Add user" onClick={() => setUsers((all) => [...all, { id: `u${Date.now()}`, name: "New user", role: "kijker" }])} />
          </Group>
        )}
      </Ribbon>

      <RibbonTarget.Provider value={ribbonTarget}>
      <div className="content">
        {tree.narrow && (
          <button className="tree-rail" onClick={() => tree.setNarrow(false)} title="Show project browser" aria-label="Show project browser">
            <TreeIcon name="panel" /><span>Project</span>
          </button>
        )}
        <aside className={dragging ? "left-panel platform-left no-transition" : "left-panel platform-left"}
          hidden={tree.narrow} aria-label="Project browser" style={{ width: leftWidth }}>
          <TreeHeader tree={tree} />
          <div className="left-panel-body" ref={tree.body}>
            {failed && <p className="error">The projects could not be loaded: {failed}</p>}
            <div className="tree-settings" hidden={!tree.settings}>
              <label className="project-pick">
                <select value={projectId ?? ""} onChange={(e) => {
                  const next = projects.find((p) => p.id === e.target.value);
                  if (pdf) leaving(() => pickProject(next));
                  else pickProject(next);
                }} aria-label="Project">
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
            </div>

            {project && (
              <>
                {(!searching || modelHits > 0) && (
                  <>
                    <div className="left-panel-toolbar">
                      {title("models", "Models", modelHits)}
                      {!closed("models") && (
                        <button className="tree-group-toggle" aria-pressed={tree.byParty}
                          title="Group models by party" aria-label="Group models by party"
                          onClick={() => tree.setByParty(!tree.byParty)}>
                          <TreeIcon name="group" />
                        </button>
                      )}
                    </div>
                    <ul className={closed("models") ? "models folded" : "models"}>
                      {projectGroups.map((g) => {
                        const members = project.models.filter((m) => g.models.includes(m.id));
                        if (searching && !members.some(modelHit)) return null;
                        const on = members.filter((m) => shown.includes(m.id)).length;
                        return (
                          <li key={g.id} className="group">
                            <div className="group-row">
                              <button className="tree-group-toggle" aria-expanded={!closed("group:" + g.id)}
                                onClick={() => tree.fold("group:" + g.id)} aria-label={g.name}>
                                <TreeIcon name="arrow" />
                              </button>
                              <input
                                type="checkbox"
                                checked={members.length > 0 && on === members.length}
                                ref={(el) => el && (el.indeterminate = on > 0 && on < members.length)}
                                disabled={!ready || busy || members.length === 0}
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
                                <button className="x" title="Remove the group (its models stay)" aria-label={`Remove the group ${g.name}`} onClick={() => editGroups((list) => list.filter((x) => x.id !== g.id), `remove the group ${g.name}`)}>
                                  ×
                                </button>
                              )}
                            </div>
                            {!closed("group:" + g.id) && <ul>{members.map(modelLine)}</ul>}
                          </li>
                        );
                      })}
                      {!tree.byParty ? loose.map(modelLine) : [...new Set(loose.map(partyOf))].sort((x, y) => (x === "Unknown") - (y === "Unknown") || x.localeCompare(y)).map((party) => {
                        // while searching: the models that are found, and no party without one
                        const list = loose.filter((m) => partyOf(m) === party && modelHit(m));
                        if (list.length === 0) return null;
                        const key = `models:${party}`;
                        return (
                          <React.Fragment key={key}>
                            <li className="model-party">
                              <Branch tree={tree} id={key} label={party === "Unknown" ? "Not sorted yet" : party} count={list.length} />
                            </li>
                            {!closed(key) && list.map(modelLine)}
                          </React.Fragment>
                        );
                      })}
                    </ul>
                    {contributes && !searching && !closed("models") && (
                      <div className="tree-model-actions">
                        <label className="tree-link">
                          + Link model
                          <input type="file" aria-label="Link model" accept={FILES} onChange={(e) => pickedFile(e, (file) => linkFile(null, file))} />
                        </label>
                        <button className="bar-action" onClick={addGroup} title="Make a group to put models under">+ Group</button>
                      </div>
                    )}
                  </>
                )}
                <Views2d returnToModel={returnToModel} frame={frame} formatTarget={formatTarget} filter={searching ? hit : null} project={project} keep={keep} run={run} ready={ready && !busy} loaded={inViewer.length > 0} session={`${projectId}/${restart}/${inViewer.map((m) => m.file).join("|")}`} editable={contributes} drawing={drawing} setDrawing={setDrawing} text={noteText} setText={setNoteText} tagType={tagType} setTagType={(type) => { setTagType(type); if (drawing.tool?.startsWith("tag")) run("drawings", { action: "tool", tool: drawing.tool, tag_type: type })?.catch(() => {}); }} selection={selection} title={title("views2d", "2D views and sheets", sheetHits)} folded={Boolean(closed("views2d"))} onNote={setNote} onSaid={said} onShow={() => setPage("model")} />
                {(!searching || viewHits > 0) && (
                  <>
                    <div className="left-panel-toolbar">
                      {title("views", "Views", viewHits)}
                      <button hidden={closed("views")} className="bar-action" disabled={!ready || busy || !inModel} onClick={saveView} title="Keep how the view looks now">
                        + View
                      </button>
                    </div>
                    <ul className={closed("views") ? "viewlist folded" : "viewlist"}>
                      {hit("3D View") && (
                        <li className="navigation-view">
                          <button aria-current={inModel && page === "model" ? "page" : undefined}
                            disabled={!ready || busy} onClick={() => navigate3d()} title="Return to the 3D navigation camera">
                            <TreeIcon name="models" />3D View
                          </button>
                        </li>
                      )}
                      {ownViews.map((v, k) => hit(v.name) && (
                        <li key={`own${k}`}>
                          <button
                            onClick={() => {
                              navigate3d("set_camera", { eye: v.eye, target: v.target });
                              setFilters(v.filters ?? NO_FILTERS);
                            }}
                            title={v.filters && v.filters.works.length + v.filters.parties.length + (v.filters.colour ? 1 : 0) > 0 ? `The camera with its filters: ${v.filters.works.length} kinds of work and ${v.filters.parties.length} parties switched off` : "The camera of this view, with everything shown"}
                          >
                            {v.name}
                          </button>
                          <span className="by">{v.filters && v.filters.works.length + v.filters.parties.length + (v.filters.colour ? 1 : 0) > 0 ? "filtered · " : ""}{v.by}</span>
                          <button className="x" title="Remove the view" aria-label={`Remove the view ${v.name}`} onClick={() => editViews(ownViews.filter((_, i) => i !== k), `remove the view ${v.name}`)}>
                            ×
                          </button>
                        </li>
                      ))}
                      {fileViews.map((v) => hit(v.name) && (
                        <li key={`file${v.index}`}>
                          <button onClick={() => navigate3d("apply_view", { view: v.index })}>{v.name}</button>
                          <span className="by">{v.kind}</span>
                        </li>
                      ))}
                    </ul>
                  </>
                )}
                {/* the reports of the project: opened from here, kept on their own sheet */}
                {(!searching || reportHits > 0) && (
                  <>
                    <div className="left-panel-toolbar">
                      {title("reports", "Reports", reportHits)}
                      <button hidden={closed("reports") && page !== "reports"} className="bar-action" onClick={() => setPage(page === "reports" ? "model" : "reports")} title="The sheet of the reports: add one, set what it is, link it">
                        {page === "reports" ? "Close" : "Manage"}
                      </button>
                    </div>
                    <ul className={closed("reports") ? "links folded" : "links"}>
                      {project.reports.length === 0 && <li className="hint">No reports yet.</li>}
                      {project.reports.filter((r) => hit(r.title)).map((r) => (
                        <li key={r.id}>
                          <button className="link" disabled={!r.path} onClick={() => openReport(r)} title={[r.kind, r.program, r.status, r.date].filter(Boolean).join(" · ")}>
                            {r.title}
                          </button>
                          {(r.elements ?? []).length > 0 && (
                            <button className="in-pdf" onClick={() => showElements(r)} title="Shows the elements of the models this report is about">
                              3D
                            </button>
                          )}
                        </li>
                      ))}
                    </ul>
                  </>
                )}
                <BcfReports editable={contributes} keep={keep} project={project} run={run} ready={ready && !busy} title={title("bcf", "BCF reports")} folded={closed("bcf")} filter={hit} onNote={setNote} onSaid={said} onShow={() => setPage("model")} />
                <Drawings tree={tree} items={documents} onBox={setBoxed} project={project} run={run} ready={ready && !busy} session={`${projectId}/${restart}`} editable={contributes} keep={keep} onNote={setNote} onSaid={said} title={(count) => title("drawings", "Drawings in 3D", count)} folded={Boolean(closed("drawings"))} onPdf={openPdf} />
                {searching && modelHits + viewHits + sheetHits + reportHits + documents.length === 0 && <p className="hint" role="status">No results in this project.</p>}
                {documents.length > 0 && (
                  <Documents tree={tree} projectNumber={project.number} items={documents} selected={pdf?.url} onPdf={openPdf}
                    onParty={contributes ? (path, party) => keep(withDocument(project.source, path, { party }), { label: "the party of a document" }) : null}
                    onStatus={contributes ? (path, status) => keep(withDocument(project.source, path, { status }), { label: "the status of a document" }) : null} onShow={showElements} />
                )}
              </>
            )}
          </div>
        </aside>

        <PaneEdge hidden={tree.narrow} className={dragging ? "on" : ""} label="Width of the project pane" value={leftWidth} min={180} max={Math.max(306, Math.round(window.innerWidth * 0.6))} own={306} step={16} set={setLeftWidth} onMouseDown={dragLeft} />
        {/* while the edge is dragged the frames must not take the pointer */}
        {dragging && <div className="drag-shield" />}
        {/* the viewer stays in the page under the other tabs, so it keeps what it shows */}
        <main className="main-view view" hidden={page !== "model"}>
          {project && viewerStarted ? <iframe ref={frame} key={`${projectId}/${restart}`} src={VIEWER} title="Model" allow="fullscreen" /> : <div className="empty">Choose a project</div>}
          {visibility && (
            <div className="visibility" role="dialog" aria-label="Visibility" onKeyDown={(e) => e.key === "Escape" && setVisibility(false)}>
              <header>
                <span>Visibility</span>
                <button autoFocus onClick={() => setVisibility(false)}>Close</button>
              </header>
              <div className="visibility-body">
                <section>
                  <h3>In the view</h3>
                  {markerToggle}
                  <Tick label="Model origins" checked={display.model_origins} disabled={!ready} onChange={(v) => show({ model_origins: v })} />
                  <Tick label="Grid lines" checked={display.grid_lines} disabled={!ready} onChange={(v) => show({ grid_lines: v })} />
                  <Tick label="Grid dimensions" checked={display.grid_dimensions} disabled={!ready} onChange={(v) => show({ grid_dimensions: v })} />
                  <Tick label="Levels in 3D" checked={display.levels_3d} disabled={!ready} onChange={(v) => show({ levels_3d: v })} />
                  <Tick label="Ground grid" checked={display.grid} disabled={!ready} onChange={(v) => show({ grid: v })} />
                  <Tick label="Edges" checked={display.mode === "edges"} disabled={!ready} onChange={(v) => show({ mode: v ? "edges" : "solid" })} />
                  <Tick label={patterned ? `Surface patterns (${patterned.patterned?.length ?? 0} materials)` : "Surface patterns"} checked={patterns} disabled={!ready || Object.keys(surfacePatterns).length === 0} onChange={setPatterns} />
                  <label className="ribbon-number" title="How far the grid lines run past their ends to their bubbles (metres)">
                    <span>Grid extension</span>
                    <input type="number" min="0" max="50" step="0.5" value={display.grid_extension} disabled={!ready} onChange={(e) => show({ grid_extension: Math.max(0, Number(e.target.value) || 0) })} />
                    <span>m</span>
                  </label>
                </section>
                <LayerVisibility groups={layerGroups} disabled={!ready || busy} onToggle={toggleLayers}
                  renderOpacity={(entry, name) => {
                    const id = loaded.current[entry.index];
                    const key = id ?? entry.index;
                    return (
                      <label className="see-through">
                        <span>See-through</span>
                        <input type="range" min="0.1" max="1" step="0.05" disabled={busy}
                          aria-label={`How solid ${name} is drawn`} value={opacity[key] ?? 1}
                          onChange={(e) => {
                            const value = Number(e.target.value);
                            setOpacity((o) => ({ ...o, [key]: value }));
                            for (const model of id == null ? [entry.index] : linkIndices(loaded.current, id)) {
                              run("model_opacity", { model, opacity: value }).catch((err) => setNote(String(err.message ?? err)));
                            }
                          }} />
                        <span className="n">{Math.round((opacity[key] ?? 1) * 100)}%</span>
                      </label>
                    );
                  }} />
              </div>
            </div>
          )}
        </main>

        {page === "model" && (
          <aside className={`right-panel platform-right${pane === "properties" && !activeModel && cpt ? " wide" : ""}`}>
            <nav className="tabs" aria-label="Beside the model">
              <button aria-current={pane === "properties" || undefined} className={pane === "properties" ? "on" : ""} onClick={() => setPane("properties")}>
                Properties
              </button>
              <button aria-current={pane === "visibility" || undefined} className={pane === "visibility" ? "on" : ""} onClick={openVisibility}>
                Visibility
              </button>
              <button aria-current={pane === "filters" || undefined} className={pane === "filters" ? "on" : ""} onClick={() => setPane("filters")} title="What of the models shows: by kind of work and by party, and the colours of a value">
                Filters{filters.works.length + filters.parties.length + (filters.colour ? 1 : 0) > 0 ? " •" : ""}
              </button>
              <button aria-current={pane === "remarks" || undefined} className={pane === "remarks" ? "on" : ""} onClick={() => setPane("remarks")} title="What was written on the drawings and at places in the model, with the replies">
                Remarks{remarkCount > 0 ? ` (${remarkCount})` : ""}
              </button>
              {extensionPanes.map((p) => (
                <button key={p.pane} aria-current={pane === p.pane || undefined} className={pane === p.pane ? "on" : ""} onClick={() => setPane(p.pane)}>
                  {p.name}
                </button>
              ))}
              {analysis && (
                <button aria-current={pane === "analysis" || undefined} className={pane === "analysis" ? "on" : ""} onClick={() => setPane("analysis")}>
                  Analysis
                </button>
              )}
              {toCalc.length > 0 && (
                <button aria-current={pane === "calc" || undefined} className={pane === "calc" ? "on" : ""} onClick={() => setPane("calc")}>
                  To calculate ({toCalc.length})
                </button>
              )}
            </nav>
            {/* the filters stay in the page under the other tabs, so they keep what they show */}
            <ul className="viewlist filters" hidden={pane !== "filters"}>
              <WorkViews run={run} ready={ready && !busy && !comparison} shown={inViewer.map((m) => m.file).join("|")} hit={hit} onNote={setNote} off={filters} setOff={setFilters} parties={Object.fromEntries((project?.models ?? []).filter((m) => shown.includes(m.id)).map((m) => [decodeURIComponent(versionShown(m).file.split("/").pop()), partyOf(m)]))} />
            </ul>
            {/* the remarks stay in the page under the other tabs, so their pins stay in the 3D view */}
            {project && (
              <div hidden={pane !== "remarks"}>
                <Remarks project={project} pins={issueMarkers} setPins={setIssueMarkers} editable={contributes} keep={keep} run={run} ready={ready && !busy} selection={selection} user={user?.name ?? ""} onPdf={openPdf} onNote={setNote} onSaid={said} />
              </div>
            )}
            {extensionPanes.map((p) => pane === p.pane && project && <Safe key={p.pane} name={p.name}>{p.render({ project, editable: contributes, keep, run, ready: ready && !busy, selection, reloadModel })}</Safe>)}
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
            {pane === "properties" && comparison && <Compare key={comparison.key} outcome={comparison} busy={busy} onShow={showDifference} onClose={closeComparison} />}
            {pane === "properties" &&
              (activeModel ? (
                <ModelProperties key={activeModel.id} model={activeModel} version={versionShown(activeModel)}
                  party={partyOf(activeModel)} project={project} admin={atLeast(role, "beheerder")}
                  contributes={contributes} onSave={saveModelGit}
                  onStatus={activeModel.path ? (version, status) => keep(withVersionStatus(project.source, activeModel.path, version, status), { label: `the status of ${activeModel.name}` }) : null} />
              ) : count === 0 ? (
                <>
                  <p className="hint">Click an element in the model to see what it is.</p>
                  <CptList key={projectId} files={(project?.models ?? []).filter((m) => ready && shown.includes(m.id)).map((m) => versionShown(m).file).filter((file) => /[.]ifcx$/i.test(file))} run={run} ready={ready && !busy} />
                </>
              ) : (
                <>
                  <p className="picked">
                    {count === 1 ? "1 element selected" : `${count} elements selected`}
                    {selection.layer ? ` · ${selection.layer}` : ""}
                  </p>
                  {cpt && <Cpt cpt={cpt} onReport={(r) => openTool({ label: r.label, url: beside(r.path) })} onView={() => openTool({ label: `CPT ${cpt.name}`, cpt })} />}
                  {(linkedHere.length > 0 || (contributes && linkable.length > 0 && selectedGlobalId)) && (
                    <div className="el-reports">
                      {linkedHere.map((l) => (
                        <div key={l.key} className="el-report">
                          <button onClick={l.open} title={l.about.filter(Boolean).join(" · ")}>
                            {l.title}
                          </button>
                          {l.about[2] && <Dot status={l.about[2]} />}
                          {contributes && (
                            <button className="x" onClick={() => unlink(l.what, String(selectedGlobalId))} title="Take this element off it" aria-label={`Take this element off ${l.title}`}>
                              ×
                            </button>
                          )}
                        </div>
                      ))}
                      {contributes && linkable.length > linkedHere.length && (
                        <select value="" onChange={(e) => linkToSelection(linkable.find((l) => l.key === e.target.value).what)} aria-label="Link a report or document to what is selected">
                          <option value="">Link a report or document…</option>
                          {[["Reports", linkable.filter((l) => l.what.id)], ["Documents", linkable.filter((l) => !l.what.id)]].map(([name, list]) => (
                            <optgroup key={name} label={name}>
                              {list.filter((l) => !isLinked(l)).map((l) => (
                                <option key={l.key} value={l.key}>
                                  {l.title}
                                </option>
                              ))}
                            </optgroup>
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
            {pane === "visibility" && (
              <>
                <div className="issue-visibility">{markerToggle}</div>
                <LayerVisibility groups={layerGroups} disabled={!ready || busy} onToggle={toggleLayers} />
              </>
            )}
          </aside>
        )}

        {page === "project" && (
          <ProjectInfo
            project={project}
            editable={atLeast(role, "beheerder")}
            keep={keep}
          />
        )}
        {page === "communication" && project && <Communication key={project.id} initial={discussion} project={project} sync={sync}
          user={user?.name ?? ""} editable={contributes} keep={keep} openPdf={openPdf} />}
        {extensionTab && project && <Safe key={page} name={extensionTab.name}>{extensionTab.render({ project, sync, editable: contributes, keep, run, role, discuss, openPdf, openPlanner, reloadModel })}</Safe>}
        {!extensionTab && page.startsWith("ext:") && <Wait />}
        {page === "extensions" && <Extensions project={project} extensions={extensions} editable={atLeast(role, "beheerder")} onInstall={(id, on) => keep(withPlatform(project.source, { extensions: on ? [...new Set([...project.extensions, id])] : project.extensions.filter((x) => x !== id) }), { label: on ? "install an extension" : "remove an extension" })} />}
        {page === "reports" && project && <Reports project={project} editable={contributes} keep={keep} onPdf={openPdf} onShow={showElements} />}
        {page === "procedures" && project && <Procedures project={project} editable={contributes} keep={keep} />}
        {project && schedulesOpened && <Schedules active={page === "schedules"} project={project} editable={contributes} keep={keep} run={run} ready={ready && !busy} shownModels={inViewer.filter((m) => m.visible !== false).map((m) => m.file).join("|")} onShow={() => setPage("model")} />}
        {page === "ifcx" && <Ifcx key={project?.id} project={project} versionShown={versionShown} shortName={shortName} />}
        {page === "checking" && <Checking project={project} role={role} checks={checks} setChecks={setChecks} partyOf={partyOf} run={run} ready={ready && !busy} keep={keep} user={user?.name ?? ""} showElements={showElements} onShow={() => setPage("model")} />}
        {page === "admin" && me && atLeast(role, "beheerder") && <ServerUsers me={me} onNote={setNote} />}
        {page === "admin" && !me && atLeast(role, "beheerder") && <Admin users={users} setUsers={setUsers} current={user} onNote={setNote} />}
      </div>
      </RibbonTarget.Provider>

      </div>
      {split && (
        <>
          <PaneEdge className={dragging ? "tool-split on" : "tool-split"} label="Place of the model beside the other tool" value={splitAt} min={20} max={85} own={50} step={2} unit="percent for the model" set={setSplitAt} onMouseDown={dragSplit} />
          <div className="tool-b">
            {pdf && project ? (
              <PdfStudio key={pdf.url + "#" + (pdf.page || "")} file={pdf} files={project.links} editable={contributes} by={user.name} onRevision={(path, revision) => keep(withDocumentRevision(project.source, path, revision), { label: "a revision of a document" })} onClose={() => leaving(() => setPdf(null))} onNote={setNote} onSaid={said} />
            ) : (
            <>
            <Ribbon tab="tool" onTab={() => {}} tabs={[{ id: "tool", name: report.label }]}>
              <Group name="Document">
                {report.url && <Large icon="file.open" label="Open in a tab" onClick={() => window.open(report.url, "_blank", "noopener")} />}
                <Large icon="ui.close" label="Close" title="Closes this tool; the model takes the whole page again" onClick={() => openTool(null)} />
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

      <Note note={note} onClose={() => setNote(null)} />
      <div className="status-bar">
        <div className="status-bar-left">
          <div className="status-item">
            <span className="status-item-label">{note && !note.info ? "Error" : busy ? "Loading…" : ready || !viewerStarted ? "Ready" : "The viewer starts…"}</span>
          </div>
          <div className="status-separator" />
          <div className="status-item">
            <span className="status-item-label">{viewerStarted ? "Models shown:" : "Models linked:"}</span>
            <span className="status-item-value">{viewerStarted ? shown.length : project?.models.length ?? 0}</span>
          </div>
          <div className="status-separator" />
          <div className="status-item">
            <span className="status-item-label">Selected:</span>
            <span className="status-item-value">{count}</span>
          </div>
        </div>
        <div className="status-bar-right">
          {(project?.unsaved || drafts.length > 0) && (
            <div className="status-item unsaved" title={project?.unsaved ? "The server did not take the last changes of the project file: they are in this page until it is closed" : `Changed and not saved yet: ${drafts.join(", ")}`}>
              <span className="status-item-label">Not saved{drafts.length > 0 ? `: ${drafts.join(", ")}` : ""}</span>
              {project?.unsaved && <button onClick={() => downloadProject(project.file)}>Download the project file</button>}
            </div>
          )}
          <div className="status-item">
            <span className="status-item-label">{contributes && (page === "communication" || page === optionsTab?.page) ? "Project editing" : "View only"}</span>
          </div>
        </div>
      </div>
    </>
  );
}
