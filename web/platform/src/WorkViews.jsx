import React, { useEffect, useRef, useState } from "react";

// The views by kind of work: concrete works, steel structure, masonry and so on. Each shows, of
// all the models in the view together, only the elements of that work, whoever modelled them: the
// concrete of the structural model and of the architect's in one picture. An element is of a work
// by its material and its class, as the models say them; one element can be of more than one.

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
      all.push({ id: e.id, material, type, name, text: `${material} ${type} ${name} ${String(p.ObjectType ?? p.type ?? p.family ?? "").toLowerCase()}` });
    }
    if (list.length < 1000) break;
  }
  return all;
}

/** The elements of each work, of `elements`. */
export const byWork = (elements) => Object.fromEntries(WORK_VIEWS.map((w) => [w.id, elements.filter(w.test).map((e) => e.id)]));

export default function WorkViews({ run, ready, shown, hit }) {
  const [works, setWorks] = useState(null);
  // the works that are switched off; with none off, everything shows
  const [off, setOff] = useState([]);
  const [busy, setBusy] = useState(false);
  const read = useRef(null);
  // other models in the view: what was read does not hold any more
  useEffect(() => {
    setWorks(null);
    setOff([]);
    read.current = null;
  }, [shown]);
  const load = async () => {
    if (!read.current) read.current = elementsShown(run).then(byWork);
    const w = await read.current;
    setWorks(w);
    return w;
  };
  // shows the elements of the works that are on: an element of two works shows while one of them is on
  const apply = async (nextOff, zoom) => {
    setBusy(true);
    try {
      const all = await load();
      await run("show_all_elements");
      if (nextOff.length > 0) {
        const kept = new Set(WORK_VIEWS.filter((w) => !nextOff.includes(w.id)).flatMap((w) => all[w.id]));
        const hidden = [...new Set(nextOff.flatMap((id) => all[id]))].filter((id) => !kept.has(id));
        // what cannot be hidden (a section or a material of an analysis model) is named by the
        // viewer and left out
        let left = hidden;
        for (let tries = 0; left.length > 0 && tries < 500; tries++) {
          try {
            await run("hide_elements", { ids: left });
            break;
          } catch (e) {
            const named = /^(d+) is /.exec(String(e.message ?? e));
            if (!named) throw e;
            left = left.filter((id) => id !== Number(named[1]));
          }
        }
        if (zoom && kept.size > 0) {
          await run("select", { ids: [...kept].slice(0, 20000) }).catch(() => null);
          await run("zoom_to", { target: "selection" }).catch(() => null);
          await run("select", { clear: true }).catch(() => null);
        }
      }
      setOff(nextOff);
    } catch {
      read.current = null;
    }
    setBusy(false);
  };
  const every = WORK_VIEWS.map((w) => w.id);
  const listed = WORK_VIEWS.filter((w) => hit(w.name) && (!works || works[w.id].length > 0));
  return (
    <>
      <li className="view-group">
        <label title="Switches every kind of work on, or off">
          <input type="checkbox" checked={off.length === 0} ref={(box) => box && (box.indeterminate = off.length > 0 && off.length < every.length)} disabled={!ready || busy} onChange={(e) => apply(e.target.checked ? [] : every, false)} aria-label="All kinds of work" />
          <span>By kind of work</span>
        </label>
        {!works && (
          <button className="bar-action" disabled={!ready || busy} onClick={() => { setBusy(true); load().catch(() => (read.current = null)).finally(() => setBusy(false)); }} title="Counts the elements of each work in the models that are shown">
            {busy ? "Reading…" : "Count"}
          </button>
        )}
      </li>
      {listed.map((w) => (
        <li key={w.id} className={off.includes(w.id) ? "work" : off.length > 0 ? "work on" : "work"}>
          <input type="checkbox" checked={!off.includes(w.id)} disabled={!ready || busy} onChange={(e) => apply(e.target.checked ? off.filter((id) => id !== w.id) : [...off, w.id], false)} aria-label={`Show ${w.name}`} />
          <button disabled={!ready || busy} onClick={() => apply(off.length === every.length - 1 && !off.includes(w.id) ? [] : every.filter((id) => id !== w.id), true)} title={off.length === every.length - 1 && !off.includes(w.id) ? "Show everything again" : `Show only the elements of ${w.name.toLowerCase()}, of all models in the view`}>
            {w.name}
          </button>
          <span className="by">{works ? works[w.id].length : ""}</span>
        </li>
      ))}
    </>
  );
}
