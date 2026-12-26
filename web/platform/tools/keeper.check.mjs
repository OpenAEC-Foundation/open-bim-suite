// The project files are kept one save after another, and nobody's change is written over.
import assert from "node:assert/strict";
import { projectKeeper } from "../src/keeper.js";
import { withPlatform } from "../src/project.js";

const start = { header: {}, imports: [{ uri: "x" }], schemas: {}, data: [{ path: "p", attributes: { "o3v::project": { models: [] }, "openaec::platform": { name: "Example" } } }] };
const platform = (file) => file.data[0].attributes["openaec::platform"];
const answer = (status, body = "", tag) => new Response(status === 204 ? null : body, { status, headers: tag ? { ETag: tag } : {} });

// a server of one file; `tags`: whether it names its states, `before`: what happens before a write
function server({ tags, before, refuses } = {}) {
  const it = { text: JSON.stringify(start), n: 1, writes: 0, refused: 0, refuses };
  it.set = (file) => {
    it.text = JSON.stringify(file);
    it.n += 1;
  };
  it.now = () => JSON.parse(it.text);
  it.ask = async (_, options = {}) => {
    await new Promise((r) => setTimeout(r, 1));
    if (options.method !== "PUT") return answer(200, it.text, tags && `"${it.n}"`);
    if (it.refuses) return answer(...it.refuses);
    before?.(it);
    if (tags && options.headers["If-Match"] !== `"${it.n}"`) {
      it.refused += 1;
      return answer(412);
    }
    it.writes += 1;
    it.set(JSON.parse(options.body));
    return answer(204);
  };
  return it;
}

for (const tags of [true, false]) {
  // two panes save from the same file, the second before the first is done: both are kept
  const s = server({ tags });
  const keeper = projectKeeper(s.ask);
  const [a, b] = await Promise.all([keeper.keep("/f", start, withPlatform(start, { takeoff: 1 })), keeper.keep("/f", start, withPlatform(start, { estimate: 2 }))]);
  assert.ok(a.saved && b.saved);
  assert.deepEqual(platform(s.now()), { name: "Example", takeoff: 1, estimate: 2 });
  assert.deepEqual(platform(b.file), platform(s.now()));
  assert.equal(b.others, false, "one's own save is not someone else's");

  // a colleague saved in the meantime: that stays, and it is told
  s.set(withPlatform(s.now(), { client: "A client" }));
  const c = await keeper.keep("/f", b.file, withPlatform(b.file, { number: "7" }));
  assert.ok(c.saved && c.others);
  assert.deepEqual(platform(s.now()), { name: "Example", takeoff: 1, estimate: 2, client: "A client", number: "7" });
  // the same thing changed by both is named
  s.set(withPlatform(s.now(), { number: "8" }));
  const d = await keeper.keep("/f", c.file, withPlatform(c.file, { number: "9" }));
  assert.equal(platform(s.now()).number, "9");
  assert.deepEqual(d.conflicts, [{ where: ["p", "attributes", "openaec::platform", "number"], kept: "mine" }]);
  // saving what is there already writes nothing
  const writes = s.writes;
  assert.ok((await keeper.keep("/f", d.file, structuredClone(d.file))).saved);
  assert.equal(s.writes, writes);
}

// someone saves between the reading and the writing: refused, read again, both kept
{
  let once = true;
  const s = server({ tags: true, before: (it) => once && ((once = false), it.set(withPlatform(it.now(), { client: "Just now" }))) });
  const kept = await projectKeeper(s.ask).keep("/f", start, withPlatform(start, { number: "1" }));
  assert.ok(kept.saved && kept.others);
  assert.equal(s.refused, 1);
  assert.deepEqual(platform(s.now()), { name: "Example", client: "Just now", number: "1" });
}
// others never stop: it gives up and says so, and the change is still in the page
{
  const s = server({ tags: true, before: (it) => it.set(withPlatform(it.now(), { n: it.n })) });
  const kept = await projectKeeper(s.ask).keep("/f", start, withPlatform(start, { number: "1" }));
  assert.equal(kept.saved, false);
  assert.match(kept.reason, /others keep changing/);
  assert.equal(platform(kept.file).number, "1");
}
// a server that takes nothing: it is said, the changes add up in the page, and go along later
{
  const s = server({ refuses: [403, JSON.stringify({ error_code: "x", melding: "Not allowed.", remedie: "Ask an admin." })] });
  const keeper = projectKeeper(s.ask);
  const a = await keeper.keep("/f", start, withPlatform(start, { takeoff: 1 }));
  assert.deepEqual([a.saved, a.reason], [false, "Not allowed. Ask an admin."]);
  assert.ok(keeper.unsaved("/f"));
  const b = await keeper.keep("/f", start, withPlatform(start, { estimate: 2 }));
  assert.deepEqual(platform(b.file), { name: "Example", takeoff: 1, estimate: 2 });
  assert.deepEqual(platform(s.now()), { name: "Example" });
  s.refuses = null;
  assert.ok((await keeper.keep("/f", b.file, withPlatform(b.file, { number: "3" }))).saved);
  assert.deepEqual(platform(s.now()), { name: "Example", takeoff: 1, estimate: 2, number: "3" });
  assert.equal(keeper.unsaved("/f"), false);
}
{
  const s = server();
  let down = true;
  const keeper = projectKeeper((...args) => (down ? Promise.reject(new TypeError("Failed to fetch")) : s.ask(...args)));
  assert.equal((await keeper.keep("/f", start, withPlatform(start, { takeoff: 1 }))).reason, "Failed to fetch");
  down = false;
  assert.ok((await keeper.keep("/f", keeper.head("/f"), withPlatform(keeper.head("/f"), { estimate: 2 }))).saved);
  assert.deepEqual(platform(s.now()), { name: "Example", takeoff: 1, estimate: 2 });
  assert.equal(keeper.unsaved("/f"), false);
  // looking whether others changed something
  assert.equal(await keeper.look("/f", start), null);
  s.set(withPlatform(s.now(), { client: "C" }));
  assert.equal(platform((await keeper.look("/f", start)).file).client, "C");
  assert.equal(await keeper.look("/f", start), null);
}
console.log("keeper: ok");
