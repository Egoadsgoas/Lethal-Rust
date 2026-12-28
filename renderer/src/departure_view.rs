//! Source-owned hull motion basis conversion for departure. Never replays the animation itself.
use glam::{DMat4, DVec3, Mat4, Vec3};
type R<T> = Result<T, String>;
pub(crate) struct DepartureView {
    /// World's two spaces: the native authored landed reference and the current absolute frame.
    pub canonical_world_from_ship: DMat4,
    /// Same rigid delta in exporter OBJ coordinates (the boundary reflects X).
    pub renderer_world_from_ship: Mat4,
}
fn source_rigid(rows: &[[f64; 4]; 4]) -> R<DMat4> {
    let a = DMat4::from_cols_array_2d(&std::array::from_fn(|i| {
        std::array::from_fn(|j| rows[j][i])
    }));
    let (x, y, z) = (
        a.x_axis.truncate(),
        a.y_axis.truncate(),
        a.z_axis.truncate(),
    );
    if !a.is_finite()
        || [a.x_axis.w, a.y_axis.w, a.z_axis.w, a.w_axis.w] != [0., 0., 0., 1.]
        || (x.length_squared() - 1.).abs() > 1.0e-5
        || (y.length_squared() - 1.).abs() > 1.0e-5
        || (z.length_squared() - 1.).abs() > 1.0e-5
        || x.dot(y).abs() > 1.0e-5
        || x.dot(z).abs() > 1.0e-5
        || y.dot(z).abs() > 1.0e-5
        || (x.cross(y).dot(z) - 1.).abs() > 1.0e-5
    {
        return Err("unverified non-rigid original crew animation frame".into());
    }
    Ok(a)
}
impl DepartureView {
    pub(crate) fn from_source(now: &[[f64; 4]; 4], landed: &[[f64; 4]; 4]) -> R<Self> {
        let canonical_world_from_ship = source_rigid(now)? * source_rigid(landed)?.inverse();
        let mirror = DMat4::from_scale(DVec3::new(-1., 1., 1.));
        Ok(Self {
            renderer_world_from_ship: (mirror * canonical_world_from_ship * mirror).as_mat4(),
            canonical_world_from_ship,
        })
    }
    pub(crate) fn eye_target_in_ship(&self, eye: [f32; 3], look: [f32; 3]) -> ([f32; 3], [f32; 3]) {
        let inv = self.canonical_world_from_ship.inverse();
        let point = |p| {
            inv.transform_point3(Vec3::from_array(p).as_dvec3())
                .as_vec3()
                .to_array()
        };
        (point(eye), point(look))
    }
    /// Absolute door/collider target matrix -> same landed-reference space as GPU hull & door meshes.
    pub(crate) fn relative_source_pose(&self, world: &[[f64; 4]; 4]) -> R<[[f64; 4]; 4]> {
        let absolute = DMat4::from_cols_array_2d(&std::array::from_fn(|i| {
            std::array::from_fn(|j| world[j][i])
        }));
        let refpose = self.canonical_world_from_ship.inverse() * absolute;
        if !refpose.is_finite() || refpose.determinant().abs() < 1e-8 {
            return Err("invalid absolute animated leaf/collider matrix".into());
        }
        let col = refpose.to_cols_array_2d();
        Ok(std::array::from_fn(|i| std::array::from_fn(|j| col[j][i])))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;
    fn matrix(v: &Value) -> [[f64; 4]; 4] {
        std::array::from_fn(|r| std::array::from_fn(|c| v[r][c].as_f64().unwrap()))
    }
    #[test]
    fn original_pose_and_axes_are_applied_exactly_once() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/original-crew-departure.json");
        let d: Value = serde_json::from_slice(&std::fs::read(root).unwrap()).unwrap();
        let j = d["source_pose_and_collision_snapshots"].as_array().unwrap();
        let m = matrix(&j[0]["crew_hull_matrix_unity"]);
        for p in j {
            let a = matrix(&p["crew_hull_matrix_unity"]);
            let v = DepartureView::from_source(&a, &m).unwrap();
            let source = [m[0][3], m[1][3], m[2][3]];
            let now = [a[0][3], a[1][3], a[2][3]];
            let got = v.renderer_world_from_ship.transform_point3(Vec3::new(
                -source[0] as f32,
                source[1] as f32,
                source[2] as f32,
            ));
            assert!(got.distance(Vec3::new(-now[0] as f32, now[1] as f32, now[2] as f32)) < 2e-5);
            let absolute_cam = v
                .canonical_world_from_ship
                .transform_point3(DVec3::new(7., 2.55, -13.7));
            let absolute_look = v
                .canonical_world_from_ship
                .transform_point3(DVec3::new(8.3, 1.5, -11.2));
            let (eye, target) = v.eye_target_in_ship(
                absolute_cam.as_vec3().to_array(),
                absolute_look.as_vec3().to_array(),
            );
            assert!(Vec3::from_array(eye).distance(Vec3::new(7., 2.55, -13.7)) < 2e-5);
            assert!(Vec3::from_array(target).distance(Vec3::new(8.3, 1.5, -11.2)) < 2e-5);
            for (row, want) in v.relative_source_pose(&a).unwrap().iter().zip(m) {
                for (r, e) in row.iter().zip(want) {
                    assert!((r - e).abs() < 2.0e-8);
                }
            }
        }
    }
}
