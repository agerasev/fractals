# Working on Fractals

These instructions apply to the entire repository. Read applicable nested
`AGENTS.md` files and the relevant module documentation before changing code.

## Workflow and documentation

- This is a standalone Rust application with path dependencies on the adjacent
  `../wgame` checkout. Keep fractal-specific behavior here; Wgame stays generic,
  and backend selection belongs in wgpu configuration. Read Wgame's own
  instructions before changing that repository.
- During design discussions, agree on material choices before implementing.
  Commit each completed, verified feature or version without asking again,
  unless the user requests otherwise. Use `master` unless directed otherwise;
  inspect the diff and stage only your work. Do not rewrite history or push
  without explicit authorization.
- Keep one authoritative home per fact: [README.md](README.md) covers usage and
  verification; module documentation owns numerical, input, and rendering
  contracts. Preserve `forbid(unsafe_code)` and keep `Cargo.lock` consistent.
- As work reveals useful knowledge, update this file for durable development
  guidance and the relevant dedicated docs or module comments for behavior and
  contracts. Merge with existing guidance, remove obsolete advice, and link
  instead of duplicating. Keep updates concise; omit session logs, transient
  environment failures, and inventories that merely repeat the code.

## Implementation lessons

- Preserve the physical-pixel sampling and canvas-local input contracts in
  [renderer.rs](src/renderer.rs) and [view.rs](src/view.rs), including high-DPI
  scaling. Keep Rust uniform packing and WGSL layout in agreement.
- Keep CPU palette previews and GPU coloring consistent with the interpolation,
  repetition, and equal-position rules in [palette.rs](src/palette.rs).
- egui may execute several layout passes for one frame. Advance navigation
  once per content frame; handle shortcuts while first-pass events are still
  available, respecting text focus and key repeats. See
  [controls.rs](src/controls.rs) for the panel shortcut contract.
- Keep rendering event-driven. Request repaint when state changes after its UI
  has been drawn. Release shared-state borrows before awaiting or invoking host
  lifecycle operations that can reenter callbacks.
- Preserve nested, centered sampling and complete-patch publication when changing
  refinement. Keep GPU completion separate from window presentation and retain
  the one-batch-in-flight cancellation bound. See
  [the rendering design](docs/progressive-rendering.md); use the seeded-history
  GPU test to verify actual reuse, not just equivalent recomputation.
- Native presentation can block the window thread even in an async loop.
  Keep refinement on its worker; preserve a minimum parallel batch size so
  fixed queue overhead cannot shrink timing feedback to single-pixel work.
- Give editable palette widgets stable IDs. In an egui grid, scope IDs per cell;
  wrapping an entire row in `push_id` creates a child UI and disrupts columns.

- Dashu binary floats must use explicit finite precision and ties-to-even
  rounding. Parse decimal input without hardware-float intermediates; raise
  camera precision before tiny navigation, preserving scale precision at clamps.
  See [the numerical core](docs/deep-zoom.md). Keep the CPU library buildable
  without desktop/GPU dependencies, and compare native/Wasm orbit checksums.
- Bound progressive smoke completion by elapsed time, not UI frame counts;
  high-DPI canvases and presentation rate change how many frames it takes.
- Keep reference generations separate from color/LoD image revisions. GPU orbit
  values carry explicit exponents; never convert deep offsets through absolute
  `f32` coordinates. Validate against independent per-sample Dashu iteration and
  preserve seeded-history tests for both arithmetic paths.
- Keep full-precision decimal conversion and long text layout out of navigation
  frames. Camera precision survives zoom-out, so test that path explicitly.
  An untouched coordinate field must never parse its rounded preview on blur.
- CPU slice budgets require real browser-task yields. Benchmark total active
  work and worst slice latency separately before introducing Web Workers.

## Verification

- Follow the commands in [README.md](README.md#verification) for code changes.
  Use focused CPU/UI regression tests for logic and input; explicitly run the
  ignored GPU tests for rendering changes. A missing adapter is a failure, not
  a successful test. UI changes also need the window smoke check.
- Host integration changes additionally need the Wgame playground smoke check;
  see its [example instructions](../wgame/wgame-examples/README.md). Bound GPU
  and window commands with timeouts and report actual execution versus builds.
- egui test output owns texture updates: clear or handle `textures_delta`
  before dropping it, even in CPU-only layout tests.
- Use stable formatting and locked dependencies. Avoid `--all-features` across
  Wgame's mutually exclusive native/web backends. Check disk space before large
  builds; `CARGO_TARGET_DIR=../wgame/target` can reuse the sibling build cache.
- Prose-only edits need link/content and whitespace checks; rerun builds only
  when code, dependencies, or executable documentation changes justify them.
