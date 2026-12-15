// The check of Open FM Studio's rules: node tools/fm.check.mjs
import { kindOf, nextMaintenance, openFaults, overdue, takeOver } from "../src/extensions/fm/fm.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
same([kindOf("IfcSpace"), kindOf("IfcFlowTerminal"), kindOf("IfcWall"), kindOf("IfcPump")], ["Space", "Installation", null, "Installation"], "kinds");
const elements = [
  { id: 1, properties: { GlobalId: "a", IfcType: "IfcSpace", Name: "0.01 Lokaal" } },
  { id: 2, properties: { GlobalId: "b", IfcType: "IfcPump", Name: "Pomp", "Pset_ManufacturerTypeInformation::Manufacturer": "Grundfos", "Pset::SerialNumber": "123" } },
  { id: 3, properties: { GlobalId: "c", IfcType: "IfcWall", Name: "Wand" } },
];
const assets = takeOver(elements, [{ globalId: "a", kind: "Space", name: "Was there", condition: 2 }]);
same(assets.map((a) => [a.globalId, a.kind, a.name, a.brand ?? "", a.serial ?? ""]), [["a", "Space", "Was there", "", ""], ["b", "Installation", "Pomp", "Grundfos", "123"]], "taken over");
same([nextMaintenance({ last: "2026-01-31", intervalMonths: 12 }), nextMaintenance({ last: "", intervalMonths: 12 }), overdue({ last: "2025-01-01", intervalMonths: 6 }, "2026-12-10"), overdue({ last: "2026-11-01", intervalMonths: 6 }, "2026-12-10")], ["2027-01-31", "", true, false], "maintenance");
same(openFaults([{ globalId: "a", status: "Open" }, { globalId: "b", status: "Solved" }, { globalId: "b", status: "In progress" }], "b").length, 1, "faults");
console.log("fm ok");
