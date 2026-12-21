// The planning of a project as the 4D extension reads it: the tasks with their number, name,
// start and finish, from the file a planning program writes (IFC with IfcTask and IfcTaskTime, as
// Open Planner Studio saves; or a CSV with the columns number, name, start, finish), and what of
// the model is built on a day.

/** The arguments of an IFC entity, split at the commas outside brackets and strings. */
function args(text) {
  const out = [];
  let depth = 0, cur = "", str = false;
  for (const ch of text) {
    if (ch === "'") str = !str;
    if (!str && ch === "(") depth += 1;
    if (!str && ch === ")") depth -= 1;
    if (!str && ch === "," && depth === 0) { out.push(cur.trim()); cur = ""; } else cur += ch;
  }
  out.push(cur.trim());
  return out;
}
const text = (v) => (v && v.startsWith("'") ? v.slice(1, -1).replace(/''/g, "'").replace(/\\X2\\([0-9A-F]+)\\X0\\/g, (_, hex) => String.fromCodePoint(...hex.match(/.{4}/g).map((h) => parseInt(h, 16)))) : "");
const day = (v) => (/^\d{4}-\d{2}-\d{2}/.test(v ?? "") ? v.slice(0, 10) : "");

/** The tasks of an IFC planning: every IfcTask that has a time, in the order of the file. */
export function tasksOfIfc(ifc) {
  const times = new Map();
  for (const m of ifc.matchAll(/^#(\d+)\s*=\s*IFCTASKTIME\((.*)\);\s*$/gm)) {
    const a = args(m[2]);
    // the dates as they were computed (early start and finish), else as they were given
    times.set(m[1], { start: day(text(a[7])) || day(text(a[5])), finish: day(text(a[8])) || day(text(a[6])) });
  }
  const tasks = [];
  for (const m of ifc.matchAll(/^#(\d+)\s*=\s*IFCTASK\((.*)\);\s*$/gm)) {
    const a = args(m[2]);
    const time = times.get((a[11] ?? "").replace("#", ""));
    if (!time?.start || !time.finish) continue;
    tasks.push({ no: text(a[5]) || String(tasks.length + 1), name: text(a[2]), start: time.start, finish: time.finish, milestone: a[9] === ".T." });
  }
  return tasks;
}

/** The tasks of a CSV: number, name, start, finish (dates as 2027-03-01 or 01-03-2027), with or without a header. */
export function tasksOfCsv(csv) {
  const date = (v) => {
    const t = String(v ?? "").trim();
    const m = /^(\d{1,2})[-/.](\d{1,2})[-/.](\d{4})$/.exec(t);
    return m ? `${m[3]}-${m[2].padStart(2, "0")}-${m[1].padStart(2, "0")}` : day(t);
  };
  const tasks = [];
  for (const line of String(csv).split(/\r?\n/)) {
    const cells = line.split(line.includes(";") ? ";" : ",").map((c) => c.trim().replace(/^"|"$/g, ""));
    const [start, finish] = [date(cells[2]), date(cells[3])];
    if (cells.length < 4 || !start || !finish) continue;
    tasks.push({ no: cells[0], name: cells[1], start, finish, milestone: start === finish });
  }
  return tasks;
}

/** The tasks of a planning file, by what it holds. */
export const tasksOf = (name, content) => (/[.]ifc$/i.test(name) || /IFCTASK\(/.test(content) ? tasksOfIfc(content) : tasksOfCsv(content));

/** The words a task is linked by: ids and parts of names, split at commas and line ends. */
export const words = (link) => String(link ?? "").split(/[,;\n]/).map((w) => w.trim()).filter(Boolean);

/**
 * The elements of a task: those whose id is one of the words (GlobalId, tag, id in the file, id in
 * the view), whose class is one, or whose name holds one. A word with a minus before it takes
 * out the elements it finds. `elements` are `{ id, ids: [..], name, cls }`.
 */
export function elementsOf(link, elements) {
  const list = words(link).map((w) => w.toLowerCase());
  const [take, leave] = [list.filter((w) => !w.startsWith("-")), list.filter((w) => w.startsWith("-")).map((w) => w.slice(1).trim()).filter(Boolean)];
  if (take.length === 0) return [];
  const found = (e, w) => e.ids.includes(w) || e.name.includes(w) || e.cls === w;
  return elements.filter((e) => take.some((w) => found(e, w)) && !leave.some((w) => found(e, w))).map((e) => e.id);
}

/** What a task does with its elements. */
export const KINDS = [
  ["build", "Builds"],
  ["temporary", "Temporary"],
  ["remove", "Removes"],
];

/**
 * What of the linked elements shows on `date`: built (their task is done), in progress (their task
 * runs), not yet (their task has not started), or gone again. An element of more tasks follows the
 * one that builds it first: built once that one is done.
 *
 * `kinds` says per task what it does (`build` without): a `temporary` task has its elements
 * only while it runs (a formwork that is struck with it, a truck, a crane); a task that
 * `remove`s takes its elements away: they are there until it starts (from the first day, or
 * from the task that builds them), in progress while it runs, and gone when it is done.
 *
 * `uses` says per task what it works with (the pile rig, a truck, the crane): those elements are
 * there only while a task that uses them runs, in their own colours (`used`); a machine of more
 * tasks comes back with each of them.
 */
export function stateOn(date, tasks, links, elements, kinds = {}, uses = {}) {
  const made = new Map();
  const removed = new Map();
  const working = new Map();
  for (const task of tasks) for (const id of elementsOf(uses[task.no], elements)) working.set(id, [...(working.get(id) ?? []), task]);
  for (const task of tasks) {
    const into = kinds[task.no] === "remove" ? removed : made;
    for (const id of elementsOf(links[task.no], elements)) {
      const now = into.get(id);
      if (!now || task.start < now.start) into.set(id, task);
    }
  }
  const state = { built: [], busy: [], later: [], gone: [], used: [] };
  for (const [id, by] of working) {
    if (by.some((t) => t.start <= date && date < t.finish)) state.used.push(id);
    else (by.every((t) => date < t.start) ? state.later : state.gone).push(id);
  }
  for (const id of new Set([...made.keys(), ...removed.keys()])) {
    if (working.has(id)) continue;
    const [by, off] = [made.get(id), removed.get(id)];
    if (off && date >= off.finish) state.gone.push(id);
    else if (off && date >= off.start) state.busy.push(id);
    else if (!by) state.built.push(id);
    else if (date < by.start) state.later.push(id);
    else if (date < by.finish) state.busy.push(id);
    else (kinds[by.no] === "temporary" ? state.gone : state.built).push(id);
  }
  return state;
}

/** The day `n` working days (Monday to Friday) after `date`, counting `date` when it is one. */
export function afterWorkingDays(date, n) {
  let t = Date.parse(`${date}T00:00:00Z`);
  const works = () => ![0, 6].includes(new Date(t).getUTCDay());
  while (!works()) t += 86400000;
  for (let left = n; left > 0; ) {
    t += 86400000;
    if (works()) left -= 1;
  }
  return new Date(t).toISOString().slice(0, 10);
}

/**
 * The steps of building a foundation and what stands on it, in their order, each with its
 * working days, what it does and what it is linked to: the classes of the model, and the aids
 * made of the piles and footings (`construction_aids` of the viewer) by a part of their names.
 */
export const sequence = (piles = "ifcpile", footings = "ifcfooting") => [
  { name: "Piling", days: 10, link: `${piles}, pile overlength, starter bars`, uses: "pile rig, truck with piles" },
  { name: "Cutting the pile heads", days: 3, kind: "remove", link: "pile overlength", uses: "excavator" },
  { name: "Reinforcement cages", days: 5, link: "cage ", uses: "truck with cages, mobile crane" },
  { name: "Formwork", days: 4, link: "formwork", uses: "truck with formwork" },
  { name: "Pouring the foundation", days: 2, link: footings, uses: "truck mixer, concrete pump" },
  { name: "Striking the formwork", days: 2, kind: "remove", link: "formwork", uses: "truck with formwork" },
  { name: "Sewer under the floor", days: 5, link: "sewer pipe", uses: "excavator" },
  { name: "Laying the floors", days: 5, link: "ifcslab, -funderingspaal, -pile", uses: "truck with floor slabs, mobile crane" },
  { name: "Walls and frame", days: 15, link: "ifcwall, ifcwallstandardcase, ifccurtainwall, ifccolumn, ifcbeam, ifcmember, ifcplate", uses: "mobile crane" },
  { name: "Roof", days: 10, link: "ifcroof", uses: "mobile crane" },
  { name: "Finishes and services", days: 20, link: "ifcdoor, ifcwindow, ifccovering, ifcstair, ifcrailing, drain pipe, ifcpipesegment, ifcpipefitting, ifcductsegment, ifcductfitting, ifcflowsegment, ifcflowfitting, ifcsanitaryterminal, ifcflowterminal, ifcenergyconversiondevice, ifcbuildingelementproxy, ifcfurnishingelement" },
];
export const SEQUENCE = sequence();

/** The sequence as a planning from `start`: tasks one after the other, their links, kinds and equipment. */
export function sequenceFrom(start, steps = SEQUENCE) {
  const tasks = [];
  const links = {};
  const kinds = {};
  const uses = {};
  let at = afterWorkingDays(start, 0);
  steps.forEach((step, k) => {
    const no = String(k + 1);
    const finish = afterWorkingDays(at, step.days - 1);
    tasks.push({ no, name: step.name, start: at, finish: afterWorkingDays(finish, 1), milestone: false });
    links[no] = step.link;
    if (step.kind) kinds[no] = step.kind;
    if (step.uses) uses[no] = step.uses;
    at = afterWorkingDays(finish, 1);
  });
  return { tasks, links, kinds, uses };
}

/** The machines of a site, by the names the viewer makes them under (`construction_aids`). */
export const MACHINES = ["Pile rig", "Excavator", "Truck with piles", "Mobile crane", "Truck with cages", "Truck with formwork", "Truck mixer", "Concrete pump", "Truck with floor slabs"];

/** Where the ray of a click (`origin`, `direction`) meets the level `z`: [x, y], or null when it does not. */
export function onLevel(origin, direction, z) {
  const t = (z - origin[2]) / direction[2];
  return Number.isFinite(t) && t > 0 ? [origin[0] + direction[0] * t, origin[1] + direction[1] * t] : null;
}

/** The first and the last day of a planning. */
export const span = (tasks) => (tasks.length === 0 ? null : { from: tasks.reduce((d, t) => (t.start < d ? t.start : d), tasks[0].start), to: tasks.reduce((d, t) => (t.finish > d ? t.finish : d), tasks[0].finish) });

/** A day `n` days after `date`, and the days between two. */
export const addDays = (date, n) => new Date(Date.parse(`${date}T00:00:00Z`) + n * 86400000).toISOString().slice(0, 10);
export const daysBetween = (a, b) => Math.round((Date.parse(`${b}T00:00:00Z`) - Date.parse(`${a}T00:00:00Z`)) / 86400000);
