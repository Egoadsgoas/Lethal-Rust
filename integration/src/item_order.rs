//! Ordered configuration identity, not live object identity or Unity save parsing.
use crate::{arr, num, txt, Game, F};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceItem {
    pub catalogue_index: usize,
    pub config_ref: String,
    /// Original serialized field; not a unique identifier.
    pub serialized_item_id: i32,
}
#[derive(Debug)]
pub struct SourceItemOrder {
    entries: Vec<SourceItem>,
    by_config: BTreeMap<String, usize>,
}
impl SourceItemOrder {
    pub fn from_verified_manifest(game: &Game, manifest: &Value) -> F<Self> {
        if manifest["schema"] != 1 || txt(manifest, "source")? != "sharedassets3.assets:34517" {
            return Err("unrecognized AllItemsList source".into());
        }
        let rows = arr(manifest, "items")?;
        if rows.len() != 89 || manifest["entry_count"].as_u64() != Some(rows.len() as u64)
            || manifest["unique_configs"].as_u64() != Some(rows.len() as u64) {
            return Err("unexpected v81 AllItemsList shape".into());
        }
        let mut entries = Vec::with_capacity(rows.len());
        let mut by_config = BTreeMap::new();
        for (i, row) in rows.iter().enumerate() {
            if row["index"].as_u64() != Some(i as u64) {
                return Err("noncontiguous source indices".into());
            }
            let key = txt(row, "config_ref")?;
            let config = game.items.get(key).ok_or_else(|| format!("unknown Item configuration {key}"))?;
            let id = num(row, "serialized_item_id")?;
            if num(&config["fields"], "itemId")? != id
                || txt(&config["fields"], "itemName")? != txt(row,"name")? {
                return Err(format!("configuration fields disagree for {key}"));
            }
            if by_config.insert(key.to_owned(), i).is_some() {
                return Err("duplicate configuration pointer in AllItemsList".into());
            }
            entries.push(SourceItem { catalogue_index:i, config_ref:key.to_owned(), serialized_item_id:id });
        }
        let mut excluded = BTreeSet::new();
        for row in arr(manifest,"cached_not_in_all_items_list")? {
            let key=txt(row,"config_ref")?;
            if !excluded.insert(key) || by_config.contains_key(key)
                || game.items.get(key).is_none_or(|x| x["fields"]["itemName"]!=row["name"]) {
                return Err("invalid explicitly excluded Item".into());
            }
        }
        if entries.len()+excluded.len()!=game.items.len() {
            return Err("manifest does not account for all cached Item configurations".into());
        }
        Ok(Self{entries,by_config})
    }
    pub fn load(game:&Game, path:&Path)->F<Self> {
        let raw=std::fs::read(path).map_err(|e|format!("{}: {e}",path.display()))?;
        let data=serde_json::from_slice(&raw).map_err(|e|format!("item order manifest: {e}"))?;
        Self::from_verified_manifest(game,&data)
    }
    pub fn entries(&self)->&[SourceItem] { &self.entries }
    pub fn by_index(&self, n:usize)->Option<&SourceItem> { self.entries.get(n) }
    pub fn by_config(&self, key:&str)->Option<&SourceItem> {
        self.by_config.get(key).and_then(|n|self.by_index(*n))
    }
    /// May return many entries. No single result is fabricated.
    pub fn with_serialized_item_id(&self,id:i32)->impl Iterator<Item=&SourceItem> {
        self.entries.iter().filter(move |r|r.serialized_item_id==id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input()->(std::sync::Arc<Game>,Value) {
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let game=Game::load(&root.join("assets/original-gameplay-serialized.json")).unwrap();
        let m=serde_json::from_slice(&std::fs::read(root.join("audit/private/all-items-order-v81.json")).unwrap()).unwrap();
        (game,m)
    }
    #[test]
    fn source_order_and_config_identity_are_bijective() {
        let (g,m)=input();
        let order=SourceItemOrder::from_verified_manifest(&g,&m).unwrap();
        assert_eq!(order.entries().len(),89);
        for r in order.entries() {
            assert_eq!(order.by_index(r.catalogue_index),Some(r));
            assert_eq!(order.by_config(&r.config_ref),Some(r));
        }
        assert!(order.with_serialized_item_id(0).count()>60);
        assert!(order.by_index(89).is_none());
        assert!(order.by_config("sharedassets1.assets:17519").is_none());
        assert!(order.by_config("sharedassets1.assets:17510").is_some());
    }
    #[test]
    fn corrupted_manifests_do_not_create_catalogue_entries() {
        let (g,m)=input();
        let mut wrong=m.clone(); wrong["items"][3]["index"]=1.into();
        assert!(SourceItemOrder::from_verified_manifest(&g,&wrong).is_err());
        let mut wrong=m.clone(); wrong["items"][3]=wrong["items"][2].clone(); wrong["items"][3]["index"]=3.into();
        assert!(SourceItemOrder::from_verified_manifest(&g,&wrong).is_err());
        let mut wrong=m.clone(); wrong["items"][3]["serialized_item_id"]=999999.into();
        assert!(SourceItemOrder::from_verified_manifest(&g,&wrong).is_err());
        let mut wrong=m.clone(); wrong["items"][3]["config_ref"]="not-a-real-item".into();
        assert!(SourceItemOrder::from_verified_manifest(&g,&wrong).is_err());
        let mut wrong=m.clone(); wrong["cached_not_in_all_items_list"]=Value::Array(vec![]);
        assert!(SourceItemOrder::from_verified_manifest(&g,&wrong).is_err());
    }
}