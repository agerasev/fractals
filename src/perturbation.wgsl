// Complex mantissa times 2^exponent. Every arithmetic result is normalized;
// screen-scale exponents never pass through a hardware float exponent field.
// Relative precision is still f32. This deliberately uses log2/exp2, supported
// by GLSL ES 3.00, rather than requiring shader f64 or a compute/storage buffer.
struct Extended {
    mantissa: vec2<f32>,
    exponent: i32,
};

fn extended(m: vec2<f32>, e: i32) -> Extended {
    let largest = max(abs(m.x), abs(m.y));
    if largest == 0.0 { return Extended(vec2(0.0), 0); }
    let shift = i32(floor(log2(largest))) + 1;
    return Extended(m * exp2(-f32(shift)), e + shift);
}

fn zero(a: Extended) -> bool { return all(a.mantissa == vec2(0.0)); }

fn align_exponent(difference: i32) -> f32 {
    // Terms below this are irrelevant to an f32 sum. Avoid evaluating exp2
    // outside the normal range even on implementations that flush subnormals.
    if difference < -32 { return 0.0; }
    return exp2(f32(difference));
}

fn add_extended(a: Extended, b: Extended) -> Extended {
    if zero(a) { return b; }
    if zero(b) { return a; }
    let e = max(a.exponent, b.exponent);
    return extended(a.mantissa * align_exponent(a.exponent - e)
        + b.mantissa * align_exponent(b.exponent - e), e);
}

fn multiply_extended(a: Extended, b: Extended) -> Extended {
    let x = a.mantissa;
    let y = b.mantissa;
    return extended(vec2(x.x*y.x - x.y*y.y, x.x*y.y + x.y*y.x), a.exponent + b.exponent);
}

fn smaller_extended(a: Extended, b: Extended) -> bool {
    if zero(a) { return !zero(b); }
    if zero(b) { return false; }
    let e = max(a.exponent, b.exponent);
    let x = a.mantissa * align_exponent(a.exponent - e);
    let y = b.mantissa * align_exponent(b.exponent - e);
    return dot(x, x) < dot(y, y);
}

fn reference_at(index: u32) -> Extended {
    let value = textureLoad(reference_orbit, vec2<i32>(i32(index % REFERENCE_WIDTH), i32(index / REFERENCE_WIDTH)), 0);
    return Extended(value.xy, i32(value.z));
}

fn perturb(pixel: vec2<f32>) -> vec3<f32> {
    // Only offsets from the high-precision camera center reach this shader.
    let offset = (pixel - 0.5 * parameters.canvas.xy) * vec2(1.0, -1.0);
    let dc = extended(offset * parameters.reference.z, i32(parameters.reference.w));
    var delta = Extended(vec2(0.0), 0);
    var m = 0u;
    let length = u32(parameters.reference.y);
    for (var n = 1u; n <= u32(parameters.canvas.z); n += 1u) {
        let product = multiply_extended(reference_at(m), delta);
        let linear = Extended(product.mantissa, product.exponent + 1);
        delta = add_extended(add_extended(linear, multiply_extended(delta, delta)), dc);
        m += 1u;
        let z = add_extended(reference_at(m), delta);
        if z.exponent >= 8 {
            let log_magnitude_squared = 2.0 * f32(z.exponent) + log2(dot(z.mantissa, z.mantissa));
            if log_magnitude_squared > 16.0 {
                let count = f32(n) + 1.0 - log2(0.5 * 0.6931471805599453 * log_magnitude_squared);
                return linear_color(palette(count));
            }
        }
        // Rebase to Z_0 when the full orbit is smaller than the delta, or when
        // the reference ends. Keep the pixel iteration count n unchanged.
        // This also lets pixels outlive an already-escaped reference point.
        if smaller_extended(z, delta) || m + 1u >= length {
            delta = z;
            m = 0u;
        }
    }
    return linear_color(parameters.interior.rgb);
}
