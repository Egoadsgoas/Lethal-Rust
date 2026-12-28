//! Probe original hull :1298 at 60 Hz in each real mesh moon; not an actual player round trip.
use lre_original_physics::{OriginalMeshMoon,ShipCollision,TriggerPolicy,departure::HangarDepartureMotion};
use std::{path::Path,collections::BTreeSet};
use serde_json::json;
fn main(){
 let a=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
 let ship=ShipCollision::load(a.join("ship-collision-fixture/manifest.json")).unwrap();
 let m=HangarDepartureMotion::load(&a).unwrap();let player=ship.original_player_capsule("level3:4687").unwrap();
 let mut results=vec![];
 for (label,moon) in [("assurance",OriginalMeshMoon::Assurance),("offense",OriginalMeshMoon::Offense)]{
  let w=ShipCollision::load_original_mesh_moon(a.join(format!("{label}-world-fixture/collision-manifest.json")),moon).unwrap();
  let f=w.filter_for_unity_layer(player.layer,TriggerPolicy::Exclude).unwrap();
  for (name,base) in [("actual-native-switch",[8.182443,1.4872766,-14.431206]),("authored-lever-release",[8.835285,1.4858,-14.576719]),("inside-aisle",[6.423394,1.492,-14.563448])]{
   let mut frames=0;let mut hits=0;let mut first=None;let mut last=None;let mut sources=BTreeSet::new();
   for i in 0..=(m.callback_s*60.0).ceil() as u32{
    let t=(i as f64/60.).min(m.callback_s);
    let s=m.sample("sharedassets3.assets:1298",t,None).unwrap();let b=s.boarded_transport().unwrap();
    let q=w.probe_carried_capsule(b.point(base),b.direction([0.,1.,0.]),player.dimensions,0.008,f).unwrap();
    if !q.penetrating.is_empty()||q.support.is_some(){first.get_or_insert(t);last=Some(t);hits+=1;sources.extend(q.penetrating);if let Some(s)=q.support{sources.insert(s.source);}}frames+=1;
   }
   results.push(json!({"moon":label,"sample":name,"capsule":base,"total_native_pose_samples":frames,"overlap_or_external_support_count":hits,"first_sec":first,"last_sec":last,"external_sources":sources}));
  }
 }
 println!("{}",serde_json::to_string_pretty(&json!({"clip":"sharedassets3.assets:1298","source_capsule":"level3:4687","scope":"Source trajectory, native collision shapes and local 60Hz probes; not an end-to-end takeoff or gameplay completion.","results":results})).unwrap());
}
