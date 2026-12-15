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
 * the view), or whose name holds a word. `elements` are `{ id, ids: [..], name }`.
 */
export function elementsOf(link, elements) {
  const list = words(link).map((w) => w.toLowerCase());
  if (list.length === 0) return [];
  return elements.filter((e) => list.some((w) => e.ids.includes(w) || e.name.includes(w))).map((e) => e.id);
}

/**
 * What of the linked elements shows on `date`: built (their task is done), in progress (their task
 * runs), not yet (their task has not started). An element of more tasks follows the one that
 * builds it first: built once that one is done.
 */
export function stateOn(date, tasks, links, elements) {
  const first = new Map();
  for (const task of tasks) {
    for (const id of elementsOf(links[task.no], elements)) {
      const now = first.get(id);
      if (!now || task.start < now.start) first.set(id, task);
    }
  }
  const state = { built: [], busy: [], later: [] };
  for (const [id, task] of first) (date >= task.finish ? state.built : date >= task.start ? state.busy : state.later).push(id);
  return state;
}

/** The first and the last day of a planning. */
export const span = (tasks) => (tasks.length === 0 ? null : { from: tasks.reduce((d, t) => (t.start < d ? t.start : d), tasks[0].start), to: tasks.reduce((d, t) => (t.finish > d ? t.finish : d), tasks[0].finish) });

/** A day `n` days after `date`, and the days between two. */
export const addDays = (date, n) => new Date(Date.parse(`${date}T00:00:00Z`) + n * 86400000).toISOString().slice(0, 10);
export const daysBetween = (a, b) => Math.round((Date.parse(`${b}T00:00:00Z`) - Date.parse(`${a}T00:00:00Z`)) / 86400000);
