//! Private leaf integration; dependency direction is intentionally away from
//! the existing client. The source protocol emits a sealed StableOrbit token.
//! Only the independent Rust store is used, never ES3/original saves.
use lre_original_mission_session::departure::StableOrbit;
use lre_original_progress_save::orbit::{
    Boundary, Gate, Observed, OptionalOriginal, OrbitSlot, Prepared, Revision, RouteCatalog,
};
use serde_json::Value;
use std::path::Path;
type R<T> = Result<T, String>;

pub struct OrbitSources {
    pub catalog: RouteCatalog,
    game_version: i32,
}
impl OrbitSources {
    pub fn load(dir: impl AsRef<Path>) -> R<Self> {
        let dir = dir.as_ref();
        let file = |name: &str| -> R<Value> {
            let path = dir.join(name);
            let f = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            serde_json::from_reader(f).map_err(|e| format!("{}: {e}", path.display()))
        };
        let departure = file("original-game-version.json")?;
        let source = &departure["typed_game_network_manager_game_version"];
        if departure["schema"] != 1
            || source["component_ref"] != "level1:57"
            || source["owner_ref"] != "level1:17"
            || source["script_ref"] != "globalgamemanagers.assets:358"
            || source["gameVersionNum"] != 81
        {
            return Err("missing or changed typed GameNetworkManager.gameVersionNum".into());
        }
        let game_version = source["gameVersionNum"]
            .as_i64()
            .ok_or("invalid original save version")? as i32;
        let catalog = RouteCatalog::from_extracted(
            &file("original-gameplay-serialized.json")?,
            &file("original-spawn-serialized.json")?,
        )?;
        Ok(Self {
            catalog,
            game_version,
        })
    }
    pub fn game_version(&self) -> i32 {
        self.game_version
    }

    /// PREPARE is side-effect-free on the save. Slot::commit owns Windows
    /// replace, lock, expected-revision conflict and retry handling.
    pub fn prepare(
        &self,
        checkpoint: &StableOrbit,
        slot: &OrbitSlot,
        revision_before: &Revision,
    ) -> R<Prepared> {
        let d = checkpoint.destination();
        let route = self.catalog.route(d.route_index)?;
        if route.asset != d.level_asset_ref
            || route.serialized_level_id != d.serialized_level_id
            || route.scene != d.scene_name
        {
            return Err("stable orbit joined to a different source route".into());
        }
        let ship = checkpoint.crew();
        let o = checkpoint.observed_scene();
        let quota = checkpoint.quota();
        let observation = Observed {
            gate: Gate {
                boundary: Boundary::ShipReadyAfterReviveAutosave,
                host: o.host,
                challenge: false,
                in_ship_phase: ship.in_ship_phase,
                ship_landed: ship.landed,
                travelling: ship.travelling,
                loading_level: ship.loading,
                dungeon_generating: o.dungeons_generating,
                route_or_credit_delivery_pending: o.route_or_credit_delivery_pending,
            },
            game_version: self.game_version,
            level_index: d.route_index,
            current_level_asset: d.level_asset_ref.clone(),
            credits: quota.credits,
            quota_fulfilled: quota.sold,
            quotas_passed: quota.fulfilled_count,
            profit_quota: quota.target,
            deadline_s: quota.time_left,
            optional: OptionalOriginal::default(),
        };
        slot.prepare(&self.catalog, revision_before, &observation)
    }
}
