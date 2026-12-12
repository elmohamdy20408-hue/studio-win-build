struct Params { amount: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let k = (1.0 - abs(progress * 2.0 - 1.0)) * params.amount * 0.01;
    let base = mix(from_at(uv), to_at(uv), smoothstep(0.35, 0.65, progress));
    let inv = vec3<f32>(1.0) - clamp(base.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let hi = step(vec3<f32>(0.5), clamp(base.rgb, vec3<f32>(0.0), vec3<f32>(1.0)));
    return vec4<f32>(mix(base.rgb, mix(base.rgb, inv, hi), k), base.a);
}
