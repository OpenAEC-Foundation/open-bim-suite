import React, { useEffect, useState } from "react";

// Only a locally configured host opts in. Project data cannot choose a remote URL.
export function useSupercloud(project) {
  const slug = project?.id;
  const [last, setLast] = useState(null);
  const enabled = !!slug && new URLSearchParams(location.search).get("supercloud") === slug
    && ["localhost", "127.0.0.1"].includes(location.hostname)
    && new URL(project.file, location.href).pathname === "/projects/" + slug + ".project.ifcx";
  useEffect(() => {
    if (!enabled) return;
    const controller = new AbortController();
    const base = "/projects/" + slug + "/cloud/";
    let timer;
    let previous = { slug, base };
    async function read(name) {
      const response = await fetch(base + name + ".json", { signal: controller.signal, cache: "no-store", mode: "same-origin" });
      if (!response.ok) throw new Error("Unavailable");
      return response.json();
    }
    async function check() {
      try {
        const status = await read("status");
        if (status.slug !== slug) throw new Error("Wrong project");
        const next = { slug, base, status };
        for (const key of ["portal", "archive"]) {
          const revision = status[key]?.revision;
          if (!revision) continue;
          if (previous.status?.[key]?.revision === revision) next[key] = previous[key];
          else {
            const data = await read(key);
            if (data.revision !== revision) throw new Error("Refreshing");
            next[key] = data.value;
          }
        }
        previous = next;
        setLast(next);
      } catch {
        if (!controller.signal.aborted) setLast({ ...previous, offline: true });
      } finally {
        if (!controller.signal.aborted) timer = setTimeout(check, 10000);
      }
    }
    check();
    return () => { controller.abort(); clearTimeout(timer); };
  }, [enabled, slug]);
  return enabled && last?.slug === slug ? last : null;
}

export function SyncStatus({ sync, live }) {
  if (!sync) return null;
  const labels = ["portal", "archive"].map((key) => {
    const source = sync.status?.[key];
    const age = Date.now() / 1000 - source?.at;
    const stale = sync.offline || source?.error || age > (key === "portal" ? 100 : 380);
    const time = source?.at ? new Date(source.at * 1000).toLocaleTimeString("en-GB") : "";
    return (key === "portal" ? "Portal " : "Storage ") + (stale ? "offline · " : !time ? "syncing" : "") + time;
  });
  return <div className="cloud-info" role="status">
    <strong>Supercloud</strong> {labels.join("  ·  ")} · {sync.portal?.numbers.length ?? 0} homes · {live.choices.length} choice records · Incoming only
    {live.warnings > 0 && <strong> · {live.warnings} links to review</strong>}
  </div>;
}

export function CloudChoices({ choices, plot }) {
  const shown = choices.filter((c) => !plot || c.plot === plot.id);
  if (!shown.length) return null;
  return <details className="cloud-info" open={!!plot}>
    <summary>Supercloud choices ({shown.length})</summary>
    {shown.map((c) => <div key={c.id}>
      <strong>{c.plot ? "No. " + c.number : "Unmatched home"} · {c.date}</strong>
      {c.total != null && <span> · € {c.total}</span>}
      <p>{typeof c.data === "string" ? c.data : JSON.stringify(c.data)}</p>
    </div>)}
  </details>;
}
