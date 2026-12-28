//! Source HUD layout projection: preserve RectTransform tilt and the authored camera.
//! No replacement sprites or screenshots; evaluated Intro animation and glyph drawing are separate.
use serde::Serialize;
use serde_json::Value;

type R<T> = Result<T, String>;
type V3 = [f64; 3];

#[derive(Clone, Debug, Serialize)]
pub struct HudQuad {
    pub role: String,
    pub component: String,
    pub sprite: Option<String>,
    /// Original bottom-left order, y upwards, in display pixels.
    pub pixels: [[f64; 2]; 4],
    pub camera_depths_m: [f64; 4],
    pub initial_visible: bool,
    pub inherited_alpha: f64,
    pub fields: Value,
}

#[derive(Clone, Copy)]
struct Basis {
    p: V3,
    axis: [V3; 3],
}
impl Basis {
    fn identity() -> Self {
        Self {
            p: [0.; 3],
            axis: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        }
    }
    fn dir(self, v: V3) -> V3 {
        std::array::from_fn(|i| {
            self.axis[0][i] * v[0] + self.axis[1][i] * v[1] + self.axis[2][i] * v[2]
        })
    }
    fn transform(self, v: V3) -> V3 {
        let q = self.dir(v);
        std::array::from_fn(|i| self.p[i] + q[i])
    }
    fn compose(self, x: Self) -> Self {
        Self {
            p: self.transform(x.p),
            axis: x.axis.map(|v| self.dir(v)),
        }
    }
}
#[derive(Clone, Copy)]
struct Rect {
    lo: [f64; 2],
    size: [f64; 2],
}
fn n(v: &Value, k: &str) -> R<f64> {
    v[k].as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("HUD field {k}"))
}
fn vec<const N: usize>(v: &Value, keys: [&str; N]) -> R<[f64; N]> {
    let mut a = [0.; N];
    for (i, k) in keys.iter().enumerate() {
        a[i] = n(v, k)?;
    }
    Ok(a)
}
fn quat_basis(t: &Value, p: V3) -> R<Basis> {
    let [x, y, z, w] = vec(&t["m_LocalRotation"], ["x", "y", "z", "w"])?;
    if (x * x + y * y + z * z + w * w - 1.).abs() > 0.00001 {
        return Err("invalid HUD quaternion".into());
    }
    let [a, b, c] = vec(&t["m_LocalScale"], ["x", "y", "z"])?;
    if [a, b, c].contains(&0.) {
        return Err("zero HUD local axis".into());
    }
    Ok(Basis {
        p,
        axis: [
            [
                (1. - 2. * (y * y + z * z)) * a,
                (2. * (x * y + z * w)) * a,
                (2. * (x * z - y * w)) * a,
            ],
            [
                (2. * (x * y - z * w)) * b,
                (1. - 2. * (x * x + z * z)) * b,
                (2. * (y * z + x * w)) * b,
            ],
            [
                (2. * (x * z + y * w)) * c,
                (2. * (y * z - x * w)) * c,
                (1. - 2. * (x * x + y * y)) * c,
            ],
        ],
    })
}
fn string<'a>(v: &'a Value, k: &str) -> R<&'a str> {
    v[k].as_str().ok_or_else(|| format!("HUD string {k}"))
}
fn rect(parent: Rect, t: &Value, aspect: Option<f64>) -> R<(Rect, Basis)> {
    if t["type"] != "RectTransform" {
        return Err("non-rect after HUD canvas".into());
    }
    let delta = vec(&t["m_SizeDelta"], ["x", "y"])?;
    let pos = vec(&t["m_AnchoredPosition"], ["x", "y"])?;
    let anchor_min = vec(&t["m_AnchorMin"], ["x", "y"])?;
    let anchor_max = vec(&t["m_AnchorMax"], ["x", "y"])?;
    let pivot = vec(&t["m_Pivot"], ["x", "y"])?;
    let (size, origin): ([f64; 2], [f64; 2]) = if let Some(ar) = aspect {
        if ar <= 0. {
            return Err("invalid source aspect ratio".into());
        }
        let sz = [
            parent.size[0].min(parent.size[1] * ar),
            parent.size[1].min(parent.size[0] / ar),
        ];
        let center =
            std::array::from_fn(|i| parent.lo[i] + parent.size[i] * 0.5 + (pivot[i] - 0.5) * sz[i]);
        (sz, center)
    } else {
        let pad: [f64; 2] =
            std::array::from_fn(|i| (anchor_max[i] - anchor_min[i]) * parent.size[i]);
        (
            std::array::from_fn(|i| pad[i] + delta[i]),
            std::array::from_fn(|i| {
                parent.lo[i] + anchor_min[i] * parent.size[i] + pivot[i] * pad[i] + pos[i]
            }),
        )
    };
    if size.iter().any(|&v| v <= 0.) {
        return Err("nonpositive source HUD rect".into());
    }
    Ok((
        Rect {
            lo: std::array::from_fn(|i| -size[i] * pivot[i]),
            size,
        },
        quat_basis(t, [origin[0], origin[1], n(&t["m_LocalPosition"], "z")?])?,
    ))
}

pub fn authored_quads(json: &Value, display: [u32; 2]) -> R<Vec<HudQuad>> {
    let hud = &json["hud"];
    let cfg = &hud["projection"];
    if cfg["camera"] != "level3:3636" || cfg["canvas"] != "level3:5526" || display.contains(&0) {
        return Err("wrong source HUD canvas or display".into());
    }
    let d = n(cfg, "plane_distance")?;
    let near = n(cfg, "near_plane")?;
    let far = n(cfg, "far_plane")?;
    let g = (n(cfg, "perspective_vertical_fov_degrees")?.to_radians() / 2.).tan();
    let mut out = Vec::new();
    for node in hud["nodes"].as_array().ok_or("source HUD leaves")? {
        let mut xform = Basis::identity();
        let mut logical = Rect {
            lo: [0.; 2],
            size: [0.; 2],
        };
        let mut logical_to_m = 0.;
        let mut scale = 0.;
        let mut in_canvas = false;
        let mut active = true;
        let mut alpha = 1.;
        for p in node["root_to_leaf"]
            .as_array()
            .ok_or("source HUD ancestry")?
        {
            active &= p["active"].as_bool().ok_or("source HUD enabled state")?;
            let settings = p["render_settings"]
                .as_array()
                .ok_or("source HUD settings")?;
            if settings.iter().any(|v| v["id"] == cfg["canvas"]) {
                let c = &settings
                    .iter()
                    .find(|x| x["type"] == "CanvasScaler")
                    .ok_or("source HUD CanvasScaler")?["fields"];
                if c["m_UiScaleMode"] != 1 || c["m_ScreenMatchMode"] != 1 {
                    return Err("not source Expand mode".into());
                }
                let reference = vec(&c["m_ReferenceResolution"], ["x", "y"])?;
                scale = (display[0] as f64 / reference[0]).min(display[1] as f64 / reference[1]);
                let size = display.map(|v| v as f64 / scale);
                logical = Rect {
                    lo: size.map(|v| -v * 0.5),
                    size,
                };
                logical_to_m = 2. * d * g / size[1];
                in_canvas = true;
                continue;
            }
            if !in_canvas {
                continue;
            }
            let mut aspect = None;
            for k in settings {
                let f = &k["fields"];
                if f["m_Enabled"] != 1 && f["m_Enabled"] != true {
                    continue;
                }
                if k["type"] == "CanvasGroup" {
                    if f["m_IgnoreParentGroups"] == true {
                        alpha = 1.;
                    }
                    alpha *= n(f, "m_Alpha")?;
                }
                if k["type"] == "AspectRatioFitter" {
                    if f["m_AspectMode"] != 3 {
                        return Err("unsupported source aspect fitter".into());
                    }
                    aspect = Some(n(f, "m_AspectRatio")?);
                }
            }
            let (r, tr) = rect(logical, &p["transform"], aspect)?;
            logical = r;
            xform = xform.compose(tr);
        }
        if !in_canvas {
            return Err("source HUD leaf outside canvas".into());
        }
        let [a, b] = logical.lo;
        let [w, h] = logical.size;
        let mut pixels = [[0.; 2]; 4];
        let mut depths = [0.; 4];
        for (i, p) in [
            [a, b, 0.],
            [a + w, b, 0.],
            [a + w, b + h, 0.],
            [a, b + h, 0.],
        ]
        .into_iter()
        .enumerate()
        {
            let [x, y, z] = xform.transform(p);
            let depth = d + z * logical_to_m;
            if depth <= near || depth >= far {
                return Err("authored HUD projected outside clip".into());
            }
            depths[i] = depth;
            pixels[i] = [
                display[0] as f64 * 0.5 + x * scale * d / depth,
                display[1] as f64 * 0.5 + y * scale * d / depth,
            ];
        }
        let c = &node["source_component"];
        out.push(HudQuad {
            role: string(node, "role")?.into(),
            component: string(c, "id")?.into(),
            sprite: node["source_sprite"].as_str().map(str::to_owned),
            pixels,
            camera_depths_m: depths,
            initial_visible: active
                && (c["fields"]["m_Enabled"] == 1 || c["fields"]["m_Enabled"] == true)
                && alpha > 0.,
            inherited_alpha: alpha,
            fields: c["fields"].clone(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_hud_order_and_perspective_survive_two_sizes() {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../assets/original-visor-hud-fixture/manifest.json");
        let m: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        for display in [[1280, 720], [1024, 768]] {
            let q = authored_quads(&m, display).unwrap();
            assert_eq!(q.len(), 12);
            let head = q.iter().find(|x| x.role == "silhouette").unwrap();
            assert!(head.initial_visible);
            assert_eq!(head.sprite.as_deref(), Some("sharedassets3.assets:2003"));
            assert!(head
                .pixels
                .iter()
                .all(|p| p[0] < (display[0] / 2) as f64 && p[1] > (display[1] / 2) as f64));
            assert!((head.camera_depths_m[0] - head.camera_depths_m[1]).abs() > 0.01);
            let slots = q
                .iter()
                .filter(|x| x.role.starts_with("inventory"))
                .collect::<Vec<_>>();
            assert_eq!(slots.len(), 4);
            let middle = |x: &&HudQuad| x.pixels.iter().map(|p| p[0]).sum::<f64>() * 0.25;
            assert!(slots.windows(2).all(|p| middle(&p[0]) < middle(&p[1])));
            assert!(slots
                .iter()
                .all(|x| x.initial_visible
                    && x.pixels.iter().all(|p| p[1] < (display[1] / 2) as f64)));
        }
    }
}
