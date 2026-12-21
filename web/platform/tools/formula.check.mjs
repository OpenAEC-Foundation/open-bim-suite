// The check of the formulas of the views: node tools/formula.check.mjs
import { formula, gradient, numericNames, valueOf } from "../src/formula.js";
const pile = { "openaec::pile::designLoadKn": "378", "openaec::pile::bearingCapacityReportKn": "388", Name: "Paal 35", "Fc;d": "12,5 kN" };
const eq = (a, b, what) => { if (Math.abs(a - b) > 1e-9) throw new Error(`${what}: ${a} is not ${b}`); };
eq(formula("designLoadKn / bearingCapacityReportKn")(pile), 378 / 388, "ratio");
eq(formula("(designloadkn - 78) * 2 + 1,5")(pile), 601.5, "brackets");
eq(formula("[Fc;d] * 2")(pile), 25, "bracket name with unit");
eq(formula("-openaec::pile::designLoadKn")(pile), -378, "whole name");
if (formula("missing / 2")(pile) !== null || formula("designLoadKn / 0")(pile) !== null || valueOf(pile, "Name") !== null) throw new Error("null cases");
for (const bad of ["", "1 +", "(1", "1 2", "a $ b"]) { let threw = false; try { formula(bad); } catch { threw = true; } if (!threw) throw new Error(`"${bad}" should not read`); }
const els = [1, 2, 3].map((k) => ({ id: k, props: { uc: String(k / 4), ExpressId: "9" } }));
const g = gradient(els, "uc", { from: 0, to: 1, bands: 4 });
if (g.count !== 3 || g.groups.length !== 3 || g.low !== 0 || g.high !== 1) throw new Error(JSON.stringify(g));
if (JSON.stringify(numericNames(els)) !== '["uc"]') throw new Error(JSON.stringify(numericNames(els)));
console.log("formula ok");
