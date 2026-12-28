use lre_original_movement::{assets::controllers, SprintFrame, SprintState, VerticalVelocity};
use std::path::Path;

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 || args[0] != "--asset-smoke" {
        return Err(
            "usage: lre-original-movement --asset-smoke <local original-player-serialized.json>"
                .into(),
        );
    }
    let players = controllers(Path::new(&args[1]))?;
    let player = players
        .iter()
        .find(|p| p.id == "level3:6900")
        .ok_or("missing audited player controller")?;
    let t = player.fields;
    let mut sprint = SprintState {
        meter: 1.0,
        exhausted: false,
    };
    let frame = SprintFrame {
        dt: 1. / 60.,
        sprint_time: t.sprint_time,
        carry_weight: t.carry_weight,
        sprinting: true,
        walking: true,
        movement_hindered: 0,
        drunkness: 0.,
        drunkness_curve_sample: 0.,
    };
    for _ in 0..330 {
        sprint.late_update(frame);
    }
    let mut jump = VerticalVelocity {
        capped: 0.0,
        uncapped: 0.0,
    };
    jump.apply_jump_impulse(t.jump_force);
    if (sprint.meter - 0.5).abs() > 1.0e-4 || jump.capped <= 0.0 || jump.capped != jump.uncapped {
        return Err("unexpected serialized controller replay".into());
    }
    println!(
        "{} original controllers, selected {}",
        players.len(),
        player.id
    );
    println!("move {:.3}; sprint {:.3} s; carry {:.3}; impulse {:.3}; slope speed {:.3}, intensity {:.3}",
        t.movement_speed,t.sprint_time,t.carry_weight,jump.capped,t.slope_modifier_speed,t.slope_intensity);
    println!("Simulated sprint meter at 330 x 1/60 s: {:.6}. Numerical replay only, no collision simulation.",sprint.meter);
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
