use lre_original_mission_session::{
    assets::Sources,
    departure::{
        AboardAtElevatorFullyRunning, ActualOrbitSceneObservation, DepartureSource, Event,
        ReturnPhase,
    },
    replay::author_landing,
    MissionSession,
};
use lre_original_progress_save::{
    orbit::{Boundary, Commit, OrbitSlot},
    Defaults,
};
use lre_original_return_orbit_save::OrbitSources;
use std::path::{Path, PathBuf};
const ASSETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets");
struct QaSlot {
    root: PathBuf,
    name: String,
    armed: bool,
}
impl QaSlot {
    fn new() -> Self {
        let name = format!(
            "qa-return-{:x}-{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("progress-save")
            .join("native-slots");
        Self {
            root,
            name,
            armed: false,
        }
    }
    fn file(&self, ext: &str) -> PathBuf {
        self.root
            .join(format!("lre-progress-v1-orbit-{}.{ext}", self.name))
    }
}
impl Drop for QaSlot {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        for ext in ["json", "lock"] {
            let _ = std::fs::remove_file(self.file(ext));
        }
    }
}
#[test]
fn original_asset_route_to_real_sealed_checkpoint_preserves_economy_and_native_resume() {
    let assets = Path::new(ASSETS);
    let s = OrbitSources::load(assets).unwrap();
    let leave = DepartureSource::load(assets.join("original-crew-departure.json")).unwrap();
    let core = Sources::load(assets, 1).unwrap();
    let mut m = MissionSession::new(core.clone());
    for line in [
        "buy flashlight 2",
        "confirm",
        "route experimentation",
        "confirm",
    ] {
        m.submit_terminal(line).unwrap();
    }
    let arrival = author_landing(core.clone(), &mut m).unwrap();
    m.local_crew_touchdown().unwrap();
    let mut f = m.into_return_flight(leave.clone()).unwrap();
    let mut fs = QaSlot::new();
    assert!(!fs.file("json").exists() && !fs.file("lock").exists());
    fs.armed = true;
    let slot = OrbitSlot::slot(&fs.name).unwrap();
    let empty = slot.revision(&s.catalog).unwrap();
    assert_eq!(empty.number(), None);
    assert!(f.stable_checkpoint_evidence().is_err() && !fs.file("json").exists());

    assert!(!f.manual_hold(core.lever_hold_seconds(), true).unwrap());
    assert!(f.manual_hold(1. / 60., true).unwrap());
    f.manual_special_done(core.lever_animation_seconds())
        .unwrap();
    f.advance_live_clock(11.).unwrap();
    f.source_clip_cursor(
        leave.clip_ref(),
        leave.callback_seconds(),
        Some(AboardAtElevatorFullyRunning {
            alive_before_callback: true,
            source_is_in_elevator: true,
        }),
    )
    .unwrap();
    assert_eq!(
        f.advance_coroutine_wait(2.).unwrap(),
        Some(Event::RequestRealSceneUnload)
    );
    f.acknowledge_unload_dispatched(&arrival.destination, 1)
        .unwrap();
    f.observe_next_source_frame().unwrap();
    let o = ActualOrbitSceneObservation {
        source_scene_count: 1,
        fully_loaded_players: 1,
        connected_players: 1,
        dungeons_generating: false,
        route_or_credit_delivery_pending: false,
        host: true,
    };
    f.acknowledge_original_unloaded(&arrival.destination, o)
        .unwrap();
    f.end_of_game_delivered(1, 1).unwrap();
    for dt in [1., 0.75, 0.25] {
        f.advance_coroutine_wait(dt).unwrap();
    }
    f.acknowledge_end_of_round_cleanup(&arrival.destination)
        .unwrap();
    f.advance_coroutine_wait(8.).unwrap();
    f.acknowledge_actual_local_revive(1, 1).unwrap();
    f.advance_coroutine_wait(3.).unwrap();
    f.advance_coroutine_wait(1.7).unwrap();
    f.acknowledge_all_revived_host_gate(1, 1).unwrap();
    assert_eq!(f.phase(), ReturnPhase::AwaitingShipReadyDelivery);
    assert!(f.stable_checkpoint_evidence().is_err() && !fs.file("json").exists());
    f.acknowledge_ship_ready_after_revive(o).unwrap();
    let token = f.stable_checkpoint_evidence().unwrap();
    let plan = s.prepare(&token, &slot, &empty).unwrap();
    assert_eq!(plan.boundary, Boundary::ShipReadyAfterReviveAutosave);
    assert!(!fs.file("json").exists());
    assert_eq!(
        slot.commit(&s.catalog, &plan).unwrap(),
        Commit::Written { revision: 1 }
    );
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fs.file("json")).unwrap()).unwrap();
    assert_eq!(s.game_version(), 81);
    assert_eq!(v["keys"]["FileGameVers"], s.game_version());
    assert_eq!(
        v["keys"]["CurrentPlanetID"],
        arrival.destination.route_index
    );
    assert_eq!(v["keys"]["GroupCredits"], 30);
    assert_eq!(v["keys"]["ProfitQuota"], 130);
    assert_eq!(v["keys"]["DeadlineTime"], f.quota().time_left as i32);
    assert_eq!(v["keys"].as_object().unwrap().len(), 7);
    assert!(v["keys"]["orderedStoreSlots"].is_null());
    let gameplay = serde_json::from_slice(
        &std::fs::read(assets.join("original-gameplay-serialized.json")).unwrap(),
    )
    .unwrap();
    let defaults = Defaults::from_extracted(&gameplay, 123, 1).unwrap();
    let resume = slot
        .revision(&s.catalog)
        .unwrap()
        .read(&s.catalog, &defaults)
        .unwrap()
        .unwrap();
    assert_eq!(resume.route.asset, arrival.destination.level_asset_ref);
    assert_eq!(resume.credits, 30);
    assert_eq!(resume.deadline_s, f.quota().time_left as i32);
    assert_eq!(
        slot.commit(&s.catalog, &plan).unwrap(),
        Commit::AlreadyCommitted { revision: 1 }
    );
}
