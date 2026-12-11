// Elmohamdy Studio transition, generated from a recipe.
// Eight vertical strips, each opening from the opposite side to its neighbour.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let i = floor(uv.x * 8.0);
    let local = fract(uv.x * 8.0);
    let dir = i - 2.0 * floor(i * 0.5);
    let inner = select(1.0 - local, local, dir < 0.5);
    let order = (i / 8.0) * 0.55 + inner * 0.45;
    return clamp((p * 1.1 - order) * 30.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
