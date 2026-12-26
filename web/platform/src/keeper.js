// Keeps the project files where the server keeps them, one save after another. Before a file is
// written it is read again, and what was changed there in the meantime is kept (see merge.js): two
// changes shortly after each other, or two people in one project, do not write over each other. A
// server that names the state of a file (ETag) refuses a write over another state; then it is read
// and brought together once more. Without a server that keeps files nothing is lost either: the
// change stays in the page, and goes along with the next save that succeeds.

import { mergeProject, same } from "./merge.js";
import { current, isProjectNode } from "./schema.js";

const TRIES = 5;

/** What a refusal of a server says: its own words where it gives them. */
export async function refusal(answer) {
  const said = await answer.json().catch(() => null);
  return [said?.melding ?? `HTTP ${answer.status}`, said?.remedie].filter(Boolean).join(" ");
}

/** The keeper of the project files of this page; `ask` is the page's `fetch`. */
export function projectKeeper(ask = (...args) => fetch(...args)) {
  // per file: what the server was last known to have, what the page has, and the save that runs
  const files = new Map();
  const one = (address, base) => {
    if (!files.has(address)) files.set(address, { server: base, head: base, queue: Promise.resolve() });
    return files.get(address);
  };
  const inTurn = (entry, work) => {
    const done = entry.queue.then(work);
    entry.queue = done.catch(() => {});
    return done;
  };
  const read = async (address) => {
    const answer = await ask(address, { cache: "no-store" });
    if (!answer.ok) throw new Error(await refusal(answer));
    const file = current(await answer.json());
    if (!file.data.some(isProjectNode)) throw new Error("the project file could not be read");
    return { file, tag: answer.headers?.get?.("ETag") ?? null };
  };
  // what the page has and what the server has now, together in `entry`
  const bringTogether = async (entry, address) => {
    const fresh = await read(address);
    const both = mergeProject(entry.server, entry.head, fresh.file);
    const others = !same(fresh.file, entry.server);
    entry.server = fresh.file;
    entry.head = both.file;
    return { ...fresh, others, conflicts: both.conflicts };
  };

  return {
    /** What the page has of a file, or nothing when it never kept it. */
    head: (address) => files.get(address)?.head,

    /** Whether the page has changes of this file that the server did not take. */
    unsaved: (address) => {
      const entry = files.get(address);
      return Boolean(entry) && !same(entry.head, entry.server);
    },

    /**
     * Keeps `mine`, which was made from `base`. Gives `{ file, saved, others, conflicts, reason }`:
     * the file as it is now, whether the server took it (and why not), whether there was something
     * of others in it, and what both had changed. It never fails.
     */
    keep(address, base, mine) {
      const entry = one(address, base);
      return inTurn(entry, async () => {
        const own = mergeProject(base, mine, entry.head);
        entry.head = own.file;
        let others = false;
        const conflicts = [...own.conflicts];
        try {
          for (let n = 0; n < TRIES; n += 1) {
            const now = await bringTogether(entry, address);
            others ||= now.others;
            conflicts.push(...now.conflicts);
            if (same(entry.head, entry.server)) return { file: entry.head, saved: true, others, conflicts };
            const answer = await ask(address, {
              method: "PUT",
              headers: { "Content-Type": "application/json", ...(now.tag ? { "If-Match": now.tag } : {}) },
              body: JSON.stringify(entry.head, null, 2),
            });
            if (answer.ok) {
              entry.server = entry.head;
              return { file: entry.head, saved: true, others, conflicts };
            }
            if (answer.status !== 412) throw new Error(await refusal(answer));
          }
          throw new Error("others keep changing this project; save again in a moment");
        } catch (e) {
          return { file: entry.head, saved: false, others, conflicts, reason: String(e.message ?? e) };
        }
      });
    },

    /** Reads what others changed: the file as it is now, or null when nothing did. */
    look(address, base) {
      const entry = one(address, base);
      return inTurn(entry, async () => {
        const now = await bringTogether(entry, address).catch(() => null);
        return now?.others ? { file: entry.head, conflicts: now.conflicts } : null;
      });
    },
  };
}
