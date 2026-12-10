// The check of the estimate: node tools/estimate.check.mjs [the text of an estimate]
import { readFileSync } from "node:fs";
import { linesOf, modelQuantity, sum } from "../src/extensions/estimate/estimate.js";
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
if (process.argv[2]) { const real = linesOf(readFileSync(process.argv[2], "utf8")); console.log(real.length, "lines", sum(real).toFixed(2), JSON.stringify(real[40])); }
console.log("estimate ok");
