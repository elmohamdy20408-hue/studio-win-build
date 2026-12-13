// Fine CRT lines with a soft roll, no flicker.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let line = 0.5 + 0.5 * sin(uv.y * 3.14159265 * 720.0);
    let shade = 0.86 + 0.14 * line;
    let roll = 1.0 - 0.05 * smoothstep(0.35, 0.65, abs(uv.y - 0.5) * 2.0);
    return vec4<f32>(clamp(c.rgb * shade * roll, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
