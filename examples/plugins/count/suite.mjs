// The way from a plug-in to the open window of the suite: a line of JSON for each command, a line
// back. Nothing but Node.js itself; the same is a few lines in any language.
import { connect } from "node:net";
import { createInterface } from "node:readline";

/** Opens the connection the suite told this process of. `run(command, params)` gives what the
 * command gives, or throws what the suite says is wrong; `close()` ends it. */
export async function suite(env = process.env) {
  const socket = connect({ host: "127.0.0.1", port: Number(env.OPEN_BIM_SUITE_PORT) });
  await new Promise((done, fail) => socket.once("connect", done).once("error", fail));
  const lines = createInterface({ input: socket })[Symbol.asyncIterator]();
  return {
    language: env.OPEN_BIM_SUITE_LANGUAGE ?? "en",
    async run(command, params = {}) {
      socket.write(JSON.stringify({ token: env.OPEN_BIM_SUITE_TOKEN, command, params }) + "\n");
      const { value, done } = await lines.next();
      if (done) throw new Error("the suite closed the connection");
      const answer = JSON.parse(value);
      if (!answer.ok) throw new Error(answer.error);
      return answer.result;
    },
    close: () => socket.end(),
  };
}
