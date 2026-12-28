use lre_original_dungeon::{entry::Factory, Experimentation};
use std::path::Path;
fn main() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = root.join("../assets");
    let file = assets.join("original-factory-dungen.json");
    let e = Experimentation::load(&file, &assets.join("original-spawn-serialized.json"))?;
    let f = Factory::load(&file)?;
    let seed = std::env::args()
        .nth(1)
        .map(|x| x.parse::<i32>().unwrap())
        .unwrap_or(42);
    let p = f.first_main_path(&e.first_floor(seed, true))?;
    let report = f.first_branch_proxy(&p)?;
    let bytes = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(root.join("private/procedural-first-branch.json"), bytes)
        .map_err(|e| e.to_string())?;
    let budget: usize = report
        .main_path_budgets
        .iter()
        .map(|b| b.branch_count)
        .sum();
    println!("seed {seed}: {} original main rooms; {budget} maximum local branch requests (not branches built), {} assignment draws; first choice {:?}",
       report.main_path_budgets.len(),report.assignment_draws-report.main_draws,
       report.first_branch.as_ref().and_then(|b|b.accepted.as_ref()).map(|x|(&x.prefab,&x.previous_door,&x.incoming_door)));
    Ok(())
}
