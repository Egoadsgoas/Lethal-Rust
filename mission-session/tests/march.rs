use std::path::Path;
use lre_original_mission_session::{assets::Sources,replay::author_landing,MissionSession,Result};
#[test]fn march_uses_own_route_and_never_delivers_experimentation_cargo()->Result<()>{
 let src=Sources::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets"),1)?;
 let mut m=MissionSession::new(src.clone());m.submit_terminal("route march")?;m.submit_terminal("confirm")?;
 assert!(m.march_selected());assert!(!m.experimentation_selected());let r=author_landing(src.clone(),&mut m)?;
 assert!(r.source_dropship_ref.is_none());assert_eq!(r.destination.scene_name,"Level4March");m.local_crew_touchdown()?;
 let e=m.advance_frame(1.)?;assert!(e.clock.is_some());assert!(e.supply.launch.is_none());
 let mut q=MissionSession::new(src);for c in ["buy flashlight","confirm","route march"]{q.submit_terminal(c)?;}
 let before=q.paid_slots().to_vec();assert_eq!(before.len(),1);assert!(q.submit_terminal("confirm").is_err());assert_eq!(q.paid_slots(),before);
 Ok(())
}
