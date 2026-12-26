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
// the ones that come with the platform, in the order of their tabs; each is read when it is used
export const BUILT_IN = {
  options: () => import("./extensions/options/index.jsx"),
  contractor: () => import("./extensions/contractor/index.jsx"),
  planning4d: () => import("./extensions/planning4d/index.jsx"),
  gis: () => import("./extensions/gis/index.jsx"),
  fm: () => import("./extensions/fm/index.jsx"),
  takeoff: () => import("./extensions/takeoff/index.jsx"),
  estimate: () => import("./extensions/estimate/index.jsx"),
  numbering: () => import("./extensions/numbering/index.jsx"),
};

/** An extension that could not be read: it says why, and can only be removed. */
const unread = (id, source, e) => ({ id, name: id, publisher: "", description: `Could not be loaded: ${e.message ?? e}`, tabs: [], failed: true, source });

/** The extensions of the platform with these ids, or all of them. */
export const readBuiltIn = (ids = Object.keys(BUILT_IN)) => Promise.all(Object.entries(BUILT_IN).filter(([id]) => ids.includes(id)).map(([id, load]) => load().then((module) => module.default, (e) => unread(id, null, e))));

/** The extensions of /extensions/index.json. */
export async function readOwn() {
  const own = [];
  try {
    const answer = await fetch(new URL("extensions/index.json", document.baseURI));
    const index = answer.ok && (answer.headers.get("content-type") ?? "").includes("json") ? await answer.json() : { extensions: [] };
    for (const path of index.extensions ?? []) {
      try {
        const module = await import(/* @vite-ignore */ new URL(`extensions/${path}`, document.baseURI).href);
        const extension = module.default({ React });
        if (extension?.id && !BUILT_IN[extension.id]) own.push({ ...extension, source: path });
      } catch (e) {
        own.push(unread(path, path, e));
      }
    }
  } catch {
    // no list of own extensions on this server
  }
  return own;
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
                <button disabled={!editable || !project || (e.failed && !installed.has(e.id))} onClick={() => onInstall(e.id, !installed.has(e.id))}>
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
