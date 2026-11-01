//! Threefold sampling and patch scheduling, independent of GPU resources.
//!
//! LoD 0 samples physical pixel centers. Negative levels use cells 3^(-LoD)
//! pixels wide; positive levels use a centered 3^LoD square grid per pixel.
//! Coarse grids are padded symmetrically and cropped, never stretched. Their
//! dimensions have the canvas's parity, so each center survives refinement.

use std::time::Duration;

pub const MIN_LOD: i32 = -4;
pub const MAX_LOD: i32 = 3;
pub const PATCH_SIDE: u32 = 128;
const MIN_BATCH_WORK: f64 = 16_384.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub min_lod: i32,
    pub max_lod: i32,
    pub budget_ms: f32,
}

impl Default for Quality {
    fn default() -> Self {
        Self {
            min_lod: -2,
            max_lod: 2,
            budget_ms: 4.0,
        }
    }
}

impl Quality {
    pub fn normalized(self) -> Self {
        let min_lod = self.min_lod.clamp(MIN_LOD, MAX_LOD);
        Self {
            min_lod,
            max_lod: self.max_lod.clamp(min_lod, MAX_LOD),
            budget_ms: if self.budget_ms.is_finite() {
                self.budget_ms.clamp(1.0, 16.0)
            } else {
                4.0
            },
        }
    }
}

pub fn label(lod: i32) -> String {
    if lod < 0 {
        format!("1/{} resolution", 3_u32.pow((-lod) as u32))
    } else {
        format!("{} samples/pixel", 9_u32.pow(lod as u32))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub size: [u32; 2],
    pub origin: [i32; 2],
    pub spacing: u32,
    pub samples: u32,
}

impl Grid {
    pub fn new(size: [u32; 2], lod: i32) -> Self {
        assert!((MIN_LOD..=MAX_LOD).contains(&lod));
        assert!(size.iter().all(|&n| n > 0));
        let spacing = 3_u32.pow((-lod).max(0) as u32);
        let cells = size.map(|n| {
            let cells = n.div_ceil(spacing);
            cells + ((cells ^ n) & 1)
        });
        let origin = std::array::from_fn(|i| -((cells[i] * spacing - size[i]) as i32 / 2));
        Self {
            size: cells,
            origin,
            spacing,
            samples: 3_u32.pow(lod.max(0) as u32),
        }
    }

    pub fn uniform(self) -> [f32; 4] {
        [
            self.origin[0] as f32,
            self.origin[1] as f32,
            self.spacing as f32,
            self.samples as f32,
        ]
    }

    pub fn display_rect(self, rect: Rect, canvas: [u32; 2]) -> Option<Rect> {
        let begin: [u32; 2] = std::array::from_fn(|i| {
            (self.origin[i] + (rect.origin[i] * self.spacing) as i32).clamp(0, canvas[i] as i32)
                as u32
        });
        let end: [u32; 2] = std::array::from_fn(|i| {
            (self.origin[i] + ((rect.origin[i] + rect.size[i]) * self.spacing) as i32)
                .clamp(0, canvas[i] as i32) as u32
        });
        let size = std::array::from_fn(|i| end[i] - begin[i]);
        size.iter().all(|&n| n > 0).then_some(Rect {
            origin: begin,
            size,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

impl Rect {
    pub fn area(self) -> u32 {
        self.size[0] * self.size[1]
    }

    fn split(self) -> [Self; 2] {
        let axis = usize::from(self.size[1] > self.size[0]);
        let mut a = self;
        let mut b = self;
        a.size[axis] /= 2;
        b.size[axis] -= a.size[axis];
        b.origin[axis] += a.size[axis];
        [a, b]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Job {
    pub rect: Rect,
    pub begin: u32,
    pub end: u32,
}

impl Job {
    pub fn work(self) -> u32 {
        self.rect.area() * (self.end - self.begin)
    }
}

pub struct Patches {
    remaining: Vec<(Rect, u32)>,
    pub completed: u32,
    pub grid: Grid,
}

impl Patches {
    pub fn new(grid: Grid) -> Self {
        let [width, height] = grid.size;
        let mut remaining = Vec::new();
        for y in (0..height).step_by(PATCH_SIDE as usize) {
            for x in (0..width).step_by(PATCH_SIDE as usize) {
                remaining.push((
                    Rect {
                        origin: [x, y],
                        size: [PATCH_SIDE.min(width - x), PATCH_SIDE.min(height - y)],
                    },
                    0,
                ));
            }
        }
        // Pop the nearest patch first, retaining deterministic tie ordering.
        remaining.sort_by_key(|(r, _)| {
            let dx = i64::from(2 * r.origin[0] + r.size[0]) - i64::from(width);
            let dy = i64::from(2 * r.origin[1] + r.size[1]) - i64::from(height);
            std::cmp::Reverse(dx * dx + dy * dy)
        });
        Self {
            remaining,
            completed: 0,
            grid,
        }
    }

    pub fn next(&mut self, work: u32) -> Option<Job> {
        let (mut rect, begin) = self.remaining.pop()?;
        let work = work.max(1);
        while rect.area() > work {
            let [a, b] = rect.split();
            self.remaining.push((b, begin));
            rect = a;
        }
        let count = self.grid.samples.pow(2);
        let end = (begin + (work / rect.area()).clamp(1, 32)).min(count);
        Some(Job { rect, begin, end })
    }

    pub fn complete(&mut self, job: Job) -> bool {
        let finished = job.end == self.grid.samples.pow(2);
        if finished {
            self.completed += job.rect.area();
        } else {
            self.remaining.push((job.rect, job.end));
        }
        finished
    }

    pub fn done(&self) -> bool {
        self.completed == self.grid.size[0] * self.grid.size[1]
    }
}

/// Completion latency includes submission and driver overhead. This is a soft
/// work target, not a GPU deadline; fractal cost can jump between adjacent tiles.
pub struct Budget {
    units_per_ms: f64,
    iterations: u32,
}

impl Budget {
    pub fn new(iterations: u32) -> Self {
        Self {
            units_per_ms: 4_194_304.0 / f64::from(iterations.max(1)),
            iterations,
        }
    }

    pub fn work(&self, milliseconds: f32) -> u32 {
        // Also bound worst-case orbit work when moving from a cheap patch to a
        // difficult one. Timing feedback cannot predict that change in advance.
        let cap = (16_777_216.0 * f64::from(milliseconds) / f64::from(self.iterations.max(1)))
            .clamp(1.0, 524_288.0);
        // Queue/presentation overhead does not shrink with the patch. Without
        // a floor, that fixed latency drives feedback down to one-pixel jobs.
        // Retain useful parallel work, still respecting the orbit-work cap.
        (self.units_per_ms * f64::from(milliseconds)).clamp(MIN_BATCH_WORK.min(cap), cap) as u32
    }

    pub fn observe(&mut self, work: u32, elapsed: Duration) {
        let measured = f64::from(work) / (elapsed.as_secs_f64() * 1000.0).max(0.05);
        self.units_per_ms = measured.clamp(self.units_per_ms * 0.125, self.units_per_ms * 2.0);
    }
}

#[cfg(test)]
mod tests;
