use super::*;
use crate::progressive::Quality;

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn worker_finishes_without_ui_frames_coalesces_edits_and_stops_on_drop() {
    let graphics = graphics();
    let (send, receive) = std::sync::mpsc::channel();
    let mut worker = Worker::new(&graphics, move || {
        let _ = send.send(());
    })
    .unwrap();
    let view = View::parse(["0", "0"], "0.001", 1, 1).unwrap();
    let mut settings = Settings {
        interior: [0, 255, 0],
        ..Default::default()
    };
    worker.update([73, 51], &view, &settings).unwrap();
    settings.interior = [0, 0, 255];
    settings.quality = Quality {
        min_lod: -2,
        max_lod: 2,
        budget_ms: 1.0,
    };
    worker.update([31, 19], &view, &settings).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let output = loop {
        let output = worker.output().unwrap();
        if output.complete {
            break output;
        }
        assert!(
            Instant::now() < deadline,
            "worker must progress without UI frames"
        );
        receive.recv_timeout(Duration::from_secs(5)).unwrap();
    };
    let mut target = Offscreen::new(&graphics, (31, 19));
    output.display.unwrap().draw(&mut target);
    assert!(pixels(&mut target).iter().all(|&p| p == [0, 0, 255, 255]));
    // The latest completed revision becomes idle, then shuts down even though
    // the worker owns a sender used by its GPU-completion notifications.
    while receive.try_recv().is_ok() {}
    assert!(matches!(
        receive.recv_timeout(Duration::from_millis(30)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    drop(worker);
    assert!(matches!(
        receive.recv_timeout(Duration::from_secs(5)),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)
    ));
}

fn wait(graphics: &Graphics, submission: wgpu::SubmissionIndex) {
    graphics
        .device()
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(30)),
        })
        .unwrap();
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn inherited_samples_are_loaded_instead_of_recomputed() {
    let graphics = graphics();
    let mut gpu = gpu::Gpu::new(&graphics);
    for perturbation in [false, true] {
        let view = View::parse(["0", "0"], "0.001", 1, 1).unwrap();
        let settings = Settings::default();
        if perturbation {
            let mut reference = fractals::reference::Builder::new(
                0,
                view.center(),
                view.precision(),
                settings.max_iterations,
            )
            .unwrap();
            reference.advance(0, Duration::from_secs(1));
            assert_eq!(reference.status(), fractals::reference::Status::Complete);
            gpu.upload_reference(reference.samples());
        }
        gpu.perturbation = perturbation;
        for (size, old_lod, new_lod, red) in [
            ([3, 3], -1, 0, 255),
            ([1, 1], 0, 1, 94),
            ([1, 1], 1, 2, 94),
            ([1, 1], 2, 3, 94),
        ] {
            gpu.resize(size);
            let images = gpu.images.as_ref().unwrap();
            let old_count = Grid::new(size, old_lod).samples.pow(2) as f32;
            // Real samples here are black. A synthetic red history sample proves
            // that the shader actually reuses history, not merely recomputes it.
            graphics.queue().write_texture(
                images.levels[0].texture.as_image_copy(),
                bytemuck::cast_slice(&[old_count, 0.0, 0.0, old_count]),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(16),
                    rows_per_image: Some(1),
                },
                wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
            let grid = Grid::new(size, new_lod);
            wait(
                &graphics,
                gpu.submit(gpu::Work {
                    index: 1,
                    grid,
                    previous: Some(Grid::new(size, old_lod)),
                    job: Job {
                        rect: Rect {
                            origin: [0; 2],
                            size,
                        },
                        begin: 0,
                        end: grid.samples.pow(2),
                    },
                    clear: true,
                    view: &view,
                    settings: &settings,
                }),
            );
            gpu.publish(
                1,
                Rect {
                    origin: [0; 2],
                    size,
                },
            );
            let mut target = Offscreen::new(&graphics, (size[0], size[1]));
            gpu.draw(&mut target);
            let actual = pixels(&mut target);
            for (i, color) in actual.iter().enumerate() {
                let expected = if i == actual.len() / 2 {
                    [red, 0, 0, 255]
                } else {
                    [0, 0, 0, 255]
                };
                assert!(
                    color.iter().zip(expected).all(|(&a, b)| a.abs_diff(b) <= 1),
                    "{i}: {color:?} != {expected:?}"
                );
            }
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn progressive_supersampling_matches_direct_sampling_and_linear_color_reference() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let size = [23, 17];
    let view = View::parse(["1.2", "0.9"], "0.5", 1, 1).unwrap();
    let mut settings = Settings::default();
    settings.palette.set_count(2);
    settings.palette.edit(0, 0.0, [255, 0, 0]);
    settings.palette.edit(1, 1.0, [0, 0, 255]);
    let mut target = Offscreen::new(&graphics, (size[0], size[1]));
    let mut outputs = Vec::new();
    for (min_lod, budget_ms) in [(-2, 1.0), (2, 16.0)] {
        settings.quality = Quality {
            min_lod,
            max_lod: 2,
            budget_ms,
        };
        finish(&mut renderer, size, &view, &settings);
        renderer.draw(&mut target);
        outputs.push(pixels(&mut target));
    }
    for (a, b) in outputs[0].iter().zip(&outputs[1]) {
        assert!(a.iter().zip(b).all(|(&a, &b)| a.abs_diff(b) <= 1));
    }
    let decode = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let encode = |c: f64| {
        let c = if c <= 0.0031308 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (c * 255.0).round() as u8
    };
    for y in 0..size[1] {
        for x in 0..size[0] {
            let mut sum = [0.0; 3];
            for b in 0..9 {
                for a in 0..9 {
                    let dx = f64::from(x) + (f64::from(a) + 0.5) / 9.0 - f64::from(size[0]) / 2.0;
                    let dy = f64::from(y) + (f64::from(b) + 0.5) / 9.0 - f64::from(size[1]) / 2.0;
                    let scale = view.vertical_span().to_f64().value() / f64::from(size[1]);
                    let c = reference(
                        view.center().re.to_f64().value() + dx * scale,
                        view.center().im.to_f64().value() - dy * scale,
                        &settings,
                    )
                    .unwrap();
                    for i in 0..3 {
                        sum[i] += decode(c[i]);
                    }
                }
            }
            let expected = sum.map(|c| encode(c / 81.0));
            let actual = outputs[0][(y * size[0] + x) as usize];
            assert!(
                actual[..3]
                    .iter()
                    .zip(expected)
                    .all(|(&a, b)| a.abs_diff(b) <= 2),
                "{x},{y}: {actual:?} != {expected:?}"
            );
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn coarse_grids_crop_without_stretching_or_shifting_pixel_centers() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let view = View::parse(["1.2", "0.9"], "0.5", 1, 1).unwrap();
    let mut settings = Settings::default();
    for size in [[73, 51], [74, 52], [2, 1]] {
        for lod in [-2, -1] {
            settings.quality.min_lod = lod;
            settings.quality.max_lod = lod;
            finish(&mut renderer, size, &view, &settings);
            let mut target = Offscreen::new(&graphics, (size[0], size[1]));
            renderer.draw(&mut target);
            let actual = pixels(&mut target);
            let grid = Grid::new(size, lod);
            for y in 0..size[1] {
                for x in 0..size[0] {
                    let point: [f64; 2] = std::array::from_fn(|axis| {
                        let p = f64::from([x, y][axis]) + 0.5;
                        let origin = f64::from(grid.origin[axis]);
                        let spacing = f64::from(grid.spacing);
                        origin + (((p - origin) / spacing).floor() + 0.5) * spacing
                            - f64::from(size[axis]) / 2.0
                    });
                    let scale = view.vertical_span().to_f64().value() / f64::from(size[1]);
                    if let Some(expected) = reference(
                        view.center().re.to_f64().value() + point[0] * scale,
                        view.center().im.to_f64().value() - point[1] * scale,
                        &settings,
                    ) {
                        assert!(
                            actual[(y * size[0] + x) as usize]
                                .iter()
                                .zip(expected)
                                .all(|(&a, b)| a.abs_diff(b) <= 3)
                        );
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn stale_work_cannot_publish_and_budget_edits_preserve_the_revision() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let size = [65, 33];
    let view = View::parse(["0", "0"], "0.001", 1, 1).unwrap();
    let mut settings = Settings {
        interior: [0, 255, 0],
        ..Default::default()
    };
    settings.quality.max_lod = 0;
    finish(&mut renderer, size, &view, &settings);
    let revision = renderer.revision;
    settings.quality.budget_ms = 1.0;
    renderer.update(size, &view, &settings).unwrap();
    assert_eq!(renderer.revision, revision);
    assert!(renderer.is_complete());
    settings.interior = [255, 0, 0];
    renderer.update(size, &view, &settings).unwrap();
    assert!(renderer.pending.is_some());
    settings.interior = [0, 0, 255];
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut target = Offscreen::new(&graphics, (size[0], size[1]));
    loop {
        renderer.update(size, &view, &settings).unwrap();
        renderer.draw(&mut target);
        let image = pixels(&mut target);
        assert!(
            image
                .iter()
                .all(|&p| p == [0, 255, 0, 255] || p == [0, 0, 255, 255])
        );
        if renderer.is_complete() {
            assert!(image.iter().all(|&p| p == [0, 0, 255, 255]));
            break;
        }
        assert!(Instant::now() < deadline);
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn completed_patches_replace_the_previous_level_before_the_whole_level_finishes() {
    let graphics = graphics();
    let size = [259, 131];
    let view = View::parse(["1.2", "0.9"], "0.5", 1, 1).unwrap();
    let mut settings = Settings::default();
    // Every tile contains high-frequency exterior color, so the first
    // published patch differs visibly without waiting for boundary tiles.
    settings.palette.set_count(2);
    settings.palette.edit(0, 0.0, [255, 0, 0]);
    settings.palette.edit(1, 0.01, [0, 0, 255]);
    settings.quality = Quality {
        min_lod: 0,
        max_lod: 0,
        budget_ms: 1.0,
    };
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let mut target = Offscreen::new(&graphics, (size[0], size[1]));
    finish(&mut renderer, size, &view, &settings);
    renderer.draw(&mut target);
    let before = pixels(&mut target);
    let mut direct = Renderer::new(&graphics, || {}).unwrap();
    settings.quality.min_lod = 1;
    settings.quality.max_lod = 1;
    finish(&mut direct, size, &view, &settings);
    direct.draw(&mut target);
    let after = pixels(&mut target);
    settings.quality.min_lod = 0;
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut observed = false;
    while !observed {
        renderer.update(size, &view, &settings).unwrap();
        if renderer.level == 1
            && renderer.patches.as_ref().unwrap().completed > 0
            && !renderer.is_complete()
        {
            renderer.draw(&mut target);
            let image = pixels(&mut target);
            let near =
                |a: &[u8; 4], b: &[u8; 4]| a.iter().zip(b).all(|(&a, &b)| a.abs_diff(b) <= 1);
            assert!(
                image
                    .iter()
                    .zip(&before)
                    .zip(&after)
                    .all(|((p, a), b)| near(p, a) || near(p, b))
            );
            observed = image.iter().zip(&before).any(|(p, b)| !near(p, b))
                && image.iter().zip(&after).any(|(p, b)| !near(p, b));
        }
        assert!(
            Instant::now() < deadline && !renderer.is_complete(),
            "no partial publication observed"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
