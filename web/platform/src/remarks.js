// The remarks of a project: what someone wrote on a drawing or at a place in the model, with the
// replies to it. A remark is kept in the project file as an issue the way BCF knows a topic (guid,
// type, status, title, author, date, description) with its comments (guid, author, date, comment),
// in a node of its own under `/issues`; its `openaec::links` say which document it remarks on and
// which elements it concerns. A remark on a drawing has its page and its place on it (PDF points);
// where that drawing is laid in the model, the remark stands there in 3D.

import { PROJECT } from "./schema.js";

const ISSUE = "openaec::issue";
const LINKS = "openaec::links";
const LABEL = "openaec::label";
// Archived correspondence stays out of drawing pins and BCF exports.
const MAIL = "openaec::correspondence";
export function readCommunication(file) {
  const root = file.data?.find((n) => n.attributes?.[PROJECT]);
  return [...(root?.attributes?.[MAIL] ?? []), ...readIssues(file)];
}

export function withCommunication(file, issues) {
  const updated = withIssues(file, issues.filter((i) => i.type !== "Email"));
  const root = updated.data.find((n) => n.attributes?.[PROJECT]);
  const mail = issues.filter((i) => i.type === "Email");
  if (mail.length) root.attributes = { ...root.attributes, [MAIL]: mail };
  return updated;
}
const ELEMENT = "/elements/";
/** Metres per PDF point (a 72nd of an inch). */
const POINT = 0.0254 / 72;
const copyComment = (c) => ({ guid: c.guid, author: c.author ?? "", date: c.date ?? "", comment: c.comment ?? "",
  ...(c.messageId ? { messageId: c.messageId } : {}) });
export const STATUSES = ["Open", "In progress", "Closed"];

export const guid = () => globalThis.crypto.randomUUID();
/** The day of a PDF date (`D:20241211093000+01'00'`) or of any date that starts with its day. */
export const dayOf = (text) => {
  const m = /^(?:D:)?(\d{4})-?(\d{2})-?(\d{2})/.exec(String(text ?? ""));
  return m ? `${m[1]}-${m[2]}-${m[3]}` : "";
};
const firstLine = (text) => { const line = String(text).split(/\r?\n/).map((l) => l.trim()).find(Boolean) ?? ""; return line.length > 70 ? `${line.slice(0, 69).trimEnd()}…` : line; };

/** The remarks of a project file, in the order they were written into it. */
export function readIssues(file) {
  return (file.data ?? []).filter((n) => n.attributes?.[ISSUE]).map((n) => {
    const i = n.attributes[ISSUE];
    const links = n.attributes[LINKS] ?? [];
    return {
      guid: i.guid, title: n.attributes[LABEL] ?? "", type: i.type ?? "Remark", status: i.status ?? "Open", author: i.author ?? "", date: i.date ?? "", description: i.description ?? "",
      ...(i.buyer ? { buyer: i.buyer } : {}),
      document: links.find((l) => l.relation === "remarks")?.target ?? "", page: i.page ?? null, at: i.at ?? null, world: i.world ?? null, ...(i.camera ? { camera: i.camera } : {}), source: i.source ?? null,
      elements: links.filter((l) => l.relation === "concerns" && String(l.target).startsWith(ELEMENT)).map((l) => String(l.target).slice(ELEMENT.length)),
      comments: (i.comments ?? []).map(copyComment),
    };
  });
}

/** The project file with these remarks: a node each under `/issues`, hung under the project. */
export function withIssues(file, issues) {
  const data = (file.data ?? []).filter((n) => !n.attributes?.[ISSUE] && n.path !== "/issues").map((n) => ({ ...n }));
  const k = data.findIndex((n) => n.attributes?.[PROJECT]);
  const root = { ...data[k], children: { ...(data[k].children ?? {}) } };
  delete root.children.Issues;
  const children = {};
  for (const i of issues) {
    const path = `/issues/${i.guid}`;
    children[i.guid] = path;
    data.push({
      path,
      attributes: {
        [LABEL]: i.title || firstLine(i.description),
        [ISSUE]: { guid: i.guid, type: i.type ?? "Remark", status: i.status ?? "Open", author: i.author ?? "", date: i.date ?? "", description: i.description ?? "", ...(i.page ? { page: i.page } : {}), ...(i.at ? { at: i.at } : {}), ...(i.world ? { world: i.world } : {}), ...(i.camera ? { camera: i.camera } : {}), ...(i.source ? { source: i.source } : {}), ...(i.buyer ? { buyer: i.buyer } : {}), comments: (i.comments ?? []).map(copyComment) },
        [LINKS]: [...(i.document ? [{ relation: "remarks", target: i.document }] : []), ...(i.elements ?? []).map((e) => ({ relation: "concerns", target: ELEMENT + e }))],
      },
    });
  }
  if (issues.length) { root.children.Issues = "/issues"; data.push({ path: "/issues", attributes: { [LABEL]: "Remarks" }, children }); }
  if (Object.keys(root.children).length === 0) delete root.children;
  data[k] = root;
  return { ...file, data };
}

/** Whether a markup of a PDF is a remark someone wrote: it has words, and is not a text the drawing program left, nor only a date or a number. */
const written = (m) => {
  const text = String(m.text ?? "").trim();
  return text !== "" && !/SHX Text/i.test(m.author ?? "") && m.kind !== "Stamp" && !/^[\d\s.,:/+-]+$/.test(text);
};

/**
 * The remarks among the markups of a document (a PDF of the project, by its path in the project
 * file). A markup is `{ page, kind, rect: [x0, y0, x1, y1], text, author, date, id, replyTo }` as
 * a PDF reader gives its annotations. A markup that answers another becomes a comment of that
 * one's remark. A remark knows the markup it came from, so reading a document again adds nothing.
 */
export function fromMarkups(document, markups) {
  const issues = new Map();
  for (const m of markups.filter((m) => !m.replyTo && written(m))) {
    issues.set(m.id, {
      guid: guid(), title: firstLine(m.text), type: "Remark", status: "Open", author: m.author ?? "", date: dayOf(m.date), description: String(m.text).trim(), document, page: m.page,
      at: [(m.rect[0] + m.rect[2]) / 2, (m.rect[1] + m.rect[3]) / 2].map((v) => Math.round(v * 10) / 10), world: null, source: { kind: "pdf-markup", markup: `${m.page}:${m.id}` }, elements: [], comments: [],
    });
  }
  for (const m of markups.filter((m) => m.replyTo && String(m.text ?? "").trim())) {
    let to = m.replyTo;
    for (let hops = 0; hops < 20 && !issues.has(to); hops += 1) to = markups.find((o) => o.id === to)?.replyTo;
    issues.get(to)?.comments.push({ guid: guid(), author: m.author ?? "", date: dayOf(m.date), comment: String(m.text).trim() });
  }
  return [...issues.values()];
}

// what a remark is known by: the markup of a document, what a check found, or itself
const keyOf = (i) => (i.source?.kind === "pdf-markup" ? `${i.document}#${i.source.markup}` : i.source?.key ? `${i.source.kind}:${i.source.key}` : i.guid);

/** `issues` with those of `more` it does not hold yet: a remark of a markup is known by its document and markup. */
export function merged(issues, more) {
  const key = keyOf;
  const known = new Set(issues.map(key));
  return [...issues, ...more.filter((i) => !known.has(key(i)))];
}

/**
 * `issues` with what a check or a BCF file brings: what is new is added, what is known is brought
 * up to date and keeps its replies. Found again after it was closed, it is open again; a topic of
 * a BCF file brings its status and the replies that are not there yet. Gives how many of each.
 */
export function broughtIn(issues, more) {
  const known = new Map(issues.map((i) => [keyOf(i), i]));
  const news = [];
  const changed = new Map();
  for (const m of more) {
    const was = changed.get(keyOf(m)) ?? known.get(keyOf(m));
    if (!was) {
      known.set(keyOf(m), m);
      news.push(m);
      continue;
    }
    const said = new Set(was.comments.map((c) => c.guid));
    const text = new Set(was.comments.map((c) => `${c.author} ${c.comment}`));
    const comments = [...was.comments, ...m.comments.filter((c) => !said.has(c.guid) && !text.has(`${c.author} ${c.comment}`))];
    const now = m.source?.key
      ? { ...was, title: m.title, description: m.description, elements: m.elements, status: was.status === "Closed" ? "Open" : was.status }
      : { ...was, comments, status: m.status, elements: [...new Set([...was.elements, ...m.elements])] };
    if (JSON.stringify(now) !== JSON.stringify(was)) changed.set(keyOf(m), now);
  }
  const all = [...issues, ...news].map((i) => changed.get(keyOf(i)) ?? i);
  return { issues: all, added: news.length, updated: [...changed.keys()].filter((k) => issues.some((i) => keyOf(i) === k)).length };
}

const STATUS_OF = (status) => (/clos|resolv|done|opgelost|gesloten/i.test(status) ? "Closed" : /progress|active|bezig|assigned/i.test(status) ? "In progress" : "Open");

/** The topics of a BCF file (as readBcf gives them) as remarks, each still the topic it was. */
export const fromBcf = (topics) => topics.map((t) => {
  const { eye, direction, components = [] } = t.viewpoint ?? {};
  const camera = [eye, direction].every((v) => v?.length === 3 && v.every(Number.isFinite)) ? { eye, direction } : null;
  return {
    guid: t.guid, title: t.title || firstLine(t.description), type: t.type || "Remark", status: STATUS_OF(t.status), author: t.author, date: t.date, description: t.description || t.title, document: "", page: null, at: null, world: null,
    ...(camera ? { camera } : {}), source: { kind: "bcf" }, elements: [...new Set(components)],
    comments: t.comments.map((c) => ({ guid: c.guid || guid(), author: c.author, date: c.date, comment: c.text })),
  };
});

/** `issues` with a reply to one of them. */
export const replied = (issues, to, author, comment, date) => issues.map((i) => (i.guid === to ? { ...i, comments: [...i.comments, { guid: guid(), author, date, comment }] } : i));

/**
 * Where a remark stands in the model: the place it was given by hand, else its place on its
 * drawing where its page of that drawing is laid in the model (`placement.page`, the first without). `placement` is how the
 * drawing lies: `{ scale, offset: [x, y], turned: [x, y, z] degrees, height }`, `elevation` the
 * height of its level. As the viewer lays a drawing: turned about x, then y, then z.
 */
export function worldOf(issue, placement, elevation = 0) {
  if (issue.world) return issue.world;
  if (!placement || !issue.at || (issue.page ?? 1) !== (placement.page ?? 1)) return null;
  const [rx, ry, rz] = (placement.turned ?? [0, 0, 0]).map((d) => (d * Math.PI) / 180);
  let [x, y, z] = [issue.at[0] * POINT * (placement.scale ?? 100), issue.at[1] * POINT * (placement.scale ?? 100), 0];
  [y, z] = [y * Math.cos(rx) - z * Math.sin(rx), y * Math.sin(rx) + z * Math.cos(rx)];
  [x, z] = [x * Math.cos(ry) + z * Math.sin(ry), -x * Math.sin(ry) + z * Math.cos(ry)];
  [x, y] = [x * Math.cos(rz) - y * Math.sin(rz), x * Math.sin(rz) + y * Math.cos(rz)];
  return [x + (placement.offset?.[0] ?? 0), y + (placement.offset?.[1] ?? 0), z + elevation + (placement.height ?? 0)].map((v) => Math.round(v * 1000) / 1000);
}
