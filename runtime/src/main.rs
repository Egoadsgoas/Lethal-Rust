use lre_original_runtime::{
    assets::AssetInput,
    quota::{Clock, Quota},
};
use std::{path::Path, process::ExitCode};

fn main() -> ExitCode {
    if let Err(e) = go() {
        eprintln!("{e}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
fn go() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 || args[0] != "--asset-smoke" {
        return Err(
            "usage: lre-original-runtime --asset-smoke <local original-gameplay-serialized.json>"
                .into(),
        );
    }
    let input = AssetInput::load(Path::new(&args[1]))?;
    let settings = input.settings;
    let mut quota = Quota::new(settings);
    let initial = quota;
    let moon = input
        .levels
        .iter()
        .find(|p| p.id == 0)
        .ok_or("missing original level 0")?;
    let mut clock = Clock::default();
    clock.start_day(settings, moon.timing);
    let mut departure = None;
    for frame in 1..=1_000_000 {
        let tick = clock.tick(settings, moon.timing, &mut quota, 1.0 / 60.0, true, false);
        if tick.request_auto_departure {
            departure = Some(frame);
            break;
        }
    }
    let frame = departure.ok_or("original clock never sent automatic departure")?;
    clock.finish_day(settings, moon.timing, &mut quota, false);
    let company = input.levels.iter().filter(|p| !p.timing.has_time).count();
    println!(
        "Clock: {} x {} = {} units/day; global speed {:.6}",
        settings.hours_per_day,
        settings.hour_length,
        settings.day_length(),
        settings.global_speed
    );
    println!(
        "Initial company state: quota {}, credits {}, deadline {}, buying {:.1}%",
        initial.target,
        initial.credits,
        initial.days_left,
        initial.buying_rate * 100.0
    );
    println!(
        "Level {} {} ({}) clock: requested departure at frame {frame}; deadline after return {}",
        moon.id, moon.name, moon.scene, quota.days_left
    );
    println!(
        "{} SelectableLevel records ({} no time); {} original unweighted quota curve keys",
        input.levels.len(),
        company,
        input.curve.key_count()
    );
    println!("Scope: numerical gameplay slice, not a Unity scene or playable game.");
    Ok(())
}
