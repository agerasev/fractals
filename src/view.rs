//! View coordinates use the complex plane (imaginary axis upward). Navigation
//! converts Wgame's logical pointer positions into physical framebuffer pixels.
//! Resizing preserves the center and vertical span, with equal X/Y pixel scales.

use wgame::{
    canvas::{Button, CanvasInput, Event, Key},
    glam::Vec2,
};

pub use fractals::camera::Camera as View;

pub struct Navigation {
    pub view: View,
    pub samples: u32,
    pub error: Option<String>,
    pointer: Option<Vec2>,
    dragging: bool,
}

impl Default for Navigation {
    fn default() -> Self {
        Self {
            view: View::default(),
            samples: 1,
            error: None,
            pointer: None,
            dragging: false,
        }
    }
}

impl Navigation {
    /// Process events in order. Returns true when Escape requests exit.
    pub fn update(&mut self, input: &CanvasInput, size: Vec2, scale: f32) -> bool {
        if input.compressed.cancelled
            || input.compressed.pointer_cancelled
            || input.compressed.button_released(Button::Primary)
        {
            self.dragging = false;
            self.pointer = None;
        }
        for event in &input.events {
            match *event {
                Event::Moved(position) => {
                    if self.dragging
                        && let Some(previous) = self.pointer
                    {
                        let delta = ((position - previous) * scale).as_dvec2().to_array();
                        self.error = self
                            .view
                            .pan(delta, size.y as u32, self.samples)
                            .err()
                            .map(|e| e.to_string());
                    }
                    self.pointer = Some(position);
                }
                Event::Button {
                    button: Button::Primary,
                    pressed,
                    position,
                } => {
                    self.pointer = position;
                    self.dragging = pressed && position.is_some();
                }
                Event::Scroll(delta) => {
                    if let Some(position) = self.pointer.or(input.pointer) {
                        let factor = (-f64::from(delta.y) * 0.005).clamp(-2.0, 2.0).exp();
                        self.error = self
                            .view
                            .zoom(
                                (position * scale).as_dvec2().to_array(),
                                [size.x as u32, size.y as u32],
                                factor,
                                self.samples,
                            )
                            .err()
                            .map(|e| e.to_string());
                    }
                }
                Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::Escape => return true,
                    Key::Character('r') | Key::Home => {
                        self.view = View::default();
                        self.error = None;
                        self.dragging = false;
                    }
                    _ => {}
                },
                Event::Cancelled | Event::PointerCancelled => {
                    self.pointer = None;
                    self.dragging = false;
                }
                _ => {}
            }
        }
        false
    }
}

#[cfg(test)]
mod tests;
