// Elmohamdy Studio transition, generated from a recipe.
// A triangle rises from the bottom edge and widens as it climbs.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let d = (1.0 - uv.y) * 0.9 + abs(uv.x - 0.5) * 0.8;
    return clamp((p * 1.15 - d) * 30.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
