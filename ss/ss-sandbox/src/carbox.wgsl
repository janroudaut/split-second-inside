struct U { mvp: mat4x4<f32>, half: vec4<f32>, center: vec4<f32>, color: vec4<f32> }
@group(0) @binding(0) var<uniform> u: U;

const CORNERS = array<vec3<f32>, 8>(
    vec3(-1.0, -1.0, -1.0), vec3(1.0, -1.0, -1.0), vec3(1.0, 1.0, -1.0), vec3(-1.0, 1.0, -1.0),
    vec3(-1.0, -1.0, 1.0), vec3(1.0, -1.0, 1.0), vec3(1.0, 1.0, 1.0), vec3(-1.0, 1.0, 1.0));
const TRIS = array<u32, 36>(0u,2u,1u, 0u,3u,2u, 4u,5u,6u, 4u,6u,7u, 0u,1u,5u, 0u,5u,4u, 3u,7u,6u, 3u,6u,2u, 0u,4u,7u, 0u,7u,3u, 1u,2u,6u, 1u,6u,5u);

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let c = CORNERS[TRIS[i]];
    return u.mvp * vec4<f32>(u.center.xyz + c * u.half.xyz, 1.0);
}

struct Out { @location(0) a: vec4<f32>, @location(1) b: vec4<f32>, @location(2) c: vec4<f32> }

@fragment
fn fs() -> Out {
    return Out(u.color, vec4<f32>(0.0), vec4<f32>(0.0));
}
