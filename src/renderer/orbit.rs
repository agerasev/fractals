//! One camera-center reference shared by all patches/LoDs. Image revisions and
//! reference generations are distinct: palette edits, smaller iteration limits,
//! and layout changes retain a sufficiently precise orbit. Replacing the point
//! or requiring more precision/iterations drops the old incremental job.

use crate::{
    settings::{Arithmetic, MAX_ITERATIONS, Settings},
    view::View,
};
use fractals::{
    camera::{Complex, Float},
    reference::{Builder, Status},
};
use std::{io, time::Duration};

pub const SLICE: Duration = Duration::from_millis(2);
pub const TEXTURE_WIDTH: u32 = 256;

struct Cached {
    point: Complex,
    limit: u32,
    builder: Builder,
    uploaded: bool,
}

#[derive(Default)]
pub struct Orbit {
    cached: Option<Cached>,
    generation: u64,
    pub enabled: bool,
}

impl Orbit {
    pub fn configure(&mut self, view: &View, settings: &Settings, height: u32) -> io::Result<()> {
        let samples = 3_u32.pow(settings.quality.normalized().max_lod.max(0) as u32);
        self.enabled = match settings.arithmetic {
            Arithmetic::Direct => false,
            Arithmetic::Perturbation => true,
            Arithmetic::Auto => {
                let spacing = view.vertical_span() / (u64::from(height) * u64::from(samples));
                let magnitude = [&view.center().re, &view.center().im]
                    .into_iter()
                    .fold(Float::ONE, |m, v| m.max(v.clone()).max(-v));
                spacing < (magnitude >> 18)
            }
        };
        if !self.enabled {
            return Ok(());
        }
        let mut prepared = view.clone();
        prepared
            .prepare(height, samples)
            .map_err(io::Error::other)?;
        let limit = settings.max_iterations.clamp(1, MAX_ITERATIONS);
        if self.cached.as_ref().is_some_and(|old| {
            old.point == *prepared.center()
                && old.builder.precision() >= prepared.precision()
                && (old.limit >= limit || old.builder.status() == Status::Escaped)
        }) {
            return Ok(());
        }
        self.generation = self.generation.wrapping_add(1);
        self.cached = Some(Cached {
            point: prepared.center().clone(),
            limit,
            builder: Builder::new(
                self.generation,
                prepared.center(),
                prepared.precision(),
                limit,
            )
            .map_err(io::Error::other)?,
            uploaded: false,
        });
        Ok(())
    }

    pub fn building(&self) -> bool {
        self.enabled
            && self
                .cached
                .as_ref()
                .is_some_and(|c| c.builder.status() == Status::Building)
    }

    /// One soft CPU slice; the owning worker/frame loop schedules the next call.
    pub fn advance(&mut self) {
        if self.building() {
            self.cached
                .as_mut()
                .expect("enabled reference")
                .builder
                .advance(self.generation, SLICE);
        }
    }

    pub fn upload(&mut self, gpu: &mut super::gpu::Gpu) {
        if !self.enabled {
            gpu.perturbation = false;
            return;
        }
        let cached = self.cached.as_mut().expect("configured reference");
        assert!(cached.builder.status() != Status::Building);
        if !cached.uploaded {
            gpu.upload_reference(cached.builder.samples());
            cached.uploaded = true;
        }
        gpu.perturbation = true;
    }

    pub fn status(&self) -> String {
        if !self.enabled {
            return "Direct f32".into();
        }
        let cached = self.cached.as_ref().expect("configured reference");
        if self.building() {
            format!(
                "Reference: {}/{} iterations · {} bits\nCPU slices: 2 ms target",
                cached.builder.iterations(),
                cached.limit,
                cached.builder.precision()
            )
        } else {
            format!(
                "Perturbation · {}-bit reference",
                cached.builder.precision()
            )
        }
    }
}

/// GPU complex values share an exponent. A zero component must not choose that
/// exponent, otherwise a tiny nonzero imaginary/real component would underflow.
pub fn encode(sample: fractals::reference::Sample) -> [f32; 4] {
    let exponent = [sample.re, sample.im]
        .into_iter()
        .filter(|v| v.mantissa != 0.0)
        .map(|v| v.exponent)
        .max()
        .unwrap_or(0);
    let component = |v: fractals::reference::Scaled| {
        if v.mantissa == 0.0 || v.exponent - exponent < -120 {
            0.0
        } else {
            (v.mantissa * 2.0_f64.powi(v.exponent - exponent)) as f32
        }
    };
    [
        component(sample.re),
        component(sample.im),
        exponent as f32,
        0.0,
    ]
}

pub fn pixel_scale(view: &View, height: u32) -> [f32; 2] {
    let value = view.vertical_span() / height;
    let exponent = value.repr().exponent() + value.digits() as isize;
    [(value >> exponent).to_f32().value(), exponent as f32]
}

#[cfg(test)]
mod tests {
    use super::*;
    use fractals::reference::{Sample, Scaled};

    #[test]
    fn cache_retains_color_changes_but_replaces_precision_depth_and_point() {
        let mut orbit = Orbit::default();
        let mut settings = Settings {
            arithmetic: Arithmetic::Perturbation,
            ..Default::default()
        };
        let mut view = View::parse(["-2", "0"], "1e-80", 800, 9).unwrap();
        orbit.configure(&view, &settings, 800).unwrap();
        let first = orbit.generation;
        settings.interior = [255; 3];
        settings.quality.max_lod = 1;
        settings.max_iterations = 32;
        orbit.configure(&view, &settings, 800).unwrap();
        assert_eq!(orbit.generation, first);
        settings.max_iterations = 1024;
        orbit.configure(&view, &settings, 800).unwrap();
        assert_ne!(orbit.generation, first);
        let second = orbit.generation;
        view.pan([1.0, 0.0], 800, 9).unwrap();
        orbit.configure(&view, &settings, 800).unwrap();
        assert_ne!(orbit.generation, second);
        let third = orbit.generation;
        view.edit(2, "1e-400", 800, 9).unwrap();
        orbit.configure(&view, &settings, 800).unwrap();
        assert_ne!(orbit.generation, third);
    }

    #[test]
    fn auto_uses_finest_spacing_and_scale_encoding_preserves_tiny_exponents() {
        let mut orbit = Orbit::default();
        let settings = Settings::default();
        orbit.configure(&View::default(), &settings, 800).unwrap();
        assert!(!orbit.enabled);
        let view = View::parse(["-2", "0"], "1e-400", 800, 27).unwrap();
        orbit.configure(&view, &settings, 800).unwrap();
        assert!(orbit.enabled && orbit.building());
        let [mantissa, exponent] = pixel_scale(&view, 800);
        assert!((0.5..=1.0).contains(&mantissa));
        assert!(exponent < -1300.0);
        assert_eq!(
            encode(Sample {
                re: Scaled {
                    mantissa: 0.0,
                    exponent: 0
                },
                im: Scaled {
                    mantissa: 0.75,
                    exponent: -2000
                }
            }),
            [0.0, 0.75, -2000.0, 0.0]
        );
    }
}
