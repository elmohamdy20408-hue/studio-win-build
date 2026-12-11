// Elmohamdy Studio transition, generated from a recipe.
// An arrow pushes in from the left and opens the frame behind its head.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let head = (1.0 - uv.x) * 0.55 + abs(uv.y - 0.5) * 1.2;
    let body = (1.0 - uv.x) * 0.55 + max(abs(uv.y - 0.5) - 0.18, 0.0) * 1.2;
    let d = select(head, body, abs(uv.y - 0.5) < 0.18);
    return clamp((p * 1.15 - d) * 30.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
