// Two versions of a model side by side: what the newer has that the older does not, what is gone
// and what changed. An element is known by its GlobalId (its number in the file changes from one
// version to the next), and compared by its properties and its outer size, to the millimetre. The
// suite's Validator does it with the whole shape; a change that keeps the outer size is not seen here.

// what follows from where an element lies in a file or in the federation, not from what it is
const LOCAL = new Set(["ExpressId", "SourceModel", "Discipline", "Party"]);
const MM = 0.001;

export const COLOURS = { added: [70, 160, 90], removed: [205, 70, 60], changed: [235, 150, 40] };

/** Every element of the models in the view, with its properties and its box. */
async function elements(run) {
  const all = [];
  for (;;) {
    const answer = await run("find_elements", { details: true, limit: 1000, offset: all.length });
    const list = answer?.elements ?? [];
    all.push(...list.map((e) => ({ id: e.id, props: e.properties ?? {}, box: e.bounds?.min ? [...e.bounds.min, ...e.bounds.max] : null })));
    if (!answer?.truncated || list.length === 0) return all;
  }
}

const differs = (a, b) => {
  const names = new Set([...Object.keys(a.props), ...Object.keys(b.props)]);
  const what = [...names].filter((n) => !LOCAL.has(n) && String(a.props[n] ?? "") !== String(b.props[n] ?? ""));
  // (a hair over, for what is rounded on the way)
  const moved = Boolean(a.box) !== Boolean(b.box) || (a.box ?? []).some((v, k) => Math.abs(v - b.box[k]) > MM * 1.01);
  return moved ? ["Place or size", ...what] : what;
};

/** What differs between the elements of an older version and those of a newer one. */
export function compared(before, after) {
  const known = (list) => new Map(list.filter((e) => e.props.GlobalId).map((e) => [String(e.props.GlobalId), e]));
  const [old, now] = [known(before), known(after)];
  const of = (globalId, e, what = []) => ({ globalId, id: e.id, name: String(e.props.Name || e.props.name || globalId), type: String(e.props.IfcType ?? e.props.category ?? ""), what });
  const added = [...now].filter(([g]) => !old.has(g)).map(([g, e]) => of(g, e));
  const removed = [...old].filter(([g]) => !now.has(g)).map(([g, e]) => of(g, e));
  const both = [...now].filter(([g]) => old.has(g)).map(([g, e]) => of(g, e, differs(old.get(g), e)));
  const changed = both.filter((e) => e.what.length > 0);
  return { added, removed, changed, same: both.length - changed.length, unmatched: [...before, ...after].filter((e) => !e.props.GlobalId).length };
}

// a command over many elements; the viewer names the one it cannot do it for, which is left out
async function without(ids, act) {
  let left = ids;
  for (let tries = 0; left.length > 0 && tries < 500; tries += 1) {
    try {
      return await act(new Set(left));
    } catch (e) {
      const named = /^(\d+) is /.exec(String(e.message ?? e));
      if (!named) throw e;
      left = left.filter((id) => String(id) !== named[1]);
    }
  }
  return null;
}

/**
 * Compares two models that are in the view, by their numbers there, and shows it: what is new,
 * gone and changed in colour, the rest faint; of the older only what is gone.
 */
export async function sideBySide(run, older, newer) {
  await apart(run);
  const { models } = await run("list_models");
  const [before, after] = [models[older]?.file, models[newer]?.file];
  if (!before || !after) throw new Error("the two versions are not both in the view");
  if (before === after) throw new Error(`both versions are a file named ${after}, so their elements cannot be told apart`);
  const all = await elements(run);
  const of = (file) => all.filter((e) => e.props.SourceModel === file);
  const old = of(before);
  const result = compared(old, of(after));
  if (result.added.length + result.removed.length + result.changed.length + result.same === 0) throw new Error("the elements of these versions have no GlobalId to know them by");
  const gone = new Set(result.removed.map((e) => e.id));
  await without(old.map((e) => e.id).filter((id) => !gone.has(id)), (ids) => run("hide_elements", { ids: [...ids] }));
  const kinds = Object.keys(COLOURS);
  await without(kinds.flatMap((k) => result[k].map((e) => e.id)), (ids) => run("color_elements", {
    colors: kinds.map((k) => ({ ids: result[k].map((e) => e.id).filter((id) => ids.has(id)), color: COLOURS[k] })).filter((c) => c.ids.length > 0),
    ghost: { keep: [...ids], opacity: 0.12 },
  }));
  return result;
}

/** The view as it was: no colours, and what was hidden back. */
export async function apart(run) {
  await run("color_elements", { reset: true });
  await run("show_all_elements");
}
