//! Single-precision Unity-coordinate transforms. Native Unity functions are explicit
//! boundary adapters here, not claimed executed or bit-identical native intrinsics.
pub type V = [f32; 3];
/// xyzw, Unity layout; no mirror, no change of handedness.
pub type Q = [f32; 4];
/// row major, uses column vector input.
pub type M = [[f32; 4]; 4];
pub const ID_Q: Q = [0., 0., 0., 1.];
pub const ID_M: M = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];
pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn sq(a: V) -> f32 {
    dot(a, a)
}
pub fn mag(a: V) -> f32 {
    sq(a).sqrt()
}
pub fn norm(a: V) -> V {
    let len = mag(a);
    // UnityEngine.Vector3.Normalize: strict threshold, per-component division.
    if len > 1.0e-5 {
        [a[0] / len, a[1] / len, a[2] / len]
    } else {
        [0.; 3]
    }
}
pub fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn qdot(a: Q, b: Q) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}
pub fn qmul(a: Q, b: Q) -> Q {
    let [x, y, z, w] = a;
    let [qx, qy, qz, qw] = b;
    [
        w * qx + x * qw + y * qz - z * qy,
        w * qy + y * qw + z * qx - x * qz,
        w * qz + z * qw + x * qy - y * qx,
        w * qw - x * qx - y * qy - z * qz,
    ]
}
pub fn qnorm(q: Q) -> Q {
    let v = qdot(q, q).sqrt();
    if v > f32::MIN_POSITIVE {
        q.map(|x| x / v)
    } else {
        ID_Q
    }
}
pub fn qinverse(q: Q) -> Q {
    let [x, y, z, w] = q;
    let d = qdot(q, q);
    [-x / d, -y / d, -z / d, w / d]
}
pub fn qnear_unit(q: Q) -> bool {
    q.iter().all(|v| v.is_finite()) && (qdot(q, q) - 1.).abs() < 0.005
}
/// Shortest-arc normalized lerp (native boundary adapter).
pub fn qlerp(a: Q, mut b: Q, t: f32) -> Q {
    let t = t.clamp(0., 1.);
    if qdot(a, b) < 0. {
        b = b.map(|v| -v)
    }
    qnorm(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}
/// AngleAxis expects degrees and a normalized rotation axis, ignoring its length.
pub fn angle_axis(angle: f32, axis: V) -> Q {
    let axis = norm(axis);
    if sq(axis) == 0. {
        return ID_Q;
    }
    let rad = (angle * 0.0174532924) * 0.5;
    let (s, c) = rad.sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}
pub fn from_to(from: V, to: V) -> Q {
    let n = dot(norm(from), norm(to));
    if n >= 1. {
        return ID_Q;
    }
    if n <= -1. {
        let mut axis = cross(from, [1., 0., 0.]);
        if sq(axis) == 0. {
            axis = cross(from, [0., 1., 0.]);
        }
        return angle_axis(180., axis);
    }
    angle_axis(n.acos() * 57.29578, norm(cross(from, to)))
}
pub fn mmul(a: M, b: M) -> M {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j] + a[i][3] * b[3][j]
        })
    })
}
pub fn pos(m: M) -> V {
    [m[0][3], m[1][3], m[2][3]]
}
pub fn trs(t: V, q: Q, s: V) -> M {
    let [x, y, z, w] = q;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [
        [
            (1. - (yy + zz)) * s[0],
            (xy - wz) * s[1],
            (xz + wy) * s[2],
            t[0],
        ],
        [
            (xy + wz) * s[0],
            (1. - (xx + zz)) * s[1],
            (yz - wx) * s[2],
            t[1],
        ],
        [
            (xz - wy) * s[0],
            (yz + wx) * s[1],
            (1. - (xx + yy)) * s[2],
            t[2],
        ],
        [0., 0., 0., 1.],
    ]
}
