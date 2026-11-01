//! View coordinates use the complex plane (imaginary axis upward). Navigation
//! converts Wgame's logical pointer positions into physical framebuffer pixels.
//! Resizing preserves the center and vertical span, with equal X/Y pixel scales.

use wgame::{
    canvas::{Button, CanvasInput, Event, Key},
    glam::Vec2,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub center: Vec2,
    pub vertical_span: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            center: Vec2::new(-0.5, 0.0),
            vertical_span: 3.0,
        }
    }
}

impl View {
    pub const MIN_SPAN: f32 = 1e-6;
    pub const MAX_SPAN: f32 = 8.0;

    pub fn units_per_pixel(&self, size: Vec2) -> f32 {
        self.vertical_span / size.y
    }

    pub fn point_at(&self, position: Vec2, size: Vec2) -> Vec2 {
        self.center + (position - size * 0.5) * self.units_per_pixel(size) * Vec2::new(1.0, -1.0)
    }

    fn pan(&mut self, delta: Vec2, size: Vec2) {
        self.center -= delta * self.units_per_pixel(size) * Vec2::new(1.0, -1.0);
    }

    fn zoom(&mut self, position: Vec2, scroll: f32, size: Vec2) {
        let anchor = self.point_at(position, size);
        // Bound exponentiation and span to keep repeated scrolling finite. The
        // lower bound is a navigation guard, not a guarantee of f32 accuracy.
        let factor = (-scroll * 0.005).clamp(-2.0, 2.0).exp();
        self.vertical_span = (self.vertical_span * factor).clamp(Self::MIN_SPAN, Self::MAX_SPAN);
        self.center += anchor - self.point_at(position, size);
    }
}

#[derive(Default)]
pub struct Navigation {
    pub view: View,
    pointer: Option<Vec2>,
    dragging: bool,
}

impl Navigation {
    /// Process events in order. Returns true when Escape requests exit.
    pub fn update(&mut self, input: &CanvasInput, size: Vec2, scale: f32) -> bool {
        for event in &input.events {
            match *event {
                Event::Moved(position) => {
                    if self.dragging
                        && let Some(previous) = self.pointer
                    {
                        self.view.pan((position - previous) * scale, size);
                    }
                    self.pointer = Some(position);
                }
                Event::Button {
                    button: Button::Primary,
                    pressed,
                    position,
                } => {
                    self.pointer = Some(position);
                    self.dragging = pressed;
                }
                Event::Scroll(delta) => {
                    if let Some(position) = self.pointer.or(input.pointer) {
                        self.view.zoom(position * scale, delta.y, size);
                    }
                }
                Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::Escape => return true,
                    Key::Character('r') | Key::Home => {
                        self.view = View::default();
                        self.dragging = false;
                    }
                    _ => {}
                },
                Event::Cancelled => {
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
