use lre_original_progress_save::{
    orbit::{Boundary, Commit, Gate, Observed, OptionalOriginal, OrbitSlot, RouteCatalog},
    store::Store,
    Defaults,
};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
static SLOTS: AtomicU32 = AtomicU32::new(1);

struct Slot(String);
impl Slot {
    fn new() -> Self {
        Self(format!(
            "qa-{:x}-{:x}-{:x}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            SLOTS.fetch_add(1, Ordering::Relaxed)
        ))
    }
    fn dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("native-slots")
    }
    fn file(&self, ext: &str) -> std::path::PathBuf {
        Self::dir().join(format!("lre-progress-v1-orbit-{}.{ext}", self.0))
    }
    fn orbit(&self) -> OrbitSlot {
        OrbitSlot::slot(&self.0).unwrap()
    }
    fn create_scope(&self) {
        fs::create_dir_all(Self::dir()).unwrap();
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        for ext in ["json", "lock", "qa-original"] {
            let _ = fs::remove_file(self.file(ext));
        }
    }
}
fn local(rel: &str) -> Value {
    serde_json::from_slice(
        &fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(rel)).unwrap(),
    )
    .unwrap()
}
fn data() -> (RouteCatalog, Defaults) {
    let a = local("assets/original-gameplay-serialized.json");
    let r =
        RouteCatalog::from_extracted(&a, &local("assets/original-spawn-serialized.json")).unwrap();
    // Defaults produced by the audited original TimeOfDay source. The fallback
    // seed/index here are fixture-only and never written in the stable bridge.
    let d = Defaults::from_extracted(&a, 12345, 1).unwrap();
    (r, d)
}
fn observed(r: &RouteCatalog) -> Observed {
    let route = r.route(0).unwrap();
    Observed {
        gate: Gate {
            boundary: Boundary::HostDisconnectBeforeReset,
            host: true,
            challenge: false,
            in_ship_phase: true,
            ship_landed: false,
            travelling: false,
            loading_level: false,
            dungeon_generating: false,
            route_or_credit_delivery_pending: false,
        },
        game_version: 81,
        level_index: route.index,
        current_level_asset: route.asset.clone(),
        credits: 30,
        quota_fulfilled: 12,
        quotas_passed: 1,
        profit_quota: 130,
        deadline_s: 3198.75,
        optional: OptionalOriginal::default(),
    }
}
#[test]
fn original_terminal_purchase_credits_roundtrip_and_route_only_when_authoritatively_applied() {
    let (catalog, defaults) = data();
    assert_eq!(catalog.routes().len(), 13);
    assert_eq!(
        catalog.route(0).unwrap().asset,
        "sharedassets3.assets:34528"
    );
    assert_eq!(
        catalog.route(5).unwrap().asset,
        "sharedassets3.assets:34519"
    );
    let trace = local("integration/replay-report.json");
    let ok = &trace["replays"][0]["steps"][1];
    let route = &trace["replays"][0]["steps"][3];
    assert_eq!(ok["event"]["type"], "itemsQueued");
    assert_eq!(ok["after"]["orderedStoreSlots"], json!([1, 1]));
    assert_eq!(route["event"]["type"], "travelRequest");
    let mut o = observed(&catalog);
    o.credits = ok["after"]["credits"].as_i64().unwrap() as i32;
    o.profit_quota = ok["after"]["quota"].as_i64().unwrap() as i32;
    let fs = Slot::new();
    let store = fs.orbit();
    let empty = store.revision(&catalog).unwrap();
    assert_eq!(empty.number(), None);
    assert!(empty.read(&catalog, &defaults).unwrap().is_none());
    o.gate.route_or_credit_delivery_pending = route["after"]["creditRpcPending"].as_bool().unwrap();
    o.gate.travelling = true;
    assert!(store.prepare(&catalog, &empty, &o).is_err());
    assert!(!fs.file("json").exists());
    // Test-fixture delivery boundary, not a Unity RPC/arrival. The immutable
    // event record has the requested original destination and credit balance.
    let value = &route["source"]["verifiedDestination"];
    o.level_index = route["event"]["level"].as_i64().unwrap() as i32;
    o.current_level_asset = value["asset"].as_str().unwrap().into();
    o.gate.route_or_credit_delivery_pending = false;
    o.gate.travelling = false;
    let p = store.prepare(&catalog, &empty, &o).unwrap();
    assert_eq!(p.boundary, Boundary::HostDisconnectBeforeReset);
    assert_eq!(
        store.commit(&catalog, &p).unwrap(),
        Commit::Written { revision: 1 }
    );
    let good = std::fs::read(fs.file("json")).unwrap();
    assert_eq!(
        store.commit(&catalog, &p).unwrap(),
        Commit::AlreadyCommitted { revision: 1 }
    );
    assert_eq!(std::fs::read(fs.file("json")).unwrap(), good);
    let r = store.revision(&catalog).unwrap();
    let resumed = r.read(&catalog, &defaults).unwrap().unwrap();
    assert_eq!(resumed.route.index, 5);
    assert_eq!(resumed.route.scene, value["scene"].as_str().unwrap());
    assert_eq!(resumed.credits, 30);
    assert_eq!(
        (
            resumed.quota_fulfilled,
            resumed.quotas_passed,
            resumed.profit_quota
        ),
        (12, 1, 130)
    );
    assert_eq!(
        (resumed.deadline_s, resumed.days_left, resumed.hours_left),
        (3198, 2, 17)
    );
    assert_eq!(resumed.optional, OptionalOriginal::default());
    let enc: Value = serde_json::from_slice(&good).unwrap();
    assert_eq!(enc["keys"].as_object().unwrap().len(), 7);
    assert_eq!(enc["keys"]["CurrentPlanetID"], 5);
    assert_eq!(enc["keys"]["FileGameVers"], 81);
    assert!(!enc["keys"]
        .as_object()
        .unwrap()
        .contains_key("orderedStoreSlots"));
    let p = store.prepare(&catalog, &r, &o).unwrap();
    assert_eq!(
        store.commit(&catalog, &p).unwrap(),
        Commit::Unchanged { revision: 1 }
    );
    assert_eq!(std::fs::read(fs.file("json")).unwrap(), good);
}
#[test]
fn refuses_non_host_challenge_landed_leaving_loading_and_wrong_boundaries_before_writing() {
    let (catalog, _) = data();
    let g = Slot::new();
    let s = g.orbit();
    let rev = s.revision(&catalog).unwrap();
    for case in 0..11 {
        let mut o = observed(&catalog);
        o.gate.boundary = Boundary::ShipReadyAfterReviveAutosave;
        match case {
            0 => o.gate.host = false,
            1 => o.gate.challenge = true,
            2 => o.gate.in_ship_phase = false,
            3 => o.gate.ship_landed = true,
            4 => o.gate.travelling = true,
            5 => o.gate.loading_level = true,
            6 => o.gate.dungeon_generating = true,
            7 => o.gate.route_or_credit_delivery_pending = true,
            8 => o.current_level_asset = catalog.route(1).unwrap().asset.clone(),
            9 => o.level_index = -1,
            10 => o.deadline_s = f32::NAN,
            _ => unreachable!(),
        }
        assert!(s.prepare(&catalog, &rev, &o).is_err(), "{case}");
        assert!(!g.file("json").exists());
    }
    let report = local("mission-session/private-report.json");
    assert_eq!(report["final"]["phase"], "CrewLandedCallback");
    let mut o = observed(&catalog);
    o.gate.boundary = Boundary::ShipReadyAfterReviveAutosave;
    o.gate.ship_landed = report["final"]["crewLanded"].as_bool().unwrap();
    assert!(s.prepare(&catalog, &rev, &o).is_err());
    assert!(!g.file("json").exists());
}
#[test]
fn real_modes_preserve_observed_optional_fields_and_legacy_rules_on_stable_autosave() {
    let (catalog, d) = data();
    let g = Slot::new();
    let s = g.orbit();
    let mut o = observed(&catalog);
    o.gate.boundary = Boundary::ShipReadyAfterReviveAutosave;
    o.optional = OptionalOriginal {
        seed: Some(-778),
        shown_ad: Some(true),
        story_logs: Some(vec![0, 7]),
        enemy_scans: Some(vec![9]),
        warranty_ticket: Some(false),
    };
    let p = s
        .prepare(&catalog, &s.revision(&catalog).unwrap(), &o)
        .unwrap();
    assert_eq!(
        s.commit(&catalog, &p).unwrap(),
        Commit::Written { revision: 1 }
    );
    o.gate.boundary = Boundary::ShipReadyAfterFiringResetAutosave;
    o.game_version = 82;
    o.optional.story_logs = Some(vec![]);
    o.optional.enemy_scans = None;
    o.optional.seed = None;
    o.optional.shown_ad = None;
    o.optional.warranty_ticket = Some(true);
    o.deadline_s = -27.4;
    let p = s
        .prepare(&catalog, &s.revision(&catalog).unwrap(), &o)
        .unwrap();
    assert_eq!(
        s.commit(&catalog, &p).unwrap(),
        Commit::Written { revision: 2 }
    );
    let k = s
        .revision(&catalog)
        .unwrap()
        .read(&catalog, &d)
        .unwrap()
        .unwrap();
    assert_eq!(k.deadline_s, 0);
    assert_eq!(
        k.optional,
        OptionalOriginal {
            seed: Some(-778),
            shown_ad: Some(true),
            story_logs: Some(vec![0, 7]),
            enemy_scans: Some(vec![9]),
            warranty_ticket: Some(true)
        }
    );
    let f: Value = serde_json::from_slice(&fs::read(g.file("json")).unwrap()).unwrap();
    assert_eq!(f["keys"]["FileGameVers"], 81);
    assert_eq!(f["keys"].as_object().unwrap().len(), 12);
}
#[test]
fn strict_format_wrong_files_wrong_namespace_and_sealed_cas() {
    for name in [
        "",
        "../original",
        ".",
        "D:\\ExternalGameFixture",
        "C:\\actual",
        "x:stream",
        "slot.json",
        "space name",
        "A",
        "scope/slot",
        "scope\\slot",
        "_bad",
        "bad_",
    ] {
        assert!(OrbitSlot::slot(name).is_err(), "{name}");
    }
    assert!(Store::slot("OrBiT-protected").is_err());
    let (catalog, _) = data();
    let g = Slot::new();
    let s = g.orbit();
    let other = Slot::new().orbit();
    let e = s.revision(&catalog).unwrap();
    let mut o = observed(&catalog);
    let saved = s.prepare(&catalog, &e, &o).unwrap();
    assert!(other.prepare(&catalog, &e, &o).is_err());
    assert!(other.commit(&catalog, &saved).is_err());
    assert_eq!(
        s.commit(&catalog, &saved).unwrap(),
        Commit::Written { revision: 1 }
    );
    let base = s.revision(&catalog).unwrap();
    o.credits = 27;
    let stale = s.prepare(&catalog, &base, &o).unwrap();
    o.credits = 44;
    let win = s.prepare(&catalog, &base, &o).unwrap();
    assert_eq!(
        s.commit(&catalog, &win).unwrap(),
        Commit::Written { revision: 2 }
    );
    o.credits = 30;
    let back = s
        .prepare(&catalog, &s.revision(&catalog).unwrap(), &o)
        .unwrap();
    assert_eq!(
        s.commit(&catalog, &back).unwrap(),
        Commit::Written { revision: 3 }
    );
    assert_eq!(
        s.commit(&catalog, &stale).unwrap(),
        Commit::Conflict { current: Some(3) }
    );
    assert_eq!(
        s.commit(&catalog, &win).unwrap(),
        Commit::Conflict { current: Some(3) }
    );
    // Corruption is not treated as an absent slot or overwritten.
    let good = fs::read(g.file("json")).unwrap();
    let valid = serde_json::from_slice::<Value>(&good).unwrap();
    let variants: Vec<Vec<u8>> = vec![
        b"{}".to_vec(),
        br#"{"schema":1,"keys":{}}"#.to_vec(),
        br#"{"kind":"LRE.StableHostOrbit","#.to_vec(),
        serde_json::to_vec(&{
            let mut v = valid.clone();
            v["keys"]["GroupCredits"] = json!("30");
            v
        })
        .unwrap(),
        serde_json::to_vec(&{
            let mut v = valid.clone();
            v["keys"]["RandomSeed"] = Value::Null;
            v
        })
        .unwrap(),
        serde_json::to_vec(&{
            let mut v = valid.clone();
            v["keys"]["shipGrabbableItemIDs"] = json!([1]);
            v
        })
        .unwrap(),
        serde_json::to_vec(&{
            let mut v = valid.clone();
            v["route_asset"] = json!("sharedassets3.assets:34561");
            v
        })
        .unwrap(),
        String::from_utf8(good.clone())
            .unwrap()
            .replace(
                "\"GroupCredits\": 30",
                "\"GroupCredits\": 30,\"GroupCredits\": 40",
            )
            .into_bytes(),
    ];
    for bad in variants {
        fs::write(g.file("json"), &bad).unwrap();
        assert!(
            s.revision(&catalog).is_err(),
            "{:?}",
            String::from_utf8_lossy(&bad)
        );
        assert!(s.commit(&catalog, &back).is_err());
        assert_eq!(fs::read(g.file("json")).unwrap(), bad);
    }
}
#[test]
fn real_windows_atomic_failure_can_retry_without_mutating_previous_save() {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let (catalog, _) = data();
        let g = Slot::new();
        let s = g.orbit();
        let mut o = observed(&catalog);
        let first = s
            .prepare(&catalog, &s.revision(&catalog).unwrap(), &o)
            .unwrap();
        assert_eq!(
            s.commit(&catalog, &first).unwrap(),
            Commit::Written { revision: 1 }
        );
        let prev = fs::read(g.file("json")).unwrap();
        o.credits = 85;
        let new = s
            .prepare(&catalog, &s.revision(&catalog).unwrap(), &o)
            .unwrap();
        // Open the existing *test* file without FILE_SHARE_DELETE, forcing a real
        // sharing violation at MoveFileExW (no injected application-level error).
        let guard = fs::OpenOptions::new()
            .read(true)
            .share_mode(1 | 2)
            .open(g.file("json"))
            .unwrap();
        assert!(s.commit(&catalog, &new).is_err());
        assert_eq!(fs::read(g.file("json")).unwrap(), prev);
        assert!(fs::read_dir(Slot::dir()).unwrap().all(|e| {
            let e = e.unwrap().file_name().to_string_lossy().into_owned();
            !(e.starts_with(&format!(".lre-progress-v1-orbit-{}.", g.0)) && e.ends_with(".tmp"))
        }));
        drop(guard);
        assert_eq!(
            s.commit(&catalog, &new).unwrap(),
            Commit::Written { revision: 2 }
        );
        assert_eq!(
            s.commit(&catalog, &new).unwrap(),
            Commit::AlreadyCommitted { revision: 2 }
        );
    }
}
#[test]
fn file_alias_is_rejected_without_touching_unrelated_test_file() {
    let (catalog, _) = data();
    let g = Slot::new();
    g.create_scope();
    // The supposed unrelated file is a disposable fixture, never a user's save.
    let alias_target = g.file("qa-original");
    fs::write(&alias_target, b"unrelated throwaway fixture").unwrap();
    let s = g.orbit();
    let p = s
        .prepare(
            &catalog,
            &s.revision(&catalog).unwrap(),
            &observed(&catalog),
        )
        .unwrap();
    fs::hard_link(&alias_target, g.file("json")).unwrap();
    let err = s.revision(&catalog).unwrap_err();
    assert!(err.contains("hard link"), "{err}");
    assert!(s.commit(&catalog, &p).is_err());
    assert_eq!(
        fs::read(g.file("json")).unwrap(),
        b"unrelated throwaway fixture"
    );
    assert_eq!(
        fs::read(&alias_target).unwrap(),
        b"unrelated throwaway fixture"
    );
}

#[test]
fn payments_upgrade_legacy_slots_and_survive_following_ordinary_saves() {
    use lre_original_progress_save::settlement::{ReturnAdjustment, Settlement};
    let normal = ReturnAdjustment::Unchanged;
    let (catalog, defaults) = data();
    let g = Slot::new();
    let s = g.orbit();
    let mut o = observed(&catalog);
    let initial = s.revision(&catalog).unwrap();
    let basic = s.prepare(&catalog, &initial, &o).unwrap();
    assert_eq!(s.commit(&catalog, &basic).unwrap(), Commit::Written { revision: 1 });
    let base = s.revision(&catalog).unwrap();
    let old = fs::read(g.file("json")).unwrap();
    let sale = Settlement {
        visit: 7u64.try_into().unwrap(), sequence: 1u64.try_into().unwrap(),
        removed: vec![13u64.try_into().unwrap(), 17u64.try_into().unwrap()],
        raw_value: 20, rate_bits: 0.5f32.to_bits(), paid: 10,
        credits_before: o.credits, credits_after: o.credits + 10,
        quota_before: o.quota_fulfilled, quota_after: o.quota_fulfilled + 10,
        collected_before: 7, collected_after: 17,
    };
    o.credits = sale.credits_after;
    o.quota_fulfilled = sale.quota_after;
    assert!(s.prepare_settled(&catalog, &base, &o, &sale, normal).is_err());
    o.gate.boundary = Boundary::ShipReadyAfterReviveAutosave;
    for case in 0..6 {
        let mut bad = sale.clone();
        match case {
            0 => bad.removed.clear(),
            1 => bad.removed.push(bad.removed[0]),
            2 => bad.rate_bits = f32::NAN.to_bits(),
            3 => bad.quota_after += 1,
            4 => bad.credits_before = i32::MAX,
            _ => bad.collected_after += 1,
        }
        assert!(s.prepare_settled(&catalog, &base, &o, &bad, normal).is_err());
    }
    assert_eq!(fs::read(g.file("json")).unwrap(), old);
    let mut mismatch = o.clone();
    mismatch.credits -= 1;
    assert!(s.prepare_settled(&catalog, &base, &mismatch, &sale, normal).is_err());
    mismatch = o.clone();
    mismatch.quota_fulfilled += 1;
    assert!(s.prepare_settled(&catalog, &base, &mismatch, &sale, normal).is_err());
    let rollover = ReturnAdjustment::QuotaApplied { net_bonus: 15, new_target: 231, completed: 2 };
    assert!(s.prepare_settled(&catalog, &base, &o, &sale, rollover).is_err());
    let plan = s.prepare_settled(&catalog, &base, &o, &sale, normal).unwrap();
    assert_eq!(s.commit(&catalog, &plan).unwrap(), Commit::Written { revision: 2 });
    assert_eq!(s.commit(&catalog, &plan).unwrap(), Commit::AlreadyCommitted { revision: 2 });
    let committed = fs::read(g.file("json")).unwrap();
    for field in ["GroupCredits", "QuotaFulfilled"] {
        let mut bad: Value = serde_json::from_slice(&committed).unwrap();
        bad["keys"][field] = json!(1);
        let bytes = serde_json::to_vec(&bad).unwrap();
        fs::write(g.file("json"), &bytes).unwrap();
        assert!(s.revision(&catalog).is_err());
        assert!(s.commit(&catalog, &plan).is_err());
        assert_eq!(fs::read(g.file("json")).unwrap(), bytes);
    }
    fs::write(g.file("json"), committed).unwrap();
    let saved = s.revision(&catalog).unwrap();
    assert!(s.prepare_settled(&catalog, &saved, &o, &sale, normal).is_err());
    o.credits -= 1;
    let next = s.prepare(&catalog, &saved, &o).unwrap();
    assert_eq!(s.commit(&catalog, &next).unwrap(), Commit::Written { revision: 3 });
    assert_eq!(s.commit(&catalog, &plan).unwrap(), Commit::Conflict { current: Some(3) });
    let latest = s.revision(&catalog).unwrap();
    assert!(s.prepare_settled(&catalog, &latest, &o, &sale, normal).is_err());
    let restored = latest.read(&catalog, &defaults).unwrap().unwrap();
    assert_eq!(restored.credits, o.credits);
    assert_eq!(restored.settlements, [sale]);
    let valid: Value = serde_json::from_slice(&fs::read(g.file("json")).unwrap()).unwrap();
    assert_eq!(valid["schema"], 3);
    for case in 0..4 {
        let mut bad = valid.clone();
        match case {
            0 => bad["schema"] = json!(1),
            1 => bad["settlements"] = json!([]),
            2 => bad["settlements"][0]["removed"] = json!([13,13]),
            _ => { bad.as_object_mut().unwrap().remove("settlements"); },
        }
        let bytes = serde_json::to_vec(&bad).unwrap();
        fs::write(g.file("json"), &bytes).unwrap();
        assert!(s.revision(&catalog).is_err());
        assert!(s.commit(&catalog, &plan).is_err());
        assert_eq!(fs::read(g.file("json")).unwrap(), bytes);
    }
}

#[test]
fn cargo_schema_round_trip_limit_identity_and_atomic_conflicts() {
    use lre_original_progress_save::{orbit::{ShipCargo,ShipItem,SHIP_CARGO_LIMIT},settlement::{ReturnAdjustment,Settlement}};
    let (catalog,defaults)=data();let g=Slot::new();let s=g.orbit();let base=s.revision(&catalog).unwrap();
    let mut o=observed(&catalog);o.gate.boundary=Boundary::ShipReadyAfterReviveAutosave;
    let receipt=Settlement{visit:1u64.try_into().unwrap(),sequence:1u64.try_into().unwrap(),removed:vec![2u64.try_into().unwrap()],
        raw_value:80,rate_bits:0.5f32.to_bits(),paid:40,credits_before:o.credits,credits_after:o.credits+40,
        quota_before:o.quota_fulfilled,quota_after:o.quota_fulfilled+40,collected_before:0,collected_after:40};
    o.credits=receipt.credits_after;o.quota_fulfilled=receipt.quota_after;
    let plan=s.prepare_settled(&catalog,&base,&o,&receipt,ReturnAdjustment::Unchanged).unwrap();
    let light=ShipItem{id:1,source_item:"sharedassets1.assets:17510".into(),scrap_value:None,ship_position:[6.25,1.5,-8.25],ship_rotation:[0.,0.,0.,1.],battery_charge:Some(0.625)};
    let prop=ShipItem{id:3,source_item:"sharedassets1.assets:17515".into(),scrap_value:Some(80),ship_position:[2.,1.,-5.],ship_rotation:[0.,0.,0.,1.],battery_charge:None};
    let saved=ShipCargo{items:vec![light.clone(),prop.clone()],next_instance:4};
    for i in 0..7{
        let mut bad=saved.clone();match i{0=>bad.items[1].id=1,1=>bad.items[0].id=2,2=>bad.items[1].scrap_value=Some(81),3=>bad.items[0].source_item="injected".into(),4=>bad.items[0].battery_charge=Some(1.1),5=>bad.next_instance=3,_=>bad.items[0].ship_rotation=[0.;4]}
        assert!(plan.clone().with_ship_cargo(bad).is_err());
    }
    let many=|n:usize| ShipCargo{next_instance:n as u64+10,items:(0..n).map(|i|ShipItem{id:i as u64+4,..light.clone()}).collect()};
    assert!(plan.clone().with_ship_cargo(many(SHIP_CARGO_LIMIT)).is_ok());
    assert!(plan.clone().with_ship_cargo(many(SHIP_CARGO_LIMIT+1)).is_err());
    let paid=plan.with_ship_cargo(saved.clone()).unwrap();assert_eq!(s.commit(&catalog,&paid).unwrap(),Commit::Written{revision:1});
    assert_eq!(s.commit(&catalog,&paid).unwrap(),Commit::AlreadyCommitted{revision:1});
    let stable=s.revision(&catalog).unwrap();let restored=stable.read(&catalog,&defaults).unwrap().unwrap();
    assert_eq!(restored.cargo,Some(saved));let bytes=fs::read(g.file("json")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap()["schema"],4);
    o.credits+=1;let incomplete=s.prepare(&catalog,&stable,&o).unwrap();assert!(s.commit(&catalog,&incomplete).is_err());
    assert_eq!(fs::read(g.file("json")).unwrap(),bytes);
}

#[test]
fn ordinary_stable_orbit_saves_cargo_and_revisions_without_minting_economy() {
    use lre_original_progress_save::orbit::{ShipCargo,ShipItem};
    let (catalog,defaults)=data();let g=Slot::new();let s=g.orbit();let base=s.revision(&catalog).unwrap();
    let mut o=observed(&catalog);o.gate.boundary=Boundary::ShipReadyAfterReviveAutosave;
    let cargo=ShipCargo{next_instance:2,items:vec![ShipItem{id:1,source_item:"sharedassets1.assets:17517".into(),scrap_value:None,
        ship_position:[3.,1.,-6.],ship_rotation:[0.,0.,0.,1.],battery_charge:Some(0.75)}]};
    let first=s.prepare(&catalog,&base,&o).unwrap().with_ship_cargo(cargo.clone()).unwrap();assert_eq!(s.commit(&catalog,&first).unwrap(),Commit::Written{revision:1});
    let rev=s.revision(&catalog).unwrap();let restored=rev.read(&catalog,&defaults).unwrap().unwrap();
    assert!(restored.settlements.is_empty());assert_eq!(restored.credits,o.credits);assert_eq!(restored.cargo,Some(cargo.clone()));
    let same=s.prepare(&catalog,&rev,&o).unwrap().with_ship_cargo(cargo.clone()).unwrap();assert_eq!(s.commit(&catalog,&same).unwrap(),Commit::Unchanged{revision:1});
    let mut next=cargo.clone();next.items[0].battery_charge=Some(0.5);let changed=s.prepare(&catalog,&rev,&o).unwrap().with_ship_cargo(next.clone()).unwrap();
    assert_eq!(s.commit(&catalog,&changed).unwrap(),Commit::Written{revision:2});assert_eq!(s.commit(&catalog,&first).unwrap(),Commit::Conflict{current:Some(2)});
    let restored=s.revision(&catalog).unwrap().read(&catalog,&defaults).unwrap().unwrap();assert_eq!(restored.cargo,Some(next));assert_eq!(restored.credits,o.credits);
}
