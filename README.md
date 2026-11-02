# Fractals

A progressively refined Mandelbrot explorer using the adjacent Wgame checkout.

```sh
cargo run --release --locked
```

Drag the canvas with the left mouse button to pan and scroll to zoom around the
cursor. Click the canvas to focus it; **R** or **Home** resets the view and
**Escape** closes the window. The application waits for events when idle.
Resizing preserves the center and vertical span.

Press **P** to hide or show the resizable left panel, or click **Hide <** to
collapse it. When hidden, the panel draws nothing and the canvas fills the window.
The shortcut is inactive while editing a text field. The panel provides:

- **Max depth:** the iteration limit, from 1 to 16,384 (initially 512).
- **View:** Dashu real/imaginary center coordinates and vertical span. Enter
  decimal/scientific notation and press Enter or leave the field to apply it.
- **Palette:** 2–32 colors, a gradient preview, color pickers, and editable
  positions in smooth iteration steps. Add/remove stops individually or edit
  the color count. Positions remain ordered; equal positions create hard edges.
- **Repeat gradient:** cycle between the first and last positions; disabling it
  holds the endpoint colors outside that interval. Matching endpoint colors
  make repetition seamless. Positions are independent of max depth.
- **Interior color:** the color of points unresolved at the iteration limit.
- **First / Last LoD:** refinement bounds, from -4 to +3. Negative levels use
  cells 81, 27, 9, or 3 physical pixels wide; level 0 is 1:1; levels +1, +2,
  and +3 use 9, 81, and 729 samples per pixel. Defaults are -2 through +2.
- **Batch budget:** a soft per-batch latency target of 1–16 ms (initially 4 ms).
  The panel shows the current level, completed area, and last batch latency.

The first image renders at coarse resolution with nearest filtering, then
completed patches progressively replace it up to the selected supersampling
level. Threefold refinement keeps sampling centered and reuses previous samples.
GPU completion drives refinement between UI frames; view and visual edits
restart it. See [the rendering design](docs/progressive-rendering.md) and
[earlier project references](docs/previous-projects.md).

Escape counts use
[logarithmic smoothing](https://www.mathr.co.uk/web/m-continuous-dwell.html).
The finite iteration cap leaves unresolved points in the interior color; `f32` arithmetic
eventually loses detail at deep zooms. The camera now retains arbitrary-precision
coordinates, but GPU perturbation is not connected yet. See
[the numerical core and native/browser benchmarks](docs/deep-zoom.md). Shader and input contracts live beside
their implementations in [`src/renderer.rs`](src/renderer.rs) and
[`src/view.rs`](src/view.rs). Gradient interpolation uses sRGB channel values,
matching the preview and color pickers; its contracts live in
[`src/palette.rs`](src/palette.rs).

## Verification

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo test --no-default-features --features benchmark --locked
cargo clippy --no-default-features --features benchmark --all-targets --locked -- -D warnings
WGPU_BACKEND=vulkan timeout 120s cargo test --locked -- --ignored --nocapture --skip progressive_benchmark
timeout 120s cargo run --locked -- --smoke
```

The ignored tests require an adapter and fail if none is available. Mesa
lavapipe works without a display. Exclude the manual benchmark with
`--skip progressive_benchmark` when running just the pixel tests.
The window smoke check needs a display and exercises panel collapse/reopen,
parameter changes, cancellation, and refinement through 9 samples per pixel;
it exits after refinement completes, with a 60-second completion deadline. On headless
Linux with Xvfb installed, prefix its Cargo command with
`xvfb-run -a`.

Measure refinement separately from window presentation:

```sh
WGPU_BACKEND=vulkan timeout 180s cargo test --release --locked progressive_benchmark -- --ignored --nocapture
```

The benchmark reports the adapter, time to the first coarse image and final
image, and submission-to-completion batch latencies for several budgets and
views. It includes CPU encoding, queue/driver overhead, and completion-worker
scheduling; it measures neither GPU timestamps nor frame rate. Set
`FRACTALS_TEST_IMAGE=/tmp/fractals.ppm` to export its 960×640 refined image.

The numerical library also builds without desktop/GPU dependencies. Follow
[the reference-orbit benchmark instructions](docs/deep-zoom.md#reproducible-cpu-benchmarks)
for release native and actual browser/Wasm measurements. The browser harness is
separate from the desktop graphical application.
