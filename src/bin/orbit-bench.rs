//! Run with `cargo run --release --no-default-features --features benchmark
//! --bin orbit-bench --locked`. JSON lines contain three measured repetitions
//! after an unreported warm-up of each case. Use an external process timeout.
#![forbid(unsafe_code)]

use fractals::orbit_benchmark::{Run, case_count};

fn main() -> Result<(), String> {
    for case in 0..case_count() {
        for repetition in 0..4 {
            let mut run = Run::new(case, 2.0)?;
            while run.advance() {}
            if repetition > 0 {
                println!("{}", run.report()?);
            }
        }
    }
    Ok(())
}
