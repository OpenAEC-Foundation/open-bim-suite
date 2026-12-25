// The 2D views and sheets of a project in its project file: the nodes the viewer writes them as
// (`o3v::view::plan`, `o3v::view::section`, `o3v::sheet`, with their dimensions, texts and tags,
// under one node `o3v::drawings`), kept among the nodes of the IFCX file and hung under the
// project.

import { PROJECT } from "./schema.js";

const mine = (node) => Object.keys(node.attributes ?? {}).some((key) => key.startsWith("o3v::") && key !== PROJECT);
const sorted = (value) => (Array.isArray(value) ? value.map(sorted) : value && typeof value === "object" ? Object.fromEntries(Object.keys(value).sort().map((k) => [k, sorted(value[k])])) : value);

/** The nodes of the 2D views and sheets of a project file, as the viewer takes them over. */
export const readDrawingNodes = (file) => (file.data ?? []).filter(mine);

/** Whether two lists of such nodes say the same, whatever the order of their keys. */
export const sameNodes = (a, b) => JSON.stringify(sorted(a)) === JSON.stringify(sorted(b));

/** The project file with these nodes for its 2D views and sheets, in the place of those it had. */
export function withDrawingNodes(file, nodes) {
  const data = (file.data ?? []).filter((n) => !mine(n)).map((n) => ({ ...n }));
  const k = data.findIndex((n) => n.attributes?.[PROJECT]);
  const root = { ...data[k], children: { ...(data[k].children ?? {}) } };
  delete root.children.Drawings;
  const top = nodes.find((n) => n.attributes?.["o3v::drawings"]);
  if (top) root.children.Drawings = top.path;
  if (Object.keys(root.children).length === 0) delete root.children;
  data[k] = root;
  return { ...file, data: [...data, ...nodes] };
}
