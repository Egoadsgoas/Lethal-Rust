//! Transfer of original *logical* records only. No ES3 format or original saves are accessed.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
pub mod assets;
pub mod orbit;
pub mod store;
pub mod settlement;
pub type Result<T> = std::result::Result<T, String>;
pub type Vec3 = [f32; 3];
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Progress {
    pub schema: u32,
    pub keys: BTreeMap<String, Value>,
}
impl Default for Progress {
    fn default() -> Self {
        Self {
            schema: 1,
            keys: BTreeMap::new(),
        }
    }
}
impl Progress {
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        self.keys
            .get(key)
            .map(|v| serde_json::from_value(v.clone()).map_err(|e| format!("{key}: {e}")))
            .transpose()
    }
    fn def<T: DeserializeOwned>(&self, key: &str, otherwise: T) -> Result<T> {
        Ok(self.get(key)?.unwrap_or(otherwise))
    }
    fn put<T: Serialize>(&mut self, key: &str, v: T) -> Result<()> {
        self.keys.insert(
            key.into(),
            serde_json::to_value(v).map_err(|e| format!("{key}: {e}"))?,
        );
        Ok(())
    }
    fn del(&mut self, key: &str) {
        self.keys.remove(key);
    }
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SaveCase {
    pub host: bool,
    pub challenge: bool,
    pub started: bool,
    pub displayed_results: bool,
    pub last_profit: i32,
    pub game_version: i32,
    pub in_ship_phase: bool,
    pub peers: i32,
    pub loading_level: bool,
    pub dungeon_generating: bool,
    pub current_level_idx: i32,
    pub seed: i32,
    pub current_level: Mold,
    pub quota: Quota,
    pub terminal: Option<Terminal>,
    pub stats: Stats,
    pub levels: Vec<Mold>,
    pub unlockables: Vec<Unlockable>,
    pub attached_vehicle: Option<i32>,
    pub catalog: Vec<Descriptor>,
    pub objects: Vec<SceneItem>,
    pub max_ship_items: i32,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Quota {
    pub fulfilled: i32,
    pub passed: i32,
    pub target: i32,
    pub deadline: f32,
    pub shown_ad: bool,
    pub lucky_furniture: Vec<i32>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Terminal {
    pub credits: i32,
    pub story: Vec<i32>,
    pub scans: Vec<i32>,
    pub warranty: bool,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Stats {
    pub days: i32,
    pub deaths: i32,
    pub collected: i32,
    pub steps: i32,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Mold {
    pub id: i32,
    pub can_spawn: bool,
    pub iterations: i32,
    pub origin: i32,
    pub destroyed: Option<Vec<i32>>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Unlockable {
    pub name: String,
    pub by_player: bool,
    pub moved: bool,
    pub stored: bool,
    pub placeable: bool,
    pub can_store: bool,
    pub position: Vec3,
    pub rotation: Vec3,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Descriptor {
    pub id: String,
    pub is_scrap: bool,
    pub save_variable: bool,
    pub prefab: Option<String>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct SceneItem {
    pub item: String,
    pub active: bool,
    pub deactivated: bool,
    pub used_up: bool,
    pub position: Vec3,
    pub scrap: i32,
    /// Null = GetItemDataToSave threw, as opposed to a successfully obtained zero.
    pub data: Option<i32>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Plan {
    pub main: Progress,
    pub challenge: Progress,
    pub updated_mold: Option<i32>,
}

pub fn save(previous: &Progress, challenge: &Progress, c: &SaveCase) -> Result<Plan> {
    if previous.schema != 1 || challenge.schema != 1 {
        return Err("unsupported save schema".into());
    }
    let mut p = Plan {
        main: previous.clone(),
        challenge: challenge.clone(),
        updated_mold: None,
    };
    if c.challenge && c.started {
        p.challenge.put("FinishedChallenge", true)?;
        p.challenge.put(
            "ProfitEarned",
            if c.displayed_results {
                c.last_profit
            } else {
                0
            },
        )?;
    }
    if !c.host {
        return Ok(p);
    }
    let d = &mut p.main;
    if !d.keys.contains_key("FileGameVers") {
        d.put("FileGameVers", c.game_version)?;
    }
    if c.challenge {
        return Ok(p);
    }
    if !c.in_ship_phase {
        if c.peers <= 0 {
            return Ok(p);
        }
        let lv = &c.current_level;
        let key = format!("Level{}TimesSavescumming", lv.id);
        let n = d.def(&key, 0i32)?;
        d.put(&key, n.wrapping_add(1))?;
        if n >= 4 && lv.can_spawn {
            let iterations = lv
                .iterations
                .wrapping_add(if lv.iterations <= 0 { 5 } else { 1 });
            d.put(&format!("Level{}Mold", lv.id), iterations)?;
            d.put(&format!("Level{}MoldOrigin", lv.id), lv.origin)?;
            p.updated_mold = Some(iterations);
        }
        return Ok(p);
    }
    if c.loading_level || c.dungeon_generating {
        return Ok(p);
    }
    let q = &c.quota;
    d.put("QuotaFulfilled", q.fulfilled)?;
    d.put("QuotasPassed", q.passed)?;
    d.put("ProfitQuota", q.target)?;
    d.put("ShownAdThisQuota", q.shown_ad)?;
    d.put("CurrentPlanetID", c.current_level_idx)?;
    if q.lucky_furniture.is_empty() {
        d.del("LuckyFurniture")
    } else {
        d.put("LuckyFurniture", &q.lucky_furniture)?
    }
    if let Some(t) = &c.terminal {
        d.put("GroupCredits", t.credits)?;
        if !t.story.is_empty() {
            d.put("StoryLogs", &t.story)?
        }
        if !t.scans.is_empty() {
            d.put("EnemyScans", &t.scans)?
        }
        d.put("VehicleWarrantyTicket", t.warranty)?;
    }
    for lv in &c.levels {
        d.put(&format!("Level{}Mold", lv.id), lv.iterations)?;
        d.put(&format!("Level{}MoldOrigin", lv.id), lv.origin)?;
        if let Some(ids) = &lv.destroyed {
            let key = format!("Level{}DestroyedMold", lv.id);
            if ids.is_empty() {
                d.del(&key)
            } else {
                d.put(&key, ids)?
            }
        }
    }
    let mut unlocked = Vec::new();
    for (i, u) in c.unlockables.iter().enumerate() {
        if u.by_player || u.moved || u.stored {
            unlocked.push(i)
        }
        if u.placeable {
            if u.can_store {
                d.put(&format!("ShipUnlockStored_{}", u.name), u.stored)?;
            }
            if u.moved {
                d.put(&format!("ShipUnlockMoved_{}", u.name), true)?;
                d.put(&format!("ShipUnlockPos_{}", u.name), u.position)?;
                d.put(&format!("ShipUnlockRot_{}", u.name), u.rotation)?;
            }
        }
    }
    if !unlocked.is_empty() {
        d.put("UnlockedShipObjects", unlocked)?;
    }
    d.put("AttachedVehicleID", c.attached_vehicle.unwrap_or(-1))?;
    if !q.deadline.is_finite() {
        return Err("non-finite deadline".into());
    }
    d.put("DeadlineTime", q.deadline.clamp(0.0, 99999.0) as i32)?;
    d.put("RandomSeed", c.seed)?;
    d.put("Stats_DaysSpent", c.stats.days)?;
    d.put("Stats_Deaths", c.stats.deaths)?;
    d.put("Stats_ValueCollected", c.stats.collected)?;
    d.put("Stats_StepsTaken", c.stats.steps)?;
    save_items(d, c)?;
    Ok(p)
}
fn save_items(d: &mut Progress, c: &SaveCase) -> Result<()> {
    const IDS: &str = "shipGrabbableItemIDs";
    const POS: &str = "shipGrabbableItemPos";
    const SCRAP: &str = "shipScrapValues";
    const DATA: &str = "shipItemSaveData";
    let mut items = Vec::new();
    let mut pos = Vec::new();
    let mut scrap = Vec::new();
    let mut data = Vec::new();
    let mut last = 0;
    let cap = usize::try_from(c.max_ship_items).map_or(0, |v| v.saturating_add(1));
    for o in c.objects.iter().filter(|o| o.active).take(cap) {
        let Some((i, d)) = c.catalog.iter().enumerate().find(|(_, d)| d.id == o.item) else {
            continue;
        };
        if o.deactivated || d.prefab.is_none() || o.used_up {
            continue;
        }
        items.push(i);
        pos.push(o.position);
        if d.is_scrap {
            scrap.push(o.scrap);
        }
        if d.save_variable {
            if let Some(v) = o.data {
                last = v;
            }
            data.push(last);
        }
    }
    if items.is_empty() {
        for k in [IDS, POS, SCRAP, DATA] {
            d.del(k);
        }
        return Ok(());
    }
    d.put(POS, pos)?;
    d.put(IDS, items)?;
    if scrap.is_empty() {
        d.del(SCRAP);
    } else {
        d.put(SCRAP, scrap)?;
    }
    if data.is_empty() {
        d.del(DATA);
    } else {
        d.put(DATA, data)?;
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Defaults {
    pub seed: i32,
    pub level_idx: i32,
    pub starting_profit: i32,
    pub deadline_days: i32,
    pub hour_length: f32,
    pub hours: i32,
    pub starting_credits: i32,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Restored {
    pub level_idx: i32,
    pub seed: i32,
    pub passed: i32,
    pub target: i32,
    pub fulfilled: i32,
    pub shown_ad: bool,
    pub deadline: f32,
    pub days_left: i32,
    pub hours_left: i32,
    pub credits: i32,
    pub story: Vec<i32>,
    pub scans: Vec<i32>,
    pub warranty: bool,
    pub stats: Stats,
    pub attached_vehicle: i32,
    pub lucky_furniture: Vec<i32>,
}
pub fn restore(d: &Progress, f: &Defaults) -> Result<Restored> {
    if d.schema != 1 || !f.hour_length.is_finite() || f.hour_length <= 0.0 || f.hours <= 0 {
        return Err("invalid restored time basis".into());
    }
    let total = f.hour_length * f.hours as f32;
    if !total.is_finite() {
        return Err("invalid day length".into());
    }
    let deadline = d.def("DeadlineTime", (total * f.deadline_days as f32) as i32)? as f32;
    let days = (deadline / total).floor() as i32;
    let hours = (deadline / f.hour_length) as i32;
    let reimburse = d.def("Reimburse", 0i32)?;
    Ok(Restored {
        level_idx: d.def("CurrentPlanetID", f.level_idx)?,
        seed: d.def("RandomSeed", f.seed)?,
        passed: d.def("QuotasPassed", 0)?,
        target: d.def("ProfitQuota", f.starting_profit)?,
        fulfilled: d.def("QuotaFulfilled", 0)?,
        shown_ad: d.def("ShownAdThisQuota", false)?,
        deadline,
        days_left: days,
        hours_left: hours.wrapping_sub(days.wrapping_mul(f.hours)),
        credits: d
            .def("GroupCredits", f.starting_credits)?
            .wrapping_add(reimburse),
        story: d.def("StoryLogs", vec![0])?,
        scans: d.def("EnemyScans", Vec::new())?,
        warranty: d.def("VehicleWarrantyTicket", false)?,
        stats: Stats {
            days: d.def("Stats_DaysSpent", 0)?,
            deaths: d.def("Stats_Deaths", 0)?,
            collected: d.def("Stats_ValueCollected", 0)?,
            steps: d.def("Stats_StepsTaken", 0)?,
        },
        attached_vehicle: d.def("AttachedVehicleID", -1)?,
        lucky_furniture: d.def("LuckyFurniture", Vec::new())?,
    })
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Ship {
    pub min: Vec3,
    pub max: Vec3,
    pub respawn: Vec3,
    pub random_x: Vec<f32>,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ItemSpawn {
    pub index: i32,
    pub item: String,
    pub prefab: String,
    pub position: Vec3,
    pub scrap: Option<i32>,
    pub data: Option<i32>,
    pub fall_time: f32,
    pub persisted: bool,
    pub in_elevator: bool,
    pub in_ship_room: bool,
    pub clear_radar_icon: bool,
    pub identity_rotation: bool,
}
fn offset(x: Vec3, j: usize) -> f32 {
    x[j]
}
pub fn restore_items(d: &Progress, cat: &[Descriptor], s: &Ship) -> Result<Vec<ItemSpawn>> {
    let Some(ids) = d.get::<Vec<i32>>("shipGrabbableItemIDs")? else {
        if ["shipGrabbableItemPos", "shipScrapValues", "shipItemSaveData"]
            .iter().any(|key| d.keys.contains_key(*key))
        {
            return Err("orphaned ship item fields".into());
        }
        return Ok(Vec::new());
    };
    let pos = d
        .get::<Vec<Vec3>>("shipGrabbableItemPos")?
        .ok_or("missing ship item positions")?;
    let scrap = d.get::<Vec<i32>>("shipScrapValues")?;
    let data = d.get::<Vec<i32>>("shipItemSaveData")?;
    // Resolve every ordinal before consuming parallel compact arrays. Skipping a
    // missing descriptor can otherwise give its value to a different object.
    if pos.len() != ids.len() {
        return Err("ship item/position count mismatch".into());
    }
    let entries = ids.iter().enumerate().map(|(i, &id)| {
        usize::try_from(id).ok().and_then(|n| cat.get(n))
            .ok_or_else(|| format!("unresolved ship catalogue index {id} at {i}"))
    }).collect::<Result<Vec<_>>>()?;
    let count_scrap = entries.iter().filter(|g| g.is_scrap).count();
    let count_data = entries.iter().filter(|g| g.save_variable).count();
    if scrap.as_ref().map_or(0, Vec::len) != count_scrap
        || data.as_ref().map_or(0, Vec::len) != count_data
    {
        return Err("ship item value/data count mismatch".into());
    }
    let (mut si, mut di, mut ri) = (0, 0, 0);
    let mut out = Vec::new();
    for ((id, g), mut p) in ids.into_iter().zip(entries).zip(pos) {
        if !(0..3).all(|j| offset(p, j) >= offset(s.min, j) && offset(p, j) <= offset(s.max, j)) {
            let x = *s
                .random_x
                .get(ri)
                .ok_or("position recovery requires original-range random draw")?;
            if !(-0.7..=0.7).contains(&x) {
                return Err("out-of-range position random draw".into());
            }
            ri += 1;
            p = s.respawn;
            p[0] += x;
            p[2] += 2.0;
            p[1] += 0.5;
        }
        if !p.iter().all(|c| c.is_finite()) {
            return Err("non-finite restored position".into());
        }
        let scrap = if let (true, Some(v)) = (g.is_scrap, &scrap) {
            let x = *v.get(si).ok_or("short scrap array")?;
            si += 1;
            Some(x)
        } else {
            None
        };
        let val = if g.save_variable {
            let x = data.as_ref().and_then(|v| v.get(di)).copied();
            if x.is_some() {
                di += 1
            }
            x
        } else {
            None
        };
        out.push(ItemSpawn {
            index: id,
            item: g.id.clone(),
            prefab: g.prefab.clone().ok_or("missing prefab")?,
            position: p,
            scrap,
            data: val,
            fall_time: 0.0,
            persisted: true,
            in_elevator: true,
            in_ship_room: true,
            clear_radar_icon: true,
            identity_rotation: true,
        });
    }
    Ok(out)
}
