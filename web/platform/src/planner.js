// Open Planner Studio beside the model. The planner runs as its build for a site, in a frame of
// this page, and opens and saves through what the page offers it (`window.openaecHost`, the host
// contract of the planner): the planning files among the documents of the project. What it saves
// goes into the project's folder, and the page reads the tasks of it again for the 4D planning.

/** Built with base /tools/planner-studio/ into public/tools/ (see README.md). */
export const PLANNER_STUDIO = "/tools/planner-studio/index.html";
/** What the planner opens, by the end of a file's name. */
export const PLANNING_FILE = /[.](ifc|csv|xml|mpp|xer)$/i;

/** The version of a file: a number of what it holds, so the same bytes are the same version. */
export function versionOf(bytes) {
  let h = 0x811c9dc5;
  for (const b of bytes) h = Math.imul(h ^ b, 0x01000193) >>> 0;
  return `${bytes.length}-${h.toString(16).padStart(8, "0")}`;
}

const failed = (message, code) => Object.assign(new Error(message), { code });

/**
 * The storage the planner asks of its host, over the files of a project:
 * - `files()` gives them as `{ id, name }`;
 * - `read(id)` the bytes of one (null when it is not there);
 * - `write(name, bytes, id)` keeps it (a new file without `id`) and gives its id.
 * A save on a version that is no longer the newest is refused as a conflict.
 */
export function plannerStorage({ files, read, write }) {
  const named = async (id) => (await files()).find((f) => f.id === id)?.name ?? decodeURIComponent(String(id).split("/").pop());
  return {
    async list(query) {
      const wanted = (query?.extensions ?? []).map((e) => String(e).toLowerCase());
      return (await files()).filter((f) => wanted.length === 0 || wanted.includes(f.name.split(".").pop().toLowerCase())).map((f) => ({ id: f.id, name: f.name }));
    },
    async open(id) {
      const bytes = await read(id);
      if (!bytes) throw failed("This planning is no longer among the files of the project.", "not-found");
      return { file: { id, name: await named(id), version: versionOf(bytes), size: bytes.length }, data: bytes };
    },
    async save({ id, name, data, baseVersion }) {
      const bytes = new Uint8Array(typeof data === "string" ? new TextEncoder().encode(data) : await data.arrayBuffer());
      if (id && baseVersion) {
        const now = await read(id);
        if (now && versionOf(now) !== baseVersion) throw failed("The planning was saved by someone else in the meantime.", "conflict");
      }
      const kept = await write(name, bytes, id);
      return { id: kept, name, version: versionOf(bytes), size: bytes.length, modified: new Date().toISOString() };
    },
    async versions(id) {
      const bytes = await read(id);
      return bytes ? [{ version: versionOf(bytes), label: "1" }] : [];
    },
  };
}

/** The working days (Monday to Friday) from `start` to `finish`, both counted; at least one. */
export function workingDays(start, finish) {
  const day = (text) => Date.parse(`${text}T00:00:00Z`);
  let n = 0;
  for (let t = day(start); t <= day(finish); t += 86400000) if (![0, 6].includes(new Date(t).getUTCDay())) n += 1;
  return Math.max(1, n);
}

/**
 * The tasks of a 4D planning as the CSV the planner reads whole (its own column names): number,
 * name, duration in working days, start and finish. For a planning that is no file of the
 * planner yet (a list of tasks from another program): its names and durations then come along.
 */
export function plannerCsv(tasks) {
  const cell = (v) => (/[;"\n]/.test(String(v)) ? `"${String(v).replace(/"/g, '""')}"` : String(v));
  return ["WBS;Name;Duration;Start;Finish", ...tasks.map((t) => [t.no, t.name, workingDays(t.start, t.finish), t.start, t.finish].map(cell).join(";"))].join("\r\n") + "\r\n";
}
