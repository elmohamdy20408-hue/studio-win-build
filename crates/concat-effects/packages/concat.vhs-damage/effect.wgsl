struct Params { amount: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = (1.0 - abs(progress * 2.0 - 1.0)) * params.amount * 0.01;
    let row = floor(uv.y * 90.0);
    let band = step(0.82, hash(vec2<f32>(row, 7.0), floor(progress * 18.0)));
    let shift = (hash(vec2<f32>(row, 1.0), floor(progress * 18.0)) - 0.5) * 0.25 * k * band + k * 0.01 * sin(uv.y * 40.0 + progress * 30.0);
    let ux = clamp(uv.x + shift, 0.0, 1.0);
    let ca = vec2<f32>(k * 0.012, 0.0);
    let a = vec4<f32>(from_at(vec2<f32>(clamp(ux + ca.x, 0.0, 1.0), uv.y)).r, from_at(vec2<f32>(ux, uv.y)).g, from_at(vec2<f32>(clamp(ux - ca.x, 0.0, 1.0), uv.y)).b, 1.0);
    let b = vec4<f32>(to_at(vec2<f32>(clamp(ux + ca.x, 0.0, 1.0), uv.y)).r, to_at(vec2<f32>(ux, uv.y)).g, to_at(vec2<f32>(clamp(ux - ca.x, 0.0, 1.0), uv.y)).b, 1.0);
    let noise = (hash(floor(uv * frame.size * 0.5), floor(progress * 30.0)) - 0.5) * 0.2 * k;
    return mix(a, b, smoothstep(0.4, 0.6, progress)) + vec4<f32>(noise, noise, noise, 0.0);
}
