/// Where something stands: the rows of a 3 × 4 matrix, which turns, scales and then moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place(pub [[f32; 4]; 3]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Axis {
    X,
    Y,
    Z,
}

impl Place {
    pub const ORIGIN: Place = Place([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ]);

    pub fn moved([x, y, z]: [f32; 3]) -> Self {
        Self([[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]])
    }

    pub fn scaled(by: f32) -> Self {
        Self([
            [by, 0.0, 0.0, 0.0],
            [0.0, by, 0.0, 0.0],
            [0.0, 0.0, by, 0.0],
        ])
    }

    pub(crate) fn turned(axis: Axis, degrees: f32) -> Self {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let (from, to) = match axis {
            Axis::X => (1, 2),
            Axis::Y => (2, 0),
            Axis::Z => (0, 1),
        };
        let mut place = Self::ORIGIN;
        place.0[from][from] = cos;
        place.0[to][to] = cos;
        place.0[from][to] = -sin;
        place.0[to][from] = sin;
        place
    }

    pub(crate) fn from_quaternion([x, y, z, w]: [f32; 4]) -> Self {
        Self([
            [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y - z * w),
                2.0 * (x * z + y * w),
                0.0,
            ],
            [
                2.0 * (x * y + z * w),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z - x * w),
                0.0,
            ],
            [
                2.0 * (x * z - y * w),
                2.0 * (y * z + x * w),
                1.0 - 2.0 * (x * x + y * y),
                0.0,
            ],
        ])
    }

    /// The place, in this one's surroundings, of something placed by `inner` inside it.
    pub fn of(&self, inner: &Place) -> Place {
        Place(self.0.map(|row| {
            std::array::from_fn(|column| {
                let turned: f32 = (0..3).map(|at| row[at] * inner.0[at][column]).sum();
                turned + if column == 3 { row[3] } else { 0.0 }
            })
        }))
    }

    pub fn apply(&self, point: [f32; 3]) -> [f32; 3] {
        let turned = self.turn(point);
        std::array::from_fn(|axis| turned[axis] + self.0[axis][3])
    }

    /// Turns and scales a direction without moving it.
    pub fn turn(&self, direction: [f32; 3]) -> [f32; 3] {
        self.0
            .map(|row| (0..3).map(|at| row[at] * direction[at]).sum())
    }

    /// The upright box around a box that is placed here.
    pub fn bounds_of(&self, min: [f32; 3], max: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        let moved = self.position();
        let mut bounds = (moved, moved);
        for (axis, row) in self.0.iter().enumerate() {
            for at in 0..3 {
                let (from, to) = (row[at] * min[at], row[at] * max[at]);
                bounds.0[axis] += from.min(to);
                bounds.1[axis] += from.max(to);
            }
        }
        bounds
    }

    pub fn position(&self) -> [f32; 3] {
        self.0.map(|row| row[3])
    }
}
