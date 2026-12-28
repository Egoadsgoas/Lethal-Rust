//! Explicit native planning from a deterministic order selected by the native floor.
//! This is not a reconstruction of Unity FindObjectsOfType or the prior RNG checkpoint.
use super::{Context,Marker,PreparedRound,Source,SeededRandom,prepare_placements,R};
pub fn independent_native_plan(source:&Source,level_id:&str,map_seed:i32,markers:&[Marker])->R<PreparedRound>{
    let level=source.levels.iter().find(|l|l.id==level_id&&l.scrap_enabled).ok_or("no available source loot roster")?;
    let ctx=Context{dungeon_type:0,challenge:false,increased_scrap_spawn_rate_index:None,
        bound_amount_multiplier:source.multiplier.scrap_amount,bound_value_multiplier:source.multiplier.scrap_value};
    let mut rng=SeededRandom::new(map_seed.wrapping_add(5));
    prepare_placements(&mut rng,level,&source.items,ctx,markers)
}
