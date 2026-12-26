// The elements of the models in the viewer. It answers with a thousand at most, so they are read a
// page at a time; the pages end at the first that is not full.

const PAGE = 1000;
const MOST = 300000;

/** Every element `find_elements` gives for `asked` (its text, `shown` or not), with its details. */
export async function elementsFound(run, asked = {}) {
  const all = [];
  while (all.length < MOST) {
    const list = (await run("find_elements", { details: true, ...asked, limit: PAGE, offset: all.length }))?.elements ?? [];
    all.push(...list);
    if (list.length < PAGE) break;
  }
  return all;
}

/** Every element of the models shown. */
export const elementsShown = (run) => elementsFound(run, { shown: true });
