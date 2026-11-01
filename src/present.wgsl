@group(0) @binding(0) var<uniform> viewport: vec4<f32>;
@group(0) @binding(1) var image: texture_2d<f32>;

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corners = array(vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    return vec4(corners[index], 0.0, 1.0);
}

@fragment
fn fragment_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = textureDimensions(image);
    let cell = vec2<i32>((position.xy - viewport.xy) * vec2<f32>(size) / viewport.zw);
    return vec4(textureLoad(image, clamp(cell, vec2(0), vec2<i32>(size) - 1), 0).rgb, 1.0);
}
