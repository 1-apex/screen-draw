// Every pixel in the app comes from this one shader: antialiased shapes described by signed distance,
// and pictures from two textures, all drawn as instanced quads.

@group(0) @binding(0) var<uniform> viewport: vec4f;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var icons: texture_2d_array<f32>; // premultiplied
@group(0) @binding(3) var glyphs: texture_2d<f32>;      // how much of each pixel a letter covers

// Must match shape.rs. params.w also holds the blend mode, times 10.
const RECT = 1.0;
const ARC = 2.0;
const IMAGE = 3.0;
const GLYPH = 4.0;

struct Shape {
    @location(0) geo: vec4f,    // line: both end points. arc: center, radius. others: center, half size
    @location(1) params: vec4f, // radius, outline width (0 = filled), softness in px, kind
    @location(2) start: vec4f,  // gradient, top left
    @location(3) end: vec4f,    // gradient, bottom right
    @location(4) extra: vec4f,  // arc: middle angle, half opening. image: layer. glyph: corner, size
};

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) pos: vec2f,
    @location(1) @interpolate(flat) geo: vec4f,
    @location(2) @interpolate(flat) params: vec4f,
    @location(3) color: vec4f,
    @location(4) @interpolate(flat) extra: vec4f,
};

@vertex
fn vs(@builtin(vertex_index) i: u32, s: Shape) -> Varying {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u));
    let kind = s.params.w % 10.0;
    var grow = s.params.y * 0.5 + max(s.params.z, 1.0) + 1.0;
    var lo = min(s.geo.xy, s.geo.zw) - s.params.x;
    var hi = max(s.geo.xy, s.geo.zw) + s.params.x;
    if kind == ARC {
        lo = s.geo.xy - s.geo.z - s.params.x;
        hi = s.geo.xy + s.geo.z + s.params.x;
    } else if kind >= RECT {
        lo = s.geo.xy - s.geo.zw;
        hi = s.geo.xy + s.geo.zw;
    }
    if kind >= IMAGE {
        grow = 0.0;
    }
    let pos = mix(lo - grow, hi + grow, corner);
    var out: Varying;
    out.clip = vec4f(pos.x / viewport.x * 2.0 - 1.0, 1.0 - pos.y / viewport.y * 2.0, 0.0, 1.0);
    out.pos = pos;
    out.geo = s.geo;
    out.params = s.params;
    out.color = mix(s.start, s.end, (corner.x + corner.y) * 0.5);
    out.extra = s.extra;
    return out;
}

@fragment
fn fs(v: Varying) -> @location(0) vec4f {
    let kind = v.params.w % 10.0;
    let p = v.pos - v.geo.xy;
    var d: f32;
    if kind >= IMAGE {
        let uv = p / v.geo.zw * 0.5 + 0.5;
        if kind == GLYPH {
            let size = vec2f(textureDimensions(glyphs));
            let a = v.color.a * textureSampleLevel(glyphs, smooth_sampler, (v.extra.xy + uv * v.extra.zw) / size, 0.0).r;
            return vec4f(v.color.rgb * a, a);
        }
        let detail = log2(f32(textureDimensions(icons).x) / max(v.geo.z * 2.0, 1.0));
        return textureSampleLevel(icons, smooth_sampler, uv, i32(v.extra.x), max(detail, 0.0)) * v.color.a;
    } else if kind == ARC {
        let axis = vec2f(cos(v.extra.x), sin(v.extra.x));
        let q = vec2f(abs(p.y * axis.x - p.x * axis.y), dot(p, axis));
        let end = vec2f(sin(v.extra.y), cos(v.extra.y));
        if end.y * q.x > end.x * q.y {
            d = length(q - end * v.geo.z) - v.params.x;
        } else {
            d = abs(length(p) - v.geo.z) - v.params.x;
        }
    } else if kind == RECT {
        let q = abs(p) - v.geo.zw + v.params.x;
        d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - v.params.x;
    } else {
        let ba = v.geo.zw - v.geo.xy;
        let h = clamp(dot(p, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
        d = length(p - ba * h) - v.params.x;
    }
    if v.params.y > 0.0 {
        d = abs(d) - v.params.y * 0.5;
    }
    var cover = clamp(0.5 - d / max(v.params.z, 1.0), 0.0, 1.0);
    if v.params.z > 1.0 {
        cover = cover * cover * (3.0 - 2.0 * cover);
    }
    let a = v.color.a * cover;
    return vec4f(v.color.rgb * a, a); // premultiplied, as the compositor expects
}
