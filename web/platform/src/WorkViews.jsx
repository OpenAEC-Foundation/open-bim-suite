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
  const [on, setOn] = useState(null);
  const [busy, setBusy] = useState(false);
  const read = useRef(null);
  // other models in the view: what was read does not hold any more
  useEffect(() => {
    setWorks(null);
    setOn(null);
    read.current = null;
  }, [shown]);
  const load = async () => {
    if (!read.current) read.current = elementsShown(run).then(byWork);
    const w = await read.current;
    setWorks(w);
    return w;
  };
  const show = async (work) => {
    setBusy(true);
    try {
      if (on === work.id) {
        await run("show_all_elements");
        setOn(null);
      } else {
        const ids = (await load())[work.id];
        if (ids.length > 0) {
          await run("show_all_elements");
          await run("isolate_elements", { ids });
          await run("zoom_to", { target: "selection" }).catch(() => null);
          await run("select", { clear: true }).catch(() => null);
          setOn(work.id);
        }
      }
    } catch {
      read.current = null;
    }
    setBusy(false);
  };
  return (
    <>
      <li className="view-group">
        <span>By kind of work</span>
        {!works && (
          <button className="bar-action" disabled={!ready || busy} onClick={() => { setBusy(true); load().catch(() => (read.current = null)).finally(() => setBusy(false)); }} title="Counts the elements of each work in the models that show">
            {busy ? "Reading…" : "Count"}
          </button>
        )}
      </li>
      {WORK_VIEWS.filter((w) => hit(w.name) && (!works || works[w.id].length > 0)).map((w) => (
        <li key={w.id} className={on === w.id ? "work on" : "work"}>
          <button disabled={!ready || busy} onClick={() => show(w)} title={on === w.id ? "Show everything again" : `Show only the elements of ${w.name.toLowerCase()}, of all models in the view`}>
            {w.name}
          </button>
          <span className="by">{works ? works[w.id].length : ""}</span>
        </li>
      ))}
    </>
  );
}
