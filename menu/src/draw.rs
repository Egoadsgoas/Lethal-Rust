//! Project only the authored, default MainButtons subtree from the original screen-space camera.
//! Renderer-agnostic: glyph raster, atlas/asset loading, animations and non-home panel overlaps are separate.
use super::{string, vec, Layer, Menu, Scene, Value, F};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PixelRect {
    pub min: [f64; 2],
    pub max: [f64; 2],
}
impl PixelRect {
    pub fn midpoint(self) -> [f64; 2] {
        [
            (self.min[0] + self.max[0]) / 2.,
            (self.min[1] + self.max[1]) / 2.,
        ]
    }
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Art {
    Sprite {
        sprite: Option<String>,
        material: Option<String>,
        rgba: [f64; 4],
    },
    Tmp {
        text: String,
        font: Option<String>,
        material: Option<String>,
        font_rgba: [f64; 4],
        graphic_rgba: [f64; 4],
        font_size: f64,
        font_style: i32,
        horizontal_alignment: i32,
        vertical_alignment: i32,
        margin: [f64; 4],
    },
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawItem {
    pub object: String,
    pub component: String,
    pub depth: usize,
    pub bounds: PixelRect,
    pub quad: [[f64; 2]; 4],
    pub canvas_group_alpha: f64,
    pub raycast_target: bool,
    pub button: Option<String>,
    pub art: Art,
    #[serde(skip)]
    inverse: Transform,
    #[serde(skip)]
    rect: PixelRect,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonRect {
    pub object: String,
    pub component: String,
    pub authored_bounds: PixelRect,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MainDraw {
    pub display: [u32; 2],
    pub scale: f64,
    pub canvas: String,
    pub scaler: String,
    pub camera: String,
    pub raycaster: String,
    pub elements: Vec<DrawItem>,
    pub buttons: Vec<ButtonRect>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Transform {
    x: [f64; 2],
    y: [f64; 2],
    p: [f64; 2],
}
impl Transform {
    fn ident() -> Self {
        Self {
            x: [1., 0.],
            y: [0., 1.],
            p: [0., 0.],
        }
    }
    fn apply(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            self.x[0] * x + self.y[0] * y + self.p[0],
            self.x[1] * x + self.y[1] * y + self.p[1],
        ]
    }
    fn inverse(self) -> F<Self> {
        let d = self.x[0] * self.y[1] - self.x[1] * self.y[0];
        if d.abs() < 1e-12 || !d.is_finite() {
            return Err("zero scale or invalid source UI transform".into());
        }
        let mut inv = Self {
            x: [self.y[1] / d, -self.x[1] / d],
            y: [-self.y[0] / d, self.x[0] / d],
            p: [0.; 2],
        };
        inv.p = inv.apply([-self.p[0], -self.p[1]]);
        Ok(inv)
    }
    fn compose(self, r: Self) -> Self {
        let mul = |[x, y]: [f64; 2]| [self.x[0] * x + self.y[0] * y, self.x[1] * x + self.y[1] * y];
        Self {
            x: mul(r.x),
            y: mul(r.y),
            p: self.apply(r.p),
        }
    }
}
fn number(x: &Value, k: &str) -> F<f64> {
    x[k].as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("invalid source numeric field {k}"))
}
fn integer(x: &Value, k: &str) -> F<i32> {
    x[k].as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| format!("invalid original integer {k}"))
}
fn pair(value: &Value) -> F<[f64; 2]> {
    Ok([number(value, "x")?, number(value, "y")?])
}
fn four(value: &Value, keys: [&str; 4]) -> F<[f64; 4]> {
    Ok([
        number(value, keys[0])?,
        number(value, keys[1])?,
        number(value, keys[2])?,
        number(value, keys[3])?,
    ])
}
fn flag(x: &Value, k: &str) -> F<bool> {
    if let Some(b) = x[k].as_bool() {
        return Ok(b);
    }
    match x[k].as_i64() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => Err(format!("invalid original flag {k}")),
    }
}
fn source_ref(x: &Value) -> F<Option<String>> {
    if x.is_null() {
        return Ok(None);
    }
    let id = string(x, "ref")?;
    if !id
        .rsplit_once(':')
        .is_some_and(|(_, v)| x["path_id"].as_str() == Some(v))
    {
        return Err("UI asset pointer disagrees with source identity".into());
    }
    Ok(Some(id.into()))
}
fn bounds(quad: [[f64; 2]; 4]) -> PixelRect {
    let min = std::array::from_fn(|i| quad.iter().map(|p| p[i]).fold(f64::INFINITY, f64::min));
    let max = std::array::from_fn(|i| quad.iter().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max));
    PixelRect { min, max }
}
fn area_quad(t: Transform, r: PixelRect) -> [[f64; 2]; 4] {
    [
        t.apply(r.min),
        t.apply([r.max[0], r.min[1]]),
        t.apply(r.max),
        t.apply([r.min[0], r.max[1]]),
    ]
}
fn apply_rect(parent: Transform, rect: PixelRect, r: &Value) -> F<(Transform, PixelRect)> {
    if r["type"] != "RectTransform" {
        return Err("MainButtons layout unexpectedly includes a non-RectTransform".into());
    }
    let del = pair(&r["m_SizeDelta"])?;
    let pos = pair(&r["m_AnchoredPosition"])?;
    let pivot = pair(&r["m_Pivot"])?;
    let lo = pair(&r["m_AnchorMin"])?;
    let hi = pair(&r["m_AnchorMax"])?;
    let floor: [f64; 2] =
        std::array::from_fn(|i| rect.min[i] + lo[i] * (rect.max[i] - rect.min[i]));
    let ceil: [f64; 2] = std::array::from_fn(|i| rect.min[i] + hi[i] * (rect.max[i] - rect.min[i]));
    let size: [f64; 2] = std::array::from_fn(|i| ceil[i] - floor[i] + del[i]);
    let origin = std::array::from_fn(|i| floor[i] + (ceil[i] - floor[i]) * pivot[i] + pos[i]);
    let child = PixelRect {
        min: std::array::from_fn(|i| 0. - pivot[i] * size[i]),
        max: std::array::from_fn(|i| (1. - pivot[i]) * size[i]),
    };
    if size.into_iter().any(|x| x <= 0.) {
        return Err("unsupported negative/empty original home rect".into());
    }
    let q = four(&r["m_LocalRotation"], ["x", "y", "z", "w"])?;
    let qlen = q.iter().map(|x| x * x).sum::<f64>();
    if q[0].abs() + q[1].abs() > 1e-6 || (qlen - 1.).abs() > 1e-5 {
        return Err("out-of-plane source layout rotation".into());
    }
    let sz = pair(&r["m_LocalScale"])?;
    let c = 1. - 2. * q[2] * q[2];
    let s = 2. * q[2] * q[3];
    if sz.into_iter().any(|x| x <= 0.) {
        return Err("flipped source geometry is beyond authored home panel".into());
    }
    Ok((
        parent.compose(Transform {
            x: [c * sz[0], s * sz[0]],
            y: [-s * sz[1], c * sz[1]],
            p: origin,
        }),
        child,
    ))
}
fn element_art(row: &Value) -> F<Art> {
    let f = &row["fields"];
    let rgba = |k: &str| four(&f[k], ["r", "g", "b", "a"]);
    match row["type"].as_str() {
        Some("TextMeshProUGUI") => Ok(Art::Tmp {
            text: string(f, "m_text")?.into(),
            font: source_ref(&f["m_fontAsset"])?,
            material: source_ref(&f["m_sharedMaterial"])?,
            font_rgba: rgba("m_fontColor")?,
            graphic_rgba: rgba("m_Color")?,
            font_size: number(f, "m_fontSize")?,
            font_style: integer(f, "m_fontStyle")?,
            horizontal_alignment: integer(f, "m_HorizontalAlignment")?,
            vertical_alignment: integer(f, "m_VerticalAlignment")?,
            margin: four(&f["m_margin"], ["x", "y", "z", "w"])?,
        }),
        Some("Image") => Ok(Art::Sprite {
            sprite: source_ref(&f["m_Sprite"])?,
            material: source_ref(&f["m_Material"])?,
            rgba: rgba("m_Color")?,
        }),
        _ => Err("unsupported presentation component".into()),
    }
}
fn rect_id<'a>(s: &'a Scene, g: &str) -> F<&'a str> {
    s.pose
        .get(g)
        .map(String::as_str)
        .ok_or("missing source UI transform".into())
}
fn owner_components<'a>(s: &'a Scene, owner: &str) -> F<Vec<&'a Value>> {
    let go = s.objects.get(owner).ok_or("unresolved source UI owner")?;
    Ok(vec(go, "components")?
        .iter()
        .filter_map(|x| x.as_str().and_then(|id| s.components.get(id)))
        .collect())
}
fn single_component<'a>(s: &'a Scene, kind: &str) -> F<&'a Value> {
    let mut rows = s.components.values().filter(|r| r["type"] == kind);
    let first = rows.next().ok_or_else(|| format!("no original {kind}"))?;
    if rows.next().is_some() {
        Err(format!("ambiguous original {kind}"))
    } else {
        Ok(first)
    }
}
fn check_scope_kind(k: &str) -> bool {
    matches!(
        k,
        "Canvas"
            | "CanvasScaler"
            | "HorizontalLayoutGroup"
            | "VerticalLayoutGroup"
            | "GridLayoutGroup"
            | "ContentSizeFitter"
            | "AspectRatioFitter"
            | "Mask"
            | "RectMask2D"
    )
}
struct Traverse<'a> {
    menu: &'a Menu,
    scene: &'a Scene,
    out: &'a mut MainDraw,
}
impl Traverse<'_> {
    fn node(
        &mut self,
        tid: &str,
        parent: Transform,
        rect: PixelRect,
        mut alpha: f64,
        mut blocks: bool,
        mut interact: bool,
        mut button: Option<String>,
        depth: u8,
    ) -> F<()> {
        if depth > 40 {
            return Err("invalid main UI sibling tree".into());
        }
        let row = self
            .scene
            .transforms
            .get(tid)
            .ok_or("missing original MainButtons child rect")?;
        let gid = string(&row["m_GameObject"], "ref")?;
        if !self.menu.active(gid)? {
            return Ok(());
        }
        let cmp = owner_components(self.scene, gid)?;
        let (tx, local) = apply_rect(parent, rect, row)?;
        for item in &cmp {
            let kind = string(item, "type")?;
            let sf = &item["fields"];
            if check_scope_kind(kind) && sf["m_Enabled"].as_i64() != Some(0) {
                return Err(format!("unresolved driven scope: {kind} {tid}"));
            }
            if kind == "CanvasGroup" && flag(sf, "m_Enabled")? {
                if sf["m_IgnoreParentGroups"].as_bool().unwrap_or(false) {
                    blocks = true;
                    interact = true;
                }
                alpha *= number(sf, "m_Alpha")?;
                blocks &= flag(sf, "m_BlocksRaycasts")?;
                interact &= flag(sf, "m_Interactable")?;
            }
            if kind == "Button" && flag(sf, "m_Enabled")? && flag(sf, "m_Interactable")? {
                let id = string(item, "id")?.to_owned();
                let authored_bounds = bounds(area_quad(tx, local));
                self.out.buttons.push(ButtonRect {
                    object: gid.into(),
                    component: id.clone(),
                    authored_bounds,
                });
                if interact {
                    button = Some(id);
                }
            }
        }
        for item in cmp {
            let kind = string(item, "type")?;
            let f = &item["fields"];
            if !matches!(kind, "Image" | "TextMeshProUGUI") || !flag(f, "m_Enabled")? {
                continue;
            }
            let quad = area_quad(tx, local);
            let ray = flag(f, "m_RaycastTarget")? && blocks;
            if ray
                && !f["m_RaycastPadding"].is_null()
                && four(&f["m_RaycastPadding"], ["x", "y", "z", "w"])?
                    .iter()
                    .any(|&v| v != 0.)
            {
                return Err("home raycast padding requires additional handling".into());
            }
            self.out.elements.push(DrawItem {
                object: gid.into(),
                component: string(item, "id")?.into(),
                depth: self.out.elements.len(),
                bounds: bounds(quad),
                quad,
                canvas_group_alpha: alpha,
                raycast_target: ray,
                button: button.clone(),
                art: element_art(item)?,
                inverse: tx.inverse()?,
                rect: local,
            });
        }
        for ptr in vec(row, "m_Children")? {
            self.node(
                string(ptr, "ref")?,
                tx,
                local,
                alpha,
                blocks,
                interact,
                button.clone(),
                depth + 1,
            )?;
        }
        Ok(())
    }
}
impl Menu {
    /// MainButtons only; other panels, 3D title artwork and authored animation driven positions are deliberately out of scope.
    pub fn project_original_home(&self, display: [u32; 2]) -> F<MainDraw> {
        if self.layer != Layer::Main
            || !self.active(&self.p("home")?)?
            || self.active(&self.p("host")?)?
            || self.active(&self.p("settings")?)?
            || self.active(&self.p("credits")?)?
        {
            return Err("only original default MainButtons is projected by this slice".into());
        }
        let [w, h] = display;
        if !(320..=8192).contains(&w) || !(200..=8192).contains(&h) {
            return Err("invalid application viewport".into());
        }
        let scene = self.a.scene(self.layer);
        let canv = single_component(scene, "Canvas")?;
        let scaler = single_component(scene, "CanvasScaler")?;
        let ray = single_component(scene, "GraphicRaycaster")?;
        let canvas_owner = string(canv, "game_object")?;
        let canvas_f = &canv["fields"];
        let scal = &scaler["fields"];
        if !flag(canvas_f, "m_Enabled")?
            || canvas_f["m_RenderMode"] != 1
            || canvas_owner != string(scaler, "game_object")?
            || canvas_owner != string(ray, "game_object")?
            || !flag(&ray["fields"], "m_Enabled")?
            || ray["fields"]["m_BlockingObjects"] != 0
            || scal["m_UiScaleMode"] != 1
            || scal["m_ScreenMatchMode"] != 1
        {
            return Err("unsupported original canvas mode or raycaster".into());
        }
        let camera =
            source_ref(&canvas_f["m_Camera"])?.ok_or("missing source screen-space camera")?;
        let cam = scene
            .components
            .get(&camera)
            .ok_or("original UI camera unresolved")?;
        let viewport = &cam["fields"]["m_NormalizedViewPortRect"];
        if cam["type"] != "Camera"
            || !cam["fields"]["m_TargetTexture"].is_null()
            || [
                number(viewport, "x")?,
                number(viewport, "y")?,
                number(viewport, "width")?,
                number(viewport, "height")?,
            ] != [0., 0., 1., 1.]
        {
            return Err("source camera uses a cropped or offscreen viewport".into());
        }
        let dim = pair(&scal["m_ReferenceResolution"])?;
        if dim.into_iter().any(|x| x <= 0.) {
            return Err("invalid original CanvasScaler reference size".into());
        }
        // Unity's installed CanvasScaler::HandleScaleWithScreenSize, ScreenMatchMode.Expand.
        let scale = (w as f32 / dim[0] as f32).min(h as f32 / dim[1] as f32) as f64;
        let pixels = Transform {
            x: [scale, 0.],
            y: [0., -scale],
            p: [0., h as f64],
        }; // output top-left, Unity starts bottom-left
           // ScreenSpaceCamera stretches root canvas during Unity layout (serialized root scale is 0).
        let canvas_rect = PixelRect {
            min: [0., 0.],
            max: [w as f64 / scale, h as f64 / scale],
        };
        let home = self.p("home")?;
        let mut parents = vec![];
        let mut node = home.as_str();
        for _ in 0..40 {
            let p = scene
                .parents
                .get(node)
                .ok_or("source home node does not descend from canvas")?;
            if p == canvas_owner {
                break;
            }
            parents.push(p.to_owned());
            node = p;
        }
        if scene.parents.get(node).map(String::as_str) != Some(canvas_owner) {
            return Err("original home ancestry exceeds bound".into());
        }
        let mut t = Transform::ident();
        let mut r = canvas_rect;
        for parent in parents.into_iter().rev() {
            let src = &scene.transforms[rect_id(scene, &parent)?];
            if owner_components(scene, &parent)?.iter().any(|v| {
                matches!(
                    v["type"].as_str(),
                    Some(
                        "CanvasGroup"
                            | "Mask"
                            | "RectMask2D"
                            | "ContentSizeFitter"
                            | "AspectRatioFitter"
                    )
                )
            }) {
                return Err("outside fixed-depth authored parent subset".into());
            }
            (t, r) = apply_rect(t, r, src)?;
        }
        let mut out = MainDraw {
            display,
            scale,
            canvas: string(canv, "id")?.into(),
            scaler: string(scaler, "id")?.into(),
            camera,
            raycaster: string(ray, "id")?.into(),
            elements: vec![],
            buttons: vec![],
        };
        Traverse {
            menu: self,
            scene,
            out: &mut out,
        }
        .node(
            rect_id(scene, &home)?,
            pixels.compose(t),
            r,
            1.,
            true,
            true,
            None,
            0,
        )?;
        Ok(out)
    }
}
impl MainDraw {
    /// First active GraphicRaycaster hit under the original home canvas. A nonbutton graphic
    /// can consume a hit; disabled Image components contribute no false button area.
    pub fn mouse_hit(&self, pixel: [f64; 2]) -> Option<&str> {
        if pixel.into_iter().any(|x| !x.is_finite())
            || pixel[0] < 0.
            || pixel[1] < 0.
            || pixel[0] > self.display[0] as f64
            || pixel[1] > self.display[1] as f64
        {
            return None;
        }
        self.elements
            .iter()
            .rev()
            .filter(|x| x.raycast_target)
            .find(|x| {
                let pos = x.inverse.apply(pixel);
                (0..2).all(|i| pos[i] >= x.rect.min[i] && pos[i] <= x.rect.max[i])
            })
            .and_then(|item| item.button.as_deref())
    }
}
