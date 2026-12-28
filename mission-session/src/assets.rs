use crate::{CollectionIntent, Destination, Result};
use lre_original_integration::Game;
use lre_original_interactions::trigger::Trigger;
use lre_original_mission_flow::assets::MissionAssets;
use lre_original_runtime::assets::{AssetInput, Level};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path, sync::Arc};

#[derive(Clone, Debug)]
pub struct ItemRef {
    pub asset_ref: String,
    pub prefab_ref: String,
    pub name: String,
    pub metadata_item_id: i32,
}
#[derive(Clone, Debug)]
pub struct DeliverySource {
    pub component_ref: String,
    pub trigger_ref: String,
    pub animation_clip_ref: String,
    pub clip_end: f32,
    pub landed_at: f32,
    pub spawn_transform_refs: Vec<String>,
}
pub struct Sources {
    pub(crate) game: Arc<Game>,
    pub(crate) runtime: AssetInput,
    pub(crate) mission: MissionAssets,
    pub(crate) orbit: Destination,
    pub(crate) destination: Destination,
    pub(crate) route_level: Level,
    pub(crate) march: Option<(Destination,Level)>,
    pub(crate) additional_mesh_moons:Vec<(Destination,Level)>,
    pub(crate) company: Destination,
    pub(crate) company_level: Level,
    pub(crate) items: Vec<ItemRef>,
    pub(crate) lever_trigger: Trigger,
    pub(crate) lever_animation_seconds: f32,
    pub(crate) delivery: DeliverySource,
}
fn read(path: &Path) -> Result<Value> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}
pub(crate) fn txt<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().ok_or_else(|| format!("missing text key {k}"))
}
pub(crate) fn integer(v: &Value, k: &str) -> Result<i32> {
    v[k].as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| format!("invalid integer key {k}"))
}
fn scalar(v: &Value, k: &str) -> Result<f32> {
    v[k].as_f64()
        .map(|n| n as f32)
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("invalid or missing scalar {k}"))
}
fn boolean(v: &Value, k: &str) -> Result<bool> {
    match (v[k].as_bool(), v[k].as_u64()) {
        (Some(b), _) => Ok(b),
        (_, Some(0)) => Ok(false),
        (_, Some(1)) => Ok(true),
        _ => Err(format!("invalid or missing bool {k}")),
    }
}
pub(crate) fn rows<'a>(v: &'a Value, k: &str) -> Result<&'a [Value]> {
    v[k].as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing array {k}"))
}
fn one<'a>(v: &'a Value, k: &str) -> Result<&'a Value> {
    let [a] = rows(v, k)? else {
        return Err(format!("expected one {k} record"));
    };
    Ok(a)
}
fn ptr(v: &Value) -> Result<&str> {
    let long = txt(v, "ref")?;
    if !long
        .rsplit_once(':')
        .is_some_and(|(_, id)| Some(id) == v["path_id"].as_str())
    {
        return Err(format!("invalid asset pointer: {long}"));
    }
    Ok(long)
}
fn index(v: &Value, k: &str) -> Result<BTreeMap<String, Value>> {
    let mut m = BTreeMap::new();
    for row in rows(v, k)? {
        let id = txt(row, "id")?;
        if m.insert(id.to_string(), row.clone()).is_some() {
            return Err(format!("duplicate {k}: {id}"));
        }
    }
    Ok(m)
}
fn resolve<'a>(m: &'a BTreeMap<String, Value>, id: &str, which: &str) -> Result<&'a Value> {
    m.get(id).ok_or_else(|| format!("unresolved {which}: {id}"))
}
impl Sources {
    /// This slice is limited to the inspected Level4 ItemDropship in the selected original scene.
    pub fn load(dir: &Path, orbit_index: i32) -> Result<Arc<Self>> {
        let game_path = dir.join("original-gameplay-serialized.json");
        let flow_path = dir.join("original-ship-mission.json");
        let a = read(&game_path)?;
        let flow = read(&flow_path)?;
        let order = read(&dir.join("original-spawn-serialized.json"))?;
        let inventory = read(&dir.join("inventory.json"))?;
        if integer(&flow, "schema")? != 1 || integer(&order, "schema")? != 1 {
            return Err("unsupported original extraction version".into());
        }
        let ap = &a["classes"];
        let fl = &flow["classes"];
        let start = one(&order["classes"], "StartOfRound")?;
        let crew = one(fl, "StartOfRound")?;
        if txt(start, "id")? != txt(crew, "id")? {
            return Err("StartOfRound asset references differ".into());
        }
        let levels = index(ap, "SelectableLevel")?;
        let level_order = rows(&start["fields"], "levels")?;
        let scene_lookup = inventory["scene_map"]
            .as_object()
            .ok_or("build scene map missing")?;
        let destination_for = |i: i32| -> Result<Destination> {
            let asset = ptr(level_order
                .get(usize::try_from(i).map_err(|_| "negative route index")?)
                .ok_or("invalid route index")?)?;
            let lev = &resolve(&levels, asset, "SelectableLevel")?["fields"];
            let scene = txt(lev, "sceneName")?;
            let suffix = format!("/{scene}.unity");
            let mut matching = scene_lookup
                .iter()
                .filter(|(_, path)| path.as_str().is_some_and(|s| s.ends_with(&suffix)));
            let (ser, project_path) = matching
                .next()
                .ok_or_else(|| format!("no original BuildSettings scene for {scene}"))?;
            if matching.next().is_some() {
                return Err(format!("ambiguous BuildSettings scene for {scene}"));
            }
            Ok(Destination {
                route_index: i,
                serialized_level_id: integer(lev, "levelID")?,
                level_asset_ref: asset.to_owned(),
                planet_name: txt(lev, "PlanetName")?.into(),
                scene_name: scene.to_owned(),
                unity_project_path: project_path.as_str().unwrap().to_owned(),
                serialized_scene: ser.clone(),
            })
        };
        let orbit = destination_for(orbit_index)?;
        let inspected = one(fl, "ItemDropship")?;
        let drop_id = txt(inspected, "id")?;
        let (level_blob, _) = drop_id
            .rsplit_once(':')
            .ok_or("bad ItemDropship reference")?;
        let mut supported = level_order
            .iter()
            .enumerate()
            .filter_map(|(i, _)| destination_for(i as i32).ok())
            .filter(|d| d.serialized_scene == level_blob);
        let destination = supported
            .next()
            .ok_or("no authored ItemDropship compatible with route table")?;
        if supported.next().is_some() {
            return Err("ItemDropship scene destination ambiguous".into());
        }
        if orbit.route_index == destination.route_index {
            return Err("start in a different original orbit to replay a real route".into());
        }
        let runtime = AssetInput::load(&game_path)?;
        let route_level = runtime
            .levels
            .iter()
            .find(|l| l.id == destination.serialized_level_id && l.scene == destination.scene_name)
            .cloned()
            .ok_or("could not join original TimeOfDay settings to selected route")?;
        if !route_level.timing.has_time {
            return Err("this mission slice requires a timed original scene".into());
        }
        // Match the source terminal/BuildSettings entry to the independent native Company fixture.
        let depot=read(&dir.join("original-gordion-deposit.json"))?;
        let typed=&depot["typed_stock_destination"];
        let company=destination_for(3)?;
        let company_level=runtime.levels.iter().find(|l|l.id==company.serialized_level_id &&
            l.scene==company.scene_name && l.name==company.planet_name).cloned().ok_or("missing Gordion clock")?;
        if company.serialized_scene!="level7" || company.unity_project_path!="Assets/Scenes/CompanyBuilding.unity"
            || company.level_asset_ref!="sharedassets3.assets:34522" || company.planet_name!="71 Gordion"
            || depot["source_scene"]!="level7" || typed["ref"]!=company.level_asset_ref
            || typed["fields"]["spawnEnemiesAndScrap"]!=0 || company_level.timing.has_time
            || company_level.timing.offset!=350. || company_level.timing.speed!=1. {
            return Err("unbound original untimed Company source".into());
        }
        let mission = MissionAssets::load(
            &flow_path,
            &game_path,
            destination.serialized_level_id,
            false,
        )?;
        if mission.selected_scene != destination.scene_name || mission.dropship_id != drop_id {
            return Err("mission fixture and route point to different scenes".into());
        }
        let animator_id = ptr(&inspected["fields"]["shipAnimator"])?;
        let anim = rows(inspected, "attached_animators")?
            .iter()
            .find(|a| a["id"] == animator_id)
            .ok_or("missing source ItemDropship animator")?;
        let landing = rows(anim, "clips")?
            .iter()
            .find(|c| c["name"] == "ItemShipLand")
            .ok_or("missing specific ItemShipLand asset")?;
        let event = rows(landing, "events")?
            .iter()
            .find(|e| e["functionName"] == "ShipLandedAnimationEvent")
            .ok_or("missing source landed callback")?;
        let landed_at = scalar(event, "time")?;
        let clip_end = scalar(landing, "stop")?;
        if landed_at != mission.item_landed_callback_seconds
            || landed_at <= 0.0
            || landed_at > clip_end
        {
            return Err("invalid/disagreeing source landing callback".into());
        }
        let delivery = DeliverySource {
            component_ref: mission.dropship_id.clone(),
            trigger_ref: mission.dropship_trigger_id.clone(),
            animation_clip_ref: txt(landing, "id")?.into(),
            clip_end,
            landed_at,
            spawn_transform_refs: mission.ordered_item_spawn_refs.clone(),
        };
        let lever = one(fl, "StartMatchLever")?;
        let lever_t = rows(lever, "triggers")?
            .iter()
            .find(|t| t["id"] == mission.lever_trigger_id)
            .ok_or("missing exact lever trigger")?;
        let t = &lever_t["fields"];
        if !boolean(t, "holdInteraction")?
            || !boolean(t, "specialCharacterAnimation")?
            || boolean(t, "stopAnimationManually")?
            || txt(t, "animationString")? != "SA_PullLever"
        {
            return Err(
                "lever does not declare the supported auto-finished special animation".into(),
            );
        }
        let lever_animation_seconds = scalar(t, "animationWaitTime")?;
        let mut lever_trigger = Trigger {
            interactable: boolean(t, "interactable")?,
            one_handed_item_allowed: boolean(t, "oneHandedItemAllowed")?,
            two_handed_item_allowed: boolean(t, "twoHandedItemAllowed")?,
            hold_interaction: true,
            time_to_hold: scalar(t, "timeToHold")?,
            time_to_hold_speed_multiplier: scalar(t, "timeToHoldSpeedMultiplier")?,
            held: false,
            trigger_once: boolean(t, "triggerOnce")?,
            has_triggered: false,
            cooldown_enabled: boolean(t, "interactCooldown")?,
            cooldown_time: scalar(t, "cooldownTime")?,
            cooldown: scalar(t, "currentCooldownValue")?,
            random_gate: false,
            random_chance: 0,
            playing_special_animation: false,
            allow_use_while_in_animation: false,
            special_character_animation: true,
            is_ladder: false,
            using_ladder: false,
        };
        if lever_animation_seconds < 0.0
            || lever_trigger.time_to_hold <= 0.0
            || lever_trigger.time_to_hold_speed_multiplier <= 0.0
        {
            return Err("invalid lever time tuning".into());
        }
        lever_trigger.on_enable();
        let all_items = index(ap, "Item")?;
        let store = rows(&one(ap, "Terminal")?["fields"], "buyableItemsList")?;
        let items = store
            .iter()
            .map(|p| {
                let asset = ptr(p)?;
                let l = &resolve(&all_items, asset, "buyable Item")?["fields"];
                Ok(ItemRef {
                    asset_ref: asset.to_owned(),
                    prefab_ref: ptr(&l["spawnPrefab"])?.into(),
                    name: txt(l, "itemName")?.to_owned(),
                    metadata_item_id: integer(l, "itemId")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        // A partial portable install may lack this outdoor payload. Do not expose
        // March merely because its name exists in the source terminal database.
        let march=if ["manifest.json","collision-manifest.json","terrain/manifest.json","terrain/heights.u16le"].iter()
            .all(|p| dir.join("march-world-fixture").join(p).is_file()) {
            let d=destination_for(4)?;
            if d.level_asset_ref!="sharedassets3.assets:34536" || d.scene_name!="Level4March"
                || d.serialized_scene!="level9" || d.unity_project_path!="Assets/Scenes/Level4March.unity"
                || d.planet_name!="61 March" {return Err("unexpected March source identity".into())}
            let l=runtime.levels.iter().find(|l|l.id==d.serialized_level_id && l.scene==d.scene_name && l.name==d.planet_name && l.timing.has_time)
                .cloned().ok_or("original March clock missing")?;
            Some((d,l))
        }else{None};
        // Metadata admission only. The actual GPU/physics workers must separately verify both manifests
        // and a real launch before a newly restored moon can be described as playable.
        let mut additional_mesh_moons=vec![];
        for (i,folder,id,blob,sn,title) in [
            (1,"assurance-world-fixture","sharedassets3.assets:34521","level5","Level2Assurance","220 Assurance"),
            (2,"vow-world-fixture","sharedassets3.assets:34563","level6","Level3Vow","56 Vow"),
            (5,"adamance-world-fixture","sharedassets3.assets:34519","level15","Level10Adamance","20 Adamance"),
            (8,"offense-world-fixture","sharedassets3.assets:34537","level12","Level7Offense","21 Offense")] {
            if !["manifest.json","collision-manifest.json"].iter().all(|p|dir.join(folder).join(p).is_file()){continue}
            if matches!(blob,"level6"|"level15") && !["terrain/verified-native.json","terrain/source-layer-atlas.png",if blob=="level6"{"terrain/level6_9509.u16le"}else{"terrain/level15_7266.u16le"}].iter().all(|p|dir.join(folder).join(p).is_file()){continue}
            let d=destination_for(i)?;
            if d.level_asset_ref!=id||d.scene_name!=sn||d.serialized_scene!=blob||d.planet_name!=title
                ||d.unity_project_path!=format!("Assets/Scenes/{sn}.unity"){return Err("unexpected additional native moon identity".into())}
            let l=runtime.levels.iter().find(|l|l.id==d.serialized_level_id && l.scene==d.scene_name && l.name==d.planet_name && l.timing.has_time)
                .cloned().ok_or("missing mesh moon original clock")?;
            additional_mesh_moons.push((d,l));
        }
        let game = Game::load(&game_path)?;
        Ok(Arc::new(Self {
            game,
            runtime,
            mission,
            orbit,
            destination,
            route_level,
            company,
            company_level,
            march,
            additional_mesh_moons,
            items,
            lever_trigger,
            lever_animation_seconds,
            delivery,
        }))
    }
    pub fn additional_mesh_destinations(&self)->impl Iterator<Item=&Destination> { self.additional_mesh_moons.iter().map(|(d,_)|d) }
    pub fn orbit(&self) -> &Destination {
        &self.orbit
    }
    pub fn supported_destination(&self) -> &Destination {
        &self.destination
    }
    pub fn delivery(&self) -> &DeliverySource {
        &self.delivery
    }
    pub fn lever_hold_seconds(&self) -> f32 {
        self.lever_trigger.time_to_hold
    }
    pub fn lever_animation_seconds(&self) -> f32 {
        self.lever_animation_seconds
    }
    pub fn lever_enable_cooldown_seconds(&self) -> f32 {
        self.lever_trigger.cooldown
    }
    pub(crate) fn collection_intent(&self, index: i32, slot: u8) -> Result<CollectionIntent> {
        let row = self
            .items
            .get(usize::try_from(index).map_err(|_| "negative paid catalogue index")?)
            .ok_or("paid catalogue index absent")?;
        let anchor = self
            .delivery
            .spawn_transform_refs
            .get(slot as usize)
            .ok_or("source spawn slot absent")?;
        Ok(CollectionIntent {
            store_slot: index,
            item_asset_ref: row.asset_ref.clone(),
            prefab_ref: row.prefab_ref.clone(),
            item_name: row.name.clone(),
            metadata_item_id: row.metadata_item_id,
            spawn_slot: slot,
            spawn_transform_ref: anchor.clone(),
        })
    }
}
