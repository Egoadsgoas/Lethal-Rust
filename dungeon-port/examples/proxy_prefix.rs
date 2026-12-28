use lre_original_dungeon::{entry::Factory, Experimentation};
use std::path::Path;
fn main() -> Result<(), String> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = here.join("../assets");
    let file = assets.join("original-factory-dungen.json");
    let e = Experimentation::load(&file, &assets.join("original-spawn-serialized.json"))?;
    let factory = Factory::load(&file)?;
    let seed = std::env::args()
        .nth(1)
        .map(|x| x.parse::<i32>().map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or(42);
    let count = std::env::args()
        .nth(2)
        .map(|x| x.parse::<usize>().map_err(|e| e.to_string()))
        .transpose()?
        .unwrap_or(5);
    let p = factory.first_main_path(&e.first_floor(seed, true))?;
    let a = factory.plan_proxy_prefix(&p, count)?;
    let data = serde_json::to_string_pretty(&a).map_err(|e| e.to_string())?;
    std::fs::write(here.join("private/procedural-prefix.json"), data).map_err(|e| e.to_string())?;
    for p in &a.placements {
        println!(
            "slot {} {} within authored bounds, previous {:?} incoming {:?} local {:?} RNG {}",
            p.slot,
            p.prefab,
            p.previous_door,
            p.incoming_door,
            p.position_local_to_root,
            p.consumed_draws
        );
    }
    println!(
        "{}; no generated visuals, full retries or gameplay.",
        a.stop_reason
    );
    Ok(())
}
