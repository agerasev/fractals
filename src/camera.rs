//! Binary Dashu coordinates with nearest/ties-to-even rounding. All arithmetic
//! has finite precision; Dashu's precision zero means *unlimited*, not default.
//!
//! The center grows to resolve the finest requested sample spacing plus 64 guard
//! bits, rounded up to 64 bits, and never shrinks during navigation. The positive
//! vertical span starts at 128 significant bits and keeps a wide exponent.
//! Imported decimal digits can request more precision. Increasing precision
//! preserves the stored point; it cannot recover digits already rounded away.
//!
//! Pixel positions are canvas-local physical coordinates, Y downward. Small
//! displacements are added directly to the center, including cursor zoom's
//! `(old_span - new_span) * normalized_offset`, avoiding absolute cancellation.

use dashu_float::{FBig, round::mode::HalfEven};

pub type Float = FBig<HalfEven, 2>;
type Decimal = FBig<HalfEven, 10>;
pub const MIN_PRECISION: usize = 128;
pub const MAX_PRECISION: usize = 65_536;
const GUARD_BITS: usize = 64;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CameraError {
    #[error("Enter a finite decimal number (scientific notation is supported)")]
    Decimal,
    #[error("Coordinate text or exponent exceeds the supported range")]
    TextRange,
    #[error("Precision must be within 1..={MAX_PRECISION} bits")]
    Precision,
    #[error("Center coordinates must be within ±1,000,000 and span within (0, 8]")]
    Range,
    #[error("Canvas dimensions and sample count must be positive; input must be finite")]
    Geometry,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Complex {
    pub re: Float,
    pub im: Float,
}

impl Complex {
    pub fn precision(&self) -> usize {
        self.re.precision().max(self.im.precision())
    }

    pub(crate) fn with_precision(&self, bits: usize) -> Self {
        Self {
            re: self.re.clone().with_precision(bits).value(),
            im: self.im.clone().with_precision(bits).value(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    center: Complex,
    vertical_span: Float,
}

impl Default for Camera {
    fn default() -> Self {
        Self::parse(["-0.5", "0"], "3", 1, 1).expect("valid default camera")
    }
}

impl Camera {
    /// Parse decimal text directly, reserving precision for both imported digits
    /// and the requested physical height / supersampling count per axis.
    pub fn parse(
        center: [&str; 2],
        span: &str,
        height: u32,
        samples: u32,
    ) -> Result<Self, CameraError> {
        let re = decimal(center[0])?;
        let im = decimal(center[1])?;
        let span = decimal(span)?;
        let bits = imported_bits(&re)?.max(imported_bits(&im)?);
        let span_bits = imported_bits(&span)?;
        let mut camera = Self {
            center: Complex {
                re: re.with_base_and_precision::<2>(bits).value(),
                im: im.with_base_and_precision::<2>(bits).value(),
            },
            vertical_span: span.with_base_and_precision::<2>(span_bits).value(),
        };
        camera.validate()?;
        camera.prepare(height, samples)?;
        // Convert again at the final precision, rather than padding a prematurely
        // rounded coordinate when a small span needs more than its input digits.
        camera.center.re = parse_decimal(center[0], camera.precision())?;
        camera.center.im = parse_decimal(center[1], camera.precision())?;
        Ok(camera)
    }

    pub fn center(&self) -> &Complex {
        &self.center
    }
    pub fn vertical_span(&self) -> &Float {
        &self.vertical_span
    }
    pub fn precision(&self) -> usize {
        self.center.precision()
    }

    fn validate(&self) -> Result<(), CameraError> {
        let limit = Float::from(1_000_000);
        if self.center.re > limit
            || self.center.re < -&limit
            || self.center.im > limit
            || self.center.im < -&limit
            || self.vertical_span <= Float::ZERO
            || self.vertical_span > Float::from(8)
        {
            return Err(CameraError::Range);
        }
        Ok(())
    }

    /// Raise precision before navigation or a finer LoD; never discard bits.
    pub fn prepare(&mut self, height: u32, samples: u32) -> Result<(), CameraError> {
        let bits = self.required_precision(height, samples)?;
        self.center = self.center.with_precision(bits.max(self.precision()));
        Ok(())
    }

    fn required_precision(&self, height: u32, samples: u32) -> Result<usize, CameraError> {
        if height == 0 || samples == 0 {
            return Err(CameraError::Geometry);
        }
        let spacing = &self.vertical_span / (u64::from(height) * u64::from(samples));
        // An integer upper bound on log2(max(1, |center|) / spacing).
        let magnitude = top_bit(&self.center.re)
            .max(top_bit(&self.center.im))
            .max(0)
            + 1;
        let bits = (magnitude - top_bit(&spacing)).max(0) as usize + GUARD_BITS;
        precision(bits.max(self.precision()))
    }

    pub fn point_at(&self, position: [f64; 2], size: [u32; 2]) -> Result<Complex, CameraError> {
        let q = normalized(position, size)?;
        Ok(Complex {
            re: &self.center.re + &self.vertical_span * finite(q[0])?,
            im: &self.center.im + &self.vertical_span * finite(q[1])?,
        })
    }

    pub fn pan(&mut self, delta: [f64; 2], height: u32, samples: u32) -> Result<(), CameraError> {
        let mut next = self.clone();
        next.prepare(height, samples)?;
        let scale = &next.vertical_span / height;
        next.center.re -= &scale * finite(delta[0])?;
        next.center.im += &scale * finite(delta[1])?;
        next.validate()?;
        *self = next;
        Ok(())
    }

    pub fn zoom(
        &mut self,
        position: [f64; 2],
        size: [u32; 2],
        factor: f64,
        samples: u32,
    ) -> Result<(), CameraError> {
        if factor <= 0.0 {
            return Err(CameraError::Geometry);
        }
        let q = normalized(position, size)?;
        let mut next = self.clone();
        next.vertical_span = (&self.vertical_span * finite(factor)?)
            .min(Float::from(8))
            .with_precision(self.vertical_span.precision())
            .value();
        next.prepare(size[1], samples)?;
        let difference = &self.vertical_span - &next.vertical_span;
        next.center.re += &difference * finite(q[0])?;
        next.center.im += &difference * finite(q[1])?;
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Edit one field without converting or re-rounding the other coordinates.
    /// Fields 0/1 are center components; field 2 is the vertical span.
    pub fn edit(
        &mut self,
        field: usize,
        text: &str,
        height: u32,
        samples: u32,
    ) -> Result<(), CameraError> {
        let value = decimal(text)?;
        let mut next = self.clone();
        let bits = imported_bits(&value)?.max(if field < 2 {
            self.precision()
        } else {
            self.vertical_span.precision()
        });
        let binary = value.clone().with_base_and_precision::<2>(bits).value();
        match field {
            0 => next.center.re = binary,
            1 => next.center.im = binary,
            2 => next.vertical_span = binary,
            _ => return Err(CameraError::Geometry),
        }
        next.validate()?;
        next.prepare(height, samples)?;
        if field < 2 {
            let binary = value.with_base_and_precision::<2>(next.precision()).value();
            if field == 0 {
                next.center.re = binary;
            } else {
                next.center.im = binary;
            }
        }
        *self = next;
        Ok(())
    }

    pub fn decimal_fields(&self) -> [String; 3] {
        [&self.center.re, &self.center.im, &self.vertical_span].map(format_decimal)
    }

    /// Lossy boundary for the current direct f32 shader. This does not extend
    /// its zoom precision; perturbation uploads relative coordinates separately.
    pub fn preview_f32(&self, height: u32) -> [f32; 3] {
        [
            self.center.re.to_f32().value(),
            self.center.im.to_f32().value(),
            (&self.vertical_span / height.max(1)).to_f32().value(),
        ]
    }
}

fn normalized(position: [f64; 2], size: [u32; 2]) -> Result<[f64; 2], CameraError> {
    if size.contains(&0) || position.iter().any(|v| !v.is_finite()) {
        return Err(CameraError::Geometry);
    }
    let h = f64::from(size[1]);
    Ok([
        (position[0] - f64::from(size[0]) * 0.5) / h,
        (f64::from(size[1]) * 0.5 - position[1]) / h,
    ])
}

fn finite(value: f64) -> Result<Float, CameraError> {
    if !value.is_finite() {
        return Err(CameraError::Geometry);
    }
    Float::try_from(value).map_err(|_| CameraError::Geometry)
}

pub(crate) fn precision(bits: usize) -> Result<usize, CameraError> {
    if bits > MAX_PRECISION {
        return Err(CameraError::Precision);
    }
    Ok(bits.max(MIN_PRECISION).div_ceil(64) * 64)
}

/// Most significant binary exponent; zero has no contribution to camera scale.
pub(crate) fn top_bit(value: &Float) -> isize {
    if value == &Float::ZERO {
        return isize::MIN / 4;
    }
    value.repr().exponent() + value.digits() as isize - 1
}

fn imported_bits(value: &Decimal) -> Result<usize, CameraError> {
    // 3.322 is an upper bound for log2(10); reserve guard bits on decimal input.
    precision(value.precision().saturating_mul(3322).div_ceil(1000) + GUARD_BITS)
}

fn decimal(text: &str) -> Result<Decimal, CameraError> {
    let text = text.trim();
    if text.len() > 20_000 {
        return Err(CameraError::TextRange);
    }
    if let Some((_, exponent)) = text.rsplit_once(['e', 'E', '@']) {
        let exponent: i32 = exponent.parse().map_err(|_| CameraError::Decimal)?;
        if exponent.unsigned_abs() > 20_000 {
            return Err(CameraError::TextRange);
        }
    }
    let value: Decimal = text.parse().map_err(|_| CameraError::Decimal)?;
    if !value.repr().is_finite() {
        return Err(CameraError::Decimal);
    }
    Ok(value)
}

/// Parse at an explicit finite binary precision, without an intermediate f64.
pub fn parse_decimal(text: &str, bits: usize) -> Result<Float, CameraError> {
    if !(1..=MAX_PRECISION).contains(&bits) {
        return Err(CameraError::Precision);
    }
    Ok(decimal(text)?.with_base_and_precision::<2>(bits).value())
}

/// Scientific decimal text with enough digits to round-trip at the original
/// binary precision. Persist that precision alongside the text when saving it.
pub fn format_decimal(value: &Float) -> String {
    assert!(value.precision() > 0 && value.repr().is_finite());
    let digits = value.precision().saturating_mul(30103).div_ceil(100_000) + 2;
    let repr = value.repr();
    let exponent = repr.exponent();
    if value == &Float::ZERO {
        return if repr.is_neg_zero() { "-0e0" } else { "0e0" }.into();
    }
    // m * 2^-k = (m * 5^k) * 10^-k: binary floats have terminating decimal
    // expansions. Integer arithmetic avoids the expensive logarithms/exp in
    // generic radix conversion, then we round once in decimal with HalfEven.
    // Bound the temporary integer for callers outside the camera's input range.
    let decimal = if exponent.unsigned_abs() > 4 * MAX_PRECISION {
        value.clone().with_base_and_precision::<10>(digits).value()
    } else if exponent >= 0 {
        Decimal::from_parts(repr.significand() << exponent as usize, 0)
    } else {
        Decimal::from_parts(
            repr.significand() * dashu_float::Repr::<5>::BASE.pow(exponent.unsigned_abs()),
            exponent,
        )
    };
    format!("{:e}", decimal.with_precision(digits).value())
}

#[cfg(test)]
mod tests;
