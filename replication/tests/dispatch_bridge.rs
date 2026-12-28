use lre_original_integration::Game;
use lre_original_replication::{Assets, Delivery, Effect, State, Terminal};
use std::path::{Path, PathBuf};
type Fall<T> = Result<T, Box<dyn std::error::Error>>;
fn path(s: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(s)
}
#[test]
fn actual_order_and_route_link_rust_terminal_to_two_typed_receivers() -> Fall<()> {
    let path_a = path("../assets/original-gameplay-serialized.json");
    let assets = Assets::load(&path_a, &path("../assets/original-spawn-serialized.json"))?;
    let game = Game::load(&path_a)?;
    let mut authoritative = game.session(0);
    let original_level = assets.serialized_current_level.clone();
    let base = State {
        terminal: Terminal {
            synchronized: false,
            initial_credits: 0,
            credits: assets.serialized_group_credits,
            dropship_count: assets.serialized_dropship_count,
            warranty: false,
            vehicle_in_dropship: false,
            credit_cooldown: false,
            scanned_enemy_ids: vec![],
            unlocked_story_logs: vec![],
        },
        level: original_level.clone(),
        level_index: assets.serialized_current_level_index,
        time_of_day_level: original_level.clone(),
        round_level: original_level,
        travelling: false,
        travel_handle_exists: false,
    };
    let mut host = base.clone();
    let mut remote = base;
    let boot = Delivery::InitialTerminal {
        credits: authoritative.credits(),
        dropship_count: 0,
        warranty: false,
        scanned: None,
        logs: None,
    };
    host.apply(&assets, true, boot.clone()).unwrap();
    remote.apply(&assets, false, boot.clone()).unwrap();
    assert_eq!(remote.terminal.credits, 60);
    let quote = authoritative.dispatch("buy flashlight 2")?;
    assert_eq!(quote["event"]["cost"], 30);
    let commit = authoritative.dispatch("confirm")?;
    assert_eq!(commit["event"]["type"], "itemsQueued");
    let group = Delivery::Credits {
        credits: authoritative.credits(),
        dropship_count: i32::try_from(authoritative.ordered_count())?,
    };
    host.apply(&assets, true, group.clone()).unwrap();
    remote.apply(&assets, false, group).unwrap();
    remote.apply(&assets, false, boot).unwrap(); // Late, same first-time snapshot cannot overwrite the order.
    assert_eq!(host.terminal.credits, 30);
    assert_eq!(remote.terminal.credits, 30);
    assert_eq!(host.terminal.dropship_count, 2);
    assert_eq!(remote.terminal.dropship_count, 2);
    assert_eq!(
        authoritative.dispatch("route adamance")?["event"]["cost"],
        0
    );
    let result = authoritative.dispatch("confirm")?;
    assert_eq!(result["event"]["type"], "travelRequest");
    let level = i32::try_from(
        result["event"]["level"]
            .as_i64()
            .ok_or("missing original level index")?,
    )?;
    let credits = i32::try_from(
        result["event"]["credits"]
            .as_i64()
            .ok_or("missing original terminal balance")?,
    )?;
    let route = Delivery::ChangeLevel {
        level_index: level,
        credits,
    };
    assert_eq!(
        host.apply(&assets, true, route.clone()).unwrap(),
        [Effect::ResetSoundType, Effect::StartTravelCoroutine]
    );
    assert_eq!(
        remote.apply(&assets, false, route).unwrap(),
        [Effect::ResetSoundType, Effect::StartTravelCoroutine]
    );
    assert_eq!(remote.level, "sharedassets3.assets:34519");
    assert_eq!(remote.level, host.level);
    assert_eq!(host.terminal.credits, 30);
    assert_eq!(remote.terminal.credits, 30);
    assert!(host.travelling && remote.travelling);
    // Local typed event bridge intentionally ends here: no network or travel coroutine executed.
    Ok(())
}
