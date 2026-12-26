import React, { useEffect, useRef, useState } from "react";
import { exists, opensInPdfStudio } from "./files.js";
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


// Read-only installations can also show reports without the optional editor.
function PdfReader({ url, startPage }) {
  const [doc, setDoc] = useState(null);
  const [error, setError] = useState("");
  const [page, setPage] = useState(1);
  const [zoom, setZoom] = useState(1);
  const canvas = useRef(null);
  useEffect(() => {
    let task;
    let live = true;
    (async () => {
      const pdf = await import("pdfjs-dist");
      const worker = await import("pdfjs-dist/build/pdf.worker.min.mjs?url");
      if (!live) return;
      pdf.GlobalWorkerOptions.workerSrc = worker.default;
      task = pdf.getDocument({ url, isEvalSupported: false });
      const result = await task.promise;
      if (live) {
        setPage(Number.isInteger(startPage) ? Math.min(result.numPages, Math.max(1, startPage)) : 1);
        setDoc(result);
      }
    })().catch((e) => live && setError(e.message));
    return () => {
      live = false;
      task?.destroy();
    };
  }, [url]);

  useEffect(() => {
    if (!doc) return;
    let live = true;
    let render;
    doc.getPage(page).then((sheet) => {
      if (!live) return;
      const el = canvas.current;
      const size = sheet.getViewport({ scale: 1 });
      const scale = Math.min(2400 / size.width, 3200 / size.height);
      const viewport = sheet.getViewport({ scale });
      el.width = Math.ceil(viewport.width);
      el.height = Math.ceil(viewport.height);
      render = sheet.render({ canvasContext: el.getContext("2d"), viewport });
      return render.promise;
    }).catch((e) => live && setError(e.message));
    return () => {
      live = false;
      render?.cancel();
    };
  }, [doc, page]);

  if (error) return <p role="alert">Could not open this PDF. {error}</p>;
  if (!doc) return <p role="status">Opening PDF…</p>;
  return (
    <>
      <header>
        <button disabled={page === 1} onClick={() => setPage(page - 1)}>Previous</button>
        <span>Page {page} / {doc.numPages}</span>
        <button disabled={page === doc.numPages} onClick={() => setPage(page + 1)}>Next</button>
        <button aria-label="Zoom out" disabled={zoom <= 0.5} onClick={() => setZoom(zoom - 0.25)}>−</button>
        <button onClick={() => setZoom(1)}>Fit width</button>
        <button aria-label="Zoom in" disabled={zoom >= 4} onClick={() => setZoom(zoom + 0.25)}>+</button>
      </header>
      <div style={{ flex: 1, overflow: "auto" }} key={page}>
        <canvas ref={canvas} aria-label={`Page ${page}`} style={{ display: "block", width: `${zoom * 100}%`, margin: "auto" }} />
      </div>
    </>
  );
}

export default function PdfStudio({ file, files, editable, onClose, onNote, onSaid, onRevision, by }) {
  const frame = useRef(null);
  const [reader, setReader] = useState(Number.isInteger(file.page));
  React.useLayoutEffect(() => {
    try {
      const key = "opds:pdfEditorPreferences";
      if (!localStorage.getItem(key)) {
        localStorage.setItem(key, JSON.stringify({ language: "en", symbolPaletteVisible: false, propertiesPanelVisible: false }));
      }
    } catch {
      // The embedded reader also works without persistent browser storage.
    }
  }, []);
  useEffect(() => {
    if (reader) return;
    const fallback = window.setTimeout(() => setReader(true), 15000);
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
          window.clearTimeout(fallback);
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
            // (the first letter that is free: a colleague may have saved one meanwhile)
            const base = doc.url.replace(/[.]pdf$/i, "");
            const urlOf = (rev) => base + encodeURIComponent(` - rev ${rev}`) + ".pdf";
            let count = (doc.revisions ?? []).length;
            while (count < 700 && await exists(urlOf(revisionLetter(count)))) count += 1;
            const letter = revisionLetter(count);
            const path = doc.path.replace(/[.]pdf$/i, "") + ` - rev ${letter}.pdf`;
            target = urlOf(letter);
            made = { rev: letter, date: new Date().toISOString().slice(0, 10), by: by ?? "", path, note: "Remarks" };
          }
          const response = await fetch(target, { method: "PUT", headers: { "Content-Type": "application/pdf" }, body: data.bytes });
          if (!response.ok) throw new Error(`This server does not keep files (HTTP ${response.status})`);
          if (made) {
            revision = target;
            // (the page says it when the project file does not take the revision)
            if (await onRevision(doc.path, made)) onSaid?.(`${name(target)} saved in the project.`);
          }
          version += 1;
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
    // Leave room for the first page in the narrow split pane. Do this only once,
    // after the editor has loaded the PDF, so subsequent zoom choices stick.
    let tries = 0;
    let fitTimer;
    const folding = window.setInterval(() => {
      tries += 1;
      let panel = null;
      try {
        panel = frame.current?.contentDocument?.getElementById("left-panel");
      } catch {
        // a frame of another site: left as it is
        tries = 1000;
      }
      const doc = panel?.ownerDocument;
      const fit = doc?.getElementById("fit-page-ribbon");
      if (fit && !fit.disabled && doc.getElementById("pdf-canvas")?.width) {
        if (!panel.classList.contains("collapsed")) doc.getElementById("left-panel-toggle")?.click();
        doc.querySelector("#prop-panel-header .prop-panel-collapse-btn")?.click();
        doc.querySelector(".sp-close-btn")?.click();
        // Wait for the side panels to finish collapsing before measuring the page.
        fitTimer = window.setTimeout(() => fit.click(), 400);
        window.clearInterval(folding);
      } else if (tries > 120) window.clearInterval(folding);
    }, 250);
    return () => {
      window.removeEventListener("message", listen);
      window.clearInterval(folding);
      window.clearTimeout(fitTimer);
      window.clearTimeout(fallback);
    };
  }, [file.url, editable, reader]);
  const src = `${PDF_STUDIO}#ouder=${encodeURIComponent(window.location.origin)}&app=pdf&bestand=${encodeURIComponent(file.url)}`;
  return (
    <div className="report pdf-studio">
      <header>
        <span>{file.label} · {reader ? "PDF preview" : "Open PDF Studio"}</span>
        <a href={file.url} target="_blank" rel="noreferrer">
          Open the file in a tab
        </a>
        <button onClick={onClose}>Close</button>
      </header>
      {reader ? <PdfReader url={file.url} startPage={file.page} /> : (
        <iframe ref={frame} src={src} title={`Open PDF Studio: ${file.label}`} allow="clipboard-read; clipboard-write; fullscreen"
          onError={() => setReader(true)}
          onLoad={() => {
            // A missing hosted build may return a blank page or the site's home page.
            try {
              if (!frame.current?.contentDocument?.querySelector("script")) setReader(true);
            } catch {
              setReader(true);
            }
          }}
        />
      )}
    </div>
  );
}
