//! Diagnostic authored skin only. No rest-pose mesh is presented as a local animated player.
use super::{Draw, MaterialFx, obj, scene};
use glam::{Mat4, Vec3};
use lre_original_movement::first_person_skin::{ArmSkin, BONES, INDICES, Matrix, VERTICES};
use serde_json::{Value as V, json};
use std::path::Path;
fn num(v: &V) -> Result<f32, String> {
    v.as_f64()
        .filter(|n| n.is_finite())
        .map(|n| n as f32)
        .ok_or("missing genuine finite arm scalar".into())
}
fn chain(nodes: &V, ids: &V) -> Result<Mat4, String> {
    let ids = ids.as_array().ok_or("missing authentic ancestry")?;
    let mut seq = vec![];
    let mut prev = None;
    for id in ids {
        let key = id.as_str().ok_or("invalid bone ID")?;
        let row = &nodes[key];
        if row["source_transform"] != key
            || prev.is_some_and(|p| row["source_parent_transform"] != p)
        {
            return Err("broken source arm hierarchy".into());
        }
        seq.push(row.clone());
        prev = Some(key)
    }
    scene::world(&V::Array(seq))
}
fn matrix(v: &V) -> Result<Matrix, String> {
    let mut a = [[0.; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            a[r][c] = num(&v[r][c])?
        }
    }
    Ok(a)
}
pub fn fixture(root: &Path) -> Result<scene::Fixture, String> {
    let dir = root.join("assets/first-person-arms-fixture");
    let j: V = serde_json::from_slice(
        &std::fs::read(dir.join("manifest.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let m = &j["mesh"];
    let mat = &j["material"];
    let player = j["players"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["source_player"] == "level3:6903"))
        .ok_or("missing native camera owner")?;
    if m["source_mesh_id"] != "sharedassets3.assets:965"
        || m["vertex_count"] != VERTICES
        || m["index_count"] != INDICES
        || m["bind_pose_count"] != BONES
        || mat["source_material_id"] != "sharedassets1.assets:232"
        || player["renderer_source_id"] != "level3:4667"
        || player["camera_source_id"] != "level3:3645"
        || m["skin_file"]["name"] != "arms.skin"
    {
        return Err("unknown original first-person skin".into());
    }
    let skin = ArmSkin::from_source_fixture(
        &std::fs::read(dir.join("arms.skin")).map_err(|e| e.to_string())?,
    )
    .map_err(str::to_owned)?;
    let joints = player["bones_in_original_index_order"]
        .as_array()
        .ok_or("no native indexed joints")?;
    if joints.len() != BONES {
        return Err("wrong original first-person joint count".into());
    }
    let mut world = [[[0.; 4]; 4]; BONES];
    let mut maxerr = 0f32;
    let nodes = &player["transform_nodes"];
    for (i, j) in joints.iter().enumerate() {
        if j["skin_joint_index"] != i
            || player["renderer_fields"]["m_Bones"][i]["ref"] != j["transform_id"]
        {
            return Err("original joint order mismatch".into());
        }
        let raw = matrix(&j["source_authored_matrix_world_unity"])?;
        let authored = chain(nodes, &j["source_ancestors"])?;
        let cols = authored.to_cols_array();
        for r in 0..4 {
            for c in 0..4 {
                let e = (raw[r][c] - cols[c * 4 + r]).abs();
                maxerr = maxerr.max(e);
                if e > 0.0007 * (1. + raw[r][c].abs()) {
                    return Err("joint matrix does not match authentic ancestry".into());
                }
            }
        }
        world[i] = raw;
    }
    let weighted = skin.skin_world_unity(&world).map_err(str::to_owned)?;
    let mirror = Vec3::new(-1., 1., 1.);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    let verts = weighted
        .into_iter()
        .map(|v| {
            let p = Vec3::from_array(v.p) * mirror;
            lo = lo.min(p);
            hi = hi.max(p);
            obj::Vertex {
                pos: p.to_array(),
                n: (Vec3::from_array(v.normal) * mirror).to_array(),
                uv: v.uv,
            }
        })
        .collect();
    let mut ix = skin.indices;
    for t in ix.chunks_exact_mut(3) {
        t.swap(1, 2)
    }
    let tex = &mat["bound_texture_slots"]["_BaseColorMap"];
    if tex["m_Texture"]["ref"] != "sharedassets1.assets:661"
        || tex["file"] != "textures/sharedassets1_assets_661.png"
    {
        return Err("original Orange suit has no expected albedo".into());
    }
    let bc = mat["source_saved_properties"]["m_Colors"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e[0] == "_BaseColor"))
        .ok_or("missing suit tint")?;
    let tint = [
        num(&bc[1]["r"])?,
        num(&bc[1]["g"])?,
        num(&bc[1]["b"])?,
        num(&bc[1]["a"])?,
    ];
    let st = [
        num(&tex["m_Scale"]["x"])?,
        num(&tex["m_Scale"]["y"])?,
        num(&tex["m_Offset"]["x"])?,
        num(&tex["m_Offset"]["y"])?,
    ];
    let camera = chain(
        nodes,
        &player["source_target_ancestry_ids"]["camera_transform"],
    )?;
    let eye = camera.transform_point3(Vec3::ZERO);
    let forward = camera.transform_vector3(Vec3::Z).normalize();
    let rec = json!({"name":"Original authored local model arms","gpu_draw_range":[0,1],"gpu_vertex_range":[0,VERTICES],"renderer_id":"level3:4667","transform_id":player["typed_arm_and_camera_transforms"]["renderer_transform"],"mesh_id":m["source_mesh_id"],"camera_source_id":player["camera_source_id"],"material_id":mat["source_material_id"],"authored_camera_eye_unity":eye.to_array(),"authored_camera_target_unity":(eye+forward).to_array(),"source_bones":BONES,"max_bone_matrix_error":maxerr});
    let mesh = obj::Mesh {
        v: verts,
        i: ix,
        bounds: [lo, hi],
        pos: VERTICES,
        normal_count: VERTICES,
        tex_count: VERTICES,
        zero: 0,
        complete_uv: true,
        sections: vec![],
        groups: Default::default(),
        materials: Default::default(),
    };
    let draw = Draw {
        fx: MaterialFx::default(),
        range: 0..INDICES as u32,
        tex: Some(dir.join("textures/sharedassets1_assets_661.png")),
        tint,
        st,
        wh: Some([2048, 2048]),
        flat_source: true,
    };
    Ok(scene::Fixture {
        mesh,
        draws: vec![draw],
        records: vec![rec],
        source_scene: "sharedassets3.assets:965".into(),
        unique_meshes: 1,
        material_file_reads: 1,
        material_requests: 1,
    })
}
