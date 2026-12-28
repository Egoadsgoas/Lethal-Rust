use lre_original_dungeon::{entry::Factory, Experimentation};
use std::path::Path;
fn main() -> Result<(), String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = dir.join("../assets");
    let source = assets.join("original-factory-dungen.json");
    let factory = Factory::load(&source)?;
    let setup = Experimentation::load(&source, &assets.join("original-spawn-serialized.json"))?;
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--scan") {
        let start = args.get(1).map(|s| s.parse::<i32>().unwrap()).unwrap_or(0);
        let count = args
            .get(2)
            .map(|s| s.parse::<i32>().unwrap())
            .unwrap_or(1200);
        let mut totals = [0; 3];
        let mut shown = [0; 3];
        let mut errors = 0;
        for seed in start..start + count {
            let p = setup.first_floor(seed, true);
            if p.dungeon_type != 0 {
                continue;
            }
            let p = factory.first_main_path(&p)?;
            let info = match factory.replay_proxy_main_path(&p) {
                Ok(x) => x,
                Err(e) => {
                    errors += 1;
                    if errors <= 20 {
                        println!("unsupported {seed}: {e}");
                    }
                    continue;
                }
            };
            let cat = if info.rewinds.is_empty() {
                if info.placements.len() == p.slots.len() {
                    continue;
                }
                0
            } else if info.placements.len() == p.slots.len() {
                1
            } else {
                2
            };
            totals[cat] += 1;
            if shown[cat] < 12 {
                shown[cat] += 1;
                println!(
                    "category {cat}, seed {seed}, rooms {}/{}, rewinds {:?}, failed final slot {}",
                    info.placements.len(),
                    p.slots.len(),
                    info.rewinds
                        .iter()
                        .map(|r| r.failed_slot)
                        .collect::<Vec<_>>(),
                    info.steps.last().unwrap().slot
                );
            }
        }
        println!("scout categories early-fail, recovered, outer-retry: {totals:?}; unverified cases: {errors}");
        return Ok(());
    }
    let seed = args
        .first()
        .map(|s| s.parse::<i32>().unwrap())
        .unwrap_or(42);
    let p = factory.first_main_path(&setup.first_floor(seed, true))?;
    let info = factory.replay_proxy_main_path(&p)?;
    let out = dir.join("private/procedural-main-path.json");
    std::fs::write(
        out,
        serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    println!(
        "seed {seed}: {} proxy layouts, {} source draws, {} source-local rewinds, {}",
        info.placements.len(),
        info.consumed_draws,
        info.rewinds.len(),
        info.stop_reason
    );
    Ok(())
}
