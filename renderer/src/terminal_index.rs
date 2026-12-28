//! Read the same local metadata as the running session. A catalogue entry is not a
//! grant of a prefab, achievement, discovery or an actuator on the current level.
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub name: String,
    pub kg: Option<i32>,
    pub scrap: bool,
    pub two: bool,
    pub class: &'static str,
    pub price: Option<i32>,
    pub order: Option<usize>,
}
#[derive(Default, Debug)]
pub struct Index {
    pub records: Vec<Record>,
    pub enemies: Vec<(i32, String)>,
    pub codes: Vec<String>,
    pub shop: Vec<String>,
    pub upgrades: usize,
    pub vehicle_count: usize,
}
fn name(v: &Value) -> Result<String, String> {
    let text = v
        .as_str()
        .filter(|s| !s.is_empty() && s.chars().count() <= 128 && !s.chars().any(char::is_control))
        .ok_or("bad metadata name")?;
    Ok(text.to_owned())
}
fn flag(v: &Value) -> Result<bool, String> {
    match v.as_i64() {
        Some(0) => Ok(false),
        Some(1) => Ok(true),
        _ => v.as_bool().ok_or("invalid flag".into()),
    }
}
fn price(v: &Value) -> Option<i32> {
    i32::try_from(v.as_u64()?).ok()
}
fn records<'a>(classes: &'a Value, key: &str) -> Result<&'a [Value], String> {
    classes[key]
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing {key}"))
}
impl Index {
    pub fn load(root: &Path) -> Result<Self, String> {
        let read = |file: &str| -> Result<Value, String> {
            let b = std::fs::read(root.join(file)).map_err(|e| e.to_string())?;
            serde_json::from_slice(&b).map_err(|e| e.to_string())
        };
        Self::build(
            &read("assets/original-gameplay-serialized.json")?,
            &read("audit/private/all-items-order-v81.json")?,
        )
    }
    fn build(data: &Value, manifest: &Value) -> Result<Self, String> {
        let c = &data["classes"];
        let [terminal] = records(c, "Terminal")? else {
            return Err("terminal count".into());
        };
        let cfg = &terminal["fields"];
        let mut idx = Index::default();
        let mut refs = HashSet::new();
        let mut order = BTreeMap::new();
        for (n, x) in records(manifest, "items")?.iter().enumerate() {
            if x["index"].as_u64() != Some(n as u64)
                || order.insert(name(&x["config_ref"])?, n).is_some()
            {
                return Err("conflicting manifest indices".into());
            }
        }
        for v in records(c, "Item")? {
            let id = name(&v["id"])?;
            if !refs.insert(id.clone()) {
                return Err(format!("duplicate {id}"));
            }
            let f = &v["fields"];
            let w = f["weight"]
                .as_f64()
                .filter(|w| (1.0..=101.).contains(w))
                .ok_or("invalid item weight")? as f32;
            let scrap = flag(&f["isScrap"])?;
            idx.records.push(Record {
                order: order.remove(&id),
                id,
                name: name(&f["itemName"])?,
                kg: Some(crate::hud_gpu::metric_weight_tenths((w - 1.) * 105.)),
                scrap,
                two: flag(&f["twoHanded"])?,
                price: None,
                class: if scrap { "SCRAP" } else { "ITEM" },
            });
        }
        if !order.is_empty() {
            return Err("unresolved indexed items".into());
        }
        for r in records(cfg, "buyableItemsList")? {
            let id = name(&r["ref"])?;
            let Some(item) = idx.records.iter_mut().find(|item| item.id == id) else {
                return Err("unresolved shop record".into());
            };
            item.class = "STORE";
            idx.shop.push(id);
        }
        for v in records(cfg, "buyableVehicles")? {
            idx.records.push(Record {
                id: name(&v["vehiclePrefab"]["ref"])?,
                name: name(&v["vehicleDisplayName"])?,
                kg: None,
                scrap: false,
                two: false,
                price: price(&v["creditsWorth"]),
                order: None,
                class: "VEHICLE",
            });
            idx.vehicle_count += 1;
        }
        let nodes = records(c, "TerminalNode")?;
        for row in nodes {
            let f = &row["fields"];
            if !flag(&f["buyUnlockable"])? {
                continue;
            }
            let display = match row["name"]
                .as_str()
                .and_then(|s| s.strip_suffix("BuyConfirm"))
            {
                Some("SignalTranslator") => "Signal translator",
                Some("LoudHorn") => "Loud horn",
                Some("Teleporter") => "Teleporter",
                Some("InverseTeleporter") => "Inverse teleporter",
                _ => continue,
            };
            idx.records.push(Record {
                id: name(&row["id"])?,
                name: display.into(),
                kg: None,
                scrap: false,
                two: false,
                price: price(&f["itemCost"]),
                order: None,
                class: "UPGRADE",
            });
            idx.upgrades += 1;
        }
        for r in records(cfg, "enemyFiles")? {
            let n = nodes
                .iter()
                .find(|n| n["id"] == r["ref"])
                .ok_or("missing creature record")?;
            let f = &n["fields"];
            let id = price(&f["creatureFileID"]).ok_or("invalid creature index")?;
            idx.enemies.push((id, name(&f["creatureName"])?));
        }
        for k in records(c, "TerminalKeyword")? {
            let f = &k["fields"];
            if flag(&f["accessTerminalObjects"])? {
                let code = name(&f["word"])?;
                if code.len() != 2 || !code.bytes().all(|x| x.is_ascii_alphanumeric()) {
                    return Err("invalid radio code".into());
                }
                idx.codes.push(code);
            }
        }
        idx.codes.sort();
        idx.codes.dedup();
        idx.records.sort_by_key(|i| i.name.to_lowercase());
        Ok(idx)
    }
    pub fn weight_label(&self, slot: i32, ru: bool) -> String {
        let Some(id) = self.shop.get(slot as usize) else {
            return String::new();
        };
        self.records
            .iter()
            .find(|r| &r.id == id)
            .map(|r| r.mass(ru))
            .unwrap_or_default()
    }
}
impl Record {
    pub fn mass(&self, ru: bool) -> String {
        self.kg
            .map(|k| format!("{}.{:01} {}", k / 10, k % 10, if ru { "кг" } else { "kg" }))
            .unwrap_or_default()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_is_not_an_entitlement() {
        assert!(
            Index::build(
                &serde_json::json!({"classes":{"Terminal":[{},{}]}}),
                &Value::Null
            )
            .is_err()
        );
        assert!(flag(&serde_json::json!(2)).is_err());
        assert!(name(&serde_json::json!("\u{0000}")).is_err());
        assert_eq!(price(&serde_json::json!(-1)), None);
    }
    #[test]
    fn source_catalogue_if_staged() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        if !root
            .join("assets/original-gameplay-serialized.json")
            .is_file()
        {
            return;
        }
        let i = Index::load(root).unwrap();
        assert_eq!(
            (
                i.shop.len(),
                i.vehicle_count,
                i.upgrades,
                i.enemies.len(),
                i.codes.len()
            ),
            (15, 1, 4, 30, 24)
        );
        assert_eq!(i.records.iter().filter(|x| x.scrap).count(), 70);
        assert_eq!(i.records.iter().filter(|x| x.order.is_some()).count(), 89);
        assert!(
            i.records
                .iter()
                .any(|x| x.name == "Belt bag" && x.mass(true) == "7.1 кг")
        );
        for n in ["Shotgun", "Kitchen knife", "Apparatus", "Cruiser"] {
            assert!(i.records.iter().any(|x| x.name == n))
        }
    }
}
