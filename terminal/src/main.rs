use lre_original_terminal::{Case, Catalogue};
use std::{env, fs};
mod display_cli;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.first().is_some_and(|x| x == "--display") {
        return display_cli::run(&args);
    }
    if args.len() != 2 {
        return Err("usage: lre-original-terminal <serialized-gameplay.json> <cases.json>".into());
    }
    if args[0] == "--edit" {
        let cases: Vec<lre_original_terminal::edit::EditCase> =
            serde_json::from_slice(&fs::read(&args[1])?)?;
        println!(
            "{}",
            serde_json::to_string(&cases.iter().map(|c| c.replay()).collect::<Vec<_>>())?
        );
        return Ok(());
    }
    let db = Catalogue::load(&serde_json::from_slice(&fs::read(&args[0])?)?)?;
    let cases: Vec<Case> = serde_json::from_slice(&fs::read(&args[1])?)?;
    println!(
        "{}",
        serde_json::to_string(&cases.iter().map(|c| db.parse(c)).collect::<Vec<_>>())?
    );
    Ok(())
}
