use lre_original_interactions::{
    assets::DoorAssets,
    door::{Observer, ShipDoorState},
};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 || args[0] != "--asset-smoke" {
        return Err(
            "usage: lre-original-interactions --asset-smoke <local original-ship-door.json>".into(),
        );
    }
    let assets = DoorAssets::load(Path::new(&args[1]))?;
    let mut door = assets.create_state()?;
    let open = assets
        .animator
        .clips
        .iter()
        .find(|c| c.fields.name == "ShipDoorOpen")
        .ok_or("opening clip missing")?;
    let close = assets
        .animator
        .clips
        .iter()
        .find(|c| c.fields.name == "ShipDoorClose")
        .ok_or("closing clip missing")?;
    let (_, close_state) = close
        .door_changes_between(-1.0, close.fields.end)
        .next()
        .ok_or("close event missing")?;
    let (open_at, open_state) = open
        .door_changes_between(-1.0, open.fields.end)
        .next()
        .ok_or("open event missing")?;
    if !close_state || open_state {
        return Err("incorrect original open/close binding".into());
    }
    let base_buttons = door.buttons_enabled;
    let observer = Some(Observer {
        player_in_elevator: true,
        ..Observer::default()
    });
    // Phase is an explicit test fixture (landed, original close clip crossed), not synthetic evidence
    // of the game or terminal setting buttonsEnabled at a particular frame.
    door.set_buttons_enabled(true);
    let mut ship = ShipDoorState {
        landed: true,
        logically_closed: false,
    };
    let close_changes = close
        .apply_door_changes(-1.0, close.fields.end, &mut ship)
        .count();
    let drained = door.update(ship, observer, door.power_duration, true);
    if close_changes != 1 || !ship.logically_closed || door.power != 0.0 || drained.request_overheat
    {
        return Err("release should not happen on the same tick as depletion".into());
    }
    let host_request = door.update(ship, observer, 1.0 / 60.0, true);
    if !host_request.request_overheat
        || host_request.animator_closed != Some(false)
        || !ship.logically_closed
    {
        return Err("graphics request and logical flag must remain separate".into());
    }
    let mut remote = door;
    let remote_result = remote.apply_overheat_delivery(false);
    if remote_result.animator_closed != Some(false)
        || remote.trigger_interactable
        || !remote.overheated
    {
        return Err("remote overheat failed".into());
    }
    let open_changes = open.apply_door_changes(0.0, open_at, &mut ship).count();
    if open_changes != 1 || ship.logically_closed {
        return Err("original open clip did not open the logical door".into());
    }
    remote.update(ship, observer, door.power_duration * 0.22, false);
    if remote.power != 1.0 || remote.overheated || !remote.trigger_interactable {
        return Err("door did not recharge/unlock".into());
    }
    println!(
        "original door {}, trigger {}, animator {}",
        assets.id, assets.primary_trigger.id, assets.animator.id
    );
    println!("Hydraulic power duration {:.3} s, continuous recovery {:.3} s; serialized buttons initially {}",
        door.power_duration,door.power_duration*0.22,if base_buttons{"enabled"}else{"disabled"});
    println!("Source close/open callbacks are separate (open at {:.6} s); host request, delivered client overheat, and recharge passed.",open_at);
    println!("Scope: state and original event timestamps only, not a Unity animator or colliders.");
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
