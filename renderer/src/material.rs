use serde_json::Value as V;
use std::{
    fs,
    path::{Component, Path, PathBuf},
};
pub struct Verified {
    pub mesh: PathBuf,
    pub texture: PathBuf,
    pub scale_offset: [f32; 4],
    pub tint: [f32; 4],
    pub pos: usize,
    pub triangles: usize,
    pub wh: [u32; 2],
    pub provenance: V,
}
fn at<'a>(v: &'a V, k: &str) -> Result<&'a V, String> {
    v.pointer(k)
        .ok_or_else(|| format!("missing provenance {k}"))
}
fn s<'a>(v: &'a V, k: &str) -> Result<&'a str, String> {
    at(v, k)?.as_str().ok_or_else(|| format!("not string: {k}"))
}
fn u(v: &V, k: &str) -> Result<u64, String> {
    at(v, k)?
        .as_u64()
        .ok_or_else(|| format!("not unsigned: {k}"))
}
fn f(v: &V, k: &str) -> Result<f32, String> {
    let x = at(v, k)?
        .as_f64()
        .ok_or_else(|| format!("not numeric: {k}"))? as f32;
    if x.is_finite() {
        Ok(x)
    } else {
        Err("nonfinite".into())
    }
}
fn property<'a>(m: &'a V, group: &str, name: &str) -> Result<&'a V, String> {
    m["m_SavedProperties"][group]
        .as_array()
        .and_then(|a| a.iter().find(|p| p[0].as_str() == Some(name)))
        .and_then(|p| p.get(1))
        .ok_or_else(|| format!("missing {name}"))
}
fn sibling(base: &Path, name: &str) -> Result<PathBuf, String> {
    let p = Path::new(name);
    let mut c = p.components();
    if !matches!(c.next(), Some(Component::Normal(_))) || c.next().is_some() {
        return Err("export filenames must be immediate siblings".into());
    }
    Ok(base.join(p))
}
fn read(path: &Path) -> Result<V, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes))
        .map_err(|e| e.to_string())
}
pub fn load(path: &Path) -> Result<Verified, String> {
    let base = path.parent().ok_or("missing manifest directory")?;
    let m = read(path)?;
    let asset_file = s(&m, "/mesh/file")?;
    if s(&m, "/material/file")? != asset_file || s(&m, "/texture/file")? != asset_file {
        return Err("cross-file PPtr not verified by this importer".into());
    }
    let mesh = sibling(base, s(&m, "/mesh/file_name")?)?;
    let texture = sibling(base, s(&m, "/texture/file_name")?)?;
    let mat_file = sibling(base, s(&m, "/material/file_name")?)?;
    let mat = read(&mat_file)?;
    let material_id = u(&m, "/material/id")?.to_string();
    let tex_id = u(&m, "/texture/id")?;
    let instance = at(&m, "/instances")?
        .as_array()
        .and_then(|instances| {
            instances.iter().find(|v| {
                v["renderer_materials"].as_array().is_some_and(|x| {
                    x.len() == 1
                        && x[0]["file"].as_str() == Some(asset_file)
                        && x[0]["path_id"].as_str() == Some(material_id.as_str())
                })
            })
        })
        .ok_or("no verified single-material renderer instance")?;
    if s(&mat, "/m_Name")? != s(&m, "/material/name")? {
        return Err("material name mismatch".into());
    }
    let t = property(&mat, "m_TexEnvs", "_BaseColorMap")?;
    if u(t, "/m_Texture/m_FileID")? != 0 || u(t, "/m_Texture/m_PathID")? != tex_id {
        return Err("HDRP albedo pointer does not match texture".into());
    }
    let rgba = property(&mat, "m_Colors", "_BaseColor")?;
    let scale_offset = [
        f(t, "/m_Scale/x")?,
        f(t, "/m_Scale/y")?,
        f(t, "/m_Offset/x")?,
        f(t, "/m_Offset/y")?,
    ];
    let tint = [
        f(rgba, "/r")?,
        f(rgba, "/g")?,
        f(rgba, "/b")?,
        f(rgba, "/a")?,
    ];
    if property(&mat, "m_Floats", "_SurfaceType")?.as_f64() != Some(0.0)
        || property(&mat, "m_Floats", "_AlphaCutoffEnable")?.as_f64() != Some(0.0)
    {
        return Err("only opaque non-cutout source materials validated".into());
    }
    let provenance = serde_json::json!({"serialized_file":asset_file,"mesh_id":u(&m,"/mesh/id")?,"material_id":material_id,"texture_id":tex_id,"instance_id":instance["object"]["path_id"],"hdrp_source_shader":mat["m_Shader"],"slot":"_BaseColorMap","base_tint":tint,"uv_scale_offset":scale_offset,"scene_transform_applied":false});
    Ok(Verified {
        mesh,
        texture,
        scale_offset,
        tint,
        pos: u(&m, "/mesh/vertices")? as usize,
        triangles: u(&m, "/mesh/triangles")? as usize,
        wh: [
            u32::try_from(u(&m, "/texture/width")?).map_err(|e| e.to_string())?,
            u32::try_from(u(&m, "/texture/height")?).map_err(|e| e.to_string())?,
        ],
        provenance,
    })
}
