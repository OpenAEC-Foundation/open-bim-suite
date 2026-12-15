import { Group, Large, PageTools } from "../../Ribbon.jsx";
import React, { useEffect, useMemo, useState } from "react";
import { withModel, withPlatform } from "../../project.js";
import { drivingOrder, orderedModel, pdfText, pilesOf, proposeMatch, readSpecification, typesOf } from "./piles.js";

// The extension Contractor: the work the contractor puts out, trade by trade. A package (concrete,
// steel, piles) names who gets it and the models it is taken from; the documents that come back
// (a pile drawing, a calculation) are received on it and checked, by a party the check is put out
// to (the structural engineer) or by the contractor itself as a second opinion; and a checklist is
// ticked off before the order goes out. For the piles the order itself comes into the model: the
// lines of the supplier's specification are matched to the piles of the structural models, and the
// piles as ordered are made a model of their own, with the order of driving.
//
// It is kept in the project file (`openaec::platform.contractor`); the model of the ordered piles
// is an IFCX file in the folder of the project.

const id = () => (crypto.randomUUID ? crypto.randomUUID() : `c-${Date.now()}-${Math.round(Math.random() * 1e6)}`);
const today = () => new Date().toISOString().slice(0, 10);
const TRADES = ["Piles", "Concrete", "Steel", "Precast concrete", "Timber", "Masonry", "Installations", "Earthworks", "Other"];
const STATES = ["To put out", "Quotation asked", "Ordered", "Documents received", "Checked", "Released"];
const CHECKED = ["Not checked", "Being checked", "Remarks", "Approved"];
// what is checked before an order goes out, by trade
const CHECKLISTS = {
  Piles: [
    "Order length per pile type compared with the foundation advice",
    "Level of the pile heads against NAP, and the site level it is measured from",
    "Extra length ordered (over-length) agreed, and what happens to what is cut off",
    "May the piles be driven deeper than ordered, and to which level at most",
    "CPTs and the foundation advice are with the piling contractor",
    "Survey of the neighbouring buildings before the work (recorded)",
    "Vibrations: forecast made, limits agreed, measuring arranged",
    "Tension piles: number, places, reinforcement and length",
    "Head reinforcement and the bars into the foundation as on the drawing",
    "The supplier's pile calculation checked by the structural engineer",
    "Pile plan and pile numbers the same as the order",
    "Order of driving and the way of the rig over the site",
  ],
  Concrete: ["Concrete strength and exposure classes as in the calculation", "Reinforcement drawings checked by the structural engineer", "Pour sequence and joints agreed", "Formwork and propping calculated", "Cover and spacers", "Test cubes and curing arranged"],
  Steel: ["Workshop drawings checked against the structural model", "Connections calculated and checked", "Steel grade, execution class and certificates", "Conservation and fire protection", "Anchors and base plates match the concrete", "Order of assembly and stability during assembly"],
};
const checklist = (trade) => (CHECKLISTS[trade] ?? ["Scope and quantities agreed", "Drawings and calculations received", "Checked by the structural engineer", "Planning and delivery agreed"]).map((text) => ({ id: id(), text, done: false, by: "", date: "", note: "" }));
const newPackage = (trade) => ({ id: id(), trade, name: trade, subcontractor: "", status: STATES[0], models: [], received: [], check: { by: "outsourced", party: "", status: CHECKED[0], note: "" }, checklist: checklist(trade) });

function Contractor({ project, editable, keep, run }) {
  const saved = project.source.data.find((n) => n.attributes?.["openaec::project"])?.attributes?.["openaec::platform"]?.contractor;
  const [state, setState] = useState(() => saved ?? { packages: [], piles: { lines: [], total: null, source: "", match: {} } });
  const [changed, setChanged] = useState(false);
  const [open, setOpen] = useState(null);
  const [piles, setPiles] = useState([]);
  const [note, setNote] = useState(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    setState(saved ?? { packages: [], piles: { lines: [], total: null, source: "", match: {} } });
    setChanged(false);
  }, [project.id, project.source]);
  const { packages } = state;
  const order = state.piles;
  const set = (patch) => {
    setState((s) => ({ ...s, ...patch }));
    setChanged(true);
  };
  const setPackage = (p) => set({ packages: packages.map((x) => (x.id === p.id ? p : x)) });
  const setOrder = (patch) => set({ piles: { ...order, ...patch } });
  const parties = project.parties.map((p) => p.name).filter(Boolean);
  const documents = [...project.reports.map((r) => ({ key: `report:${r.id}`, label: r.title })), ...project.links.map((l) => ({ key: `document:${l.url}`, label: l.label, url: l.url }))];
  const types = useMemo(() => typesOf(piles), [piles]);
  const matched = piles.filter((p) => order.lines[order.match[p.type]]);

  // the piles of the models shown, as the viewer has them
  const readPiles = async () => {
    setBusy(true);
    setNote(null);
    try {
      const found = [];
      for (const text of ["IfcPile", "funderingspaal", "FP_"]) {
        const answer = await run("find_elements", { text, details: true, limit: 5000 });
        found.push(...(answer?.elements ?? []));
      }
      const list = pilesOf(found);
      setPiles(list);
      setNote(list.length ? null : "No piles in the models shown. Switch on the structural models that hold the piles and read again.");
      if (list.length && Object.keys(order.match).length === 0 && order.lines.length) setOrder({ match: proposeMatch(typesOf(list), order.lines) });
    } catch (e) {
      setNote(`The models could not be read: ${e?.message ?? "the viewer does not answer"}`);
    }
    setBusy(false);
  };
  const readPdf = async (url, label) => {
    setBusy(true);
    setNote(null);
    try {
      const { lines, total } = readSpecification(await pdfText(url));
      if (lines.length === 0) setNote("No pile specification found in the first pages of this PDF. The lines can be typed in.");
      else setOrder({ lines, total, source: label, match: proposeMatch(types, lines) });
    } catch (e) {
      setNote(`The PDF could not be read: ${e.message ?? e}`);
    }
    setBusy(false);
  };
  const makeModel = async () => {
    setBusy(true);
    setNote(null);
    try {
      const { ifcx, counts } = orderedModel({ piles, lines: order.lines, match: order.match, order: drivingOrder(matched), title: `${project.number} ${project.name} - piles as ordered` });
      const folder = project.file.replace(/[.]project[.]ifcx$/, "");
      const name = `${project.number || project.id} Piles as ordered.ifcx`;
      const text = JSON.stringify(ifcx);
      const answer = await fetch(`${folder}/${encodeURIComponent(name)}`, { method: "PUT", headers: { "Content-Type": "application/json" }, body: text });
      if (!answer.ok) throw new Error(`this server does not keep files (HTTP ${answer.status})`);
      const path = `${folder.split("/").pop()}/${name}`;
      const file = withModel(withPlatform(project.source, { contractor: { ...state, piles: { ...order, made: { date: today(), counts } } } }), path, `${project.number} Piles as ordered`, `IFCX · ${(text.length / 1e6).toFixed(1).replace(".", ",")} MB`, "Contractor", `From ${order.source || "the pile specification"}: ${matched.length} piles`);
      await keep(file);
      setChanged(false);
      setNote(`Model made: ${matched.length} piles (${counts.same} as designed, ${counts.longer} longer, ${counts.shorter} shorter, ${counts.section} with another section). Switch it on under Models; reload the page if it was shown before.`);
    } catch (e) {
      setNote(`The model could not be made: ${e.message ?? e}`);
    }
    setBusy(false);
  };

  const number = (text) => Number(String(text).replace(",", "."));
  const save = async () => {
    await keep(withPlatform(project.source, { contractor: state }));
    setChanged(false);
  };
  const addLine = () => setOrder({ lines: [...order.lines, { ident: "", count: 0, width: 250, depth: 250, length: 20, strands: 4, strand: 9.3 }] });
  return (
    <section className="sheet options contractor">
      <PageTools>
        <Group name="Piles">
          <Large icon="pile.columns" label="Read piles" disabled={busy || !run} onClick={readPiles} />
          <Large icon="list.item-add" label="Add line" disabled={!editable} onClick={addLine} />
          <Large icon="view.grid" label="Make model" disabled={!editable || busy || !matched.length} onClick={makeModel} />
        </Group>
        <Group name="Project">
          <Large icon="file.save" label="Save" disabled={!editable || !changed} title="Save in the project file" onClick={save} />
        </Group>
      </PageTools>
      <h1>Contractor</h1>
      <p className="lead">The work that is put out, trade by trade: who gets it, the models it is taken from, the documents that come back and their check, and the checklist before the order goes out. Kept in the project file.</p>

      <h2>Work put out ({packages.length})</h2>
      {packages.map((p) => {
        const done = p.checklist.filter((c) => c.done).length;
        return (
          <div key={p.id} className="pi-party">
            <div className="con-head">
              <label className="pi-field">
                <span>Trade</span>
                <select value={p.trade} disabled={!editable} onChange={(e) => setPackage({ ...p, trade: e.target.value })}>
                  {TRADES.map((t) => (
                    <option key={t}>{t}</option>
                  ))}
                </select>
              </label>
              <label className="pi-field">
                <span>Package</span>
                <input value={p.name} disabled={!editable} onChange={(e) => setPackage({ ...p, name: e.target.value })} />
              </label>
              <label className="pi-field">
                <span>Put out to</span>
                <select value={p.subcontractor} disabled={!editable} onChange={(e) => setPackage({ ...p, subcontractor: e.target.value })}>
                  <option value="">Nobody yet</option>
                  {[...new Set([p.subcontractor, ...parties])].filter(Boolean).map((x) => (
                    <option key={x}>{x}</option>
                  ))}
                </select>
              </label>
              <label className="pi-field">
                <span>Status</span>
                <select value={p.status} disabled={!editable} onChange={(e) => setPackage({ ...p, status: e.target.value })}>
                  {STATES.map((s) => (
                    <option key={s}>{s}</option>
                  ))}
                </select>
              </label>
              <button className="pi-remove" onClick={() => setOpen(open === p.id ? null : p.id)}>
                {open === p.id ? "Close" : `Open · checklist ${done}/${p.checklist.length}`}
              </button>
              {editable && (
                <button className="pi-remove" onClick={() => set({ packages: packages.filter((x) => x.id !== p.id) })}>
                  Remove
                </button>
              )}
            </div>
            {open === p.id && (
              <div className="con-body">
                <div>
                  <h3>Models it is taken from</h3>
                  {project.models.map((m) => (
                    <label key={m.id} className="con-tick">
                      <input type="checkbox" checked={p.models.includes(m.path)} disabled={!editable} onChange={() => setPackage({ ...p, models: p.models.includes(m.path) ? p.models.filter((x) => x !== m.path) : [...p.models, m.path] })} />
                      <span>{m.name}</span>
                    </label>
                  ))}
                </div>
                <div>
                  <h3>Documents received ({p.received.length})</h3>
                  {p.received.map((r) => (
                    <div key={r.key} className="con-received">
                      <span>{documents.find((d) => d.key === r.key)?.label ?? r.key}</span>
                      <span className="lead small">{r.date}</span>
                      {editable && <button onClick={() => setPackage({ ...p, received: p.received.filter((x) => x.key !== r.key) })}>×</button>}
                    </div>
                  ))}
                  {editable && (
                    <select value="" onChange={(e) => e.target.value && setPackage({ ...p, received: [...p.received, { key: e.target.value, date: today() }], status: p.status === "Ordered" ? "Documents received" : p.status })} aria-label="Receive a document">
                      <option value="">Receive a document of the project…</option>
                      {documents.filter((d) => !p.received.some((r) => r.key === d.key)).map((d) => (
                        <option key={d.key} value={d.key}>
                          {d.label}
                        </option>
                      ))}
                    </select>
                  )}
                  <h3>Check of what came back</h3>
                  <label className="con-tick">
                    <input type="radio" checked={p.check.by === "outsourced"} disabled={!editable} onChange={() => setPackage({ ...p, check: { ...p.check, by: "outsourced" } })} />
                    <span>Put out to</span>
                    <select value={p.check.party} disabled={!editable || p.check.by !== "outsourced"} onChange={(e) => setPackage({ ...p, check: { ...p.check, party: e.target.value } })} aria-label="Checked by">
                      <option value="">Choose a party</option>
                      {[...new Set([p.check.party, ...parties])].filter(Boolean).map((x) => (
                        <option key={x}>{x}</option>
                      ))}
                    </select>
                  </label>
                  <label className="con-tick">
                    <input type="radio" checked={p.check.by === "own"} disabled={!editable} onChange={() => setPackage({ ...p, check: { ...p.check, by: "own" } })} />
                    <span>Checked by the contractor itself</span>
                  </label>
                  <label className="con-tick">
                    <input type="radio" checked={p.check.by === "both"} disabled={!editable} onChange={() => setPackage({ ...p, check: { ...p.check, by: "both" } })} />
                    <span>Put out, and checked again by the contractor (second opinion)</span>
                  </label>
                  <label className="pi-field">
                    <span>Outcome</span>
                    <select value={p.check.status} disabled={!editable} onChange={(e) => setPackage({ ...p, check: { ...p.check, status: e.target.value } })}>
                      {CHECKED.map((s) => (
                        <option key={s}>{s}</option>
                      ))}
                    </select>
                  </label>
                </div>
                <div className="con-list">
                  <h3>
                    Checklist before the order ({done}/{p.checklist.length})
                  </h3>
                  {p.checklist.map((c) => {
                    const setItem = (patch) => setPackage({ ...p, checklist: p.checklist.map((x) => (x.id === c.id ? { ...x, ...patch } : x)) });
                    return (
                      <div key={c.id} className="con-item">
                        <input type="checkbox" checked={c.done} disabled={!editable} onChange={(e) => setItem({ done: e.target.checked, date: e.target.checked ? today() : "" })} aria-label={c.text} />
                        <input className="con-text" value={c.text} disabled={!editable} onChange={(e) => setItem({ text: e.target.value })} aria-label="What is checked" />
                        <input className="con-note" value={c.note} placeholder="Note" disabled={!editable} onChange={(e) => setItem({ note: e.target.value })} aria-label="Note" />
                        <span className="lead small">{c.date}</span>
                        {editable && <button onClick={() => setPackage({ ...p, checklist: p.checklist.filter((x) => x.id !== c.id) })}>×</button>}
                      </div>
                    );
                  })}
                  {editable && (
                    <button className="add" onClick={() => setPackage({ ...p, checklist: [...p.checklist, { id: id(), text: "New check", done: false, by: "", date: "", note: "" }] })}>
                      Add a check
                    </button>
                  )}
                </div>
              </div>
            )}
          </div>
        );
      })}
      {editable && (
        <div className="opt-range">
          <span>Put out</span>
          {TRADES.slice(0, 4).map((t) => (
            <button key={t} className="add" onClick={() => { const p = newPackage(t); set({ packages: [...packages, p] }); setOpen(p.id); }}>
              {t}
            </button>
          ))}
          <button className="add" onClick={() => { const p = newPackage("Other"); set({ packages: [...packages, p] }); setOpen(p.id); }}>
            Other
          </button>
        </div>
      )}

      <h2>Piles as ordered</h2>
      <p className="lead">The lines of the pile supplier's specification, matched to the pile types of the structural models. From them the piles as ordered are made a model of their own: each pile at its place with the section and length of its order line, coloured by how it compares with the design, and numbered in the order of driving.</p>
      <div className="opt-range">
        <select value="" disabled={busy} onChange={(e) => { const d = documents.find((x) => x.key === e.target.value); if (d?.url) readPdf(d.url, d.label); }} aria-label="Read the specification from a PDF">
          <option value="">Read the specification from a PDF of the project…</option>
          {documents.filter((d) => d.url && /[.]pdf$/i.test(d.url)).map((d) => (
            <option key={d.key} value={d.key}>
              {d.label}
            </option>
          ))}
        </select>
        <button className="add" disabled={busy || !run} onClick={readPiles}>
          Read the piles of the models shown
        </button>
        {editable && (
          <button className="add" onClick={addLine}>
            Add a line
          </button>
        )}
      </div>
      {note && <p className="lead">{note}</p>}
      {order.lines.length > 0 && (
        <table className="users">
          <thead>
            <tr>
              <th>Order line{order.source ? ` (${order.source})` : ""}</th>
              <th>Piles</th>
              <th>Section (mm)</th>
              <th>Length (m)</th>
              <th>Strands</th>
              <th>Matched in the models</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {order.lines.map((l, k) => {
              const setLine = (patch) => setOrder({ lines: order.lines.map((x, i) => (i === k ? { ...x, ...patch } : x)) });
              const got = piles.filter((p) => order.match[p.type] === k).length;
              return (
                <tr key={k}>
                  <td>{k + 1}{l.ident ? ` · ${l.ident}` : ""}</td>
                  <td><input value={l.count} disabled={!editable} onChange={(e) => setLine({ count: number(e.target.value) || 0 })} aria-label="Piles" /></td>
                  <td>{l.width} x {l.depth}</td>
                  <td><input value={l.length} disabled={!editable} onChange={(e) => setLine({ length: number(e.target.value) || 0 })} aria-label="Length" /></td>
                  <td>{l.strands} x {l.strand}</td>
                  <td className={piles.length && got !== l.count ? "con-differs" : ""}>{piles.length ? `${got} of ${l.count}` : "–"}</td>
                  <td>{editable && <button onClick={() => setOrder({ lines: order.lines.filter((_, i) => i !== k), match: {} })}>Remove</button>}</td>
                </tr>
              );
            })}
          </tbody>
          <tfoot>
            <tr>
              <th>Total</th>
              <th>{order.lines.reduce((n, l) => n + l.count, 0)}{order.total ? ` (the specification says ${order.total})` : ""}</th>
              <th colSpan={3} />
              <th>{piles.length ? `${matched.length} of ${piles.length} piles of the models` : ""}</th>
              <th />
            </tr>
          </tfoot>
        </table>
      )}
      {types.length > 0 && (
        <table className="users">
          <thead>
            <tr>
              <th>Pile type in the models</th>
              <th>Piles</th>
              <th>Section (mm)</th>
              <th>Length (m)</th>
              <th>Ordered by line</th>
              <th>Compared</th>
            </tr>
          </thead>
          <tbody>
            {types.map((t) => {
              const line = order.lines[order.match[t.type]];
              return (
                <tr key={t.type}>
                  <td>{t.type}</td>
                  <td>{t.count}</td>
                  <td>{t.section}</td>
                  <td>{t.length.toFixed(2)}</td>
                  <td>
                    <select value={order.match[t.type] ?? ""} disabled={!editable} onChange={(e) => setOrder({ match: { ...order.match, [t.type]: e.target.value === "" ? undefined : Number(e.target.value) } })} aria-label={`Order line of ${t.type}`}>
                      <option value="">Not ordered / not matched</option>
                      {order.lines.map((l, k) => (
                        <option key={k} value={k}>
                          {k + 1} · {l.count} x {l.width}x{l.depth} L={l.length.toFixed(2)}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td className={line && (line.width !== t.section || Math.abs(line.length - t.length) > 0.05) ? "con-differs" : ""}>
                    {line ? [line.width !== t.section ? `section ${line.width} against ${t.section}` : "", Math.abs(line.length - t.length) > 0.05 ? `${(line.length - t.length).toFixed(2)} m in length` : ""].filter(Boolean).join(", ") || "as designed" : "–"}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {editable && (
        <div className="pi-actions">
          <button className="add" disabled={busy || matched.length === 0} onClick={makeModel} title="Writes the piles as ordered as an IFCX model in the folder of the project and links it">
            Make the model of the ordered piles ({matched.length})
          </button>
          <button
            className="pi-save"
            disabled={!changed}
            onClick={save}
          >
            Save in the project file
          </button>
          <span className="pi-state">{changed ? "Not saved yet" : order.made ? `Model made on ${order.made.date}` : ""}</span>
        </div>
      )}
    </section>
  );
}

export default {
  id: "contractor",
  name: "Contractor",
  version: "0.1",
  publisher: "OpenAEC",
  description: "The work a contractor puts out: packages per trade with their models, the documents that come back and their check, a checklist before the order, and the piles as ordered as a model with the order of driving.",
  tabs: [{ id: "contractor", name: "Contractor", render: (props) => <Contractor {...props} /> }],
};
