//! Rendering controls shared by the UI and GPU renderer. The upper iteration
//! limit bounds a single full-resolution draw; changing it does not rescale
//! palette positions or change the camera.

use crate::palette::Palette;

pub const MAX_ITERATIONS: u32 = 16_384;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub max_iterations: u32,
    pub palette: Palette,
    /// Opaque sRGB color for points unresolved at the iteration cap.
    pub interior: [u8; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            max_iterations: 512,
            palette: Palette::default(),
            interior: [0; 3],
        }
    }
}
