//! Import the original level9 TerrainCollider separately from its 756 scene shapes.
//! Unity terrain placement uses world origin + axis-aligned x/z (authoring TRS
//! rotates its parent, not its terrain grid). This was checked on 123 stock nodes.
use super::*;
use rapier3d::na::DMatrix;
use serde_json::Value;
pub(super) fn sphere(row: &SourceCollider)->Result<(ColliderBuilder,Representation),CollisionError>{
    let fail=||CollisionError::new("invalid original sphere");
    let r=row.fields.radius.filter(|r|r.is_finite() && *r>0.).ok_or_else(fail)?;
    let center=row.fields.center.ok_or_else(fail)?.vector();
    let b=linear(&row.unity_world);
    let scale=(0..3).map(|i|b.column(i).norm()).fold(0.0_f32,f32::max);
    if !scale.is_finite() || scale<=0. || !center.iter().all(|n|n.is_finite()){return Err(fail())}
    Ok((ColliderBuilder::ball(r*scale).translation(transform(&row.unity_world,center).coords),Representation::Sphere))
}
pub(super) fn native_terrain(root:&Path)->Result<(SourceCollider,ColliderBuilder),CollisionError>{
    let file=bounded(&root.join("terrain/manifest.json"),128*1024)?;
    let t:Value=serde_json::from_reader(file).map_err(|e|CollisionError::new(e.to_string()))?;
    let h=&t["heightfield"]; let adapter=&h["coordinate_probe"]["source_supported_adapter"];
    let cf=&t["native_collider_fields"];
    let s=&h["native_height_scale"]; let wx=s["x"].as_f64(); let wz=s["z"].as_f64();
    if t["source_id"]!="sharedassets9.assets:56" || t["source_native_collider_component"]!="level9:6759"
        || cf["m_TerrainData"]["ref"]!=t["source_id"] || cf["m_GameObject"]["ref"]!="level9:1992"
        || cf["m_Enabled"]!=true || t["source_game_object_layer"]!=8 || t["source_transform"]!="level9:3979"
        || h["height_u16_le_row_major"]["path"]!="terrain/heights.u16le"
        || h["resolution_x_z"]!=serde_json::json!([513,513]) || wx!=Some(1.85546875) || wz!=wx
        || s["y"]!=600.0 || adapter["placement"]!="world_origin_only" || adapter["order"]!="row_z_fast_x"
        || adapter["normalization"]!=32766 || h["source_hole_arrays"]["m_Holes"]!=0
        || h["source_hole_arrays"]["m_HolesLOD"]!=0 {
        return Err(CollisionError::new("unexpected March terrain source, scale, holes or layout"))
    }
    let bytes=513*513*2;
    let mut raw=Vec::with_capacity(bytes);
    bounded(&root.join("terrain/heights.u16le"),bytes as u64)?.take(bytes as u64+1).read_to_end(&mut raw).map_err(|e|CollisionError::new(e.to_string()))?;
    if raw.len()!=bytes || raw.iter().fold(14695981039346656037u64,|s,b|(s^*b as u64).wrapping_mul(1099511628211))!=0x19b564f82d97bbe0 {return Err(CollisionError::new("truncated or mismatched March terrain samples"));}
    let rows=DMatrix::<f32>::from_fn(513,513,|z,x|{let i=2*(z*513+x);u16::from_le_bytes([raw[i],raw[i+1]]) as f32/32766.0});
    let origin:Vec3=serde_json::from_value(t["world_origin_unity"].clone()).map_err(|e|CollisionError::new(e.to_string()))?;
    finite(origin)?;
    let span=512.*wx.unwrap() as f32;
    let shape=ColliderBuilder::heightfield(rows,Vector::new(span,600.0,span)).translation(Vector::new(origin[0]+span/2.,origin[1],origin[2]+span/2.));
    let row:SourceCollider=serde_json::from_value(serde_json::json!({
        "collider_id":t["source_native_collider_component"],"game_object_id":cf["m_GameObject"]["ref"],
        "transform_id":t["source_transform"],"name":t["source_header_name"],"type":"TerrainCollider",
        "layer":t["source_game_object_layer"],"layer_name":"Room","hierarchy_active":true,"ancestry":t["ancestry"],
        "worldMatrixUnityRowMajor":t["authored_world_matrix_unity"],"fields":{
            "m_Enabled":true,"m_IsTrigger":false,"m_ProvidesContacts":cf["m_ProvidesContacts"],"m_LayerOverridePriority":cf["m_LayerOverridePriority"],
            "m_IncludeLayers":cf["m_IncludeLayers"],"m_ExcludeLayers":cf["m_ExcludeLayers"],"m_Material":cf["m_Material"]
        }
    })).map_err(|e|CollisionError::new(e.to_string()))?;
    Ok((row,shape))
}
