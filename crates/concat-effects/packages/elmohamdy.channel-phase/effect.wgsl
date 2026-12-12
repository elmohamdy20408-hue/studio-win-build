struct Params { red_phase: f32, green_phase: f32, blue_phase: f32, mode: f32, original: f32, }
fn finite(v: f32) -> f32 {
    if ((bitcast<u32>(v) & 0x7f800000u) == 0x7f800000u) { return 0.0; }
    return v;
}
// Exact positive f32 comparison: 720*a against b. The integer mantissa
// product is <=34 bits; normalize pairs to34bits and compare exponents.
fn shift_pair(v: vec2<u32>, n: u32) -> vec2<u32> {
    if (n == 0u) { return v; }
    if (n >= 32u) { return vec2<u32>(v.y << (n-32u), 0u); }
    return vec2<u32>((v.x << n) | (v.y >> (32u-n)), v.y << n);
}
fn compare_scaled(a: f32, b: f32) -> i32 {
    let ab = bitcast<u32>(a) & 0x7fffffffu;
    let bb = bitcast<u32>(b) & 0x7fffffffu;
    if (ab == 0u) { if (bb == 0u) { return 0; } return -1; }
    if (bb == 0u) { return 1; }
    let ae = (ab >> 23u) & 255u;
    let be = (bb >> 23u) & 255u;
    let am = (ab & 0x007fffffu) | select(0u, 0x00800000u, ae != 0u);
    let bm = (bb & 0x007fffffu) | select(0u, 0x00800000u, be != 0u);
    let low_product = (am & 65535u) * 720u;
    let high_product = (am >> 16u) * 720u + (low_product >> 16u);
    let product = vec2<u32>(high_product >> 16u, am * 720u);
    var alen = 32u - countLeadingZeros(product.y);
    if (product.x != 0u) { alen = 64u - countLeadingZeros(product.x); }
    let blen = 32u - countLeadingZeros(bm);
    let atop = i32(max(ae,1u)) - 150 + i32(alen);
    let btop = i32(max(be,1u)) - 150 + i32(blen);
    if (atop < btop) { return -1; }
    if (atop > btop) { return 1; }
    let an = shift_pair(product,34u-alen);
    let bn = shift_pair(vec2<u32>(0u,bm),34u-blen);
    if (an.x < bn.x || (an.x == bn.x && an.y < bn.y)) { return -1; }
    if (an.x > bn.x || (an.x == bn.x && an.y > bn.y)) { return 1; }
    return 0;
}
fn channel(x: f32, value: f32, mode: f32) -> f32 {
    // GPUs may flush subnormal arithmetic to zero. Inspect the uniform bits
    // before arithmetic to retain discontinuous wrap limits at black/white.
    let bits = bitcast<u32>(value);
    let magnitude = bits & 0x7fffffffu;
    if (magnitude > 0u && magnitude < 0x00800000u) {
        if (mode < 0.5) {
            if (x == 0.0 && (bits & 0x80000000u) != 0u) { return 1.0; }
            if (x == 1.0 && (bits & 0x80000000u) == 0u) { return 0.0; }
        }
        return x;
    }
    let p = clamp(finite(value), -1440.0, 1440.0);
    let residual = p % 720.0;
    if (residual == 0.0) { return x; }
    let turn = residual / 720.0;
    // Integer-mantissa comparisons decide which side of the discontinuity
    // contains the exact f32 inputs, before rounded division/addition.
    if (mode < 0.5) {
        if (residual > 0.0) {
            var wrapped = false;
            if (residual < 360.0) {
                if (x >= 0.5) { wrapped = compare_scaled(1.0-x,residual) <= 0; }
            } else {
                wrapped = x >= 0.5;
                if (x < 0.5) { wrapped = compare_scaled(x,720.0-residual) >= 0; }
            }
            if (wrapped) { return max(0.0, turn - (1.0-x)); }
            return min(1.0, x+turn);
        }
        if (compare_scaled(x,-residual) < 0) { return min(1.0,1.0+(x+turn)); }
        return max(0.0,x+turn);
    }
    if (mode < 1.5) { return 1.0 - abs(fract((x + 2.0 * turn) * 0.5) * 2.0 - 1.0); }
    return 0.5 - 0.5 * cos(acos(clamp(1.0 - 2.0 * x, -1.0, 1.0)) + turn * 6.283185307179586);
}
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let src = sample(uv);
    let mix_original = clamp(finite(params.original), 0.0, 100.0) / 100.0;
    if (mix_original >= 1.0) { return src; }
    let c = clamp(src.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let mode = clamp(finite(params.mode), 0.0, 2.0);
    let altered = vec3<f32>(channel(c.r,params.red_phase,mode),channel(c.g,params.green_phase,mode),channel(c.b,params.blue_phase,mode));
    return vec4<f32>(mix(altered,c,mix_original), src.a);
}
