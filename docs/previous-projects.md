# Earlier Mandelbrot projects

These source references informed Fractals. Features below describe the inspected
branches, not verified builds or performance measurements.

| Project | Rendering and features |
| --- | --- |
| [crend](https://github.com/agerasev/crend) | D, CPU computation with SDL2/OpenGL display. Center-out 16×16 tiles, approximately 32 ms rendering slices, twofold coarse-to-fine resolution, supersampling code, smooth coloring, zoom-dependent iteration limits, pan/zoom/fullscreen, and a nearly uniform tile shortcut. |
| [fractal](https://github.com/agerasev/fractal) | C++/OpenGL fragment shaders with desktop/Android scaffolding. Ordinary floats and two-/four-float precision expansions, centered N×N supersampling, smooth coloring, nearest-filtered RGBA32F framebuffer, camera animation, and BMP frame export. |
| [rust-fractals](https://github.com/agerasev/rust-fractals) | Rust CPU f64/SDL2 renderer using cached logarithmically spaced rings. Background computation with 40 ms slices, 16×16 display updates, reuse across zooms about the same center, drag preview, grayscale coloring, and cardioid/period-2-bulb rejection. |
| [mandelnet](https://github.com/agerasev/mandelnet) | Python/PyOpenCL Mandelbrot and Julia rendering, separate escape-count and coloring passes, configurable palettes/interior colors, supersampling by color averaging, automated dataset generation, and PyTorch CNN upscaling/GAN notebooks. |

## Relevant source and limits

- **crend:** [scheduler and sampling](https://github.com/agerasev/crend/blob/master/source/renderer.d),
  [center-out tiles](https://github.com/agerasev/crend/blob/master/source/tiling.d),
  [Mandelbrot coloring](https://github.com/agerasev/crend/blob/master/source/example/mandelbrot.d).
  Defaults stop at LoD 0, so the positive-LoD supersampling code is inactive.
  Time is checked between complete tiles; expensive tiles can exceed the budget.
  Refinement recomputes samples. Its supersampling offsets begin at -0.5 without
  a half-subcell correction: 2×2 sampling is offset by -0.25 pixels per axis
  relative to its single sample. Reuse the scheduling idea, not that offset or
  the approximate uniform-tile shortcut.
- **fractal:** [centered sampling](https://github.com/agerasev/fractal/blob/master/source/shader/mandel32.frag),
  [precision shaders](https://github.com/agerasev/fractal/tree/master/source/shader),
  [animation](https://github.com/agerasev/fractal/blob/master/source/videodirector.cpp).
  The `64`/`128` names denote fixed float expansions, not native IEEE double/quad
  or arbitrary precision. The entry point defaults to the two-float renderer
  and video export, with exploration disabled. There is no progressive tile
  scheduler in this branch.
- **rust-fractals:** [ring cache](https://github.com/agerasev/rust-fractals/blob/master/src/render.rs),
  [display blocks](https://github.com/agerasev/rust-fractals/blob/master/src/view.rs),
  [worker and input](https://github.com/agerasev/rust-fractals/blob/master/src/main.rs).
  This is polar sample reuse, not nested Cartesian supersampling. The `previous`
  branch contains an incomplete `rugflo`/`rugcom` migration; arbitrary-precision
  rendering is not an established feature there.
- **mandelnet:** [kernels](https://github.com/agerasev/mandelnet/blob/master/compute.cl),
  [API](https://github.com/agerasev/mandelnet/blob/master/compute.py),
  [upscaling](https://github.com/agerasev/mandelnet/blob/master/upscale.ipynb).
  Separating escape data from coloring allows recoloring without retracing.
  Neural output is an approximation, not a replacement for exact fractal samples.

Fractals uses crend's partial-update approach with a threefold centered lattice,
exact sample reuse, and bounded GPU batches. Current contracts live in
[the progressive renderer documentation](progressive-rendering.md).
