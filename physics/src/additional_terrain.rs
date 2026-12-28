//! Validated native Vow and Adamance ground; never silently accept a different moon payload.
use super::*;
use rapier3d::na::DMatrix;
use serde_json::Value;
pub(super) fn load(root:&Path,moon:OriginalMeshMoon)->Result<(SourceCollider,ColliderBuilder),CollisionError>{
 let fail=||CollisionError::new("unsupported or mismatched original moon terrain");
 let (scene,go,tr,data,rt,ct,n,sample,fingerprint)=match moon{
 OriginalMeshMoon::Vow=>("level6","level6:165","level6:3026","sharedassets6.assets:110","level6:9998","level6:9509",1025usize,"terrain/level6_9509.u16le",0xcc6e00264e420f91),
 OriginalMeshMoon::Adamance=>("level15","level15:941","level15:3059","sharedassets15.assets:57","level15:7548","level15:7266",513usize,"terrain/level15_7266.u16le",0x9dd4e8cf409db9a2),_=>return Err(fail())};
 let t:Value=serde_json::from_reader(bounded(&root.join("terrain/verified-native.json"),131072)?).map_err(|_|fail())?;
 let c=&t["collider_fields"];let pitch=1000.0/(n-1) as f64;
 if t["scene"]!=scene||t["source_go"]!=go||t["source_tr"]!=tr||t["data"]!=data||t["terrain"]!=rt||t["collider"]!=ct||t["raw_u16_le"]!=sample||t["resolution"]!=n||t["holes"]!=0||t["ground_layer"]!=8||t["denominator"]!=32766||t["scale"]["x"].as_f64()!=Some(pitch)||t["scale"]["z"].as_f64()!=Some(pitch)||t["scale"]["y"]!=600.0||c["m_GameObject"]["ref"]!=go||c["m_TerrainData"]["ref"]!=data||c["m_Enabled"]!=true {return Err(fail())}
 let bytes=n*n*2;let mut raw=Vec::with_capacity(bytes);
 bounded(&root.join(sample),bytes as u64)?.take(bytes as u64+1).read_to_end(&mut raw).map_err(|_|fail())?;
 if raw.len()!=bytes||raw.iter().fold(14695981039346656037u64,|s,b|(s^*b as u64).wrapping_mul(1099511628211))!=fingerprint{return Err(fail())}
 let h=DMatrix::<f32>::from_fn(n,n,|z,x|{let i=(z*n+x)*2;u16::from_le_bytes([raw[i],raw[i+1]]) as f32/32766.});
 let org:Vec3=serde_json::from_value(t["origin"].clone()).map_err(|_|fail())?;finite(org)?;
 let shape=ColliderBuilder::heightfield(h,Vector::new(1000.,600.,1000.)).translation(Vector::new(org[0]+500.,org[1],org[2]+500.));
 let row:SourceCollider=serde_json::from_value(serde_json::json!({"collider_id":ct,"game_object_id":go,"transform_id":tr,"name":t["source_header_name"],"type":"TerrainCollider","layer":8,"layer_name":"Room","hierarchy_active":true,"ancestry":t["ancestry"],"worldMatrixUnityRowMajor":t["unity_world"],"fields":{"m_Enabled":true,"m_IsTrigger":false,"m_ProvidesContacts":c["m_ProvidesContacts"],"m_LayerOverridePriority":c["m_LayerOverridePriority"],"m_IncludeLayers":c["m_IncludeLayers"],"m_ExcludeLayers":c["m_ExcludeLayers"],"m_Material":c["m_Material"]}})).map_err(|_|fail())?;
 Ok((row,shape))
}
