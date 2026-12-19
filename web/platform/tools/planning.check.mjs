// The check of the planning of the 4D extension: node tools/planning.check.mjs [an IFC planning]
import { readFileSync } from "node:fs";
import { MACHINES, onLevel, addDays, afterWorkingDays, daysBetween, elementsOf, sequenceFrom, span, stateOn, tasksOfCsv, tasksOfIfc } from "../src/extensions/planning4d/planning.js";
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
const four = (s) => ({ built: s.built, busy: s.busy, later: s.later, gone: s.gone });
same(four(stateOn("2027-02-28", csv, links, elements)), { built: [], busy: [], later: [1, 2, 3], gone: [] }, "before");
same(four(stateOn("2027-03-03", csv, links, elements)), { built: [], busy: [1, 2], later: [3], gone: [] }, "piling");
same(four(stateOn("2027-03-10", csv, links, elements)), { built: [1, 2], busy: [3], later: [], gone: [] }, "beams");
same(four(stateOn("2027-03-19", csv, links, elements)), { built: [1, 2, 3], busy: [], later: [], gone: [] }, "done");
same([span(csv), addDays("2027-03-01", 30), daysBetween("2027-03-01", "2027-03-31")], [{ from: "2027-03-01", to: "2027-03-19" }, "2027-03-31", 30], "days");
if (process.argv[2]) { const real = tasksOfIfc(readFileSync(process.argv[2], "latin1")); console.log(real.length, "tasks", JSON.stringify(span(real)), JSON.stringify(real[1])); }
// a class of the model links too; a task that removes, and one whose elements are there only while it runs
const site = [{ id: 1, ids: ['1'], name: 'pile 1', cls: 'ifcpile' }, { id: 2, ids: ['2'], name: 'pile overlength · pile 1', cls: 'ifcpile' }, { id: 3, ids: ['3'], name: 'formwork · beam 1', cls: 'ifcbuildingelementproxy' }, { id: 4, ids: ['4'], name: 'beam 1', cls: 'ifcfooting' }, { id: 5, ids: ['5'], name: 'truck', cls: 'x' }];
same(elementsOf('ifcfooting', site), [4], 'by class');
const steps = [{ no: '1', start: '2027-03-01', finish: '2027-03-06' }, { no: '2', start: '2027-03-08', finish: '2027-03-10' }, { no: '3', start: '2027-03-10', finish: '2027-03-13' }, { no: '4', start: '2027-03-15', finish: '2027-03-16' }, { no: '5', start: '2027-03-15', finish: '2027-03-16' }];
const does = { 1: 'ifcpile', 2: 'pile overlength', 3: 'formwork', 4: 'ifcfooting', 5: 'truck' };
const kinds = { 2: 'remove', 3: 'temporary', 5: 'temporary' };
const on = (d) => { const s = stateOn(d, steps, does, site, kinds); return [s.built, s.busy, s.later, s.gone].map((l) => l.sort().join('')).join('|'); };
same([on('2027-03-02'), on('2027-03-07'), on('2027-03-09'), on('2027-03-11'), on('2027-03-15'), on('2027-03-20')], ['|12|345|', '12||345|', '1|2|345|', '1|3|45|2', '1|45||23', '14|||235'], 'removing and temporary');
// a task that removes what no task builds: there from the first day
same(stateOn('2027-03-01', [steps[1]], { 2: 'pile overlength' }, site, { 2: 'remove' }).built, [2], 'there until it is removed');
same([afterWorkingDays('2027-03-06', 0), afterWorkingDays('2027-03-05', 1), afterWorkingDays('2027-03-01', 4)], ['2027-03-08', '2027-03-08', '2027-03-05'], 'working days on');
const seq = sequenceFrom('2027-03-01');
same([seq.tasks[0].start, seq.tasks[0].finish, seq.tasks[1].start, seq.kinds['2'], seq.kinds['1'], seq.tasks.length], ['2027-03-01', '2027-03-15', '2027-03-15', 'remove', undefined, 11], 'the sequence');
// what a task works with stands there only while it runs, and comes back with a later task
const yard = [...site, { id: 6, ids: ['6'], name: 'mobile crane', cls: 'ifcvehicle' }, { id: 7, ids: ['7'], name: 'pile rig', cls: 'ifcvehicle' }];
const withs = { 1: 'pile rig', 3: 'mobile crane', 4: 'crane' };
const used = (d) => { const s = stateOn(d, steps, does, yard, kinds, withs); return [s.used, s.later.filter((i) => i > 5), s.gone.filter((i) => i > 5)].map((l) => l.sort().join('')).join('|'); };
same([used('2027-03-02'), used('2027-03-07'), used('2027-03-11'), used('2027-03-14'), used('2027-03-15'), used('2027-03-20')], ['7|6|', '|6|7', '6||7', '||67', '6||7', '||67'], 'equipment');
same([seq.uses['1'], seq.uses['5'], seq.uses['11']], ['pile rig, truck with piles', 'truck mixer, concrete pump', undefined], 'the equipment of the sequence');
same([seq.links['7'], /drain pipe/.test(seq.links['11']), MACHINES.length], ['sewer pipe', true, 9], 'the sewer is a step of its own');
// a click from above meets the level of the site; one that looks up does not
same([onLevel([10, 20, 30], [0.1, 0, -1], -0.5), onLevel([0, 0, 5], [0, 1, 0.2], 0)], [[13.05, 20], null], 'a click on the ground');
console.log("planning ok");
