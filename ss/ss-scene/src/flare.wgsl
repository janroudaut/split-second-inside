struct U {
    a: vec4<f32>,
    b: vec4<f32>,
    tap: array<vec4<f32>, 7>,
    col: array<vec4<f32>, 7>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) rot: vec2<f32>,
};

fn corner(i: u32) -> vec2<f32> {
    return vec2(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
}

// LensFlare_Aberration_Pass1/Pass2 vertex shaders (blocks 0x28ba274a, 0xb1b376f0): the quad's centred coordinates turned by minus (pass 1) or plus
// (pass 2) kFlarePosAngle.w; u.a = (sun uv, angle, +-0.159155).
@vertex
fn vs_ghost(@builtin(vertex_index) i: u32) -> VOut {
    let p = corner(i);
    let c = vec2(p.x * 0.5, -p.y * 0.5);
    let th = fract(u.a.z * u.a.w + 0.5) * 6.28319 - 3.14159;
    let s = sin(th);
    let k = cos(th);
    var o: VOut;
    o.clip = vec4(p, 0.0, 1.0);
    o.rot = vec2(c.x * k - c.y * s, c.x * s + c.y * k) + 0.5;
    o.uv = c;
    return o;
}

// Pixel shaders of the two aberration passes: seven taps of the source, each scaled about the sun's uv by 1 + separation x distance, tinted and
// weighted (the weights and scales are folded on the CPU, see `ghosts`); pass 1 multiplies by the radial mask 1 - saturate(|c| mul + add).
@fragment
fn fs_ghost(v: VOut) -> @location(0) vec4<f32> {
    let sun = u.a.xy;
    var sum = vec3(0.0);
    for (var k = 0; k < 7; k = k + 1) {
        let uv = sun + u.tap[k].xy * (v.rot - sun);
        sum = sum + textureSampleLevel(src, samp, uv, 0.0).rgb * u.col[k].rgb;
    }
    let m = select(1.0, 1.0 - clamp(length(v.uv) * u.b.x + u.b.y, 0.0, 1.0), u.b.z > 0.5);
    return vec4(sum * m, 1.0);
}

@vertex
fn vs_quad(@builtin(vertex_index) i: u32) -> VOut {
    let p = corner(i);
    var o: VOut;
    o.clip = vec4(p, 0.0, 1.0);
    o.uv = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    o.rot = o.uv;
    return o;
}

// LensFlare_Downsample_Threshold (block 0x7bec527f): 1 - saturate(|centre offset| mul + add), blended as destination x source colour.
@fragment
fn fs_mask(v: VOut) -> @location(0) vec4<f32> {
    let m = 1.0 - clamp(length(v.uv - 0.5) * u.b.x + u.b.y, 0.0, 1.0);
    return vec4(m);
}

// 13 taps one texel apart along u.a.xy with the weights of `blur_weights` in u.col[0..7].x (centre first).
@fragment
fn fs_blur(v: VOut) -> @location(0) vec4<f32> {
    var sum = vec4(0.0);
    for (var k = -6; k <= 6; k = k + 1) {
        sum = sum + textureSampleLevel(src, samp, v.uv + u.a.xy * f32(k), 0.0) * u.col[abs(k)].x;
    }
    return sum;
}

// LensFlare_FinalBlend (block 0x384f9484): scene + flare x kExposure, skipped under 1/255; added onto the colour target.
@fragment
fn fs_final(v: VOut) -> @location(0) vec4<f32> {
    let f = textureSampleLevel(src, samp, v.uv, 0.0).rgb * u.a.x;
    if (f.x + f.y + f.z - 0.00392157 < 0.0) {
        discard;
    }
    return vec4(f, 0.0);
}
