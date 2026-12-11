// The link with the viewer in its frame: the suite built for the web, started with `?embed=1`.
// Commands are those of the suite's remote control (select, set_view, zoom_to, get_element, ...);
// each is posted to the frame as JSON text and answered by its id. The viewer tells of itself when
// it is ready and when what is selected changes.

export function connect(frame, { onReady, onSelection }) {
  let next = 1;
  const waiting = new Map();

  const listen = (event) => {
    if (event.source !== frame.contentWindow || typeof event.data !== "string") return;
    let message;
    try {
      message = JSON.parse(event.data);
    } catch {
      return;
    }
    if (!message || message.o3v !== 1) return;
    if (message.event === "ready") onReady?.();
    else if (message.event === "selection") onSelection?.(message.selection);
    else if (waiting.has(message.id)) {
      const { resolve, reject } = waiting.get(message.id);
      waiting.delete(message.id);
      if (message.ok) resolve(message.result);
      else reject(new Error(message.error));
    }
  };
  window.addEventListener("message", listen);

  return {
    /** Runs a command of the viewer; resolves with its answer. */
    run(cmd, args = {}) {
      const id = next++;
      return new Promise((resolve, reject) => {
        waiting.set(id, { resolve, reject });
        frame.contentWindow?.postMessage(JSON.stringify({ o3v: 1, id, cmd, args }), window.location.origin);
      });
    },
    close() {
      window.removeEventListener("message", listen);
      // who still waits for an answer hears that none comes: the viewer is gone
      for (const { reject } of waiting.values()) reject(new Error("the viewer was restarted"));
      waiting.clear();
    },
  };
}
