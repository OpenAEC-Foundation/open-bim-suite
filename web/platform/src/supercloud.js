// Read-only overlays. Never save a cloud snapshot over local choices, replies or drafts.
const number = (s) => String(s ?? "").replace(/^0+(?=\d)/, "");
const indexPlots = (plots) => {
  const map = new Map();
  for (const p of plots) {
    const n = number(p.number);
    map.set(n, map.has(n) ? null : p);
  }
  return map;
};

function discussions(local, plots, portal, archive) {
  const byNumber = indexPlots(plots);
  const localIds = new Map(local.map((i) => [i.guid, i]));
  const known = new Map();
  const topics = [];
  const mail = archive.filter((item) => [".msg",".eml"].includes(item.ext)).map(({ value }) => value);
  const mentions = /\b(?:bnrs?|bouwnrs?|bouwnummers?)\.?\s*[: .-]*\d{1,3}\b(?:\s*(?:,|_|&|\ben\b|\+|\/)\s*\d{1,3}\b)*/gi;
  const incoming = [...mail, ...(portal?.messages ?? [])].sort((a,b) => a.date.localeCompare(b.date));
  for (const msg of incoming) {
    const key = msg.source?.messageId || msg.key || msg.guid;
    const duplicate = known.get(key);
    const parent = (msg.parents ?? [msg.parent]).map((id) => known.get(id)).find(Boolean);
    const ids = new Set();
    if (msg.number) {
      const plot = byNumber.get(number(msg.number));
      if (plot) ids.add(plot.id);
    } else if (msg.type === "Email") {
      const text = [msg.title, msg.description, ...(msg.source?.paths ?? [])].join("\n");
      for (const group of text.match(mentions) ?? []) {
        for (const n of group.match(/\d+/g)) {
          const plot = byNumber.get(number(n));
          if (plot) ids.add(plot.id);
        }
      }
    }
    const related = parent && (!msg.number || parent.buyer?.plots?.some((id) => ids.has(id)));
    const topic = duplicate || (related && parent) || {
      ...msg, cloud: true, comments: [], source: { messageId: msg.key, ...msg.source, paths: [] },
    };
    if (!duplicate && related) {
      topic.comments.push({ guid: msg.guid, author: msg.author, date: msg.date,
        comment: msg.title + "\n\n" + msg.description, messageId: key });
    } else if (!duplicate) topics.push(topic);
    topic.source.paths.push(...(msg.source?.paths ?? []));
    for (const id of topic.buyer?.plots ?? []) ids.add(id);
    if (ids.size) topic.buyer = { plot: [...ids][0], plots: [...ids], byMention: topic.type === "Email" && !msg.number };
    known.set(key, topic);
    known.set(msg.guid, topic);
  }
  const visible = [];
  for (const topic of topics) {
    const original = localIds.get(topic.guid) ?? local.find((i) => i.source?.messageId && i.source.messageId === topic.source.messageId);
    if (original) {
      localIds.delete(original.guid);
      topic.guid = original.guid;
      topic.cloud = false;
      topic.buyer = { ...original.buyer, ...topic.buyer };
      const replies = new Set(topic.comments.map((r) => r.messageId));
      topic.comments.push(...original.comments.filter((c) => !c.messageId || !replies.has(c.messageId)));
    }
    visible.push(topic);
  }
  return [...localIds.values(), ...visible].sort((a,b) => a.date.localeCompare(b.date));
}

// A submitted choice is distinct from a request, quote, checklist entry or local draft.
function optionCodes(raw) {
  let data = raw;
  if (typeof raw === "string") {
    try { data = JSON.parse(raw); } catch { return [raw.trim()]; }
  }
  const lines = Array.isArray(data) ? data : data?.options ?? data?.opties ?? data?.keuzes ?? data?.items ?? [data];
  if (!Array.isArray(lines)) return [];
  return lines.flatMap((line) => {
    if (typeof line === "string") return [line.trim()];
    if (!line || line.selected === false || line.aantal === 0 || line.quantity === 0) return [];
    return [line.code ?? line.optiecode ?? line.optionCode].filter(Boolean);
  });
}

export function overlay(state, local, sync) {
  if (!sync?.portal && !sync?.archive) return { ...state, issues: local, choices: [], warnings: 0 };
  const { portal, archive = [] } = sync;
  const numbers = indexPlots(state.plots);
  let warnings = (portal?.numbers ?? []).filter((n) => !numbers.get(n)).length;
  const types = state.types.map((t) => ({ ...t, options: [...t.options] }));
  const typeMap = new Map(types.map((t) => [t.id, t]));
  const checklists = archive.filter((i) => i.ext === ".xlsx");
  const lists = new Map();
  for (const { ext, value, asset } of archive) {
    if (!value) continue;
    if (ext === ".pdf") {
      const id = value.type + "/" + value.phase;
      if (!lists.has(id)) lists.set(id, []);
      lists.get(id).push({ ...value, asset });
    } else if (ext === ".ifc") {
      const plot = numbers.get(value.number);
      const type = typeMap.get(plot?.type);
      if (!type) { warnings++; continue; }
      const kitchen = type.options.findIndex((o) => o.id.startsWith("kitchen-") && o.plots?.includes(plot.id));
      const option = { ...value, plots: [plot.id], asset, id: "kitchen-" + plot.number };
      if (kitchen < 0) type.options.unshift(option);
      else if (type.options[kitchen].asset) warnings++;
      else type.options[kitchen] = { ...type.options[kitchen], asset };
    }
  }
  for (const sources of lists.values()) {
    const { type, asset, options, phase } = sources[0];
    const target = typeMap.get(type);
    if (!target || sources.length !== 1) { warnings++; continue; }
    const old = target.options.filter((o) => o.document && o.group?.startsWith(phase + " · "));
    const live = options.map((o) => {
      const same = old.filter((v) => v.code === o.code);
      const exact = same.find((v) => v.id === o.id);
      const match = exact ?? (same.length === 1 && options.filter((v) => v.code === o.code).length === 1 ? same[0] : null);
      return { ...o, asset, id: match?.id ?? o.id, recorded: match?.recorded };
    });
    // Some schedules record quantities against a group heading instead of a priced line.
    const headings = old.filter((o) => o.recorded && !o.price && checklists.some((sheet) =>
      sheet.value.some((entry) => entry.type === type && entry.code === o.code)));
    live.push(...headings.filter((o) => !live.some((v) => v.id === o.id)).map((o) => ({ ...o, asset })));
    const removed = old.filter((o) => !live.some((v) => v.id === o.id));
    warnings += removed.length;
    target.options = [...target.options.filter((o) => !old.includes(o)), ...live,
      ...removed.map((o) => ({ ...o, archived: true }))];
  }
  if (checklists.length === 1) {
    for (const type of types) type.options = type.options.map((o) => o.recorded ? { ...o, recorded: undefined } : o);
    for (const entry of checklists[0].value) {
      const type = typeMap.get(entry.type);
      if (!type) { warnings++; continue; }
      const found = type.options.filter((o) => o.code === entry.code && !o.archived);
      if (found.length > 1) { warnings++; continue; }
      const option = { ...found[0], recorded: {} };
      if (!found.length) Object.assign(option, { id: entry.type + "/" + entry.code, name: entry.name, code: entry.code, group: "Checklist" });
      for (const [n, qty] of Object.entries(entry.quantities)) {
        const plot = numbers.get(n);
        if (plot?.type === type.id) option.recorded[plot.id] = qty;
        else warnings++;
      }
      if (!Object.keys(option.recorded).length) delete option.recorded;
      if (found.length) type.options[type.options.indexOf(found[0])] = option;
      else type.options.push(option);
    }
  } else if (checklists.length > 1) warnings++;
  const choices = (portal?.choices ?? []).map((c) => {
    const plot = numbers.get(c.number);
    if (!plot) warnings++;
    const matches = [];
    const type = typeMap.get(plot?.type);
    for (const code of optionCodes(c.data)) {
      const candidates = type?.options.filter((o) => !o.archived && o.code === code
        && (!o.plots?.length || o.plots.includes(plot.id))) ?? [];
      if (candidates.length === 1) matches.push(candidates[0].id);
    }
    return { ...c, plot: plot?.id, matches };
  });
  return { types, plots: state.plots, issues: discussions(local, state.plots, portal, archive), choices, warnings };
}
