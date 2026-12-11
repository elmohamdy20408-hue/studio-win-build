// A fixed paper tooth over the picture, no shimmer between frames.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let g = fract(sin(dot(floor(uv * vec2<f32>(1280.0, 720.0)), vec2<f32>(12.9898, 78.233))) * 43758.5453);
    let tooth = (g - 0.5) * 0.09;
    let warm = vec3<f32>(1.0, 0.98, 0.94);
    return vec4<f32>(clamp(c.rgb * warm + vec3<f32>(tooth), vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
