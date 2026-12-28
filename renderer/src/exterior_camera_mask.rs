//! Source camera culling during Experimentation. It never mutates the collision world or materials.
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
type R<T> = Result<T, String>;
pub(crate) struct SourceVisibility {
    pub hidden: Vec<bool>,
    pub report: Value,
}
impl SourceVisibility {
    pub(crate) fn load(root: &Path, draw_owners: &[String]) -> R<Self> {
        let read = |path: &str| -> R<Value> {
            let p = root.join(path);
            serde_json::from_slice(&std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?)
                .map_err(|e| e.to_string())
        };
        let source = read("assets/original-experimentation-camera-visibility.json")?;
        if source["schema"] != 1
            || source["source_scene"] != "level4"
            || source["camera"] != "level3:3645"
            || source["mask"] != 591075327
            || source["included_renderer_count"] != 390
        {
            return Err("wrong original gameplay camera visibility source".into());
        }
        let excludes = source["excluded"]
            .as_array()
            .ok_or("no original filtered renderers")?;
        let mut ids = BTreeMap::new();
        let mut colors = 0;
        let mut layer = 0;
        let mut script = 0;
        for v in excludes {
            let id = v["renderer_id"].as_str().ok_or("bad render source ID")?;
            let native = v["source_layer"]
                .as_u64()
                .filter(|x| *x < 32)
                .ok_or("bad render source layer")?;
            let reason = v["reason"]
                .as_str()
                .ok_or("no source visibility authority")?;
            let mask = 591075327u32 & (1 << native) == 0;
            if reason == "stock_gameplay_camera_culling_mask" && mask {
                layer += 1;
            } else if reason == "stock_interact_trigger_start_disables_own_mesh"
                && !mask
                && ["level4:3049", "level4:3182"].contains(&id)
                && v["optional_start_proof"]["source_disableTriggerMesh"] == true
                && v["optional_start_proof"]["managed_hook"] == "InteractTrigger.Start"
            {
                script += 1;
            } else {
                return Err(format!(
                    "rejected nonauthoritative camera exclusion {id} {native} {reason}"
                ));
            }
            if v["original_material_ids"]
                .as_array()
                .is_some_and(|values| values.iter().any(|m| m == "sharedassets1.assets:238"))
            {
                colors += 1
            }
            if !id.starts_with("level4:") || ids.insert(id, (native, reason)).is_some() {
                return Err("duplicate/unresolved renderer excluded".into());
            }
        }
        let owners = draw_owners
            .iter()
            .map(|x| x.as_str())
            .collect::<BTreeSet<_>>();
        if owners.len() != 600
            || layer != 208
            || script != 2
            || ids.len() != 210
            || colors != 166
            || ids.keys().any(|id| !owners.contains(id))
        {
            return Err(format!(
                "source visibility report doesn't match loaded geometry: owners {} layer {layer} script {script} source-magenta {colors}",
                owners.len()
            ));
        }
        if !ids.contains_key("level4:3235") || !ids.contains_key("level4:3046") {
            return Err("source masked original WindTrigger render endpoints missing".into());
        }
        let included = source["included_renderer_ids"]
            .as_array()
            .ok_or("missing source layer admission coverage")?
            .iter()
            .map(|x| {
                x.as_str()
                    .ok_or_else(|| "bad source visible renderer ID".to_owned())
            })
            .collect::<R<BTreeSet<_>>>()?;
        if included.len() != 390
            || owners
                .difference(&included)
                .copied()
                .collect::<BTreeSet<_>>()
                != ids.keys().copied().collect()
        {
            return Err("source camera allow and deny lists not complementary".into());
        }
        let hidden: Vec<_> = draw_owners
            .iter()
            .map(|id| ids.contains_key(id.as_str()))
            .collect();
        let p = read("assets/experimentation-world-fixture/collision-manifest.json")?;
        let coll = p["colliders"]
            .as_array()
            .ok_or("no actual level4 collision manifest")?;
        if coll.len() != 541 {
            return Err("source collision count changed while applying camera filter".into());
        }
        let report = json!({"camera":"level3:3645","camera_mask":591075327,"original_world_renderers":owners.len(),"excluded_in_source_layer_culling":layer,"excluded_after_original_Start":script,"hidden_debug_material_238_renderers":colors,
 "hidden_draw_sections":hidden.iter().filter(|x|**x).count(),"remaining_game_camera_renderers":390,"original_render_only_wind_trigger_ids":["level4:3235","level4:3046"],"level4_colliders_still_in_source_fixture":coll.len(),"filter_policy":"Render only; key uses exact incoming source renderer id and source layer/Start evidence. No culling of colliders/trigger volumes or source recoloring."});
        Ok(Self { hidden, report })
    }
}
