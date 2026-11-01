//! A single-resolution Mandelbrot explorer. See `view` for navigation and
//! `renderer` for the pixel sampling and numerical contracts.
#![forbid(unsafe_code)]

mod controls;
mod palette;
mod renderer;
mod settings;
mod view;

use std::{cell::RefCell, rc::Rc, time::Duration};
use view::{Navigation, View};
use wgame::{ContentFrame, Result, Window, WindowHost, gfx::Target, glam::Vec2};
use wgame_egui::{EguiWindow, egui};

#[derive(Default)]
struct State {
    view: View,
    settings: settings::Settings,
    controls: controls::Controls,
}

#[wgame::window(title = "Mandelbrot — drag to pan · scroll to zoom · R to reset · P for controls", logical_size = (1200.0, 800.0), resizable = true)]
async fn main(window: Window<'_>) -> Result<()> {
    let state = Rc::new(RefCell::new(State::default()));
    let mut host = EguiWindow::new(window, {
        let state = state.clone();
        move |ui, canvas| {
            {
                let mut state = state.borrow_mut();
                let State {
                    controls,
                    view,
                    settings,
                } = &mut *state;
                controls.show(ui, view, settings);
            }
            let canvas = egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| canvas.show(ui))
                .inner;
            state.borrow_mut().controls.handle_shortcut(ui.ctx());
            canvas
        }
    });
    let context = host.context().clone();
    let renderer = renderer::Renderer::new(host.graphics());
    let mut navigation = Navigation::default();
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let mut frames = 0;
    loop {
        if frames > 0 {
            host.wait_for_update(smoke.then_some(Duration::ZERO)).await;
        }
        let Some(mut frame) = host.next_frame().await? else {
            break;
        };
        let (width, height) = frame.size();
        let size = Vec2::new(width as f32, height as f32);
        let (view, settings) = {
            let state = state.borrow();
            (state.view, state.settings.clone())
        };
        navigation.view = view;
        if navigation.update(frame.input(), size, frame.scale_factor() as f32) {
            frame.discard();
            break;
        }
        if navigation.view != view {
            state.borrow_mut().view = navigation.view;
            context.request_repaint();
        }
        if frame.visible() {
            renderer.draw(&mut frame, &navigation.view, &settings);
        }
        frame.present();
        frames += 1;
        if smoke {
            let mut state = state.borrow_mut();
            match frames {
                2 => state.controls.expanded = false,
                4 => state.controls.expanded = true,
                6 => state.settings.max_iterations = 64,
                7 => state.settings.palette.set_count(palette::MAX_STOPS),
                8 => state.settings.palette.repeat = false,
                9 => state.view.center = Vec2::new(-0.75, 0.1),
                10 => *state = State::default(),
                _ => {}
            }
        }
        if smoke && frames == 12 {
            break;
        }
    }
    Ok(())
}
