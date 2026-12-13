// Folds anything above 0.90 into the room left before white.
fn soft_knee(rgb: vec3<f32>, start: f32) -> vec3<f32> {
    let over = max(rgb - vec3<f32>(start), vec3<f32>(0.0));
    let span = 1.0 - start;
    return min(rgb, vec3<f32>(start)) + over / (1.0 + over / span);
}

// A firm S-curve and harder contrast, colour held back so skin stays as shot.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    var x = c.rgb;
    let l = luma(x);
    x = s_curve(x, 0.080);
    x = saturation(x, 0.900);
    x = contrast(x, 1.040);
    x = soft_knee(x, 0.90);
    return vec4<f32>(clamp(x, vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
}
