# Progressive rendering

The renderer follows [crend's](previous-projects.md) approach of refining small
regions while leaving the rest of the image available for display. It uses
fragment shaders, a nested threefold sampling grid, and GPU completion feedback.
Wgame remains responsible for generic window and graphics services.

## Sampling and publication

Negative LoDs use nearest-displayed coarse cells. LoD 0 samples each physical
pixel's center; positive LoDs use 3×3, 9×9, then 27×27 samples inside that pixel.
Coarse grids extend symmetrically beyond the canvas and are cropped. Stretching
a rounded low-resolution texture would move its sample centers, so the renderer
maps cells to physical pixels explicitly. Odd and even canvas sizes both work.
The lattice and integer mapping live in [progressive.rs](../src/progressive.rs).

Every refinement keeps the coincident samples from the previous level. A
supersampled pixel starts with the previous linear RGB sum and count, then adds
only the eight new samples per old sample. Palette interpolation remains in
sRGB to match the editor; sample colors are decoded to linear light before
averaging and encoded back to sRGB for display.

The first level is published only when complete. Subsequent levels replace
completed patches immediately, with the previous level visible elsewhere. A
partly accumulated supersampling pattern stays hidden until the patch has its
full, centered pattern. This avoids displaying a temporary directional bias.
The renderer does not guess that a tile is uniform or skip its requested samples.

## Scheduling and storage

Patches start near the canvas center. Each GPU batch covers a bounded region
and a range of sample indices. The scheduler splits regions and sample ranges
according to recent completion latency and the requested time budget. Splitting
an in-progress region retains its accumulated samples and sample cursor.

Only one sampling batch is in flight. On native platforms, a completion worker
waits for that submission; a rendering worker schedules the next batch
independently of window presentation. The UI shares display handles and briefly locks progress state;
it never locks the renderer. Queued input is coalesced to its newest values.
On the web, the main thread advances one slice/batch per content frame and
polls GPU completion without waiting. Reference slices and cache lifetime follow
[the deep-zoom design](deep-zoom.md#reference-lifetime-and-scheduling). Refinement and repaint requests stop when
the last level is complete. The budget is a **soft latency target**: submission
overhead, driver scheduling, and sudden increases in orbit cost can exceed it.
A conservative iteration-dependent cap limits work even after cheap patches.
A minimum batch size retains GPU parallelism and prevents fixed presentation or
driver overhead from reducing refinement to single-pixel submissions. The orbit
cap takes priority over that minimum at high iteration limits.

Two RGBA32F images alternate as previous/current levels. A small scratch render
target permits reading accumulated samples while producing the next batch;
the result is copied into its patch. Completed patches resolve into one
persistent RGBA8 display image. Storage is independent of supersampling depth:
the renderer uses approximately 36 bytes per canvas pixel plus a 256 KiB scratch
image and a roughly 260 KiB reference texture, excluding Wgame's canvas/surface
and driver allocations. There is no
separate full framebuffer for every LoD.

Changing the view, canvas size, arithmetic mode, colors, iteration limit, or LoD bounds starts a
new revision. An already submitted old batch may finish, but cannot publish into
the new view. Budget edits retain progress. Sample reuse is between levels of
the same revision; pan/zoom reprojection and recoloring cached escape data are
not implemented. A resize reallocates the display image.

The implementation and GPU submission contracts live in
[renderer.rs](../src/renderer.rs), [worker.rs](../src/renderer/worker.rs), and
[gpu.rs](../src/renderer/gpu.rs).
[Verification commands](../README.md#verification) cover centered coordinates,
actual reuse of seeded samples, partial publication, cancellation, and CPU/GPU
color agreement. Both direct and perturbation paths load coincident samples
instead of recomputing them; deep tests compare against per-sample Dashu
iteration, including odd/even extents and spans below hardware exponent ranges.
See [numerical limits](deep-zoom.md#gpu-perturbation); supersampling does not prove
membership of points unresolved at the iteration cap.
