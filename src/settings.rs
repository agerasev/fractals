//! Rendering controls shared by the UI and GPU renderer. The iteration limit
//! bounds each sample's orbit; changing it does not rescale palette positions
//! or change the camera. Quality controls live in `progressive`.

use crate::{palette::Palette, progressive::Quality};

pub const MAX_ITERATIONS: u32 = 16_384;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub quality: Quality,
    pub max_iterations: u32,
    pub palette: Palette,
    /// Opaque sRGB color for points unresolved at the iteration cap.
    pub interior: [u8; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            quality: Quality::default(),
            max_iterations: 512,
            palette: Palette::default(),
            interior: [0; 3],
        }
    }
}

impl Settings {
    pub fn same_image(&self, other: &Self) -> bool {
        self.max_iterations == other.max_iterations
            && self.palette == other.palette
            && self.interior == other.interior
    }
}
