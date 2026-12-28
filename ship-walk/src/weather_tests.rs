use super::*;
fn local_root()->std::path::PathBuf{std::env::var_os("LRE_QA_FIXTURE_ROOT").map(Into::into).expect("explicit local fixture root required")}
#[test]#[ignore="requires explicit local weather/UI/physics data; not a public source-only test"]fn meteor_chance_and_quantized_clock_match_ten_thousand_dotnet_seeds()->R<()>{
 let src=Source::load(&local_root())?;let oracle:Value=serde_json::from_str(std::str::from_utf8(&crate::prepared_input::read_prepared(&local_root(),std::path::Path::new("ship-walk/weather-data/dotnet-meteor-oracle.json"),1048576)?).map_err(|e|e.to_string())?.trim_start_matches('\u{feff}')).map_err(|e|e.to_string())?;
 let starts=(oracle["from"].as_i64().unwrap()..oracle["toExclusive"].as_i64().unwrap()).filter_map(|s|src.meteor_start(s as i32).map(|t|vec![s,(t*100.).round() as i64])).collect::<Vec<_>>();
 assert_eq!(serde_json::to_value(starts.clone()).unwrap(),oracle["hits"]);assert_eq!(starts.len(),66);
 println!("WEATHER_METEOR_DOTNET 10000 seeds; {} rare events; first {:?}",starts.len(),starts.first());Ok(())
}
#[test]#[ignore="requires explicit local weather/UI/physics data; not a public source-only test"]fn exact_source_conductivity_and_first_day_weather_guard()->R<()>{
 let s=Source::load(&local_root())?;let items=s.doc["items"].as_object().unwrap();assert_eq!(items.len(),93);
 assert_eq!(items.values().filter(|v|v["conductive"]==true).count(),31);
 assert_eq!(s.conductive("sharedassets1.assets:17510"),Some(false));assert_eq!(s.conductive("sharedassets1.assets:17517"),Some(false));assert_eq!(s.conductive("sharedassets1.assets:17515"),Some(true));assert_eq!(s.conductive("sharedassets1.assets:17533"),Some(true));assert_eq!(s.conductive("unknown"),None);
 assert!(items.values().all(|v|!v["name"].as_str().unwrap().to_lowercase().contains("meteor")));
 for seed in -60..60{let m=s.planet_weathers(seed,3,1,0)?;assert_eq!(m.len(),13);assert_eq!(m.iter().find(|x|x.source=="sharedassets3.assets:34528").unwrap().kind,-1);}
 let scenes=["level4","level5","level6","level9","level12","level15"];let mut total=0;for scene in scenes{total+=s.nodes(scene)?.len();assert!(finite(s.entrance(scene)?));}
 assert_eq!(total,450);Ok(())
}
struct Flat;impl World for Flat{
 fn cast(&self,from:V3,to:V3,_mask:u32)->R<Option<GroundHit>>{
  if from[1]>0.&&to[1]<0.{let t=from[1]/(from[1]-to[1]);Ok(Some(GroundHit{world:vadd(from,mul(vsub(to,from),t))}))}else{Ok(None)}
 }
}
fn player(p:V3)->Player{Player{root:p,center:vadd(p,[0.,1.25,0.]),radius:0.4,height:2.5,zone:Zone::Outdoor,alive:true}}
#[test]#[ignore="requires explicit local weather/UI/physics data; not a public source-only test"]fn warning_follows_instance_and_excludes_indoor_and_unknown()->R<()>{
 let source=Source::load(&local_root())?;let mut s=Storm::begin(139,100.,1.)?;
 let actor=ConductiveActor{id:12,item:"sharedassets1.assets:17515",position:[50.,0.4,0.],zone:Zone::Outdoor,held:true};
 let other=ConductiveActor{id:2,item:"sharedassets1.assets:17517",position:[50.,0.4,0.],zone:Zone::Outdoor,held:false};
 let indoor=ConductiveActor{id:3,item:"sharedassets1.assets:17533",position:[50.,0.4,0.],zone:Zone::Factory,held:false};
 let p=player([50.,0.,0.]);for _ in 0..1800{let e=s.tick(&source,1./60.,100.,&Flat,&[],&[actor,other,indoor],p,false)?;assert!(e.is_empty())}assert!(s.target().is_none());
 for _ in 0..1200{let _=s.tick(&source,1./60.,100.,&Flat,&[],&[actor,other,indoor],p,true)?;if s.target().is_some(){break}}
 assert_eq!(s.target().unwrap().0,12);
 let mut moved=actor;moved.position=[70.,0.4,0.];let mut warn=None;let mut hit=None;
 for tick in 0..1500{for e in s.tick(&source,1./60.,100.,&Flat,&[],&[moved,other,indoor],p,true)?{match e{Event::Charge{actor:12,seconds_left,..}=>{assert!(seconds_left>0.&&seconds_left<10.);warn=Some((tick,seconds_left))},Event::Impact(i)=>{hit=Some((tick,i));},_=>{}}}if hit.is_some(){break}}
 let (tick,i)=hit.unwrap();let (at,t)=warn.unwrap();assert!((tick-at)as f32/60.>=t-0.1);assert_eq!(i.at,[70.,0.65,0.]);
 assert_eq!(blast_contact(&Flat,i,p)?,BlastContact::None);assert_eq!(blast_contact(&Flat,i,player([74.,0.,0.]))?,BlastContact::Damage(50));
 assert_eq!(blast_contact(&Flat,i,player([71.,0.,0.]))?,BlastContact::Death);
 for _ in 0..500{let _=s.tick(&source,1./60.,100.,&Flat,&[],&[moved],p,true)?;if s.target().is_some(){break}}
 moved.zone=Zone::Ship;assert!(s.tick(&source,1./60.,100.,&Flat,&[],&[moved],p,true)?.iter().any(|e|*e==Event::ClearCharge{actor:12}));assert!(s.target().is_none());
 Ok(())
}
#[test]#[ignore="requires explicit local weather/UI/physics data; not a public source-only test"]fn rare_meteor_schedule_reaches_real_fixture_impact_once()->R<()>{
 let source=Source::load(&local_root())?;let seed=(-5000..5000).find(|s|source.meteor_start(*s).is_some()).unwrap();
 let start=source.meteor_start(seed).unwrap();
 let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
 struct Actual(lre_original_physics::ShipCollision);
 impl World for Actual{
  fn cast(&self,from:V3,to:V3,mask:u32)->R<Option<GroundHit>>{
   use lre_original_physics::{CollisionFilter,TriggerPolicy};let d=vsub(to,from);let l=len(d);
   Ok(self.0.raycast(from,d,l,CollisionFilter{layer_mask:mask,triggers:TriggerPolicy::Exclude,..Default::default()}).map_err(|e|e.to_string())?.map(|h|GroundHit{world:h.world_point}))
  }
 }
 let w=Actual(lre_original_physics::ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json")).map_err(|e|e.to_string())?);
 let nodes=source.nodes("level4")?;let e=source.entrance("level4")?;let mut m=MeteorShower::day(&source,seed);
 // Deliberately isolated: actual authored node and entrance geometry, but no ordinary
 // landed session or visible meteor model is claimed. Native nav projection is unavailable.
 let mut impacts=vec![];let mut count=0;let ship=[0.,0.,0.];
 for step in 0..3600{let clock=(start-0.001+step as f32/1800.).min(0.99);
  for x in m.tick(&source,clock,1./60.,&w,&nodes,ship,e,true)?{match x{Event::MeteorStart{count:n}=>count=n,Event::Impact(i)=>{assert_eq!(i.hazard,Hazard::Meteor);assert!(!impacts.iter().any(|k:&Impact|k.id==i.id));impacts.push(i)},_=>{}}}
 }
 assert!(count>0);assert_eq!(impacts.len(),count);
 let i=impacts[0];assert!(i.damage_radius>=i.kill_radius);assert_eq!(i.nonlethal,40);assert_eq!(blast_contact(&w,i,player(i.at))?,BlastContact::Death);
 println!("WEATHER_REAL_TERRAIN_METEORS seed={seed} scheduled={count} impacts={} first={i:?}",impacts.len());Ok(())
}
