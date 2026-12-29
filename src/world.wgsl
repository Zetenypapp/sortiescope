struct Eye { right: vec4f, up: vec4f, front: vec4f, sun: vec4f, ground: vec4f }
@group(0) @binding(0) var<uniform> e: Eye;

fn haze(v: vec3f) -> vec3f {
    let s = max(dot(v, e.sun.xyz), 0.0);
    return mix(vec3f(0.60, 0.69, 0.76), vec3f(0.93, 0.87, 0.79), pow(s, 5.0) * 0.7);
}

struct Sky { @builtin(position) at: vec4f, @location(0) q: vec2f }
@vertex fn sky_corner(@builtin(vertex_index) i: u32) -> Sky {
    let q = vec2f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return Sky(vec4f(q, 0.0, 1.0), q);
}

// The ground pattern repeats every 102.4 km, so it has to fit into that.
fn dice(q: vec2f) -> f32 { return fract(sin(dot(q, vec2f(12.99, 78.23))) * 43758.55); }
fn noise(p: vec2f, size: f32) -> f32 {
    let n = 102400.0 / size;
    let q = p / size;
    let i = floor(q);
    var f = q - i;
    f = f * f * (3.0 - 2.0 * f);
    let a = ((i % n) + n) % n;
    let b = (a + 1.0) % n;
    return mix(mix(dice(a), dice(vec2f(b.x, a.y)), f.x), mix(dice(vec2f(a.x, b.y)), dice(b), f.x), f.y);
}
fn lines(p: vec2f, size: f32, wide: vec2f) -> f32 {
    let d = abs(fract(p / size - 0.5) - 0.5) * size;
    let l = (1.0 - smoothstep(vec2f(0.0), wide * 1.4, d)) * (1.0 - smoothstep(vec2f(size * 0.015), vec2f(size * 0.08), wide));
    return max(l.x, l.y);
}

@fragment fn sky(s: Sky) -> @location(0) vec4f {
    let v = normalize(e.front.xyz + e.right.xyz * s.q.x * e.right.w + e.up.xyz * s.q.y * e.up.w);
    let far = haze(v);
    let sun = max(dot(v, e.sun.xyz), 0.0);
    let y = max(v.y, 0.0);
    var above = mix(far, vec3f(0.17, 0.31, 0.50), 1.0 - exp(-y * 3.4));
    above += vec3f(1.0, 0.9, 0.72) * (pow(sun, 900.0) * 2.0 + pow(sun, 40.0) * 0.22);
    // Flat ground: DCS doesn't share its landscape.
    let l = e.ground.y / max(-v.y, 1e-5);
    let p = e.ground.xz + v.xz * l;
    let wide = max(fwidth(p), vec2f(1e-4));
    let w = max(wide.x, wide.y);
    if (v.y > -1e-4) { return vec4f(above, 1.0); }
    var c = mix(vec3f(0.25, 0.31, 0.20), vec3f(0.36, 0.37, 0.25), noise(p, 3200.0));
    c = mix(c, vec3f(0.20, 0.27, 0.18), smoothstep(0.5, 0.75, noise(p + 700.0, 800.0)) * 0.8 * (1.0 - smoothstep(200.0, 800.0, w)));
    c *= 1.0 + (noise(p, 200.0) - 0.5) * 0.34 * (1.0 - smoothstep(50.0, 200.0, w));
    c *= 1.0 + (noise(p, 25.0) - 0.5) * 0.30 * (1.0 - smoothstep(6.0, 25.0, w));
    c *= 1.0 + (noise(p, 3.125) - 0.5) * 0.25 * (1.0 - smoothstep(0.8, 3.0, w));
    c *= vec3f(0.40, 0.46, 0.55) + vec3f(1.05, 0.96, 0.84) * e.sun.y;
    c = mix(c, vec3f(0.85, 0.89, 0.93), max(lines(p, 1024.0, wide) * 0.13, lines(p, 10240.0, wide * 1.6) * 0.26));
    let f = 1.0 - exp(-(l * l) / (e.sun.w * e.sun.w));
    return vec4f(mix(c, far, f), 1.0);
}

struct Point { @builtin(position) at: vec4f, @location(0) n: vec3f, @location(1) w: vec3f, @location(2) c: vec4f }
fn place(w: vec3f, n: vec3f, c: vec4f) -> Point {
    // Nearest is 1 and far away is 0: exact at every distance.
    return Point(vec4f(dot(w, e.right.xyz) / e.right.w, dot(w, e.up.xyz) / e.up.w, 1.0, dot(w, e.front.xyz)), n, w, c);
}
@vertex fn body(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec4f, @location(3) x: vec3f, @location(4) y: vec3f, @location(5) z: vec3f, @location(6) o: vec3f) -> Point {
    let m = mat3x3f(x, y, z);
    return place(m * p + o, m * n, c);
}
@vertex fn glow(@location(0) p: vec3f, @location(1) n: vec3f, @location(2) c: vec4f) -> Point { return place(p, n, c); }

@fragment fn solid(i: Point) -> @location(0) vec4f {
    let l = length(i.w);
    let v = i.w / l;
    var n = normalize(i.n);
    if (dot(n, v) > 0.0) { n = -n; }
    let light = max(dot(n, e.sun.xyz), 0.0);
    var c = i.c.rgb * (vec3f(0.40, 0.46, 0.55) * (0.78 + 0.22 * n.y) + vec3f(1.05, 0.96, 0.84) * light);
    c += pow(max(dot(reflect(v, n), e.sun.xyz), 0.0), 24.0) * vec3f(1.0, 0.92, 0.8) * 0.35;
    return vec4f(mix(c, haze(v), 0.8 * (1.0 - exp(-(l * l) / (e.sun.w * e.sun.w)))), 1.0);
}
@fragment fn shine(i: Point) -> @location(0) vec4f { return i.c; }

// Adds up many pictures that differ a little.
@group(0) @binding(0) var one: texture_2d<f32>;
@group(0) @binding(1) var<uniform> part: vec4f;
@vertex fn cover(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}
@fragment fn copy(@builtin(position) at: vec4f) -> @location(0) vec4f { return vec4f(textureLoad(one, vec2i(at.xy), 0).rgb * part.x, 1.0); }
