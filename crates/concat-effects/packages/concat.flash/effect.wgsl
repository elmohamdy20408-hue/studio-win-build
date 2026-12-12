struct Params { power: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = exp(-pow((progress - 0.5) * 7.0, 2.0)) * params.power * 0.01;
    let base = mix(from_at(uv), to_at(uv), smoothstep(0.42, 0.58, progress));
    return vec4<f32>(base.rgb + vec3<f32>(k * 2.0), base.a);
}
