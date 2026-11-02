struct Parameters {
    // Complex center and complex units per final physical pixel.
    view: vec4<f32>,
    // Final canvas size, iteration limit, palette length.
    canvas: vec4<f32>,
    // Repeat palette, previous level exists, sample range [begin, end).
    options: vec4<f32>,
    interior: vec4<f32>,
    // Pixel-space origin, cell spacing, samples along one pixel axis.
    grid: vec4<f32>,
    previous: vec4<f32>,
    // Patch origin and extent in current grid cells.
    region: vec4<f32>,
    previous_size: vec4<f32>,
    // Perturbation enabled, reference length, pixel scale mantissa/exponent.
    reference: vec4<f32>,
    stops: array<vec4<f32>, MAX_STOPS>,
};
@group(0) @binding(0) var<uniform> parameters: Parameters;
@group(0) @binding(1) var previous_image: texture_2d<f32>;
@group(0) @binding(2) var current_image: texture_2d<f32>;
@group(0) @binding(3) var reference_orbit: texture_2d<f32>;

const ESCAPE_RADIUS_SQUARED: f32 = 65536.0;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corners = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(corners[index], 0.0, 1.0);
}

fn linear_color(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

fn display_color(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3(0.0)), vec3(1.0 / 2.4)) - 0.055,
        12.92 * c, c <= vec3(0.0031308));
}

fn palette(count: f32) -> vec3<f32> {
    let length = u32(parameters.canvas.w);
    let first = parameters.stops[0];
    let last = parameters.stops[length - 1u];
    var step = count;
    if parameters.options.x != 0.0 && last.w > first.w {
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

fn evaluate(pixel: vec2<f32>) -> vec3<f32> {
    if parameters.reference.x != 0.0 { return perturb(pixel); }
    let c = parameters.view.xy + (pixel - 0.5 * parameters.canvas.xy)
        * parameters.view.z * vec2(1.0, -1.0);
    var z = vec2(0.0);
    for (var n = 1u; n <= u32(parameters.canvas.z); n += 1u) {
        z = vec2(z.x*z.x - z.y*z.y, 2.0*z.x*z.y) + c;
        let magnitude_squared = dot(z, z);
        if magnitude_squared > ESCAPE_RADIUS_SQUARED {
            let count = f32(n) + 1.0 - log2(0.5 * log(magnitude_squared));
            return linear_color(palette(count));
        }
    }
    return linear_color(parameters.interior.rgb);
}

@fragment
fn sample_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let cell = vec2<i32>(position.xy) + vec2<i32>(parameters.region.xy);
    let spacing = i32(parameters.grid.z);
    let n = u32(parameters.grid.w);
    let has_previous = parameters.options.y != 0.0;
    let begin = u32(parameters.options.z);
    let end = u32(parameters.options.w);
    if n == 1u {
        if has_previous {
            let old_spacing = i32(parameters.previous.z);
            // Integer arithmetic tests coincidence without float tolerances.
            let delta = vec2<i32>(parameters.grid.xy - parameters.previous.xy)
                + cell * spacing + vec2((spacing - old_spacing) / 2);
            let old_cell = delta / old_spacing;
            if all(delta % old_spacing == vec2(0)) && all(old_cell >= vec2(0))
                && all(old_cell < vec2<i32>(parameters.previous_size.xy)) {
                return textureLoad(previous_image, old_cell, 0);
            }
        }
        let point = parameters.grid.xy + (vec2<f32>(cell) + 0.5) * f32(spacing);
        return vec4(evaluate(point), 1.0);
    }
    var total = vec4(0.0);
    if begin != 0u {
        total = textureLoad(current_image, cell, 0);
    } else if has_previous {
        total = textureLoad(previous_image, cell, 0);
    }
    for (var index = begin; index < end; index += 1u) {
        let a = index % n;
        let b = index / n;
        // Each old sample is the central child of its 3x3 subdivision.
        if has_previous && a % 3u == 1u && b % 3u == 1u { continue; }
        let offset = (vec2(f32(a), f32(b)) + 0.5) / f32(n);
        total += vec4(evaluate(vec2<f32>(cell) + offset), 1.0);
    }
    return total;
}

@fragment
fn resolve_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let cell = vec2<i32>(floor((position.xy - parameters.grid.xy) / parameters.grid.z));
    let total = textureLoad(current_image, cell, 0);
    if total.a < parameters.grid.w * parameters.grid.w { discard; }
    return vec4(display_color(total.rgb / total.a), 1.0);
}
