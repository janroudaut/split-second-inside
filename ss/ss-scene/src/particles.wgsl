struct U {
    vp: mat4x4<f32>,
    right: vec4<f32>,
    up: vec4<f32>,
    fwd: vec4<f32>,
    depth: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var depth_lin: texture_2d<f32>;

struct Inst {
    @location(0) pos_rot: vec4<f32>,
    @location(1) size_soft_kind: vec4<f32>,
    @location(2) color_alpha: vec4<f32>,
    @location(3) vel: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) c: vec2<f32>,
    @location(1) color_alpha: vec4<f32>,
    @location(2) soft: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) vi: u32, i: Inst) -> VOut {
    var corners = array<vec2<f32>, 6>(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0));
    let c = corners[vi];
    let size = i.size_soft_kind.xy;
    var world: vec3<f32>;
    if (i.size_soft_kind.w > 1.5) {
        let sv = vec2(dot(i.vel.xyz, u.right.xyz), dot(i.vel.xyz, u.up.xyz));
        let l = length(sv);
        let ya = select(vec2(0.0, 1.0), sv / max(l, 1e-6), l > 1e-4);
        let xa = vec2(ya.y, -ya.x);
        let q = (xa * (c.x * size.x) + ya * (c.y * size.y)) * 0.5;
        world = i.pos_rot.xyz + u.right.xyz * q.x + u.up.xyz * q.y;
    } else if (i.size_soft_kind.w > 0.5) {
        var a = i.vel.xyz;
        let l = length(a);
        a = select(u.up.xyz, a / max(l, 1e-6), l > 1e-4);
        var s = cross(a, u.fwd.xyz);
        s = s / max(length(s), 1e-6);
        world = i.pos_rot.xyz + a * (c.y * size.y * 0.5) + s * (c.x * size.x * 0.5);
    } else {
        let sr = sin(i.pos_rot.w);
        let cr = cos(i.pos_rot.w);
        let q = vec2(c.x * cr - c.y * sr, c.x * sr + c.y * cr) * 0.5 * size;
        world = i.pos_rot.xyz + u.right.xyz * q.x + u.up.xyz * q.y;
    }
    var o: VOut;
    o.clip = u.vp * vec4(world, 1.0);
    o.c = c;
    o.color_alpha = i.color_alpha;
    o.soft = vec2(i.size_soft_kind.z, max(size.x, size.y));
    return o;
}

@fragment
fn fs(v: VOut) -> @location(0) vec4<f32> {
    let r2 = dot(v.c, v.c);
    var a = exp(-3.0 * r2) * (1.0 - smoothstep(0.7, 1.0, sqrt(r2)));
    if (v.soft.x > 0.0) {
        let d = textureLoad(depth_lin, vec2<i32>(v.clip.xy), 0).x;
        let z_scene = 1.0 / (d * u.depth.x + u.depth.y);
        a = a * clamp((z_scene - v.clip.w) / max(v.soft.x * v.soft.y, 1e-3), 0.0, 1.0);
    }
    let al = a * v.color_alpha.a;
    return vec4(v.color_alpha.rgb * al, al);
}
