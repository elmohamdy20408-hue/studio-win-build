// Elmohamdy Studio transition, generated from a recipe.
// A soft hem drops down the frame with a slow wave in it.
// A wavy hem dropping down the frame.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let hem = p * 1.1 - 0.05 * sin(uv.x * 12.566370614);
    return clamp((hem - uv.y) * 60.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
