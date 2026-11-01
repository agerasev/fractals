# Fractals

A minimal Mandelbrot explorer using the adjacent Wgame checkout.

```sh
cargo run --release --locked
```

Drag with the left mouse button to pan, scroll to zoom around the cursor, and
press **R** or **Home** to reset. **Escape** closes the window. The application
waits for events when idle. Resizing preserves the center and vertical span.

The fragment shader evaluates one sample per physical framebuffer pixel, also
on high-DPI displays. Rendering uses a single resolution and no intermediate
image. The iteration cap and palette are fixed in
[`src/mandelbrot.wgsl`](src/mandelbrot.wgsl). Escape counts use
[logarithmic smoothing](https://www.mathr.co.uk/web/m-continuous-dwell.html).
The finite iteration cap leaves unresolved points black; `f32` arithmetic
eventually loses detail at deep zooms. Shader and input contracts live beside
their implementations in [`src/renderer.rs`](src/renderer.rs) and
[`src/view.rs`](src/view.rs).

## Verification

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
WGPU_BACKEND=vulkan timeout 120s cargo test --locked -- --ignored --nocapture
timeout 120s cargo run --locked -- --smoke
```

The ignored pixel tests require an adapter and fail if none is available. Mesa
lavapipe works without a display. The twelve-frame window smoke check needs a
display; on headless Linux with Xvfb installed, prefix its Cargo command with
`xvfb-run -a`.
