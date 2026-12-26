// Two changes to one project file, brought together: what this page changed and what was changed
// elsewhere since it read the file (another pane, another window, a colleague). Both are compared
// with the file they started from; what only one of them changed is taken from that one. Where
// both changed the same thing this page's change stands, and it is named, so that it can be said.

const plain = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

/** Whether two values of a JSON file are the same; the order of the keys of an object is not. */
export function same(a, b) {
  if (a === b) return true;
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((x, i) => same(x, b[i]));
  if (!plain(a) || !plain(b)) return false;
  const keys = Object.keys(a).filter((k) => a[k] !== undefined);
  return keys.length === Object.keys(b).filter((k) => b[k] !== undefined).length && keys.every((k) => same(a[k], b[k]));
}

// by what the things of a list are known
const KNOWN_BY = ["path", "id", "no", "globalId", "file", "url", "number", "version", "name"];

// the things of a list by what they are known by, or null when nothing tells them apart
function named(lists) {
  if (lists.every((list) => list.every((x) => typeof x === "string"))) return lists.every((list) => new Set(list).size === list.length) ? (x) => x : null;
  if (!lists.every((list) => list.every(plain))) return null;
  const key = KNOWN_BY.find((k) => lists.every((list) => list.every((x) => ["string", "number"].includes(typeof x[k]) && x[k] !== "") && new Set(list.map((x) => x[k])).size === list.length));
  return key ? (x) => x[key] : null;
}

// the order of `kept` things: that of the side that put them in another order, with what only the
// other side has after them
function inOrder(base, mine, theirs, kept) {
  const common = (list) => list.filter((k) => base.includes(k) && mine.includes(k) && theirs.includes(k));
  const [first, second] = same(common(mine), common(base)) ? [theirs, mine] : [mine, theirs];
  return [...new Set([...first, ...second])].filter((k) => kept.has(k));
}

function mergeKeyed(base, mine, theirs, where, conflicts) {
  const kept = new Map();
  for (const key of new Set([...mine.keys(), ...theirs.keys()])) {
    const value = merge(base.get(key), mine.get(key), theirs.get(key), [...where, key], conflicts);
    if (value !== undefined) kept.set(key, value);
  }
  return inOrder([...base.keys()], [...mine.keys()], [...theirs.keys()], kept).map((key) => [key, kept.get(key)]);
}

// a field that was never filled in and one that was left empty are no change
const blank = (v) => v === undefined || v === "";
const unchanged = (v, base) => same(v, base) || (blank(v) && blank(base));

function merge(base, mine, theirs, where, conflicts) {
  if (unchanged(mine, base)) return theirs;
  if (unchanged(theirs, base)) return mine;
  if (same(mine, theirs)) return mine;
  if (mine === undefined || theirs === undefined) {
    // taken away on one side and changed on the other: what was changed stays
    conflicts.push({ where, kept: mine === undefined ? "theirs" : "mine" });
    return mine ?? theirs;
  }
  if (plain(mine) && plain(theirs)) {
    const entries = (o) => new Map(Object.entries(plain(o) ? o : {}));
    return Object.fromEntries(mergeKeyed(entries(base), entries(mine), entries(theirs), where, conflicts));
  }
  if (Array.isArray(mine) && Array.isArray(theirs)) {
    const from = Array.isArray(base) ? base : [];
    const known = named([from, mine, theirs]);
    if (known) {
      const entries = (list) => new Map(list.map((x) => [known(x), x]));
      return mergeKeyed(entries(from), entries(mine), entries(theirs), where, conflicts).map(([, x]) => x);
    }
  }
  conflicts.push({ where, kept: "mine" });
  return mine;
}

/** One value of a project file, brought together the same way: a draft and the file it is of. */
export const mergeValue = (base, mine, theirs) => merge(base, mine, theirs, [], []);

// The nodes under a node, by the node they are and not by their name: the names count
// (`Report_2_...`), so two new reports may have the same one.
function mergeChildren(base = {}, mine = {}, theirs = {}, stays) {
  const targets = (o) => new Map(Object.entries(o).map(([name, path]) => [path, name]));
  const [b, m, t] = [targets(base), targets(mine), targets(theirs)];
  const here = (path) => {
    if (m.has(path) && t.has(path)) return true;
    return !b.has(path) || stays.has(path);
  };
  const kept = new Set([...m.keys(), ...t.keys()].filter(here));
  const out = {};
  for (const path of inOrder([...b.keys()], [...m.keys()], [...t.keys()], kept)) {
    const name = !m.has(path) || (t.has(path) && m.get(path) === b.get(path)) ? t.get(path) : m.get(path);
    let free = name;
    for (let n = 2; free in out; n += 1) free = `${name}_${n}`;
    out[free] = path;
  }
  return out;
}

/**
 * The project file with both changes: `mine` and `theirs`, each made from `base`. `conflicts`
 * names what both changed: `{ where: [node, attribute, ...], kept: "mine" | "theirs" }`.
 */
export function mergeProject(base, mine, theirs) {
  if (same(mine, base) || same(mine, theirs)) return { file: theirs, conflicts: [] };
  if (same(theirs, base)) return { file: mine, conflicts: [] };
  const conflicts = [];
  // a file may tell of one node in several places: each keeps its own
  const nodes = (file) => {
    const seen = new Map();
    return new Map((file.data ?? []).map((n) => {
      const at = seen.get(n.path) ?? 0;
      seen.set(n.path, at + 1);
      return [at ? `${n.path}#${at}` : n.path, n];
    }));
  };
  const [b, m, t] = [nodes(base), nodes(mine), nodes(theirs)];
  // the nodes one side took away and the other changed: they stay, and so does their place
  const stays = new Set([...b.keys()].filter((k) => m.has(k) !== t.has(k) && !same(b.get(k), m.get(k) ?? t.get(k))));
  const data = [];
  const kept = new Map();
  for (const key of new Set([...m.keys(), ...t.keys()])) {
    const parts = [b.get(key), m.get(key), t.get(key)];
    let node;
    if (parts[1] && parts[2]) {
      const [x, y, z] = parts.map((n) => ({ ...n, children: undefined }));
      node = merge(x, y, z, [key], conflicts);
      const children = mergeChildren(...parts.map((n) => n?.children), stays);
      node = { ...node };
      delete node.children;
      if (Object.keys(children).length) node.children = children;
    } else node = merge(...parts, [key], conflicts);
    if (node !== undefined) kept.set(key, node);
  }
  for (const key of inOrder([...b.keys()], [...m.keys()], [...t.keys()], kept)) data.push(kept.get(key));
  const rest = ({ data: _, ...others }) => others;
  return { file: { ...merge(rest(base), rest(mine), rest(theirs), [], conflicts), data }, conflicts };
}

/** What both changed, in words, each thing once. */
export function conflictText(conflicts, file) {
  const names = new Map((file.data ?? []).map((n) => [n.path, n.attributes?.["bsi::ifc::prop::Name"]]));
  const words = conflicts.map(({ where, kept }) => {
    const [node, ...inside] = where;
    const last = inside.filter((k) => k !== "attributes" && !String(k).includes("::")).map(String);
    const what = [names.get(node), ...last].filter(Boolean).join(", ") || inside.at(-1) || node;
    return `${what} (${kept === "mine" ? "yours kept" : "theirs kept"})`;
  });
  return [...new Set(words)].join("; ");
}
