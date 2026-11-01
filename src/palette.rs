//! A piecewise linear gradient in sRGB channel values. Stop positions are
//! absolute smooth iteration counts, independent of the iteration limit.
//! Outside the stop range, colors clamp to the endpoints unless repetition is
//! enabled. Repetition uses [first, last); matching endpoint colors make a
//! seamless cycle. Equal-position stops form a hard edge: the last stop wins.

pub const MAX_STOPS: usize = 32;
pub const MAX_POSITION: f32 = 65_536.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub id: u64,
    pub position: f32,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    stops: Vec<Stop>,
    next_id: u64,
    pub repeat: bool,
}

impl Default for Palette {
    fn default() -> Self {
        let colors = [
            [12, 18, 64],
            [35, 90, 210],
            [175, 235, 255],
            [255, 170, 45],
            [12, 18, 64],
        ];
        Self {
            stops: colors
                .into_iter()
                .enumerate()
                .map(|(i, color)| Stop {
                    id: i as u64,
                    position: i as f32 * 12.0,
                    color,
                })
                .collect(),
            next_id: colors.len() as u64,
            repeat: true,
        }
    }
}

impl Palette {
    pub fn stops(&self) -> &[Stop] {
        &self.stops
    }

    pub fn position_range(&self, index: usize) -> std::ops::RangeInclusive<f32> {
        let low = index.checked_sub(1).map_or(0.0, |i| self.stops[i].position);
        let high = self
            .stops
            .get(index + 1)
            .map_or(MAX_POSITION, |s| s.position);
        low..=high
    }

    pub fn edit(&mut self, index: usize, position: f32, color: [u8; 3]) {
        if position.is_finite() {
            let range = self.position_range(index);
            self.stops[index].position = position.clamp(*range.start(), *range.end());
        }
        self.stops[index].color = color;
    }

    /// Insert in the widest interval, preserving the existing gradient up to
    /// color quantization. Stable IDs keep color-picker state attached to stops.
    pub fn add(&mut self) {
        if self.stops.len() == MAX_STOPS {
            return;
        }
        let (index, _) = self
            .stops
            .windows(2)
            .enumerate()
            .max_by(|(_, a), (_, b)| {
                (a[1].position - a[0].position).total_cmp(&(b[1].position - b[0].position))
            })
            .expect("a palette always has at least two stops");
        let position = (self.stops[index].position + self.stops[index + 1].position) * 0.5;
        let color = self.sample(position).map(|c| (c * 255.0).round() as u8);
        self.stops.insert(
            index + 1,
            Stop {
                id: self.next_id,
                position,
                color,
            },
        );
        self.next_id += 1;
    }

    pub fn remove(&mut self, index: usize) {
        if self.stops.len() > 2 {
            self.stops.remove(index);
        }
    }

    pub fn set_count(&mut self, count: usize) {
        let count = count.clamp(2, MAX_STOPS);
        while self.stops.len() < count {
            self.add();
        }
        // Keep both endpoints when reducing the count.
        while self.stops.len() > count {
            self.remove(self.stops.len() - 2);
        }
    }

    pub fn sample(&self, mut step: f32) -> [f32; 3] {
        let first = self.stops[0].position;
        let last = self.stops[self.stops.len() - 1].position;
        if self.repeat && last > first {
            step = first + (step - first).rem_euclid(last - first);
        }
        self.sample_clamped(step)
    }

    pub fn sample_clamped(&self, step: f32) -> [f32; 3] {
        if step < self.stops[0].position {
            return self.stops[0].color.map(|c| f32::from(c) / 255.0);
        }
        for pair in self.stops.windows(2) {
            let [left, right] = pair else { unreachable!() };
            if step < right.position {
                let t = (step - left.position) / (right.position - left.position);
                return std::array::from_fn(|i| {
                    (f32::from(left.color[i]) * (1.0 - t) + f32::from(right.color[i]) * t) / 255.0
                });
            }
        }
        self.stops[self.stops.len() - 1]
            .color
            .map(|c| f32::from(c) / 255.0)
    }
}

#[cfg(test)]
mod tests;
