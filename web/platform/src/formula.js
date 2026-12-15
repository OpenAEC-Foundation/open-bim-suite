// A formula over the properties of an element: numbers, the names of properties, + - * / and
// brackets, as `designLoadKn / bearingCapacityReportKn`. A property is named by its whole name
// (`openaec::pile::designLoadKn`) or by its last part, in any case; a name with spaces or other
// signs goes between square brackets: `[Fc;d] / [Rc;net;d]`. Nothing is run as code.

/** The parts of a formula: numbers, names and signs; throws where it cannot be read. */
function parts(text) {
  const out = [];
  const pattern = /\s*(?:(\d+(?:[.,]\d+)?)|\[([^\]]+)\]|([A-Za-z_\u00C0-\u024F][\w:.\u00C0-\u024F]*)|([-+*/()]))/y;
  let at = 0;
  while (at < text.length) {
    if (/^\s*$/.test(text.slice(at))) break;
    pattern.lastIndex = at;
    const m = pattern.exec(text);
    if (!m) throw new Error(`cannot read the formula at "${text.slice(at, at + 12)}"`);
    if (m[1] !== undefined) out.push({ number: Number(m[1].replace(",", ".")) });
    else if (m[2] !== undefined) out.push({ name: m[2].trim() });
    else if (m[3] !== undefined) out.push({ name: m[3] });
    else out.push({ sign: m[4] });
    at = pattern.lastIndex;
  }
  return out;
}

/** The formula as a function of the properties of an element; it gives a number, or null. */
export function formula(text) {
  const list = parts(String(text ?? ""));
  if (list.length === 0) throw new Error("no formula");
  let at = 0;
  const sign = (s) => list[at]?.sign === s && (at += 1, true);
  // sum: product (+|-) product ...; product: factor (*|/) factor ...; factor: number, name, (sum), -factor
  const factor = () => {
    const part = list[at];
    if (!part) throw new Error("the formula ends too soon");
    if (sign("-")) { const f = factor(); return (p) => { const v = f(p); return v === null ? null : -v; }; }
    if (sign("(")) { const inner = sum(); if (!sign(")")) throw new Error("a bracket is not closed"); return inner; }
    at += 1;
    if (part.number !== undefined) return () => part.number;
    if (part.name !== undefined) return (p) => valueOf(p, part.name);
    throw new Error(`"${part.sign}" stands where a value is expected`);
  };
  const chain = (next, signs, by) => () => {
    let left = next();
    for (;;) {
      const s = signs.find((x) => list[at]?.sign === x);
      if (!s) return left;
      at += 1;
      const [a, b] = [left, next()];
      left = (p) => { const [x, y] = [a(p), b(p)]; return x === null || y === null ? null : by(s, x, y); };
    }
  };
  const product = chain(factor, ["*", "/"], (s, x, y) => (s === "*" ? x * y : y === 0 ? null : x / y));
  const sum = chain(product, ["+", "-"], (s, x, y) => (s === "+" ? x + y : x - y));
  const whole = sum();
  if (at < list.length) throw new Error("the formula goes on after its end");
  return (properties) => { const v = whole(properties); return v !== null && Number.isFinite(v) ? v : null; };
}

/** The number a property of an element is, by its whole name or its last part; null without one. */
export function valueOf(properties, name) {
  const wanted = name.toLowerCase();
  let key = Object.keys(properties).find((k) => k.toLowerCase() === wanted);
  key ??= Object.keys(properties).find((k) => k.toLowerCase().split("::").pop() === wanted);
  if (key === undefined) return null;
  const raw = properties[key];
  if (typeof raw === "number") return Number.isFinite(raw) ? raw : null;
  // a number as text, with a point or a comma and maybe a unit after it
  const m = /^\s*(-?\d+(?:[.,]\d+)?)(?:\s*[a-zA-Z%°²³/·]*)?\s*$/.exec(String(raw));
  return m ? Number(m[1].replace(",", ".")) : null;
}

/** The names of the properties that are numbers on at least one of these elements, by their last part. */
export function numericNames(elements, limit = 4000) {
  const names = new Map();
  for (const e of elements.slice(0, limit)) {
    for (const key of Object.keys(e.props ?? {})) {
      if (/^(ExpressId|Id|GlobalId)$/i.test(key)) continue;
      if (valueOf(e.props, key) !== null) names.set(key.split("::").pop(), (names.get(key.split("::").pop()) ?? 0) + 1);
    }
  }
  return [...names.entries()].sort((a, b) => b[1] - a[1]).map(([name]) => name);
}

// the colours of a value, from its lowest (blue) through green and yellow to its highest (red)
const SCALE = [[43, 131, 186], [171, 221, 164], [255, 255, 191], [253, 174, 97], [215, 25, 28]];

/** The colour of `t`, from 0 (lowest) to 1 (highest). */
export function scaleColour(t) {
  const at = Math.min(Math.max(Number.isFinite(t) ? t : 0, 0), 1) * (SCALE.length - 1);
  const k = Math.min(Math.floor(at), SCALE.length - 2), f = at - k;
  return [0, 1, 2].map((c) => Math.round(SCALE[k][c] + (SCALE[k + 1][c] - SCALE[k][c]) * f));
}

/**
 * The elements in the colours of a formula's value: in `bands` steps over the range of the values
 * (or from `from` to `to` where given). Gives the groups to paint and the range that was used.
 */
export function gradient(elements, text, { from, to, bands = 24 } = {}) {
  const f = formula(text);
  const valued = elements.map((e) => [e.id, f(e.props ?? {})]).filter(([, v]) => v !== null);
  if (valued.length === 0) return { groups: [], low: 0, high: 0, count: 0 };
  const low = Number.isFinite(from) ? from : Math.min(...valued.map(([, v]) => v));
  const high = Number.isFinite(to) ? to : Math.max(...valued.map(([, v]) => v));
  const groups = new Map();
  for (const [id, v] of valued) {
    const t = high > low ? (v - low) / (high - low) : 0.5;
    const band = Math.min(Math.max(Math.floor(t * bands), 0), bands - 1);
    if (!groups.has(band)) groups.set(band, { ids: [], color: scaleColour((band + 0.5) / bands) });
    groups.get(band).ids.push(id);
  }
  return { groups: [...groups.values()], low, high, count: valued.length };
}
