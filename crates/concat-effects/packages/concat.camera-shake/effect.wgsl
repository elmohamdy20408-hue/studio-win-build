struct Params { amount: f32, speed: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let t = frame.time * params.speed;
    let i = floor(t);
    let f = smoothstep(0.0, 1.0, fract(t));
    let a = vec2<f32>(hash(vec2<f32>(i, 1.0), 2.0), hash(vec2<f32>(i, 5.0), 3.0)) - vec2<f32>(0.5);
    let b = vec2<f32>(hash(vec2<f32>(i + 1.0, 1.0), 2.0), hash(vec2<f32>(i + 1.0, 5.0), 3.0)) - vec2<f32>(0.5);
    let off = mix(a, b, f) * params.amount * 0.001;
    return sample(clamp(uv + off, vec2<f32>(0.0), vec2<f32>(1.0)));
}
