// Elmohamdy Studio transition, generated from a recipe.
// The frame arrives in blocks, each one flipping in its own order.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let i = floor(uv.x * 14.0);
    let j = floor(uv.y * 14.0);
    let order = fract(sin(i * 12.9898 + j * 78.233) * 43758.5453);
    return clamp((p * 1.12 - order) * 22.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
