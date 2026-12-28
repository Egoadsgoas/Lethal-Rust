use std::{path::Path, fs};
use serde_json::{json, Value};
use lre_original_physics::{CollisionFilter,ShipCollision};
fn main(){
 let p=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
 let reference:Value=serde_json::from_slice(&fs::read(p.join("status/March-Tree-Terrain-Source.json")).unwrap()).unwrap();
 let world=ShipCollision::load_march(p.join("assets/march-world-fixture/collision-manifest.json")).unwrap();
 let filter=CollisionFilter{only_source:Some("level9:6759"),..Default::default()};
 let mut summary=Vec::new();let mut worst=0f32;let mut places=0usize;
 for r in reference["rows"].as_array().unwrap(){
    let pivot:[f32;3]=serde_json::from_value(r["pivot"].clone()).unwrap();
    let foot:[f32;3]=serde_json::from_value(r["closest_root_vertex"].clone()).unwrap();
    let orig_pivot=r["ground_at_pivot"].as_f64().unwrap()as f32;
    let orig_foot=foot[1]-r["lowest_terrain_clearance"].as_f64().unwrap()as f32;
    let mut ys=Vec::new();
    for(pt,pred) in [(pivot,orig_pivot),(foot,orig_foot)]{
        let hit=world.raycast([pt[0],250.,pt[2]],[0.,-1.,0.],1000.,filter).unwrap().unwrap();
        let y=hit.world_point[1];let err=(y-pred).abs();worst=worst.max(err);places+=1;
        ys.push(json!({"original_terrain_y":pred,"native_Rapier_y":y,"abs_error_m":err,"clearance_m":pt[1]-y}));
    }
    summary.push(json!({"tree":r["renderer"],"name":r["name"],"probes_pivot_and_root":ys}));
 }
 assert_eq!(places,194);
 let report=json!({"samples":places,"trees":summary.len(),"maximum_abs_height_error_m":worst,"checks":summary});
 fs::write(p.join("status/March-Tree-Rapier-Probe.json"),serde_json::to_string_pretty(&report).unwrap()).unwrap();
 println!("Tree ground queries: {}, max_height_error_m {:.7}, nearest {:?}",places,worst,summary.first().unwrap());
 assert!(worst<0.005,"Native terrain vs authored triangles differs");
}