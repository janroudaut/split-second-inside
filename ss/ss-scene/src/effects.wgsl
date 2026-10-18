struct U {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
    d: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var src2: texture_2d<f32>;
@group(0) @binding(3) var depth_lin: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let p = vec2(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.clip = vec4(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2(p.x, 1.0 - p.y);
    return o;
}

@fragment
fn fs_copy(v: VOut) -> @location(0) vec4<f32> {
    return textureSampleLevel(src, samp, v.uv, 0.0);
}

// Separable 9-tap blur; u.a.xy = step in uv per tap.
@fragment
fn fs_blur(v: VOut) -> @location(0) vec4<f32> {
    var w = array<f32, 5>(0.2270270, 0.1945946, 0.1216216, 0.0540541, 0.0162162);
    var c = textureSampleLevel(src, samp, v.uv, 0.0) * w[0];
    for (var k = 1; k < 5; k = k + 1) {
        let o = u.a.xy * f32(k);
        c = c + (textureSampleLevel(src, samp, v.uv + o, 0.0) + textureSampleLevel(src, samp, v.uv - o, 0.0)) * w[k];
    }
    return c;
}

// dof_24bit (0x08a0b486): t = sat((z - c100.yz) * c101.yz); blend = max(t.x, t.y) * c101.x; out = mix(scene, blurred, blend).
// u.a = (c101.x, c101.y, c101.z, 0), u.b = (c100.y, c100.z, projection 1/m14, -m10/m14).
@fragment
fn fs_dof(v: VOut) -> @location(0) vec4<f32> {
    let d = textureLoad(depth_lin, vec2<i32>(v.clip.xy), 0).x;
    let z = 1.0 / (d * u.b.z + u.b.w);
    let t = clamp((vec2(z) - u.b.xy) * u.a.yz, vec2(0.0), vec2(1.0));
    let blend = max(t.x, t.y) * u.a.x;
    let scene = textureSampleLevel(src, samp, v.uv, 0.0);
    let blur = textureSampleLevel(src2, samp, v.uv, 0.0);
    return vec4(mix(scene.rgb, blur.rgb, blend), scene.a);
}

// SimpleMotionBlur (0xd6081d7e): the vertex shader's four tap points and the pixel shader's weighted average, evaluated per pixel.
// u.a = cameraVelocity (c69), u.b = (depthScale, focus uv x, focus uv y, lateralScale), u.c = (zBufferScale c100.xyz, 0), u.d = (width, height, 1/m14, -m10/m14).
fn tap_points(uv: vec2<f32>) -> array<vec2<f32>, 4> {
    let a = 1.0 - u.a.z * u.b.x * u.a.w;
    let la = log2(max(a, 1e-4));
    let focus = u.b.yz;
    let off = uv - focus;
    let lat = vec2(u.a.x * u.b.w / u.d.x, -u.a.y * u.b.w / u.d.y);
    var p: array<vec2<f32>, 4>;
    p[0] = exp2(la * -1.25) * off + focus - lat;
    p[1] = exp2(la * 1.5625) * off + focus - 0.5 * lat;
    p[2] = exp2(la * -1.953125) * off + focus + 0.5 * lat;
    p[3] = exp2(la * 2.44140625) * off + focus + lat;
    return p;
}

@fragment
fn fs_mb(v: VOut) -> @location(0) vec4<f32> {
    let uv = v.uv;
    let dpx = textureLoad(depth_lin, vec2<i32>(v.clip.xy), 0).x;
    let depth_n = clamp((dpx * u.c.x + u.c.y) * u.c.z, 0.0, 1.0);
    let pts = tap_points(uv);
    var sum = vec4(0.0);
    for (var k = 0; k < 4; k = k + 1) {
        // the source alpha of the exe's frame is not reproduced: every tap counts as alpha 1
        let w = clamp(1.0 - depth_n, 0.0, 1.0);
        sum = sum + textureSampleLevel(src, samp, uv + w * (pts[k] - uv), 0.0);
    }
    return vec4((sum * 0.25).rgb, textureSampleLevel(src, samp, uv, 0.0).a);
}
