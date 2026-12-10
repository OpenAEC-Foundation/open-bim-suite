import React, { useEffect, useRef } from "react";
import { revisionLetter } from "./project.js";

// A PDF of the project opened in Open PDF Studio, in a frame over the view. The page is the host
// of the frame: Open PDF Studio asks it for the file and hands it back to be saved, by messages
// (the host bridge of Open PDF Studio: `#ouder=<this page>&app=pdf&bestand=<the file>`, requests
// `{ werkplek: 1, id, soort, ... }`, answers `{ werkplek: 1, antwoord: id, ok, waarde | fout }`).
// The frame never gets an address of the server or anything to sign in with: the page fetches
// and keeps the file itself, in the folder of the project.
//
// Saving does not change the file that was opened: the document with the remarks on it is kept
// beside it as its next revision (`<name> - rev B.pdf`), and named so in the project file. What is
// saved again while the tool stays open goes to that same revision.

// The hosted build of Open PDF Studio (`npm run build:hosted`), served by the platform itself:
// only that build has the host bridge. Built with base /tools/pdf-studio/ into public/tools/.
export const PDF_STUDIO = "/tools/pdf-studio/index.html";
const ORIGIN = window.location.origin;

/** Whether an address is a PDF of a project of this platform. */
export const opensInPdfStudio = (url) => typeof url === "string" && /^[/]projects[/].+[.]pdf$/i.test(decodeURI(url));

export default function PdfStudio({ file, files, editable, onClose, onNote, onSaved, onRevision, by }) {
  const frame = useRef(null);
  useEffect(() => {
    const name = (url) => decodeURIComponent(url.split("/").pop());
    const known = (url) => opensInPdfStudio(url) && !decodeURI(url).includes("..");
    let version = 1;
    // the revision this session writes, once it has saved: its address
    let revision = null;
    const answer = async (data) => {
      switch (data.soort) {
        case "hallo":
          return { soorten: [] };
        case "open": {
          const url = data.bestand ?? file.url;
          if (!known(url)) throw Object.assign(new Error("Not a PDF of this project"), { code: "onbekend_bestand" });
          const response = await fetch(url, { cache: "no-store" });
          if (!response.ok) throw new Error(`HTTP ${response.status}`);
          return { bestand: url, naam: name(url), versie: version, alleen_lezen: !editable, bytes: await response.arrayBuffer() };
        }
        case "opslaan": {
          const url = data.bestand ?? file.url;
          if (!editable) throw Object.assign(new Error("You may only look at this project"), { code: "alleen_lezen" });
          if (!known(url)) throw Object.assign(new Error("Not a PDF of this project"), { code: "onbekend_bestand" });
          // the document this file is (itself, or one of its revisions), and its next revision
          const doc = files.find((f) => f.url === url || (f.revisions ?? []).some((r) => r.url === url));
          let target = revision ?? url, made = null;
          if (doc && onRevision && !revision) {
            const letter = revisionLetter((doc.revisions ?? []).length);
            const path = doc.path.replace(/[.]pdf$/i, "") + ` - rev ${letter}.pdf`;
            target = doc.url.replace(/[.]pdf$/i, "") + encodeURIComponent(` - rev ${letter}`) + ".pdf";
            made = { rev: letter, date: new Date().toISOString().slice(0, 10), by: by ?? "", path, note: "Remarks" };
          }
          const response = await fetch(target, { method: "PUT", headers: { "Content-Type": "application/pdf" }, body: data.bytes });
          if (!response.ok) throw new Error(`This server does not keep files (HTTP ${response.status})`);
          if (made) {
            revision = target;
            onRevision(doc.path, made);
            onNote?.(null);
          }
          version += 1;
          onSaved?.(target);
          return { bestand: target, naam: name(target), versie: version, conflict: false, melding: made ? `Saved as revision ${made.rev}` : "", vergrendeld: false };
        }
        case "lijst":
          return files.filter((f) => known(f.url)).map((f) => ({ id: f.url, name: name(f.url), modified: "", soort: "bestand", schrijfbaar: editable }));
        case "versies":
          return [];
        case "geopend":
          return true;
        case "melding":
          onNote?.(String(data.tekst ?? ""));
          return true;
        default:
          throw Object.assign(new Error(`Unknown request: ${data.soort}`), { code: "onbekende_soort" });
      }
    };
    const listen = async (event) => {
      if (event.origin !== ORIGIN || event.source !== frame.current?.contentWindow) return;
      const data = event.data;
      if (!data || typeof data !== "object" || data.werkplek !== 1 || typeof data.id !== "number" || typeof data.soort !== "string") return;
      let reply;
      try {
        reply = { werkplek: 1, antwoord: data.id, ok: true, waarde: await answer(data) };
      } catch (e) {
        reply = { werkplek: 1, antwoord: data.id, ok: false, fout: String(e.message ?? e), code: e.code ?? "fout" };
      }
      // the file itself is handed over, not copied
      const bytes = reply.waarde?.bytes;
      event.source.postMessage(reply, ORIGIN, bytes instanceof ArrayBuffer ? [bytes] : []);
    };
    window.addEventListener("message", listen);
    // a drawing opened from the platform gets the room: the left panel of PDF Studio (its tool
    // sets, thumbnails and the like) starts folded away. The frame is of this site, so the page
    // presses its fold button once the panel is there; the user opens it again when wanted.
    let tries = 0;
    const folding = window.setInterval(() => {
      tries += 1;
      let panel = null;
      try {
        panel = frame.current?.contentDocument?.getElementById("left-panel");
      } catch {
        // a frame of another site: left as it is
        tries = 1000;
      }
      if (panel) {
        if (!panel.classList.contains("collapsed")) frame.current.contentDocument.getElementById("left-panel-toggle")?.click();
        window.clearInterval(folding);
      } else if (tries > 120) window.clearInterval(folding);
    }, 250);
    return () => {
      window.removeEventListener("message", listen);
      window.clearInterval(folding);
    };
  }, [file.url, editable]);
  const src = `${PDF_STUDIO}#ouder=${encodeURIComponent(window.location.origin)}&app=pdf&bestand=${encodeURIComponent(file.url)}`;
  return (
    <div className="report pdf-studio">
      <header>
        <span>{file.label} · Open PDF Studio</span>
        <a href={file.url} target="_blank" rel="noreferrer">
          Open the file in a tab
        </a>
        <button onClick={onClose}>Close</button>
      </header>
      <iframe ref={frame} key={file.url} src={src} title={`Open PDF Studio: ${file.label}`} allow="clipboard-read; clipboard-write; fullscreen" />
    </div>
  );
}
