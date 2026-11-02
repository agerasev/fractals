# Deep-zoom numerical core

The application stores its camera in binary Dashu floats with ties-to-even
rounding. Decimal coordinate fields accept scientific notation directly; press
Enter or leave a field to apply it. Invalid edits preserve the previous camera.
Navigation keeps small displacements in arbitrary precision, including zoom
around the pointer. Camera precision follows physical canvas height and the
finest requested LoD, including supersamples, and does not shrink on zoom-out.

The current GPU shader still computes absolute coordinates in `f32`. A precise
camera does **not** yet produce a deep-zoom image. The reference builder is a
portable numerical component exercised by tests and benchmarks; the renderer
does not consume its samples yet. Progressive patches, centered sampling, and
sample reuse retain their existing [contracts](progressive-rendering.md).

## Numerical contracts

[Camera module documentation](../src/camera.rs) owns precision, input, and
navigation details. The initial center/span precision is 128 bits, with 64
center guard bits relative to the finest sample spacing and growth in 64-bit
increments. Imported digits may request more. This is a navigation precision
policy, not an error bound for chaotic reference orbits. Raising precision
cannot reconstruct digits rounded away earlier; import deep coordinates and
their span together when constructing a camera.

The camera caps precision at 65,536 bits and decimal text/exponent length at
its documented input limits. Its center is restricted to ±1,000,000 and span
to `(0, 8]`. The span has no hardware-float exponent floor; precision/resource
limits eventually reject deeper navigation. There is no fixed `1e-6` navigation floor. Save a float's precision alongside `format_decimal` text and restore it
with `parse_decimal` at that precision for a numerical round trip.

[The reference builder](../src/reference.rs) iterates `Z_(n+1) = Z_n² + C` from
zero at explicit fixed precision. It retains only current high-precision state
and compact rounded samples, including `Z_0` and the terminal sample. Each real
and imaginary component has a signed binary64 mantissa and separate exponent;
this avoids silently underflowing tiny reference components. This CPU storage
format is not yet a GPU buffer layout. The iteration limit is capped at one
million; reaching it does not prove set membership. Escape occurs at radius 256.

`advance(revision, budget)` resumes the same job and checks elapsed time after
every iteration. The budget is soft: an iteration, allocation/page fault, or OS
scheduling can overrun it. A mismatched revision permanently cancels the job
before any further work. Dropping and replacing the builder handles newer
camera requests. Its sampling is independent of LoD, so one eventual reference
can serve all refinements of a view. Reference reuse across camera movements,
GPU perturbation, glitch detection/rebasing, and exponent rescaling remain
separate work.

The builder schedules nothing itself. A native worker can call it between
messages. On the web, a caller must yield a **browser task** between slices;
repeated immediately-ready futures or promise microtasks do not give input and
painting a turn. The benchmark uses `MessageChannel` task yields. No Web Worker
or shared Wasm memory is required by this API.

## Reproducible CPU benchmarks

Both commands use the same Rust workload and measurement implementation in
[orbit_benchmark.rs](../src/orbit_benchmark.rs). Run them sequentially on the
same machine, without concurrent builds or other CPU benchmarks. Record CPU,
browser/version, power conditions, and whether the browser was foregrounded.

```sh
cargo run --release --locked --no-default-features --features benchmark --bin orbit-bench
NO_COLOR=true trunk serve benchmarks/orbit.html --release --locked --no-default-features --features benchmark
```

Open Trunk's URL and press **Run benchmark**. The page has an editable field and
animation to check responsiveness; Cancel takes effect between slices. For a
static artifact build, replace `serve` with `build --dist /tmp/fractals-orbit-web`
and serve that directory over HTTP. Building artifacts is not browser execution.
This page benchmarks the portable CPU core, not the full graphical application
or GPU perturbation. Wasm-opt is disabled so both targets use Cargo's release
profile without an extra Wasm optimization pass.

The suite uses 128–4096 bits and 512–100,000 requested iterations. The complex
interior point `-0.12 + 0.74i` runs every requested iteration without periodicity
shortcuts. The boundary case `-0.743643887037151 + 0.13182590420533i` exercises
escape termination and reports its actual iteration count. Each case has one
unreported warm-up followed by three recorded runs with a 2 ms slice budget.
Compare median active time and the slice p95/maximum; also compare checksums,
actual iteration counts, and termination across native/Wasm.

Setup includes decimal parsing and sample allocation. Active time includes
arithmetic, rounded sample conversion/storage, clock checks, and slice bookkeeping.
Wall time additionally includes browser yields and scheduling. Checksum/JSON
formatting is outside those timings. The browser separately records maximum
Wasm call duration (including warm-up, setup, reporting, and cleanup), task-yield
latency, and visibility changes. These distinguish computation from scheduling
pauses. Its animation intervals include warm-up and reporting and are not a
frame-rate benchmark. Long total time alone
does not establish a need for a Web Worker: look at overruns, responsiveness
under real rendering load, and slower devices as well. Keep measurement output
outside the repository rather than treating one machine's timings as a contract.
