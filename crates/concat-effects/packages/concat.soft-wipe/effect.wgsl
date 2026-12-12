struct Params { softness: f32, angle: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = radians(params.angle);
    let d = vec2<f32>(cos(a), sin(a));
    let s = params.softness * 0.01;
    let along = dot(uv - vec2<f32>(0.5), d) + 0.5;
    let t = progress * (1.0 + s) - s;
    let m = smoothstep(t, t + s, 1.0 - along);
    return mix(to_at(uv), from_at(uv), clamp(select(m, 0.0, progress >= 1.0), 0.0, 1.0));
}
