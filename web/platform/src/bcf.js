// A BCF file (bcfzip) read in the page: the topics with their status, their comments and their
// first viewpoint (the camera, the elements it is about and its picture).

/** The files of a zip: their names and bytes. Stored and deflated entries; no encryption, no zip64. */
export async function readZip(buffer) {
  const bytes = new Uint8Array(buffer);
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  // the end of the central directory, from the back
  let end = -1;
  for (let k = bytes.length - 22; k >= Math.max(0, bytes.length - 65557); k--) if (view.getUint32(k, true) === 0x06054b50) { end = k; break; }
  if (end < 0) throw new Error("not a zip file");
  const files = new Map();
  const damaged = () => new Error("the zip file is damaged");
  let at = view.getUint32(end + 16, true);
  for (let n = view.getUint16(end + 10, true); n > 0; n--) {
    if (at + 46 > bytes.length || view.getUint32(at, true) !== 0x02014b50) throw damaged();
    const [method, size, nameLength, extra, comment, local] = [view.getUint16(at + 10, true), view.getUint32(at + 20, true), view.getUint16(at + 28, true), view.getUint16(at + 30, true), view.getUint16(at + 32, true), view.getUint32(at + 42, true)];
    const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLength));
    if (local + 30 > bytes.length) throw damaged();
    const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
    if (start + size > bytes.length) throw damaged();
    const packed = bytes.subarray(start, start + size);
    if (method === 0) files.set(name, packed);
    else if (method === 8) files.set(name, new Uint8Array(await new Response(new Blob([packed]).stream().pipeThrough(new DecompressionStream("deflate-raw"))).arrayBuffer()));
    at += 46 + nameLength + extra + comment;
  }
  return files;
}

const text = (node, tag) => node?.getElementsByTagName(tag)[0]?.textContent?.trim() ?? "";
const vector = (node) => (node ? ["X", "Y", "Z"].map((axis) => Number(text(node, axis))) : null);

/** The topics of a BCF file, the newest first. */
export async function readBcf(buffer) {
  const files = await readZip(buffer);
  const parse = (bytes) => new DOMParser().parseFromString(new TextDecoder().decode(bytes), "application/xml");
  const topics = [];
  for (const [name, bytes] of files) {
    if (!/(^|\/)markup\.bcf$/i.test(name)) continue;
    const folder = name.slice(0, name.lastIndexOf("/") + 1);
    const markup = parse(bytes);
    const topic = markup.getElementsByTagName("Topic")[0];
    if (!topic) continue;
    const viewpointName = text(markup.getElementsByTagName("Viewpoints")[0] ?? markup.getElementsByTagName("ViewPoint")[0], "Viewpoint") || "viewpoint.bcfv";
    const snapshotName = text(markup.getElementsByTagName("Viewpoints")[0] ?? markup.getElementsByTagName("ViewPoint")[0], "Snapshot") || "snapshot.png";
    const viewFile = files.get(folder + viewpointName);
    let viewpoint = null;
    if (viewFile) {
      const v = parse(viewFile);
      const camera = v.getElementsByTagName("PerspectiveCamera")[0] ?? v.getElementsByTagName("OrthogonalCamera")[0];
      viewpoint = {
        eye: vector(camera?.getElementsByTagName("CameraViewPoint")[0]),
        direction: vector(camera?.getElementsByTagName("CameraDirection")[0]),
        // what is selected; without that (older files) all it names
        components: [...(v.getElementsByTagName("Selection")[0] ?? v).getElementsByTagName("Component")].map((c) => c.getAttribute("IfcGuid")).filter(Boolean),
      };
    }
    const picture = files.get(folder + snapshotName);
    topics.push({
      guid: topic.getAttribute("Guid") ?? folder,
      title: text(topic, "Title"),
      status: topic.getAttribute("TopicStatus") ?? text(topic, "TopicStatus"),
      type: topic.getAttribute("TopicType") ?? text(topic, "TopicType"),
      priority: text(topic, "Priority"),
      date: text(topic, "CreationDate").slice(0, 10),
      author: text(topic, "CreationAuthor"),
      description: text(topic, "Description"),
      comments: [...markup.getElementsByTagName("Comment")].filter((c) => c.getAttribute("Guid")).map((c) => ({ guid: c.getAttribute("Guid"), date: text(c, "Date").slice(0, 10), author: text(c, "Author"), text: text(c, "Comment") })).filter((c) => c.text),
      viewpoint,
      picture: picture ? URL.createObjectURL(new Blob([picture], { type: /\.jpe?g$/i.test(snapshotName) ? "image/jpeg" : "image/png" })) : null,
    });
  }
  return topics.sort((a, b) => b.date.localeCompare(a.date) || a.title.localeCompare(b.title));
}

let crcTable = null;
const crc32 = (bytes) => {
  crcTable ??= Uint32Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  let crc = 0xffffffff;
  for (const b of bytes) crc = crcTable[(crc ^ b) & 0xff] ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
};

/** A zip of these files (`[name, text or bytes]`), stored as they are: what [`readZip`] reads back. */
export function writeZip(files) {
  const parts = [];
  const central = [];
  let at = 0;
  for (const [name, content] of files) {
    const data = typeof content === "string" ? new TextEncoder().encode(content) : content;
    const label = new TextEncoder().encode(name);
    const head = new DataView(new ArrayBuffer(30));
    head.setUint32(0, 0x04034b50, true);
    head.setUint16(4, 20, true);
    head.setUint16(6, 0x0800, true); // names in UTF-8
    head.setUint32(14, crc32(data), true);
    head.setUint32(18, data.length, true);
    head.setUint32(22, data.length, true);
    head.setUint16(26, label.length, true);
    const entry = new DataView(new ArrayBuffer(46));
    entry.setUint32(0, 0x02014b50, true);
    entry.setUint16(4, 20, true);
    entry.setUint16(6, 20, true);
    new Uint8Array(entry.buffer).set(new Uint8Array(head.buffer, 6, 24), 8);
    entry.setUint32(42, at, true);
    parts.push(new Uint8Array(head.buffer), label, data);
    central.push(new Uint8Array(entry.buffer), label);
    at += 30 + label.length + data.length;
  }
  const size = central.reduce((n, p) => n + p.length, 0);
  const end = new DataView(new ArrayBuffer(22));
  end.setUint32(0, 0x06054b50, true);
  end.setUint16(8, files.length, true);
  end.setUint16(10, files.length, true);
  end.setUint32(12, size, true);
  end.setUint32(16, at, true);
  const all = [...parts, ...central, new Uint8Array(end.buffer)];
  const out = new Uint8Array(all.reduce((n, p) => n + p.length, 0));
  let k = 0;
  for (const p of all) { out.set(p, k); k += p.length; }
  return out;
}

const xml = (text) => String(text ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const moment = (day) => (/^\d{4}-\d{2}-\d{2}$/.test(day ?? "") ? `${day}T00:00:00+00:00` : new Date().toISOString());

/**
 * A BCF file (2.1) of these remarks: a topic each with its comments, and a viewpoint for one that
 * has a place in the model (`at`, metres) or elements it concerns (`elements`, IFC GlobalIds):
 * a camera that looks at that place, and those elements selected.
 */
export function writeBcf(topics, projectName = "") {
  const files = [["bcf.version", `<?xml version="1.0" encoding="UTF-8"?>\n<Version VersionId="2.1" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><DetailedVersion>2.1</DetailedVersion></Version>\n`]];
  if (projectName) files.push(["project.bcfp", `<?xml version="1.0" encoding="UTF-8"?>\n<ProjectExtension><Project><Name>${xml(projectName)}</Name></Project><ExtensionSchema/></ProjectExtension>\n`]);
  for (const t of topics) {
    const seen = t.at || t.camera || t.elements?.length;
    const comments = (t.comments ?? []).map((c) => `  <Comment Guid="${xml(c.guid)}"><Date>${moment(c.date)}</Date><Author>${xml(c.author)}</Author><Comment>${xml(c.comment)}</Comment></Comment>\n`).join("");
    files.push([`${t.guid}/markup.bcf`, `<?xml version="1.0" encoding="UTF-8"?>\n<Markup>\n  <Topic Guid="${xml(t.guid)}" TopicType="${xml(t.type || "Remark")}" TopicStatus="${xml(t.status || "Open")}">\n    <Title>${xml(t.title)}</Title>\n    <CreationDate>${moment(t.date)}</CreationDate>\n    <CreationAuthor>${xml(t.author)}</CreationAuthor>\n    <Description>${xml(t.description)}</Description>\n  </Topic>\n${comments}${seen ? `  <Viewpoints Guid="${xml(t.guid)}"><Viewpoint>viewpoint.bcfv</Viewpoint></Viewpoints>\n` : ""}</Markup>\n`]);
    if (!seen) continue;
    const camera = t.at || t.camera ? (() => {
      const eye = t.at ? [t.at[0] + 8, t.at[1] - 8, t.at[2] + 6] : t.camera.eye;
      const d = (t.at ? [-8, 8, -6] : t.camera.direction).map((v, _, a) => v / Math.hypot(...a));
      const v3 = (tag, [x, y, z]) => `<${tag}><X>${x}</X><Y>${y}</Y><Z>${z}</Z></${tag}>`;
      // up: the part of z square to the direction
      // (seen from straight above that is nothing: then north is up)
      const up = Math.abs(d[2]) > 0.9999 ? [0, 1, 0] : [-d[0] * d[2], -d[1] * d[2], 1 - d[2] * d[2]].map((v, _, a) => v / Math.hypot(...a));
      return `  <PerspectiveCamera>${v3("CameraViewPoint", eye)}${v3("CameraDirection", d)}${v3("CameraUpVector", up)}<FieldOfView>60</FieldOfView></PerspectiveCamera>\n`;
    })() : "";
    const selected = (t.elements ?? []).map((e) => `<Component IfcGuid="${xml(e)}"/>`).join("");
    files.push([`${t.guid}/viewpoint.bcfv`, `<?xml version="1.0" encoding="UTF-8"?>\n<VisualizationInfo Guid="${xml(t.guid)}">\n  <Components>${selected ? `<Selection>${selected}</Selection>` : ""}<Visibility DefaultVisibility="true"/></Components>\n${camera}</VisualizationInfo>\n`]);
  }
  return writeZip(files);
}
