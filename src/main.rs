//! A single-resolution Mandelbrot explorer. See `view` for navigation and
//! `renderer` for the pixel sampling and numerical contracts.
#![forbid(unsafe_code)]

mod renderer;
mod view;

use std::time::Duration;
use view::Navigation;
use wgame::{Result, Window, glam::Vec2};

#[wgame::window(title = "Mandelbrot — drag to pan · scroll to zoom · R to reset", logical_size = (1200.0, 800.0), resizable = true)]
async fn main(mut window: Window<'_>) -> Result<()> {
    let renderer = renderer::Renderer::new(window.graphics());
    let mut navigation = Navigation::default();
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let mut frames = 0;
    loop {
        if frames > 0 {
            window
                .wait_for_update(smoke.then_some(Duration::ZERO))
                .await;
        }
        let Some(mut frame) = window.next_frame().await? else {
            break;
        };
        let (width, height) = frame.size();
        let size = Vec2::new(width as f32, height as f32);
        if navigation.update(frame.input(), size, frame.scale_factor() as f32) {
            frame.discard();
            break;
        }
        renderer.draw(&mut frame, &navigation.view);
        frame.present();
        frames += 1;
        if smoke && frames == 12 {
            break;
        }
    }
    Ok(())
}
