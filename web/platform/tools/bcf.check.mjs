// The check of the BCF file the remarks are handed as: node tools/bcf.check.mjs
import { readZip, writeBcf, writeZip } from "../src/bcf.js";
const same = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} is not ${JSON.stringify(b)}`); };
const text = (bytes) => new TextDecoder().decode(bytes);
// a zip written is a zip read
const zipped = await readZip(writeZip([["a.txt", "één"], ["b/c.bin", new Uint8Array([1, 2, 3])]]).buffer);
same([...zipped.keys()], ["a.txt", "b/c.bin"], "names");
same([text(zipped.get("a.txt")), [...zipped.get("b/c.bin")]], ["één", [1, 2, 3]], "contents");
const topics = [
  { guid: "g-1", title: "deur <draaien> & \"klaar\"", type: "Remark", status: "Open", author: "N", date: "2024-04-09", description: "kwartslag", comments: [{ guid: "c-1", author: "M", date: "2024-04-12", comment: "akkoord" }], at: [10, 20, 3], elements: ["2O2Fr$t4X7Zf8NOew3FLOH"] },
  { guid: "g-2", title: "maat ontbreekt", status: "Closed", author: "M", date: "", description: "", comments: [], at: null, elements: [] },
];
const files = await readZip(writeBcf(topics, "0000 Test").buffer);
same([...files.keys()], ["bcf.version", "project.bcfp", "g-1/markup.bcf", "g-1/viewpoint.bcfv", "g-2/markup.bcf"], "files");
const first = text(files.get("g-1/markup.bcf"));
for (const part of ['Guid="g-1"', 'TopicStatus="Open"', "<Title>deur &lt;draaien&gt; &amp; &quot;klaar&quot;</Title>", "<CreationDate>2024-04-09T00:00:00+00:00</CreationDate>", '<Comment Guid="c-1">', "<Comment>akkoord</Comment>", "<Viewpoint>viewpoint.bcfv</Viewpoint>"]) if (!first.includes(part)) throw new Error(`markup lacks ${part}`);
const view = text(files.get("g-1/viewpoint.bcfv"));
for (const part of ["<CameraViewPoint><X>18</X><Y>12</Y><Z>9</Z></CameraViewPoint>", 'IfcGuid="2O2Fr$t4X7Zf8NOew3FLOH"']) if (!view.includes(part)) throw new Error(`viewpoint lacks ${part}`);
// the camera looks at the place: from the eye along the direction, 12.8 m on
const d = /<CameraDirection><X>(.+?)<\/X><Y>(.+?)<\/Y><Z>(.+?)<\/Z>/.exec(view).slice(1).map(Number);
same([18, 12, 9].map((v, k) => Math.round(v + d[k] * Math.hypot(8, 8, 6))), [10, 20, 3], "looks at the place");
if (text(files.get("g-2/markup.bcf")).includes("Viewpoints")) throw new Error("a remark without a place has no viewpoint");
console.log("bcf ok");
