//! Source-authored marker counts on matched proxy graphs, not active-order scene observations.
use super::Catalog;
use lre_original_dungeon::entry::second::continuation::branches::{
    pass::check::MatchedProxyRooms,final_proxy::MatchedFinalProxies};
#[derive(Debug)]
pub struct RoomCount {
    pub slot:usize, pub prefab:String, pub authored:usize, pub authored_active_enabled:usize,
}
impl Catalog {
    fn proxy_counts<'a>(&self,rooms:impl Iterator<Item=(usize,&'a str)>)->Result<Vec<RoomCount>,String> {
        rooms.map(|(slot,id)|{
            let tile=self.0.get(id).ok_or_else(||format!("no original spawn-marker catalog for slot {slot} ({id})"))?;
            Ok(RoomCount{slot,prefab:id.to_owned(),authored:tile.markers.len(),
                authored_active_enabled:tile.markers.iter().filter(|a|a.enabled && a.active).count()})
        }).collect()
    }
    pub fn unpruned_proxy_census(&self,rooms:&MatchedProxyRooms)->Result<Vec<RoomCount>,String> {
        self.proxy_counts(rooms.iter())
    }
    /// Requires *both* managed reference stages. Removed room slots are never renumbered or reused.
    /// No item RNG, Unity ID, activation state, NavMesh sampling or spawn is inferred.
    pub fn final_proxy_census(&self,rooms:&MatchedFinalProxies)->Result<Vec<RoomCount>,String> {
        self.proxy_counts(rooms.iter())
    }
}
