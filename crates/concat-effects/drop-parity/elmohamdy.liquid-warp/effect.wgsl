// Elmohamdy Studio transition, generated from a recipe.
// A rippling edge runs down the frame, the boundary itself bending as it goes.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let wob = 0.06 * sin(uv.x * 7.0 + p * 6.0) + 0.03 * sin(uv.x * 19.0);
    let edge = p * 1.15 - 0.08 + wob;
    return clamp((edge - uv.y) * 45.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
