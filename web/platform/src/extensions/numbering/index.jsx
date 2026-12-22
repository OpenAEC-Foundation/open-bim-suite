import { Group, Large, PageTools } from "../../Ribbon.jsx";
import React, { useEffect, useState } from "react";
import { withPlatform } from "../../project.js";
import { compared, FIELDS, kept, kindOf, nextName, ordered, partOf, toCsv, usual, WAYS, written } from "./numbering.js";

// The extension Numbering: the elements of the models in the view get a number by a rule, in the
// order they stand in the building: which classes, what order, what a number is made of. The
// numbers are shown beside what the elements have before anything is written. The rules and the
// numbers are kept in the project file (`openaec::platform.numbering`), each number by the
// GlobalId of its element; the models themselves are not changed. The viewer works the numbers
// out with the rules of the Modeller, so both give the same.

const saved = (project) => {
  const kept = project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.numbering;
  return { rules: kept?.rules ?? [], marks: kept?.marks ?? {} };
};

function Rule({ rule, onChange, classes }) {
  const set = (patch) => onChange({ ...rule, ...patch });
  const setPart = (k, patch) => set({ parts: rule.parts.map((p, i) => (i === k ? { ...p, ...patch } : p)) });
  const whole = (v, least) => Math.max(least, Math.trunc(Number(v)) || 0);
  return (
    <div className="numbering-rule">
      <div>
        <h3>Which elements</h3>
        {classes.length === 0 && <p className="hint">Preview the numbers to see the classes of the models in the view.</p>}
        {classes.map((c) => (
          <label key={c} className="check">
            <input type="checkbox" checked={rule.classes.includes(c)} onChange={(e) => set({ classes: e.target.checked ? [...rule.classes, c] : rule.classes.filter((x) => x !== c) })} />
            {c.replace(/^Ifc/, "")}
          </label>
        ))}
        {classes.length > 0 && rule.classes.length === 0 && <p className="hint">Nothing ticked: every class.</p>}
      </div>
      <div>
        <h3>Order</h3>
        {rule.order.map((o, k) => (
          <div key={k} className="numbering-line">
            <select value={`${o.axis}${o.down ? "-" : "+"}`} onChange={(e) => set({ order: ordered(rule.order, k, e.target.value) })} aria-label={`Direction ${k + 1}`}>
              {WAYS.map(([v, name]) => <option key={v} value={v}>{name}</option>)}
            </select>
            <input type="number" min="0" step="100" value={Math.round(o.tolerance * 1000)} onChange={(e) => set({ order: rule.order.map((x, i) => (i === k ? { ...x, tolerance: Math.max(0, Number(e.target.value) || 0) / 1000 } : x)) })} aria-label={`Tolerance ${k + 1} in mm`} />
            <span>mm</span>
          </div>
        ))}
        <p className="hint">Within the size behind a direction elements are on one row.</p>
        <select value={rule.place} onChange={(e) => set({ place: e.target.value })} aria-label="Place of the element">
          <option value="middle">Middle of the element</option>
          <option value="low">Lowest corner</option>
          <option value="high">Highest corner</option>
        </select>
      </div>
      <div>
        <h3>What the number is made of</h3>
        {rule.parts.map((p, k) => (
          <div key={k} className="numbering-line">
            <select value={kindOf(p)} onChange={(e) => set({ parts: rule.parts.map((x, i) => (i === k ? partOf(e.target.value) : x)) })} aria-label={`Part ${k + 1}`}>
              <option value="text">Text</option>
              <option value="counter">Counter</option>
              {FIELDS.map(([v, name]) => <option key={v} value={`value:${v}`}>{name}</option>)}
            </select>
            {p.kind === "text" && <input value={p.text} onChange={(e) => setPart(k, { text: e.target.value })} aria-label="Text" />}
            {p.kind === "value" && <input type="number" min="1" placeholder="All" value={p.keep ?? ""} title="Only the first characters" onChange={(e) => setPart(k, { keep: whole(e.target.value, 0) || undefined })} aria-label="Characters kept" />}
            {p.kind === "counter" && (
              <>
                <input type="number" value={p.start} title="Start" onChange={(e) => setPart(k, { start: Math.trunc(Number(e.target.value)) || 0 })} aria-label="Start" />
                <input type="number" value={p.step} title="Step" onChange={(e) => setPart(k, { step: Math.trunc(Number(e.target.value)) || 0 })} aria-label="Step" />
                <input type="number" min="1" max="12" value={p.width} title="Digits" onChange={(e) => setPart(k, { width: Math.min(12, whole(e.target.value, 1)) })} aria-label="Digits" />
                <select value={p.digits} onChange={(e) => setPart(k, { digits: e.target.value })} aria-label="Written as">
                  <option value="number">1, 2, 3</option>
                  <option value="capitals">A, B, C</option>
                  <option value="letters">a, b, c</option>
                </select>
                <select value={p.per?.[0] ?? ""} onChange={(e) => setPart(k, { per: e.target.value ? [e.target.value] : [] })} aria-label="Starts again">
                  <option value="">Counts through</option>
                  {FIELDS.map(([v, name]) => <option key={v} value={v}>Again for every {name.toLowerCase()}</option>)}
                </select>
              </>
            )}
            <button onClick={() => set({ parts: rule.parts.filter((_, i) => i !== k) })} aria-label={`Remove part ${k + 1}`}>×</button>
          </div>
        ))}
        <button className="add" onClick={() => set({ parts: [...rule.parts, partOf("text")] })}>Add part</button>
      </div>
    </div>
  );
}

function Numbering({ project, editable, keep, run }) {
  const [state, setState] = useState(() => saved(project));
  const [rule, setRule] = useState(() => state.rules[0] ?? usual());
  const [was, setWas] = useState(() => state.rules[0]?.name ?? null);
  const [made, setMade] = useState(null);
  const [classes, setClasses] = useState([]);
  const [scope, setScope] = useState("shown");
  const [clear, setClear] = useState(false);
  const [note, setNote] = useState(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setState(saved(project)), [project.id, project.source]);
  const change = (next) => {
    setRule(next);
    setMade(null);
  };
  const store = (next) => {
    setState(next);
    keep(withPlatform(project.source, { numbering: next }));
  };
  const preview = async () => {
    setBusy(true);
    setNote(null);
    try {
      let elements;
      if (scope === "selection") {
        elements = (await run("get_selection"))?.selection?.elements ?? [];
        if (!elements.length) throw new Error("Nothing is selected in the model.");
      }
      const ask = (r) => run("numbering", { action: "preview", rule: r, shown: true, ...(elements ? { elements } : {}) });
      const all = await ask({ ...rule, classes: [] });
      setClasses([...new Set(all.numbered.map((n) => n.class).filter(Boolean))].sort());
      const answer = rule.classes.length ? await ask(rule) : all;
      setMade(compared(answer.numbered, state.marks));
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    setBusy(false);
  };
  const apply = () => {
    const nameless = made.rows.filter((r) => !r.globalId).length;
    store({ ...state, marks: written(state.marks, made.rows, clear) });
    setMade({ ...made, rows: made.rows.map((r) => (r.globalId ? { ...r, before: r.after } : r)) });
    setNote(`${made.rows.length - nameless} numbers kept in the project file.${nameless ? ` ${nameless} elements have no GlobalId and got none.` : ""}`);
  };
  const keepRule = () => {
    store({ ...state, rules: kept(state.rules, rule, was) });
    setWas(rule.name);
  };
  const removeRule = () => {
    const rules = state.rules.filter((r) => r.name !== was);
    store({ ...state, rules });
    change(rules[0] ?? usual());
    setWas(rules[0]?.name ?? null);
  };
  const open = (name) => {
    const found = state.rules.find((r) => r.name === name);
    change(found ?? usual(nextName(state.rules)));
    setWas(found?.name ?? null);
  };
  const show = async (row) => {
    await run("select", { ids: [row.id] }).catch((e) => setNote(String(e.message ?? e)));
    run("zoom_to", { target: "selection" });
    setNote(`${row.after || row.name} selected in the model: see it on the tab Model.`);
  };
  const download = () => {
    const url = URL.createObjectURL(new Blob([toCsv(made.rows)], { type: "text/csv" }));
    Object.assign(document.createElement("a"), { href: url, download: `${project.number || project.id} numbering.csv` }).click();
    setTimeout(() => URL.revokeObjectURL(url), 5000);
  };
  const changes = made?.rows.filter((r) => r.before !== r.after).length ?? 0;
  return (
    <section className="sheet numbering">
      <PageTools>
        <Group name="Numbers">
          <Large icon="view.list" label="Preview" disabled={busy} onClick={preview} />
          <Large icon="status.success" label="Apply" disabled={!editable || !made || (changes === 0 && !clear)} onClick={apply} />
          <Large icon="file.download" label="Export CSV" disabled={!made} onClick={download} />
        </Group>
        <Group name="Numbering">
          <Large icon="list.item-add" label="New" onClick={() => open(null)} />
          <Large icon="file.save" label="Keep" disabled={!editable || !rule.name.trim()} onClick={keepRule} />
        </Group>
      </PageTools>
      <h1>Numbering</h1>
      <p className="lead">Numbers for the elements of the models in the view, in the order they stand in the building. Preview them first; applying keeps them in the project file, by the GlobalId of each element. The models themselves stay as they are.</p>
      {note && <p className="note">{note}</p>}
      <div className="pi-actions">
        <select value={was ?? ""} onChange={(e) => open(e.target.value)} aria-label="Numbering">
          <option value="">New numbering</option>
          {state.rules.map((r) => <option key={r.name}>{r.name}</option>)}
        </select>
        <input value={rule.name} onChange={(e) => setRule({ ...rule, name: e.target.value })} aria-label="Name of the numbering" />
        <select value={scope} onChange={(e) => { setScope(e.target.value); setMade(null); }} aria-label="For which elements">
          <option value="shown">Everything in view</option>
          <option value="selection">The selection</option>
        </select>
        {was && <button disabled={!editable} onClick={removeRule}>Delete numbering</button>}
      </div>
      <Rule rule={rule} onChange={change} classes={classes} />
      <label className="check">
        <input type="checkbox" checked={clear} onChange={(e) => setClear(e.target.checked)} />
        Take the numbers off every other element of the project
      </label>
      {made && (
        <>
          <h2>Preview</h2>
          <p className="lead small">{made.rows.length} elements · {changes} get another number</p>
          {made.doubles.length > 0 && <p className="note">Occurs more than once: {made.doubles.slice(0, 8).join(", ")}{made.doubles.length > 8 ? ` and ${made.doubles.length - 8} more` : ""}</p>}
          <table className="users">
            <thead><tr><th>Now</th><th>New</th><th>Class</th><th>Type</th><th>Level</th><th>Name</th><th /></tr></thead>
            <tbody>
              {made.rows.slice(0, 500).map((r) => (
                <tr key={r.id}>
                  <td>{r.before || "–"}</td>
                  <td>{r.before === r.after ? r.after : <strong>{r.after || "–"}</strong>}</td>
                  <td>{r.class}</td>
                  <td>{r.type}</td>
                  <td>{r.level}</td>
                  <td>{r.name}</td>
                  <td><button onClick={() => show(r)} title="Selects this element in the model">3D</button></td>
                </tr>
              ))}
            </tbody>
          </table>
          {made.rows.length > 500 && <p className="lead small">The first 500 are listed; the CSV file has all of them.</p>}
        </>
      )}
    </section>
  );
}

/** Beside the model: the number of the element that is selected, to read and to change. */
function Pane({ project, editable, keep, selection }) {
  const state = saved(project);
  const id = String(selection?.properties?.GlobalId ?? selection?.properties?.Id ?? "");
  const mark = state.marks[id] ?? "";
  const [text, setText] = useState(mark);
  useEffect(() => setText(mark), [id, mark]);
  const store = () => {
    if (text.trim() === mark) return;
    keep(withPlatform(project.source, { numbering: { ...state, marks: written(state.marks, [{ globalId: id, after: text.trim() }], false) } }));
  };
  const twice = text.trim() && Object.entries(state.marks).some(([other, m]) => other !== id && m === text.trim());
  return (
    <div>
      <p className="picked">{Object.keys(state.marks).length} elements have a number</p>
      {!id && <p className="hint">Select an element in the model to see its number.</p>}
      {id && (
        <label className="field">
          <span>Number</span>
          <input value={text} disabled={!editable} onChange={(e) => setText(e.target.value)} onBlur={store} onKeyDown={(e) => e.key === "Enter" && store()} aria-label="Number" />
        </label>
      )}
      {twice && <p className="hint">Another element has this number too.</p>}
    </div>
  );
}

export default {
  id: "numbering",
  name: "Numbering",
  version: "0.1",
  publisher: "OpenAEC",
  description: "Numbers for the elements of the models by a rule: which classes, in what order through the building, and what a number is made of, with a preview before they are kept.",
  tabs: [{ id: "numbering", name: "Numbering", render: (props) => <Numbering {...props} /> }],
  panes: [{ id: "numbering", name: "Number", render: (props) => <Pane {...props} /> }],
};
