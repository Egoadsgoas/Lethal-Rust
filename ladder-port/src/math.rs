pub type Vec3 = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rotation(pub [f32; 4]); // Unity x,y,z,w.
impl Rotation {
    pub const IDENTITY: Self = Self([0.0, 0.0, 0.0, 1.0]);
    pub fn unit(self) -> Option<Self> {
        let n = self.0.iter().map(|x| x * x).sum::<f32>().sqrt();
        (n.is_finite() && n > 1e-8).then(|| Self(self.0.map(|x| x / n)))
    }
    pub fn compose(self, b: Self) -> Self {
        let [x, y, z, w] = self.0;
        let [a, b, c, d] = b.0;
        Self([
            w * a + x * d + y * c - z * b,
            w * b - x * c + y * d + z * a,
            w * c + x * b - y * a + z * d,
            w * d - x * a - y * b - z * c,
        ])
    }
    pub fn up(self) -> Vec3 {
        let [x, y, z, w] = self.0;
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ]
    }
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let negative = self.0.iter().zip(other.0).map(|(a, b)| a * b).sum::<f32>() < 0.0;
        let t = ordered_clamp(t, 0.0, 1.0);
        let b = if negative {
            other.0.map(|x| -x)
        } else {
            other.0
        };
        Self(std::array::from_fn(|i| self.0[i] + (b[i] - self.0[i]) * t))
            .unit()
            .unwrap_or(self)
    }
}
pub fn ordered_clamp(x: f32, lo: f32, hi: f32) -> f32 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}
pub fn smooth_step_01(t: f32) -> f32 {
    let t = ordered_clamp(t, 0.0, 1.0);
    // Unity Mathf.SmoothStep implementation order.
    -2.0 * t * t * t + 3.0 * t * t
}
pub fn snap_fraction(elapsed: f32, duration: f32) -> f32 {
    smooth_step_01(elapsed / duration)
}
pub fn snap_position(curr: Vec3, target: Vec3, t: f32) -> Vec3 {
    let t = ordered_clamp(t, 0.0, 1.0);
    std::array::from_fn(|i| curr[i] + (target[i] - curr[i]) * t)
}
pub fn climb_position(curr: Vec3, up: Vec3, move_y: f32, speed: f32, dt: f32) -> Vec3 {
    let amount = move_y * speed * dt;
    std::array::from_fn(|i| curr[i] + up[i] * amount)
}
