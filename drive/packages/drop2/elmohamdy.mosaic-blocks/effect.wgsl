// Elmohamdy Studio transition, generated from a recipe.
// Square blocks of the incoming shot arrive from the centre outward.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let c = (vec2<f32>(floor(uv.x * 16.0), floor(uv.y * 9.0)) + vec2<f32>(0.5)) / vec2<f32>(16.0, 9.0) - vec2<f32>(0.5);
    let order = clamp(length(c) * 1.9, 0.0, 1.0);
    return clamp((p * 1.12 - order) * 26.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
