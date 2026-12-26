// What a check of the models finds, as remarks of the project: each with the elements it is about,
// so it is assigned, answered, pinned in the model and handed on as BCF like any other remark. What
// is found again is known by the elements or the rule it is of: it does not become a second remark.

import { guid } from "./remarks.js";

const mm = (v) => `${Math.round(v * 1000)} mm`;
const nameOf = (e) => e.name || e.type || e.globalId || `element ${e.id}`;
const fresh = (author, date) => ({ guid: guid(), status: "Open", author, date, document: "", page: null, at: null, world: null, comments: [] });

/** A remark of each clash (as Checking.jsx finds them), at the place where the two meet. */
export const ofClashes = (outcome, pairs, author, date) => pairs.map((p) => ({
  ...fresh(author, date),
  type: "Clash",
  title: `${nameOf(p.a)} × ${nameOf(p.b)}`.slice(0, 120),
  description: `${nameOf(p.a)} (${p.a.type}, ${outcome.a}) and ${nameOf(p.b)} (${p.b.type}, ${outcome.b}) run ${mm(p.depth)} through each other${p.inside ? "; the one lies inside the other" : ""}.`,
  world: Array.isArray(p.at) ? p.at.map((v) => Math.round(v * 1000) / 1000) : [0, 1, 2].map((k) => Math.round((Math.max(p.a.min[k], p.b.min[k]) + Math.min(p.a.max[k], p.b.max[k])) * 500) / 1000),
  elements: [p.a.globalId, p.b.globalId].filter(Boolean),
  source: { kind: "clash", key: [p.a.globalId || nameOf(p.a), p.b.globalId || nameOf(p.b)].sort().join(" ") },
}));

/** A remark of each rule a model does not meet, with the elements that fail it. */
export const ofCheck = (check, author, date) => (check.results ?? []).filter((r) => r.status === "failed").map((r) => {
  const elements = [...new Set((r.findings ?? []).map((f) => f.global_id).filter(Boolean))];
  const reasons = r.reasons?.length ? r.reasons : [...new Set((r.findings ?? []).map((f) => f.reason).filter(Boolean))];
  return {
    ...fresh(author, date),
    type: r.severity === "warning" ? "Warning" : "Error",
    title: [r.code, r.name].filter(Boolean).join(" ").slice(0, 120),
    description: [`${r.failed} of ${r.applicable} elements of ${check.model.split("/").pop()} do not meet this rule.`, ...reasons.slice(0, 5)].join("\n"),
    elements,
    source: { kind: "check", key: `${check.model} ${r.code || r.name}` },
  };
});
