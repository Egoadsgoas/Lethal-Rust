use lre_original_dungeon::{
    entry::Factory,
    placement::{FactoryEcs, SourceTile},
    Experimentation,
};
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let selected = std::env::args()
        .nth(1)
        .map(|p| p.parse::<i32>())
        .transpose()?
        .unwrap_or(42);
    let lookup = root.join("original-factory-dungen.json");
    let original = Experimentation::load(&lookup, &root.join("original-spawn-serialized.json"))?
        .first_floor(selected, true);
    let plan = Factory::load(&lookup)?.first_main_path(&original)?;
    let source = SourceTile::load(
        &root.join("factory-first-tile-fixture/manifest.json"),
        &root.join("ship-collision-fixture/manifest.json"),
    )?;
    let mut world = FactoryEcs::default();
    let id = world.admit_first(&source, &plan)?;
    let mut hits = Vec::new();
    for &(owner, point, dir) in world.probe_rays() {
        let hit = world
            .raycast(point, dir, 0.2, u32::MAX, Some(owner))?
            .ok_or("source triangle produced no Rapier result")?;
        let player_mask = world.player_layers().ok_or("source mask absent")?;
        hits.push(serde_json::json!({"hit":hit,"playerMaskWouldHit":world.raycast(point,dir,0.2,player_mask,Some(owner))?.is_some()}));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(
            &serde_json::json!({"scope":"isolated Rust first Factory tile; no native Unity placement test, generated room, or entrance",
 "mapSeed":selected,"dungeonSeed":plan.dungeon_seed,"sourceManifest":source.source_manifest(),
 "tileEntity":id,"tile":world.tiles[&id],"colliders":world.collider_components.values().collect::<Vec<_>>(),
 "queries":hits,"originalPlayerMask":world.player_layers()})
        )?
    );
    Ok(())
}
