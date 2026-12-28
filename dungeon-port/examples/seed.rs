use lre_original_dungeon::Experimentation;
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seed = std::env::args()
        .nth(1)
        .ok_or("Usage: seed <signed original game map seed>")?
        .parse::<i32>()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let a = Experimentation::load(
        &root.join("original-factory-dungen.json"),
        &root.join("original-spawn-serialized.json"),
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(
            &serde_json::json!({"sources":a.source_ids(),"plan":a.first_floor(seed,true),"scope":"pre-generation parameters, not generated geometry"})
        )?
    );
    Ok(())
}
