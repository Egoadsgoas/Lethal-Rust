//! One typed view of the owner-local Item table. Config refs, not the repeated numeric
//! itemId or translated display names, are identities. Metadata is not runtime support.
use crate::{num, ptr, txt, Game, F};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct ItemDefinition {
    pub config_ref: String,
    pub name: String,
    pub metadata_item_id: i32,
    pub prefab_ref: Option<String>,
    pub icon_ref: Option<String>,
    pub credits_worth: i32,
    pub is_scrap: bool,
    pub two_handed: bool,
    /// Authored Unity weight multiplier; never silently reinterpret as pounds.
    pub weight: f32,
    pub min_value: i32,
    pub max_value: i32,
    pub requires_battery: Option<bool>,
    pub battery_usage: Option<f32>,
    pub disallow_utility_slot: Option<bool>,
    pub metadata_partial: bool,
}
fn bit(v: &Value, key: &str) -> F<bool> {
    match (v[key].as_bool(), v[key].as_u64()) {
        (Some(b), _) => Ok(b),
        (_, Some(0)) => Ok(false),
        (_, Some(1)) => Ok(true),
        _ => Err(format!("invalid Item flag: {key}")),
    }
}
fn scalar(v: &Value, key: &str) -> F<f32> {
    let n = v[key].as_f64().ok_or_else(|| format!("missing Item scalar: {key}"))? as f32;
    if n.is_finite() && n >= 0. { Ok(n) } else { Err(format!("invalid Item scalar: {key}")) }
}
fn optional_ptr(v: &Value, key: &str) -> F<Option<String>> {
    if v[key].is_null() { Ok(None) } else { ptr(&v[key]).map(|s| Some(s.to_owned())) }
}
impl ItemDefinition {
    fn parse(row: &Value) -> F<Self> {
        let fields = &row["fields"];
        let min_value = num(fields, "minValue")?;
        let max_value = num(fields, "maxValue")?;
        let credits_worth = num(fields, "creditsWorth")?;
        if min_value < 0 || max_value < min_value || credits_worth < 0 {
            return Err("invalid Item value bounds".into());
        }
        Ok(Self {
            config_ref: txt(row, "id")?.to_owned(),
            name: txt(fields, "itemName")?.to_owned(),
            metadata_item_id: num(fields, "itemId")?,
            prefab_ref: optional_ptr(fields, "spawnPrefab")?,
            icon_ref: optional_ptr(fields, "itemIcon")?,
            credits_worth,
            is_scrap: bit(fields, "isScrap")?,
            two_handed: bit(fields, "twoHanded")?,
            weight: scalar(fields, "weight")?,
            min_value,
            max_value,
            requires_battery: if fields["requiresBattery"].is_null() {None} else {Some(bit(fields, "requiresBattery")?)},
            battery_usage: if fields["batteryUsage"].is_null() {None} else {Some(scalar(fields, "batteryUsage")?)},
            disallow_utility_slot: if fields["disallowUtilitySlot"].is_null() {None} else {Some(bit(fields, "disallowUtilitySlot")?)},
            metadata_partial: row["partial"].as_bool().unwrap_or(true),
        })
    }
}
impl Game {
    pub fn item_definition(&self, config_ref: &str) -> F<ItemDefinition> {
        let row = self.items.get(config_ref).ok_or_else(|| format!("unknown Item configuration: {config_ref}"))?;
        let parsed = ItemDefinition::parse(row)?;
        if parsed.config_ref != config_ref { return Err("configuration identity mismatch".into()); }
        Ok(parsed)
    }
    pub fn store_item_definition(&self, store_slot: usize) -> F<ItemDefinition> {
        self.item_definition(self.store.get(store_slot).ok_or("store slot out of range")?)
    }
    pub fn item_definitions(&self) -> F<Vec<ItemDefinition>> {
        self.items.keys().map(|key| self.item_definition(key)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    #[test]
    fn all_source_configs_are_typed_and_distinct_from_numeric_ids() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let g = Game::load(&root.join("assets/original-gameplay-serialized.json")).unwrap();
        let all = g.item_definitions().unwrap();
        assert_eq!(all.len(), 93);
        assert_eq!(all.iter().filter(|x| x.is_scrap).count(), 70);
        assert_eq!(all.iter().filter(|x| x.prefab_ref.is_none()).count(), 3);
        assert_eq!(all.iter().filter(|x| x.metadata_item_id == 0).count(), 65);
        assert_eq!(g.store.len(), 15);
        for (slot, key) in g.store.iter().enumerate() {
            let item = g.store_item_definition(slot).unwrap();
            assert_eq!(&item.config_ref, key);
            assert!(item.prefab_ref.is_some());
        }
        let flashlight = g.store_item_definition(1).unwrap();
        assert_eq!(flashlight.name, "Flashlight");
        assert_eq!(flashlight.credits_worth, 15);
        assert_eq!(flashlight.weight, 1.);
        // A missing field remains unknown, not false or guessed.
        assert!(all.iter().any(|x| x.metadata_partial && x.requires_battery.is_none()));
        assert!(g.item_definition("unknown").is_err());
        assert!(g.store_item_definition(999).is_err());
    }
    #[test]
    fn malformed_source_values_fail_closed() {
        let mut row = serde_json::json!({"id":"x:9","fields":{"itemName":"test","itemId":0,
            "creditsWorth":1,"isScrap":0,"twoHanded":0,"weight":1.0,"minValue":0,"maxValue":0,
            "spawnPrefab":{"ref":"a:8","path_id":"8"}}});
        assert!(ItemDefinition::parse(&row).is_ok());
        row["fields"]["weight"] = serde_json::json!(-1);
        assert!(ItemDefinition::parse(&row).is_err());
        row["fields"]["weight"] = serde_json::json!(1);
        row["fields"]["spawnPrefab"]["path_id"] = serde_json::json!("7");
        assert!(ItemDefinition::parse(&row).is_err());
    }
}