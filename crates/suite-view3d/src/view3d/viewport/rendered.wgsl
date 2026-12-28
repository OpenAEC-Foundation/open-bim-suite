// The rendered view: every surface in the pattern of what it is made of, in the light of the sun
// and the sky. Comes after `scene.wgsl`, whose uniforms and helpers it uses. The patterns are
// worked out here from where a point lies in the model, in metres, so they need no images and no
// texture coordinates. What a vertex is made of stands in the upper byte of its unit
// (`suite_domain::finish`).

const BRICK: u32 = 1u;
const BLOCK: u32 = 2u;
const CONCRETE: u32 = 3u;
const TIMBER: u32 = 4u;
const METAL: u32 = 5u;
const GLASS: u32 = 6u;
const PLASTER: u32 = 7u;
const INSULATION: u32 = 8u;
const ROOF_TILE: u32 = 9u;
const TILE: u32 = 10u;
const GRASS: u32 = 11u;
const SOIL: u32 = 12u;
const ROOFING: u32 = 13u;
const STONE: u32 = 14u;

struct RenderedOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective, centroid) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    // x: the flags of its unit, y: its finish
    @location(3) @interpolate(flat) marks: vec2<u32>,
    @location(4) @interpolate(flat) look: vec4<f32>,
    // where it lies in the model, whatever the exploded view moves: a pattern goes along
    @location(5) @interpolate(perspective, centroid) lies: vec3<f32>,
};

@vertex
fn vs_rendered(v: VertexIn) -> RenderedOut {
    let plain = surface_vertex(v);
    var out: RenderedOut;
    out.clip = plain.clip;
    out.world = plain.world;
    out.normal = plain.normal;
    out.color = plain.color;
    out.marks = vec2<u32>(plain.flags, v.unit >> 24u);
    out.look = plain.look;
    out.lies = (u.model * vec4<f32>(v.position, 1.0)).xyz;
    return out;
}

// ---- noise -------------------------------------------------------------------------------------------

// A number between 0 and 1 of its own for each cell.
fn chance(p: vec3<i32>) -> f32 {
    var h = u32(p.x) * 374761393u + u32(p.y) * 668265263u + u32(p.z) * 2147483647u;
    h = (h ^ (h >> 13u)) * 1274126177u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    return f32((h ^ (h >> 15u)) & 65535u) / 65535.0;
}

// Smooth noise between 0 and 1, about one bump per unit.
fn noise(p: vec3<f32>) -> f32 {
    let cell = floor(p);
    let i = vec3<i32>(cell);
    let f = p - cell;
    let w = f * f * (3.0 - 2.0 * f);
    let low = mix(
        mix(chance(i), chance(i + vec3<i32>(1, 0, 0)), w.x),
        mix(chance(i + vec3<i32>(0, 1, 0)), chance(i + vec3<i32>(1, 1, 0)), w.x), w.y);
    let high = mix(
        mix(chance(i + vec3<i32>(0, 0, 1)), chance(i + vec3<i32>(1, 0, 1)), w.x),
        mix(chance(i + vec3<i32>(0, 1, 1)), chance(i + vec3<i32>(1, 1, 1)), w.x), w.y);
    return mix(low, high, w.z);
}

// Noise round 0 with `per` bumps a metre, gone where a bump is smaller than a pixel (`px`: how much
// of the surface a pixel covers, metres), so nothing flickers from afar.
fn grain(p: vec3<f32>, per: f32, px: f32) -> f32 {
    let seen = clamp(2.0 - 3.0 * per * px, 0.0, 1.0);
    if (seen <= 0.0) {
        return 0.0;
    }
    return (noise(p * per) - 0.5) * seen;
}

// ---- patterns ----------------------------------------------------------------------------------------

struct Surface {
    color: vec3<f32>,
    normal: vec3<f32>,
    // how much it mirrors, seen square on, and how sharp (the exponent of its highlight)
    mirror: f32,
    sharp: f32,
};

// How much of a joint `wide` metres across shows `off` metres from its middle, spread over a pixel.
fn joint(off: f32, wide: f32, px: f32) -> f32 {
    let soft = max(px, 0.0005);
    return clamp((wide * 0.5 + soft * 0.5 - off) / soft, 0.0, 1.0) * min(1.0, wide / soft);
}

// Bricks of `size` (their joint in it) on a surface: x how much joint shows, y a number of its own
// for each brick. `lap` is how far each course is shifted over the one below (in bricks).
fn courses(at: vec2<f32>, size: vec2<f32>, wide: f32, lap: f32, px: f32) -> vec2<f32> {
    let row = floor(at.y / size.y);
    let along = at.x / size.x + lap * (row - 2.0 * floor(row * 0.5));
    let column = floor(along);
    let f = vec2<f32>(along - column, at.y / size.y - row);
    let off = (0.5 - abs(f - 0.5)) * size;
    let shows = max(joint(off.x, wide, px), joint(off.y, wide, px));
    return vec2<f32>(shows, chance(vec3<i32>(i32(column), i32(row), 7)));
}

fn pattern_of(kind: u32, along: u32, base: vec3<f32>, p: vec3<f32>, n: vec3<f32>, px: f32, whole: f32) -> Surface {
    var s: Surface;
    s.color = base;
    s.normal = n;
    s.mirror = 0.02;
    s.sharp = 12.0;
    // the axes on the surface: level along it, and up it
    var t = vec3<f32>(1.0, 0.0, 0.0);
    var b = vec3<f32>(0.0, 1.0, 0.0);
    if (length(n.xy) > 0.02) {
        t = normalize(vec3<f32>(-n.y, n.x, 0.0));
        b = cross(n, t);
    }
    let at = vec2<f32>(dot(p, t), dot(p, b));
    // how much a pattern of this size still shows
    let far = clamp(1.5 - px / 0.05, 0.0, 1.0);
    if (kind == BRICK) {
        let c = courses(at, vec2<f32>(0.22, 0.06), 0.01, 0.5, px);
        let own = mix(1.0, 0.78 + 0.44 * c.y, far * whole);
        let mortar = mix(base, vec3<f32>(0.42, 0.40, 0.37), 0.7) * (0.9 + 0.3 * grain(p, 300.0, px));
        let brick = base * own * (1.0 + 0.35 * grain(p, 60.0, px) + 0.2 * grain(p, 250.0, px));
        s.color = mix(brick, mortar, c.x * whole);
    } else if (kind == BLOCK) {
        let c = courses(at, vec2<f32>(0.9, 0.6), 0.004, 0.5, px);
        let own = mix(1.0, 0.95 + 0.1 * c.y, far * whole);
        s.color = mix(base * own * (1.0 + 0.1 * grain(p, 90.0, px)), base * 0.62, c.x * whole);
    } else if (kind == CONCRETE) {
        let clouds = 0.22 * grain(p, 0.9, px) + 0.14 * grain(p, 4.0, px) + 0.08 * grain(p, 40.0, px);
        // the small holes its air left
        let pore = smoothstep(0.80, 0.86, noise(p * 70.0)) * clamp(1.5 - px / 0.005, 0.0, 1.0);
        s.color = base * (1.0 + clouds) * (1.0 - 0.35 * pore);
    } else if (kind == TIMBER) {
        // stretched along the grain
        var q = p;
        if (along == 0u) { q.x = q.x * 0.06; } else if (along == 1u) { q.y = q.y * 0.06; } else { q.z = q.z * 0.06; }
        let bend = noise(q * 7.0) * 2.5 + noise(q * 23.0) * 0.6;
        let shows = clamp(1.6 - px / 0.012, 0.0, 1.0);
        let ring = 0.5 + 0.5 * sin((bend + (q.x + q.y + q.z) * 9.0) * 12.0);
        let dark = 0.30 * ring * ring * shows + 0.18 * (0.5 - grain(q, 160.0, px)) * shows;
        s.color = base * (1.1 - dark) * (1.0 + 0.25 * grain(q, 3.0, px));
        s.mirror = 0.03;
        s.sharp = 24.0;
    } else if (kind == METAL) {
        s.color = base * (1.0 + 0.06 * grain(p, 25.0, px));
        s.mirror = 0.28;
        s.sharp = 60.0;
    } else if (kind == GLASS) {
        s.color = base * 0.6;
        s.mirror = 0.10;
        s.sharp = 400.0;
    } else if (kind == PLASTER) {
        s.color = base * (1.0 + 0.05 * grain(p, 2.0, px) + 0.10 * grain(p, 220.0, px));
    } else if (kind == INSULATION) {
        s.color = base * (1.0 + 0.35 * grain(p, 35.0, px) + 0.30 * grain(p, 120.0, px));
    } else if (kind == ROOF_TILE) {
        let size = vec2<f32>(0.3, 0.34);
        let row = floor(at.y / size.y);
        let up = at.y / size.y - row;
        let turn = at.x / size.x * 6.2831853;
        // rounded across, and each course lying over the one below it
        let round = far * whole;
        s.normal = normalize(n + t * cos(turn) * 0.55 * round);
        let own = chance(vec3<i32>(i32(floor(at.x / size.x)), i32(row), 3));
        let under = smoothstep(0.86, 1.0, up) * round;
        s.color = base * mix(1.0, 0.85 + 0.3 * own, round) * (1.0 - 0.55 * under) * (0.92 + 0.08 * sin(turn));
        s.mirror = 0.04;
        s.sharp = 30.0;
    } else if (kind == TILE) {
        let c = courses(at, vec2<f32>(0.3, 0.3), 0.004, 0.0, px);
        s.color = mix(base * mix(1.0, 0.95 + 0.1 * c.y, far * whole), vec3<f32>(0.45), c.x * whole * 0.8);
        s.mirror = 0.06 * (1.0 - c.x);
        s.sharp = 150.0;
    } else if (kind == GRASS) {
        s.color = base * (1.0 + 0.5 * grain(p, 0.4, px) + 0.5 * grain(p, 9.0, px) + 0.9 * grain(p, 70.0, px));
    } else if (kind == SOIL) {
        s.color = base * (1.0 + 0.3 * grain(p, 0.7, px) + 0.4 * grain(p, 18.0, px) + 0.6 * grain(p, 110.0, px));
    } else if (kind == ROOFING) {
        // strips of a metre, lapped
        let row = floor(at.x);
        let lap = joint(0.5 - abs(at.x - row - 0.5), 0.02, px) * whole;
        s.color = base * (1.0 + 0.5 * grain(p, 260.0, px) + 0.12 * grain(p, 1.5, px)) * (1.0 - 0.3 * lap);
    } else if (kind == STONE) {
        let veins = abs(noise(p * 2.0 + vec3<f32>(noise(p * 5.0) * 1.5)) - 0.5);
        s.color = base * (0.94 + 0.12 * smoothstep(0.0, 0.08, veins) + 0.12 * grain(p, 14.0, px) + 0.12 * grain(p, 150.0, px));
        s.mirror = 0.04;
        s.sharp = 60.0;
    }
    return s;
}

// ---- light -------------------------------------------------------------------------------------------

fn towards_sun() -> vec3<f32> {
    return select(normalize(vec3<f32>(0.45, -0.35, 0.82)), u.sun.xyz, u.sun.w > 0.5);
}

// What is seen that way where no model is: the sky, whiter towards the horizon, and the ground.
fn sky(way: vec3<f32>) -> vec3<f32> {
    let up = way.z;
    let blue = mix(vec3<f32>(0.66, 0.76, 0.86), vec3<f32>(0.16, 0.34, 0.66), pow(clamp(up, 0.0, 1.0), 0.55));
    let ground = mix(vec3<f32>(0.50, 0.50, 0.47), vec3<f32>(0.36, 0.36, 0.33), clamp(-up * 2.0, 0.0, 1.0));
    return mix(ground, blue, smoothstep(-0.015, 0.015, up));
}

// The colour of a surface, in linear light, and how much it mirrors (what a glass pane shows more of).
fn lit_by_day(in: RenderedOut) -> vec4<f32> {
    let view = normalize(u.eye.xyz - in.world);
    let px = max(length(dpdx(in.lies)), length(dpdy(in.lies)));
    let bends = length(fwidth(in.normal));
    let long = length(in.normal);
    var n = view;
    if (long > 1e-6) {
        n = in.normal / long;
    }
    var base = to_linear(in.color.rgb);
    var kind = in.marks.y & 31u;
    if (in.look.x > 0.5) {
        base = unpacked(in.look.x);
        kind = 0u;
    }
    // on what is curved the joints would not meet: its colour, without them
    let whole = 1.0 - smoothstep(0.0005, 0.002, bends);
    var s = pattern_of(kind, in.marks.y >> 5u, base, in.lies, n, px, whole);
    n = s.normal;
    if (dot(n, view) < 0.0) {
        n = -n;
    }
    let sun = towards_sun();
    let faces = max(dot(n, sun), 0.0);
    // the light of the sky from above and of the ground from below (as much as `sunlit` in
    // blit.wgsl takes a surface in the shadow to keep)
    let above = 0.5 + 0.5 * n.z;
    let round = mix(vec3<f32>(0.34, 0.33, 0.31), vec3<f32>(0.50, 0.54, 0.60), above);
    let direct = vec3<f32>(0.66, 0.63, 0.57) * faces;
    var color = s.color * (round + direct);
    let glancing = pow(1.0 - clamp(dot(n, view), 0.0, 1.0), 5.0);
    let mirrors = s.mirror + (1.0 - s.mirror) * glancing * select(0.25, 1.0, kind == GLASS || kind == METAL) * step(0.03, s.mirror);
    var seen = sky(reflect(-view, n));
    if (kind == METAL) {
        // a metal mirrors in its own colour
        seen = seen * mix(s.color * 1.6, vec3<f32>(1.0), glancing);
    }
    color = mix(color, seen, mirrors);
    let shine = pow(max(dot(n, normalize(view + sun)), 0.0), s.sharp) * faces;
    color = color + vec3<f32>(1.0, 0.95, 0.85) * shine * min(s.mirror * 4.0, 0.9);
    color = faint(color, in.look);
    if ((in.marks.x & UNIT_SELECTED) != 0u) {
        color = selected(color);
    } else if ((in.marks.x & UNIT_HOVERED) != 0u) {
        color = hovered(color);
    }
    return vec4<f32>(color, mirrors);
}

@fragment
fn fs_rendered(in: RenderedOut) -> @location(0) vec4<f32> {
    let lit = lit_by_day(in);
    if (clipped(in.world) || in.color.a < 0.99) {
        discard;
    }
    return vec4<f32>(encode(lit.rgb), 1.0);
}

@fragment
fn fs_whole_rendered(in: RenderedOut) -> @location(0) vec4<f32> {
    return vec4<f32>(encode(lit_by_day(in).rgb), 1.0);
}

@fragment
fn fs_rendered_glass(in: RenderedOut) -> @location(0) vec4<f32> {
    let lit = lit_by_day(in);
    if (clipped(in.world) || in.color.a >= 0.99) {
        discard;
    }
    // what mirrors is seen through less
    return vec4<f32>(encode(lit.rgb), clamp(max(in.color.a, 0.12) + lit.a, 0.0, 1.0));
}

// ---- the sky behind the model --------------------------------------------------------------------------

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    var out: SkyOut;
    out.at = vec2<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0);
    out.clip = vec4<f32>(out.at, 0.0, 1.0);
    return out;
}

// (u.cap: across, u.clip_a, u.clip_b and u.clip_c: the view's directions, see `sky_uniforms`)
@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let way = normalize(u.clip_c.xyz + u.clip_a.xyz * in.at.x + u.clip_b.xyz * in.at.y);
    return vec4<f32>(encode(sky(way)), 1.0);
}
