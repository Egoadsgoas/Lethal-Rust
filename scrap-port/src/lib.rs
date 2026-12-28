//! Isolated stock RoundManager scrap schedule, marker choice and serial value arithmetic.
//! Original Unity object creation, world discovery order, and NavMesh are caller-owned.
pub mod company;
pub mod captured_nav;
pub mod stock_catalog;
pub mod native_order;
use lre_original_spawn::{weighted_index, SeededRandom, SpawnRandom};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
pub type Position = [f32; 3];
type R<T> = Result<T, String>;

#[derive(Debug, Clone, Deserialize)]
pub struct Source {
    pub schema: u32,
    /// Reject old typography-corrupted offsets even if they look finite/normal.
    pub item_pose_schema: u32,
    pub source_all_items_list: String,
    pub levels: Vec<Level>,
    pub items: Vec<Item>,
    pub multiplier: Multiplier,
    pub experiment_prefix: ExperimentPrefix,
    pub company_desk: serde_json::Value,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Level {
    pub id: String,
    pub name: String,
    pub scene: String,
    pub scrap_enabled: bool,
    pub min_scrap: i32,
    pub max_scrap: i32,
    pub roster: Vec<WeightedItem>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct WeightedItem {
    pub item: Option<String>,
    pub rarity: i32,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub item_id: i32,
    pub min_value: i32,
    pub max_value: i32,
    pub two_handed: bool,
    pub is_scrap: bool,
    pub groups: Vec<String>,
    pub prefab: Option<String>,
    /// Original AllItemsList position, not serialized itemId or runtime object/network identity.
    pub source_catalogue_index: usize,
    pub root_grabbable: RootGrabbable,
    pub vertical_offset: f32,
    pub resting_rotation: Position,
}
#[derive(Debug, Clone, Deserialize)]
pub struct RootGrabbable {
    pub component: String,
    pub root: String,
    pub item_properties: String,
    pub script_class: String,
    pub script_namespace: String,
}
/// Solely the config/initial pose contract of RoundManager.SpawnScrapInLevel.
#[derive(Debug,Clone)]
pub struct OriginalDropDescriptor<'a> {
    pub catalogue_index: usize, pub config_ref: &'a str, pub prefab: &'a str,
    pub grabbable_component: &'a str, pub grabbable_class: &'a str,
    pub initial_world_euler_deg: Position, pub initial_fall_time: f32,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Multiplier {
    pub source_id: String,
    pub scrap_amount: f32,
    pub scrap_value: f32,
}
#[derive(Debug, Clone, Deserialize)]
pub struct ExperimentPrefix {
    pub map_seed_from_existing_isolated_prefix: i32,
    pub enabled_authored_markers_in_fixture_order: Vec<Marker>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Marker {
    /// Caller supplies unique instance key; shared prefab PPtr alone is inadequate if multiple instantiated copies.
    pub id: String,
    pub enabled: bool,
    pub active: bool,
    pub group: Option<String>,
    pub range: f32,
    pub copy_position: bool,
    pub used: bool,
    pub world: Position,
    pub parent_world: Option<Position>,
}
impl Source {
    pub fn load(path: &Path) -> R<Self> {
        let s: Self = serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        if s.schema != 1 || s.item_pose_schema != 2 || s.items.is_empty() || s.levels.is_empty() {
            return Err("unsupported stock scrap source schema".into());
        }
        let unique: BTreeSet<_> = s.items.iter().map(|x| x.id.as_str()).collect();
        if unique.len() != s.items.len()
            || s.levels
                .iter()
                .flat_map(|x| &x.roster)
                .filter_map(|x| x.item.as_deref())
                .any(|x| !unique.contains(x))
        {
            return Err("unresolved or duplicated native item PPtr".into());
        }
        let mut indexes=BTreeSet::new();
        let mut components=BTreeSet::new();
        fn pptr(s:&str)->bool{s.rsplit_once(':').is_some_and(|(file,n)|file.ends_with(".assets")&&n.parse::<i64>().is_ok_and(|v|v>0))}
        for item in &s.items {
            let g=&item.root_grabbable;
            if s.source_all_items_list!="sharedassets3.assets:34517" || !pptr(&item.id)
                || item.source_catalogue_index>=89 || !indexes.insert(item.source_catalogue_index)
                || !pptr(&g.component) || !components.insert(&g.component)
                || !pptr(&g.root) || item.prefab.as_deref()!=Some(&g.root) || g.item_properties!=item.id
                || g.script_class.is_empty() || !item.vertical_offset.is_finite()
                || !item.resting_rotation.iter().all(|v|v.is_finite()) {
                return Err(format!("invalid original GrabbableObject / catalogue / pose for {}",item.id));
            }
        }
        Ok(s)
    }
    /// A receipt from this level must agree on each original identity. Does not instantiate an object.
    pub fn bind_drop<'a>(&'a self, level_id:&str, placed:&Placed)->R<OriginalDropDescriptor<'a>> {
        let config=self.levels.iter().find(|l|l.id==level_id)
            .and_then(|l|l.roster.get(placed.roster_index)).and_then(|r|r.item.as_deref())
            .ok_or("drop slot missing in original level roster")?;
        if config!=placed.item {return Err("drop's original level config disagrees".into());}
        let item=self.items.iter().find(|i|i.id==config).ok_or("absent original Item")?;
        if placed.prefab!=item.root_grabbable.root {return Err("drop's original root prefab disagrees".into());}
        Ok(OriginalDropDescriptor{catalogue_index:item.source_catalogue_index,config_ref:&item.id,
            prefab:&item.root_grabbable.root,grabbable_component:&item.root_grabbable.component,
            grabbable_class:&item.root_grabbable.script_class,initial_world_euler_deg:item.resting_rotation,initial_fall_time:0.})
    }
}
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    /// Planned item count before null/missing-marker skips; not number actually instantiated.
    pub planned_count: usize,
    pub count_roll: i32,
    pub challenge_bonus: i32,
    pub source_same_type_index: Option<usize>,
    pub planned_item_slots: Vec<usize>,
}
#[derive(Debug, Clone, Copy)]
pub struct Context {
    pub dungeon_type: i32,
    pub challenge: bool,
    /// Input produced before this method by SetChallengeFileRandomModifiers.
    pub increased_scrap_spawn_rate_index: Option<usize>,
    pub bound_amount_multiplier: f32,
    pub bound_value_multiplier: f32,
}
#[derive(Debug, Clone, Copy, Serialize)]
pub struct NavQuery {
    pub center_before_random: Position,
    pub query_position: Position,
    pub max_distance: f32,
    /// Unity NavMesh.SamplePosition area mask; not Physics.LayerMask.
    pub area_mask: i32,
}
#[derive(Debug, Clone, Copy)]
pub enum NativeNavResult {
    ObservedHit(Position),
    ObservedMiss,
    NotObserved,
}
#[derive(Debug, Clone, Serialize)]
pub enum PlacementSource {
    Marker,
    Parent,
    KnownNavHit,
    KnownNavMiss,
    /// Independently baked native Recast candidate with an actual supported collider; never a Unity NavMesh hit.
    NativeRecastSupportApprox,
}
#[derive(Debug, Clone, Serialize)]
pub struct Placed {
    pub roster_index: usize,
    pub item: String,
    pub prefab: String,
    pub marker: String,
    pub world: Position,
    pub source: PlacementSource,
    pub individual_initial_scrap_value: i32,
    pub synchronized_scrap_value: i32,
}
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum ValueCorrection {
    None,
    DiscountHighTotal,
    RaiseLowTotal,
}
#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub plan: Plan,
    pub spawned: Vec<Placed>,
    pub missing_markers: usize,
    pub null_items: usize,
    pub list_reset_retries: usize,
    pub nav_queries: usize,
    pub original_copy_used_marker_ids: Vec<String>,
    pub value_correction: ValueCorrection,
    pub initial_value_total: i32,
    pub synchronized_value_total: i32,
    pub source_sync_delay_seconds: f32,
}
fn i32trunc(x: f32) -> R<i32> {
    if !x.is_finite() || x < -2147483648. || x >= 2147483648. {
        return Err("unsupported out-of-range stock IL conv.i4".into());
    }
    Ok(x as i32)
}
fn roll(rng: &mut SeededRandom, min: i32, max: i32) -> R<i32> {
    let delta = i64::from(max) - i64::from(min);
    if !(0..=i32::MAX as i64).contains(&delta) {
        return Err("unsupported stock System.Random bound".into());
    }
    // Explicitly seeded legacy System.Random.Next(min,max) consumes even when min==max.
    Ok((rng.next_double() * delta as f64) as i32 + min)
}
fn item<'a>(lookup: &BTreeMap<&str, &'a Item>, l: &Level, i: usize) -> R<Option<&'a Item>> {
    match l
        .roster
        .get(i)
        .ok_or("invalid original scrap roster slot")?
        .item
        .as_deref()
    {
        Some(id) => Ok(Some(*lookup.get(id).ok_or("unresolved native Item")?)),
        None => Ok(None),
    }
}
fn plan_inner(
    rng: &mut SeededRandom,
    l: &Level,
    lookup: &BTreeMap<&str, &Item>,
    c: Context,
) -> R<Plan> {
    if !l.scrap_enabled || l.roster.is_empty() {
        return Err("no source scrap-generation roster for this level".into());
    }
    let count_roll = roll(rng, l.min_scrap, l.max_scrap)?;
    let mut count = i32trunc(count_roll as f32 * c.bound_amount_multiplier)?;
    if c.dungeon_type == 4 {
        count = count.wrapping_add(6);
    }
    let challenge_bonus = if c.challenge { roll(rng, 10, 30)? } else { 0 };
    count = count.wrapping_add(challenge_bonus).max(0);
    if count > 4096 {
        return Err("original scrap count exceeds controlled fixture envelope".into());
    }
    let len = i32::try_from(l.roster.len()).map_err(|_| "invalid original roster length")?;
    let mut same = None;
    if roll(rng, 0, 500)? <= 20 {
        let mut i = roll(rng, 0, len)? as usize;
        let mut accepted = false;
        for _ in 0..2 {
            if l.roster[i].rarity < 5
                || item(lookup, l, i)?
                    .ok_or("native special roll dereferences missing Item")?
                    .two_handed
            {
                i = roll(rng, 0, len)? as usize;
            } else {
                accepted = true;
                break;
            }
        }
        if accepted || roll(rng, 0, 100)? >= 60 {
            same = Some(i);
        }
    }
    let weights: Vec<_> = l
        .roster
        .iter()
        .enumerate()
        .map(|(i, x)| {
            if c.increased_scrap_spawn_rate_index == Some(i) {
                100
            } else {
                x.rarity
            }
        })
        .collect();
    let planned_item_slots = (0..count)
        .map(|_| {
            same.or_else(|| weighted_index(&weights, rng, true).choice)
                .ok_or("original weighted selection has no entry")
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Plan {
        planned_count: count as usize,
        count_roll,
        challenge_bonus,
        source_same_type_index: same,
        planned_item_slots,
    })
}
pub fn stock_nav_query(rng: &mut SeededRandom, center: Position, range: f32) -> R<NavQuery> {
    if !range.is_finite() || range < 0. || !center.into_iter().all(f32::is_finite) {
        return Err("invalid original scrap marker bounds".into());
    }
    let mut rd = || (rng.next_double() as f32 - 0.5) * range;
    let x = rd();
    let _unused_y = rd(); // Native method consumes Y draw, then resets y to marker height.
    let z = rd();
    let pos = [center[0] + x, center[1], center[2] + z];
    let x = pos[0] - center[0];
    let z = pos[2] - center[2];
    let d = (x * x + z * z).sqrt() + 2.;
    Ok(NavQuery {
        center_before_random: center,
        query_position: pos,
        max_distance: d,
        area_mask: -8193,
    })
}
pub fn plan_only(rng: &mut SeededRandom, l: &Level, items: &[Item], c: Context) -> R<Plan> {
    let lookup: BTreeMap<_, _> = items.iter().map(|x| (x.id.as_str(), x)).collect();
    let mut next = rng.clone();
    let p = plan_inner(&mut next, l, &lookup, c)?;
    *rng = next;
    Ok(p)
}
/// Fill from the original Unity FindObjectsOfType enumeration order + state-at-call.
/// Use only known active output from native spatial query. If it is not known the
/// whole call returns Err and RNG stays at entry. No partial fake values or location.
/// All original item, marker, price and used-slot decisions, separate from optional native position results.
/// Unresolved NavMesh never becomes a zero pose, a guessed miss, an object, or a credited sale.
#[derive(Debug,Clone,Serialize)]
pub enum PreparedPose { Direct{world:Position,source:PlacementSource}, Nav{query:NavQuery,vertical_offset:f32} }
#[derive(Debug,Clone,Serialize)]
pub struct PreparedDrop{pub roster_index:usize,pub marker_index:usize,pub item:String,pub prefab:String,pub marker:String,pub pose:PreparedPose,pub individual_initial_scrap_value:i32,pub synchronized_scrap_value:i32}
impl PreparedDrop{
 fn at(&self,world:Position,source:PlacementSource)->Placed{Placed{roster_index:self.roster_index,item:self.item.clone(),prefab:self.prefab.clone(),marker:self.marker.clone(),world,source,individual_initial_scrap_value:self.individual_initial_scrap_value,synchronized_scrap_value:self.synchronized_scrap_value}}
 pub fn direct_only(&self)->Option<Placed>{match &self.pose{PreparedPose::Direct{world,source}=>Some(self.at(*world,source.clone())),PreparedPose::Nav{..}=>None}}
}
#[derive(Debug,Clone,Serialize)]
pub struct PreparedRound{
 pub plan:Plan,pub spawned:Vec<PreparedDrop>,pub missing_markers:usize,pub null_items:usize,pub list_reset_retries:usize,pub nav_queries:usize,pub original_copy_used_marker_ids:Vec<String>,pub value_correction:ValueCorrection,pub initial_value_total:i32,pub synchronized_value_total:i32,pub source_sync_delay_seconds:f32,
}
pub fn prepare_placements(
    rng: &mut SeededRandom,
    l: &Level,
    items: &[Item],
    c: Context,
    ordered_markers: &[Marker],
) -> R<PreparedRound> {
    let lookup: BTreeMap<_, _> = items.iter().map(|x| (x.id.as_str(), x)).collect();
    let mut keys = BTreeSet::new();
    if ordered_markers.iter().any(|m| {
        !keys.insert(&m.id)
            || !m.world.into_iter().all(f32::is_finite)
            || m.parent_world
                .is_some_and(|p| !p.into_iter().all(f32::is_finite))
    }) {
        return Err("invalid or duplicate native scrap marker instance".into());
    }
    let mut next = rng.clone();
    let plan = plan_inner(&mut next, l, &lookup, c)?;
    let mut seen: Vec<usize> = vec![];
    let mut last = None;
    let mut spawned: Vec<PreparedDrop> = vec![];
    let mut used: Vec<bool> = ordered_markers.iter().map(|m| m.used).collect();
    let mut copies = vec![];
    let (mut missing, mut nulls, mut retries, mut queries) = (0, 0, 0, 0);
    for &slot in &plan.planned_item_slots {
        let Some(it) = item(&lookup, l, slot)? else {
            nulls += 1;
            continue;
        };
        let candidate = || {
            ordered_markers
                .iter()
                .enumerate()
                .filter(|(i, m)| {
                    // FindObjectsOfType<T>() defaults to active GameObjects. An enabled=false
                    // component on an active object still belongs to the source result.
                    m.active
                        && (it.groups.is_empty()
                            || plan.source_same_type_index.is_some()
                            || (!used[*i]
                                && m.group.as_ref().is_some_and(|g| it.groups.contains(g))))
                })
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        };
        let mut group = candidate();
        if group.is_empty() {
            missing += 1;
            continue;
        }
        if !seen.is_empty() && last.is_some_and(|z| group.contains(&z)) {
            group.retain(|i| !seen.contains(i));
            if group.is_empty() {
                // Native clears this temporary usedSpawns list and repeats the item.
                // Per-marker spawnUsed persists. No RNG draw occurred in the failed iteration.
                seen.clear();
                retries += 1;
                group = candidate();
            }
        }
        let choice = group[roll(&mut next, 0, group.len() as i32)? as usize];
        let f = &ordered_markers[choice];
        last = Some(choice);
        seen.push(choice);
        let pose = if f.copy_position {
            used[choice] = true;
            copies.push(f.id.clone());
            match f.parent_world{
                Some(p)=>PreparedPose::Direct{world:p,source:PlacementSource::Parent},
                None=>PreparedPose::Direct{world:f.world,source:PlacementSource::Marker},
            }
        } else {
            queries+=1;
            PreparedPose::Nav{query:stock_nav_query(&mut next,f.world,f.range)?,vertical_offset:it.vertical_offset}
        };
        let prefab = it.prefab.as_ref().ok_or("missing native scrap prefab")?;
        let raw = i32trunc(
            roll(&mut next, it.min_value, it.max_value)? as f32 * c.bound_value_multiplier,
        )?;
        let value = if plan.source_same_type_index.is_some() {
            raw.clamp(50, 170)
        } else {
            raw
        };
        spawned.push(PreparedDrop {
            roster_index: slot,
            item: it.id.clone(),
            prefab: prefab.clone(),
            marker: f.id.clone(),
            marker_index:choice,
            pose,
            individual_initial_scrap_value: value,
            synchronized_scrap_value: value,
        });
    }
    let total = spawned.iter().fold(0_i32, |v, s| {
        v.wrapping_add(s.individual_initial_scrap_value)
    });
    let mut synced = total;
    let mut correction = ValueCorrection::None;
    if let Some(i) = plan.source_same_type_index {
        let min = if item(&lookup, l, i)?
            .ok_or("source same-type item missing")?
            .two_handed
        {
            1500
        } else {
            600
        };
        let scale = if total > 4500 {
            correction = ValueCorrection::DiscountHighTotal;
            Some(0.7)
        } else if (total as f32) < min as f32 {
            correction = ValueCorrection::RaiseLowTotal;
            Some(1.4)
        } else {
            None
        };
        if let Some(s) = scale {
            synced = 0;
            for x in &mut spawned {
                x.synchronized_scrap_value = i32trunc(x.individual_initial_scrap_value as f32 * s)?;
                synced = synced.wrapping_add(x.synchronized_scrap_value);
            }
        }
    }
    let answer = PreparedRound {
        plan,
        spawned,
        missing_markers: missing,
        null_items: nulls,
        list_reset_retries: retries,
        nav_queries: queries,
        original_copy_used_marker_ids: copies,
        value_correction: correction,
        initial_value_total: total,
        synchronized_value_total: synced,
        source_sync_delay_seconds: 11.0,
    };
    *rng = next;
    Ok(answer)
}

/// Strict complete-run wrapper: an unavailable nav result aborts without committing caller RNG.
pub fn run(rng:&mut SeededRandom,l:&Level,items:&[Item],c:Context,ordered_markers:&[Marker],resolve_nav:impl Fn(&Marker,NavQuery)->NativeNavResult)->R<Outcome>{
 let mut next=rng.clone();let p=prepare_placements(&mut next,l,items,c,ordered_markers)?;let mut spawned=vec![];
 for d in &p.spawned{
    if let Some(actual)=d.direct_only(){spawned.push(actual);continue}
    let PreparedPose::Nav{query,vertical_offset}=d.pose else{unreachable!()};
    let marker=&ordered_markers[d.marker_index];let (mut w,k)=match resolve_nav(marker,query){
       NativeNavResult::ObservedHit(hit)=>(hit,PlacementSource::KnownNavHit),
       NativeNavResult::ObservedMiss=>(marker.world,PlacementSource::KnownNavMiss),
       NativeNavResult::NotObserved=>return Err(format!("native NavMesh outcome not observed for {}",marker.id))
    };
    w[1]+=vertical_offset;if !w.into_iter().all(f32::is_finite){return Err("invalid native NavMesh placement".into())}
    spawned.push(d.at(w,k));
 }
 let out=Outcome{plan:p.plan,spawned,missing_markers:p.missing_markers,null_items:p.null_items,list_reset_retries:p.list_reset_retries,nav_queries:p.nav_queries,original_copy_used_marker_ids:p.original_copy_used_marker_ids,value_correction:p.value_correction,initial_value_total:p.initial_value_total,synchronized_value_total:p.synchronized_value_total,source_sync_delay_seconds:p.source_sync_delay_seconds};
 *rng=next;Ok(out)
}

pub mod hoarding_bug;
