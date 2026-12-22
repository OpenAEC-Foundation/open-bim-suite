import { Group, Large, PageTools } from "./Ribbon.jsx";
// Extensions of the platform: what a company adds to it for its own way of working. An extension
// is a module that gives its id, its name, who made it, what it does, and the tabs it adds to the
// page; each tab draws itself from what the page hands it: the project, the right to change it,
// the way to keep the project file, and the viewer. An extension can also add panes: tabs of the
// right pane beside the model, for what must be seen with the model (`panes`, as `tabs`).
//
// An extension is installed per project: the project file names the ones it uses
// (`openaec::platform.extensions`), so everyone who opens the project has them. The ones that
// come with the platform are in this list; a company's own are named in /extensions/index.json
// (`{ "extensions": ["my-extension/index.js"] }`): each a module whose default export is a function
// that takes `{ React }` and gives the extension.
import React from "react";
import options from "./extensions/options/index.jsx";
import contractor from "./extensions/contractor/index.jsx";
import planning4d from "./extensions/planning4d/index.jsx";
import gis from "./extensions/gis/index.jsx";
import fm from "./extensions/fm/index.jsx";
import takeoff from "./extensions/takeoff/index.jsx";
import estimate from "./extensions/estimate/index.jsx";
import numbering from "./extensions/numbering/index.jsx";

export const BUILT_IN = [options, contractor, planning4d, gis, fm, takeoff, estimate, numbering];

/** The extensions this platform offers: its own and those of /extensions/index.json. */
export async function readExtensions() {
  const own = [];
  try {
    const answer = await fetch(new URL("extensions/index.json", document.baseURI));
    const index = answer.ok && (answer.headers.get("content-type") ?? "").includes("json") ? await answer.json() : { extensions: [] };
    for (const path of index.extensions ?? []) {
      try {
        const module = await import(/* @vite-ignore */ new URL(`extensions/${path}`, document.baseURI).href);
        const extension = module.default({ React });
        if (extension?.id && !BUILT_IN.some((e) => e.id === extension.id)) own.push({ ...extension, source: path });
      } catch (e) {
        own.push({ id: path, name: path, publisher: "", description: `Could not be loaded: ${e.message ?? e}`, tabs: [], failed: true, source: path });
      }
    }
  } catch {
    // no list of own extensions on this server
  }
  return [...BUILT_IN, ...own];
}

/** The page of the extensions: what there is, and which this project uses. */
export function Extensions({ project, extensions, editable, onInstall }) {
  const [filter, setFilter] = React.useState("All");
  const installed = new Set(project?.extensions ?? []);
  return (
    <section className="sheet">
      <PageTools>
        <Group name="Extensions">
          <Large icon="view.list" label="All" on={filter === "All"} onClick={() => setFilter("All")} />
          <Large icon="status.success" label="Installed" on={filter === "Installed"} onClick={() => setFilter("Installed")} />
          <Large icon="extension.install-file" label="Available" on={filter === "Available"} onClick={() => setFilter("Available")} />
        </Group>
      </PageTools>
      <h1>Extensions</h1>
      <p className="lead">What is added to the platform for this project. An extension that is installed is named in the project file, so everyone who opens the project has it.</p>
      <table className="users">
        <thead>
          <tr>
            <th>Extension</th>
            <th>By</th>
            <th>What it does</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {extensions.filter((e) => filter === "All" || installed.has(e.id) === (filter === "Installed")).map((e) => (
            <tr key={e.id}>
              <td>
                <strong>{e.name}</strong>
                <div className="lead small">{e.source ? `/extensions/${e.source}` : "Comes with the platform"}{e.version ? ` · ${e.version}` : ""}</div>
              </td>
              <td>{e.publisher}</td>
              <td>{e.description}</td>
              <td>
                <button disabled={!editable || !project || e.failed} onClick={() => onInstall(e.id, !installed.has(e.id))}>
                  {installed.has(e.id) ? "Remove" : "Install"}
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="lead small">A company's own extensions are modules in the folder /extensions of the platform, named in /extensions/index.json. Only an admin installs or removes one.</p>
    </section>
  );
}
