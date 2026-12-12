// Own discrete disk dilation. The existing alpha IS the matte.
// Input/output are straight, scene-linear RGBA. No semantic segmentation.
struct Params { amount:f32, radius:f32, red:f32, green:f32, blue:f32 }
fn effect(uv:vec2<f32>) -> vec4<f32> {
    let c=sample(uv);
    let radius=i32(clamp(floor(params.radius+0.5),0.0,8.0));
    let strength=clamp(params.amount*0.01,0.0,1.0);
    if (radius==0 || strength<=0.0 || c.a>=1.0) { return c; }
    var dilated=c.a;
    // Integer source-pixel offsets prevent aspect stretch. Neighbours beyond
    // the input canvas are transparent, not the sampler's clamped edge.
    for (var y=-8; y<=8; y++) {
        for (var x=-8; x<=8; x++) {
            if (x*x+y*y>radius*radius) { continue; }
            let p=uv+vec2<f32>(f32(x),f32(y))/frame.size;
            if (any(p<vec2<f32>(0.0)) || any(p>=vec2<f32>(1.0))) { continue; }
            dilated=max(dilated,sample(p).a);
        }
    }
    // Add only NEW matte coverage. This avoids double alpha at feathered
    // pixels and ignores hidden RGB in transparent input pixels.
    let extra=max(0.0,dilated-c.a)*strength;
    let alpha=c.a+extra;
    if (extra<=0.0 || alpha<=0.0) { return c; }
    let color=from_display(clamp(vec3<f32>(params.red,params.green,params.blue)*0.01,vec3<f32>(0.0),vec3<f32>(1.0)));
    return vec4<f32>((c.rgb*c.a+color*extra)/alpha,alpha);
}
