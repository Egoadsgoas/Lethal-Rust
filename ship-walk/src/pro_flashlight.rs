//! Source-bound second flashlight. This descriptor does not grant inventory or charge credits.
use super::{check, flag, read_light, scalar, xyz, Path, PowerProfile, Value, F};
use crate::{source::json_file, supply_delivery::FlashlightPlacement};
pub(crate) const ITEM:&str="sharedassets1.assets:17517";
pub(crate) const PREFAB:&str="sharedassets1.assets:4221";
pub(crate) const COLLIDER:&str="sharedassets1.assets:15484";
pub(crate) const RENDERER:&str="sharedassets1.assets:13971";
pub(crate) const COOKIE:&str="sharedassets1.assets:546";

#[derive(Clone,Copy,Debug)]
pub(crate) struct ProDefinition {
    pub power:PowerProfile, pub size:[f64;3],pub offset:[f64;3],pub carry_extra:f32,
}
impl ProDefinition {
    pub(crate) fn load(assets:&Path)->F<Option<Self>>{
        let file=assets.join("pro-flashlight-fixture/manifest.json");
        if !file.is_file(){return Ok(None)}
        check(std::fs::metadata(&file)?.len()<=256_000,"oversized Pro flashlight fixture")?;
        let j=json_file(&file)?;
        Self::from_manifest(&j).map(Some)
    }
    fn from_manifest(j:&Value)->F<Self>{
        let item=&j["item_fields"];let p=&j["terminal_purchase"];let a=&j["flashlight_behavior"]["fields"];
        check(j["schema"]==1 && j["original_layer"]==6 && j["original_tag"]=="PhysicsProp"
            && j["source_item_id"]==ITEM && j["source_prefab_id"]==PREFAB
            && item["itemId"]==1 && item["spawnPrefab"]["ref"]==PREFAB && item["creditsWorth"]==28
            && p["listed_credits"]==item["creditsWorth"] && p["source_shop_item_link"]["ref"]==ITEM
            && p["buyable_items_index_zero_based"]==4 && p["confirm_source_node_id"]=="sharedassets3.assets:34820"
            && !flag(item,"isScrap")? && !flag(item,"twoHanded")? && !flag(item,"disallowUtilitySlot")?
            && !flag(item,"holdButtonUse")? && !flag(item,"itemIsTrigger")? && flag(item,"requiresBattery")?
            && flag(item,"automaticallySetUsingPower")? && flag(a,"grabbable")? && flag(a,"changeMaterial")?
            && a["flashlightTypeID"]==0 && a["flashlightMesh"]["ref"]==RENDERER && a["bulbDark"]["ref"]=="sharedassets1.assets:92"
            && a["bulbLight"]["ref"]=="sharedassets1.assets:125" && j["native_held_bulb_material_slot"]==1
            && j["original_cookie"]["source_texture_id"]==COOKIE && j["original_cookie"]["path"]=="cookie-original.png"
            && item["itemIcon"]["ref"]=="sharedassets1.assets:2658" && j["original_item_sprite"]["source_sprite_id"]==item["itemIcon"]["ref"]
            && j["original_item_sprite"]["path"]=="hud-icon-original.png","wrong Pro flashlight item/shop/prefab bindings")?;
        let mesh=&j["instances"][0];
        check(j["instances"].as_array().is_some_and(|r|r.len()==1) && mesh["renderer_id"]==RENDERER && mesh["mesh_id"]=="sharedassets1.assets:1028"
            && mesh["materials_by_submesh"][0]["material_id"]=="sharedassets1.assets:126" && mesh["materials_by_submesh"][1]["material_id"]==a["bulbLight"]["ref"],
            "wrong Pro flashlight mesh sections")?;
        let b=&j["colliders"][0];
        check(j["colliders"].as_array().is_some_and(|r|r.len()==1) && b["source_id"]==COLLIDER && b["type"]=="BoxCollider"
            && b["transform_id"]=="sharedassets1.assets:9322" && b["object_id"]==PREFAB
            && !flag(&b["original_fields"],"m_IsTrigger")? && flag(&b["original_fields"],"m_Enabled")?,"invalid Pro flashlight physics")?;
        let vec64=|name:&str|->F<[f64;3]>{let mut out=[0.;3];for(i,k)in ["x","y","z"].iter().enumerate(){out[i]=b[name][*k].as_f64().filter(|v|v.is_finite()&&v.abs()<2.).ok_or("invalid Pro flashlight bounds")?;}Ok(out)};
        let size=vec64("scaled_axis_sizes_m")?;let offset=vec64("scaled_center_at_spawn_origin_m")?;
        check(size.iter().all(|x|*x>0.),"zero Pro flashlight bounds")?;
        let spot=|field:&str,binding:&str,light_id:&'static str,tr:&str,kind:u64,cookie:Option<&'static str>|{
            let l=&j[binding];let chain=l["prefab_local_ancestry"].as_array().ok_or("no authored Pro light hierarchy")?;
            let [root,child]=chain.as_slice()else{return Err("unsupported Pro light transform chain".into())};
            check(a[field]["ref"]==light_id && l["source_light_id"]==light_id && root["object_id"]==PREFAB && root["id"]=="sharedassets1.assets:9322"
                && child["id"]==tr && l["source_transform_id"]==tr && xyz(&root["localPosition"])?==[0.;3] && xyz(&root["localRotation"])?==[0.;3]
                && scalar(&root["localRotation"],"w")?==1.,"wrong Pro flashlight emitter binding")?;
            let pos=xyz(&child["localPosition"])?;let sc=xyz(&root["localScale"])?;
            read_light(l,light_id,kind,cookie,"level3:2945",std::array::from_fn(|i|pos[i]*sc[i]),&child["localRotation"])
        };
        let actor=j["scene_player_held_and_helmet_refs"].as_array().and_then(|v|v.iter().find(|r|r["source_player"]=="level3:6903")).ok_or("missing actual local player")?;
        let h=&actor["selected_helmet_type0"];let chain=actor["helmet_light_transform"]["ancestry"].as_array().ok_or("no helmet ancestry")?;
        let tail=chain.iter().skip_while(|r|r["id"]!="level3:2886").collect::<Vec<_>>();
        let [_,container,local]=tail.as_slice()else{return Err("unsupported Pro camera hierarchy".into())};
        check(actor["source_fields"]["allHelmetLights"][0]["ref"]=="level3:4642" && actor["original_local_item_holder"]["source_id"]=="level3:2945"
            && h["source_light_id"]=="level3:4642" && h["source_transform_id"]==local["id"]
            && xyz(&container["localPosition"])?==[0.;3] && xyz(&container["localScale"])?==[1.;3]
            && xyz(&container["localRotation"])?==[0.;3] && scalar(&container["localRotation"],"w")?==1.,"incorrect Pro helmet projector")?;
        let power=PowerProfile{initial_charge:scalar(&a["insertedBattery"],"charge")?,battery_seconds:scalar(item,"batteryUsage")?,
            use_cooldown:scalar(a,"useCooldown")?,initial_cooldown:scalar(a,"currentUseCooldown")?,
            spot:spot("flashlightBulb","spotlight_source","sharedassets1.assets:16721","sharedassets1.assets:9323",0,Some(COOKIE))?,
            glow:spot("flashlightBulbGlow","glow_source","sharedassets1.assets:16720","sharedassets1.assets:9321",2,None)?,
            helmet:read_light(h,"level3:4642",0,Some(COOKIE),"level3:2886",xyz(&local["localPosition"])?,&local["localRotation"])?};
        check(!flag(&a["insertedBattery"],"empty")? && power.initial_charge==1. && power.battery_seconds==300.
            && power.use_cooldown>0. && power.initial_cooldown==0.,"invalid Pro flashlight battery parameters")?;
        let carry_extra=scalar(item,"weight")?-1.;check((0.0..1.0).contains(&carry_extra),"invalid Pro flashlight weight")?;
        Ok(Self{power,size,offset,carry_extra})
    }
    pub fn spawn(&self,instance_id:u64,slot_transform_id:&'static str,position:[f64;3])->FlashlightPlacement{
        FlashlightPlacement{instance_id,inside_factory:false,item_asset_ref:ITEM,prefab_ref:PREFAB,collider_source_id:COLLIDER,
            slot_transform_id,world_position:position,world_rotation_xyzw:[0.,0.,0.,1.],collider_center:std::array::from_fn(|i|position[i]+self.offset[i]),collider_axis_sizes:self.size}
    }
}
#[cfg(test)]mod tests{
    use super::*;
    use crate::flashlight_power::{FlashlightEvent,PowerState};
    #[test]fn pro_source_binds_distinct_optics_mass_and_physical_box()->F<()>{
        let dir=Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let p=ProDefinition::load(&dir)?.ok_or("no actual Pro fixture")?;
        let box_=p.spawn(7,"level4:1738",[1.,2.,3.]);assert_eq!(box_.collider_source_id,COLLIDER);
        assert!(box_.collider_axis_sizes[1]>0.4);assert!((1.0+p.carry_extra -1.05).abs()<0.00001);
        assert_eq!(p.power.spot.range_m,55.);assert_eq!(p.power.spot.cookie_source_id,Some(COOKIE));
        assert_eq!(p.power.helmet.source_id,"level3:4642");assert_eq!(p.power.glow.source_id,"sharedassets1.assets:16720");
        let mut state=PowerState::new(&p.power);assert_eq!(state.activate(&p.power),Some(FlashlightEvent::Activated));
        assert!(state.activate(&p.power).is_none());
        for _ in 0..150 {state.update(1.0,&p.power);}
        assert!((state.charge()-0.5).abs()<0.0001);
        for _ in 0..151 {state.update(1.,&p.power);}
        state.update(0.01,&p.power);assert!(!state.on());assert_eq!(state.charge(),0.);
        let mut j=json_file(&dir.join("pro-flashlight-fixture/manifest.json"))?;
        j["spotlight_source"]["native_fields"]["m_Cookie"]["ref"]=Value::from("sharedassets1.assets:665");assert!(ProDefinition::from_manifest(&j).is_err());
        Ok(())
    }
}