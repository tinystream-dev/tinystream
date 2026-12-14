// SPDX-License-Identifier: AGPL-3.0-or-later
// Liquid glass: rounded boxes melted together into one shape, which bends what's behind it
// through a rounded rim, splits its colours there and catches the light.
// The look is after Liquid Glass UI's lenses (https://github.com/bilalgursen/liquid-glass).

const MOST: u32 = 8u;

struct Params {
    // The region read from the frame, in frame pixels: x, y, width, height.
    region: vec4<f32>,
    // Where the glass and its shadow are drawn, in frame pixels.
    area: vec4<f32>,
    frame: vec2<f32>,
    // How many frame pixels one blurred texel covers, and how many samples each axis takes.
    down: f32,
    taps: f32,
    // The blur's standard deviation, in blurred texels, and 0 for horizontal passes, 1 for vertical.
    sigma: f32,
    vertical: f32,
    count: f32,
    // How far apart boxes start melting together, in frame pixels.
    merge: f32,
    // How wide the rim is, how strongly it bends, and how far apart the colours split there.
    bezel: f32,
    refraction: f32,
    dispersion: f32,
    // 1 where the blurred backdrop shows, 0 for clear glass.
    frost: f32,
    saturate: f32,
    light: f32,
    shadow: f32,
    zoom: f32,
    tint: vec4<f32>,
    // Where the pointer is (frame pixels), how much the light leans to it, and frame pixels per
    // logical pixel.
    pointer: vec4<f32>,
    // Each box: x, y, width, height in frame pixels.
    boxes: array<vec4<f32>, MOST>,
    // Each box: how far its corners reach along each side, their exponent, how lifted it is, and
    // how much taller than wide it shows what's behind.
    shapes: array<vec4<f32>, MOST>,
    // 1 where the rim shows what's just past the edge, 0 where it bends only what's under it.
    beyond: f32,
    opacity: f32,
    // What it may bend, in frame pixels: left, top, right, bottom.
    within: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var linear: sampler;
@group(0) @binding(3) var blurred: texture_2d<f32>;

struct Full {
    @builtin(position) position: vec4<f32>,
}

@vertex
fn full_vs(@builtin(vertex_index) index: u32) -> Full {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return Full(vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0));
}

// The frame under the region, shrunk by `down` with a box filter (each bilinear tap averages 2×2).
@fragment
fn down_fs(input: Full) -> @location(0) vec4<f32> {
    let at = params.region.xy + input.position.xy * params.down;
    let n = i32(params.taps);
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < n; i++) {
        for (var j = 0; j < n; j++) {
            let offset = (vec2<f32>(f32(i), f32(j)) + 0.5) / params.taps - 0.5;
            // Only what `inside` lets the glass show goes into the blur.
            let tap = clamp(at + offset * params.down, params.within.xy + 0.5, params.within.zw - 0.5);
            sum += textureSampleLevel(source, linear, tap / params.frame, 0.0);
        }
    }
    return sum / f32(n * n);
}

@fragment
fn blur_fs(input: Full) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(source));
    let p = vec2<i32>(input.position.xy);
    let direction = select(vec2<i32>(1, 0), vec2<i32>(0, 1), params.vertical > 0.5);
    let reach = i32(ceil(params.sigma * 3.0));
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = -reach; i <= reach; i++) {
        let weight = exp(-f32(i * i) / (2.0 * params.sigma * params.sigma));
        let q = clamp(p + direction * i, vec2<i32>(0), size - 1);
        sum += textureLoad(source, q, 0) * weight;
        total += weight;
    }
    return sum / total;
}

struct Glass {
    @builtin(position) position: vec4<f32>,
}

@vertex
fn glass_vs(@builtin(vertex_index) index: u32) -> Glass {
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0),
    )[index];
    let at = params.area.xy + corner * params.area.zw;
    return Glass(vec4<f32>(at / params.frame * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0));
}

// How far outside a rounded box a point is (negative inside), with squircle-like corners.
fn rounded(p: vec2<f32>, box: vec4<f32>, shape: vec4<f32>) -> f32 {
    let half = box.zw * 0.5;
    let q = abs(p - box.xy - half) - half + shape.x;
    if q.x > 0.0 && q.y > 0.0 {
        return pow(pow(q.x, shape.y) + pow(q.y, shape.y), 1.0 / shape.y) - shape.x;
    }
    return max(q.x, q.y) - shape.x;
}

struct Field {
    distance: f32,
    // Blended from the boxes nearest: how lifted the glass is, the middle it magnifies around, how
    // thick it is (half its shorter side) and how much taller it shows what's behind.
    lift: f32,
    middle: vec2<f32>,
    thickness: f32,
    stretch: f32,
}

// Every box, melted together: a smooth minimum whose bridge reaches `merge` across gaps.
fn field(p: vec2<f32>) -> Field {
    var f = Field(1e9, 0.0, vec2<f32>(0.0), 0.0, 1.0);
    let k = max(params.merge, 1e-3);
    for (var i = 0u; i < u32(params.count); i++) {
        let box = params.boxes[i];
        let shape = params.shapes[i];
        let d = rounded(p, box, shape);
        let middle = box.xy + box.zw * 0.5;
        let thickness = min(box.z, box.w) * 0.5;
        if i == 0u {
            f = Field(d, shape.z, middle, thickness, shape.w);
            continue;
        }
        let h = clamp(0.5 + 0.5 * (d - f.distance) / k, 0.0, 1.0);
        f.distance = mix(d, f.distance, h) - k * h * (1.0 - h);
        f.lift = mix(shape.z, f.lift, h);
        f.middle = mix(middle, f.middle, h);
        f.thickness = mix(thickness, f.thickness, h);
        f.stretch = mix(shape.w, f.stretch, h);
    }
    return f;
}

// Past what it may bend, the pixels at its edge are drawn out instead.
fn inside(p: vec2<f32>) -> vec2<f32> {
    let low = max(params.within.xy, params.region.xy) + 0.5;
    let high = max(min(params.within.zw, params.region.xy + params.region.zw) - 0.5, low);
    return clamp(p, low, high) - params.region.xy;
}

fn sharp(p: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(source, linear, inside(p) / params.region.zw, 0.0).rgb;
}

// The blurred texels cover whole steps of `down`, a little past the region.
fn soft(p: vec2<f32>) -> vec3<f32> {
    let covered = vec2<f32>(textureDimensions(blurred, 0)) * params.down;
    return textureSampleLevel(blurred, linear, inside(p) / covered, 0.0).rgb;
}

fn behind(p: vec2<f32>, frost: f32) -> vec3<f32> {
    if frost <= 0.0 {
        return sharp(p);
    }
    return mix(sharp(p), soft(p), frost);
}

@fragment
fn glass_fs(input: Glass) -> @location(0) vec4<f32> {
    let p = input.position.xy;
    let scale = params.pointer.w;
    let f = field(p);
    let coverage = clamp(0.5 - f.distance, 0.0, 1.0);

    // A soft shadow below the shape, falling off wide so it doesn't hug the top/sides as a black line.
    let below = field(p - vec2<f32>(0.0, 7.0 * scale)).distance;
    let reach = 22.0 * scale;
    let fall = 1.0 - clamp(max(below, 0.0) / reach, 0.0, 1.0);
    let shade = params.shadow * fall * fall * fall * (1.0 - coverage);
    if coverage <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, shade * params.opacity);
    }

    let e = 0.75;
    let normal = normalize(vec2<f32>(
        field(p + vec2<f32>(e, 0.0)).distance - field(p - vec2<f32>(e, 0.0)).distance,
        field(p + vec2<f32>(0.0, e)).distance - field(p - vec2<f32>(0.0, e)).distance,
    ) + vec2<f32>(1e-6));
    let depth = max(-f.distance, 0.0);
    let lift = f.lift;
    let bezel = min(params.bezel * (1.0 + 0.35 * lift), f.thickness);
    let zoom = params.zoom + 0.14 * lift;
    let frost = params.frost * (1.0 - lift);

    // Magnified around the middle, then bent outwards through the rim: the rim curves away like a
    // quarter circle and shows what's just past the edge, drawn in and squeezed as it steepens. Or,
    // when it mustn't show past its edge, what's just inside it, stretched out to the edge.
    let base = f.middle + (p - f.middle) / vec2<f32>(zoom, zoom * f.stretch);
    var c: vec3<f32>;
    var u = 0.0;
    if bezel <= 0.0 || depth >= bezel {
        c = behind(base, frost);
    } else {
        u = 1.0 - depth / bezel;
        let incidence = asin(min(u, 0.999));
        let bend = tan(incidence - asin(sin(incidence) / 1.5)) * bezel * 1.2 * params.refraction;
        let split = params.dispersion;
        // Each colour bends its own way, and when it mustn't show past the edge each is kept inside.
        let bends = vec3<f32>(bend * (1.0 - split), bend, bend * (1.0 + split));
        var kept = bends;
        if params.beyond <= 0.0 {
            kept = depth * bends / (depth + bends + 1e-4);
        }
        c = vec3<f32>(
            behind(base + normal * kept.r, frost).r,
            behind(base + normal * kept.g, frost).g,
            behind(base + normal * kept.b, frost).b,
        );
    }

    let s = params.saturate;
    c = clamp(vec3<f32>(
        dot(c, vec3<f32>(0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s)),
        dot(c, vec3<f32>(0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s)),
        dot(c, vec3<f32>(0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s)),
    ), vec3<f32>(0.0), vec3<f32>(1.0));
    let tint = params.tint.a * (1.0 - 0.7 * lift);
    c = mix(c, params.tint.rgb, tint);
    // Subtle internal-reflection lift in the curved bevel so bent dark-mode edges catch the light.
    c = clamp(c + c * (0.22 * u * u), vec3<f32>(0.0), vec3<f32>(1.0));

    // Lit from the top left, leaning towards the pointer when there is one: two directional
    // crescents (primary catchlight and far-side caustic) across the curved bevel, plus a gentle
    // volumetric dome sheen so the glass reads as curved thickness even on a flat dark canvas.
    let towards = params.pointer.xy - p;
    let lean = params.pointer.z * clamp(1.0 - length(towards) / (600.0 * scale), 0.0, 1.0);
    let light = normalize(mix(vec2<f32>(-0.7071, -0.7071), normalize(towards + vec2<f32>(1e-4)), lean));
    let facing = dot(normal, light);
    let key = pow(max(facing, 0.0), 1.6);
    let back = pow(max(-facing, 0.0), 2.0);
    let edge = 1.0 - smoothstep(0.0, max(bezel * 0.22, 2.0 * scale), depth);
    let bevel_glow = u * u * (0.35 + 0.65 * u);
    let spec = edge * (0.04 + 0.76 * key + 0.36 * back) + bevel_glow * (0.04 + 0.26 * key + 0.14 * back);
    let dome = clamp(dot(normalize(p - f.middle + vec2<f32>(1e-4)), light) * 0.5 + 0.5, 0.0, 1.0);
    let sheen = 0.045 * dome * (1.0 - u * 0.5);
    let shine = params.light * (spec + sheen);
    c = mix(c, vec3<f32>(1.0), clamp(shine, 0.0, 1.0));

    return vec4<f32>(c * coverage, coverage + shade) * params.opacity;
}
