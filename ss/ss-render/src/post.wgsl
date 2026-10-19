struct Params { c: array<vec4<f32>, 16> };
struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@group(0) @binding(0) var<uniform> u: Params;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var tex_a: texture_2d<f32>;
@group(0) @binding(3) var tex_b: texture_2d<f32>;
@group(0) @binding(4) var lum_a: texture_2d<f32>;
@group(0) @binding(5) var lum_b: texture_2d<f32>;

override FILMIC: bool = false;
override BLOOM: bool = false;
override GAMMA: bool = false;
override UNPACK: bool = false;

const LW = vec3<f32>(0.2125, 0.7154, 0.0721);
const LOG_BIAS: f32 = 9.21034;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return VsOut(vec4<f32>(p, 0.0, 1.0), vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5));
}

fn tap(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(t, samp, uv, 0.0);
}

fn point(t: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    let d = vec2<i32>(textureDimensions(t));
    return textureLoad(t, clamp(vec2<i32>(floor(uv * vec2<f32>(d))), vec2<i32>(0), d - vec2<i32>(1)), 0);
}

fn centre(t: texture_2d<f32>) -> f32 {
    return textureLoad(t, vec2<i32>(textureDimensions(t) / 2u), 0).x;
}

fn exposure(l: f32) -> f32 {
    return u.c[0].y * (u.c[0].x * l - 1.0) + 1.0;
}

@fragment
fn fs_copy(in: VsOut) -> @location(0) vec4<f32> {
    let v = tap(tex_a, in.uv);
    if UNPACK {
        return vec4<f32>(0.5 * v.rgb / (vec3<f32>(1.0001) - v.rgb), v.a);
    }
    return v;
}

@fragment
fn fs_gauss(in: VsOut) -> @location(0) vec4<f32> {
    var acc = vec4<f32>(0.0);
    for (var i = 0u; i < 13u; i++) {
        acc += tap(tex_a, in.uv + u.c[i].xy) * u.c[i].z;
    }
    return acc;
}

@fragment
fn fs_log_lum(in: VsOut) -> @location(0) vec4<f32> {
    let uv = u.c[3].xy + in.uv * u.c[3].zw;
    let s = point(tex_a, uv + u.c[0].xy) + point(tex_a, uv + u.c[0].zw)
        + point(tex_a, uv + u.c[1].xy) + point(tex_a, uv + u.c[1].zw);
    let y = clamp(dot(s.rgb * 0.25, LW), u.c[2].x, u.c[2].y);
    return vec4<f32>(log(y + 0.0001) + LOG_BIAS, 0.0, 0.0, 1.0);
}

@fragment
fn fs_lum_box(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.pos.xy);
    let hi = vec2<i32>(textureDimensions(lum_a)) - vec2<i32>(1);
    let d = vec2<i32>(u.c[0].xy);
    var acc = 0.0;
    for (var i = -6; i <= 6; i++) {
        acc += textureLoad(lum_a, clamp(px + d * i, vec2<i32>(0), hi), 0).x;
    }
    return vec4<f32>(acc / 13.0, 0.0, 0.0, 1.0);
}

@fragment
fn fs_exp_lum(in: VsOut) -> @location(0) vec4<f32> {
    let px = vec2<i32>(in.pos.xy);
    let x = textureLoad(lum_a, px, 0).x;
    let last = textureLoad(lum_b, px, 0).x;
    let target_l = log(0.5 + u.c[0].y * (exp(x - LOG_BIAS) - 0.5));
    var cur = LOG_BIAS;
    if last > 0.0001 {
        cur = -log(last);
    }
    let adapted = exp(cur + u.c[0].x * (target_l - cur));
    let s = clamp(adapted * u.c[1].x + u.c[1].y, 0.0, 1.0);
    var out = 10000.0;
    if s > 0.0001 {
        out = 1.0 / s;
    }
    return vec4<f32>(out, 0.0, 0.0, 1.0);
}

@fragment
fn fs_bright(in: VsOut) -> @location(0) vec4<f32> {
    let c = tap(tex_a, in.uv).rgb * exposure(centre(lum_a));
    let y = max(dot(c, LW), 0.0001);
    let t = y - u.c[0].z;
    var rgb = vec3<f32>(0.0);
    if t >= 0.0 {
        rgb = c * t / y * u.c[1].rgb;
    }
    return vec4<f32>(rgb, 1.0);
}

@fragment
fn fs_tonemap(in: VsOut) -> @location(0) vec4<f32> {
    let v = tap(tex_a, in.uv);
    var c = v.rgb * exposure(centre(lum_a));
    let y = dot(c, LW);
    if FILMIC {
        let yg = pow(y, u.c[0].z);
        c = c * (u.c[1].x * yg / (yg + u.c[0].w) / y);
    } else {
        c = c * ((1.0 + y / u.c[0].z) / (1.0 + y));
    }
    if BLOOM {
        let q = pow(tap(tex_b, in.uv).rgb, vec3<f32>(u.c[2].x));
        c = c * (1.0 - clamp(q, vec3<f32>(0.0), vec3<f32>(1.0))) + q;
    }
    if GAMMA {
        let k = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
        c = select(1.055 * pow(k, vec3<f32>(1.0 / 2.4)) - 0.055, 12.92 * k, k <= vec3<f32>(0.0031308));
    }
    return vec4<f32>(c, v.a);
}

@fragment
fn fs_cube_blend(in: VsOut) -> @location(0) vec4<f32> {
    let a = tap(tex_a, in.uv).rgb;
    let b = tap(tex_b, in.uv).rgb;
    return vec4<f32>(a + u.c[0].x * (b - a), 1.0);
}

fn smooth_ramp(t: f32) -> f32 {
    return (3.0 - 2.0 * t) * t * t;
}

@fragment
fn fs_grade(in: VsOut) -> @location(0) vec4<f32> {
    let s0 = tap(tex_a, in.uv);
    let src = clamp(s0.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let slice_tc = u.c[0].z;
    let sc = u.c[1].x;
    let bs = src.b * sc;
    let f = fract(bs / slice_tc);
    let k = bs - f * slice_tc;
    let uc = src.r * sc * slice_tc + k + u.c[0].w;
    let v = src.g * sc;
    let lo = tap(tex_b, vec2<f32>(uc, v)).rgb;
    let hi = tap(tex_b, vec2<f32>(uc + slice_tc, v)).rgb;
    let cubed = src + u.c[0].x * (mix(lo, hi, f) - src);
    let tinted = mix(cubed, u.c[2].rgb, u.c[2].w);
    var s = 1.0;
    if u.c[3].x > 0.0 {
        let t = clamp((in.uv.y - u.c[6].y) / u.c[6].w / u.c[3].x, 0.0, 1.0);
        s = pow(smooth_ramp(t), u.c[3].y);
    }
    let graded = mix(tinted, cubed, s);
    let p = ((in.uv - u.c[6].xy) / u.c[6].zw - vec2<f32>(0.5)) * u.c[5].xy;
    let w = smooth_ramp(clamp((length(p) - u.c[5].z) / (u.c[5].w - u.c[5].z), 0.0, 1.0));
    return vec4<f32>(mix(graded, u.c[4].rgb, w), 1.0);
}
