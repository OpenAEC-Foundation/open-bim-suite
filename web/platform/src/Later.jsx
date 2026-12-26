import React, { Suspense, useReducer } from "react";

// The parts of the page that are not in sight when it opens are read when they are asked for: the
// page starts with the shell, the project browser and the viewer. A part that fails, when it is
// read or while it is used, says so in its own place and leaves the rest of the page as it is.

export const Wait = () => <section className="sheet" aria-busy="true"><p className="lead" role="status">Loading…</p></section>;

/** Keeps a fault of one part of the page to that part. */
export class Safe extends React.Component {
  constructor(props) {
    super(props);
    this.state = { error: null };
  }

  static getDerivedStateFromError(error) {
    return { error };
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const again = () => {
      this.props.onAgain?.();
      this.setState({ error: null });
    };
    return (
      <section className="sheet" role="alert">
        <p className="error">{this.props.name} stopped: {String(error.message ?? error)}</p>
        <button className="add" onClick={again}>Try again</button>
      </section>
    );
  }
}

const parts = [];

/** A part of the page that is read when it is first drawn; `load` imports its module. */
export function later(name, load) {
  parts.push(load);
  let Part = React.lazy(load);
  return function Later(props) {
    const [, again] = useReducer((n) => n + 1, 0);
    const retry = () => {
      Part = React.lazy(load);
      again();
    };
    return (
      <Safe name={name} onAgain={retry}>
        <Suspense fallback={<Wait />}><Part {...props} /></Suspense>
      </Safe>
    );
  };
}

/** Reads the parts that wait one after another, while the page has nothing else to do. */
export async function readAhead() {
  const idle = () => new Promise((resolve) => (window.requestIdleCallback ? window.requestIdleCallback(resolve) : setTimeout(resolve, 200)));
  for (const load of parts.splice(0)) {
    await idle();
    await load().catch(() => {});
  }
}
