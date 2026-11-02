use super::*;
use crate::{progressive::Quality, settings::Arithmetic};
use fractals::camera::Float;

// Direct arbitrary-precision iteration at each physical sample, independently
// of reference generation, exponent packing, and the perturbation recurrence.
fn precise_sample(
    view: &View,
    position: [f64; 2],
    size: [u32; 2],
    settings: &Settings,
) -> [f64; 3] {
    let scale = view.vertical_span() / size[1];
    let c = fractals::camera::Complex {
        re: &view.center().re
            + &scale * Float::try_from(position[0] - f64::from(size[0]) / 2.0).unwrap(),
        im: &view.center().im
            - &scale * Float::try_from(position[1] - f64::from(size[1]) / 2.0).unwrap(),
    };
    let mut x = Float::ZERO.with_precision(view.precision()).value();
    let mut y = x.clone();
    let mut color = settings.interior.map(|v| f32::from(v) / 255.0);
    for n in 1..=settings.max_iterations {
        let re = x.sqr() - y.sqr() + &c.re;
        y = ((&x * &y) << 1) + &c.im;
        x = re;
        let norm = x.sqr() + y.sqr();
        if norm > Float::from(65_536) {
            let count = f64::from(n) + 1.0 - (0.5 * norm.to_f64().value().ln()).log2();
            color = settings.palette.sample(count as f32);
            break;
        }
    }
    color.map(|v| {
        let v = f64::from(v);
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    })
}

fn precise_pixel(
    view: &View,
    pixel: [u32; 2],
    size: [u32; 2],
    n: u32,
    settings: &Settings,
) -> [u8; 4] {
    let mut sum = [0.0; 3];
    for b in 0..n {
        for a in 0..n {
            let color = precise_sample(
                view,
                [
                    f64::from(pixel[0]) + (f64::from(a) + 0.5) / f64::from(n),
                    f64::from(pixel[1]) + (f64::from(b) + 0.5) / f64::from(n),
                ],
                size,
                settings,
            );
            for i in 0..3 {
                sum[i] += color[i];
            }
        }
    }
    let rgb = sum.map(|v| {
        let v = v / f64::from(n * n);
        let srgb = if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (255.0 * srgb).round() as u8
    });
    [rgb[0], rgb[1], rgb[2], 255]
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn perturbation_matches_bigfloat_beyond_f32_and_f64_exponent_ranges() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let settings = Settings {
        arithmetic: Arithmetic::Perturbation,
        max_iterations: 2048,
        ..Default::default()
    };
    let size = [7, 5];
    for (center, span) in [
        (["-2", "0"], "1e-12"),
        (["-2", "0"], "1e-80"),
        (["-2", "0"], "1e-400"),
        (["0", "1"], "1e-80"),
        (["0", "1"], "1e-400"),
    ] {
        let view = View::parse(center, span, size[1], 1).unwrap();
        let mut target = Offscreen::new(&graphics, (size[0], size[1]));
        render(&mut renderer, &mut target, &view, &settings);
        let image = pixels(&mut target);
        assert!(
            image.iter().any(|p| p != &image[0]),
            "{center:?}/{span}: must resolve distinct deep pixels"
        );
        for y in 0..size[1] {
            for x in 0..size[0] {
                let expected = precise_pixel(&view, [x, y], size, 1, &settings);
                let actual = image[(y * size[0] + x) as usize];
                assert!(
                    actual
                        .iter()
                        .zip(expected)
                        .all(|(&a, b)| a.abs_diff(b) <= 3),
                    "{center:?}, span {span}, pixel {x},{y}: {actual:?} != {expected:?}"
                );
            }
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn deep_progression_matches_direct_supersampling_and_centered_bigfloat_samples() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    for size in [[11, 7], [10, 8]] {
        let view = View::parse(["-2", "0"], "1e-24", size[1], 3).unwrap();
        let mut settings = Settings {
            arithmetic: Arithmetic::Perturbation,
            max_iterations: 256,
            quality: Quality {
                min_lod: -2,
                max_lod: 1,
                budget_ms: 1.0,
            },
            ..Default::default()
        };
        let mut target = Offscreen::new(&graphics, (size[0], size[1]));
        finish(&mut renderer, size, &view, &settings);
        renderer.draw(&mut target);
        let progressive = pixels(&mut target);
        settings.quality.min_lod = 1;
        finish(&mut renderer, size, &view, &settings);
        renderer.draw(&mut target);
        let direct = pixels(&mut target);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let i = (y * size[0] + x) as usize;
                let expected = precise_pixel(&view, [x, y], size, 3, &settings);
                assert!(
                    progressive[i]
                        .iter()
                        .zip(direct[i])
                        .all(|(&a, b)| a.abs_diff(b) <= 1)
                );
                assert!(
                    progressive[i]
                        .iter()
                        .zip(expected)
                        .all(|(&a, b)| a.abs_diff(b) <= 3),
                    "{size:?}/{x},{y}: {:?} != {expected:?}",
                    progressive[i]
                );
            }
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn rebasing_preserves_pixels_that_outlive_an_escaped_reference() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let settings = Settings {
        arithmetic: Arithmetic::Perturbation,
        max_iterations: 128,
        ..Default::default()
    };
    let view = View::parse(["1", "0"], "3", 3, 1).unwrap();
    let mut target = Offscreen::new(&graphics, (3, 3));
    render(&mut renderer, &mut target, &view, &settings);
    let image = pixels(&mut target);
    for y in 0..3 {
        for x in 0..3 {
            let expected = precise_pixel(&view, [x, y], [3, 3], 1, &settings);
            assert!(
                image[(3 * y + x) as usize]
                    .iter()
                    .zip(expected)
                    .all(|(&a, b)| a.abs_diff(b) <= 2),
                "{x},{y}: {:?} != {expected:?}",
                image[(3 * y + x) as usize]
            );
        }
    }
    assert_eq!(
        image[3],
        [0, 0, 0, 255],
        "c=0 must stay interior after reference escape"
    );
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn replacing_an_incomplete_reference_cannot_publish_the_old_view() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let size = [5, 3];
    let deep = View::parse(["-0.12", "0.74"], "1e-2000", size[1], 1).unwrap();
    let mut settings = Settings {
        arithmetic: Arithmetic::Perturbation,
        max_iterations: MAX_ITERATIONS,
        interior: [255, 0, 0],
        ..Default::default()
    };
    renderer.update(size, &deep, &settings).unwrap();
    assert!(renderer.needs_cpu_work());
    assert!(renderer.pending.is_none());
    let view = View::parse(["0", "0"], "1e-100", size[1], 1).unwrap();
    settings.max_iterations = 32;
    settings.interior = [0, 255, 0];
    finish(&mut renderer, size, &view, &settings);
    let mut target = Offscreen::new(&graphics, (size[0], size[1]));
    renderer.draw(&mut target);
    assert!(pixels(&mut target).iter().all(|p| *p == [0, 255, 0, 255]));
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn native_worker_continues_reference_slices_without_ui_frames() {
    let graphics = graphics();
    let (send, receive) = std::sync::mpsc::channel();
    let mut worker = Worker::new(&graphics, move || {
        let _ = send.send(());
    })
    .unwrap();
    let view = View::parse(["-0.12", "0.74"], "1e-2000", 1, 1).unwrap();
    let settings = Settings {
        arithmetic: Arithmetic::Perturbation,
        max_iterations: 4096,
        interior: [23, 87, 191],
        quality: Quality {
            min_lod: 0,
            max_lod: 0,
            budget_ms: 1.0,
        },
        ..Default::default()
    };
    worker.update([1, 1], &view, &settings).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut saw_reference = false;
    loop {
        receive.recv_timeout(Duration::from_secs(5)).unwrap();
        let output = worker.output().unwrap();
        saw_reference |= output.status.starts_with("Reference:");
        if output.complete {
            assert!(
                saw_reference,
                "workload must exercise continuation between CPU slices"
            );
            let mut target = Offscreen::new(&graphics, (1, 1));
            output.display.unwrap().draw(&mut target);
            assert_eq!(pixels(&mut target), [[23, 87, 191, 255]]);
            break;
        }
        assert!(Instant::now() < deadline, "reference continuation stalled");
    }
}
