// The catalogue, matrix and project discussions share stable IFCX identifiers.
export function catalogue(types, plots, issues) {
  const choices = new Map(), topics = new Map();
  for (const p of plots) {
    for (const id of p.options ?? []) {
      if (!choices.has(id)) choices.set(id, []);
      choices.get(id).push(p.number);
    }
  }
  for (const issue of issues) {
    const id = issue.buyer?.option;
    if (id) topics.set(id, (topics.get(id) ?? 0) + 1);
  }
  return types.flatMap((type) => type.options.map((option) => ({
    type, option, chosen: choices.get(option.id) ?? [], topics: topics.get(option.id) ?? 0,
  })));
}

export function appliesTo(type, option, plot) {
  return !plot || (type.id === plot.type && (!option.plots?.length || option.plots.includes(plot.id)));
}

export function matchesText(terms, query) {
  const text = terms.join(" ").toLowerCase();
  return query.toLowerCase().trim().split(/\s+/).every((part) => text.includes(part));
}

export function filterTopics(issues, { query = "", plot, option, status }) {
  return issues.filter((i) => (!plot || i.buyer?.plot === plot || i.buyer?.plots?.includes(plot))
    && (!option || i.buyer?.option === option)
    && (!status || i.status === status)
    && (!query || matchesText([i.title, i.description, i.document, ...(i.source?.paths ?? []), i.author, i.date, i.type, ...i.comments.flatMap((c) => [c.author, c.comment])], query)));
}
