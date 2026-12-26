// The steps back and forward of what was done on the page: each step knows how to undo itself and
// how to do itself again.

export function newHistory(limit = 50) {
  const past = [];
  const future = [];
  const one = async (from, to, way) => {
    const step = from.pop();
    if (!step) return null;
    to.push(step);
    await step[way]();
    return step.label;
  };
  return {
    did(label, undo, redo) {
      past.push({ label, undo, redo });
      if (past.length > limit) past.shift();
      future.length = 0;
    },
    undo: () => one(past, future, "undo"),
    redo: () => one(future, past, "redo"),
    /** What undo and redo would do, in words; null when there is nothing. */
    next: () => ({ undo: past.at(-1)?.label ?? null, redo: future.at(-1)?.label ?? null }),
  };
}
