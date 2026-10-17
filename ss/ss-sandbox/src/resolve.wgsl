struct Mode { v: u32 }
@group(0) @binding(0) var rt0: texture_2d<f32>;
@group(0) @binding(1) var rt1: texture_2d<f32>;
@group(0) @binding(2) var rt2: texture_2d<f32>;
@group(0) @binding(3) var<uniform> mode: Mode;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(frag.xy);
    switch mode.v {
        case 1u: { return vec4<f32>(textureLoad(rt1, p, 0).rgb, 1.0); }
        case 2u: { return vec4<f32>(textureLoad(rt2, p, 0).rgb, 1.0); }
        case 3u: { return vec4<f32>(vec3<f32>(textureLoad(rt0, p, 0).a), 1.0); }
        default: { return vec4<f32>(textureLoad(rt0, p, 0).rgb, 1.0); }
    }
}
