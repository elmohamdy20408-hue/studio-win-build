struct Params { rate: f32, power: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let on = step(fract(frame.time * params.rate), 0.12);
    let k = on * params.power * 0.01;
    return vec4<f32>(mix(c.rgb, vec3<f32>(1.0), k), c.a);
}
