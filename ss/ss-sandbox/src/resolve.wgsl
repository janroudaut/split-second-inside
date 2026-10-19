struct Mode { v: u32, key: f32 }
@group(0) @binding(0) var rt0: texture_2d<f32>;
@group(0) @binding(1) var rt1: texture_2d<f32>;
@group(0) @binding(2) var rt2: texture_2d<f32>;
@group(0) @binding(3) var<uniform> mode: Mode;
@group(0) @binding(4) var hdr: texture_2d<f32>;
@group(0) @binding(5) var avg: texture_2d<f32>;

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
        case 4u: {
            let l = clamp(textureLoad(avg, vec2<i32>(0, 0), 0).r, 0.045, 5.0);
            let c = max(textureLoad(hdr, p, 0).rgb, vec3<f32>(0.0)) * (mode.key / l);
            return vec4<f32>(pow(c * (vec3<f32>(1.0) + c) / (vec3<f32>(1.0) + c), vec3<f32>(1.0 / 2.2)), 1.0);
        }
        case 6u: {
            let c = max(textureLoad(hdr, p, 0).rgb, vec3<f32>(0.0)) * mode.key;
            return vec4<f32>(pow(c * (vec3<f32>(1.0) + c) / (vec3<f32>(1.0) + c), vec3<f32>(1.0 / 2.2)), 1.0);
        }
        case 5u: { return vec4<f32>(min(textureLoad(rt0, p, 0).rgb + max(textureLoad(hdr, p, 0).rgb, vec3<f32>(0.0)), vec3<f32>(1.0)), 1.0); }
        case 3u: { return vec4<f32>(vec3<f32>(textureLoad(rt0, p, 0).a), 1.0); }
        default: { return vec4<f32>(textureLoad(rt0, p, 0).rgb, 1.0); }
    }
}
