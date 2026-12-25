// One path can have contributions from multiple rows. Index them without changing the source.
export function indexGraph(file, models = [], shortName = (name) => name) {
  const nodes = new Map();
  const edges = new Set();
  for (const [i, row] of (file?.data ?? []).entries()) {
    const id = row.path ?? `[${i}]`;
    if (!nodes.has(id)) nodes.set(id, { id, rows: [], attrs: {}, out: [], incoming: [] });
    const node = nodes.get(id);
    node.rows.push(row);
    Object.assign(node.attrs, row.attributes);
  }
  function link(from, to, kind, key) {
    if (!to) return;
    const id = JSON.stringify([String(from.id), String(to.id), kind, key]);
    if (edges.has(id)) return;
    edges.add(id);
    from.out.push({ kind, key, node: to });
    to.incoming.push({ kind, key, node: from });
  }
  for (const node of [...nodes.values()]) {
    const { attrs, rows } = node;
    const project = attrs["o3v::project"] ?? attrs["openaec::project"];
    node.type = attrs["bsi::ifc::class"]?.code ?? (project ? "Project" : "Node");
    const name = attrs["bsi::ifc::prop::Name"] ?? attrs["bsi::ifc::prop::name"] ?? attrs["openaec::platform"]?.name;
    if (typeof name === "string") node.name = name;
    if (project) {
      for (const [i, ref] of (project.models ?? []).entries()) {
        const model = models.find((m) => m.path === ref.path || m.versions?.some((v) => v.path === ref.path));
        const id = Symbol(`model-${i}`);
        const child = { id, type: ref.path.split(".").pop().toUpperCase(), name: model?.name ? shortName(model.name) : ref.path.split("/").pop(), attrs: ref, model, rows: [ref], out: [], incoming: [] };
        nodes.set(id, child);
        link(node, child, "model", ref.party);
      }
    }
    for (const row of rows) {
      for (const kind of ["children", "inherits"]) {
        for (const [key, ref] of Object.entries(row[kind] ?? {})) {
          const target = nodes.get(ref?.path ?? ref);
          link(node, target, kind, key);
          if (target && kind === "children" && !target.alias) target.alias = key;
        }
      }
    }
  }
  // Start at roots, keeping disconnected cycles reachable as well.
  const roots = [];
  const seen = new Set();
  function addRoot(node) {
    if (seen.has(node)) return;
    roots.push(node);
    const stack = [node];
    while (stack.length) {
      const current = stack.pop();
      if (seen.has(current)) continue;
      seen.add(current);
      for (const edge of current.out) if (edge.kind !== "inherits") stack.push(edge.node);
    }
  }
  for (const node of nodes.values()) if (!node.incoming.some((e) => e.kind !== "inherits")) addRoot(node);
  for (const node of nodes.values()) addRoot(node);
  return { nodes, roots, count: edges.size };
}
