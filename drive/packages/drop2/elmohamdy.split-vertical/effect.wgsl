// Elmohamdy Studio transition, generated from a recipe.
// Top and bottom panels part from the middle, opening the incoming shot between them.
// Two panels part from the middle line.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let d = abs(uv.y - 0.5) * 2.0;
    return clamp((p * 1.05 - d) * 40.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
