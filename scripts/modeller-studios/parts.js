// Weld shared vertices in the component's local, metre-based coordinate system.
function studioPart(glass) {
  const vertices = [], triangles = [], map = new Map();
  function index(p) {
    if (!p.every(Number.isFinite)) throw Error('Invalid Studio vertex');
    const key = p.map(x=>Math.round(x*1e7)).join(',');
    if (!map.has(key)) {
      map.set(key,vertices.length);
      vertices.push(p.map(x=>Math.round(x*1e7)/1e7));
    }
    return map.get(key);
  }
  return {
    add(a,b,c) {
      const t = [index(a),index(b),index(c)];
      if (new Set(t).size === 3) triangles.push(t);
    },
    finish(parts) {
      if (triangles.length) parts.push({vertices, triangles, glass});
    }
  };
}
