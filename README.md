# Fractals

A progressively refined Mandelbrot explorer using Wgame from crates.io.

[![Fractals running in a browser with its rendering and palette controls](docs/screenshots/mandelbrot.png)](https://agerasev.github.io/fractals/)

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

- **Arithmetic:** Auto (default), Direct f32, or Perturbation. Auto switches to
  perturbation when the finest sample spacing approaches coordinate precision.
- **Max depth:** the iteration limit, from 1 to 16,384 (initially 512).
- **View:** Dashu real/imaginary center coordinates and vertical span. Compact
  previews keep navigation responsive; focusing a field reveals its full
  precision. Enter decimal/scientific notation and press Enter or leave the
  field to apply edits. Focus changes alone preserve the stored coordinates.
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
GPU completion advances refinement; view and visual edits restart it. See [the rendering design](docs/progressive-rendering.md) and
[earlier project references](docs/previous-projects.md).

Escape counts use
[logarithmic smoothing](https://www.mathr.co.uk/web/m-continuous-dwell.html).
The Dashu camera and reference orbit support deep zoom; GPU perturbation uses
`f32` mantissas with separate exponents. Rebasing handles cancellation and short
references, but rounding can still cause artifacts in chaotic regions. There is
no automatic glitch repair, and the finite iteration cap does not prove set
membership. See [the numerical design and limits](docs/deep-zoom.md).
Shader and input contracts live beside
their implementations in [`src/renderer.rs`](src/renderer.rs) and
[`src/view.rs`](src/view.rs). Gradient interpolation uses sRGB channel values,
matching the preview and color pickers; its contracts live in
[`src/palette.rs`](src/palette.rs).

## Browser

With [Trunk](https://trunk-rs.github.io/trunk/) and the `wasm32-unknown-unknown` Rust target
installed, build the static HTML, JavaScript, and Wasm files into `dist/`:

```sh
trunk build --release --no-default-features --features web --locked
```

Serve `dist/` over HTTP(S), or build and serve locally with:

```sh
trunk serve --release --no-default-features --features web --locked
```

The browser needs WebGL2 with floating-point color-buffer support
(`EXT_color_buffer_float`) for sample accumulation. Ordinary static hosting
is sufficient; cross-origin isolation headers are not required.

The same application runs through Wgame's configured web backend. Reference
construction uses cooperative 2 ms slices on the browser main thread, yielding
through animation frames. GPU completion is polled without waiting; no Web
Worker or shared-memory setup is needed. Native rendering retains its existing
worker threads. A CPU slice or GPU batch may overrun its soft budget.

To try a deep view, set center real to `0`, imaginary to `1`, vertical span to
`1e-80`, max depth to `512`, and last LoD to `1`. The exact point `i` sits on the
boundary and gives a useful test without importing a long coordinate string.

### GitHub Pages

[Open the web app](https://agerasev.github.io/fractals/). The
[Pages workflow](.github/workflows/pages.yml) builds and deploys pushes to `master`
and supports manual runs. Repository Settings → Pages must use **GitHub Actions**
as the publishing source. The build derives Trunk's public URL from Pages
metadata so assets load under the project's `/fractals/` path. Rust and Trunk
versions and action commits are pinned in the workflow; dependencies use
`Cargo.lock`.

## Verification

```sh
cargo fmt --all -- --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo clippy --target wasm32-unknown-unknown --no-default-features --features web --bin fractals --locked -- -D warnings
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
views. It includes CPU reference construction, encoding, queue/driver overhead,
and completion-worker scheduling; it measures neither GPU timestamps nor frame rate. Set
`FRACTALS_TEST_IMAGE=/tmp/fractals.ppm` to export its 960×640 refined image.

After [building and serving the browser app](#browser), verify deep rendering,
refinement, navigation, and panel toggling in an actual browser; generating
artifacts alone does not execute Wasm or WebGL.

The numerical library also builds without desktop/GPU dependencies. Follow
[the reference-orbit benchmark instructions](docs/deep-zoom.md#reproducible-cpu-benchmarks)
for release native and actual browser/Wasm measurements. The CPU benchmark harness is
separate from the graphical application.
