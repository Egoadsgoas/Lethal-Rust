use lre_original_mission_flow::dropship::Launch;
use lre_original_mission_session::{
    assets::Sources,
    replay::{author_landing, replay},
    HoldEvent, MissionSession, Phase, Result, SupplyPhase,
};
use serde_json::json;
use std::{
    path::Path,
    sync::{Arc, OnceLock},
};
fn sources() -> Result<Arc<Sources>> {
    static DATA: OnceLock<Result<Arc<Sources>>> = OnceLock::new();
    DATA.get_or_init(|| Sources::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets"), 1))
        .clone()
}
fn buy_route(m: &mut MissionSession, c: &str) -> Result<()> {
    for cmd in [c, "confirm", "route experimentation", "confirm"] {
        m.submit_terminal(cmd)?;
    }
    assert_eq!(m.phase(), Phase::RouteRequested);
    Ok(())
}
#[test]
fn original_terminal_flashlight_to_experimentation_collection() -> Result<()> {
    let a = sources()?;
    let r = replay(a.clone(), "buy flashlight 2")?;
    assert_eq!(r["orbit"]["serialized_level_id"], 1);
    assert_eq!(
        r["terminalCommands"][0]["event"],
        json!({"type":"quote","cost":30})
    );
    assert_eq!(
        r["terminalCommands"][1]["after"]["orderedStoreSlots"],
        json!([1, 1])
    );
    assert_eq!(
        r["terminalCommands"][3]["event"],
        json!({"type":"travelRequest","level":0,"credits":30})
    );
    assert_eq!(
        r["arrival"]["destination"]["level_asset_ref"],
        "sharedassets3.assets:34528"
    );
    assert_eq!(
        r["arrival"]["destination"]["unity_project_path"],
        "Assets/Scenes/Level1Experimentation.unity"
    );
    assert_eq!(r["arrival"]["destination"]["serialized_scene"], "level4");
    assert_eq!(r["clockBeforeCrewTouchdown"]["crewLanded"], false);
    assert_eq!(
        r["clockBeforeCrewTouchdown"]["globalTime"].as_f64(),
        Some(114.0)
    );
    assert_eq!(
        r["clockBeforeCrewTouchdown"]["deadline"].as_f64(),
        Some(3226.0)
    );
    assert_eq!(r["collection"].as_array().unwrap().len(), 2);
    assert_eq!(
        r["collection"][0],
        json!({
            "store_slot":1,"item_asset_ref":"sharedassets1.assets:17510","prefab_ref":"sharedassets1.assets:6302",
            "item_name":"Flashlight","metadata_item_id":6,"spawn_slot":0,"spawn_transform_ref":"level4:1738"
        })
    );
    assert_eq!(r["collection"][1]["spawn_transform_ref"], "level4:1405");
    assert_eq!(r["final"]["credits"], 30);
    assert_eq!(r["final"]["supplyPhase"], "Departed");
    assert_eq!(r["final"]["sceneLoadedInUnity"], false);
    assert_eq!(r, replay(a, "buy flashlight 2")?);
    Ok(())
}
#[test]
fn paid_walkies_cycle_four_original_slots() -> Result<()> {
    let r = replay(sources()?, "buy walkie 5")?;
    assert_eq!(
        r["terminalCommands"][0]["event"],
        json!({"type":"quote","cost":50})
    );
    assert_eq!(r["arrival"]["source_dropship_ref"], "level4:4982");
    let list = r["collection"].as_array().ok_or("no cargo")?;
    assert_eq!(list.len(), 5);
    for (i, key) in [
        "level4:1738",
        "level4:1405",
        "level4:1500",
        "level4:2121",
        "level4:1738",
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(list[i]["spawn_transform_ref"], key);
        assert_eq!(list[i]["spawn_slot"], i % 4);
        assert_eq!(list[i]["metadata_item_id"], 7);
        assert_eq!(list[i]["prefab_ref"], "sharedassets1.assets:6856");
    }
    assert_eq!(r["final"]["credits"], 10);
    Ok(())
}
#[test]
fn unsupported_route_and_wrong_callbacks_leave_retained_payment_and_phase_unchanged() -> Result<()>
{
    let s = sources()?;
    let mut m = MissionSession::new(s.clone());
    m.submit_terminal("buy flashlight 2")?;
    m.submit_terminal("confirm")?;
    m.submit_terminal("route adamance")?;
    let prior = m.local_status();
    assert!(m.submit_terminal("confirm").is_err());
    assert_eq!(m.local_status(), prior);
    m.submit_terminal("deny")?;
    m.submit_terminal("route experimentation")?;
    m.submit_terminal("confirm")?;
    let prior = m.local_status();
    assert!(m.local_route_ready(s.orbit()).is_err());
    assert!(m.local_crew_touchdown().is_err());
    assert!(m.advance_frame(100.).is_err());
    assert!(m.submit_terminal("buy walkie 2").is_err());
    assert_eq!(m.local_status(), prior);
    Ok(())
}
#[test]
fn actual_special_lever_wait_and_original_clip_callback_are_not_aliased_to_each_other() -> Result<()>
{
    let s = sources()?;
    let mut m = MissionSession::new(s.clone());
    buy_route(&mut m, "buy flashlight 2")?;
    let d = s.supported_destination().clone();
    m.local_route_ready(&d)?;
    assert!(m.hold_lever(1.0).is_err());
    m.advance_lever_cooldown(s.lever_enable_cooldown_seconds())?;
    m.advance_lever_cooldown(1.0 / 60.0)?;
    assert!(matches!(m.hold_lever(0.35)?, HoldEvent::Waiting { .. }));
    m.release_lever_hold()?;
    assert!(matches!(
        m.hold_lever(s.lever_hold_seconds())?,
        HoldEvent::Waiting { .. }
    ));
    assert!(matches!(
        m.hold_lever(0.016)?,
        HoldEvent::BeginSpecialAnimation { .. }
    ));
    assert!(m
        .local_lever_animation_done(s.lever_animation_seconds().next_down())
        .is_err());
    let req = m.local_lever_animation_done(s.lever_animation_seconds())?;
    assert!(!m.crew().landed);
    assert!(m.local_scene_ready(s.orbit()).is_err());
    m.local_scene_ready(&req.destination)?;
    assert!(m.advance_frame(0.016)?.clock.is_none());
    m.local_opening_started()?;
    m.local_timed_doors_enabled()?;
    m.local_crew_touchdown()?;
    assert!(m.advance_frame(20.0)?.supply.launch.is_none());
    assert_eq!(m.advance_frame(0.016)?.supply.launch, Some(Launch::Items));
    let clip = s.delivery();
    assert!(m.local_dropship_clip_time("bogus", clip.landed_at).is_err());
    assert!(!m.local_dropship_clip_time(&clip.animation_clip_ref, clip.landed_at.next_down())?);
    assert!(m.open_supply().is_err());
    assert!(m.local_dropship_clip_time(&clip.animation_clip_ref, clip.landed_at)?);
    assert_eq!(m.supply_phase(), SupplyPhase::WaitingCollection);
    Ok(())
}
#[test]
fn unclaimed_original_order_is_lost_without_another_charge_or_fake_collection() -> Result<()> {
    let s = sources()?;
    let mut m = MissionSession::new(s.clone());
    buy_route(&mut m, "buy flashlight 2")?;
    let _ = author_landing(s.clone(), &mut m)?;
    let _ = m.advance_frame(0.0)?;
    m.local_crew_touchdown()?;
    assert!(m.advance_frame(20.0)?.supply.launch.is_none());
    assert_eq!(m.advance_frame(0.016)?.supply.launch, Some(Launch::Items));
    let clip = s.delivery();
    assert!(m.local_dropship_clip_time(&clip.animation_clip_ref, clip.landed_at)?);
    assert!(!m.advance_frame(30.0)?.missed_paid_order);
    assert!(m.advance_frame(0.016)?.missed_paid_order);
    assert_eq!(m.supply_phase(), SupplyPhase::Departed);
    assert!(m.open_supply().is_err());
    assert!(m.collected().is_empty());
    assert_eq!(m.credits(), 30);
    Ok(())
}

#[test]
fn native_checkout_rejects_unimplemented_delivery_before_any_debit()->Result<()>{
    let mut m=MissionSession::new_native(sources()?);
    let supported=|p:&lre_original_mission_session::CollectionIntent|p.item_asset_ref=="sharedassets1.assets:17510";
    m.submit_terminal_checked("buy shovel",supported)?;
    let prior=m.local_status();
    let failure=m.submit_terminal_checked("confirm",supported).unwrap_err();
    assert!(failure.contains("physical delivery is not implemented"));
    assert_eq!(m.local_status(),prior);
    assert_eq!(m.credits(),60);
    assert!(m.paid_slots().is_empty());
    m.submit_terminal_checked("deny",supported)?;
    m.submit_terminal_checked("buy flashlight 2",supported)?;
    m.submit_terminal_checked("confirm",supported)?;
    assert_eq!(m.credits(),30);
    assert_eq!(m.paid_slots(),[1,1]);
    Ok(())
}
#[test]
fn bilingual_commands_use_identical_original_transaction()->Result<()>{
    let mut en=MissionSession::new(sources()?);
    let mut ru=MissionSession::new(sources()?);
    for (a,b) in [("buy flashlight 2","купить фонарик 2"),("confirm","да"),
        ("route experimentation","лететь эксперимент"),("confirm","подтвердить")]{
        let e=en.submit_terminal(a)?;
        let n=lre_original_integration::localized_terminal_input(b);
        let r=ru.submit_terminal(&n)?;
        assert_eq!(e["event"],r["event"]);
        assert_eq!(en.local_status(),ru.local_status());
    }
    Ok(())
}