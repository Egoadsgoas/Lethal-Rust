use lre_original_replication::{Assets, Delivery, Effect, Reject, State};
use serde::Deserialize;
use std::path::{Path, PathBuf};
type F<T> = Result<T, Box<dyn std::error::Error>>;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Oracle {
    proof: Proof,
    scenarios: usize,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Proof {
    terminal: String,
    start_of_round: String,
    level_order: Vec<String>,
    current_level: String,
    current_level_index: i32,
    starting_group_credits: i32,
    starting_dropship_count: i32,
    fingerprint: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Case {
    is_server: bool,
    initial: State,
    frames: Vec<Frame>,
}
#[derive(Deserialize)]
struct Frame {
    delivery: Delivery,
    after: State,
    effects: Vec<Effect>,
}
fn path(s: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(s)
}
fn inputs() -> F<(Assets, Oracle)> {
    let assets = Assets::load(
        &path("../assets/original-gameplay-serialized.json"),
        &path("../assets/original-spawn-serialized.json"),
    )?;
    let report = serde_json::from_slice(&std::fs::read(path("oracle/private/vectors.json"))?)?;
    Ok((assets, report))
}
#[test]
fn original_delivered_state_and_effect_order() -> F<()> {
    let (a, o) = inputs()?;
    assert_eq!(a.terminal, o.proof.terminal);
    assert_eq!(a.start_of_round, o.proof.start_of_round);
    assert_eq!(
        a.level_order
            .iter()
            .map(|x| x.asset.as_str())
            .collect::<Vec<_>>(),
        o.proof.level_order
    );
    assert_eq!(a.serialized_current_level, o.proof.current_level);
    assert_eq!(
        a.serialized_current_level_index,
        o.proof.current_level_index
    );
    assert_eq!(a.serialized_group_credits, o.proof.starting_group_credits);
    assert_eq!(a.serialized_dropship_count, o.proof.starting_dropship_count);
    assert_eq!(
        o.proof.fingerprint,
        "774EFCF54CF475373938643AC32D5529755F12C86F3FA29735E2F7D00C2309F7"
    );
    assert_eq!(o.scenarios, o.cases.len());
    let mut count = 0;
    let mut cover = [0; 4];
    let mut actual_routes = std::collections::BTreeSet::new();
    for (ix, c) in o.cases.into_iter().enumerate() {
        let mut state = c.initial;
        for (step, frame) in c.frames.into_iter().enumerate() {
            let d = frame.delivery;
            let family = match d {
                Delivery::InitialTerminal { .. } => 0,
                Delivery::Credits { .. } => 1,
                Delivery::PurchasedVehicle { .. } => 2,
                Delivery::ChangeLevel { level_index, .. } => {
                    actual_routes.insert(level_index);
                    3
                }
            };
            let effects = state
                .apply(&a, c.is_server, d.clone())
                .expect("trusted catalogue");
            assert_eq!(
                effects, frame.effects,
                "effects: case {ix} frame {step}: {d:?}"
            );
            assert_eq!(state, frame.after, "state: case {ix} frame {step}: {d:?}");
            count += 1;
            cover[family] += 1;
        }
    }
    assert_eq!(count, 12312);
    assert_eq!(actual_routes.len(), a.level_order.len());
    assert!(cover.into_iter().all(|n| n > 1000));
    println!(
        "{count} original deliveries; {cover:?}; all {} original level indices; 0 mismatches.",
        actual_routes.len()
    );
    Ok(())
}
#[test]
fn duplicate_direction_roles_and_sentinel_have_original_not_generic_semantics() -> F<()> {
    let (a, o) = inputs()?;
    let c = &o.cases[0];
    let h = &o.cases[1];
    assert!(!c.is_server);
    assert!(h.is_server);
    assert_eq!(c.frames[0].after.terminal.scanned_enemy_ids, [3, 7, 7]);
    assert_eq!(h.frames[0].after.terminal.scanned_enemy_ids, [3]);
    assert_eq!(c.frames[0].after.terminal.unlocked_story_logs, [5, 2]);
    assert_eq!(h.frames[0].after.terminal.unlocked_story_logs, [5]);
    assert!(
        c.frames[0].after.terminal.credit_cooldown,
        "initial sync does not unlock credit cooldown"
    );
    assert_eq!(c.frames[1].after.terminal.dropship_count, 2);
    assert_eq!(
        c.frames[1].after, c.frames[2].after,
        "late duplicate bootstrap must not replace the newer balance"
    );
    assert_eq!(
        c.frames[3].after.terminal.dropship_count, 2,
        "-1 leaves count unchanged"
    );
    assert_eq!(c.frames[4].after.level, a.level_order[5].asset);
    assert_eq!(a.level_order[5].scene, "Level10Adamance");
    assert_eq!(
        c.frames[4].effects,
        [Effect::ResetSoundType, Effect::StartTravelCoroutine]
    );
    assert_eq!(
        c.frames[5].effects,
        [
            Effect::ResetSoundType,
            Effect::StopTravelCoroutine,
            Effect::StartTravelCoroutine
        ]
    );
    assert_eq!(c.frames[5].after.terminal.credits, 26);
    assert_eq!(h.frames[5].after.terminal.credits, 30);
    assert_eq!(
        c.frames[6].after, c.frames[7].after,
        "same delivered vehicle event is state-idempotent"
    );
    assert!(c.frames[6].after.terminal.vehicle_in_dropship);
    let mut s = c.initial.clone();
    let result = s.apply(
        &a,
        false,
        Delivery::ChangeLevel {
            level_index: a.level_order.len() as i32,
            credits: 0,
        },
    );
    assert_eq!(result, Err(Reject::OutsideKnownLevelCatalogue));
    assert_eq!(
        s, c.initial,
        "invalid typed input is refused at Rust boundary, not a Unity parity claim"
    );
    Ok(())
}
