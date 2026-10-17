@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var lum16: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// 16 x 16 cells, each the mean of ln(Y + 1e-4) over an 8 x 8 grid of taps.
@fragment
fn cells(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let dim = vec2<f32>(textureDimensions(hdr));
    let keep = textureDimensions(lum16).x;
    let cell = floor(f.xy);
    var sum = 0.0;
    for (var y = 0; y < 8; y++) {
        for (var x = 0; x < 8; x++) {
            let uv = (cell + (vec2<f32>(f32(x), f32(y)) + 0.5) / 8.0) / 16.0;
            let c = textureLoad(hdr, vec2<i32>(min(uv * dim, dim - 1.0)), 0).rgb;
            sum += log(max(luma(max(c, vec3<f32>(0.0))), 0.0) + 1e-4);
        }
    }
    return vec4<f32>(sum / 64.0, f32(keep) * 0.0, 0.0, 1.0);
}

// exp of the mean of the 256 cells: the scene's log-average luminance.
@fragment
fn average(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    let keep = textureDimensions(hdr).x;
    var sum = 0.0;
    for (var y = 0; y < 16; y++) {
        for (var x = 0; x < 16; x++) {
            sum += textureLoad(lum16, vec2<i32>(x, y), 0).r;
        }
    }
    return vec4<f32>(exp(sum / 256.0), f32(keep) * 0.0, 0.0, 1.0);
}
