//! Resumable CPU reference orbit, independent of GPU LoD and platform scheduling.
//!
//! Samples include Z_0 = 0, then Z_(n+1) = Z_n² + C, through the requested
//! iteration limit or the first |Z| > 256. The recurrence uses binary Dashu at
//! explicit fixed precision. Stored samples have 53-bit mantissas and separate
//! exponents, so conversion does not underflow at deep zooms. They are rounded
//! reference data, not a certified orbit or a GPU perturbation implementation.
//!
//! `advance` checks a soft wall-clock budget after every iteration. One iteration,
//! allocator/page-fault latency, and OS scheduling can overrun it. Cancellation
//! occurs before a slice: pass the current revision, and a stale job cannot append
//! samples. Drop a cancelled job and construct one for the latest camera. Callers
//! must yield to their event loop between slices; this type spawns no threads.

use crate::camera::{CameraError, Complex, Float, precision, top_bit};
use std::time::Duration;
use web_time::Instant;

pub const MAX_ORBIT_ITERATIONS: u32 = 1_000_000;

#[derive(Debug, thiserror::Error)]
pub enum ReferenceError {
    #[error(transparent)]
    Camera(#[from] CameraError),
    #[error("Reference point must be finite and have a supported exponent")]
    Point,
    #[error("Reference limit exceeds {MAX_ORBIT_ITERATIONS} iterations")]
    Limit,
    #[error("Could not allocate reference samples: {0}")]
    Allocation(#[from] std::collections::TryReserveError),
}

/// Signed mantissa in (-1, -0.5] ∪ [0.5, 1), or zero with exponent zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scaled {
    pub mantissa: f64,
    pub exponent: i32,
}

impl Scaled {
    fn from_float(value: &Float) -> Self {
        if value == &Float::ZERO {
            return Self {
                mantissa: 0.0,
                exponent: 0,
            };
        }
        let mut exponent = top_bit(value) + 1;
        let mut mantissa = (value.clone() >> exponent).to_f64().value();
        if mantissa.abs() == 1.0 {
            mantissa *= 0.5;
            exponent += 1;
        }
        Self {
            mantissa,
            exponent: i32::try_from(exponent).expect("validated reference exponent"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub re: Scaled,
    pub im: Scaled,
}

impl Sample {
    fn from_complex(value: &Complex) -> Self {
        Self {
            re: Scaled::from_float(&value.re),
            im: Scaled::from_float(&value.im),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Building,
    Complete,
    Escaped,
    Cancelled,
}

#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub iterations: u32,
    pub status: Status,
    pub elapsed: Duration,
}

pub struct Builder {
    revision: u64,
    point: Complex,
    current: Complex,
    squares: Complex,
    samples: Vec<Sample>,
    limit: u32,
    status: Status,
}

impl Builder {
    pub fn new(
        revision: u64,
        point: &Complex,
        bits: usize,
        limit: u32,
    ) -> Result<Self, ReferenceError> {
        let bits = precision(bits.max(point.precision()))?;
        if [&point.re, &point.im].into_iter().any(|v| {
            !v.repr().is_finite() || (v != &Float::ZERO && top_bit(v).unsigned_abs() > 1_000_000)
        }) {
            return Err(ReferenceError::Point);
        }
        if limit > MAX_ORBIT_ITERATIONS {
            return Err(ReferenceError::Limit);
        }
        let zero = Complex {
            re: Float::ZERO,
            im: Float::ZERO,
        }
        .with_precision(bits);
        let mut samples = Vec::new();
        // Reserve once, avoiding reallocations that copy a growing prefix in the
        // middle of a timed slice. Allocation/setup is measured by the benchmark.
        samples.try_reserve_exact(limit as usize + 1)?;
        samples.push(Sample::from_complex(&zero));
        Ok(Self {
            revision,
            point: point.with_precision(bits),
            current: zero.clone(),
            squares: zero,
            samples,
            limit,
            status: if limit == 0 {
                Status::Complete
            } else {
                Status::Building
            },
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn precision(&self) -> usize {
        self.point.precision()
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn iterations(&self) -> u32 {
        (self.samples.len() - 1) as u32
    }
    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }
    pub fn current(&self) -> &Complex {
        &self.current
    }

    /// A zero budget does no arithmetic. Complete/escaped jobs append nothing;
    /// a revision mismatch marks even a finished job cancelled. Callers must
    /// check status before publishing a prefix for the matching revision.
    pub fn advance(&mut self, current_revision: u64, budget: Duration) -> Progress {
        let started = Instant::now();
        if current_revision != self.revision {
            self.status = Status::Cancelled;
        }
        if budget != Duration::ZERO {
            while self.status == Status::Building {
                self.step();
                if started.elapsed() >= budget {
                    break;
                }
            }
        }
        Progress {
            iterations: self.iterations(),
            status: self.status,
            elapsed: started.elapsed(),
        }
    }

    fn step(&mut self) {
        let re = &self.squares.re - &self.squares.im + &self.point.re;
        let im = ((&self.current.re * &self.current.im) << 1) + &self.point.im;
        self.current = Complex { re, im };
        self.squares = Complex {
            re: self.current.re.sqr(),
            im: self.current.im.sqr(),
        };
        self.samples.push(Sample::from_complex(&self.current));
        if &self.squares.re + &self.squares.im > Float::from(65_536) {
            self.status = Status::Escaped;
        } else if self.iterations() == self.limit {
            self.status = Status::Complete;
        }
    }
}

#[cfg(test)]
mod tests;
