//! Identical native/browser benchmark workloads and measurement boundaries.
//! Setup includes decimal parsing and sample reservation. Active time includes
//! slice bookkeeping and conversion/storage; wall time also includes caller
//! yields. Result checksum and JSON formatting are outside the measured work.

use crate::{
    camera::{Complex, parse_decimal},
    reference::{Builder, Status},
};
use serde::Serialize;
use std::time::Duration;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
use web_time::Instant;

const CASES: [(usize, u32); 12] = [
    (128, 512),
    (256, 512),
    (1024, 512),
    (4096, 512),
    (128, 16_384),
    (256, 16_384),
    (1024, 16_384),
    (4096, 16_384),
    (256, 100_000),
    (1024, 100_000),
    (4096, 100_000),
    (1024, 100_000),
];

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn case_count() -> u32 {
    CASES.len() as u32
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Run {
    orbit: Builder,
    case: u32,
    budget: Duration,
    started: Instant,
    setup_ms: f64,
    active_ms: f64,
    slices: Vec<f64>,
    finished: Option<f64>,
}

#[derive(Serialize)]
struct Report {
    case: u32,
    scene: &'static str,
    bits: usize,
    requested_iterations: u32,
    iterations: u32,
    escaped: bool,
    budget_ms: f64,
    setup_ms: f64,
    active_ms: f64,
    wall_ms: f64,
    slices: usize,
    slice_p50_ms: f64,
    slice_p95_ms: f64,
    slice_max_ms: f64,
    checksum: String,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Run {
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen(constructor))]
    pub fn new(case: u32, budget_ms: f64) -> Result<Run, String> {
        let &(bits, limit) = CASES.get(case as usize).ok_or("Unknown benchmark case")?;
        if !budget_ms.is_finite() || !(0.01..=1000.0).contains(&budget_ms) {
            return Err("Budget must be in 0.01..=1000 ms".into());
        }
        let started = Instant::now();
        let [re, im] = if case == 11 {
            ["-0.743643887037151", "0.13182590420533"]
        } else {
            // A nonzero complex point in the period-three bulb. No periodicity
            // shortcut: every requested iteration exercises big arithmetic.
            ["-0.12", "0.74"]
        };
        let point = Complex {
            re: parse_decimal(re, bits).map_err(|e| e.to_string())?,
            im: parse_decimal(im, bits).map_err(|e| e.to_string())?,
        };
        let orbit = Builder::new(0, &point, bits, limit).map_err(|e| e.to_string())?;
        let setup_ms = started.elapsed().as_secs_f64() * 1000.0;
        Ok(Self {
            orbit,
            case,
            budget: Duration::from_secs_f64(budget_ms / 1000.0),
            started,
            setup_ms,
            active_ms: setup_ms,
            slices: Vec::new(),
            finished: None,
        })
    }

    /// Run one slice and return whether work remains. The browser calls this
    /// once per task, yielding through MessageChannel (not a promise microtask).
    pub fn advance(&mut self) -> bool {
        if self.finished.is_some() {
            return false;
        }
        let started = Instant::now();
        let progress = self.orbit.advance(0, self.budget);
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        self.slices.push(elapsed);
        self.active_ms += started.elapsed().as_secs_f64() * 1000.0;
        if progress.status != Status::Building {
            self.finished = Some(self.started.elapsed().as_secs_f64() * 1000.0);
            false
        } else {
            true
        }
    }

    pub fn report(&self) -> Result<String, String> {
        let wall_ms = self.finished.ok_or("Benchmark is still running")?;
        let mut slices = self.slices.clone();
        slices.sort_by(f64::total_cmp);
        let mut hash = 0xcbf29ce484222325_u64;
        for sample in self.orbit.samples() {
            for component in [sample.re, sample.im] {
                for word in [
                    component.mantissa.to_bits(),
                    component.exponent as i64 as u64,
                ] {
                    hash = (hash ^ word).wrapping_mul(0x100000001b3);
                }
            }
        }
        serde_json::to_string(&Report {
            case: self.case,
            scene: if self.case == 11 {
                "boundary"
            } else {
                "interior"
            },
            bits: self.orbit.precision(),
            requested_iterations: CASES[self.case as usize].1,
            iterations: self.orbit.iterations(),
            escaped: self.orbit.status() == Status::Escaped,
            budget_ms: self.budget.as_secs_f64() * 1000.0,
            setup_ms: self.setup_ms,
            active_ms: self.active_ms,
            wall_ms,
            slices: slices.len(),
            slice_p50_ms: slices[slices.len() / 2],
            slice_p95_ms: slices[slices.len() * 95 / 100],
            slice_max_ms: slices[slices.len() - 1],
            checksum: format!("{hash:016x}"),
        })
        .map_err(|e| e.to_string())
    }
}
