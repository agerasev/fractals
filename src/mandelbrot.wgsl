struct Parameters {
    // Complex center, complex units per physical pixel, padding.
    view: vec4<f32>,
    // Target origin and size in physical pixels.
    viewport: vec4<f32>,
    // Maximum iterations, stop count, repeat flag, padding.
    options: vec4<f32>,
    interior: vec4<f32>,
    // MAX_STOPS is supplied by the renderer from the CPU palette capacity.
    stops: array<vec4<f32>, MAX_STOPS>,
};
@group(0) @binding(0) var<uniform> parameters: Parameters;

// A larger escape radius reduces the discontinuity in the finite-iteration
// approximation of the smooth count. Only escaped points enter the logarithms.
const ESCAPE_RADIUS_SQUARED: f32 = 65536.0;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corners = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(corners[index], 0.0, 1.0);
}

fn palette(count: f32) -> vec3<f32> {
    let length = u32(parameters.options.y);
    let first = parameters.stops[0];
    let last = parameters.stops[length - 1u];
    var step = count;
    if parameters.options.z != 0.0 && last.w > first.w {
        let period = last.w - first.w;
        let offset = step - first.w;
        step = first.w + offset - floor(offset / period) * period;
    }
    if step < first.w { return first.rgb; }
    for (var i = 1u; i < length; i += 1u) {
        let right = parameters.stops[i];
        if step < right.w {
            let left = parameters.stops[i - 1u];
            return mix(left.rgb, right.rgb, (step - left.w) / (right.w - left.w));
        }
    }
    return last.rgb;
}

@fragment
fn fragment_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    // Fragment positions already address pixel centers; do not add another 0.5.
    let pixel = position.xy - parameters.viewport.xy - 0.5 * parameters.viewport.zw;
    let c = parameters.view.xy + pixel * parameters.view.z * vec2(1.0, -1.0);
    var z = vec2(0.0);
    for (var n = 1u; n <= u32(parameters.options.x); n += 1u) {
        z = vec2(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        let magnitude_squared = dot(z, z);
        if magnitude_squared > ESCAPE_RADIUS_SQUARED {
            // mu = n + 1 - log2(log(|z_n|)), with n completed iterations.
            let count = f32(n) + 1.0 - log2(0.5 * log(magnitude_squared));
            return vec4(palette(count), 1.0);
        }
    }
    return parameters.interior;
}
