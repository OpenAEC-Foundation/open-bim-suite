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
  let at = view.getUint32(end + 16, true);
  for (let n = view.getUint16(end + 10, true); n > 0; n--) {
    if (view.getUint32(at, true) !== 0x02014b50) throw new Error("the zip's list of files is damaged");
    const [method, size, nameLength, extra, comment, local] = [view.getUint16(at + 10, true), view.getUint32(at + 20, true), view.getUint16(at + 28, true), view.getUint16(at + 30, true), view.getUint16(at + 32, true), view.getUint32(at + 42, true)];
    const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLength));
    const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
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
        components: [...v.getElementsByTagName("Component")].map((c) => c.getAttribute("IfcGuid")).filter(Boolean),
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
      comments: [...markup.getElementsByTagName("Comment")].filter((c) => c.parentNode === markup.documentElement).map((c) => ({ date: text(c, "Date").slice(0, 10), author: text(c, "Author"), text: text(c, "Comment") })).filter((c) => c.text),
      viewpoint,
      picture: picture ? URL.createObjectURL(new Blob([picture], { type: /\.jpe?g$/i.test(snapshotName) ? "image/jpeg" : "image/png" })) : null,
    });
  }
  return topics.sort((a, b) => b.date.localeCompare(a.date) || a.title.localeCompare(b.title));
}
