use lre_original_progress_save::{
    restore, restore_items, save, Defaults, Plan, Progress, SaveCase, Ship,
};
use serde::Deserialize;
use std::fs;
#[derive(Deserialize)]
struct Case {
    pub main: Progress,
    pub challenge: Progress,
    pub save: SaveCase,
    pub defaults: Defaults,
    pub ship: Ship,
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args()
        .nth(1)
        .ok_or("pass a synthetic test input JSON, never an original save")?;
    let v: Vec<Case> = serde_json::from_slice(&fs::read(file)?)?;
    let rows: Vec<_> = v
        .into_iter()
        .map(|c| -> Result<_, String> {
            let p: Plan = save(&c.main, &c.challenge, &c.save)?;
            let reload = restore(&p.main, &c.defaults)?;
            let items = restore_items(&p.main, &c.save.catalog, &c.ship)?;
            Ok(serde_json::json!({"plan":p,"reload":reload,"items":items}))
        })
        .collect::<Result<_, _>>()?;
    println!("{}", serde_json::to_string(&rows)?);
    Ok(())
}
