// The check of the take-off: node tools/takeoff.check.mjs
import { measured, quantitiesOf, takeOff, toCsv } from "../src/extensions/takeoff/takeoff.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
same(quantitiesOf({ "Qto_WallBaseQuantities::NetVolume": "1,5", "BaseQuantities::Length": 4, "Qto::NetSideArea": "10.2 m2", Name: "x" }), { length: 4, area: 10.2, volume: 1.5 }, "quantities");
const lines = takeOff([
  { id: 1, properties: { IfcType: "IfcWall", ObjectType: "KZS 100", Length: 4, NetVolume: 1.2 }, bounds: { size: [4, 0.1, 3] } },
  { id: 2, properties: { IfcType: "IfcWall", ObjectType: "KZS 100", Length: 6, NetVolume: 1.8 }, bounds: { size: [6, 0.1, 3] } },
  { id: 3, properties: { IfcType: "IfcPile", Name: "Paal 1" }, bounds: { size: [0.2, 0.2, 18.5] } },
]);
same(lines.map((l) => [l.class, l.type, l.count, l.length, +l.volume.toFixed(3), l.fromBox]), [["IfcPile", "Paal 1", 1, 18.5, 0, 1], ["IfcWall", "KZS 100", 2, 10, 3, 0]], "lines");
same([measured("12,50 m"), measured("3200 mm"), measured("45.0 m²"), measured("none")], [{ quantity: 12.5, unit: "m" }, { quantity: 3.2, unit: "m" }, { quantity: 45, unit: "m²" }, null], "measured");
if (!toCsv(lines, [{ name: "Kimband", quantity: 12.5, unit: "m" }]).includes("Kimband;;12.5;m")) throw new Error("csv");
console.log("takeoff ok");
