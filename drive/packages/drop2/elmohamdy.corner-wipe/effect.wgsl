// Elmohamdy Studio transition, generated from a recipe.
// A diagonal edge crosses the frame from the top left corner.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let order = (uv.x + (1.0 - uv.y)) * 0.5;
    return clamp((p * 1.05 - order) * 40.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
