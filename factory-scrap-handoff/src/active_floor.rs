//! Bind generated prop states to real Rust Factory ECS scrap components. Does not manufacture
//! Unity InstanceIDs or an authoritative first-call random checkpoint, NavMesh hit/pickup.
use super::{BoundGeometry, Entity, Marker, R};
use lre_original_dungeon::placement::prop_visibility::{FloorActivity, State};
pub struct ActiveScrap<'a> {
    pub owner: Entity,
    pub slot: usize,
    pub component: &'a str,
    pub source: &'a Marker,
}
impl ActiveScrap<'_> {
    /// The source copies the parent pose when present, otherwise the marker pose. These anchors do
    /// not call NavMesh and receive no verticalOffset. An actual item roll is still required.
    pub fn initial_marker(&self)->Marker{let mut m=self.source.clone();m.active=true;m}
    pub fn direct_anchor(&self) -> Option<[f32; 3]> {
        self.source
            .copy_position
            .then(|| self.source.parent_world.unwrap_or(self.source.world))
    }
}
impl BoundGeometry<'_> {
    pub fn generated_active<'a>(&'a self, mask: &FloorActivity) -> R<Vec<ActiveScrap<'a>>> {
        let mut result = vec![];
        for ((owner, component), bound) in &self.rows {
            if mask.at(self.world, *owner, &bound.game_object)? == State::Active {
                let slot = self
                    .world
                    .source_slot(*owner)
                    .ok_or("unbound active scrap room")?;
                result.push(ActiveScrap {
                    owner: *owner,
                    slot,
                    component: component.as_str(),
                    source: &bound.authored,
                });
            }
        }
        Ok(result)
    }
}
