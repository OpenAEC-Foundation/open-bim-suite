// The check of the schedules: node tools/schedules.check.mjs
import { build, fromTemplate, found, recordOf, shown, toCsv, withDefaults } from "../src/schedules.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
const element = (id, properties, size) => ({ id, properties, bounds: size ? { size } : undefined });
const records = [
  element(1, { IfcType: "IfcWall", ObjectType: "MW 100", Storey: "00", NetSideArea: "12,5 m2", Length: 5, SourceModel: "a.ifc", FireRating: "60" }),
  element(2, { IfcType: "IfcWall", ObjectType: "MW 100", Storey: "00", NetSideArea: 7.5, Length: 3, SourceModel: "a.ifc" }),
  element(3, { IfcType: "IfcWall", ObjectType: "KZS 214", Storey: "01", NetSideArea: 20, Length: 8, SourceModel: "a.ifc", FireRating: "90" }),
  element(4, { IfcType: "IfcBeam", Name: "HEA200:HEA200:77", SourceModel: "b.ifc" }, [6, 0.2, 0.19]),
  element(5, { Category: "Revit / Doors", Type: "Deur 930" }),
].map(recordOf);
same(records.map((r) => [r.class, r.type, r.level, r.length, r.area]), [["IfcWall", "MW 100", "00", 5, 12.5], ["IfcWall", "MW 100", "00", 3, 7.5], ["IfcWall", "KZS 214", "01", 8, 20], ["IfcBeam", "HEA200:HEA200", "", 6, null], ["Doors", "Deur 930", "", null, null]], "what is read of the elements");
same(found(records).classes, [["Doors", 1], ["IfcBeam", 1], ["IfcWall", 3]], "the classes found");
if (!found(records).properties.includes("FireRating")) throw new Error("the properties found lack FireRating");
// elements that say the same share a row; the first level that groups gives subtotals
const walls = build(records, { classes: ["IfcWall"], fields: ["type", "level", "count", "length", "area"], sort: [{ field: "type", dir: "asc", group: true }], itemize: false });
same(walls.groups.map((g) => [g.label, g.rows.map((r) => [r.cells.level, r.cells.count, r.cells.length, r.cells.area, r.ids]), g.subtotal]), [["KZS 214", [["01", 1, 8, 20, [3]]], { count: 1, length: 8, area: 20 }], ["MW 100", [["00", 2, 8, 20, [1, 2]]], { count: 2, length: 8, area: 20 }]], "walls by type");
same([walls.total, walls.count, walls.rows, walls.grouped], [{ count: 3, length: 16, area: 40 }, 3, 2, "Type"], "the totals of the walls");
// a row per element, sorted down by its length; a filter on a property and one on a number
const listed = build(records, { fields: ["class", "p:FireRating", "length"], filters: [{ field: "p:FireRating", op: "has" }, { field: "length", op: ">", value: "4" }], sort: [{ field: "length", dir: "desc" }], itemize: true });
same(listed.groups[0].rows.map((r) => [r.cells["p:FireRating"], r.cells.length]), [["90", 8], ["60", 5]], "filtered and sorted");
same(listed.columns.map((c) => c.label), ["Class", "FireRating", "Length"], "the headings");
// a heading and decimals of one's own, and sorting by a column that is not shown
const own = build(records, { fields: ["type", "area"], sort: [{ field: "class", dir: "desc" }], format: { area: { heading: "Wall face", decimals: 1 } }, itemize: false });
same([own.columns[1].label, shown(own.groups[0].rows[0].cells.area, own.columns[1]), own.groups[0].rows.map((r) => r.cells.type)], ["Wall face", "20.0", ["MW 100", "KZS 214", "HEA200:HEA200", "Deur 930"]], "format and hidden sort");
same([shown(0, own.columns[1]), shown(1234.5, { numeric: true, decimals: 2 }), shown(0, { key: "count", numeric: true, decimals: 0 })], ["", "1,234.50", "0"], "numbers as written");
// the CSV: headings with units, the groups, their subtotals, the total
same(toCsv(walls).split("\r\n").slice(0, 8), ["Type;Level;Count;Length m;Area m²", "Type: KZS 214", "KZS 214;01;1;8.00;20.00", "Subtotal;;1;8.00;20.00", "Type: MW 100", "MW 100;00;2;8.00;20.00", "Subtotal;;2;8.00;20.00", "Total;;3;16.00;40.00"], "the CSV");
// a schedule from a template: named apart from the ones there are
const made = fromTemplate("walls", [{ name: "Walls by type" }], "s1");
same([made.id, made.name, made.itemize, made.fields[0]], ["s1", "Walls by type 2", false, "type"], "from a template");
same(withDefaults({ id: "x" }).fields, ["class", "type", "count"], "defaults");
console.log("schedules ok");
