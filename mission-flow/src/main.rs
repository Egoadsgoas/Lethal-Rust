use lre_original_mission_flow::{
    assets::MissionAssets,
    dropship::{Launch, OpenCommand, Orders},
    landing::{LeverAnimation, StartCommand, StartInput},
};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 || args[0] != "--asset-smoke" {
        return Err("usage: lre-original-mission-flow --asset-smoke <local mission.json> <local SelectableLevel extract>".into());
    }
    // Select Experimentation explicitly. This is not loading the customer's save or assuming the
    // raw StartOfRound currentLevel prefab pointer is the active runtime destination.
    let a = MissionAssets::load(Path::new(&args[1]), Path::new(&args[2]), 0, false)?;
    let (mut ship, mut lever, mut drop) = (a.crew, a.lever, a.dropship);
    if lever.preview_animation(ship, false, 1, 0) != LeverAnimation::PullStart {
        return Err("original solo lever preview rejected".into());
    }
    let mut loaded = vec![0];
    let mut started = false;
    let route = lever.start_game(
        ship,
        StartInput {
            scene_count: 1,
            dungeon_generating: false,
            connected_other_players: 0,
            fully_loaded_players: 1,
            is_server: true,
        },
    );
    if route != StartCommand::BeginLocally {
        return Err("original solo start gate rejected fixture".into());
    }
    let request = ship
        .begin_landing(
            &mut lever,
            true,
            &mut started,
            &mut loaded,
            &a.selected_scene,
        )
        .ok_or("host begin rejected")?;
    if ship.landed || !ship.loading || !loaded.is_empty() {
        return Err("crew ship timing collapsed before real callback".into());
    }
    // Five already-paid catalogue entries as fixture input. No prices or platform code in this crate.
    let mut paid = vec![1, 5, 1, 6, 6];
    let mut vehicle = None;
    if drop
        .update(
            true,
            ship.landed,
            60.0,
            Orders {
                items: &mut paid,
                vehicle: &mut vehicle,
            },
        )
        .launch
        .is_some()
    {
        return Err("supply order incorrectly launched in crew orbit".into());
    }
    ship.opening_sequence_started();
    ship.opening_sequence_reaches_landed(&mut lever);
    if drop
        .update(
            true,
            ship.landed,
            20.0,
            Orders {
                items: &mut paid,
                vehicle: &mut vehicle,
            },
        )
        .launch
        .is_some()
    {
        return Err("order dispatched at exact threshold instead of strictly later".into());
    }
    let started_delivery = drop.update(
        true,
        ship.landed,
        1.0 / 60.0,
        Orders {
            items: &mut paid,
            vehicle: &mut vehicle,
        },
    );
    if started_delivery.launch != Some(Launch::Items) || !paid.is_empty() || drop.payload.len() != 5
    {
        return Err("wrong cargo transfer".into());
    }
    if drop.try_open(true) != OpenCommand::None {
        return Err("open accepted before source landing callback".into());
    }
    // The local animation adapter would call this exactly when it crosses the extracted event.
    // The smoke directly delivers the event; it does not play the clip or move an object.
    drop.landed_in_animation();
    let OpenCommand::SendOpened(items) = drop.try_open(true) else {
        return Err("failed to release order".into());
    };
    drop.apply_open_notice();
    if items.iter().map(|x| x.spawn_slot).collect::<Vec<_>>() != [0, 1, 2, 3, 0]
        || drop.try_open(true) != OpenCommand::None
    {
        return Err("wrong slot cycling or duplicate open".into());
    }
    if drop
        .update(
            true,
            ship.landed,
            30.0,
            Orders {
                items: &mut paid,
                vehicle: &mut vehicle,
            },
        )
        .leave_notice
    {
        return Err("departure emitted exactly at 30 seconds".into());
    }
    if !drop
        .update(
            true,
            ship.landed,
            1.0 / 60.0,
            Orders {
                items: &mut paid,
                vehicle: &mut vehicle,
            },
        )
        .leave_notice
        || drop.apply_leave_notice().notify_unclaimed
    {
        return Err("collection departure state missing".into());
    }
    println!(
        "Original components: crew {}, lever {}, dropship {}.",
        a.crew_id, a.lever_id, a.dropship_id
    );
    println!(
        "Serialized crew level index {}, raw pointer scene {}; explicitly selected {} for replay.",
        a.initial_level_id, a.initial_level_scene, request.requested_additive_scene
    );
    println!(
        "Hold {:.3} s from trigger; supply landing callback at {:.6} s, spawn references {:?}.",
        a.lever_hold_seconds, a.item_landed_callback_seconds, a.ordered_item_spawn_refs
    );
    println!("Five paid items transferred once; collected in slots 0,1,2,3,0; departure emitted strictly after 30 s.");
    println!(
        "Scope: numeric + event replay only, not actual loading, animation playback or network."
    );
    Ok(())
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
