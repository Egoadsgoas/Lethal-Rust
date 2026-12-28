//! Direct, read-only binding of authored RandomScrapSpawn to admitted original FactoryEcs rooms.
//! Scope: geometric provenance, NOT generation completion, global FindObjectsOfType order,
//! Unity InstanceID, interior navmesh, Object.Instantiate or physical GrabbableObject pickup.
use lre_original_dungeon::placement::{Entity, FactoryEcs};
use lre_original_scrap_port::Marker;
use serde::Deserialize;
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};

type R<T> = Result<T, String>;
#[derive(Deserialize)]
struct Doc { schema: u32, factory_tiles: Vec<Tile> }
#[derive(Deserialize)]
struct Tile { prefab: String, marker_count: usize, markers: Vec<Authored> }
#[derive(Deserialize)]
struct Authored {
    root: String, id: String, transform: String, game_object: String, group: Option<String>,
    enabled: bool, active: bool, range: f32, copy_position: bool, used: bool, parent: Option<String>,
    tile_relative_pos: [f64;3], parent_tile_relative_pos: Option<[f64;3]>,
}
pub struct Catalog(BTreeMap<String, Tile>);
fn pptr(s: &str) -> bool {
    s.rsplit_once(':').is_some_and(|(file, id)| !file.is_empty() && id.parse::<i64>().is_ok_and(|n| n!=0))
}
impl Catalog {
    pub fn load(path: &Path) -> R<Self> { Self::decode(&fs::read(path).map_err(|e|e.to_string())?) }
    pub fn decode(bytes: &[u8]) -> R<Self> {
        let doc = serde_json::from_slice::<Doc>(bytes).map_err(|e| e.to_string())?;
        if doc.schema != 1 || doc.factory_tiles.is_empty() {return Err("unknown or empty source catalog".into());}
        let mut tiles=BTreeMap::new();
        for t in doc.factory_tiles {
            if !pptr(&t.prefab) || t.marker_count != t.markers.len() {return Err("invalid marker prefab/count".into());}
            let mut ids=BTreeSet::new();
            for a in &t.markers {
                if a.root!=t.prefab || ![&a.id,&a.transform,&a.game_object].into_iter().all(|s|pptr(s))
                    || !ids.insert(&a.id) || a.group.as_deref().is_some_and(|s|!pptr(s))
                    || a.parent.as_deref().is_some_and(|s|!pptr(s))
                    || a.parent.is_some()!=a.parent_tile_relative_pos.is_some()
                    || !a.range.is_finite() || a.range<0. ||
                    !a.tile_relative_pos.iter().chain(a.parent_tile_relative_pos.iter().flatten()).all(|v|v.is_finite()) {
                    return Err(format!("invalid original marker {} on {}",a.id,t.prefab));
                }
            }
            if tiles.insert(t.prefab.clone(),t).is_some(){return Err("duplicate tile template".into());}
        }
        Ok(Self(tiles))
    }
}
/// Scoped to ONE admitted FactoryEcs / one generation. Entity IDs are NOT Unity InstanceIDs,
/// nor network or save IDs. Clone identity is (owner Entity, authored component PPtr).
pub struct BoundGeometry<'world> {
    world: &'world FactoryEcs,
    rows: BTreeMap<(Entity,String), BoundMarker>,
}
pub struct BoundMarker {
    pub owner: Entity, pub prefab: String, pub component: String, pub transform: String,
    pub game_object: String, pub parent: Option<String>, pub authored: Marker,
}
fn world(p:[f64;3],q:[f64;4],t:[f64;3])->R<[f32;3]> {
    let n=q.iter().map(|x|x*x).sum::<f64>().sqrt();
    if !n.is_finite() || (n-1.).abs()>1e-4 || !t.iter().all(|x|x.is_finite()) {
        return Err("unsupported admitted room pose".into());
    }
    let [x,y,z,w]=q.map(|v|v/n);
    let [a,b,c]=p;
    // v' = v + 2 w (u x v) + 2 u x (u x v).
    let [i,j,k]=[y*c-z*b,z*a-x*c,x*b-y*a];
    let out=[a+2.*(w*i+y*k-z*j)+t[0],b+2.*(w*j+z*i-x*k)+t[1],c+2.*(w*k+x*j-y*i)+t[2]].map(|v|v as f32);
    if out.iter().all(|x|x.is_finite()) {Ok(out)} else {Err("invalid marker world pose".into())}
}
impl<'world> BoundGeometry<'world> {
    /// Bind ONLY physically admitted tile instances, not proxy plans or diagnostic GPU batches.
    /// The FactoryEcs source admission verifies unit/identity parent rotation at level4:1681.
    pub fn bind(catalog:&Catalog, scene:&'world FactoryEcs)->R<Self>{
        let mut rows=BTreeMap::new();
        for (&owner,t) in &scene.tiles{
            if t.source_root!="level4:1681" || t.flow!="sharedassets3.assets:34472" {
                return Err("unsupported Factory coordinate frame".into());
            }
            let tile=catalog.0.get(&t.prefab).ok_or_else(||format!("unresolved Factory prefab {}",t.prefab))?;
            for a in &tile.markers{
                let map=|v|world(v,t.local_rotation,t.world_position);
                let key=(owner,a.id.clone());
                let bound=BoundMarker{owner,prefab:t.prefab.clone(),component:a.id.clone(),
                    transform:a.transform.clone(),game_object:a.game_object.clone(),parent:a.parent.clone(),
                    authored:Marker{id:format!("room{}/{}",owner.0,a.id), enabled:a.enabled,active:a.active,
                        group:a.group.clone(),range:a.range,copy_position:a.copy_position,used:a.used,
                        world:map(a.tile_relative_pos)?,parent_world:a.parent_tile_relative_pos.map(map).transpose()?}};
                if rows.insert(key,bound).is_some(){return Err("duplicate materialized marker instance".into());}
            }
        }
        Ok(Self{world:scene,rows})
    }
    pub fn mounted_rooms(&self)->usize {self.world.tiles.len()}
    pub fn marker_count(&self)->usize {self.rows.len()}
    pub fn resolve(&self, owner:Entity,component:&str)->R<&BoundMarker>{
        self.rows.get(&(owner,component.to_owned())).ok_or_else(||"marker absent from that admitted room instance".into())
    }
    /// Verify coverage of a static set of mounted rooms. A complete capture of a
    /// prefix does NOT establish floor completion, runtime activation or navigation.
    /// No sorting, fabricated IDs, RNG consumption or object creation.
    pub fn check_mounted_coverage(&self, events: &[Discovery<'_>]) -> R<usize> {
        let count = self.inspect_discovery(Some(events))?;
        // Unity's FindObjectsOfType<RandomScrapSpawn>() includes disabled components on active GameObjects.
        let expected = self.rows.values().filter(|m| m.authored.active).count();
        if count != expected {
            return Err(format!("incomplete mounted marker capture: {count} of {expected}"));
        }
        // inspect_discovery already established distinct keys, ownership and transforms.
        for event in events {
            let m = &self.resolve(event.owner, event.component)?.authored;
            if !m.active {
                return Err("capture contains a marker on an inactive mounted GameObject".into());
            }
        }
        Ok(count)
    }

    /// Cross-check an ORIGINAL runtime discovery log against this mounted geometry.
    /// The log may be a partial capture; no spawn-ready enumeration can be obtained from it.
    /// No sorting by depth/prefab, no fabricated Unity instance IDs, no RNG calls.
    pub fn inspect_discovery(&self, captured:Option<&[Discovery<'_>]>) -> R<usize> {
        let events=captured.ok_or("original active marker enumeration not observed")?;
        let mut prev=None;
        let mut seen=BTreeSet::new();
        for e in events {
            if e.instance_id==0 || prev.is_some_and(|p|e.instance_id<=p) {return Err("missing or nonascending captured InstanceID".into());}
            prev=Some(e.instance_id);
            let m=self.resolve(e.owner,e.component)?;
            if !seen.insert((e.owner,e.component)) {return Err("duplicate discovery of a room marker".into());}
            if e.transform!=m.transform || e.game_object!=m.game_object || !e.world.into_iter().zip(m.authored.world)
                .all(|(a,b)|a.is_finite() && (a-b).abs()<=0.0005) {
                return Err("capture does not match authored object/transform or placed marker position".into());
            }
        }
        Ok(events.len())
    }
}
pub struct Discovery<'a> {
    pub owner:Entity,pub component:&'a str,pub game_object:&'a str,pub transform:&'a str,
    pub instance_id:i32,pub world:[f32;3],
}

pub mod proxy_census;

pub mod captured_markers;

pub mod active_floor;
pub mod native_round;

#[cfg(feature="native-nav-approx")]
pub mod native_nav;
