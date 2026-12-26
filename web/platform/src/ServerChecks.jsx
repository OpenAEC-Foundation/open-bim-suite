import React, { useEffect, useMemo, useState } from "react";
import { checkable, serverOf } from "./server.js";
import { ofCheck } from "./findings.js";
import { broughtIn, readIssues, withIssues } from "./remarks.js";

// The checks by rules the platform's server does: the suite that stands beside it reads the model
// and says of every rule whether it holds. A check goes on when the page is closed; what came out
// stays with the project. Each rule that fails names its elements, which show in the view and can
// be taken into the remarks.

const RESULT = { passed: ["Passed", "final"], failed: ["Failed", "void"], not_checkable: ["Not checkable", "concept"] };
const when = (at) => String(at ?? "").slice(0, 16).replace("T", " ");

function Rule({ rule, onShow }) {
  const [open, setOpen] = useState(false);
  const [word, dot] = RESULT[rule.status] ?? [rule.status, "concept"];
  const findings = rule.findings ?? [];
  const more = findings.length > 0 || rule.reasons?.length > 0;
  return (
    <>
      <tr>
        <td>
          <span className={`dot ${rule.status === "failed" && rule.severity === "warning" ? "review" : dot}`} /> {word}
          {rule.severity === "warning" ? " (warning)" : ""}
        </td>
        <td>
          {rule.code && <strong>{rule.code} </strong>}
          {rule.name}
        </td>
        <td>
          {rule.failed} of {rule.applicable}
        </td>
        <td>
          {findings.some((f) => f.global_id) && <button onClick={() => onShow(findings)}>Show</button>}{" "}
          {more && (
            <button aria-expanded={open} onClick={() => setOpen(!open)}>
              {open ? "Less" : "Why"}
            </button>
          )}
        </td>
      </tr>
      {open && (
        <tr>
          <td />
          <td colSpan={3}>
            {(rule.reasons ?? []).map((r) => (
              <p key={r}>{r}</p>
            ))}
            <ul className="findings">
              {findings.map((f, k) => (
                <li key={k}>
                  <button className="link" disabled={!f.global_id} onClick={() => onShow([f])}>
                    {f.name || f.global_id || f.entity}
                  </button>{" "}
                  <span className="lead small">{[f.entity, f.storey, f.reason].filter(Boolean).join(" · ")}</span>
                </li>
              ))}
              {rule.more > 0 && <li className="lead small">and {rule.more} more, in the report</li>}
            </ul>
          </td>
        </tr>
      )}
    </>
  );
}

export default function ServerChecks({ project, may, user, keep, showElements }) {
  const server = useMemo(() => serverOf(project), [project.file]);
  const models = checkable(project);
  // undefined: not asked yet; null: this server does no checks
  const [checks, setChecks] = useState(server ? undefined : null);
  const [picked, setPicked] = useState(null);
  const [open, setOpen] = useState(null);
  const [only, setOnly] = useState("failed");
  const [note, setNote] = useState(null);
  const [asked, setAsked] = useState(0);
  const model = models.some((m) => m.path === picked) ? picked : models[0]?.path ?? "";
  const running = checks?.some((c) => c.state === "running") ?? false;
  const said = (e) => setNote(String(e.message ?? e));

  // the list, and again every two seconds while a check runs
  useEffect(() => {
    if (!server) return undefined;
    let live = true;
    let timer;
    const read = async () => {
      try {
        const list = await server.checks();
        if (!live) return;
        setChecks(list);
        if (list?.some((c) => c.state === "running")) timer = setTimeout(read, 2000);
      } catch (e) {
        if (!live) return;
        said(e);
        setChecks((c) => c ?? []);
      }
    };
    read();
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [server, asked]);

  // what came out of the check that is open, read once it is done
  const [id, state] = [open?.id, checks?.find((c) => c.id === open?.id)?.state];
  useEffect(() => {
    if (!id || !state || state === "running" || open.results) return undefined;
    let live = true;
    server.check(id).then((c) => live && setOpen((now) => (now?.id === id ? c ?? now : now))).catch((e) => live && said(e));
    return () => {
      live = false;
    };
  }, [id, state]);

  const start = async () => {
    setNote(null);
    try {
      const begun = await server.start(model);
      if (!begun) return setChecks(null);
      setOpen(begun);
      setChecks((list) => [begun, ...(list ?? []).filter((c) => c.id !== begun.id)]);
      setAsked((n) => n + 1);
    } catch (e) {
      said(e);
    }
  };
  const remarks = async () => {
    const today = new Date().toISOString().slice(0, 10);
    const { issues, added, updated } = broughtIn(readIssues(project.source), ofCheck(open, user, today));
    if (added + updated === 0) return setNote("These are in the remarks as they are.");
    if (await keep(withIssues(project.source, issues), { label: "the remarks of a check" })) setNote(`In the remarks beside the model: ${added} new, ${updated} brought up to date.`);
  };
  const results = open?.results ?? [];
  const shown = results.filter((r) => only === "all" || r.status === only);

  return (
    <>
      <h2>Check by rules</h2>
      <p className="lead">A model against the rules of the suite: how it is built up, its placement, classes, properties and quantities. The server does it, also when this page is closed, and keeps what came out.</p>
      {checks === null && <p className="lead small">Not on this server: it needs the Open BIM Suite beside the platform. In the desktop suite the same rules are under Validator.</p>}
      {checks !== null && (
        <div className="opt-range">
          <select value={model} onChange={(e) => setPicked(e.target.value)} aria-label="Model to check" disabled={models.length === 0}>
            {models.map((m) => (
              <option key={m.path} value={m.path}>
                {m.name} · {m.version}
              </option>
            ))}
          </select>
          <button className="pi-save" disabled={!may || !model || checks === undefined || running} onClick={start}>
            {running ? "Checking…" : "Check this model"}
          </button>
          {models.length === 0 && <span>No IFC model in the folder of this project.</span>}
        </div>
      )}
      {note && <p className="lead" role="status">{note}</p>}
      {checks?.length > 0 && (
        <table className="users">
          <thead>
            <tr>
              <th>Model</th>
              <th>When</th>
              <th>By</th>
              <th>Result</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {checks.slice(0, 20).map((c) => (
              <tr key={c.id} className={c.id === open?.id ? "on" : ""}>
                <td>{String(c.model).split("/").pop()}</td>
                <td>{when(c.at)}</td>
                <td>{c.by}</td>
                <td>{c.state === "running" ? "Checking…" : c.state === "failed" ? `Could not be done: ${c.error ?? "no reason given"}` : `${c.failed} of ${c.total} rules failed (errors: ${c.errors}, warnings: ${c.warnings})`}</td>
                <td>
                  {c.state !== "failed" && (
                    <button aria-expanded={c.id === open?.id} onClick={() => setOpen(c.id === open?.id ? null : c)}>
                      {c.id === open?.id ? "Close" : "Open"}
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {open && (open.results ? (
        <>
          <h3>{String(open.model).split("/").pop()}, {when(open.at)}</h3>
          <div className="opt-range">
            <select value={only} onChange={(e) => setOnly(e.target.value)} aria-label="Which rules show">
              <option value="failed">Failed ({open.failed})</option>
              <option value="passed">Passed ({open.passed})</option>
              <option value="not_checkable">Not checkable ({open.not_checkable})</option>
              <option value="all">All ({open.total})</option>
            </select>
            {may && open.failed > 0 && (
              <button className="add" onClick={remarks} title="A remark for each rule that fails, with its elements: to assign, answer and hand on as BCF">
                Take into the remarks
              </button>
            )}
            <a href={server.file(open.id, "issues.bcfzip")} download>Issues as BCF</a>
            <a href={server.file(open.id, "report.json")} download>Report (JSON)</a>
          </div>
          {shown.length === 0 ? <p className="lead">None.</p> : (
            <div className="opt-scroll">
              <table className="users opt-matrix">
                <thead>
                  <tr>
                    <th>Result</th>
                    <th>Rule</th>
                    <th>Elements that fail</th>
                    <th />
                  </tr>
                </thead>
                <tbody>
                  {shown.map((r, k) => (
                    <Rule key={`${open.id}/${r.code}/${r.name}/${k}`} rule={r} onShow={(findings) => showElements({ elements: findings.filter((f) => f.global_id).slice(0, 100).map((f) => ({ globalId: f.global_id })) })} />
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      ) : <p className="lead" role="status">{state === "running" ? "Checking…" : "Reading what came out…"}</p>)}
    </>
  );
}
