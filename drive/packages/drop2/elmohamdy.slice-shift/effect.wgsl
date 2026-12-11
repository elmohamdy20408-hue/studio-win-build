// Elmohamdy Studio transition, generated from a recipe.
// Twelve horizontal slices slide across one after another, each on its own beat.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let i = floor(uv.y * 12.0);
    let stagger = fract(sin(i * 7.13) * 911.0) * 0.35;
    let local = clamp((p - stagger) / 0.65, 0.0, 1.0);
    return clamp((local * 1.1 - (1.0 - uv.x)) * 30.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
