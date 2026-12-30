// Every pixel in the app comes from this one pipeline: antialiased capsules and rounded rectangles,
// described by signed distance and drawn as instanced quads.

@group(0) @binding(0) var<uniform> viewport: vec4f;

struct Shape {
    @location(0) geo: vec4f,    // capsule: both end points. rounded rect: centre, half size
    @location(1) params: vec4f, // radius, outline width (0 = filled), softness in px, kind (% 10: 1 = rect)
    @location(2) start: vec4f, // gradient, top left
    @location(3) end: vec4f,   // gradient, bottom right
};

struct Varying {
    @builtin(position) clip: vec4f,
    @location(0) pos: vec2f,
    @location(1) @interpolate(flat) geo: vec4f,
    @location(2) @interpolate(flat) params: vec4f,
    @location(3) color: vec4f,
};

@vertex
fn vs(@builtin(vertex_index) i: u32, s: Shape) -> Varying {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u));
    let grow = s.params.y * 0.5 + max(s.params.z, 1.0) + 1.0;
    var lo = min(s.geo.xy, s.geo.zw) - s.params.x;
    var hi = max(s.geo.xy, s.geo.zw) + s.params.x;
    if s.params.w % 10.0 == 1.0 {
        lo = s.geo.xy - s.geo.zw;
        hi = s.geo.xy + s.geo.zw;
    }
    let pos = mix(lo - grow, hi + grow, corner);
    var out: Varying;
    out.clip = vec4f(pos.x / viewport.x * 2.0 - 1.0, 1.0 - pos.y / viewport.y * 2.0, 0.0, 1.0);
    out.pos = pos;
    out.geo = s.geo;
    out.params = s.params;
    out.color = mix(s.start, s.end, (corner.x + corner.y) * 0.5);
    return out;
}

@fragment
fn fs(v: Varying) -> @location(0) vec4f {
    var d: f32;
    if v.params.w % 10.0 == 1.0 {
        let q = abs(v.pos - v.geo.xy) - v.geo.zw + v.params.x;
        d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - v.params.x;
    } else {
        let pa = v.pos - v.geo.xy;
        let ba = v.geo.zw - v.geo.xy;
        let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
        d = length(pa - ba * h) - v.params.x;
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
