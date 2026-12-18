import React, { useEffect, useRef, useState } from "react";
import { useStored } from "./store.js";
import { PLATFORM, PROJECT, withPlatform } from "./project.js";
import { opensInPdfStudio } from "./PdfStudio.jsx";

// The drawings of the project in the model: a PDF (or DWG, DXF) of the project's documents is laid
// on a level as lines, at its scale and with its origin where it belongs, and shows in 3D among
// the models. It can be turned in 3D about its origin: about the upright axis to lie along the
// building, and upright itself, as a section or an elevation stands. Off until it is ticked. The
// level, the scale, the place and the turn of each drawing are kept in the project file
// (`openaec::platform.drawings`).

const SCALES = [20, 50, 100, 200, 500, 1000];
// the kinds of drawing, in the order they are listed, with their names
const KINDS = [["plan", "Plans"], ["foundation", "Foundation"], ["pile plan", "Pile plans"], ["section", "Sections"], ["elevation", "Elevations"], ["detail", "Details"], ["site", "Site"], ["cpt positions", "CPT positions"], ["overview", "Overviews"], ["other", "Other"]];
const kindOf = (d) => (KINDS.some(([k]) => k === d.kind) ? d.kind : "other");
const number = (text) => Number(String(text).replace(",", "."));

export default function Drawings({ project, run, ready, session, editable, keep, onNote, onSaid, title, folded, onPdf, filter, onBox }) {
  // a drawing that is switched on cuts the model at its height, so it lies on top of what is left
  const [cuts, setCuts] = useStored("obp.drawings.cut", true);
  // the drawing the model is cut at now
  const cutAt = useRef(null);
  const uncut = async () => {
    if (cutAt.current === null) return;
    cutAt.current = null;
    await Promise.resolve(run("section_box", { enabled: false })).catch(() => {});
    onBox?.(false);
  };
  // cuts the model just above drawing `file` (the underlay `index`): a flat drawing only, one
  // that stands upright (a section, an elevation) is seen from its side as it is
  const cut = async (file, index) => {
    if (!cuts) return;
    try {
      const listed = await run("underlays", { action: "list" });
      const mine = listed?.underlays?.[index];
      if (!mine || (mine.turned ?? []).slice(0, 2).some((degrees) => Math.abs(degrees) > 0.5)) return;
      const level = (listed.levels ?? []).find((l) => l.path === mine.level || l.name === mine.level);
      const height = (level?.elevation ?? 0) + (mine.height ?? 0);
      await run("section_box", { enabled: true, fit: "shown" });
      // (two centimetres over it: the drawing itself stays whole)
      await run("section_box", { max: [null, null, height + 0.02] });
      cutAt.current = file;
      onBox?.(true);
    } catch {
      // the drawing lies under everything of the model: nothing is left to cut
      cutAt.current = file;
      await uncut();
    }
  };
  // of this session of the viewer: the underlay each drawing is (by its address), and the levels
  const [laid, setLaid] = useState({});
  const [levels, setLevels] = useState([]);
  const [open, setOpen] = useState(null);
  const [drafts, setDrafts] = useState({});
  const [busy, setBusy] = useState(null);
  // the groups that are folded away: a party, or a kind of drawing of a party
  const [folds, setFolds] = useState({});
  const fold = (key) => setFolds((all) => ({ ...all, [key]: !all[key] }));
  // the version of a drawing that is laid, where it has more than one: by the drawing, the file
  const [picked, setPicked] = useState({});
  const fileOf = (url) => picked[url] ?? url;
  useEffect(() => {
    setLaid({});
    setLevels([]);
    setDrafts({});
  }, [session]);
  const drawings = project.links.filter((l) => /[.](pdf|dxf|dwg|ifccad)$/i.test(l.url) && (!filter || filter(l.label)));
  if (drawings.length === 0 && !editable) return null;
  const saved = (url) => project.drawings.find((d) => d.file === url);
  const of = (url) => drafts[url] ?? { level: saved(url)?.level ?? "", scale: String(saved(url)?.scale ?? 100), x: saved(url)?.offset ? String(saved(url).offset[0]) : "", y: saved(url)?.offset ? String(saved(url).offset[1]) : "", z: String(saved(url)?.height ?? 0), rx: String(saved(url)?.turned?.[0] ?? 0), ry: String(saved(url)?.turned?.[1] ?? 0), rz: String(saved(url)?.turned?.[2] ?? 0), page: String(saved(url)?.page ?? 1) };
  const angle = (text) => (Number.isFinite(number(text)) ? number(text) : 0);
  const values = (url) => {
    const d = of(url);
    const scale = number(d.scale), x = number(d.x), y = number(d.y);
    return { level: d.level || undefined, scale: Number.isFinite(scale) && scale > 0 ? scale : 100, offset: d.x !== "" && d.y !== "" && Number.isFinite(x) && Number.isFinite(y) ? [x, y] : undefined, turned: [angle(d.rx), angle(d.ry), angle(d.rz)], height: angle(d.z), page: Math.max(1, Math.round(number(d.page)) || 1) };
  };
  const shown = (url) => laid[fileOf(url)]?.shown === true;
  // another version of the drawing: the one that lay there goes, this one comes at the same place
  const pick = async (url, file) => {
    const was = fileOf(url);
    if (was === file) return;
    const lay = laid[was]?.shown === true;
    if (lay) {
      await run("underlays", { action: "set", index: laid[was].index, shown: false }).catch(() => {});
      setLaid((all) => ({ ...all, [was]: { ...all[was], shown: false } }));
    }
    setPicked((all) => ({ ...all, [url]: file }));
    if (lay) toggle(url, file);
  };
  // the lines of a drawing as an IFCX drawing at full size, kept in the project beside it
  const convert = async (d) => {
    setBusy(d.url);
    onNote(null);
    try {
      const made = await run("convert_drawing", { url: fileOf(d.url), scale: values(d.url).scale });
      const folder = project.file.replace(/[.]project[.]ifcx$/, "");
      const name = decodeURIComponent(fileOf(d.url).split("/").pop()).replace(/[.][a-z0-9]+$/i, "") + ".ifccad";
      const answer = await fetch(`${folder}/${encodeURIComponent(name)}`, { method: "PUT", body: made.text });
      if (!answer.ok) throw new Error(`this server does not keep files (HTTP ${answer.status})`);
      const platform = project.source.data.find((n) => n.attributes?.[PROJECT])?.attributes?.[PLATFORM] ?? {};
      const path = `${folder.split("/").pop()}/${name}`;
      keep(withPlatform(project.source, { documents: [...(platform.documents ?? []).filter((x) => x.path !== path), { label: `${d.label} (IFCX)`, path, party: d.party ?? "" }] }));
      (onSaid ?? onNote)(`${name}: ${made.lines} lines as an IFCX drawing${made.left_out ? `, ${made.left_out} things left out (texts, hatches)` : ""}`);
    } catch (e) {
      onNote(`The drawing could not be made an IFCX drawing: ${e.message ?? e}`);
    }
    setBusy(null);
  };

  const toggle = async (url, version) => {
    const file = version ?? fileOf(url);
    setBusy(url);
    onNote(null);
    try {
      if (laid[file] === undefined) {
        const answer = await run("open_underlay", { url: file, ...values(url) });
        const mine = answer.underlays?.[answer.index];
        setLevels(answer.levels ?? []);
        setLaid((all) => ({ ...all, [file]: { index: answer.index, shown: true } }));
        await cut(file, answer.index);
        // where the viewer laid it (in the middle of the model, without a place of its own)
        if (mine) setDrafts((all) => ({ ...all, [url]: { ...of(url), x: String(Math.round(mine.offset[0] * 1000) / 1000), y: String(Math.round(mine.offset[1] * 1000) / 1000), level: mine.level } }));
      } else {
        const next = !laid[file].shown;
        await run("underlays", { action: "set", index: laid[file].index, shown: next, ...(next ? values(url) : {}) });
        setLaid((all) => ({ ...all, [file]: { ...all[file], shown: next } }));
        if (next) await cut(file, laid[file].index);
        else if (cutAt.current === file) await uncut();
      }
    } catch (e) {
      onNote(`The drawing could not be laid in the model: ${e.message ?? e}`);
    }
    setBusy(null);
  };
  const change = async (url, patch) => {
    const draft = { ...of(url), ...patch };
    setDrafts((all) => ({ ...all, [url]: draft }));
    if (laid[fileOf(url)] === undefined) return;
    const scale = number(draft.scale), x = number(draft.x), y = number(draft.y);
    const set = { action: "set", index: laid[fileOf(url)].index };
    if (Number.isFinite(scale) && scale > 0) set.scale = scale;
    if (draft.x !== "" && draft.y !== "" && Number.isFinite(x) && Number.isFinite(y)) set.offset = [x, y];
    if (draft.level) set.level = draft.level;
    set.turned = [angle(draft.rx), angle(draft.ry), angle(draft.rz)];
    set.height = angle(draft.z);
    await run("underlays", set).catch((e) => onNote(String(e.message ?? e)));
  };
  const save = (url) => {
    const v = values(url);
    const rest = project.drawings.filter((d) => d.file !== url);
    keep(withPlatform(project.source, { drawings: [...rest, { file: url, level: v.level ?? "", scale: v.scale, offset: v.offset ?? null, turned: v.turned, height: v.height, ...(v.page > 1 ? { page: v.page } : {}) }] }));
  };
  // a drawing from this computer: put in the project's folder and named among its documents
  const upload = async (file) => {
    const folder = project.file.replace(/[.]project[.]ifcx$/, "");
    const name = file.name.replace(/[\\/:*?"<>|]+/g, "_");
    try {
      const answer = await fetch(`${folder}/${encodeURIComponent(name)}`, { method: "PUT", body: file });
      if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
      const platform = project.source.data.find((n) => n.attributes?.[PROJECT])?.attributes?.[PLATFORM] ?? {};
      const path = `${folder.split("/").pop()}/${name}`;
      keep(withPlatform(project.source, { documents: [...(platform.documents ?? []).filter((d) => d.path !== path), { label: name, path }] }));
    } catch (e) {
      onNote(`This server does not keep files, so the drawing could not be added (${e.message}).`);
    }
  };

  return (
    <>
      <div className="left-panel-toolbar">
        {title ?? <span className="left-panel-title">Drawings in 3D</span>}
        <label className="bar-tick" title="A drawing that is switched on cuts the model at its height, so the drawing lies on top of what is left of the model. A click on the name of a drawing that shows cuts the model at that one.">
          <input
            type="checkbox"
            checked={cuts}
            onChange={(e) => {
              setCuts(e.target.checked);
              if (!e.target.checked) uncut();
            }}
          />
          Cut model
        </label>
      </div>
      <ul className={folded ? "models drawings folded" : "models drawings"}>
        {/* by whose they are, and under each party by kind of drawing */}
        {[...new Set(drawings.map((d) => d.party || ""))].sort((x, y) => (x === "" ? 1 : y === "" ? -1 : x.localeCompare(y))).map((party) => {
          const ofParty = drawings.filter((d) => (d.party || "") === party);
          const partyKey = `p:${party}`;
          return (
            <React.Fragment key={partyKey}>
              <li className="drawing-group">
                <button className="doc-party" onClick={() => fold(partyKey)} aria-expanded={!folds[partyKey]}>
                  <span className="fold-mark">{folds[partyKey] ? "▸" : "▾"}</span>
                  {party === "Other" ? "Other documents" : party || "Not sorted yet"} ({ofParty.length})
                </button>
              </li>
              {!folds[partyKey] &&
                KINDS.map(([kind, name]) => {
                  const list = ofParty.filter((d) => kindOf(d) === kind);
                  if (list.length === 0) return null;
                  const key = `${partyKey}/${kind}`;
                  return (
                    <React.Fragment key={key}>
                      <li className="drawing-group kind">
                        <button className="doc-party" onClick={() => fold(key)} aria-expanded={!folds[key]}>
                          <span className="fold-mark">{folds[key] ? "▸" : "▾"}</span>
                          {name} ({list.length})
                        </button>
                      </li>
                      {!folds[key] &&
                        list.map((d) => (
                      <li key={d.url} className={open === d.url ? "model open" : "model"}>
                        <div className="model-row">
                          <input type="checkbox" checked={shown(d.url)} disabled={!ready || busy === d.url} onChange={() => toggle(d.url)} aria-label={`Show ${d.label} in the model`} />
                          <button
                            className="model-name"
                            onClick={() => {
                              setOpen(open === d.url ? null : d.url);
                              // of the drawings that show, the one clicked is the one the model is cut at
                              const file = fileOf(d.url);
                              if (laid[file]?.shown && cutAt.current !== file) cut(file, laid[file].index);
                            }}
                            title={`${d.label}: lay it in the model, on a level`}
                          >
                            {d.label}
                          </button>
                          {saved(d.url) && <span className="version-chip" title="Its place is kept in the project file">1:{saved(d.url).scale}</span>}
                        </div>
                        {open === d.url && (
                          <div className="model-body">
                            {(d.versions ?? []).length > 1 && (
                              <label className="field">
                                <span>Version</span>
                                <select value={fileOf(d.url)} onChange={(e) => pick(d.url, e.target.value)} aria-label={`Version of ${d.label}`} title="The versions of this drawing, by the day they were sent; each is laid at the same place">
                                  {[...d.versions].reverse().map((v, k) => (
                                    <option key={`${v.url}|${k}`} value={v.url}>
                                      {v.date}{v.sending ? ` · ${v.sending.replace(/^\d+ \d\d-\d\d-\d{4} ?/, "")}` : ""}
                                    </option>
                                  ))}
                                </select>
                              </label>
                            )}
                            <label className="field">
                              <span>Level</span>
                              <select value={of(d.url).level} disabled={!editable} onChange={(e) => change(d.url, { level: e.target.value })}>
                                <option value="">{levels.length ? "Lowest level" : "Lowest level (shown once laid)"}</option>
                                {levels.map((l) => (
                                  <option key={l.path} value={l.path}>
                                    {l.name} ({l.elevation.toFixed(2)} m)
                                  </option>
                                ))}
                              </select>
                            </label>
                            <label className="field">
                              <span>Scale</span>
                              <select value={of(d.url).scale} disabled={!editable} onChange={(e) => change(d.url, { scale: e.target.value })}>
                                {[...new Set([Number(of(d.url).scale), ...SCALES])].filter(Number.isFinite).sort((a, b) => a - b).map((s) => (
                                  <option key={s} value={String(s)}>
                                    {s === 1 ? "1:1 (CAD, metres)" : `1:${s}`}
                                  </option>
                                ))}
                              </select>
                            </label>
                            <div className="place" title="Where the origin of the drawing lies in the model (metres)">
                              {[["x", "X"], ["y", "Y"]].map(([key, label]) => (
                                <label key={key}>
                                  <span>{label}</span>
                                  <input value={of(d.url)[key]} disabled={!editable} onChange={(e) => change(d.url, { [key]: e.target.value })} aria-label={`${label} of ${d.label}`} />
                                </label>
                              ))}
                            </div>
                            <div className="place" title="How high the origin of the drawing lies above its level (metres)">
                              <label>
                                <span>Z</span>
                                <input value={of(d.url).z} disabled={!editable} onChange={(e) => change(d.url, { z: e.target.value })} aria-label={`Height of ${d.label}`} />
                              </label>
                              {/[.]pdf$/i.test(d.url) && (
                                <label title="The page of the PDF that is laid: read when the drawing is laid, so tick it off and on in a new session of the viewer to lay another page">
                                  <span>Page</span>
                                  <input value={of(d.url).page} disabled={!editable || laid[fileOf(d.url)] !== undefined} onChange={(e) => setDrafts((all) => ({ ...all, [d.url]: { ...of(d.url), page: e.target.value } }))} aria-label={`Page of ${d.label}`} />
                                </label>
                              )}
                              <label title="Flat on the level as a plan, or upright as a section or an elevation stands">
                                <span>Lies</span>
                                <select value={angle(of(d.url).rx) === 90 && angle(of(d.url).ry) === 0 ? "upright" : angle(of(d.url).rx) === 0 && angle(of(d.url).ry) === 0 ? "flat" : "free"} disabled={!editable} onChange={(e) => e.target.value !== "free" && change(d.url, { rx: e.target.value === "upright" ? "90" : "0", ry: "0" })} aria-label={`How ${d.label} lies`}>
                                  <option value="flat">Flat</option>
                                  <option value="upright">Upright</option>
                                  <option value="free">Turned freely</option>
                                </select>
                              </label>
                            </div>
                            <div className="place turn" title="Turned about its origin, in degrees: about the model's x, y and upright z axis, in that order">
                              {[["rx", "Turn X"], ["ry", "Turn Y"], ["rz", "Turn Z"]].map(([key, label]) => (
                                <label key={key}>
                                  <span>{label}</span>
                                  <input value={of(d.url)[key]} disabled={!editable} onChange={(e) => change(d.url, { [key]: e.target.value })} aria-label={`${label} of ${d.label}`} />
                                </label>
                              ))}
                              <button className="in-pdf" disabled={!editable} onClick={() => change(d.url, { rz: String((angle(of(d.url).rz) + 90) % 360) })} title="A quarter turn about the upright axis">
                                +90°
                              </button>
                            </div>
                            {editable && (
                              <div className="place-actions">
                                <button onClick={() => save(d.url)} title="Keeps the level, the scale and the place of this drawing in the project file">
                                  Save place
                                </button>
                                <a href={fileOf(d.url)} target="_blank" rel="noreferrer">
                                  Open the file
                                </a>
                                {!/[.]ifccad$/i.test(d.url) && (
                                  <button disabled={!ready || busy === d.url} onClick={() => convert(d)} title="Makes the lines of this drawing an IFCX drawing at full size, kept in the project beside it">
                                    To IFCX
                                  </button>
                                )}
                                {onPdf && opensInPdfStudio(fileOf(d.url)) && <button onClick={() => onPdf({ url: fileOf(d.url), label: d.label })}>PDF Studio</button>}
                              </div>
                            )}
                          </div>
                        )}
                      </li>
                        ))}
                    </React.Fragment>
                  );
                })}
            </React.Fragment>
          );
        })}
      </ul>
      {editable && !folded && (
        <label className="upload">
          Add drawing (PDF, DXF, DWG)…
          <input type="file" accept=".pdf,.dxf,.dwg" onChange={(e) => e.target.files[0] && upload(e.target.files[0])} />
        </label>
      )}
    </>
  );
}
