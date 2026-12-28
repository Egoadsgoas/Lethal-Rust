use lre_original_mission_session::{assets::Sources, replay::replay, Result};
use std::path::Path;
fn run() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let default = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let path = args.first().map(Path::new).unwrap_or(&default);
    let command = args
        .get(1)
        .map(|a| a.to_string_lossy())
        .unwrap_or("buy flashlight 2".into());
    if args.len() > 2 {
        return Err(
            "usage: lre-original-mission-session [local-assets-dir] ['buy flashlight 2']".into(),
        );
    }
    let s = Sources::load(path, 1)?;
    let experience = replay(s, &command)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&experience).map_err(|e| e.to_string())?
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
