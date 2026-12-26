import React, { useEffect, useRef, useState } from "react";
import { gradient, numericNames, scaleColour } from "./formula.js";

// The views by kind of work: concrete works, steel structure, masonry and so on. Each shows, of
// all the models in the view together, only the elements of that work, whoever modelled them: the
// concrete of the structural model and of the architect's in one picture. An element is of a work
// by its material and its class, as the models say them; one element can be of more than one.
//
// The views are filters that work together: every kind of work is switched on or off, and so is
// every party whose models are in the view. An element shows while its party is on and one of
// its works is on (an element of no work follows its party alone). What is switched off is kept
// with a saved view, so a view is a camera with its filters.
//
// A view can also colour the elements by a value: a property that is a number, or a formula over
// such properties (the load on a pile over what it can bear), in a gradient from the lowest value
// to the highest, or over a range that is typed in.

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
    const answer = await run("find_elements", { details: true, limit: 1000, offset, shown: true });
    const list = answer?.elements ?? [];
    for (const e of list) {
      const p = e.properties ?? {};
      const [material, type, name] = [p.Material ?? p.material ?? "", p.IfcType ?? p.category ?? "", p.Name ?? p.name ?? ""].map((v) => String(v).toLowerCase());
      all.push({ id: e.id, props: p, model: decodeURIComponent(String(p.SourceModel ?? "")), material, type, name, text: `${material} ${type} ${name} ${String(p.ObjectType ?? p.type ?? p.family ?? "").toLowerCase()}` });
    }
    if (list.length < 1000) break;
  }
  return all;
}

/** The elements of each work, of `elements`. */
export const byWork = (elements) => Object.fromEntries(WORK_VIEWS.map((w) => [w.id, elements.filter(w.test).map((e) => e.id)]));

/** A value as the legend writes it: three significant digits. */
const fmt = (v) => (Math.abs(v) >= 100 ? v.toFixed(0) : Math.abs(v) >= 10 ? v.toFixed(1) : v.toFixed(2));

/** No filter: everything shows. */
export const NO_FILTERS = { works: [], parties: [], colour: null };

export default function WorkViews({ onNote = () => {}, run, ready, shown, hit, off = NO_FILTERS, setOff, parties = {} }) {
  const [works, setWorks] = useState(null);
  const [busy, setBusy] = useState(false);
  const read = useRef(null);
  // the formula as it is typed, the range it is shown over, and what came of it
  const [typed, setTyped] = useState({ text: off.colour?.text ?? "", from: off.colour?.from ?? "", to: off.colour?.to ?? "" });
  const [legend, setLegend] = useState(null);
  const [names, setNames] = useState([]);
  const coloured = useRef(false);
  useEffect(() => setTyped({ text: off.colour?.text ?? "", from: off.colour?.from ?? "", to: off.colour?.to ?? "" }), [JSON.stringify(off.colour)]);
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
    setNames(numericNames(all.elements));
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
      // the colours of a value over the elements
      if (next.colour?.text) {
        const number = (v) => (v === "" || v === null || v === undefined ? NaN : Number(String(v).replace(",", ".")));
        const made = gradient(elements, next.colour.text, { from: number(next.colour.from), to: number(next.colour.to) });
        let groups = made.groups;
        for (let tries = 0; tries < 500; tries++) {
          try {
            await run("color_elements", groups.length > 0 ? { colors: groups } : { reset: true });
            break;
          } catch (e) {
            const named = /^(\d+) is /.exec(String(e.message ?? e));
            if (!named) throw e;
            groups = groups.map((g) => ({ ...g, ids: g.ids.filter((id) => id !== Number(named[1])) }));
          }
        }
        coloured.current = groups.length > 0;
        setLegend({ ...made, text: next.colour.text, error: made.count === 0 ? "No element has a value for this formula" : null });
      } else {
        if (coloured.current) await run("color_elements", { reset: true }).catch(() => null);
        coloured.current = false;
        setLegend(null);
      }
      applied.current = JSON.stringify(next);
      setOff(next);
    } catch (e) {
      // a formula that cannot be read says so; anything else: read the models again next time
      if (next.colour?.text && /formula|bracket|value is expected|ends too soon/.test(String(e.message ?? e))) setLegend({ error: String(e.message ?? e), text: next.colour.text, groups: [], count: 0 });
      else {
        read.current = null;
        onNote(`The filters could not be set: ${e.message ?? e}`);
      }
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
          <button className="bar-action" disabled={!ready || busy} onClick={() => { setBusy(true); load().catch((e) => { read.current = null; onNote(`The elements could not be counted: ${e.message ?? e}`); }).finally(() => setBusy(false)); }} title="Counts the elements of each work in the models that are shown">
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
      <li className="view-group">
        <span>Colour by value</span>
      </li>
      <li className="colour-by">
        <input
          list="colour-by-names"
          value={typed.text}
          placeholder="A property, or a formula: load / capacity"
          disabled={!ready || busy}
          onFocus={() => !works && load().catch(() => (read.current = null))}
          onChange={(e) => setTyped({ ...typed, text: e.target.value })}
          onKeyDown={(e) => e.key === "Enter" && apply({ ...off, colour: typed.text.trim() ? { text: typed.text.trim(), from: typed.from, to: typed.to } : null }, false)}
          aria-label="Property or formula to colour the elements by"
          title="The name of a property that is a number, or a formula over such properties with + - * / and brackets: designLoadKn / bearingCapacityReportKn. A name with spaces or signs goes between square brackets."
        />
        <datalist id="colour-by-names">
          {names.map((n) => (
            <option key={n} value={/^[A-Za-z_][\w:.]*$/.test(n) ? n : `[${n}]`} />
          ))}
        </datalist>
        <div className="colour-range">
          <input value={typed.from} placeholder="from" disabled={!ready || busy} onChange={(e) => setTyped({ ...typed, from: e.target.value })} aria-label="Lowest value of the colours" title="The value the colours start at; empty: the lowest value there is" />
          <input value={typed.to} placeholder="to" disabled={!ready || busy} onChange={(e) => setTyped({ ...typed, to: e.target.value })} aria-label="Highest value of the colours" title="The value the colours end at; empty: the highest value there is" />
          <button className="bar-action" disabled={!ready || busy || !typed.text.trim()} onClick={() => apply({ ...off, colour: { text: typed.text.trim(), from: typed.from, to: typed.to } }, false)}>
            Colour
          </button>
          <button className="bar-action" disabled={!ready || busy || !off.colour} onClick={() => apply({ ...off, colour: null }, false)} title="Gives the elements their own colours back">
            Clear
          </button>
        </div>
        {legend?.error && <p className="colour-error">{legend.error}</p>}
        {legend && !legend.error && (
          <div className="colour-legend" title={`${legend.count} elements have a value for ${legend.text}`}>
            <span>{fmt(legend.low)}</span>
            <span className="bar" style={{ background: `linear-gradient(to right, ${[0, 0.25, 0.5, 0.75, 1].map((s) => `rgb(${scaleColour(s).join(",")})`).join(", ")})` }} />
            <span>{fmt(legend.high)}</span>
            <span className="by">{legend.count}</span>
          </div>
        )}
      </li>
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
