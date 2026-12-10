// The check of the planning of the 4D extension: node tools/planning.check.mjs [an IFC planning]
import { readFileSync } from "node:fs";
import { addDays, daysBetween, elementsOf, span, stateOn, tasksOfCsv, tasksOfIfc } from "../src/extensions/planning4d/planning.js";
const ifc = `#42=IFCTASKTIME('Set up site Time',.PREDICTED.,$,.WORKTIME.,'P0Y0M5D','2027-03-01T07:00:00','2027-03-05T07:00:00','2027-03-01T07:00:00','2027-03-05T07:00:00','2027-03-01T07:00:00','2027-03-05T07:00:00','P0Y0M0D','P0Y0M0D',.T.,$,$,$,$,$,$);
#45=IFCTASK('2$_OnxxWXKReDgID84Bxzu',#6,'Set up site, fence',$,$,'1.1',$,$,$,.F.,$,#42,.LOGISTIC.);
#46=IFCTASK('3$_OnxxWXKReDgID84Bxzu',#6,'No time',$,$,'1.2',$,$,$,.F.,$,$,.LOGISTIC.);`;
const t = tasksOfIfc(ifc);
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
same(t, [{ no: "1.1", name: "Set up site, fence", start: "2027-03-01", finish: "2027-03-05", milestone: false }], "ifc tasks");
const csv = tasksOfCsv("No;Name;Start;Finish\n1;Piles;01-03-2027;05-03-2027\n2;Beams;2027-03-08;2027-03-19\nnote;x;y;z\n");
same(csv.map((c) => [c.no, c.start, c.finish]), [["1", "2027-03-01", "2027-03-05"], ["2", "2027-03-08", "2027-03-19"]], "csv tasks");
const elements = [{ id: 1, ids: ["guid-a", "1"], name: "paal 1" }, { id: 2, ids: ["guid-b", "2"], name: "paal 2" }, { id: 3, ids: ["guid-c", "3"], name: "balk 400x600" }];
same(elementsOf("Paal", elements), [1, 2], "by name");
same(elementsOf("GUID-C, guid-a", elements), [1, 3], "by id");
const links = { 1: "paal", 2: "balk, guid-b" };
same(stateOn("2027-02-28", csv, links, elements), { built: [], busy: [], later: [1, 2, 3] }, "before");
same(stateOn("2027-03-03", csv, links, elements), { built: [], busy: [1, 2], later: [3] }, "piling");
same(stateOn("2027-03-10", csv, links, elements), { built: [1, 2], busy: [3], later: [] }, "beams");
same(stateOn("2027-03-19", csv, links, elements), { built: [1, 2, 3], busy: [], later: [] }, "done");
same([span(csv), addDays("2027-03-01", 30), daysBetween("2027-03-01", "2027-03-31")], [{ from: "2027-03-01", to: "2027-03-19" }, "2027-03-31", 30], "days");
if (process.argv[2]) { const real = tasksOfIfc(readFileSync(process.argv[2], "latin1")); console.log(real.length, "tasks", JSON.stringify(span(real)), JSON.stringify(real[1])); }
console.log("planning ok");
