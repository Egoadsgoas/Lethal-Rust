//! Original Factory BranchCountHelper.Local and the first real GenerateBranchPaths request.
use super::*;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    pub main_slot: usize,
    pub original_tile: String,
    pub archetype: Option<String>,
    pub authored_branch_count_range: Option<[i32; 2]>,
    pub rolled_branch_count: Option<i32>,
    pub unused_doors: Vec<String>,
    pub branch_count: usize,
    pub consumed_draws: u32,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstBranch {
    pub branch_id: usize,
    pub main_slot: usize,
    pub original_archetype: String,
    pub authored_depth_range: [i32; 2],
    pub planned_depth: i32,
    pub depth_draw: u32,
    pub branch_depth: usize,
    pub normalized_depth: f32,
    pub tilesets: Vec<String>,
    pub proposed: Extension,
    pub accepted: Option<Placement>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchPlan {
    pub scope: &'static str,
    pub dungeon_seed: i32,
    pub main_draws: u32,
    pub assignment_draws: u32,
    pub main_path_budgets: Vec<Budget>,
    pub first_branch: Option<FirstBranch>,
    pub consumed_draws: u32,
    pub next_draw_bits: u64,
}

fn int_range(r: &Value, name: &str) -> F<[i32; 2]> {
    let a = int(&r[name], "Min")?;
    let b = int(&r[name], "Max")?;
    check(
        (0..=32).contains(&a) && (0..=32).contains(&b),
        "unbounded authored branch count or depth",
    )?;
    Ok([a, b])
}
fn range_draw(r: [i32; 2], rng: &mut Draws) -> i32 {
    // IntRange corrects a reversed upper bound and consumes one RNG draw even for [x,x].
    rng.range(r[0], r[1].max(r[0]) + 1)
}

impl Factory {
    // Share original main-path and post-budget RNG cursor. Never re-seed per branch.
    fn prepare_branches(&self, plan: &MainPathPlan) -> F<(MainPathReplay, Vec<Budget>, Vec<Vec<String>>, Draws)> {
        let flow = &self.flows[FLOW]["fields"];
        check(
            int(flow, "BranchMode")? == 0,
            "Factory source isn't Local BranchMode",
        )?;
        let main = self.replay_proxy_main_path(plan)?;
        let placed = &main.placements;
        check(
            main.stop_reason == "main-path proxy loop completed"
                && placed.len() == plan.slots.len(),
            "vanilla main-path not completed; whole-generation retry is separate",
        )?;
        let mut rng = Draws {
            r: ExplicitLevelRandom::new(plan.dungeon_seed),
            n: 0,
        };
        for _ in 0..main.consumed_draws {
            let _ = rng.next();
        }
        let mut budgets = Vec::new();
        let mut occupied = Vec::new();
        for (i, room) in placed.iter().enumerate() {
            let slot = &plan.slots[i];
            let used = [
                room.incoming_door.as_deref(),
                placed
                    .get(i + 1)
                    .and_then(|next| next.previous_door.as_deref()),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
            let doors = compatible_doors(&self.tiles[&room.prefab])?;
            check(
                used.iter().all(|d| doors.iter().any(|o| o.id == *d))
                    && !used.windows(2).any(|p| p[0] == p[1]),
                "original main-path branch budget received invalid doorway ownership",
            )?;
            let free = doors
                .into_iter()
                .filter(|d| !used.contains(&d.id.as_str()))
                .map(|d| d.id)
                .collect::<Vec<_>>();
            let rng_range = if let Some(id) = slot.placed_archetype.as_deref() {
                let arc = self
                    .archetypes
                    .get(id)
                    .ok_or("unresolved original branch archetype")?;
                Some(int_range(&arc["fields"], "BranchCount")?)
            } else {
                // Source GraphNodes do not attach Archetype just because a graph line crosses them.
                check(
                    slot.special_node.is_some(),
                    "unrecognized archetype-less main slot",
                )?;
                None
            };
            let rolled = rng_range.map(|r| range_draw(r, &mut rng));
            let branch_count = rolled.map_or(0, |n| free.len().min(n as usize));
            budgets.push(Budget {
                main_slot: i,
                original_tile: room.prefab.clone(),
                archetype: slot.placed_archetype.clone(),
                authored_branch_count_range: rng_range,
                rolled_branch_count: rolled,
                unused_doors: free,
                branch_count,
                consumed_draws: rng.n,
            });
            occupied.push(used.into_iter().map(str::to_owned).collect());
        }
        Ok((main,budgets,occupied,rng))
    }
    /// Local vanilla Factory branch budget and the single first requested proxy placement.
    /// No later branch cap/loop/pruning, whole-dungeon retry, scene geometry or ready/live game claim.
    pub fn first_branch_proxy(&self, plan: &MainPathPlan) -> F<BranchPlan> {
        let (main,budgets,occupied,mut rng)=self.prepare_branches(plan)?;
        let flow=&self.flows[FLOW]["fields"];
        let placed=&main.placements;
        let assignment_draws = rng.n;
        let first = if let Some(budget) = budgets.iter().find(|b| b.branch_count > 0) {
            let anchor = budget.main_slot;
            let source = budget
                .archetype
                .as_deref()
                .ok_or("unexpected branch from original graph node")?;
            let arc = &self.archetypes[source]["fields"];
            let depth_range = int_range(arc, "BranchingDepth")?;
            let depth = range_draw(depth_range, &mut rng);
            check(
                depth > 1,
                "original zero/one-depth branch needs cap precedence replay",
            )?;
            let depth_draw = rng.n;
            let normal = ids(arc, "TileSets")?;
            let mut start = ids(arc, "BranchStartTileSets")?;
            let valid = start
                .iter()
                .map(|id| {
                    let s = self
                        .sets
                        .get(id)
                        .ok_or("unresolved original start tileset PPtr")?;
                    Ok(!vec(&s["fields"]["TileWeights"], "Weights")?.is_empty())
                })
                .collect::<F<Vec<_>>>()?
                .into_iter()
                .any(|x| x);
            let tile_sets = if valid {
                match int(arc, "BranchStartType")? {
                    0 => start,
                    1 => {
                        let mut rows = normal;
                        rows.append(&mut start);
                        rows
                    }
                    _ => return Err("unknown original BranchCapType".into()),
                }
            } else {
                normal
            };
            let mut descriptor = plan.slots[anchor].clone();
            descriptor.tile_sets = tile_sets.clone();
            let rows = self.ordered_candidates(&descriptor)?;
            let mut unique = std::collections::BTreeSet::new();
            check(
                rows.iter().all(|r| unique.insert((&r.tile_set, &r.prefab))),
                "duplicate original branch row identity needs source alias replay",
            )?;
            // Original BranchDepth >1 => j=0 normalizes to 0; previous placement is a main-path tile,
            // so the source CalculateCurrentPathDirection returns null even after its probability draw.
            let (proposed, accepted) = self.evaluate_pairs(
                flow,
                Selection {
                    append_index: placed.len(),
                    archetype: Some(source),
                    special_node: None,
                    rows,
                    normalized_depth: 0.,
                    on_main_path: false,
                    predecessor: &placed[anchor],
                    occupied_doors: &occupied[anchor].iter().map(String::as_str).collect::<Vec<_>>(),
                    straightening_incoming: None,
                },
                placed,
                &mut BTreeMap::new(),
                &mut rng,
            )?;
            Some(FirstBranch {
                branch_id: 0,
                main_slot: anchor,
                original_archetype: source.into(),
                authored_depth_range: depth_range,
                planned_depth: depth,
                depth_draw,
                branch_depth: 0,
                normalized_depth: 0.,
                tilesets: tile_sets,
                proposed,
                accepted,
            })
        } else {
            None
        };
        let consumed_draws = rng.n;
        let next_draw_bits = rng.next().to_bits();
        Ok(BranchPlan {
            scope: "original Local BranchCountHelper and first GenerateBranchPaths placement only",
            dungeon_seed: plan.dungeon_seed,
            main_draws: main.consumed_draws,
            assignment_draws,
            main_path_budgets: budgets,
            first_branch: first,
            consumed_draws,
            next_draw_bits,
        })
    }
}

#[path = "branch_pass.rs"]
pub mod pass;

#[path = "finalize_proxy.rs"]
pub mod final_proxy;
