//! Original GenerateBranchPaths replay on the native *proxy* graph, before pruning or instantiation.
use super::*;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub main_slot: usize, pub branch_id: usize, pub planned_depth: usize, pub j: usize,
    pub normalized_depth: f32, pub parent: usize, pub sets: Vec<String>,
    pub pairs: usize, pub attempts: usize, pub draws: u32,
    pub accepted: Option<Placement>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchPass {
    pub dungeon_seed: i32, pub main_count: usize, pub total_count: usize, pub budgets: Vec<Budget>,
    pub requests: Vec<Request>, pub consumed_draws: u32, pub next_draw_bits: u64,
}
impl Factory {
    fn branch_sets(&self, arc: &Value, j: usize, depth: usize) -> F<Vec<String>> {
        let normal = ids(arc, "TileSets")?;
        for (when, name, mode) in [(j == 0, "BranchStartTileSets", "BranchStartType"),
                                     (j + 1 == depth, "BranchCapTileSets", "BranchCapType")] {
            if !when {continue}
            let extra = ids(arc,name)?;
            let mut valid = false;
            for k in &extra {
                let set=self.sets.get(k).ok_or("unresolved original branch tile set")?;
                valid |= !vec(&set["fields"]["TileWeights"],"Weights")?.is_empty();
            }
            if valid {return match int(arc,mode)? {
                0=>Ok(extra),1=>Ok(normal.into_iter().chain(extra).collect()),
                _=>Err("unsupported branch tile set rule".into()),
            }}
        }
        Ok(normal)
    }
    /// Run until the last authored budget is exhausted. An unsuccessful AddTile ends this
    /// individual branch, not the generator. Returns no spawned GameObjects or loot items.
    pub fn replay_branch_pass(&self, plan:&MainPathPlan)->F<BranchPass>{
        self.branch_pass_observe(plan,|_,_,_|{})
    }
    /// Replays the normal generator, exposing scalar attempts only to the caller's read-only observer.
    /// No observer can mutate the candidate order, room table or RNG. Useful for real engine comparison.
    pub fn branch_pass_observe(&self,plan:&MainPathPlan,mut observe:impl FnMut(usize,&Extension,&[Placement]))->F<BranchPass>{
        let (main,budgets,mut occupied,mut rng)=self.prepare_branches(plan)?;
        let flow=&self.flows[FLOW]["fields"];
        let mut placed=main.placements;
        let main_count=placed.len();
        let mut requests=Vec::new();
        let mut cache=BTreeMap::new();
        let mut branch_id=0;
        for budget in &budgets {
            if budget.branch_count==0 {continue}
            let anchor=budget.main_slot;
            let source=budget.archetype.as_deref().ok_or("missing branch archetype")?;
            let arc=&self.archetypes[source]["fields"];
            let depth_range=int_range(arc,"BranchingDepth")?;
            for _ in 0..budget.branch_count {
                let depth=range_draw(depth_range,&mut rng) as usize;
                let mut parent=anchor;
                for j in 0..depth {
                    let sets=self.branch_sets(arc,j,depth)?;
                    let normalized=if depth<=1 {1.0} else {j as f32/(depth-1) as f32};
                    let mut descriptor=plan.slots[anchor].clone();
                    descriptor.tile_sets=sets.clone();
                    let rows=self.ordered_candidates(&descriptor)?;
                    let mut unique=std::collections::BTreeSet::new();
                    check(rows.iter().all(|r|unique.insert((&r.tile_set,&r.prefab))),"ambiguous repeated weight row in branch sets")?;
                    let used=occupied[parent].iter().map(String::as_str).collect::<Vec<_>>();
                    let prev=&placed[parent];
                    let (proposal,accepted)=self.evaluate_pairs(flow, Selection{
                        append_index:placed.len(),archetype:Some(source),special_node:None,rows,normalized_depth:normalized,
                        on_main_path:false,predecessor:prev,occupied_doors:&used,
                        straightening_incoming:if parent<main_count {None} else {prev.incoming_door.as_deref()},
                    },&placed,&mut cache,&mut rng)?;
                    observe(requests.len(),&proposal,&placed);
                    requests.push(Request{main_slot:anchor,branch_id,planned_depth:depth,j,normalized_depth:normalized,parent,
                        sets,pairs:proposal.queued.len(),attempts:proposal.attempts.len(),draws:rng.n,accepted:accepted.clone()});
                    let Some(child)=accepted else {break};
                    let exit=child.previous_door.as_ref().ok_or("unlinked branch origin")?;
                    let entry=child.incoming_door.as_ref().ok_or("unlinked branch destination")?;
                    check(!occupied[parent].contains(exit),"branch generator reused an occupied doorway")?;
                    occupied[parent].push(exit.clone());
                    occupied.push(vec![entry.clone()]);
                    parent=placed.len();
                    placed.push(child);
                }
                branch_id+=1;
            }
        }
        let draws=rng.n;
        Ok(BranchPass{dungeon_seed:plan.dungeon_seed,main_count,total_count:placed.len(),budgets,requests,consumed_draws:draws,next_draw_bits:rng.next().to_bits()})
    }
}

#[path = "branch_check.rs"]
pub mod check;
