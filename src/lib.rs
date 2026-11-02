//! Portable numerical core. The desktop renderer is a separate consumer; this
//! library also builds for wasm32 without Wgame, windowing, or GPU dependencies.
#![forbid(unsafe_code)]

pub mod camera;
#[cfg(feature = "benchmark")]
pub mod orbit_benchmark;
pub mod reference;
