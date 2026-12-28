//! Transactional post-DunGen geometry for stock seed 139. Opt-in, before MapProps network spawns.
//! Never invent a collider for a spawning door or pretend that a diagnostic is the playable build.
use super::{*,prop_visibility::{FloorActivity,State},start_room::{NativeShape,Shape}};
#[derive(Debug)]
pub struct AddedCollider{pub entity:Entity,pub slot:usize,pub doorway:Option<String>,pub source:String}
#[derive(Debug)]pub struct PostgenResult{pub preserved:usize,pub excluded:Vec<Entity>,pub added:Vec<AddedCollider>}
impl FactoryEcs {
 pub fn apply_postgen_static(&mut self,source:&Value,catalog:&Value,mask:&FloorActivity)->F<PostgenResult>{
    check(self.certified_map_seed()==Some(139)&&self.collider_components.len()==3745&&source["mapSeed"]==139&&catalog["schema"]==1&&catalog["seed"]==139,"postgen scope or already applied")?;
    let mut rooms=BTreeMap::new();for (&e,t)in &self.tiles{let slot=self.source_slot(e).ok_or("no physical room slot")?;check(rooms.insert(slot,(e,t.prefab.clone())).is_none(),"duplicate room slot")?;}
    let mut doors=BTreeMap::new();for d in vec(source,"doorObjectStates")?{let slot=usize::try_from(int(d,"slot")?).map_err(fail)?;
        let key=(slot,string(d,"doorway")?.to_owned());check(doors.insert(key,d).is_none(),"duplicate instantiated doorway")?;}
    check(doors.len()==227,"missing selected doorway prefab")?;
    let mut mapping=BTreeMap::new();for(h,_)in self.physics.iter(){let id=*self.by_handle.get(&h.into_raw_parts().0).ok_or("foreign collider")?;
        check(mapping.insert(id,h).is_none(),"duplicate ECS collider")?}
    check(mapping.len()==self.collider_components.len(),"ownership discrepancy")?;
    let mut have=BTreeMap::<usize,BTreeSet<String>>::new();let mut disable=vec![];let mut preserved=0;
    for(&ent,c)in &self.collider_components{
        let slot=self.source_slot(c.owner).ok_or("missing collider owning tile")?;let prefab=&rooms[&slot].1;let t=&catalog["templates"][prefab];
        let go=t["mounted"][&c.source].as_str().ok_or("missing mounted source collider mapping")?;
        check(t["allEnabled"][&c.source]==go && have.entry(slot).or_default().insert(c.source.clone()),"duplicate or inconsistent collider owner")?;
        if mask.lookup(slot,prefab,go)?==State::Active{preserved+=1}else{disable.push((ent,mapping[&ent]))}
    }
    let mut missing=BTreeSet::new();
    for(&slot,(_,ref prefab))in &rooms{let t=&catalog["templates"][prefab];check(have[&slot].len()==t["mounted"].as_object().ok_or("missing mount table")?.len(),"incomplete mounted table")?;
        for (comp,go)in t["allEnabled"].as_object().ok_or("missing collider catalogue")?{if !have[&slot].contains(comp)&&mask.lookup(slot,prefab,go.as_str().ok_or("missing collider GO")?)?==State::Active{missing.insert((slot,comp.clone()));}}
    }
    let mut staged=vec![];let mut unique=BTreeSet::new();
    for row in vec(catalog,"extra")?{
        let slot=usize::try_from(int(row,"slot")?).map_err(fail)?;let(owner,room)=rooms.get(&slot).ok_or("supplement outside floor")?;let comp=string(row,"collider")?.to_owned();let shp=&catalog["shapes"][&comp];
        check(shp["collider"]==comp,"wrong collider identity")?;let prefab=string(row,"prefab")?;
        let doorway=match string(row,"kind")?{
            "tile"=>{check(row["doorway"].is_null()&&room==prefab&&missing.remove(&(slot,comp.clone())),"not a surviving missing collider")?;
                let expected=catalog["templates"][room]["allEnabled"][&comp].as_str().ok_or("no tile source binding")?;
                check(shp["owner"]==expected,"wrong activated collider GO")?;None},
            k@("blocker"|"connector")=>{let refid=string(row,"doorway")?.to_owned();let d=doors.get(&(slot,refid.clone())).ok_or("unknown new prefab")?;
                check(d["prefab"]==prefab&&d["kind"]==k&&vec(d,"active")?.contains(&shp["owner"]),"not an active instantiated doorway GO")?;Some(refid)},
            _=>return Err("unsupported geometry owner".into())
        };
        check(unique.insert((slot,doorway.clone(),comp.clone())),"duplicate new collider")?;
        let m:M4=serde_json::from_value(row["world"].clone()).map_err(fail)?;
        check(m[3]==[0.,0.,0.,1.]&&m.iter().flatten().all(|n|n.is_finite()&&n.abs()<1e6),"unsupported collider transform")?;
        let (geometry,shape)=match string(shp,"kind")?{
          "MeshCollider"=>{let id=string(shp,"geometry")?.to_owned();let g=&catalog["geometries"][&id];
            let pts:Vec<V3>=serde_json::from_value(g["vertices"].clone()).map_err(fail)?;let ix:Vec<[u32;3]>=serde_json::from_value(g["triangles"].clone()).map_err(fail)?;
            check((3..=128000).contains(&pts.len())&&!ix.is_empty()&&ix.len()<=128000&&pts.iter().flatten().all(|n|n.is_finite())&&ix.iter().flatten().all(|i|(*i as usize)<pts.len()),"invalid original supplemental mesh")?;
            (id,NativeShape::Mesh{points:pts,triangles:ix})},
          "BoxCollider"=>{let c:V3=serde_json::from_value(shp["center"].clone()).map_err(fail)?;let s:V3=serde_json::from_value(shp["size"].clone()).map_err(fail)?;
              check(c.iter().all(|v|v.is_finite())&&s.iter().all(|v|v.is_finite()&&*v>0.),"invalid supplemental box")?;("original-box".into(),NativeShape::Box{center:c,size:s})},
          _=>return Err("unsupported supplemental collider".into())
        };
        let layer:u8=int(shp,"layer")?.try_into().map_err(fail)?;check(layer<32,"invalid layer")?;
        let shape=Shape{id:comp.clone(),geometry,mask_layer:layer,is_trigger:shp["trigger"].as_bool().ok_or("missing trigger flag")?,local:m,shape};
        staged.push((slot,*owner,doorway,comp,shape.prepare(identity())?));
    }
    check(missing.is_empty()&&preserved==1696&&disable.len()==2049&&staged.len()==252,"unexpected/incomplete stock postgen physics")?;
    // Validation above is side-effect free. Nothing changes when a reference/mesh/pose is missing.
    let excluded:Vec<_>=disable.iter().map(|(id,_)|*id).collect();let set:BTreeSet<_>=excluded.iter().copied().collect();
    let max=self.tiles.keys().chain(self.collider_components.keys()).max().ok_or("empty floor")?.0;
    check((staged.len()as u64+max as u64)<u32::MAX as u64,"entity range overflow")?;
    for(_,h) in disable{self.physics[h].set_enabled(false)}
    self.probes.retain(|(id,_,_)|!set.contains(id));
    let mut added=vec![];for(index,(slot,owner,doorway,comp,p))in staged.into_iter().enumerate(){
        let id=Entity(max+1+index as u32);let mut component=p.component;component.owner=owner;
        let raw=self.physics.insert(p.collider).into_raw_parts().0;self.by_handle.insert(raw,id);self.collider_components.insert(id,component);
        self.probes.push((id,p.point,p.direction));added.push(AddedCollider{entity:id,slot,doorway,source:comp});
    }
    self.update_after_geometry();Ok(PostgenResult{preserved,excluded,added})
 }
}
