// Copies the resolved viewport frame into iced's render target, with the ambient shadows of
// the model and those of the sun where they are on.

struct BlitParams {
    // xy: top-left of the viewport in target pixels
    offset: vec4<f32>,
    // ambient shadows: x on (1), y parallel projection (1), z near and w far of the depth range
    ambient: vec4<f32>,
    // x: pixels a metre is at depth 1 (perspective) or anywhere (parallel), y: the reach of a
    // shadow (metres), z: how dark, w: the darkest
    reach: vec4<f32>,
    // the depth shading of point clouds: x on (1), y how strong, z the distance of the
    // neighbours it compares with (pixels)
    cloud: vec4<f32>,
    // the shadows of the sun: from the frame back to the world, and from the world to the view
    // from the sun
    back: mat4x4<f32>,
    from_sun: mat4x4<f32>,
    // xyz: towards the sun, w: on (1)
    sun: vec4<f32>,
    // x: the size of a texel of its depth (metres), y: how deep it looks (metres), z: the height
    // of the ground, w: the frame holds linear colours (1) or encoded ones (0)
    sun_view: vec4<f32>,
};

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var<uniform> blit: BlitParams;
// the depth of the model's opaque surfaces, drawn once more for the shadows
@group(0) @binding(2) var depth: texture_2d<f32>;
// the same with the points of the clouds drawn over it
@group(0) @binding(3) var cloud_depth: texture_2d<f32>;
// how far the opaque surfaces lie from the sun
@group(0) @binding(4) var sun_depth: texture_2d<f32>;
// WebGL 2 reads a depth only through a sampler that does not filter
@group(0) @binding(5) var pixels: sampler;

// The middle of a pixel of a texture of a size.
fn middle(p: vec2<i32>, size: vec2<u32>) -> vec2<f32> {
    return (vec2<f32>(p) + vec2<f32>(0.5)) / vec2<f32>(size);
}

fn depth_at(p: vec2<i32>) -> f32 {
    return textureSampleLevel(depth, pixels, middle(p, textureDimensions(depth)), 0.0).x;
}

fn cloud_depth_at(p: vec2<i32>) -> f32 {
    return textureSampleLevel(cloud_depth, pixels, middle(p, textureDimensions(cloud_depth)), 0.0).x;
}

fn sun_depth_at(p: vec2<i32>) -> f32 {
    return textureSampleLevel(sun_depth, pixels, middle(p, textureDimensions(sun_depth)), 0.0).x;
}

@vertex
fn vs_blit(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(i & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

// How far from the eye a depth lies (metres along the view).
fn distance_of(d: f32) -> f32 {
    if (blit.ambient.y > 0.5) {
        return d * blit.ambient.w;
    }
    return blit.ambient.z * blit.ambient.w / (blit.ambient.w - d * (blit.ambient.w - blit.ambient.z));
}

// A number between 0 and 1 of its own for each pixel, spread evenly over the pixels beside each other.
fn spread(p: vec2<i32>) -> f32 {
    return fract(52.9829189 * fract(dot(vec2<f32>(p), vec2<f32>(0.06711056, 0.00583715))));
}

// How much darker a surface is where it lies deeper than what is around it: in corners and under
// overhangs. Opposite points are taken in pairs, so a flat surface seen at a slant stays as it is.
// What stands further in front than a shadow reaches throws none: its pair says nothing.
fn shadow(p: vec2<i32>) -> f32 {
    let d = depth_at(p);
    if (d >= 1.0) {
        return 0.0;
    }
    let z = distance_of(d);
    var radius = blit.reach.x * blit.reach.y;
    if (blit.ambient.y < 0.5) {
        radius = radius / max(z, 1e-4);
    }
    radius = clamp(radius, 2.0, 48.0);
    let last = vec2<i32>(textureDimensions(depth)) - vec2<i32>(1, 1);
    // directions over half a turn, at distances spread over the reach and turned a little from one
    // pixel to the next, so the edge of a shadow fades instead of coming in steps; what is near
    // counts for more
    let own = spread(p);
    var sum = 0.0;
    var whole = 0.0;
    for (var k = 0; k < 24; k = k + 1) {
        let angle = (f32(k) + own) * 0.1308997;
        let t = 0.06 + 0.94 * fract((f32(k) + 0.5) * 0.6180340 + own);
        let step = round(vec2<f32>(cos(angle), sin(angle)) * radius * t);
        let a = (z - distance_of(depth_at(clamp(p + vec2<i32>(step), vec2<i32>(0, 0), last)))) / blit.reach.y;
        let b = (z - distance_of(depth_at(clamp(p - vec2<i32>(step), vec2<i32>(0, 0), last)))) / blit.reach.y;
        let counts = 1.15 - t;
        let says = 1.0 - smoothstep(1.0, 2.0, max(a, b));
        sum = sum + (clamp(a, -1.0, 1.0) + clamp(b, -1.0, 1.0)) * 0.5 * says * counts;
        whole = whole + counts;
    }
    return clamp((sum / whole - 0.02) * blit.reach.z, 0.0, blit.reach.w);
}

// How much darker a point of a cloud is where it lies behind the points around it (eye-dome
// lighting): the depth of a cloud shows in its edges, as its points are not lit.
fn dome(p: vec2<i32>, d: f32) -> f32 {
    let z = log2(distance_of(d));
    let last = vec2<i32>(textureDimensions(cloud_depth)) - vec2<i32>(1, 1);
    var sum = 0.0;
    for (var k = 0; k < 8; k = k + 1) {
        let angle = f32(k) * 0.7853982;
        let q = clamp(p + vec2<i32>(round(vec2<f32>(cos(angle), sin(angle)) * blit.cloud.z)), vec2<i32>(0, 0), last);
        let other = cloud_depth_at(q);
        // the background is no neighbour: an edge against it stays as it is
        if (other < 1.0) {
            sum = sum + max(0.0, z - log2(distance_of(other)));
        }
    }
    return 1.0 - exp(-sum / 8.0 * blit.cloud.y);
}

// The point of the world drawn at a pixel, at a depth.
fn world_at(p: vec2<i32>, d: f32) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(depth));
    let at = (vec2<f32>(p) + vec2<f32>(0.5)) / size;
    let h = blit.back * vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, d, 1.0);
    return h.xyz / h.w;
}

// The step along a surface from a pixel to the one beside it, on the side where the surface goes
// on (the nearer in depth).
fn step_along(p: vec2<i32>, d: f32, w: vec3<f32>, by: vec2<i32>) -> vec3<f32> {
    let last = vec2<i32>(textureDimensions(depth)) - vec2<i32>(1, 1);
    let a = clamp(p + by, vec2<i32>(0, 0), last);
    let b = clamp(p - by, vec2<i32>(0, 0), last);
    let da = depth_at(a);
    let db = depth_at(b);
    if (any(b == p) || abs(da - d) < abs(db - d)) {
        if (any(a != p)) {
            return world_at(a, da) - w;
        }
    }
    return w - world_at(b, db);
}

// How much light a pixel is left with where the sun does not reach it (1: it does). What faces
// away from the sun has no light of it to lose. Where nothing is drawn the ground is.
fn sunlit(p: vec2<i32>) -> f32 {
    let d = depth_at(p);
    let start = world_at(p, 0.0);
    var w = vec3<f32>(0.0);
    var n = vec3<f32>(0.0, 0.0, 1.0);
    if (d < 1.0) {
        w = world_at(p, d);
        n = cross(step_along(p, d, w, vec2<i32>(1, 0)), step_along(p, d, w, vec2<i32>(0, 1)));
        let long = length(n);
        if (long < 1e-12) {
            return 1.0;
        }
        n = n / long;
        if (dot(n, start - w) < 0.0) {
            n = -n;
        }
    } else {
        let ray = world_at(p, 0.999) - start;
        let t = (blit.sun_view.z - start.z) / ray.z;
        if (ray.z >= 0.0 || t <= 0.0) {
            return 1.0;
        }
        w = start + ray * t;
    }
    let faces = dot(n, blit.sun.xyz);
    if (faces < 0.02) {
        return 1.0;
    }
    // off the surface a little, or it would shade itself
    let c = blit.from_sun * vec4<f32>(w + n * blit.sun_view.x * 1.5, 1.0);
    if (abs(c.x) >= 1.0 || abs(c.y) >= 1.0) {
        return 1.0;
    }
    let size = vec2<i32>(textureDimensions(sun_depth));
    let at = vec2<i32>(floor(vec2<f32>(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5) * vec2<f32>(size)));
    let near = c.z - (0.002 + blit.sun_view.x * 0.5 / max(faces, 0.2)) / blit.sun_view.y;
    var hidden = 0.0;
    for (var i = -1; i <= 1; i = i + 1) {
        for (var k = -1; k <= 1; k = k + 1) {
            let q = clamp(at + vec2<i32>(i, k), vec2<i32>(0, 0), size - vec2<i32>(1, 1));
            let other = sun_depth_at(q);
            if (other < 1.0 && other < near) {
                hidden = hidden + 1.0 / 9.0;
            }
        }
    }
    // the light without the sun over that with it, as `shade` in scene.wgsl has them
    let left = mix(1.0, 0.46 / (0.46 + 0.55 * faces), hidden);
    return select(pow(left, 1.0 / 2.2), left, blit.sun_view.w > 0.5);
}

@fragment
fn fs_blit(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(floor(pos.xy - blit.offset.xy));
    let color = textureLoad(frame, p, 0);
    // a point of a cloud lies in front of the surfaces at its pixel
    var point = false;
    if (blit.cloud.x > 0.5) {
        let d = cloud_depth_at(p);
        point = d < 1.0 && d < depth_at(p);
        if (point) {
            return vec4<f32>(color.rgb * (1.0 - dome(p, d)), color.a);
        }
    }
    var light = 1.0;
    if (blit.sun.w > 0.5) {
        light = sunlit(p);
    }
    if (blit.ambient.x > 0.5) {
        light = light * (1.0 - shadow(p));
    }
    return vec4<f32>(color.rgb * light, color.a);
}
