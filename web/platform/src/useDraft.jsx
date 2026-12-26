import React, { useEffect, useMemo, useReducer, useRef } from "react";
import { Group, Large, PageTools } from "./Ribbon.jsx";
import { edited, isChanged, newDraft, rebased, redone, sent, undone } from "./drafts.js";

// A draft of one part of the project file, by the project and the name of the sheet. It is the
// page's and not the sheet's: going to another tab or another project and back finds what was
// typed as it was left.
const drafts = new Map();
const listeners = new Set();
const tell = () => listeners.forEach((listener) => listener());
// the sheet that shows, for the undo of the page
let active = null;

const entryOf = (key, name, project, saved) => {
  const entry = drafts.get(key);
  if (entry?.source === project.source) return entry;
  const next = { name, project: project.id, source: project.source, draft: entry ? rebased(entry.draft, saved) : newDraft(saved) };
  drafts.set(key, next);
  return next;
};

/** The names of the sheets with something that is not saved, of one project or of all. */
export const unsavedDrafts = (projectId) => [...drafts.values()].filter((e) => (projectId === undefined || e.project === projectId) && isChanged(e.draft)).map((e) => e.name);

const put = (key, next) => {
  const entry = drafts.get(key);
  const draft = next(entry.draft);
  if (draft === entry.draft) return;
  drafts.set(key, { ...entry, draft });
  tell();
};
const steps = (key, draft) => ({
  undo: draft.past.length ? () => put(key, undone) : null,
  redo: draft.future.length ? () => put(key, redone) : null,
});

/** Undo and redo of the sheet that shows (each null when there is nothing), or null without one. */
export const activeDraft = () => (drafts.has(active?.key) ? { ...steps(active.key, drafts.get(active.key).draft), save: active.save } : null);

/** Renders again when a draft changes. */
export function useDrafts() {
  const [, again] = useReducer((n) => n + 1, 0);
  useEffect(() => {
    listeners.add(again);
    return () => listeners.delete(again);
  }, []);
}

/**
 * The part of the project file that `read` takes from it, to be changed and then saved.
 * `read` is the same function at every call.
 */
export function useDraft(project, name, read) {
  useDrafts();
  const key = `${project.file}#${name}`;
  const saved = useMemo(() => read(project.source), [project.source, read]);
  const { draft } = entryOf(key, name, project, saved);
  // the page says what is not saved: also when this draft went along with a new project file
  useEffect(tell, [project.source]);
  return {
    key,
    value: draft.value,
    changed: isChanged(draft),
    set: (value) => put(key, (d) => edited(d, typeof value === "function" ? value(d.value) : value)),
    ...steps(key, draft),
    /** Saves with `keep`, a function that gives whether the server took it. */
    save: (keep) => {
      put(key, sent);
      return keep(drafts.get(key).draft.value);
    },
  };
}

/** The save of a draft in the ribbon; while it is there Ctrl+Z, Ctrl+Y and Ctrl+S are for this draft. */
export function DraftTools({ draft, editable, onSave }) {
  const can = editable && draft.changed;
  const save = useRef(null);
  save.current = can ? onSave : null;
  useEffect(() => {
    active = { key: draft.key, save: () => save.current?.() };
    tell();
    return () => {
      active = null;
      tell();
    };
  }, [draft.key]);
  return (
    <PageTools>
      <Group name="Project file">
        <Large icon="file.save" label="Save" disabled={!can} title="Save in the project file (Ctrl+S)" onClick={onSave} />
      </Group>
    </PageTools>
  );
}
