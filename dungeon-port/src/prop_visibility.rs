//! Stock seed-139 post-generation object activity; not a claim of Unity NavMesh or graphics parity.
//! Bind every slot and prefab before use; an unknown object is an error, never implicitly active.
use super::{Entity, FactoryEcs, F};
use serde_json::Value as J;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Destroyed,
    Inactive,
    Active,
}
pub struct FloorActivity {
    rooms: BTreeMap<usize, (String, BTreeMap<String, State>)>,
    prop_controls: BTreeMap<usize, BTreeSet<String>>,
}
impl FloorActivity {
    pub fn from_source_replay(doc: &J, world: &FactoryEcs) -> F<Self> {
        if doc["schema"] != 1
            || doc["mapSeed"] != 139
            || doc["sourceTileCount"] != 71
            || doc["instantiatedDoorPrefabs"] != 227
            || world.certified_map_seed() != Some(139)
            || world.tiles.len() != 71
        {
            return Err("unsupported/partial authored floor".into());
        }
        let rows = doc["tileObjectStates"]
            .as_array()
            .ok_or("missing tile states")?;
        let mut rooms = BTreeMap::new();
        let mut prop_controls = BTreeMap::new();
        for row in rows {
            let slot: usize = row["slot"]
                .as_u64()
                .ok_or("invalid slot")?
                .try_into()
                .map_err(|_| "invalid slot range")?;
            let prefab = row["prefab"].as_str().ok_or("invalid prefab")?.to_owned();
            let mut states = BTreeMap::new();
            for ent in row["objects"].as_array().ok_or("missing object states")? {
                let p = ent
                    .as_array()
                    .filter(|p| p.len() == 2)
                    .ok_or("malformed object state")?;
                let id = p[0]
                    .as_str()
                    .filter(|s| s.starts_with("sharedassets3.assets:"))
                    .ok_or("not an authored Factory object")?
                    .to_owned();
                let st = match p[1].as_u64() {
                    Some(0) => State::Destroyed,
                    Some(1) => State::Inactive,
                    Some(2) => State::Active,
                    _ => return Err("unsupported object state".into()),
                };
                if states.insert(id, st).is_some() {
                    return Err("duplicate object state".into());
                }
            }
            let cs = row["propControllers"]
                .as_array()
                .ok_or("missing authored controllers")?;
            let cs = cs
                .iter()
                .map(|j| j.as_str().map(str::to_owned).ok_or("invalid controller id"))
                .collect::<Result<BTreeSet<_>, _>>()?;
            prop_controls.insert(slot, cs);
            if states.get(&prefab) != Some(&State::Active)
                || rooms.insert(slot, (prefab, states)).is_some()
            {
                return Err("missing active room root or duplicate slot".into());
            }
        }
        if rooms.len() != 71 {
            return Err("incomplete set of room states".into());
        }
        for (&ent, t) in &world.tiles {
            let slot = world.source_slot(ent).ok_or("missing mounted slot")?;
            if rooms.get(&slot).is_none_or(|(p, _)| p != &t.prefab) {
                return Err("mounted slot/prefab mismatch".into());
            }
        }
        Ok(Self {
            rooms,
            prop_controls,
        })
    }
    pub fn resolved_prop_control(&self, slot: usize, id: &str) -> bool {
        self.prop_controls
            .get(&slot)
            .is_some_and(|s| s.contains(id))
    }
    pub fn lookup(&self, slot: usize, prefab: &str, owner: &str) -> F<State> {
        let (p, states) = self.rooms.get(&slot).ok_or("unbound source slot")?;
        if p != prefab {
            return Err("wrong room prefab".into());
        }
        states
            .get(owner)
            .copied()
            .ok_or_else(|| "unbound source GameObject".into())
    }
    pub fn at(&self, w: &FactoryEcs, ent: Entity, owner: &str) -> F<State> {
        let t = w.tiles.get(&ent).ok_or("unmounted tile")?;
        self.lookup(w.source_slot(ent).ok_or("unknown slot")?, &t.prefab, owner)
    }
}
