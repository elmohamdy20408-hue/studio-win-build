// Elmohamdy Studio transition, generated from a recipe.
// The frame arrives from its edges inward, ring by ring, until the middle fills.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let ring = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y)) * 2.0;
    let order = 1.0 - ring;
    return clamp((p * 1.05 - order) * 40.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
