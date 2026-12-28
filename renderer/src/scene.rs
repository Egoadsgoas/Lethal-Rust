use super::{
    Draw,
    obj::{self, Mesh},
    render,
};
use glam::{Mat4, Quat, Vec3};
use serde_json::{Value as V, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
};
fn read(p: &Path) -> Result<V, String> {
    let x = fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    serde_json::from_slice(x.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&x))
        .map_err(|e| e.to_string())
}
fn rel(base: &Path, v: &V) -> Result<PathBuf, String> {
    let p = Path::new(v.as_str().ok_or("missing asset filename")?);
    if p.components().count() == 0 || !p.components().all(|c| matches!(c, Component::Normal(_))) {
        return Err("only relative checked scene asset paths allowed".into());
    }
    Ok(base.join(p))
}
fn f(v: &V, k: &str) -> Result<f32, String> {
    let x = v[k]
        .as_f64()
        .ok_or_else(|| format!("scene number {k} missing"))? as f32;
    if x.is_finite() {
        Ok(x)
    } else {
        Err("nonfinite float".into())
    }
}
fn vec3(v: &V) -> Result<Vec3, String> {
    Ok(Vec3::new(f(v, "x")?, f(v, "y")?, f(v, "z")?))
}
pub fn world(ancestry: &V) -> Result<Mat4, String> {
    let nodes = ancestry.as_array().ok_or("missing ancestry")?;
    if nodes.is_empty() || nodes.len() > 256 {
        return Err("invalid ancestor count".into());
    }
    let mut world = Mat4::IDENTITY;
    for n in nodes {
        let v = vec3(&n["localPosition"])?;
        let s = vec3(&n["localScale"])?;
        let r = &n["localRotation"];
        let q = Quat::from_xyzw(f(r, "x")?, f(r, "y")?, f(r, "z")?, f(r, "w")?);
        if (q.length_squared() - 1.).abs() > 0.002 {
            return Err("invalid source quaternion".into());
        }
        world *= Mat4::from_scale_rotation_translation(s, q.normalize(), v);
    }
    if !world.is_finite() || world.determinant().abs() < 1e-14 {
        return Err("noninvertible world transform".into());
    }
    Ok(world)
}
fn prop<'a>(v: &'a V, g: &str, n: &str) -> Option<&'a V> {
    v["m_SavedProperties"][g]
        .as_array()?
        .iter()
        .find(|x| x[0].as_str() == Some(n))?
        .get(1)
}
fn mat(p: &Path, tex_present: bool, raw: &V) -> Result<([f32; 4], [f32; 4], bool, V), String> {
    if raw["listed_source_properties"].is_object() {
        let props = &raw["listed_source_properties"];
        let color = &raw["base_color"];
        let tint = [
            f(color, "r")?,
            f(color, "g")?,
            f(color, "b")?,
            f(color, "a")?,
        ];
        let (st, slot) = if let Some(slot) = raw["albedo_property"].as_str() {
            let t = props["m_TexEnvs"]
                .as_array()
                .and_then(|a| a.iter().find(|p| p[0].as_str() == Some(slot)))
                .and_then(|p| p.get(1))
                .ok_or("source albedo slot missing")?;
            if !["_BaseColorMap", "_MainTex"].contains(&slot)
                || t["m_Texture"]["ref"] != raw["texture_id"]
            {
                return Err("exported albedo does not match serialized reference".into());
            }
            (
                [
                    f(&t["m_Scale"], "x")?,
                    f(&t["m_Scale"], "y")?,
                    f(&t["m_Offset"], "x")?,
                    f(&t["m_Offset"], "y")?,
                ],
                Some(slot),
            )
        } else {
            ([1., 1., 0., 0.], None)
        };
        if tex_present && (slot.is_none() || raw["texture"].as_str().is_none()) {
            return Err("texture without source reference".into());
        }
        return Ok((
            tint,
            st,
            true,
            json!({"name":raw["name"],"source_id":raw["source_id"],"slot":slot,"texture_id":raw["texture_id"],"texture_file":raw["texture"],"opaque_diagnostic":true}),
        ));
    }
    let m = &raw;
    let m = m
        .get("material")
        .filter(|p| p["m_SavedProperties"].is_object())
        .unwrap_or(&m);
    let color = prop(m, "m_Colors", "_BaseColor").or_else(|| prop(m, "m_Colors", "_Color"));
    let tint = if let Some(c) = color {
        [f(c, "r")?, f(c, "g")?, f(c, "b")?, f(c, "a")?]
    } else {
        [1.; 4]
    };
    let base = ["_BaseColorMap", "_MainTex"]
        .into_iter()
        .filter_map(|s| prop(m, "m_TexEnvs", s).map(|p| (s, p)))
        .find(|(_, p)| {
            p["m_Texture"]["m_PathID"]
                .as_i64()
                .is_some_and(|id| id != 0)
        });
    let st = if let Some((_, t)) = base {
        [
            f(&t["m_Scale"], "x")?,
            f(&t["m_Scale"], "y")?,
            f(&t["m_Offset"], "x")?,
            f(&t["m_Offset"], "y")?,
        ]
    } else {
        [1., 1., 0., 0.]
    };
    if tex_present && base.is_none() {
        return Err(format!("{} has no linked source albedo", p.display()));
    }
    let info = json!({"name":m["m_Name"],"source_shader":m["m_Shader"],"slot":base.map(|p|p.0),"texture_pptr":base.map(|p|&p.1["m_Texture"]),"opaque_diagnostic":true,"tint_from_material":color.is_some(),"source_surface_type":prop(m,"m_Floats","_SurfaceType"),"source_cutout":prop(m,"m_Floats","_AlphaCutoffEnable")});
    Ok((tint, st, color.is_some(), info))
}
fn material_fx(raw: &V) -> Result<super::MaterialFx, String> {
    let props = &raw["listed_source_properties"];
    let prop = |group: &str, k: &str| {
        props[group]
            .as_array()
            .and_then(|a| a.iter().find(|p| p[0].as_str() == Some(k)))
            .and_then(|p| p.get(1))
    };
    let n = |k: &str| prop("m_Floats", k).and_then(|v| v.as_f64());
    let cutoff = if n("_AlphaCutoffEnable") == Some(1.) {
        n("_AlphaCutoff").ok_or("missing _AlphaCutoff")? as f32
    } else {
        -1.
    };
    let emiss = prop("m_Colors", "_EmissiveColor");
    let emission = if let Some(v) = emiss {
        [f(v, "r")?, f(v, "g")?, f(v, "b")?]
    } else {
        [0.; 3]
    };
    let emission_st = if let Some(v) =
        prop("m_TexEnvs", "_EmissiveColorMap").filter(|v| !v["m_Texture"].is_null())
    {
        if v["m_Texture"]["ref"] != raw["texture_id"] || raw["texture"].as_str().is_none() {
            return Err("non-base independent emission-map sampling is not linked".into());
        }
        Some([
            f(&v["m_Scale"], "x")?,
            f(&v["m_Scale"], "y")?,
            f(&v["m_Offset"], "x")?,
            f(&v["m_Offset"], "y")?,
        ])
    } else {
        None
    };
    let trans = n("_SurfaceType") == Some(1.);
    let additive = trans && n("_SrcBlend") == Some(1.) && n("_DstBlend") == Some(1.);
    let premul = trans && n("_SrcBlend") == Some(1.) && n("_DstBlend") == Some(10.);
    if trans
        && (!(additive || premul) || n("_ZWrite") != Some(0.) || n("_ZTestTransparent") != Some(4.))
    {
        return Err(format!("{}: unsupported source blend/depth", raw["name"]));
    }
    Ok(super::MaterialFx {
        premul,
        cutoff,
        emission,
        emission_st,
        additive,
    })
}
pub(crate) struct Fixture {
    pub mesh: Mesh,
    pub draws: Vec<Draw>,
    pub records: Vec<V>,
    pub source_scene: String,
    pub unique_meshes: usize,
    pub material_file_reads: usize,
    pub material_requests: usize,
}
pub(crate) fn load_fixture(
    manifest: &Path,
    out: &Path,
    srcmat: bool,
    ship_only: bool,
) -> Result<Fixture, String> {
    let data = read(manifest)?;
    if ship_only && data["source_scene"].as_str() != Some("level3") {
        return Err("this inspection path binds to level3 HangarShip only".into());
    }
    let base = manifest.parent().ok_or("no scene directory")?;
    let instances = data["instances"].as_array().ok_or("no scene instances")?;
    if instances.is_empty() || instances.len() > 1024 {
        return Err("scene instance count not within fixture bounds".into());
    }
    let mirror = Mat4::from_scale(Vec3::new(-1., 1., 1.));
    let mut mesh = Mesh {
        v: vec![],
        i: vec![],
        bounds: [Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)],
        pos: 0,
        normal_count: 0,
        tex_count: 0,
        zero: 0,
        complete_uv: true,
        sections: vec![],
        groups: Default::default(),
        materials: Default::default(),
    };
    let mut cached = BTreeMap::new();
    let mut material_cache: BTreeMap<
        (PathBuf, bool),
        ([f32; 4], [f32; 4], bool, V, super::MaterialFx),
    > = BTreeMap::new();
    let mut material_file_reads = 0;
    let mut material_requests = 0;
    let mut draws = vec![];
    let mut records = vec![];
    for item in instances {
        let name = item["name"].as_str().ok_or("unnamed instance")?;
        let path = rel(base, &item["mesh"])?;
        if !cached.contains_key(&path) {
            let m = obj::parse(&fs::read_to_string(&path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("{name}: {e}"))?;
            cached.insert(path.clone(), m);
        }
        let src = &cached[&path];
        let model = world(&item["ancestry"])?;
        let world_obj = mirror * model * mirror;
        let nmat = world_obj.inverse().transpose();
        let chain = item["ancestry"].as_array().unwrap();
        let offset: u32 = mesh.v.len().try_into().map_err(|_| "geometry overflow")?;
        let start: u32 = mesh.i.len().try_into().map_err(|_| "index overflow")?;
        for mut v in src.v.iter().copied() {
            let pos = world_obj.transform_point3(Vec3::from_array(v.pos));
            if !pos.is_finite() {
                return Err("nonfinite transformed vertex".into());
            }
            mesh.bounds[0] = mesh.bounds[0].min(pos);
            mesh.bounds[1] = mesh.bounds[1].max(pos);
            v.pos = pos.to_array();
            v.n = nmat
                .transform_vector3(Vec3::from_array(v.n))
                .normalize_or_zero()
                .to_array();
            mesh.v.push(v);
        }
        for &i in &src.i {
            mesh.i.push(offset.checked_add(i).ok_or("index overflow")?)
        }
        mesh.pos += src.pos;
        mesh.zero += src.zero;
        mesh.normal_count += src.normal_count;
        mesh.tex_count += src.tex_count;
        mesh.complete_uv &= src.complete_uv;
        let end: u32 = mesh.i.len().try_into().map_err(|_| "index overflow")?;
        let slots = item["materials_by_submesh"].as_array();
        let draw_first = draws.len();
        let mut mat_records = vec![];
        let mut drawn = 0u32;
        for (group, idx) in &src.sections {
            let slot_idx = group
                .rsplit('_')
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or_else(|| format!("{name}: no Unity submesh index in {group}"))?;
            let sub = if let Some(slots) = slots {
                slots.get(slot_idx).unwrap_or(&V::Null)
            } else {
                item
            };
            let tex = if sub["texture"].is_null() {
                None
            } else {
                Some(rel(base, &sub["texture"])?)
            };
            if tex.is_some()
                && !src.complete_uv
                && !(item["geometry"]["uv0"] == false
                    && src.tex_count == 0
                    && src.v.iter().all(|v| v.uv == [0., 0.]))
            {
                return Err(format!("{name}: texture but mesh has no UVs"));
            }
            if let Some(t) = &tex {
                if t == out {
                    return Err("cannot overwrite input texture".into());
                }
            }
            let (tint, st, flat, material, fx) = if sub["material"].is_null() {
                if tex.is_some() {
                    return Err("texture without material".into());
                }
                (
                    [1.; 4],
                    [1., 1., 0., 0.],
                    false,
                    V::Null,
                    super::MaterialFx::default(),
                )
            } else {
                let path = rel(base, &sub["material"])?;
                let key = (path, tex.is_some());
                material_requests += 1;
                if !material_cache.contains_key(&key) {
                    let raw = read(&key.0)?;
                    let (tint, st, flat, metadata) = mat(&key.0, key.1, &raw)?;
                    let fx = if srcmat {
                        material_fx(&raw)?
                    } else {
                        Default::default()
                    };
                    material_cache.insert(key.clone(), (tint, st, flat, metadata, fx));
                    material_file_reads += 1;
                }
                material_cache[&key].clone()
            };
            if let Some(id) = sub["material_id"].as_str() {
                if material["source_id"].as_str() != Some(id)
                    || material["texture_id"] != sub["texture_id"]
                    || material["texture_file"] != sub["texture"]
                {
                    return Err(format!(
                        "{name}: submesh {slot_idx} material source link mismatch"
                    ));
                }
            }
            let range = start + idx.start..start + idx.end;
            drawn += idx.end - idx.start;
            draws.push(Draw {
                fx,
                range,
                tex,
                tint,
                st,
                flat_source: flat,
                wh: None,
            });
            mat_records.push(json!({"group":group,"slot":slot_idx,"triangles":(idx.end-idx.start)/3,"material":material,"source_additive_applied":fx.additive,"source_cutoff_applied":fx.cutoff,"source_constant_emission_applied":fx.emission}));
        }
        if drawn != end - start {
            return Err("submesh coverage mismatch".into());
        }
        if item["geometry"]["vertices"].as_u64() != Some(src.pos as u64)
            || item["geometry"]["triangles"].as_u64() != Some((src.i.len() / 3) as u64)
        {
            return Err("scene submesh differs from source counts".into());
        }
        let ref_world = item["worldMatrixUnityRowMajor"]
            .as_array()
            .ok_or("missing independent world matrix")?;
        let cols = model.to_cols_array();
        let mut err = 0.0f64;
        for row in 0..4 {
            for col in 0..4 {
                let rs = ref_world
                    .get(row)
                    .and_then(|v| v.get(col))
                    .and_then(|v| v.as_f64())
                    .ok_or("invalid reference world matrix")?;
                let e = (f64::from(cols[col * 4 + row]) - rs).abs();
                err = err.max(e);
                if e > 0.0007 * (1. + rs.abs()) {
                    return Err(format!("{name}: hierarchy mismatch {e}"));
                }
            }
        }
        let genuine = if item["sourceAncestry"].is_array() {
            world(&item["sourceAncestry"])?
        } else {
            model
        };
        let source_ref = item["sourceWorldMatrixUnityRowMajor"]
            .as_array()
            .unwrap_or(ref_world);
        let genuine_cols = genuine.to_cols_array();
        let mut genuine_err = 0.0f64;
        for row in 0..4 {
            for col in 0..4 {
                let rs = source_ref
                    .get(row)
                    .and_then(|v| v.get(col))
                    .and_then(|v| v.as_f64())
                    .ok_or("invalid original Transform matrix")?;
                let e = (f64::from(genuine_cols[col * 4 + row]) - rs).abs();
                genuine_err = genuine_err.max(e);
                if e > 0.0007 * (1. + rs.abs()) {
                    return Err(format!("{name}: original source hierarchy mismatch {e}"));
                }
            }
        }
        let baked = item["mesh_in_world_space"].as_bool().unwrap_or(false);
        if baked && model != Mat4::IDENTITY {
            return Err(format!(
                "{name}: refusal to transform world-baked mesh twice"
            ));
        }
        records.push(json!({"gpu_vertex_range":[offset as usize,offset as usize+src.v.len()],"gpu_draw_range":[draw_first,draws.len()],"name":name,"mesh_baked_world":baked,"source_first_submesh":item["geometry"]["source_first_submesh"],"source_submesh_count":item["geometry"]["source_submesh_count"],"max_source_transform_reference_error":genuine_err,"render_model_unity_column_major":model.to_cols_array(),"instance_id":item["instance_id"],"renderer_id":item["renderer_id"],"transform_id":item["transform_id"],"mesh_id":item["mesh_id"],"max_world_matrix_reference_error":err,"mesh_file":item["mesh"],"material_file":item["material"],"texture_file":item["texture"],"ancestry_names":chain.iter().map(|n|&n["name"]).collect::<Vec<_>>(),"source_world_matrix_column_major":genuine_cols,"obj_world_matrix_column_major":world_obj.to_cols_array(),"world_origin_unity":genuine.transform_point3(Vec3::ZERO).to_array(),"source_normals":src.normal_count,"source_vertices":src.pos,"source_triangles":src.i.len()/3,"submeshes":mat_records}));
    }
    Ok(Fixture {
        mesh,
        draws,
        records,
        source_scene: data["source_scene"]
            .as_str()
            .or_else(|| {
                if data["source_prefab_id"] == "sharedassets1.assets:6302"
                    && data["source_item_id"] == "sharedassets1.assets:17510"
                {
                    Some("sharedassets1.assets:6302")
                } else if data["source_prefab_id"]=="sharedassets1.assets:4221" && data["source_item_id"]=="sharedassets1.assets:17517"{Some("sharedassets1.assets:4221")} else {
                    None
                }
            })
            .ok_or("missing source scene")?
            .to_owned(),
        unique_meshes: cached.len(),
        material_file_reads,
        material_requests,
    })
}
pub fn run(
    manifest: &Path,
    out: &Path,
    az: f32,
    srcmat: bool,
    view: Option<&super::camera::View>,
    w: u32,
    h: u32,
    sequence: Option<&[super::camera::View]>,
) -> Result<(), String> {
    let Fixture {
        mesh,
        draws,
        records,
        source_scene,
        unique_meshes,
        material_file_reads,
        material_requests,
    } = load_fixture(manifest, out, srcmat, view.is_some() || sequence.is_some())?;
    let num = records.len();
    let gpu = render(&mesh, &draws, out, w, h, az, view, sequence)?;
    let report = json!({"manifest":manifest,"source_scene":source_scene,"instance_count":num,"unique_meshes":unique_meshes,"material_file_reads":material_file_reads,"material_reference_uses":material_requests,"source_vertex_instances":mesh.pos,"triangles":mesh.i.len()/3,"bounds_obj_world":[mesh.bounds[0].to_array(),mesh.bounds[1].to_array()],"instances":records,"gpu":gpu,"player_view":view.map(|v|v.report(w,h)),"source_material_properties_enabled":srcmat,"scope":"Selected original GameObjects. Optional source material pass: constant emissive RGB, alpha cutoff and additive color blending with source depth-test/depth-write. Diagnostic camera, lighting, no cull. Not complete HDRP or a complete game."});
    fs::write(
        out.with_extension("json"),
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    println!(
        "scene={} instances={} meshes={} triangles={} coverage={} adapter={}",
        source_scene,
        num,
        unique_meshes,
        mesh.i.len() / 3,
        gpu["coverage_pixels"],
        gpu["adapter"]
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hierarchy_and_reflection() {
        let n = |name: &str, pos: [f32; 3], s: [f32; 3]| json!({"name":name,"localPosition":{"x":pos[0],"y":pos[1],"z":pos[2]},"localScale":{"x":s[0],"y":s[1],"z":s[2]},"localRotation":{"x":0.,"y":0.,"z":0.,"w":1.}});
        let nodes = json!([
            n("parent", [10., 0., 0.], [2., 2., 2.]),
            n("child", [3., 2., 1.], [1., 1., 1.])
        ]);
        let w = world(&nodes).unwrap();
        assert_eq!(w.transform_point3(Vec3::ZERO), Vec3::new(16., 4., 2.));
        let h = Mat4::from_scale(Vec3::new(-1., 1., 1.));
        assert_eq!(
            (h * w * h).transform_point3(Vec3::new(-1., 0., 0.)),
            Vec3::new(-18., 4., 2.)
        );
    }
    #[test]
    fn relative_only() {
        assert!(rel(Path::new("x"), &json!("../out")).is_err());
        assert!(rel(Path::new("x"), &json!("meshes/sample.obj")).is_ok());
    }
}
