//! Read-only, seed-bound adapter for the offline validated factory. No scene transport or seed substitution.
use crate::{scene, obj::Mesh, Draw};
use glam::{Mat4, Quat, Vec3};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet}, fs, path::{Path,PathBuf,Component}};
type R<T>=Result<T,String>;
fn must(b:bool,m:&str)->R<()>{if b{Ok(())}else{Err(m.into())}}
fn read(p:&Path,n:u64)->R<Value>{let meta=fs::metadata(p).map_err(|e|format!("{}: {e}",p.display()))?;must(meta.len()<=n,"JSON limit exceeded")?;let b=fs::read(p).map_err(|e|e.to_string())?;serde_json::from_slice(b.strip_prefix(&[239,187,191]).unwrap_or(&b)).map_err(|e|format!("{}: {e}",p.display()))}
fn num(v:&Value)->R<f32>{v.as_f64().filter(|x|x.is_finite()&&x.abs()<1e7).map(|x|x as f32).ok_or("invalid finite scalar".into())}
fn v3(v:&Value)->R<Vec3>{must(v.as_array().is_some_and(|x|x.len()==3),"expected vec3")?; Ok(Vec3::new(num(&v[0])?,num(&v[1])?,num(&v[2])?))}
fn rotation(v:&Value)->R<Quat>{must(v.as_array().is_some_and(|x|x.len()==4),"expected quaternion")?;let q=Quat::from_xyzw(num(&v[0])?,num(&v[1])?,num(&v[2])?,num(&v[3])?);must((q.length_squared()-1.).abs()<0.0002,"invalid room rotation")?;Ok(q.normalize())}
fn index(v:&Value)->R<usize>{v.as_u64().and_then(|v|usize::try_from(v).ok()).ok_or("missing source index".into())}
fn empty()->Mesh{Mesh{v:vec![],i:vec![],bounds:[Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY)],pos:0,normal_count:0,tex_count:0,zero:0,complete_uv:true,sections:vec![],groups:Default::default(),materials:Default::default()}}
struct Template{f:scene::Fixture,m:Value}
pub(crate) struct Admitted{pub fixture:scene::Fixture,pub report:Value}
fn safe_file(root:&Path,rel:&str)->R<PathBuf>{let p=Path::new(rel);must(p.components().all(|c|matches!(c,Component::Normal(_))),"invalid relative source path")?;let out=root.join(p).canonicalize().map_err(|e|e.to_string())?;must(out.starts_with(root.join("assets").canonicalize().map_err(|e|e.to_string())?),"fixture escape")?;Ok(out)}
#[cfg(feature="factory-postgen")]
#[path="factory_prop_activity_qa.rs"] mod prop_activity;
#[cfg(feature="factory-postgen")]
#[path="factory_door_clone_qa.rs"] mod clone_qa;
pub(crate) fn admit(root:&Path,map_seed:i64)->R<Admitted>{
    #[cfg(feature="factory-postgen")] let props=if map_seed==139 && lre_original_ship_walk::factory_postgen_requested()?{Some(prop_activity::load(root)?)}else{None};
    let mut post_hidden=[0usize;2];
    must(map_seed==139,"no validated physical Factory layout for requested map seed")?;
    let receipt=read(&root.join("dungeon-port/private/verified-full-physical-seed139.json"),1<<20)?;
    must(receipt["schema"]==1&&receipt["mapSeed"]==139&&receipt["dungeonSeed"]==1293887254&&receipt["nativeShapes"]==3745&&receipt["perShapeRays"]==3745&&receipt["enabledMeshRendererInputs"]==6384,"unsupported/partial source layout")?;
    let rooms=receipt["roomInstances"].as_array().ok_or("no rooms")?;must(rooms.len()==71&&receipt["connections"].as_array().is_some_and(|x|x.len()==82)&&receipt["overlapConnections"].as_array().is_some_and(|x|x.len()==12),"incomplete Factory graph")?;
    let mirror=Mat4::from_scale(Vec3::new(-1.,1.,1.)); let mut seen=BTreeSet::new();let mut templates=BTreeMap::<String,Template>::new();
    let mut mesh=empty();let mut draws=vec![];let mut records=vec![];let mut shape_count=0;let mut raw_count=0;let mut excluded=[0usize;3];let mut verified_legacy=BTreeSet::<String>::new();
    let side=read(&root.join("assets/private-factory-fixtures/seed139-startroom-light-and-camera-layers.json"),4<<20)?;
    must(side["schema"]==1&&side["mapSeed"]==139&&side["camera"]=="level3:3645"&&side["mask"]==591075327,"invalid stock gameplay camera provenance")?;
    let mut old_layers=BTreeMap::new();for entry in side["renderers"].as_array().ok_or("no original legacy camera rows")?{
        let id=entry["rendererId"].as_str().ok_or("missing renderer id")?;
        let layer=entry["layer"].as_u64().filter(|n|*n<32).ok_or("invalid Unity layer")?;
        let vis=591075327u32 & (1u32<<layer)!=0;
        must(entry["includedInGameplayCullingMask"].as_bool()==Some(vis)&&entry["lodMemberships"].as_array().is_some_and(|x|x.is_empty())&&old_layers.insert(id,entry).is_none(),"ambiguous legacy camera layer or LOD")?;
    }
    must(old_layers.len()==23,"incomplete legacy camera coverage")?;
    let mut verified_copies=BTreeSet::<PathBuf>::new();let mut known_textures=BTreeMap::<String,PathBuf>::new();let mut room_stats=vec![];let mut unique=BTreeSet::new();let mut files=0;let mut requests=0;
    for room in rooms{
        let slot=index(&room["sourceSlot"])?; must(slot<71&&seen.insert(slot),"invalid or duplicate slot")?;let orig=&room["original"];let prefab=orig["prefab"].as_str().ok_or("missing prefab")?;
        let id=prefab.strip_prefix("sharedassets3.assets:").ok_or("unexpected asset namespace")?;must(!id.is_empty()&&id.len()<=10&&id.bytes().all(|b|b.is_ascii_digit()),"bad prefab id")?;
        let expected=match id{"8270"=>"assets/factory-first-tile-fixture/manifest.json".into(),"2840"=>"assets/factory-start-room-fixture/manifest.json".into(),"11635"=>"assets/factory-small-stair-tile-fixture/manifest.json".into(),n=>format!("assets/private-factory-fixtures/{n}/manifest.json")};
        must(room["sourceFixture"]==expected&&orig["sourceRoot"]=="level4:1681","mismatched source fixture or generation root")?;
        if !templates.contains_key(prefab){let p=safe_file(root,&expected)?;let m=read(&p,128<<20)?;let f=scene::load_fixture(&p,Path::new(""),true,false).map_err(|e|format!("{prefab}: {e}"))?;files+=f.material_file_reads;templates.insert(prefab.into(),Template{f,m});}
        let t=&templates[prefab];let inputs=t.m["instances"].as_array().ok_or("no renderers")?;must(inputs.len()==t.f.records.len()&&inputs.len()==index(&room["sourceRenderers"])?,"per-slot renderer count mismatch")?;
        must(orig["flow"]=="sharedassets3.assets:34472","unexpected flow")?;let pos=v3(&orig["worldPosition"])?;let q=rotation(&orig["localRotation"])?;let model=if id=="8270"{
          must(slot==0&&t.m["root"]=="level4:1681"&&pos.distance(v3(&t.m["first_tile_world_position_unity"])?)<0.0001&&q.dot(Quat::IDENTITY).abs()>0.99999,"source slot 0 placement already baked; mismatch")?;Mat4::IDENTITY
        }else{must(t.m["source_prefab_id"]==prefab,"tile source identity mismatch")?;mirror*Mat4::from_rotation_translation(q,pos)*mirror};
        let shape=index(&room["nativeShapes"])?;shape_count+=shape;raw_count+=inputs.len();let begin=records.len();
        for (src,rec) in inputs.iter().zip(&t.f.records){
            if src["visible_layer_in_source_gameplay_camera"].is_null(){
                let id=src["renderer_id"].as_str().ok_or("missing old Renderer")?;let e=old_layers.get(id).ok_or("no source layer evidence for renderer")?;
                must(e["prefab"]==prefab&&e["transformId"]==src["transform_id"]&&e["name"]==src["name"]&&e["enabled"]==true&&verified_legacy.insert(id.into()),"legacy renderer changed or duplicated")?;
                if e["activeInPrefabHierarchy"]==false{excluded[0]+=1;continue}
                if e["includedInGameplayCullingMask"]==false{excluded[1]+=1;continue}
            }
            if src["ancestry"].as_array().ok_or("missing ancestry")?.iter().any(|a|a["active"]==false){excluded[0]+=1;continue}
            if src["visible_layer_in_source_gameplay_camera"]==false{excluded[1]+=1;continue}
            if let Some(lod)=src["source_lod_group_and_index"].as_array(){must(lod.len()==2&&lod[1].as_u64().is_some(),"invalid LOD reference")?;if lod[1].as_u64()!=Some(0){excluded[2]+=1;continue}}
            #[cfg(feature="factory-postgen")]
            if let Some(p)=&props{
                use lre_original_dungeon::placement::prop_visibility::State;
                let owner=src["instance_id"].as_str().ok_or("missing original GO")?;
                match p.lookup(slot,prefab,owner)?{
                    State::Active=>(),State::Inactive=>{post_hidden[1]+=1;continue},State::Destroyed=>{post_hidden[0]+=1;continue}
                }
            }
            let start_v=index(&rec["gpu_vertex_range"][0])?;let end_v=index(&rec["gpu_vertex_range"][1])?;let v_offset=mesh.v.len();let draw0=draws.len();
            for mut v in t.f.mesh.v.get(start_v..end_v).ok_or("invalid source vertices")?.iter().copied(){let p=model.transform_point3(Vec3::from_array(v.pos));must(p.is_finite(),"nonfinite world vertex")?;mesh.bounds[0]=mesh.bounds[0].min(p);mesh.bounds[1]=mesh.bounds[1].max(p);v.pos=p.to_array();v.n=model.transform_vector3(Vec3::from_array(v.n)).normalize_or_zero().to_array();mesh.v.push(v)}
            let ranges=index(&rec["gpu_draw_range"][0])?..index(&rec["gpu_draw_range"][1])?;let dsub=t.f.draws.get(ranges).ok_or("invalid source material ranges")?;let meta=rec["submeshes"].as_array().ok_or("missing submeshes")?;must(meta.len()==dsub.len(),"submesh count mismatch")?;
            for (d,sub) in dsub.iter().zip(meta){let first=u32::try_from(mesh.i.len()).map_err(|_|"index overflow")?; for &i in t.f.mesh.i.get(d.range.start as usize..d.range.end as usize).ok_or("bad draw range")?{must((i as usize)>=start_v&&(i as usize)<end_v,"cross-mesh index")?;mesh.i.push(u32::try_from(v_offset+(i as usize-start_v)).map_err(|_|"vertex overflow")?)}
              let texture=if let Some(path)=&d.tex{let source=sub["material"]["texture_id"].as_str().ok_or("missing source texture identity")?;let canonical=known_textures.entry(source.into()).or_insert_with(||path.clone());if canonical!=path&&verified_copies.insert(path.clone()){must(fs::read(&*canonical).map_err(|e|e.to_string())?==fs::read(path).map_err(|e|e.to_string())?,"inconsistent duplicate source texture content")?;}Some(canonical.clone())}else{None};
              draws.push(Draw{fx:d.fx,range:first..u32::try_from(mesh.i.len()).map_err(|_|"index overflow")?,tex:texture,tint:d.tint,st:d.st,wh:d.wh,flat_source:d.flat_source});requests+=1;
            }
            unique.insert(src["mesh_id"].as_str().ok_or("missing mesh ID")?.to_owned());let mut r=rec.clone();r["source_slot"]=slot.into();r["prefab"]=prefab.into();r["gpu_vertex_range"]=json!([v_offset,mesh.v.len()]);r["gpu_draw_range"]=json!([draw0,draws.len()]); r["obj_world_matrix_column_major"]=json!((model*mat_cols(&rec["obj_world_matrix_column_major"])?).to_cols_array());records.push(r);
        }
        room_stats.push(json!({"slot":slot,"prefab":prefab,"camera_enabled_near_lod":records.len()-begin,"source_count":inputs.len(),"colliders":shape}));
    }
    must(verified_legacy.len()==23&&shape_count==3745&&raw_count==6384&&templates.len()==17&&records.len()+post_hidden.iter().sum::<usize>()+excluded.iter().sum::<usize>()==raw_count,"incomplete floor")?;
    #[cfg(feature="factory-postgen")] let clone_report=if props.is_some() { clone_qa::append(root,rooms,&mut mesh,&mut draws,&mut records,&mut unique,&mut known_textures,&mut files,&mut requests)? }else{Value::Null};
    #[cfg(not(feature="factory-postgen"))] let clone_report=Value::Null;
    mesh.pos=mesh.v.len();let receipt=json!({"qa_original_door_meshes":clone_report,"map_seed":map_seed,"dungeon_seed":1293887254,"rooms":rooms.len(),"room_mesh_templates":templates.len(),"matching_collider_inputs":shape_count,"qa_postgen_destroyed_omitted":post_hidden[0],"qa_postgen_inactive_omitted":post_hidden[1],"source_renderer_inputs":raw_count,"visible_near_lod":records.len(),"excluded_inactive":excluded[0],"excluded_camera_layers":excluded[1],"excluded_duplicate_or_far_lods":excluded[2],"older_fixture_missing_layer_metadata":0,"older_fixture_layers_independently_validated":verified_legacy.len(),"unique_source_meshes":unique.len(),"material_sections":draws.len(),"original_textures":known_textures.len(),"triangles":mesh.i.len()/3,"source_room_table":room_stats,"lighting":"diagnostic native material lighting; not original scene illumination, dynamic props or playable interiors"});
    Ok(Admitted{fixture:scene::Fixture{mesh,draws,records,source_scene:"Factory/map139".into(),unique_meshes:unique.len(),material_file_reads:files,material_requests:requests},report:receipt})
}
fn mat_cols(v:&Value)->R<Mat4>{let a=v.as_array().ok_or("matrix not array")?;must(a.len()==16,"matrix not 4x4")?;let mut f=[0.;16];for(i,x)in a.iter().enumerate(){f[i]=num(x)?;}Ok(Mat4::from_cols_array(&f))}
pub fn inspect(root:&Path,camera_receipt:&Path,out:&Path)->R<Value>{let a=admit(root,139)?;let c=read(camera_receipt,1<<20)?; must(c==read(&root.join("dungeon-port/private/seed139-inside-camera.json"),1<<20)?,"not the enabled local camera receipt")?;let floor=read(&root.join("dungeon-port/private/verified-full-physical-seed139.json"),1<<20)?;must(floor["roomInstances"][1]["original"]==c["sourceStartRoom"],"entry not from this admitted StartRoom")?;let (eye,dir)=source_eye(&c)?;let profile=root.join("renderer/private-output/source-camera-6903.json");let view=crate::camera::from_factory_pose(&profile,eye,dir)?;
    let gpu=crate::render(&a.fixture.mesh,&a.fixture.draws,out,960,540,0.,Some(&view),None)?;must(gpu["coverage_pixels"].as_u64().unwrap_or(0)>10000&&gpu["submitted_triangles"].as_u64().unwrap_or(0)>100&&gpu["unique_asset_texture_uploads"].as_u64().unwrap_or(0)>0,"no textured floor coverage")?;
    Ok(json!({"status":"pass","native_offscreen":true,"normal_entry":false,"pose_source":camera_receipt,"eye_unity":eye,"direction_unity":dir,"layout":a.report,"gpu":gpu,"scope":"Seed 139 only. Native GPU geometry from local authorized meshes, from authenticated entrance camera; not human playthrough or finished original HDRP."}))}
fn source_eye(c:&Value)->R<([f32;3],[f32;3])>{
    let ep=&c["endpoint"];let e=&ep["endpoint"];let support=&c["supportRay"];
    must(c["mapSeed"]==139&&c["schema"]==1&&c["dungeonSeed"]==1293887254&&e["component"]=="sharedassets1.assets:18289"&&e["collider"]=="sharedassets1.assets:15601"&&ep["spawner"]=="sharedassets3.assets:36045"&&ep["prefab"]=="sharedassets1.assets:5124"&&c["sourceStartRoomSlot"]==1&&c["supportOwnerSlot"]==1&&c["geometry"]["roomCount"]==71&&c["geometry"]["colliderCount"]==3745&&c["cameraSource"]=="level3:3645"&&c["cameraVerticalFovDegrees"]==66.0&&support["originalCollider"]=="sharedassets3.assets:29662","not a verified seed139 entry pose")?;
    let body=v3(&c["bodyOrigin"])?;let pos=v3(&e["targetPosition"])?;let floor=v3(&support["point"])?;let normal=v3(&support["normal"])?;
    let eye=v3(&c["cameraEyeWorld"])?;let yaw=num(&e["targetYawDeg"])?.to_radians();let rig=v3(&c["cameraEyeLocal"])?;let rot=Quat::from_rotation_y(yaw);let d=v3(&c["cameraForwardWorld"])?;let look=v3(&c["cameraLookWorld"])?;
    must(body.distance(pos)<0.0001&&(pos-floor).y>0.&& (pos-floor).y<0.25&&normal.y>0.999&&eye.distance(pos+rot*rig)<0.0002&&d.dot(rot*Vec3::Z)>0.9999&&(d.length()-1.).abs()<0.0001&&look.distance(eye+d)<0.0002,"inconsistent teleport/camera/support derivation")?;
    Ok((eye.to_array(),d.to_array()))}
#[cfg(feature="live-client")]
#[path="factory_surface_qa.rs"]
pub mod surface_qa;
#[cfg(test)]mod tests{use super::*;#[test]fn no_fallback_seed(){assert!(admit(Path::new("missing"),42).is_err());}#[test]fn not_old_entrance(){assert!(source_eye(&json!({"mapSeed":42})).is_err())}}
