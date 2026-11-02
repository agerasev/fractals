//! Entry point for Trunk; the shared library exports the benchmark API.
#![forbid(unsafe_code)]

fn main() {
    std::hint::black_box(fractals::orbit_benchmark::case_count());
}
