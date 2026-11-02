//! Headless end-to-end refinement benchmark. Includes encoding, queue latency,
//! completion-worker scheduling, and final resolve; excludes window presentation.
//! This is not a GPU timestamp measurement or a frame-rate benchmark.

use super::*;
use crate::progressive::Quality;
use std::{sync::mpsc, time::Duration};

#[test]
#[ignore = "manual performance measurement; see README"]
fn progressive_benchmark() {
    let graphics = tests::graphics();
    eprintln!(
        "scene,size,budget_ms,coarse_ms,total_ms,batches,batch_p50_ms,batch_p95_ms,batch_max_ms"
    );
    for (scene, size, budget_ms, max_lod) in [
        ("overview", [512, 384], 1.0, 2),
        ("overview", [960, 640], 4.0, 2),
        ("overview", [512, 384], 16.0, 2),
        ("interior", [128, 128], 4.0, 1),
        ("deep-80", [129, 97], 4.0, 1),
        ("deep-400", [65, 49], 4.0, 1),
    ] {
        let (sender, receiver) = mpsc::channel();
        let mut renderer = Renderer::new(&graphics, move || {
            let _ = sender.send(());
        })
        .unwrap();
        let settings = Settings {
            max_iterations: if scene == "deep-400" { 2048 } else { 512 },
            quality: Quality {
                min_lod: -2,
                max_lod,
                budget_ms,
            },
            ..Default::default()
        };
        let view = if scene == "interior" {
            View::parse(["0", "0"], "0.001", 1, 1).unwrap()
        } else if scene.starts_with("deep") {
            View::parse(
                ["0", "1"],
                if scene == "deep-80" {
                    "1e-80"
                } else {
                    "1e-400"
                },
                size[1],
                3,
            )
            .unwrap()
        } else {
            View::default()
        };
        let started = Instant::now();
        let mut coarse = None;
        let mut batches = Vec::new();
        renderer.update(size, &view, &settings).unwrap();
        while !renderer.is_complete() {
            let pending = renderer.pending.is_some();
            if !renderer.needs_cpu_work() {
                receiver.recv_timeout(Duration::from_secs(30)).unwrap();
            }
            renderer.advance().unwrap();
            if pending {
                batches.push(renderer.last_batch_ms);
            }
            if renderer.level > settings.quality.min_lod && coarse.is_none() {
                coarse = Some(started.elapsed());
            }
            assert!(started.elapsed() < Duration::from_secs(90));
        }
        graphics
            .device()
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(30)),
            })
            .unwrap();
        let elapsed = started.elapsed();
        batches.sort_by(f64::total_cmp);
        eprintln!(
            "{scene},{}x{},{budget_ms},{:.2},{:.2},{},{:.2},{:.2},{:.2}",
            size[0],
            size[1],
            coarse.unwrap().as_secs_f64() * 1000.0,
            elapsed.as_secs_f64() * 1000.0,
            batches.len(),
            batches[batches.len() / 2],
            batches[batches.len() * 95 / 100],
            batches[batches.len() - 1]
        );
        if size == [960, 640]
            && let Some(path) = std::env::var_os("FRACTALS_TEST_IMAGE")
        {
            let mut target = wgame::gfx::Offscreen::new(&graphics, (size[0], size[1]));
            renderer.draw(&mut target);
            let mut image = b"P6\n960 640\n255\n".to_vec();
            for pixel in tests::pixels(&mut target) {
                image.extend_from_slice(&pixel[..3]);
            }
            std::fs::write(path, image).unwrap();
        }
    }
}
