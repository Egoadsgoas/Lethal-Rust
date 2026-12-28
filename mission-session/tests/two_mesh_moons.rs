use lre_original_mission_session::{Result,assets::Sources};
use std::path::Path;
#[test]fn additional_routes_have_their_own_typed_scene_and_assets()->Result<()>{
 let s=Sources::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets"),1)?;
 let ds:Vec<_>=s.additional_mesh_destinations().map(|d|(d.route_index,d.planet_name.as_str(),d.serialized_scene.as_str(),d.level_asset_ref.as_str())).collect();
 assert_eq!(ds,vec![(1,"220 Assurance","level5","sharedassets3.assets:34521"),(2,"56 Vow","level6","sharedassets3.assets:34563"),(5,"20 Adamance","level15","sharedassets3.assets:34519"),(8,"21 Offense","level12","sharedassets3.assets:34537")]);Ok(())
}
#[test]fn original_orbit_and_new_target_are_not_the_same_event()->Result<()>{
 use lre_original_mission_session::{MissionSession,HoldEvent,replay::author_landing};
 let source=Sources::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets"),1)?;
 let mut a=MissionSession::new(source.clone());assert!(a.selected_destination().is_none());a.submit_terminal("moons")?;
 a.advance_lever_cooldown(source.lever_enable_cooldown_seconds())?;a.advance_lever_cooldown(1./60.)?;
 assert!(a.mission_lever_can_hold());assert!(matches!(a.hold_lever(source.lever_hold_seconds())?,HoldEvent::Waiting{..}));assert!(a.selected_destination().is_none());
 assert!(matches!(a.hold_lever(1./60.)?,HoldEvent::BeginSpecialAnimation{..}));assert!(a.mesh_moon_selected());
 let arrival=a.local_lever_animation_done(a.lever_animation_wait())?;assert_eq!(arrival.destination.serialized_scene,"level5");assert!(arrival.source_dropship_ref.is_none());
 let mut o=MissionSession::new(source.clone());o.submit_terminal("route offense")?;o.submit_terminal("confirm")?;
 assert!(o.mesh_moon_selected());let of=author_landing(source.clone(),&mut o)?;assert_eq!(of.destination.serialized_scene,"level12");assert!(of.source_dropship_ref.is_none());
 let mut paid=MissionSession::new(source.clone());for cmd in ["buy flashlight","confirm","route offense"]{paid.submit_terminal(cmd)?;}
 assert!(paid.submit_terminal("confirm").is_err());assert_eq!(paid.paid_slots().len(),1);assert!(!paid.mission_lever_can_hold());
 Ok(())
}