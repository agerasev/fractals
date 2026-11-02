//! Incremental fragment-shader rendering with one GPU sample batch in flight.
//!
//! Two RGBA32F images alternate as previous/current levels, storing linear RGB
//! sums and sample counts. A small scratch attachment avoids read/write feedback;
//! completed patches resolve into a persistent sRGB-valued RGBA8 display image.
//! Memory does not grow with supersampling depth. The first level replaces the
//! previous view atomically; subsequent levels publish completed patches.
//!
//! Camera, extent, visual settings, or LoD bounds create a new revision. A stale
//! batch may finish but cannot publish. Budget edits do not invalidate samples.
//! Native completion waits run off the UI thread; web polls without waiting.
//! The measured submission-to-completion latency is a soft budget, not a hard GPU deadline. See `progressive` for grid
//! and scheduling contracts. Unescaped points are not proof of set membership;
//! perturbation retains f32 relative precision with an extended exponent range.

#[cfg(not(target_arch = "wasm32"))]
mod completion;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
use web as completion;
#[cfg(target_arch = "wasm32")]
pub use web::Worker;
mod orbit;
#[cfg(not(target_arch = "wasm32"))]
mod worker;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::Worker;
mod gpu;

use crate::{
    progressive::{Budget, Grid, Job, Patches, Rect, label},
    settings::{MAX_ITERATIONS, Settings},
    view::View,
};
use std::io;
use web_time::Instant;
use wgame::gfx::Graphics;
#[cfg(test)]
use wgame::gfx::Target;

#[derive(Clone, Default)]
pub struct Output {
    pub display: Option<gpu::Display>,
    pub status: String,
    pub complete: bool,
}

struct Snapshot {
    size: [u32; 2],
    view: View,
    settings: Settings,
}

struct Pending {
    revision: u64,
    job: Job,
}

pub struct Renderer {
    gpu: gpu::Gpu,
    orbit: orbit::Orbit,
    completion: completion::Completion,
    snapshot: Option<Snapshot>,
    revision: u64,
    pending: Option<Pending>,
    patches: Option<Patches>,
    level: i32,
    previous: Option<Grid>,
    index: usize,
    clear: bool,
    budget: Budget,
    last_batch_ms: f64,
}

impl Renderer {
    pub fn new(graphics: &Graphics, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        Ok(Self {
            gpu: gpu::Gpu::new(graphics),
            orbit: orbit::Orbit::default(),
            completion: completion::Completion::new(graphics, wake)?,
            snapshot: None,
            revision: 0,
            pending: None,
            patches: None,
            level: 0,
            previous: None,
            index: 0,
            clear: true,
            budget: Budget::new(512),
            last_batch_ms: 0.0,
        })
    }

    /// Observe current parameters, retire completed work, and submit at most one
    /// new batch. The worker calls this when it receives updated input.
    pub fn update(&mut self, size: [u32; 2], view: &View, settings: &Settings) -> io::Result<()> {
        let quality = settings.quality.normalized();
        let changed = self.snapshot.as_ref().is_none_or(|old| {
            old.size != size
                || old.view != *view
                || old.view.precision() != view.precision()
                || !old.settings.same_image(settings)
                || old.settings.quality.min_lod != quality.min_lod
                || old.settings.quality.max_lod != quality.max_lod
        });
        if changed {
            self.orbit.configure(view, settings, size[1])?;
            self.revision = self.revision.wrapping_add(1);
            self.gpu.resize(size);
            self.level = quality.min_lod;
            self.patches = Some(Patches::new(Grid::new(size, self.level)));
            self.previous = None;
            self.index = 0;
            self.clear = true;
            // Extended-exponent arithmetic costs more than a direct f32 step;
            // retain parallelism while reducing its worst-case work cap.
            self.budget = Budget::new(
                settings.max_iterations.clamp(1, MAX_ITERATIONS)
                    * if self.orbit.enabled { 16 } else { 1 },
            );
            self.snapshot = Some(Snapshot {
                size,
                view: view.clone(),
                settings: settings.clone(),
            });
        }
        self.snapshot
            .as_mut()
            .expect("snapshot initialized")
            .settings
            .quality = quality;
        // Do at most one CPU slice per call. Old GPU work can finish while the
        // next reference is built, but its revision cannot publish afterwards.
        self.orbit.advance();
        if self.orbit.building() {
            return Ok(());
        }
        if self.pending.is_some() {
            if let Some(elapsed) = self.completion.poll()? {
                let pending = self.pending.take().expect("completion belongs to a batch");
                if pending.revision == self.revision {
                    self.last_batch_ms = elapsed.as_secs_f64() * 1000.0;
                    self.budget.observe(pending.job.work(), elapsed);
                    let patches = self.patches.as_mut().expect("revision has patches");
                    let patch_done = patches.complete(pending.job);
                    if self.previous.is_some() && patch_done {
                        if let Some(rect) = patches.grid.display_rect(pending.job.rect, size) {
                            self.gpu.publish(self.index, rect);
                        }
                    } else if patches.done() {
                        self.gpu.publish(
                            self.index,
                            Rect {
                                origin: [0; 2],
                                size,
                            },
                        );
                    }
                    if patches.done() && self.level < quality.max_lod {
                        self.previous = Some(patches.grid);
                        self.level += 1;
                        self.index = 1 - self.index;
                        self.clear = true;
                        self.patches = Some(Patches::new(Grid::new(size, self.level)));
                    }
                }
            } else {
                return Ok(());
            }
        }
        self.orbit.upload(&mut self.gpu);
        let patches = self.patches.as_mut().expect("revision has patches");
        if let Some(job) = patches.next(self.budget.work(quality.budget_ms)) {
            let snapshot = self.snapshot.as_ref().expect("revision has snapshot");
            let started = Instant::now();
            let submission = self.gpu.submit(gpu::Work {
                index: self.index,
                grid: patches.grid,
                previous: self.previous,
                job,
                clear: self.clear,
                view: &snapshot.view,
                settings: &snapshot.settings,
            });
            self.clear = false;
            self.completion.track(submission, started)?;
            self.pending = Some(Pending {
                revision: self.revision,
                job,
            });
        }
        Ok(())
    }

    pub fn is_complete(&self) -> bool {
        !self.orbit.building()
            && self.pending.is_none()
            && self.patches.as_ref().is_some_and(Patches::done)
    }

    /// Continue the latest revision when its GPU batch completes. This may run
    /// independently of content frames, on the renderer's owning thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn advance(&mut self) -> io::Result<()> {
        if let Some(snapshot) = &self.snapshot {
            let (size, view, settings) = (
                snapshot.size,
                snapshot.view.clone(),
                snapshot.settings.clone(),
            );
            self.update(size, &view, &settings)?;
        }
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn needs_cpu_work(&self) -> bool {
        self.orbit.building()
    }

    pub fn status(&self) -> String {
        if self.orbit.building() {
            return self.orbit.status();
        }
        let Some(patches) = &self.patches else {
            return "Preparing renderer".into();
        };
        let progress = 100.0 * f64::from(patches.completed)
            / f64::from(patches.grid.size[0] * patches.grid.size[1]);
        let state = if self.is_complete() {
            "complete".into()
        } else {
            format!("{progress:.0}%")
        };
        format!(
            "{}\n{} · {state} · last batch {:.1} ms",
            self.orbit.status(),
            label(self.level),
            self.last_batch_ms
        )
    }

    /// Present only resolved samples. Submit this target before drawing another
    /// viewport: the renderer owns one presentation-uniform buffer.
    #[cfg(test)]
    pub fn draw(&self, target: &mut impl Target) {
        self.gpu.draw(target);
    }
}

#[cfg(test)]
mod benchmark;
#[cfg(test)]
mod tests;
