use super::*;
use crate::factory_floor::CertifiedFloor;
#[test]fn stock_actor_keeps_identity_in_real_room_and_shared_slots()->F<()>{
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();let floor=CertifiedFloor::from_source_override(root,139)?;let spec=Spec::load(root,&floor.geometry)?.ok_or("missing source actor")?;
 let mut r=Runtime::default();let mut host=crate::supply_delivery::LiveSupply::load(&root.join("assets"))?;
 let id=host.allocate_synced_prop()?;r.spawn(id,spec.clone())?;assert!(r.spawn(host.allocate_synced_prop()?,spec.clone()).is_err());
 let initial=r.inventory(false,|_|false);assert_eq!(initial.len(),1);assert!(!initial[0].was_touched&&!initial[0].scanner_known&&!initial[0].in_ship);
 assert!(r.mark_scanned(id));assert!(!r.mark_scanned(id));assert!(r.inventory(false,|_|false)[0].scanner_known&&!r.inventory(false,|_|false)[0].was_touched);
 let p=spec.docked.p;let rot=spec.docked.q;let mut capture=None;
 for rad in [1.4f32,2.,2.5] {for n in 0..36{
  let th=std::f32::consts::TAU*(n as f32)/36.;let f=[p[0]+rad*th.cos(),p[1]+0.5,p[2]+rad*th.sin()];
  let Some(floor_hit)=floor.geometry.raycast(f,crate::DOWN,5.,u32::MAX,None)? else{continue};
  if floor_hit.normal[1]<0.7{continue}let eye=crate::add(floor_hit.point,[0.,1.5,0.]);let d=crate::unit(crate::sub(p,eye))?;
  let solid=floor.geometry.raycast_with_triggers(eye,d,4.,u32::MAX,None,false)?.map(|h|h.distance_m);
  if let Some(h)=r.aimed(Side::Factory,eye,d,4.,solid){assert_eq!(h.0,id);assert!(r.aimed(Side::Factory,eye,d,4.,Some(h.2*0.5)).is_none());capture=Some((eye,floor_hit.point,floor_hit.original_collider,h.2));break}
 }if capture.is_some(){break}}
 let (eye,ft,owner,distance)=capture.ok_or("no visible physical interaction ray next to stock powered room")?;
 let inv=host.held_items_mut();let slot=inv.reserve_two_hand(id,true).unwrap();assert!(r.grab(id,slot));assert_eq!(inv.scroll(true),slot);assert_eq!(inv.utility(),slot);
 let mut sides=inv.factory_sides();sides[slot as usize]=Some(false);inv.apply_factory_sides(&sides[..4],sides[4]);assert_eq!(inv.slot_ids()[slot as usize],Some(id));
 let land=crate::add(ft,[0.,0.04+spec.drop.offset,0.]);assert!(r.drop_held(id,Side::Factory,Pose{p:eye,q:rot},land,13.));assert!(inv.release_two_hand(id));for _ in 0..300{r.tick(crate::DT);}
 assert!(r.factory_power_off&&r.radiation_warning);let f=r.frames(Side::Factory);assert_eq!(f.len(),1);assert_eq!(f[0].scrap_value,80);let ApparatusPose::World{position,..}=f[0].pose else{panic!()};assert_eq!(position,land);
 assert!(r.aimed(Side::Moon,eye,crate::DOWN,4.,None).is_none());assert_eq!(r.aimed(Side::Factory,eye,crate::DOWN,4.,None).unwrap().0,id);
 assert!(r.grab(id,inv.reserve_two_hand(id,true).unwrap()));r.detach();assert_eq!(r.frames(Side::Ship)[0].instance_id,id);assert_eq!(r.frames(Side::Ship)[0].pose,ApparatusPose::LocalItemHolder);
 let hold=r.inventory(true,|_|false);assert_eq!(hold.len(),1);assert!(hold[0].was_touched && hold[0].in_ship && hold[0].held_by_local);assert_eq!(hold[0].scrap_value,80);
 let v=std::num::NonZeroU64::new(id).unwrap();assert_eq!(r.bind_counter(id,2,[1.,2.,3.],[7.,8.,9.],0.),Some(80));assert!(inv.release_two_hand(id)); assert_eq!(r.counter_ids(2),vec![id]);
 assert!(!r.inventory(false,|_|true)[0].in_ship);assert!(r.remove_sold(3,&[v]).is_err());assert!(r.actor_exists(id));r.remove_sold(2,&[v])?;assert!(!r.actor_exists(id));assert!(!r.mark_scanned(id));assert!(r.remove_sold(2,&[v]).is_err());
 println!("actual slot19 source actor {id}, source hit {owner} at {ft:?}, grabbable ray {distance:.4}m, original value retained = 80");
 Ok(())
}