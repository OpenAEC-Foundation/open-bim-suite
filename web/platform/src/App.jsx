import React, { useEffect, useMemo, useRef, useState } from "react";
import { connect } from "./viewer.js";
import { readProjects } from "./project.js";
import { useStored, ROLES, PARTIES, DEFAULT_USERS, DEFAULT_CHECKS, atLeast } from "./store.js";
import Admin from "./Admin.jsx";
import Checking from "./Checking.jsx";
import Ribbon, { Group, Large, Small, Tick, Column, Icon } from "./Ribbon.jsx";

// The themes of the Blueprint (design 0.4).
const THEMES = [["light", "Licht"], ["dark", "Donker"], ["blueprint", "Blueprint"], ["high-contrast-dark", "Hoog contrast donker"], ["high-contrast-light", "Hoog contrast licht"]];

// The BIM platform: the project is looked at, not changed. On the left the projects and, of the
// one chosen, its models: several can show together (ours, the architect's, a supplier's), each
// with its party, its versions and their status. In the middle the models in the viewer; on the
// right what the selected element is, what shows of each model, and the views.

const STATUS_CLASS = { Concept: "concept", "Ter controle": "review", Definitief: "final", Vervallen: "void" };
const Status = ({ value }) => <span className={`status ${STATUS_CLASS[value] ?? "concept"}`}>{value}</span>;
const VIEWER = "/viewer/index.html?embed=1&product=platform";
const nextLetter = (versions) => String.fromCharCode(65 + versions.length);

export default function App() {
  const [projects, setProjects] = useState(null);
  const [failed, setFailed] = useState(null);
  const [projectId, setProjectId] = useState(null);
  const [page, setPage] = useState("model");
  const [users, setUsers] = useStored("obp.users", DEFAULT_USERS);
  const [userId, setUserId] = useStored("obp.user", DEFAULT_USERS[0].id);
  const [parties, setParties] = useStored("obp.parties", {});
  const [views, setViews] = useStored("obp.views", {});
  const [checks, setChecks] = useStored("obp.checks", { auto: true, list: DEFAULT_CHECKS });
  const [theme, setTheme] = useStored("obp.theme", "light");
  useEffect(() => {
    document.documentElement.dataset.oaTheme = theme;
  }, [theme]);
  const user = users.find((u) => u.id === userId) ?? users[0];
  const role = user?.role ?? "kijker";

  // of the project shown: which models show, the version of each, the one whose versions are open
  const [shown, setShown] = useState([]);
  const [versionOf, setVersionOf] = useState({});
  const [open, setOpen] = useState(null);
  const [restart, setRestart] = useState(0);

  // the viewer: ready, the models it holds in its own order, their layers, the file's views
  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState(null);
  const [selection, setSelection] = useState(null);
  const [layers, setLayers] = useState([]);
  const [inViewer, setInViewer] = useState([]);
  const [fileViews, setFileViews] = useState([]);
  const [pane, setPane] = useState("properties");
  // what shows beside the models: the grid lines, the levels in 3D, the ground grid, edges
  const [display, setDisplay] = useState({ grid_lines: true, grid_dimensions: true, levels_3d: false, grid: true, mode: "solid" });
  const [boxed, setBoxed] = useState(false);
  const show = (patch) => {
    setDisplay((d) => ({ ...d, ...patch }));
    viewer.current?.run("set_display", patch).catch(() => {});
  };
  const frame = useRef(null);
  const viewer = useRef(null);
  const loaded = useRef([]);

  useEffect(() => {
    // one's own projects when this computer has them (local-projects.mjs), else the sample one;
    // each is a project file of the suite (see project.js)
    readProjects("/projects")
      .catch(() => readProjects("/sample"))
      .then((list) => {
        setProjects(list);
        pickProject(list[0]);
      })
      .catch((e) => setFailed(String(e.message ?? e)));
  }, []);

  const project = useMemo(() => projects?.find((p) => p.id === projectId) ?? null, [projects, projectId]);
  const versionShown = (m) => m.versions.find((v) => v.version === versionOf[m.id]) ?? m.versions[0];
  const partyOf = (m) => parties[`${projectId}/${m.id}`] ?? m.party ?? "Onbekend";

  function pickProject(p) {
    if (!p) return;
    setProjectId(p.id);
    setShown(p.models[0] ? [p.models[0].id] : []);
    setVersionOf({});
    setOpen(null);
    setRestart((n) => n + 1);
  }

  const run = (cmd, args) => viewer.current?.run(cmd, args);
  const refresh = async () => {
    try {
      const [l, m, v] = await Promise.all([run("list_layers", { limit: 2000 }), run("list_models"), run("list_views", { limit: 500 })]);
      setLayers(l?.layers ?? []);
      setInViewer(m?.models ?? []);
      setFileViews(v?.views ?? []);
    } catch {
      // no model yet
    }
  };
  // waits until the viewer holds `count` models (they load one after the other); a file the
  // viewer cannot open is told
  const settle = async (count) => {
    for (let k = 0; k < 600; k++) {
      await new Promise((r) => setTimeout(r, 500));
      const state = await run("get_state").catch(() => null);
      if (state?.status === "error") {
        setNote(`Dit bestand kan de viewer in de browser niet openen: ${state.message}`);
        break;
      }
      const have = await run("list_models").catch(() => null);
      if (state && state.status !== "loading" && (have?.models?.length ?? 0) >= count) break;
    }
    await refresh();
  };

  // the viewer in its frame: started again for another project or another version
  useEffect(() => {
    setReady(false);
    setSelection(null);
    setLayers([]);
    setInViewer([]);
    setFileViews([]);
    setBoxed(false);
    loaded.current = [];
    if (!frame.current || !project) return;
    const link = connect(frame.current, {
      onReady: async () => {
        setReady(true);
        // what shows beside the models, as the ticks of the ribbon stand
        link.run("set_display", display).catch(() => {});
        const first = project.models.filter((m) => shown.includes(m.id));
        if (first.length === 0) return;
        setBusy(true);
        setNote(null);
        try {
          await link.run("open_urls", { urls: first.map((m) => versionShown(m).file) });
          loaded.current = first.map((m) => m.id);
          await settle(first.length);
        } catch (e) {
          setNote(String(e.message ?? e));
        }
        setBusy(false);
      },
      onSelection: setSelection,
    });
    viewer.current = link;
    return () => {
      link.close();
      viewer.current = null;
    };
  }, [projectId, restart]);

  // a model switched on or off: added the first time, shown or hidden after that
  const toggleModel = async (m) => {
    const on = !shown.includes(m.id);
    setShown((ids) => (on ? [...ids, m.id] : ids.filter((id) => id !== m.id)));
    if (!ready) return;
    const at = loaded.current.indexOf(m.id);
    setBusy(true);
    setNote(null);
    try {
      if (at >= 0) {
        await run("set_model_visibility", { model: at, visible: on });
        await refresh();
      } else if (on) {
        await run("open_urls", { urls: [versionShown(m).file], add: loaded.current.length > 0 });
        loaded.current = [...loaded.current, m.id];
        await settle(loaded.current.length);
      }
    } catch (e) {
      setNote(String(e.message ?? e));
    }
    setBusy(false);
  };
  const pickVersion = (m, version) => {
    setVersionOf((v) => ({ ...v, [m.id]: version }));
    if (shown.includes(m.id)) setRestart((n) => n + 1);
  };

  // a model or a new version linked (a bijdrager's): the file stays in this session
  const link = (modelId, name, file) => {
    const url = URL.createObjectURL(file);
    const today = new Date().toISOString().slice(0, 10);
    setProjects((all) =>
      all.map((p) => {
        if (p.id !== projectId) return p;
        if (modelId) {
          return { ...p, models: p.models.map((m) => (m.id === modelId ? { ...m, versions: [{ version: nextLetter(m.versions), date: today, status: "Concept", file: url, note: file.name }, ...m.versions] } : m)) };
        }
        const id = `nieuw-${Date.now()}`;
        return { ...p, models: [...p.models, { id, name: name || file.name, discipline: "Gekoppeld in deze sessie", versions: [{ version: "A", date: today, status: "Concept", file: url, note: file.name }], links: [] }] };
      }),
    );
    if (modelId && shown.includes(modelId)) {
      setVersionOf((v) => ({ ...v, [modelId]: undefined }));
      setRestart((n) => n + 1);
    }
  };

  const properties = selection?.properties ? Object.entries(selection.properties).filter(([, value]) => !/^\s*[\[{]/.test(String(value))) : [];
  const count = selection?.elements?.length ?? 0;
  const ownViews = views[projectId] ?? [];
  const saveView = async () => {
    const state = await run("get_state").catch(() => null);
    if (!state?.camera) return;
    const name = `View ${ownViews.length + 1}`;
    setViews((all) => ({ ...all, [projectId]: [...ownViews, { name, eye: state.camera.eye, target: state.camera.target, by: user.name }] }));
  };
  const modelOfLayer = (index) => {
    const entry = inViewer.find((m) => index >= m.first_layer && index < m.first_layer + m.layers);
    const id = entry ? loaded.current[entry.index] : null;
    return project?.models.find((m) => m.id === id)?.name ?? entry?.file ?? "";
  };
  const layerGroups = useMemo(() => {
    const groups = new Map();
    for (const layer of layers) {
      const key = modelOfLayer(layer.index);
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(layer);
    }
    return [...groups.entries()];
  }, [layers, inViewer, project]);
  const toggleLayer = async (layer) => {
    await run("set_layer_visibility", { layers: [layer.index], visible: !layer.visible }).catch(() => {});
    refresh();
  };

  return (
    <>
      <div className="titlebar">
        <div className="titlebar-left">
          <span className="titlebar-icon"><Icon id="project.folder" /></span>
          <span className="titlebar-app">Open BIM Platform</span>
        </div>
        <div className="titlebar-title">{project ? `${project.number} · ${project.name}` : ""}</div>
        <div className="titlebar-right">
          <label className="who" title="Thema">
            <select value={theme} onChange={(e) => setTheme(e.target.value)} aria-label="Thema">
              {THEMES.map(([id, name]) => (
                <option key={id} value={id}>{name}</option>
              ))}
            </select>
          </label>
          <label className="who">
            <span>{ROLES.find((r) => r.id === role)?.name}</span>
            <select value={user?.id} onChange={(e) => setUserId(e.target.value)} aria-label="Gebruiker (proef)">
              {users.map((u) => (
                <option key={u.id} value={u.id}>{u.name}</option>
              ))}
            </select>
          </label>
        </div>
      </div>
      <Ribbon
          tab={page}
          onTab={setPage}
          tabs={[{ id: "model", name: "Model" }, { id: "checking", name: "Controle" }, ...(atLeast(role, "beheerder") ? [{ id: "admin", name: "Beheer" }] : [])]}
        >
          {page === "model" && (
            <>
              <Group name="Camera">
                <Large icon="view.fit" label="Passend" disabled={!ready} onClick={() => run("zoom_to", { target: "model" })} />
                <Column>
                  <Small icon="view.isometric" label="3D" disabled={!ready} onClick={() => run("set_view", { preset: "iso" })} />
                  <Small icon="view.top" label="Boven" disabled={!ready} onClick={() => run("set_view", { preset: "top" })} />
                  <Small icon="view.front" label="Voor" disabled={!ready} onClick={() => run("set_view", { preset: "front" })} />
                </Column>
                <Large icon="view.fit-selection" label="Naar selectie" disabled={!ready || count === 0} onClick={() => run("zoom_to", { target: "selection" })} />
              </Group>
              <Group name="Tonen">
                <Column>
                  <Tick label="Stramienen" checked={display.grid_lines} disabled={!ready} onChange={(v) => show({ grid_lines: v })} />
                  <Tick label="Maatvoering" checked={display.grid_dimensions} disabled={!ready} onChange={(v) => show({ grid_dimensions: v })} />
                </Column>
                <Column>
                  <Tick label="Niveaus in 3D" checked={display.levels_3d} disabled={!ready} onChange={(v) => show({ levels_3d: v })} />
                  <Tick label="Raster" checked={display.grid} disabled={!ready} onChange={(v) => show({ grid: v })} />
                  <Tick label="Randen" checked={display.mode === "edges"} disabled={!ready} onChange={(v) => show({ mode: v ? "edges" : "solid" })} />
                </Column>
              </Group>
              <Group name="Omgeving">
                <Large icon="map.export-image" label="Kaart" title="Legt de kaart onder het project, op de plek die het model heeft" disabled={!ready} onClick={() => run("load_map")} />
                <Large icon="project.compare-reference" label="Omgeving" title="Haalt de percelen en panden rond de plek op" disabled={!ready} onClick={() => run("load_surroundings")} />
              </Group>
              <Group name="Selectie">
                <Column>
                  <Small icon="object.hide" label="Verbergen" disabled={!ready || count === 0} onClick={() => run("hide_elements")} />
                  <Small icon="panel.element-visibility" label="Isoleren" disabled={!ready || count === 0} onClick={() => run("isolate_elements")} />
                  <Small icon="object.show" label="Alles tonen" disabled={!ready} onClick={() => run("show_all_elements")} />
                </Column>
              </Group>
              <Group name="Doorsnede">
                <Large icon="section.box" label="Doorsnededoos" on={boxed} disabled={!ready} onClick={() => { run("section_box", boxed ? { enabled: false } : { enabled: true, fit: count > 0 ? "selection" : "model" }); setBoxed(!boxed); }} />
              </Group>
              <Group name="Views">
                <Large icon="view.saved" label="View bewaren" disabled={!ready} onClick={() => { saveView(); setPane("views"); }} />
              </Group>
            </>
          )}
          {page === "checking" && (
            <Group name="Controle">
              <Large icon="ifc.validate" label="Nu controleren" title="De rekendienst is nog niet gekoppeld" disabled onClick={() => {}} />
            </Group>
          )}
          {page === "admin" && (
            <Group name="Gebruikers">
              <Large icon="team.add" label="Gebruiker toevoegen" onClick={() => setUsers((all) => [...all, { id: `u${Date.now()}`, name: "Nieuwe gebruiker", role: "kijker" }])} />
            </Group>
          )}
      </Ribbon>

      <div className="content">
      <aside className="left-panel platform-left">
        <div className="left-panel-toolbar"><span className="left-panel-title">Project</span></div>
        <div className="left-panel-body">
        {failed && <p className="error">De projecten konden niet geladen worden: {failed}</p>}
        <label className="project-pick">
          <select value={projectId ?? ""} onChange={(e) => pickProject(projects.find((p) => p.id === e.target.value))} aria-label="Project">
            {(projects ?? []).map((p) => (
              <option key={p.id} value={p.id}>{p.number ? `${p.number} · ` : ""}{p.name}</option>
            ))}
          </select>
          {project && <span className="project-file" title="Het projectbestand: een IFCX-bestand dat de gekoppelde modellen en de overige bestanden vastlegt">{project.file.split("/").pop()}</span>}
        </label>

        {project && (
          <>
            <div className="left-panel-toolbar"><span className="left-panel-title">Modellen</span></div>
            <ul className="models">
              {project.models.map((m) => {
                const v = versionShown(m);
                return (
                  <li key={m.id} className={open === m.id ? "model open" : "model"}>
                    <div className="model-row">
                      <input type="checkbox" checked={shown.includes(m.id)} disabled={busy} onChange={() => toggleModel(m)} aria-label={`${m.name} tonen`} />
                      <button className="model-name" onClick={() => setOpen(open === m.id ? null : m.id)} title={m.name}>
                        <span className="name">{m.name}</span>
                        <span className="sub">{partyOf(m)} · {m.discipline} · {v.version} · {v.date}</span>
                      </button>
                      <Status value={v.status} />
                    </div>
                    {open === m.id && (
                      <div className="model-body">
                        <label className="field">
                          <span>Partij</span>
                          <select value={partyOf(m)} disabled={!atLeast(role, "bijdrager")} onChange={(e) => setParties((all) => ({ ...all, [`${projectId}/${m.id}`]: e.target.value }))}>
                            {PARTIES.map((p) => (
                              <option key={p}>{p}</option>
                            ))}
                          </select>
                        </label>
                        <h3>Versies</h3>
                        <ul className="versions">
                          {m.versions.map((x) => (
                            <li key={x.version}>
                              <button className={x.version === v.version ? "version on" : "version"} onClick={() => pickVersion(m, x.version)}>
                                <span className="letter">{x.version}</span>
                                <span className="what">
                                  <span className="date">{x.date}</span>
                                  <span className="note">{x.note}</span>
                                </span>
                                <Status value={x.status} />
                              </button>
                            </li>
                          ))}
                        </ul>
                        {atLeast(role, "bijdrager") && (
                          <label className="upload">
                            Nieuwe versie koppelen…
                            <input type="file" accept=".ifc,.ifcx,.ifczip,.rvt,.skp,.e57,.las,.laz,.ply" onChange={(e) => e.target.files[0] && link(m.id, null, e.target.files[0])} />
                          </label>
                        )}
                        {m.links.length > 0 && (
                          <ul className="links">
                            {m.links.map((l) => (
                              <li key={l.label}>
                                <a href={l.url} target="_blank" rel="noreferrer">{l.label}</a>
                              </li>
                            ))}
                          </ul>
                        )}
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>
            {atLeast(role, "bijdrager") && (
              <label className="upload">
                Model koppelen…
                <input type="file" accept=".ifc,.ifcx,.ifczip,.rvt,.skp,.e57,.las,.laz,.ply" onChange={(e) => e.target.files[0] && link(null, null, e.target.files[0])} />
              </label>
            )}
            {project.links?.length > 0 && (
              <>
                <div className="left-panel-toolbar"><span className="left-panel-title">Documenten</span></div>
                <ul className="links">
                  {project.links.map((l) => (
                    <li key={l.url}>
                      <a href={l.url} target="_blank" rel="noreferrer">{l.label}</a>
                    </li>
                  ))}
                </ul>
              </>
            )}
          </>
        )}
        </div>
      </aside>

      {/* the viewer stays in the page under the other tabs, so it keeps what it shows */}
      <main className="main-view view" hidden={page !== "model"}>
        {project ? <iframe ref={frame} key={`${projectId}/${restart}`} src={VIEWER} title="Model" allow="fullscreen" /> : <div className="empty">Kies een project</div>}
        {project && (!ready || busy) && <div className="loading">{ready ? "Het model wordt geladen…" : "De viewer start…"}</div>}
        {note && <div className="note">{note}</div>}
      </main>

      {page === "model" && (
        <aside className="right-panel platform-right">
          <nav className="tabs">
            <button className={pane === "properties" ? "on" : ""} onClick={() => setPane("properties")}>Eigenschappen</button>
            <button className={pane === "layers" ? "on" : ""} onClick={() => { setPane("layers"); refresh(); }}>Onderdelen</button>
            <button className={pane === "views" ? "on" : ""} onClick={() => { setPane("views"); refresh(); }}>Views</button>
          </nav>
          {pane === "properties" &&
            (count === 0 ? (
              <p className="hint">Klik een element in het model aan om te zien wat het is.</p>
            ) : (
              <>
                <p className="picked">
                  {count === 1 ? "1 element geselecteerd" : `${count} elementen geselecteerd`}
                  {selection.layer ? ` · ${selection.layer}` : ""}
                </p>
                <dl className="properties">
                  {properties.map(([key, value]) => (
                    <React.Fragment key={key}>
                      <dt>{key}</dt>
                      <dd>{value}</dd>
                    </React.Fragment>
                  ))}
                </dl>
              </>
            ))}
          {pane === "layers" && (
            <div className="layers">
              {layerGroups.length === 0 && <p className="hint">Nog geen model geladen.</p>}
              {layerGroups.map(([model, list]) => (
                <section key={model}>
                  <h3>{model}</h3>
                  <ul>
                    {list.map((layer) => (
                      <li key={layer.index}>
                        <label>
                          <input type="checkbox" checked={layer.visible} onChange={() => toggleLayer(layer)} />
                          <span className="swatch" style={{ background: layer.color }} />
                          <span className="name">{layer.name}</span>
                          <span className="n">{layer.elements}</span>
                        </label>
                      </li>
                    ))}
                  </ul>
                </section>
              ))}
            </div>
          )}
          {pane === "views" && (
            <div className="viewlist">
              <h3>Eigen views</h3>
              <ul>
                {ownViews.map((v, k) => (
                  <li key={k}>
                    <button onClick={() => run("set_camera", { eye: v.eye, target: v.target })}>{v.name}</button>
                    <span className="by">{v.by}</span>
                    <button className="x" title="View verwijderen" onClick={() => setViews((all) => ({ ...all, [projectId]: ownViews.filter((_, i) => i !== k) }))}>×</button>
                  </li>
                ))}
              </ul>
              <button className="save" disabled={!ready} onClick={saveView}>Deze stand bewaren als view</button>
              <h3>Views uit het model</h3>
              {fileViews.length === 0 && <p className="hint">Dit model heeft geen eigen views.</p>}
              <ul>
                {fileViews.map((v) => (
                  <li key={v.index}>
                    <button onClick={() => run("apply_view", { view: v.index })}>{v.name}</button>
                    <span className="by">{v.kind}</span>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <p className="readonly">Alleen bekijken: op het platform wordt het model niet gewijzigd.</p>
        </aside>
      )}

      {page === "checking" && <Checking project={project} role={role} checks={checks} setChecks={setChecks} partyOf={partyOf} />}
      {page === "admin" && <Admin users={users} setUsers={setUsers} current={user} />}
      </div>

      <div className="status-bar">
        <div className="status-bar-left">
          <div className="status-item"><span className="status-item-label">{note ? "Fout" : busy ? "Laden…" : ready ? "Gereed" : "De viewer start…"}</span></div>
          <div className="status-separator" />
          <div className="status-item"><span className="status-item-label">Modellen in beeld:</span><span className="status-item-value">{shown.length}</span></div>
          <div className="status-separator" />
          <div className="status-item"><span className="status-item-label">Geselecteerd:</span><span className="status-item-value">{count}</span></div>
        </div>
        <div className="status-bar-right">
          <div className="status-item"><span className="status-item-label">Alleen bekijken</span></div>
        </div>
      </div>
    </>
  );
}
