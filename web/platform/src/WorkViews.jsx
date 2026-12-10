import React, { useEffect, useRef, useState } from "react";

// The views by kind of work: concrete works, steel structure, masonry and so on. Each shows, of
// all the models in the view together, only the elements of that work, whoever modelled them: the
// concrete of the structural model and of the architect's in one picture. An element is of a work
// by its material and its class, as the models say them; one element can be of more than one.
//
// The views are filters that work together: every kind of work is switched on or off, and so is
// every party whose models are in the view. An element shows while its party is on and one of
// its works is on (an element of no work follows its party alone). What is switched off is kept
// with a saved view, so a view is a camera with its filters.

const has = (pattern) => (e) => pattern.test(e.text);
// a member of steel is of the steel structure whatever class its model gave it (a bracing drawn as a wall)
const STEEL = /steel|staal|\bs(235|275|355|460)/;
export const WORK_VIEWS = [
  { id: "concrete", name: "Concrete works", test: has(/beton|concrete|\bc\d\d\/\d\d|prefab|kanaalplaat|breedplaat|hollow.?core/) },
  { id: "steel", name: "Steel structure", test: (e) => STEEL.test(e.material) || (/beam|column|member/.test(e.type) && /\b(hea?|heb|hem|ipe|unp|upe|inp|shs|rhs|chs|koker|buis)\s?\d/.test(e.text)) },
  { id: "masonry", name: "Masonry", test: has(/metsel|masonry|baksteen|brick|kalkzandsteen|\bkzs\b|cellenbeton|lijmblok/) },
  { id: "timber", name: "Timber", test: has(/\bhout|timber|\bwood|\bclt\b|\blvl\b|glulam|gelamineerd|vuren|\bc(18|24)\b|\bgl\d\d/) },
  { id: "foundation", name: "Foundation and piles", test: (e) => /pile|footing/.test(e.type) || /\bpaal|\bpalen|fundering|foundation|\bpoer|funderingsbalk|strook/.test(e.text) },
  { id: "floors", name: "Floors", test: (e) => /slab/.test(e.type) && !/roof|\bdak/.test(e.text) },
  { id: "walls", name: "Walls", test: (e) => /wall/.test(e.type) && !/curtain/.test(e.type) && !STEEL.test(e.material) },
  { id: "roof", name: "Roof", test: (e) => /roof/.test(e.type) || /\bdak|roof/.test(e.name) },
  { id: "facade", name: "Façade, doors and windows", test: (e) => /window|door|curtain|plate|shading/.test(e.type) || /gevelbekleding|cladding|kozijn|sandwichpaneel|gevel/.test(e.text) },
  { id: "stairs", name: "Stairs and railings", test: (e) => /stair|railing|ramp/.test(e.type) },
  { id: "services", name: "Building services", test: (e) => /pipe|duct|flow|cable|distribution|sanitary|lamp|light|outlet|energyconversion/.test(e.type) },
  { id: "site", name: "Ground and site", test: (e) => /geograph|\bsite\b|borehole|earthworks|geotechn|civil/.test(e.type) || /sondering|grondlaag|maaiveld|terrein/.test(e.text) },
];

/** Every element in the view, as the views read it: its material, class and name in small letters. */
async function elementsShown(run) {
  const all = [];
  for (let offset = 0; offset < 300000; offset += 1000) {
    const answer = await run("find_elements", { details: true, limit: 1000, offset });
    const list = answer?.elements ?? [];
    for (const e of list) {
      const p = e.properties ?? {};
      const [material, type, name] = [p.Material ?? p.material ?? "", p.IfcType ?? p.category ?? "", p.Name ?? p.name ?? ""].map((v) => String(v).toLowerCase());
      all.push({ id: e.id, model: decodeURIComponent(String(p.SourceModel ?? "")), material, type, name, text: `${material} ${type} ${name} ${String(p.ObjectType ?? p.type ?? p.family ?? "").toLowerCase()}` });
    }
    if (list.length < 1000) break;
  }
  return all;
}

/** The elements of each work, of `elements`. */
export const byWork = (elements) => Object.fromEntries(WORK_VIEWS.map((w) => [w.id, elements.filter(w.test).map((e) => e.id)]));

/** No filter: everything shows. */
export const NO_FILTERS = { works: [], parties: [] };

export default function WorkViews({ run, ready, shown, hit, off = NO_FILTERS, setOff, parties = {} }) {
  const [works, setWorks] = useState(null);
  const [busy, setBusy] = useState(false);
  const read = useRef(null);
  // what the view shows now, as it was last made so
  const applied = useRef(JSON.stringify(NO_FILTERS));
  // other models in the view: what was read does not hold any more
  useEffect(() => {
    setWorks(null);
    read.current = null;
    applied.current = JSON.stringify(NO_FILTERS);
    setOff(NO_FILTERS);
  }, [shown]);
  const load = async () => {
    if (!read.current) read.current = elementsShown(run).then((elements) => ({ byWork: byWork(elements), elements }));
    const all = await read.current;
    setWorks(all.byWork);
    return all;
  };
  const every = WORK_VIEWS.map((w) => w.id);
  const partyNames = [...new Set(Object.values(parties))].sort();
  // makes the view show what the filters leave
  const apply = async (next, zoom) => {
    setBusy(true);
    try {
      const { byWork: all, elements } = await load();
      await run("show_all_elements");
      const offParty = new Set(elements.filter((e) => next.parties.includes(parties[e.model] ?? "")).map((e) => e.id));
      const kept = new Set(WORK_VIEWS.filter((w) => !next.works.includes(w.id)).flatMap((w) => all[w.id]));
      const offWork = next.works.flatMap((id) => all[id]).filter((id) => !kept.has(id));
      let left = [...new Set([...offParty, ...offWork])];
      // what cannot be hidden (a section or a material of an analysis model) is named by the
      // viewer and left out
      for (let tries = 0; left.length > 0 && tries < 500; tries++) {
        try {
          await run("hide_elements", { ids: left });
          break;
        } catch (e) {
          const named = /^(\d+) is /.exec(String(e.message ?? e));
          if (!named) throw e;
          left = left.filter((id) => id !== Number(named[1]));
        }
      }
      if (zoom) {
        const seen = [...kept].filter((id) => !offParty.has(id)).slice(0, 20000);
        if (seen.length > 0) {
          await run("select", { ids: seen }).catch(() => null);
          await run("zoom_to", { target: "selection" }).catch(() => null);
          await run("select", { clear: true }).catch(() => null);
        }
      }
      applied.current = JSON.stringify(next);
      setOff(next);
    } catch {
      read.current = null;
    }
    setBusy(false);
  };
  // filters given from outside (a saved view): made so in the view
  useEffect(() => {
    if (ready && !busy && JSON.stringify(off) !== applied.current) apply(off, false);
  }, [JSON.stringify(off), ready]);
  const listed = WORK_VIEWS.filter((w) => hit(w.name) && (!works || works[w.id].length > 0));
  const only = off.works.length === every.length - 1;
  return (
    <>
      <li className="view-group">
        <label title="Switches every kind of work on, or off">
          <input type="checkbox" checked={off.works.length === 0} ref={(box) => box && (box.indeterminate = off.works.length > 0 && off.works.length < every.length)} disabled={!ready || busy} onChange={(e) => apply({ ...off, works: e.target.checked ? [] : every }, false)} aria-label="All kinds of work" />
          <span>By kind of work</span>
        </label>
        {!works && (
          <button className="bar-action" disabled={!ready || busy} onClick={() => { setBusy(true); load().catch(() => (read.current = null)).finally(() => setBusy(false)); }} title="Counts the elements of each work in the models that are shown">
            {busy ? "Reading…" : "Count"}
          </button>
        )}
      </li>
      {listed.map((w) => (
        <li key={w.id} className={off.works.includes(w.id) ? "work" : off.works.length > 0 ? "work on" : "work"}>
          <input type="checkbox" checked={!off.works.includes(w.id)} disabled={!ready || busy} onChange={(e) => apply({ ...off, works: e.target.checked ? off.works.filter((id) => id !== w.id) : [...off.works, w.id] }, false)} aria-label={`Show ${w.name}`} />
          <button disabled={!ready || busy} onClick={() => apply({ ...off, works: only && !off.works.includes(w.id) ? [] : every.filter((id) => id !== w.id) }, true)} title={only && !off.works.includes(w.id) ? "Show every kind of work again" : `Show only the elements of ${w.name.toLowerCase()}, of all models in the view`}>
            {w.name}
          </button>
          <span className="by">{works ? works[w.id].length : ""}</span>
        </li>
      ))}
      {partyNames.length > 1 && (
        <>
          <li className="view-group">
            <label title="Switches the models of every party on, or off">
              <input type="checkbox" checked={off.parties.length === 0} ref={(box) => box && (box.indeterminate = off.parties.length > 0 && off.parties.length < partyNames.length)} disabled={!ready || busy} onChange={(e) => apply({ ...off, parties: e.target.checked ? [] : partyNames }, false)} aria-label="All parties" />
              <span>By party</span>
            </label>
          </li>
          {partyNames.filter((p) => hit(p)).map((p) => (
            <li key={p} className={off.parties.includes(p) ? "work" : off.parties.length > 0 ? "work on" : "work"}>
              <input type="checkbox" checked={!off.parties.includes(p)} disabled={!ready || busy} onChange={(e) => apply({ ...off, parties: e.target.checked ? off.parties.filter((x) => x !== p) : [...off.parties, p] }, false)} aria-label={`Show the models of ${p}`} />
              <button disabled={!ready || busy} onClick={() => apply({ ...off, parties: partyNames.filter((x) => x !== p) }, true)} title={`Show only what ${p} modelled, with the kinds of work that are on`}>
                {p}
              </button>
              <span className="by">{Object.values(parties).filter((x) => x === p).length}</span>
            </li>
          ))}
        </>
      )}
    </>
  );
}
