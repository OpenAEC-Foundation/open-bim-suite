// The check of the estimate: node tools/estimate.check.mjs [the text of an estimate]
import { readFileSync } from "node:fs";
import { linesOf, linesOfElement, modelQuantity, readEstimate, ruleElements, sum, withEstimate } from "../src/extensions/estimate/estimate.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
const lines = linesOf(`20. FUNDERINGSPALEN EN DAMWANDEN
Hfd Par Nr. Omschrijving Bereken Aantal Eh. Prijs
20 0 20 Uitzetten van de palen 35,00 st 0,457 16,00 A 928,00 26,51 928,00
20 0 45 A
22 0 150 Spouwisolatie PIR D = 100 mm, RC=4.7 m2/KW lev. 325,00 m2 20,13 A 6 542,25 20,13 6 542,25
24 5 95 8% korting 1,00 pst -18 495,60 A -18 495,60 -18 495,60 - 18 495,60`);
same(lines.map((l) => [l.key, l.text, l.quantity, l.unit, l.total, l.chapterName]), [["20.0.20", "Uitzetten van de palen", 35, "st", 928, "FUNDERINGSPALEN EN DAMWANDEN"], ["22.0.150", "Spouwisolatie PIR D = 100 mm, RC=4.7 m2/KW lev.", 325, "m2", 6542.25, ""], ["24.5.95", "8% korting", 1, "pst", -18495.6, ""]], "lines");
same(sum(lines), 928 + 6542.25 - 18495.6, "sum");
const walls = [{ properties: { NetSideArea: "10,5" } }, { properties: { Area: 4.5 } }, { properties: {} }];
same([modelQuantity("st", walls), modelQuantity("m2", walls), modelQuantity("m3", walls), modelQuantity("pst", walls), modelQuantity("m2", [])], [3, 15, null, null, null], "model quantities");
const els = [{ id: 1, ids: ["a1"], name: "curtain wall:ontwerpkozijn_67x139 raam:12" }, { id: 2, ids: ["a2"], name: "curtain wall:ontwerpkozijn_67x139 bestaand kozijn:13" }, { id: 3, ids: ["a3"], name: "basic wall:wa_clt 90:14" }];
same([ruleElements("ontwerpkozijn_67x139 & !bestaand", els), ruleElements("wa_clt 90, a2", els), ruleElements("", els), ruleElements("raam & clt", els)], [[1], [2, 3], [], []], "rules");
const file = { data: [{ path: "/p", attributes: { "openaec::project": {}, "openaec::platform": { estimate: { source: "old", lines: [], links: {} }, number: "1" } }, children: { Model: "/m" } }] };
const state = { source: "Estimate A.pdf", lines: [lines[0], lines[1]], links: { "20.0.20": "funderingspaal" }, elements: { "20.0.20": [{ globalId: "0a$b_c" }, { globalId: "part1", part: true }] }, scopes: { "22.0.150": "Not in the model" } };
const written = withEstimate(file, state);
same(written.data.find((n) => n.path === "/estimates/20.0.20").attributes["openaec::links"], [{ relation: "costs", target: "/elements/0a$b_c" }, { relation: "costs", target: "/elements/part1", part: true }], "links to elements");
same(written.data.find((n) => n.path === "/estimates/22.0.150").attributes["openaec::links"], [{ relation: "costs", target: "/p" }], "a line without elements costs the project");
same([written.data[0].children, written.data[0].attributes["openaec::platform"]], [{ Model: "/m", Estimate: "/estimates" }, { number: "1" }], "hung under the project");
const back = readEstimate(written);
same([back.source, back.lines.map((l) => l.key), back.links, back.elements, back.scopes], [state.source, ["20.0.20", "22.0.150"], state.links, state.elements, state.scopes], "read back");
same(withEstimate(written, back).data.length, written.data.length, "written twice");
same([linesOfElement(back, { id: 0, ids: [], name: "x", globalId: "part1" }).map((l) => l.key), linesOfElement(back, { id: 0, ids: [], name: "funderingspaal:-18", globalId: "z" }).map((l) => l.key), linesOfElement(back, { id: 0, ids: [], name: "x", globalId: "z" })], [["20.0.20"], ["20.0.20"], []], "lines of an element");
if (process.argv[2]) { const real = linesOf(readFileSync(process.argv[2], "utf8")); console.log(real.length, "lines", sum(real).toFixed(2), JSON.stringify(real[40])); }
console.log("estimate ok");
