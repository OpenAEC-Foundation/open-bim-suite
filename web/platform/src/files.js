// Files of the page: handed to the user, and put in the folder of a project where the server keeps
// files. A file that is there already is not written over: the new one gets a name of its own.

import { refusal } from "./keeper.js";

/** Hands a file to the user, as a download. */
export function download(name, content, type = "text/csv") {
  const url = URL.createObjectURL(new Blob([content], { type }));
  Object.assign(document.createElement("a"), { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

/** The file chosen in a field; the field is emptied, so that the same file can be chosen again. */
export function pickedFile(event, take) {
  const file = event.target.files[0];
  event.target.value = "";
  if (file) take(file);
}

/** The first name that is not taken: `View 1`, `View 2`, ... */
export function freeName(stem, taken) {
  for (let n = 1; ; n += 1) if (!taken.includes(`${stem} ${n}`)) return `${stem} ${n}`;
}

/** A name a file can have in a folder. */
export const fileName = (name) => name.replace(/[\\/:*?"<>|#%]+/g, "_").replace(/^[.]+/, "_");

/** Whether an address is a PDF of a project of this platform. */
export const opensInPdfStudio = (url) => typeof url === "string" && /^[/]projects[/].+[.]pdf$/i.test(decodeURI(url));

/** The folder of a project's files, as an address without the last slash. */
export const folderOf = (project) => project.file.replace(/[.]project[.]ifcx$/, "");

/**
 * Whether there is a file at an address. A server that gives its page for what it does not know
 * must not be asked for a page.
 */
export async function exists(url, ask = (...args) => fetch(...args)) {
  const answer = await ask(url, { method: "HEAD", cache: "no-store", headers: { Accept: "application/octet-stream" } });
  return answer.ok;
}

/**
 * Puts a file in the project's folder and gives where it is: `{ path, url, name }`, the path as the
 * project file writes it. Fails with the reason when the server does not take it. `replace` writes
 * over a file of this name; without it the file becomes `name (2)`.
 */
export async function putFile(project, name, body, { type, replace = false, ask = (...args) => fetch(...args) } = {}) {
  const folder = folderOf(project);
  const clean = fileName(name);
  const [, stem, ending] = /^(.*?)((?:[.][A-Za-z0-9]+)?)$/s.exec(clean);
  let own = clean;
  const urlOf = (file) => `${folder}/${encodeURIComponent(file)}`;
  if (!replace) {
    for (let n = 2; await exists(urlOf(own), ask); n += 1) {
      if (n > 200) throw new Error(`there are too many files named ${clean}`);
      own = `${stem} (${n})${ending}`;
    }
  }
  const answer = await ask(urlOf(own), { method: "PUT", body, ...(type ? { headers: { "Content-Type": type } } : {}) });
  if (!answer.ok) throw new Error(`the server does not take this file: ${await refusal(answer)}`);
  return { path: `${decodeURIComponent(folder.split("/").pop())}/${own}`, url: urlOf(own), name: own };
}
