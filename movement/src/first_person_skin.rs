//! Validates and deforms the original arm fixture in source Unity coordinates.
//! Runtime animation evaluation, renderer-local conversion and camera visibility are separate.

pub const VERTICES: usize = 2863;
pub const INDICES: usize = 8871;
pub const BONES: usize = 29;
const STRIDE: usize = 72;
const INDEX_OFFSET: usize = VERTICES * STRIDE;
const BIND_OFFSET: usize = INDEX_OFFSET + INDICES * 4;
pub type Matrix = [[f32; 4]; 4];

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub p: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

#[derive(Clone, Copy, Debug)]
pub struct PosedVertex {
    pub p: [f32; 3],
    pub normal: [f32; 3],
    pub tangent: [f32; 4],
    pub uv: [f32; 2],
}

pub struct ArmSkin {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub inverse_bind: [Matrix; BONES],
}

fn u32_at(src: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(src[at..at + 4].try_into().unwrap())
}
fn f32_at(src: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(src, at))
}
fn floats<const N: usize>(src: &[u8], at: usize) -> [f32; N] {
    std::array::from_fn(|i| f32_at(src, at + i * 4))
}
fn affine(m: &Matrix) -> bool {
    m[3] == [0., 0., 0., 1.] && m.iter().flatten().all(|v| v.is_finite())
}
fn multiply(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}
fn xyz(m: &Matrix, x: [f32; 3], w: f32) -> [f32; 3] {
    std::array::from_fn(|r| m[r][0] * x[0] + m[r][1] * x[1] + m[r][2] * x[2] + m[r][3] * w)
}
fn direction(x: [f32; 3]) -> [f32; 3] {
    let l = x.iter().map(|n| n * n).sum::<f32>().sqrt();
    if l.is_finite() && l > 1e-8 {
        x.map(|n| n / l)
    } else {
        [0.; 3]
    }
}

impl ArmSkin {
    /// Original fixed schema, little endian, no header. The caller pins the file against the manifest.
    pub fn from_source_fixture(src: &[u8]) -> Result<Self, &'static str> {
        if src.len() != BIND_OFFSET + BONES * 64 {
            return Err("arm fixture byte length");
        }
        let mut vertices = Vec::with_capacity(VERTICES);
        for row in src[..INDEX_OFFSET].chunks_exact(STRIDE) {
            let v = Vertex {
                p: floats(row, 0),
                normal: floats(row, 12),
                tangent: floats(row, 24),
                uv: floats(row, 40),
                joints: std::array::from_fn(|i| {
                    u16::from_le_bytes([row[48 + i * 2], row[49 + i * 2]])
                }),
                weights: floats(row, 56),
            };
            if v.p
                .iter()
                .chain(&v.normal)
                .chain(&v.tangent)
                .chain(&v.uv)
                .any(|x| !x.is_finite())
                || !v
                    .weights
                    .iter()
                    .all(|&x| x.is_finite() && (0. ..=1.).contains(&x))
                || (v.weights.iter().sum::<f32>() - 1.).abs() > 0.00001
                || v.joints
                    .iter()
                    .zip(v.weights)
                    .any(|(&j, w)| w > 0. && j as usize >= BONES)
            {
                return Err("invalid native arm vertex");
            }
            vertices.push(v);
        }
        let indices: Vec<_> = (0..INDICES)
            .map(|i| u32_at(src, INDEX_OFFSET + i * 4))
            .collect();
        if indices.iter().any(|&i| i as usize >= VERTICES) {
            return Err("native arm index out of bounds");
        }
        let inverse_bind = std::array::from_fn(|j| {
            std::array::from_fn(|r| floats(src, BIND_OFFSET + j * 64 + r * 16))
        });
        if !inverse_bind.iter().all(affine) {
            return Err("invalid native arm bind matrix");
        }
        Ok(Self {
            vertices,
            indices,
            inverse_bind,
        })
    }

    /// Applies weighted boneWorld * bindPose. World output avoids a redundant inverse(rendererWorld).
    /// Normal/tangent handling here is directional blending for visual use; not a claim of HDRP parity.
    pub fn skin_world_unity(
        &self,
        bones_world: &[Matrix; BONES],
    ) -> Result<Vec<PosedVertex>, &'static str> {
        if !bones_world.iter().all(affine) {
            return Err("invalid arm pose matrix");
        }
        let palette: [Matrix; BONES] =
            std::array::from_fn(|j| multiply(bones_world[j], self.inverse_bind[j]));
        if !palette.iter().all(affine) {
            return Err("invalid composed arm palette");
        }
        Ok(self
            .vertices
            .iter()
            .map(|v| {
                let mut p = [0.; 3];
                let mut n = [0.; 3];
                let mut t = [0.; 3];
                for i in 0..4 {
                    let w = v.weights[i];
                    if w == 0. {
                        continue;
                    }
                    let m = &palette[v.joints[i] as usize];
                    let a = xyz(m, v.p, 1.);
                    let b = xyz(m, v.normal, 0.);
                    let c = xyz(m, [v.tangent[0], v.tangent[1], v.tangent[2]], 0.);
                    for j in 0..3 {
                        p[j] += w * a[j];
                        n[j] += w * b[j];
                        t[j] += w * c[j];
                    }
                }
                let t = direction(t);
                PosedVertex {
                    p,
                    normal: direction(n),
                    tangent: [t[0], t[1], t[2], v.tangent[3]],
                    uv: v.uv,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn original() -> (Vec<u8>, [Matrix; BONES]) {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/first-person-arms-fixture");
        let data = std::fs::read(base.join("arms.skin")).unwrap();
        let meta: serde_json::Value =
            serde_json::from_slice(&std::fs::read(base.join("manifest.json")).unwrap()).unwrap();
        let p = meta["players"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["source_player"] == "level3:6900")
            .unwrap();
        let bones = std::array::from_fn(|j| {
            let b = &p["bones_in_original_index_order"][j];
            assert_eq!(b["skin_joint_index"].as_u64(), Some(j as u64));
            serde_json::from_value(b["source_authored_matrix_world_unity"].clone()).unwrap()
        });
        (data, bones)
    }
    #[test]
    fn arm_fixture_rejects_bad_length_index_weight_and_joint() {
        let (data, _) = original();
        assert!(ArmSkin::from_source_fixture(&data[..data.len() - 1]).is_err());
        for (off, raw) in [
            (INDEX_OFFSET, 9999u32.to_le_bytes()),
            (56, f32::NAN.to_bits().to_le_bytes()),
            (48, [255, 255, 255, 255]),
        ] {
            let mut invalid = data.clone();
            invalid[off..off + 4].copy_from_slice(&raw);
            assert!(ArmSkin::from_source_fixture(&invalid).is_err());
        }
    }
    #[test]
    fn exported_order_and_deformation_are_finite_and_translate_without_reweighting() {
        let (data, bones) = original();
        let skin = ArmSkin::from_source_fixture(&data).unwrap();
        assert_eq!(
            (
                skin.vertices.len(),
                skin.indices.len() / 3,
                skin.inverse_bind.len()
            ),
            (2863, 2957, 29)
        );
        let pose = skin.skin_world_unity(&bones).unwrap();
        // Separately decoded Unity raw-stream and double-precision source-rig reference.
        let expected_low = [3.409937, 1.521361, -13.003481];
        let expected_high = [4.713189, 2.347943, -11.992251];
        for k in 0..3 {
            let lo = pose.iter().map(|p| p.p[k]).fold(f32::INFINITY, f32::min);
            let hi = pose
                .iter()
                .map(|p| p.p[k])
                .fold(f32::NEG_INFINITY, f32::max);
            assert!((lo - expected_low[k]).abs() < 5e-5, "min axis {k}: {lo}");
            assert!((hi - expected_high[k]).abs() < 5e-5, "max axis {k}: {hi}");
        }
        let moved = bones.map(|mut m| {
            m[0][3] += 0.5;
            m[1][3] -= 0.25;
            m
        });
        let moved = skin.skin_world_unity(&moved).unwrap();
        for (a, b) in pose.into_iter().zip(moved) {
            assert!(a
                .p
                .iter()
                .chain(&a.normal)
                .chain(&a.tangent)
                .all(|x| x.is_finite()));
            for (p, q) in
                a.p.into_iter()
                    .zip(b.p)
                    .zip([0.5, -0.25, 0.])
                    .map(|((p, q), d)| (p + d, q))
            {
                assert!((p - q).abs() < 4e-6);
            }
            assert_eq!(a.normal, b.normal);
            assert_eq!(a.uv, b.uv);
            assert_eq!(a.tangent, b.tangent);
        }
    }
}
