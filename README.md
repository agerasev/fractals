# Fractals

A minimal Mandelbrot explorer using the adjacent Wgame checkout.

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
- **View:** editable real/imaginary center coordinates and vertical span.
- **Palette:** 2–32 colors, a gradient preview, color pickers, and editable
  positions in smooth iteration steps. Add/remove stops individually or edit
  the color count. Positions remain ordered; equal positions create hard edges.
- **Repeat gradient:** cycle between the first and last positions; disabling it
  holds the endpoint colors outside that interval. Matching endpoint colors
  make repetition seamless. Positions are independent of max depth.
- **Interior color:** the color of points unresolved at the iteration limit.

The fragment shader evaluates one sample per physical framebuffer pixel, also
on high-DPI displays. Wgame's egui host composites a canvas texture at the
drawing area's physical size; there is no LoD scaling or supersampling. Escape counts use
[logarithmic smoothing](https://www.mathr.co.uk/web/m-continuous-dwell.html).
The finite iteration cap leaves unresolved points in the interior color; `f32` arithmetic
eventually loses detail at deep zooms. Shader and input contracts live beside
their implementations in [`src/renderer.rs`](src/renderer.rs) and
[`src/view.rs`](src/view.rs). Gradient interpolation uses sRGB channel values,
matching the preview and color pickers; its contracts live in
[`src/palette.rs`](src/palette.rs).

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
display and exercises panel collapse/reopen and parameter changes; on headless
Linux with Xvfb installed, prefix its Cargo command with
`xvfb-run -a`.
