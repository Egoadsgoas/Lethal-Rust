//! Vanilla Factory's two proxy passes immediately before FromProxy. Never creates scene entities.
use super::pass::BranchPass;
use super::*;
use std::collections::{BTreeMap as Map, BTreeSet as Set};

#[derive(Debug,Clone,PartialEq,Eq,Serialize)]
#[serde(rename_all="camelCase")]
pub struct Edge { pub a:usize,pub a_door:String,pub b:usize,pub b_door:String }
#[derive(Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub struct EndTrace {
    pub removed:Vec<usize>,pub survivors:Vec<usize>,pub connections:Vec<Edge>,
    pub overlap_links:Vec<Edge>,pub consumed_draws:u32,pub next_draw_bits:u64,
}
/// Only survivors in source AllTiles order, not Unity InstanceIDs, placed geometry or scene objects.
pub struct MatchedFinalProxies {plan:MainPathPlan,map_seed:i32,rooms:Vec<CertifiedProxy>,pub(crate) overlaps:Vec<(Edge,String)>}
pub struct CertifiedProxy {
    pub(crate) placement:Placement,pub(crate) parent:Option<usize>,pub(crate) main_depth:usize,pub(crate) branch:bool,
}
impl MatchedFinalProxies {
    pub fn map_seed(&self)->i32{self.map_seed}
    pub fn matches_plan(&self,plan:&MainPathPlan)->bool{&self.plan==plan}
    pub fn iter(&self)->impl Iterator<Item=(usize,&str)> {self.rooms.iter().map(|r|(r.placement.slot,r.placement.prefab.as_str()))}
    pub fn room(&self,slot:usize)->Option<&CertifiedProxy>{self.rooms.iter().find(|r|r.placement.slot==slot)}
}
impl CertifiedProxy {
    pub fn placement(&self)->&Placement{&self.placement}
    pub fn parent_slot(&self)->Option<usize>{self.parent}
    pub fn path_depth(&self)->usize{self.main_depth}
    pub fn is_branch(&self)->bool{self.branch}
}
#[derive(Clone)]
struct Port {slot:usize,id:String,socket:String,point:Vec3,cell:[i32;3],chance:Option<f32>}
fn probability(v:&Value,key:&str)->F<f32>{
    let n=num(v,key)?;check(n.is_finite() && (0.0..=1.0).contains(&n),"invalid original door connection probability")?; Ok(n)
}
impl Factory {
    /// Rebuild the main and branch tree from genuine placements, never synthesize missing rooms.
    /// No injection/custom connection delegate/section restriction is implemented here.
    fn final_proxy_trace(&self,plan:&MainPathPlan,pass:&BranchPass)->F<(EndTrace,Vec<Placement>)>{
        let flow=&self.flows[FLOW]["fields"];
        check(vec(flow,"TileInjectionRules")?.is_empty() && !flag(flow,"RestrictConnectionToSameSection")?,
            "postprocess unavailable for injection/section-restricted profiles")?;
        let mut places=self.replay_proxy_main_path(plan)?.placements;
        check(!places.is_empty() && places.len()==pass.main_count,"inconsistent main proxy path")?;
        let mut parent=vec![None;places.len()]; let mut depth=vec![0usize;places.len()];
        for (i,p) in places.iter().enumerate(){check(p.slot==i,"invalid main identity")?;if i>0 {parent[i]=Some(i-1);}}
        for r in &pass.requests {if let Some(p)=&r.accepted {
            check(p.slot==places.len() && r.parent<p.slot && (r.j==0 && r.parent<pass.main_count ||
                r.parent>=pass.main_count && r.j==depth[r.parent]+1),"invalid accepted branch topology")?;
            parent.push(Some(r.parent)); depth.push(r.j); places.push(p.clone());
        }}
        check(places.len()==pass.total_count,"missing proxy room")?;
        let mut edges=Vec::new();
        for p in &places[1..]{
            let i=p.slot;
            edges.push(Edge{a:parent[i].ok_or("parent")?,b:i,a_door:p.previous_door.clone().ok_or("missing previous doorway")?,b_door:p.incoming_door.clone().ok_or("missing incoming doorway")?});
        }
        let mut alive=vec![true;places.len()];
        let prune: Set<i32>=vec(flow,"BranchPruneTags")?.iter().map(|t|int(t,"id")).collect::<F<_>>()?;
        let mut removed=Vec::new();
        if !prune.is_empty() {
            let mode=int(flow,"BranchTagPruneMode")?;
            // This dataset has mode zero (AnyTagPresent). Refuse unsupported enum cases.
            check(mode==0,"unverified prune enum")?;
            let mut has_deeper=vec![false;places.len()];
            for e in &edges {if depth[e.b]>depth[e.a]{has_deeper[e.a]=true;} if depth[e.a]>depth[e.b]{has_deeper[e.b]=true;}}
            let mut stack:Vec<usize>=(pass.main_count..places.len()).filter(|&i|!has_deeper[i]).collect();
            while let Some(i)=stack.pop(){
                check(alive[i] && i>=pass.main_count,"invalid branch leaf")?;
                if !tags(&self.tiles[&places[i].prefab])?.into_iter().any(|t|prune.contains(&t)){continue;}
                let p=parent[i].ok_or("unlinked branch leaf")?;
                check(p<pass.main_count || depth[p]<depth[i],"invalid prune parent depth")?;
                check(!edges.iter().any(|e|e.a==i && alive[e.b]),"unverified branch DAG topology")?;
                alive[i]=false;removed.push(i);
                if p>=pass.main_count{stack.push(p);}
            }
        }
        edges.retain(|e|alive[e.a]&&alive[e.b]);
        let mut occupied=Set::new();
        for e in &edges{
            check(occupied.insert((e.a,e.a_door.clone())) && occupied.insert((e.b,e.b_door.clone())),"duplicate mounted doorway")?;
        }
        let chance=probability(flow,"DoorwayConnectionChance")?;
        let mut free=Vec::new();let mut buckets:Map<[i32;3],Vec<usize>>=Map::new();
        for p in places.iter().filter(|p|alive[p.slot]){
            let source=&self.tiles[&p.prefab];let attr=&source["tile"]["fields"];
            let local=if flag(attr,"OverrideConnectionChance")?{Some(probability(attr,"ConnectionChance")?)}else{None};
            for d in compatible_doors(source)?{
                if occupied.contains(&(p.slot,d.id.clone())){continue;}
                let point=world_pt(p,&d);
                check(point.iter().all(|n|n.is_finite() && n.abs()<1e6),"doorway outside bounded Factory coordinates")?;
                let cell=point.map(|x|x.floor() as i32);
                buckets.entry(cell).or_default().push(free.len());
                free.push(Port{slot:p.slot,id:d.id,socket:d.socket,point,cell,chance:local});
            }
        }
        let mut rng=Draws{r:ExplicitLevelRandom::new(plan.dungeon_seed),n:0};
        for _ in 0..pass.consumed_draws {rng.next();}
        let mut processed=Set::new();let mut used=vec![false;free.len()];let mut overlap_links=Vec::new();
        // Order is the source traversal, not nearest-neighbour order: stable rooms, stable doors,
        // ascending dx/dy/dz with each bucket iterated in insertion order. Every chance>0 draws once.
        for (i,l) in free.iter().enumerate(){
            for dx in -1..=1 {for dy in -1..=1 {for dz in -1..=1 {
                let key=[l.cell[0]+dx,l.cell[1]+dy,l.cell[2]+dz];
                let Some(neighbors)=buckets.get(&key) else {continue};
                for &j in neighbors {
                    let r=&free[j];
                    if l.slot==r.slot || used[i] || used[j] || !processed.insert((i.min(j),i.max(j))){continue;}
                    let delta=sub(l.point,r.point);
                    if dot(delta,delta)>=1e-5 || l.socket!=r.socket ||
                        !tags_match(flow,&self.tiles[&places[l.slot].prefab],&self.tiles[&places[r.slot].prefab])? {continue;}
                    let roll=match(l.chance,r.chance){(Some(a),Some(b))=>a.min(b),(Some(a),None)|(None,Some(a))=>a,_=>chance};
                    if roll>0. && rng.next()<f64::from(roll) {
                        used[i]=true;used[j]=true;
                        overlap_links.push(Edge{a:l.slot,a_door:l.id.clone(),b:r.slot,b_door:r.id.clone()});
                    }
                }
            }}}
        }
        edges.extend(overlap_links.iter().cloned());
        let survivors=(0..places.len()).filter(|&i|alive[i]).collect();
        Ok((EndTrace{removed,survivors,connections:edges,overlap_links,consumed_draws:rng.n,next_draw_bits:rng.next().to_bits()},places))
    }
    /// Requires reference equality at both boundaries. An unverified seed cannot hand off rooms to later stages.
    pub fn checked_final_proxies(&self,plan:&MainPathPlan,branch_capture:&Value,final_capture:&Value)->F<(EndTrace,MatchedFinalProxies)>{
        let map_seed=branch_capture["mapSeed"].as_i64().and_then(|x|i32::try_from(x).ok()).ok_or("missing original map seed")?;
        check(branch_capture["dungeonSeed"].as_i64()==Some(i64::from(plan.dungeon_seed)) && branch_capture["mapSeed"]==final_capture["mapSeed"]
            && final_capture["dungeonSeed"].as_i64()==Some(i64::from(plan.dungeon_seed)),"reference seed mismatch")?;
        let pass=self.replay_branch_pass(plan)?;
        pass.check_managed_capture(branch_capture).map_err(|e|format!("unverified branch {:?} {}",e.request,e.field))?;
        let (trace,places)=self.final_proxy_trace(plan,&pass)?;
        let value=serde_json::to_value(&trace).map_err(|e|e.to_string())?;
        let reference=&final_capture["end"];
        for k in ["removed","survivors","connections","overlapLinks","consumedDraws","nextDrawBits"]{
            check(value[k]==reference[k],&format!("unverified post-branch {k}"))?;
        }
        let poses=final_capture["poses"].as_array().ok_or("missing managed survivor poses")?;
        check(poses.len()==trace.survivors.len(),"survivor pose count differs")?;
        let mut rooms=Vec::new();
        for (&slot,s) in trace.survivors.iter().zip(poses){
            let t=&places[slot];
            check(s["slot"].as_u64()==Some(slot as u64) && s["prefab"]==t.prefab && s["tile"]==t.tile,"survivor source identity differs")?;
            let a:[f32;3]=serde_json::from_value(s["pos"].clone()).map_err(|e|e.to_string())?;
            let b:[f32;4]=serde_json::from_value(s["rot"].clone()).map_err(|e|e.to_string())?;
            let sign=if b.iter().zip(t.rotation_local_to_root).map(|(v,w)|v*w).sum::<f32>()<0.{-1.}else{1.};
            check(a.iter().zip(t.position_local_to_root).all(|(v,w)|(v-w).abs()<=0.00005) &&
                  b.iter().zip(t.rotation_local_to_root).all(|(v,w)|(sign*v-w).abs()<=0.00005),"survivor transform differs")?;
            let (parent,main_depth,branch)=if slot<pass.main_count {(slot.checked_sub(1),slot,false)}else{
                let r=pass.requests.iter().find(|r|r.accepted.as_ref().is_some_and(|p|p.slot==slot)).ok_or("missing branch ancestry")?;
                (Some(r.parent),r.main_slot,true)
            };
            rooms.push(CertifiedProxy{placement:t.clone(),parent,main_depth,branch});
        }
        let mut overlaps=Vec::new();
        for link in &trace.overlap_links{
            let get=|slot:usize,d:&str|->F<Door>{compatible_doors(&self.tiles[&places[slot].prefab])?.into_iter().find(|f|f.id==d).ok_or("closure socket unknown".into())};
            let a=get(link.a,&link.a_door)?;let b=get(link.b,&link.b_door)?;
            check(a.socket==b.socket,"closure source socket differs")?;overlaps.push((link.clone(),a.socket));
        }
        let rooms=MatchedFinalProxies{plan:plan.clone(),map_seed,rooms,overlaps};
        Ok((trace,rooms))
    }
}
