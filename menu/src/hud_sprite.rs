//! Managed UGUI Image mesh rules from the audited UnityEngine.UI assembly.
//! Source image metadata and hardware projection are separate from fill generation.
use crate::visor_hud::HudQuad;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub enum Shape {
    Simple,
    Sliced,
    Horizontal,
    Vertical,
    Radial90,
    Radial180,
    Radial360,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct SpriteImage {
    /// RectTransform width/height in local logical units, not sprite pixels.
    pub size: [f32; 2],
    pub pivot: [f32; 2],
    pub sprite_size: [f32; 2],
    /// Left, bottom, right, top sprite trim/padding, in source pixels.
    pub padding: [f32; 4],
    pub border: [f32; 4],
    /// Unity UV convention, bottom-left original backing texture.
    pub outer_uv: [f32; 4],
    pub inner_uv: [f32; 4],
    pub multiplied_pixels_per_unit: f32,
    pub preserve_aspect: bool,
    pub fill_center: bool,
    pub shape: Shape,
    pub origin: u8,
    pub clockwise: bool,
    pub fill: f32,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct LocalVertex {
    pub xy: [f32; 2],
    pub uv: [f32; 2],
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LocalMesh {
    pub vertices: Vec<LocalVertex>,
    pub indices: Vec<u16>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HudVertex {
    /// Pass vec4(x,y,0,w) to the GPU (ordinary perspective interpolation for uv).
    pub clip_xyw: [f32; 3],
    /// For software interpolation only: use uv * inverse_w and divide by interpolated inverse_w.
    pub inverse_w: f32,
    /// In shaders that read top-down PNG rows, sample vec2(uv.x, 1.0 - uv.y).
    pub uv: [f32; 2],
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HudMesh {
    pub vertices: Vec<HudVertex>,
    pub indices: Vec<u16>,
}

#[derive(Deserialize)]
struct SourceSprite {
    texture: String,
    size: [f32; 2],
    padding_px: [f32; 4],
    border_px: [f32; 4],
    outer_uv: [f32; 4],
    inner_uv: [f32; 4],
    pixels_per_unit: f32,
}
#[derive(Deserialize)]
struct SourceImage {
    sprite: String,
    size: [f32; 2],
    pivot: [f32; 2],
    preserve_aspect: bool,
    fill_center: bool,
    image_type: u32,
    pixels_per_unit_multiplier: f32,
}
#[derive(Deserialize)]
pub struct SourceSprites {
    schema: u32,
    canvas: String,
    canvas_pixels_per_unit: f32,
    sprites: BTreeMap<String, SourceSprite>,
    images: BTreeMap<String, SourceImage>,
}
impl SourceSprites {
    /// Input directory is the local menu/private/hud-sprites owner export.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(dir.join("metadata.json")).map_err(|e| e.to_string())?;
        let source: Self = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if source.schema != 1
            || source.canvas != "level3:5526"
            || source.canvas_pixels_per_unit != 100.
            || source.images.len() != 9
            || source.sprites.len() != 6
        {
            return Err("unsupported original HUD Sprite/Image input".into());
        }
        Ok(source)
    }
    fn lookup(&self, quad: &HudQuad) -> Result<(&SourceImage, &SourceSprite), String> {
        let image = self
            .images
            .get(&quad.component)
            .ok_or("no original HUD Image binding")?;
        if quad.sprite.as_deref() != Some(&image.sprite)
            || quad.fields["m_Type"].as_u64() != Some(u64::from(image.image_type))
        {
            return Err("original HUD Image and Sprite link mismatch".into());
        }
        let sprite = self
            .sprites
            .get(&image.sprite)
            .ok_or("missing original HUD Sprite")?;
        Ok((image, sprite))
    }
    /// Relative to the local metadata directory; original backing texture, not cropped PNG.
    pub fn texture(&self, quad: &HudQuad) -> Result<&str, String> {
        Ok(&self.lookup(quad)?.1.texture)
    }
    pub fn image(&self, quad: &HudQuad) -> Result<SpriteImage, String> {
        let (image, sprite) = self.lookup(quad)?;
        let shape = match image.image_type {
            0 => Shape::Simple,
            1 => Shape::Sliced,
            3 => match quad.fields["m_FillMethod"].as_u64() {
                Some(0) => Shape::Horizontal,
                Some(1) => Shape::Vertical,
                Some(2) => Shape::Radial90,
                Some(3) => Shape::Radial180,
                Some(4) => Shape::Radial360,
                _ => return Err("unknown original FillMethod".into()),
            },
            _ => return Err("unsupported original Image type".into()),
        };
        let origin = quad.fields["m_FillOrigin"]
            .as_u64()
            .ok_or("missing original FillOrigin")?;
        let clockwise = match &quad.fields["m_FillClockwise"] {
            v if v == 0 || v == false => false,
            v if v == 1 || v == true => true,
            _ => return Err("missing original FillClockwise".into()),
        };
        Ok(SpriteImage {
            size: image.size,
            pivot: image.pivot,
            sprite_size: sprite.size,
            padding: sprite.padding_px,
            border: sprite.border_px,
            outer_uv: sprite.outer_uv,
            inner_uv: sprite.inner_uv,
            multiplied_pixels_per_unit: (sprite.pixels_per_unit / self.canvas_pixels_per_unit)
                * image.pixels_per_unit_multiplier,
            preserve_aspect: image.preserve_aspect,
            fill_center: image.fill_center,
            shape,
            origin: u8::try_from(origin).map_err(|e| e.to_string())?,
            clockwise,
            fill: quad.fields["m_FillAmount"]
                .as_f64()
                .ok_or("missing original FillAmount")? as f32,
        })
    }
}
const FILL_LIMIT: f32 = 0.001;
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0., 1.)
}
fn corners([x, y, z, w]: [f32; 4]) -> [[f32; 2]; 4] {
    [[x, y], [x, w], [z, w], [z, y]]
}
fn subsection(bounds: [f32; 4], xs: [f32; 2], ys: [f32; 2]) -> [[f32; 2]; 4] {
    corners([
        lerp(bounds[0], bounds[2], xs[0]),
        lerp(bounds[1], bounds[3], ys[0]),
        lerp(bounds[0], bounds[2], xs[1]),
        lerp(bounds[1], bounds[3], ys[1]),
    ])
}
impl LocalMesh {
    fn push(&mut self, xy: [[f32; 2]; 4], uv: [[f32; 2]; 4]) {
        let n = self.vertices.len() as u16;
        self.vertices.extend(
            xy.into_iter()
                .zip(uv)
                .map(|(xy, uv)| LocalVertex { xy, uv }),
        );
        self.indices.extend([n, n + 1, n + 2, n + 2, n + 3, n]);
    }
}
fn raw_rect(image: SpriteImage) -> [f32; 4] {
    [
        -image.size[0] * image.pivot[0],
        -image.size[1] * image.pivot[1],
        image.size[0],
        image.size[1],
    ]
}
fn drawing_dimensions(image: SpriteImage) -> [f32; 4] {
    let [mut x, mut y, mut w, mut h] = raw_rect(image);
    let [sw, sh] = image.sprite_size;
    if image.preserve_aspect {
        let ratio = sw / sh;
        if ratio > w / h {
            let new_h = w * (1. / ratio);
            y += (h - new_h) * image.pivot[1];
            h = new_h;
        } else {
            let new_w = h * ratio;
            x += (w - new_w) * image.pivot[0];
            w = new_w;
        }
    }
    let sw = sw.round_ties_even();
    let sh = sh.round_ties_even();
    let [l, b, r, t] = image.padding;
    [
        x + w * (l / sw),
        y + h * (b / sh),
        x + w * ((sw - r) / sw),
        y + h * ((sh - t) / sh),
    ]
}
fn sliced(image: SpriteImage, mesh: &mut LocalMesh) {
    let [x, y, w, h] = raw_rect(image);
    let per_unit = image.multiplied_pixels_per_unit;
    let [l, b, r, t] = image.padding.map(|v| v / per_unit);
    let [mut bl, mut bb, mut br, mut bt] = image.border.map(|v| v / per_unit);
    if w < bl + br && bl + br != 0. {
        let m = w / (bl + br);
        bl *= m;
        br *= m;
    }
    if h < bb + bt && bb + bt != 0. {
        let m = h / (bb + bt);
        bb *= m;
        bt *= m;
    }
    let coords = [
        [l + x, bl + x, w - br + x, w - r + x],
        [b + y, bb + y, h - bt + y, h - t + y],
    ];
    let o = image.outer_uv;
    let i = image.inner_uv;
    let uv = [[o[0], i[0], i[2], o[2]], [o[1], i[1], i[3], o[3]]];
    for x in 0..3 {
        for y in 0..3 {
            if !image.fill_center && x == 1 && y == 1 {
                continue;
            }
            if coords[0][x + 1] - coords[0][x] <= 0. || coords[1][y + 1] - coords[1][y] <= 0. {
                continue;
            }
            mesh.push(
                corners([
                    coords[0][x],
                    coords[1][y],
                    coords[0][x + 1],
                    coords[1][y + 1],
                ]),
                corners([uv[0][x], uv[1][y], uv[0][x + 1], uv[1][y + 1]]),
            );
        }
    }
}
fn radial_component(xy: &mut [[f32; 2]; 4], mut cos: f32, mut sin: f32, invert: bool, a: usize) {
    let (b, c, d) = ((a + 1) % 4, (a + 2) % 4, (a + 3) % 4);
    if a & 1 == 1 {
        if sin > cos {
            cos /= sin;
            sin = 1.;
            if invert {
                xy[b][0] = lerp(xy[a][0], xy[c][0], cos);
                xy[c][0] = xy[b][0];
            }
        } else if cos > sin {
            sin /= cos;
            cos = 1.;
            if !invert {
                xy[c][1] = lerp(xy[a][1], xy[c][1], sin);
                xy[d][1] = xy[c][1];
            }
        } else {
            cos = 1.;
            sin = 1.;
        }
        if !invert {
            xy[d][0] = lerp(xy[a][0], xy[c][0], cos);
        } else {
            xy[b][1] = lerp(xy[a][1], xy[c][1], sin);
        }
    } else {
        if cos > sin {
            sin /= cos;
            cos = 1.;
            if !invert {
                xy[b][1] = lerp(xy[a][1], xy[c][1], sin);
                xy[c][1] = xy[b][1];
            }
        } else if sin > cos {
            cos /= sin;
            sin = 1.;
            if invert {
                xy[c][0] = lerp(xy[a][0], xy[c][0], cos);
                xy[d][0] = xy[c][0];
            }
        } else {
            cos = 1.;
            sin = 1.;
        }
        if invert {
            xy[d][1] = lerp(xy[a][1], xy[c][1], sin);
        } else {
            xy[b][0] = lerp(xy[a][0], xy[c][0], cos);
        }
    }
}
fn push_radial(
    mesh: &mut LocalMesh,
    mut xy: [[f32; 2]; 4],
    mut uv: [[f32; 2]; 4],
    fill: f32,
    clockwise: bool,
    corner: usize,
) {
    if fill < FILL_LIMIT {
        return;
    }
    let invert = clockwise ^ (corner & 1 == 1);
    if invert || fill <= 0.999 {
        let mut angle = fill.clamp(0., 1.);
        if invert {
            angle = 1. - angle;
        }
        angle *= std::f32::consts::FRAC_PI_2;
        // Original Mathf uses System.Math implementations returning float.
        let cos = f64::from(angle).cos() as f32;
        let sin = f64::from(angle).sin() as f32;
        radial_component(&mut xy, cos, sin, invert, corner);
        radial_component(&mut uv, cos, sin, invert, corner);
    }
    mesh.push(xy, uv);
}
/// Geometry for Simple, Sliced and all five Filled Image modes. It does not expose
/// Unity Sprite native mesh/tiled/atlas-rotation hooks, not needed by these source nodes.
pub fn local_mesh(mut image: SpriteImage) -> Result<LocalMesh, String> {
    let origin = image.origin as usize;
    let filled = !matches!(image.shape, Shape::Simple | Shape::Sliced);
    if !image.size.into_iter().all(|n| n.is_finite() && n > 0.)
        || !image
            .sprite_size
            .into_iter()
            .all(|n| n.is_finite() && n.round_ties_even() > 0.)
        || !image.multiplied_pixels_per_unit.is_finite()
        || image.multiplied_pixels_per_unit <= 0.
        || !image
            .pivot
            .into_iter()
            .chain(image.padding)
            .chain(image.border)
            .chain(image.outer_uv)
            .chain(image.inner_uv)
            .all(f32::is_finite)
        || (filled
            && (!image.fill.is_finite()
                || origin
                    > if matches!(image.shape, Shape::Horizontal | Shape::Vertical) {
                        1
                    } else {
                        3
                    }))
    {
        return Err("invalid original Sprite/Image mesh boundary".into());
    }
    let mut mesh = LocalMesh::default();
    image.fill = image.fill.clamp(0., 1.); // Image.fillAmount property setter.
    let f = image.fill;
    if filled && f < FILL_LIMIT {
        return Ok(mesh);
    }
    if image.shape == Shape::Sliced {
        if image.border.iter().any(|&v| v != 0.) {
            sliced(image, &mut mesh);
            return Ok(mesh);
        }
        image.preserve_aspect = false; // GenerateSlicedSprite source fallback.
    }
    let mut dim = drawing_dimensions(image);
    let mut uv = image.outer_uv;
    if matches!(image.shape, Shape::Horizontal | Shape::Vertical) {
        let axis = usize::from(image.shape == Shape::Vertical);
        let d = (dim[axis + 2] - dim[axis]) * f;
        let u = (uv[axis + 2] - uv[axis]) * f;
        if origin == 1 {
            dim[axis] = dim[axis + 2] - d;
            uv[axis] = uv[axis + 2] - u;
        } else {
            dim[axis + 2] = dim[axis] + d;
            uv[axis + 2] = uv[axis] + u;
        }
    }
    if f >= 1.
        || !matches!(
            image.shape,
            Shape::Radial90 | Shape::Radial180 | Shape::Radial360
        )
    {
        mesh.push(corners(dim), corners(uv));
        return Ok(mesh);
    }

    let full = [0., 1.];
    let lo = [0., 0.5];
    let hi = [0.5, 1.];
    match image.shape {
        Shape::Radial90 => push_radial(
            &mut mesh,
            corners(dim),
            corners(uv),
            f,
            image.clockwise,
            origin,
        ),
        Shape::Radial180 => {
            for j in 0..2 {
                let first = j == usize::from(origin > 1);
                let (xs, ys) = if origin == 0 || origin == 2 {
                    (if first { lo } else { hi }, full)
                } else {
                    (full, if first { hi } else { lo })
                };
                let quadrant_fill = f * 2. - (if image.clockwise { j } else { 1 - j }) as f32;
                push_radial(
                    &mut mesh,
                    subsection(dim, xs, ys),
                    subsection(uv, xs, ys),
                    quadrant_fill.clamp(0., 1.),
                    image.clockwise,
                    (j + origin + 3) % 4,
                );
            }
        }
        Shape::Radial360 => {
            for j in 0..4 {
                let xs = if j < 2 { lo } else { hi };
                let ys = if j == 0 || j == 3 { lo } else { hi };
                let k = (j + origin) % 4;
                let quadrant_fill = f * 4. - (if image.clockwise { k } else { 3 - k }) as f32;
                push_radial(
                    &mut mesh,
                    subsection(dim, xs, ys),
                    subsection(uv, xs, ys),
                    quadrant_fill.clamp(0., 1.),
                    image.clockwise,
                    (j + 2) % 4,
                );
            }
        }
        _ => unreachable!(),
    }
    Ok(mesh)
}
/// Emits the original winding/index order. A Y-up legacy UI pipeline can render
/// both sides (no culling). UV interpolation needs full clip w, not w=1.
pub fn mesh_for_quad(
    quad: &HudQuad,
    display: [u32; 2],
    image: SpriteImage,
    fill_override: Option<f32>,
) -> Result<HudMesh, String> {
    if display.contains(&0)
        || quad
            .camera_depths_m
            .iter()
            .any(|d| !d.is_finite() || *d <= 0.)
        || quad.pixels.iter().flatten().any(|x| !x.is_finite())
    {
        return Err("invalid original HUD projection input".into());
    }
    let mut image = image;
    if let Some(f) = fill_override {
        image.fill = f;
    }
    let m = local_mesh(image)?;
    let display = display.map(f64::from);
    let raw = raw_rect(image);
    // Reconstruct homogeneous clip corners from the already projected corners.
    // Unity RectTransform is planar; applying the local xy fractions in clip space
    // (not in NDC) preserves the authored pad/trim/fill and tilted texture sampling.
    let q: [[f64; 3]; 4] = std::array::from_fn(|i| {
        let [x, y] = quad.pixels[i];
        let w = quad.camera_depths_m[i];
        [
            (2. * x / display[0] - 1.) * w,
            (2. * y / display[1] - 1.) * w,
            w,
        ]
    });
    let vertices = m
        .vertices
        .into_iter()
        .map(|v| {
            let u = (f64::from(v.xy[0]) - f64::from(raw[0])) / f64::from(raw[2]);
            let t = (f64::from(v.xy[1]) - f64::from(raw[1])) / f64::from(raw[3]);
            let mix = |a, b, k| a + (b - a) * k;
            let clip_xyw = std::array::from_fn(|j| {
                mix(mix(q[0][j], q[1][j], u), mix(q[3][j], q[2][j], u), t) as f32
            });
            HudVertex {
                clip_xyw,
                inverse_w: clip_xyw[2].recip(),
                uv: v.uv,
            }
        })
        .collect();
    Ok(HudMesh {
        vertices,
        indices: m.indices,
    })
}
