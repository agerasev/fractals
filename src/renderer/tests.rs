use super::*;
use crate::palette::MAX_STOPS;
use std::time::Duration;
use wgame::{
    gfx::Offscreen,
    glam::{Vec2, Vec4},
};

pub(super) fn graphics() -> Graphics {
    futures::executor::block_on(async {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&Default::default())
            .await
            .expect("GPU tests require an adapter (Mesa lavapipe works)");
        eprintln!("Adapter: {:?}", adapter.get_info());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await
            .unwrap();
        Graphics::new(adapter, device, queue, wgpu::TextureFormat::Rgba8Unorm)
    })
}

pub(super) fn pixels(target: &mut Offscreen) -> Vec<[u8; 4]> {
    let (width, height) = target.size();
    let stride = (width * 4).div_ceil(256) * 256;
    let buffer = target
        .state()
        .device()
        .create_buffer(&wgpu::BufferDescriptor {
            label: Some("test readback"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
    let texture = target.texture().clone();
    target.encoder().copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    let submission = target.submit();
    let (send, receive) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
    target
        .state()
        .device()
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(30)),
        })
        .unwrap();
    receive
        .recv_timeout(Duration::from_secs(30))
        .unwrap()
        .unwrap();
    let mapped = buffer.slice(..).get_mapped_range().unwrap();
    let pixels = mapped
        .chunks(stride as usize)
        .flat_map(|row| row[..width as usize * 4].as_chunks::<4>().0.iter().copied())
        .collect();
    drop(mapped);
    buffer.unmap();
    pixels
}

fn finish(renderer: &mut Renderer, size: [u32; 2], view: &View, settings: &Settings) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        renderer.update(size, view, settings).unwrap();
        if renderer.is_complete() {
            break;
        }
        assert!(Instant::now() < deadline, "renderer did not complete");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn render(renderer: &mut Renderer, target: &mut impl Target, view: &View, settings: &Settings) {
    let mut settings = settings.clone();
    settings.quality.min_lod = 0;
    settings.quality.max_lod = 0;
    let (w, h) = target.size();
    finish(renderer, [w, h], view, &settings);
    renderer.draw(target);
}

// An f64 oracle checks GPU coordinates, iteration indexing, logarithms, and
// palette values. Comparisons avoid long chaotic orbits where f32 legitimately
// disagrees; known interior points are checked separately.
fn reference(cx: f64, cy: f64, settings: &Settings) -> Option<[u8; 4]> {
    let (mut x, mut y) = (0.0, 0.0);
    for n in 1..=24 {
        (x, y) = (x * x - y * y + cx, 2.0 * x * y + cy);
        let radius = x.hypot(y);
        if radius > 256.0 {
            let smooth = n as f64 + 1.0 - radius.ln().log2();
            let [r, g, b] = settings
                .palette
                .sample(smooth as f32)
                .map(|c| (255.0 * c).round() as u8);
            return Some([r, g, b, 255]);
        }
    }
    None
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn physical_pixel_centers_match_smooth_f64_reference() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let settings = Settings::default();
    let view = View {
        center: Vec2::new(-0.45, 0.2),
        vertical_span: 3.0,
    };
    for (width, height) in [(73, 51), (51, 73), (146, 102)] {
        let mut target = Offscreen::new(&graphics, (width, height));
        render(&mut renderer, &mut target, &view, &settings);
        let actual = pixels(&mut target);
        assert!(
            actual.iter().all(|p| p[3] == 255),
            "entire target must be covered"
        );
        let step = f64::from(view.vertical_span) / f64::from(height);
        let mut checked = 0;
        for y in 0..height {
            for x in 0..width {
                let c = (
                    f64::from(view.center.x) + (f64::from(x) + 0.5 - f64::from(width) * 0.5) * step,
                    f64::from(view.center.y)
                        - (f64::from(y) + 0.5 - f64::from(height) * 0.5) * step,
                );
                if let Some(expected) = reference(c.0, c.1, &settings) {
                    let pixel = actual[(y * width + x) as usize];
                    assert!(
                        pixel
                            .into_iter()
                            .zip(expected)
                            .all(|(a, b)| a.abs_diff(b) <= 3),
                        "{width}x{height}, pixel ({x}, {y}), c={c:?}: {pixel:?} != {expected:?}"
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > (width * height / 2) as usize);
    }
    for center in [Vec2::ZERO, Vec2::new(-1.0, 0.0)] {
        let mut target = Offscreen::new(&graphics, (1, 1));
        render(
            &mut renderer,
            &mut target,
            &View {
                center,
                vertical_span: 3.0,
            },
            &settings,
        );
        assert_eq!(pixels(&mut target), [[0, 0, 0, 255]]);
    }

    if let Some(path) = std::env::var_os("FRACTALS_TEST_IMAGE") {
        let mut target = Offscreen::new(&graphics, (960, 640));
        render(&mut renderer, &mut target, &View::default(), &settings);
        let mut image = b"P6\n960 640\n255\n".to_vec();
        for pixel in pixels(&mut target) {
            image.extend_from_slice(&pixel[..3]);
        }
        std::fs::write(path, image).unwrap();
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn borrowed_viewport_preserves_surroundings_and_local_coordinates() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let view = View::default();
    let mut standalone = Offscreen::new(&graphics, (37, 23));
    render(&mut renderer, &mut standalone, &view, &Settings::default());
    let expected = pixels(&mut standalone);
    let mut target = Offscreen::new(&graphics, (64, 48));
    target.clear(Vec4::new(1.0, 0.0, 1.0, 1.0));
    render(
        &mut renderer,
        &mut target.viewport((7, 11), (37, 23)).unwrap(),
        &view,
        &Settings::default(),
    );
    let actual = pixels(&mut target);
    for y in 0..48 {
        for x in 0..64 {
            let expected = if (7..44).contains(&x) && (11..34).contains(&y) {
                expected[(y - 11) * 37 + x - 7]
            } else {
                [255, 0, 255, 255]
            };
            assert_eq!(actual[y * 64 + x], expected, "pixel ({x}, {y})");
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter; run with --ignored"]
fn depth_palette_and_interior_edits_update_existing_renderer() {
    let graphics = graphics();
    let mut renderer = Renderer::new(&graphics, || {}).unwrap();
    let mut target = Offscreen::new(&graphics, (1, 1));
    let view = View {
        center: Vec2::ONE,
        vertical_span: 3.0,
    };
    let mut settings = Settings {
        max_iterations: 1,
        interior: [12, 34, 56],
        ..Default::default()
    };
    render(&mut renderer, &mut target, &view, &settings);
    assert_eq!(pixels(&mut target), [[12, 34, 56, 255]]);
    settings.max_iterations = 512;
    settings.palette.set_count(2);
    settings.palette.repeat = false;
    settings.palette.edit(0, 0.0, [255, 0, 0]);
    settings.palette.edit(1, 10.0, [0, 0, 255]);
    for repeat in [false, true] {
        settings.palette.repeat = repeat;
        settings
            .palette
            .edit(1, if repeat { 1.0 } else { 10.0 }, [0, 0, 255]);
        render(&mut renderer, &mut target, &view, &settings);
        let actual = pixels(&mut target)[0];
        let expected = reference(1.0, 1.0, &settings).unwrap();
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "{actual:?} != {expected:?}"
        );
    }
    // All stops coincide: the last color wins, even with repeat enabled.
    settings.palette.edit(1, 0.0, [0, 0, 255]);
    settings.palette.set_count(MAX_STOPS);
    render(&mut renderer, &mut target, &view, &settings);
    assert_eq!(pixels(&mut target), [[0, 0, 255, 255]]);
}

#[path = "progressive_tests.rs"]
mod progressive;
