//! Audited Item metadata, independent of successful spawn or gameplay presentation.
//! Base prices use source bounds; actual credit totals remain the generated Outcome.
use super::{Source, R};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap,path::Path};
#[derive(Clone,Debug,Serialize,PartialEq)]
pub struct StockItem {
    pub source_ref:String,
    pub name:String,
    pub serialized_item_id:i32,
    pub prefab:Option<String>,
    pub sprite:Option<String>,
    pub is_scrap:bool,
    pub two_handed:bool,
    pub carry_weight:f32,
    pub base_min:i32,
    pub base_max_exclusive:i32,
    // These are unknown in the reduced local item table; never infer from a name.
    pub conductive:Option<bool>,
    pub roster_member:bool,
    pub source_groups:Option<Vec<String>>,
    pub source_level_rarity:Vec<(String,i32)>,
}
impl StockItem {
    pub fn displayed_mass_kg(&self)->f32{((self.carry_weight-1.).max(0.))*105.*0.45359237}
    /// Nominal, pre-value-correction range; does not promise a final sale price.
    pub fn nominal_roll_range(&self,multiplier:f32)->R<(i32,i32)>{
        if !multiplier.is_finite()||multiplier<0. {return Err("invalid source amount multiplier".into())}
        let hi=if self.base_max_exclusive==self.base_min {self.base_min}else{self.base_max_exclusive-1};
        Ok((super::i32trunc(self.base_min as f32*multiplier)?,super::i32trunc(hi as f32*multiplier)?))
    }
}
pub struct StockCatalog{rows:BTreeMap<String,StockItem>,pub source_value_multiplier:f32}
fn fail(s:&str)->String{s.to_owned()}
fn num(j:&Value,k:&str)->R<i32>{j[k].as_i64().and_then(|n|i32::try_from(n).ok()).ok_or_else(||format!("missing integer: {k}"))}
fn flag(j:&Value,k:&str)->R<bool>{match (j[k].as_bool(),j[k].as_u64()){(Some(x),_)=>Ok(x),(_,Some(0))=>Ok(false),(_,Some(1))=>Ok(true),_=>Err(format!("missing flag: {k}"))}}
fn string(j:&Value,k:&str)->R<String>{j[k].as_str().map(str::to_owned).ok_or_else(||format!("missing string: {k}"))}
fn pointer(j:&Value,k:&str)->R<Option<String>>{
    if j[k].is_null(){return Ok(None)}
    let s=string(&j[k],"ref")?;let (_,id)=s.rsplit_once(':').ok_or("invalid stock pointer")?;
    if id.parse::<i64>().ok().filter(|n|*n!=0).is_none()||j[k]["path_id"].as_str()!=Some(id){return Err("invalid stock pointer".into())}
    Ok(Some(s))
}
impl StockCatalog{
    pub fn load(gameplay:&Path,source:&Source)->R<Self>{
        let meta=std::fs::metadata(gameplay).map_err(|e|e.to_string())?;
        if meta.len()>16*1024*1024{return Err("oversized typed Item catalog".into())}
        let bytes=std::fs::read(gameplay).map_err(|e|e.to_string())?;let v:Value=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
        Self::from_data(&v,source)
    }
    fn from_data(v:&Value,source:&Source)->R<Self>{
        let items=v["classes"]["Item"].as_array().ok_or("missing typed Item table")?;
        let mut rows=BTreeMap::new();
        for r in items{
            let f=&r["fields"];let id=string(r,"id")?;let w=f["weight"].as_f64().ok_or("missing stock Item weight")? as f32;
            let name=string(f,"itemName")?;let meta=num(f,"itemId")?;let prefab=pointer(f,"spawnPrefab")?;let sprite=pointer(f,"itemIcon")?;
            let scrap=flag(f,"isScrap")?;let two=flag(f,"twoHanded")?;let lo=num(f,"minValue")?;let hi=num(f,"maxValue")?;
            if !w.is_finite()||w<0.||lo<0||hi<lo{return Err(format!("invalid stock Item fields: {id}"))}
            let pool=source.items.iter().find(|i|i.id==id);
            if let Some(i)=pool{
                if i.name!=name||i.item_id!=meta||i.prefab!=prefab||i.is_scrap!=scrap||i.two_handed!=two||i.min_value!=lo||i.max_value!=hi{
                    return Err(format!("typed Item/roster source mismatch: {id}"))
                }
            }
            let conductive=if f["isConductiveMetal"].is_null(){None}else{Some(flag(f,"isConductiveMetal")?)};
            let source_level_rarity=source.levels.iter().flat_map(|l|l.roster.iter().filter(|x|x.item.as_deref()==Some(id.as_str())).map(|x|(l.id.clone(),x.rarity))).collect();
            let x=StockItem{source_ref:id.clone(),name,serialized_item_id:meta,prefab,sprite,is_scrap:scrap,two_handed:two,carry_weight:w,base_min:lo,base_max_exclusive:hi,conductive,
                roster_member:pool.is_some(),source_groups:pool.map(|i|i.groups.clone()),source_level_rarity};
            if rows.insert(id,x).is_some(){return Err(fail("duplicate typed stock Item identity"))}
        }
        if source.items.iter().any(|i|!rows.contains_key(&i.id)){return Err(fail("unresolved member in source roster"))}
        Ok(Self{rows,source_value_multiplier:source.multiplier.scrap_value})
    }
    /// Accept only the independently typed owner-local weather manifest; never infer
    /// conductivity from the item name or the file supplied by the user.
    pub fn bind_verified_conductivity(&mut self,path:&Path)->R<()>{
        if std::fs::metadata(path).map_err(|e|e.to_string())?.len()>256*1024{return Err("oversized typed stock weather map".into())}
        let doc:Value=serde_json::from_slice(&std::fs::read(path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        let source=doc["items"].as_object().ok_or("missing typed conductivity map")?;
        if doc["schema"]!=1||source.len()!=self.rows.len(){return Err("incomplete typed conductivity source".into())}
        let mut verified=BTreeMap::new();
        for (id,row) in &self.rows{
            let j=source.get(id).ok_or("missing stock Item conductivity identity")?;
            if j["name"].as_str()!=Some(row.name.as_str())||j["itemId"].as_i64()!=Some(i64::from(row.serialized_item_id))
                ||j["prefab"].as_str()!=row.prefab.as_deref(){return Err(format!("typed conductivity Item mismatch {id}"))}
            let is_conductive=j["conductive"].as_bool().ok_or("missing verified conductivity flag")?;
            if row.conductive.is_some_and(|f|f!=is_conductive){return Err("typed conductivity sources disagree".into())}
            verified.insert(id.clone(),is_conductive);
        }
        for (id,n) in verified{self.rows.get_mut(&id).unwrap().conductive=Some(n)}
        Ok(())
    }
    pub fn get(&self,source_ref:&str)->Option<&StockItem>{self.rows.get(source_ref)}
    pub fn items(&self)->impl Iterator<Item=&StockItem>{self.rows.values()}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn catalog_and_generated_roster_are_not_the_same_thing()->R<()>{
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let source=Source::load(&root.join("scrap-port/original-scrap-sources.json"))?;
        let mut cat=StockCatalog::load(&root.join("assets/original-gameplay-serialized.json"),&source)?;
        let weather=root.join("ship-walk/weather-data/stock-weather-v81.json");cat.bind_verified_conductivity(&weather)?;
        assert_eq!(cat.items().filter(|x|x.conductive==Some(true)).count(),31);
        assert!(cat.items().all(|x|x.conductive.is_some()));
        assert_eq!(cat.items().count(),93);
        assert_eq!(cat.items().filter(|x|x.is_scrap).count(),70);
        assert_eq!(cat.items().filter(|x|x.is_scrap&&x.roster_member).count(),64);
        assert_eq!(cat.items().filter(|x|x.roster_member&&!x.is_scrap).count(),1);
        for (id,mass,range,two) in [("17533",7.14408,(36,55),true),("17553",11.9068,(10,21),false)]{
            let x=cat.get(&format!("sharedassets1.assets:{id}")).unwrap();
            assert!((x.displayed_mass_kg()-mass).abs()<0.01);
            assert_eq!(x.nominal_roll_range(cat.source_value_multiplier)?,range);
            assert_eq!(x.two_handed,two);assert_eq!(x.sprite.as_deref(),Some("sharedassets1.assets:2661"));
            assert_eq!(x.conductive,Some(true));
        }
        let gold=cat.get("sharedassets1.assets:17549").unwrap();assert!(!gold.two_handed);
        let key=cat.get("sharedassets1.assets:17513").unwrap();assert!(!key.is_scrap&&key.roster_member);
        let artifice=source.levels.iter().find(|l|l.name.contains("Artifice")).unwrap();
        assert_eq!((artifice.min_scrap,artifice.max_scrap),(26,31));
        Ok(())
    }
}
