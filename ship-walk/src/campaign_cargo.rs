//! Save only physically boarded props in the authored, axis-aligned ShipBoundsTrigger.
//! All supported actors use the level3 landed coordinate basis; world flight poses
//! are a transport/view transform, not a second serialized set of identities.
use super::{check,source::json_file,Path,ShipCollision,F};
pub(crate) use lre_original_gordion_return::native_paid_slot::{ShipCargo,ShipItem,SHIP_CARGO_LIMIT};
pub(crate) struct ShipFrame{origin:[f64;3],bounds:[[f32;3];2]}
impl ShipFrame{
 pub(crate) fn load(root:&Path)->F<Self>{
    let file=root.join("assets/original-crew-landing.json");
    let rig=json_file(&file)?;let hull=&rig["scene3_hull"];
    check(hull["transform_id"]=="level3:2750"&&rig["physical_hull_pose"]["landing_end_landed_constant_and_static_local_position_exact"]==true,"missing source ship frame")?;
    let origin:[f64;3]=serde_json::from_value(hull["world_position_unity"].clone())?;
    let matrix:[[f64;4];4]=serde_json::from_value(hull["world_matrix_unity"].clone())?;
    check(origin.iter().all(|n|n.is_finite())&&(0..3).all(|i|matrix[i][3]==origin[i]&&(0..3).all(|j|matrix[i][j]==if i==j {1.} else {0.}))&&matrix[3]==[0.,0.,0.,1.],"ship frame rotated/scaled relative to persisted cargo axes")?;
    let world=ShipCollision::load(root.join("assets/ship-collision-fixture/manifest.json"))?;
    let (source,_)=world.source("level3:4288").ok_or("source ShipBoundsTrigger unavailable")?;
    check(source.is_active()&&source.fields.trigger&&source.kind=="BoxCollider"&&source.transform_id=="level3:2592"&&(0..3).all(|i|source.unity_world[i][i]>0.&&(0..3).all(|j|i==j||source.unity_world[i][j].abs()<1e-8)),"ship trigger not an active axis-aligned source box")?;
    let bounds=world.world_bounds("level3:4288").ok_or("missing trigger bounds")?;
    check((0..3).all(|i|bounds[0][i].is_finite()&&bounds[1][i].is_finite()&&bounds[0][i]<bounds[1][i]),"invalid source trigger bounds")?;
    Ok(Self{origin,bounds})
 }
 pub(crate) fn contains(&self,p:[f64;3])->bool{(0..3).all(|i|p[i].is_finite()&&p[i]>=self.bounds[0][i] as f64&&p[i]<=self.bounds[1][i] as f64)}
 pub(crate) fn local(&self,p:[f64;3])->[f64;3]{std::array::from_fn(|i|p[i]-self.origin[i])}
 pub(crate) fn world(&self,local:[f64;3])->F<[f64;3]>{let p=std::array::from_fn(|i|self.origin[i]+local[i]);check(self.contains(p),"saved item outside actual ShipBoundsTrigger")?;Ok(p)}
}
#[cfg(test)]mod tests{
 use super::*;
 use crate::{supply_delivery::LiveSupply,apparatus_live::{Runtime,Side,ApparatusPose}};
 #[test]
 fn source_ship_cargo_rebuilds_real_actor_colliders_charge_and_excludes_invalid_transforms()->F<()> {
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let frame=ShipFrame::load(root)?;let mut s=LiveSupply::load(&root.join("assets"))?;
    // CPU fixture admission: GPU readiness is separately required by the actual menu client.
    s.set_pro_presentation(true);
    let positions=[[3.4,1.0,-15.4],[4.4,1.05,-15.4],[5.4,1.0,-15.4]];
    let ids=["sharedassets1.assets:17510","sharedassets1.assets:17517","sharedassets1.assets:17515"];
    for pos in positions{assert!(frame.contains(pos));assert_eq!(frame.world(frame.local(pos))?,pos);}
    let cargo=ShipCargo{next_instance:51,items:(0..3).map(|i|ShipItem{
        id:41+i as u64,source_item:ids[i].into(),scrap_value:(i==2).then_some(80),
        ship_position:frame.local(positions[i]),ship_rotation:[0.,0.,0.,1.],battery_charge:match i{0=>Some(0.625),1=>Some(0.125),_=>None}
    }).collect()};
    let restore=s.prepare_ship_restore(&frame,&cargo)?;
    let actor=Runtime::prepare_ship_restore(root,&frame,&cargo)?;
    s.apply_ship_restore(restore);
    let mut snap=s.snapshot_ship_cargo(&frame)?;actor.snapshot_ship_cargo(&frame,&mut snap.items)?;
    assert_eq!(snap.next_instance,51);assert_eq!(snap.items.len(),3);
    for (a,b) in snap.items.iter().zip(&cargo.items){assert_eq!(a.id,b.id);assert_eq!(a.source_item,b.source_item);assert_eq!(a.scrap_value,b.scrap_value);assert_eq!(a.battery_charge,b.battery_charge);for i in 0..3{assert!((a.ship_position[i]-b.ship_position[i]).abs()<0.000002)}}
    let actual=actor.frames(Side::Ship);assert_eq!(actual[0].instance_id,43);assert_eq!(actual[0].scrap_value,80);let ApparatusPose::World{position,..}=actual[0].pose else{panic!()};assert_eq!(position,positions[2].map(|v|v as f32));
    let idx=s.placements().iter().position(|p|p.instance_id==42).unwrap();let center=s.placements()[idx].collider_center.map(|x|x as f32);
    let ray=[center[0],center[1]+0.5,center[2]];
    assert_eq!(s.flashlight_hit(false,ray,[0.,-1.,0.],1.,None).unwrap(),idx);
    assert_eq!(s.grab_after_rays(idx)?,Some(50));assert_eq!(s.selected_charge(),Some(0.125));assert!(s.snapshot_ship_cargo(&frame).is_err());
    s.update_flashlight(0.5);assert!(s.activate_flashlight());s.update_flashlight(3.0);let charge=s.selected_charge().unwrap();assert!(charge<0.125&&charge>0.0);assert!(s.activate_flashlight());s.update_flashlight(0.25);
    assert_eq!(s.drop_at_floor([4.4,1.25,-15.4],[0.,0.,0.,1.],[4.4,0.5,-15.4],0.,false),Some(42));for _ in 0..240{s.update_flashlight(crate::DT)}
    assert_eq!(s.snapshot_ship_cargo(&frame)?.items.iter().find(|x|x.id==42).unwrap().battery_charge,Some(charge));
    assert_eq!(s.allocate_synced_prop()?,51);
    let mut invalid=cargo.clone();invalid.items[0].ship_position=[100.,0.,0.];let mut blank=LiveSupply::load(&root.join("assets"))?;blank.set_pro_presentation(true);assert!(blank.prepare_ship_restore(&frame,&invalid).is_err());assert!(blank.placements().is_empty());
    println!("SHIP CARGO source level3:4288; two native flashlight actors and actual apparatus restored. IDs 41,42,43; charge {:.6}; allocate 51 without collision",charge);
    Ok(())
 }
}
