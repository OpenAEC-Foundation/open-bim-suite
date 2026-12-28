// node --test: the example against a stand-in for the window.
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { createServer } from "node:net";
import { createInterface } from "node:readline";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const main = fileURLToPath(new URL("./main.mjs", import.meta.url));

/** Runs the plug-in as the suite does; `answers` says what a command gives. */
async function run(command, answers, { token = "right", language = "en" } = {}) {
  const asked = [];
  const server = createServer((socket) => {
    createInterface({ input: socket }).on("line", (line) => {
      const request = JSON.parse(line);
      asked.push(request);
      const answer = request.token === "right" ? answers(request) : { ok: false, error: "wrong token" };
      socket.write(JSON.stringify(answer) + "\n");
    });
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const env = { ...process.env, OPEN_BIM_SUITE_PORT: String(server.address().port), OPEN_BIM_SUITE_TOKEN: token, OPEN_BIM_SUITE_LANGUAGE: language };
  const ended = await new Promise((done) => execFile(process.execPath, [main, command], { env }, (error, stdout, stderr) => done({ status: error?.code ?? 0, stdout: stdout.trim(), stderr: stderr.trim() })));
  server.close();
  return { ...ended, asked };
}

test("counts the elements", async () => {
  const ended = await run("all", () => ({ ok: true, result: { total: 12 } }));
  assert.deepEqual([ended.status, ended.stdout, ended.asked[0].command], [0, "12 elements", "element.find"]);
  assert.equal((await run("all", () => ({ ok: true, result: { total: 12 } }), { language: "nl" })).stdout, "12 elementen");
});

test("counts them by level", async () => {
  const ended = await run("by-level", () => ({ ok: true, result: { groups: { Ground: 3, First: 4 } } }));
  assert.deepEqual([ended.stdout, ended.asked[0].params], ["Ground: 3, First: 4", { group_by: "level" }]);
});

test("says what the suite refuses", async () => {
  assert.deepEqual([(await run("all", () => ({ ok: false, error: "no model" }))).stderr], ["no model"]);
  const wrong = await run("all", () => ({}), { token: "old" });
  assert.deepEqual([wrong.status, wrong.stderr], [1, "wrong token"]);
});
