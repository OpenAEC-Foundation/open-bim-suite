// The check of the projects in the werkplek: node tools/werkplek.check.mjs
import { projectIndex, projectPad, werkplekFetch } from "../src/werkplek.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
const base = "https://eigen.example/werkplek/bimplatform/1/index.html";
same([projectPad("/projects/index.json", base), projectPad("projects/a%20b/c.ifc", base), projectPad("/viewer/index.html", base), projectPad("/projects/", base), projectPad("/projects/a/%2E%2E/b", base), projectPad("/projects/a%2Fb", base)], ["index.json", "a b/c.ifc", null, null, "b", null], "paths");
same(projectIndex([{ pad: "b.project.ifcx" }, { pad: "a.project.ifcx" }, { pad: "a/model.ifc" }, { pad: "a/x.project.ifcx" }]), { projects: ["a.project.ifcx", "b.project.ifcx"] }, "index");
const asked = [];
const files = { "a.project.ifcx": new TextEncoder().encode("{}").buffer };
const kanaal = {
  async vraag(soort, data) {
    asked.push(soort);
    if (soort === "platform.inhoud") return { bestanden: Object.keys(files).map((pad) => ({ pad })) };
    if (soort === "platform.lees") {
      if (!(data.pad in files)) throw new Error("Bestand niet gevonden");
      return { bytes: files[data.pad] };
    }
    if (soort === "platform.schrijf") {
      files[data.pad] = data.bytes;
      return {};
    }
  },
};
const fetch = werkplekFetch(kanaal, async (input) => new Response(`own ${input}`));
same(await (await fetch("/projects/index.json")).json(), { projects: ["a.project.ifcx"] }, "the index");
same(await (await fetch("/projects/a.project.ifcx")).text(), "{}", "a file");
same((await fetch("/projects/a/none.ifc")).status, 404, "a file not there");
same((await fetch("/projects/a/r.html", { method: "PUT", body: "<p>" })).status, 204, "a write");
same(new TextDecoder().decode(files["a/r.html"]), "<p>", "what is written");
await fetch("/projects/index.json");
await fetch("/projects/index.json");
same(asked.filter((s) => s === "platform.inhoud").length, 2, "the listing read once per write");
same((await fetch("/projects/a.project.ifcx", { method: "DELETE" })).status, 405, "another method");
same(await (await fetch("/viewer/index.html")).text(), "own /viewer/index.html", "other addresses");
console.log("werkplek: ok");
