// What is being changed on a sheet of the page before it is saved: the value the project file has,
// the value as it is typed, and the steps back and forward. When the project file changes under it
// (another pane, a colleague) the draft goes along: what was typed stays, on top of what is new.

import { mergeValue, same } from "./merge.js";

const STEPS = 100;
// typing in one field without a pause is one step
const PAUSE = 1500;

export const newDraft = (saved) => ({ saved, value: saved, past: [], future: [], sent: undefined, typing: null });

export const isChanged = (d) => !same(d.value, d.saved);

/** The one text or number in which two values differ, or null when there is more to it. */
export function fieldOf(a, b, where = "") {
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") {
    return ["string", "number"].includes(typeof a) && ["string", "number"].includes(typeof b) ? where : null;
  }
  if (Array.isArray(a) !== Array.isArray(b)) return null;
  const keys = [...new Set([...Object.keys(a), ...Object.keys(b)])].filter((k) => !same(a[k], b[k]));
  return keys.length === 1 && a[keys[0]] !== undefined && b[keys[0]] !== undefined ? fieldOf(a[keys[0]], b[keys[0]], `${where}/${keys[0]}`) : null;
}

export function edited(d, value, at = Date.now()) {
  if (same(value, d.value)) return d;
  const field = fieldOf(d.value, value);
  const goesOn = field !== null && d.typing?.field === field && at - d.typing.at < PAUSE;
  return { ...d, value, past: goesOn ? d.past : [...d.past, d.value].slice(-STEPS), future: [], typing: field === null ? null : { field, at } };
}

export function undone(d) {
  if (d.past.length === 0) return d;
  return { ...d, value: d.past.at(-1), past: d.past.slice(0, -1), future: [...d.future, d.value], typing: null };
}

export function redone(d) {
  if (d.future.length === 0) return d;
  return { ...d, value: d.future.at(-1), future: d.future.slice(0, -1), past: [...d.past, d.value], typing: null };
}

/** The draft as it is handed to be saved: what the project file has next is what was sent. */
export const sent = (d) => ({ ...d, sent: d.value, typing: null });

/** The draft on another state of the project file. */
export function rebased(d, saved) {
  if (same(saved, d.saved)) return { ...d, sent: undefined };
  const from = d.sent !== undefined ? d.sent : d.saved;
  const value = same(d.value, from) ? saved : mergeValue(from, d.value, saved);
  // the steps are what they were, beside what has become new
  const along = (step) => mergeValue(d.value, step, value);
  return { ...d, saved, value, past: d.past.map(along), future: d.future.map(along), sent: undefined, typing: null };
}
