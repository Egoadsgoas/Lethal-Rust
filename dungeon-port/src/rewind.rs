//! The vanilla GenerateMainPath loop, keeping instantiated geometry out of the proxy stage.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoredDoorway {
    pub slot: usize,
    pub door: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rewind {
    pub failed_slot: usize,
    pub adjusted_j: usize,
    pub next_j: usize,
    pub removed_prefab: String,
    pub removed_bounds: Bounds,
    pub freed_predecessor: RestoredDoorway,
    pub freed_removed: RestoredDoorway,
    pub surviving_bounds: usize,
    pub surviving_connections: usize,
    pub consecutive_rewinds: usize,
    pub total_rewinds: usize,
    pub consumed_draws: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearBounds {
    pub attempt_index: usize,
    pub against_slot: usize,
    pub signed_margin_meters: f32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub slot: usize,
    pub depth: f32,
    pub queued: usize,
    pub attempts: usize,
    pub failed_overlap_checks: usize,
    pub near_bounds: Option<NearBounds>,
    pub accepted_prefab: Option<String>,
    pub previous_door: Option<String>,
    pub incoming_door: Option<String>,
    pub consumed_draws: u32,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MainPathReplay {
    pub flow: String,
    pub scope: &'static str,
    pub dungeon_seed: i32,
    pub placements: Vec<Placement>,
    pub steps: Vec<Step>,
    pub rewinds: Vec<Rewind>,
    pub stop_reason: &'static str,
    pub consumed_draws: u32,
    pub next_draw: f64,
    pub next_draw_bits: u64,
}

#[derive(Default)]
struct RetryCounts {
    local: usize,
    total: usize,
}
impl RetryCounts {
    fn on_success(&mut self) {
        self.local = 0;
    }
    fn on_failure(&mut self, slot: usize) -> bool {
        if slot <= 5 || self.local >= 5 || self.total >= 20 {
            return false;
        }
        self.local += 1;
        self.total += 1;
        true
    }
}

struct ProxyGraph {
    // AllTiles/MainPathTiles and collision membership are the same in this no-injection pre-branch scope.
    // Taking the tail from this Vec removes its proxy bounds from next_proxy's collision search as well.
    placements: Vec<Placement>,
    connections: BTreeMap<RestoredDoorway, RestoredDoorway>,
}
impl ProxyGraph {
    fn add(&mut self, item: Placement) -> F<()> {
        check(
            item.slot == self.placements.len(),
            "non-contiguous original proxy graph",
        )?;
        if item.slot > 0 {
            let (a, b) = Self::edge(&item)?;
            check(
                !self.connections.contains_key(&a) && !self.connections.contains_key(&b),
                "attempted to reuse a live original doorway",
            )?;
            self.connections.insert(a.clone(), b.clone());
            self.connections.insert(b, a);
        }
        self.placements.push(item);
        Ok(())
    }

    fn edge(item: &Placement) -> F<(RestoredDoorway, RestoredDoorway)> {
        Ok((
            RestoredDoorway {
                slot: item.slot.checked_sub(1).ok_or("no root connection")?,
                door: item
                    .previous_door
                    .clone()
                    .ok_or("missing previous original door")?,
            },
            RestoredDoorway {
                slot: item.slot,
                door: item
                    .incoming_door
                    .clone()
                    .ok_or("missing incoming original door")?,
            },
        ))
    }

    fn rewind(&mut self, failed_slot: usize, counts: &RetryCounts, rng: &Draws) -> F<Rewind> {
        check(
            failed_slot == self.placements.len() && failed_slot > 5,
            "invalid rewind position",
        )?;
        let item = self
            .placements
            .last()
            .ok_or("original main path has no previous tile")?;
        let (a, b) = Self::edge(item)?;
        check(
            self.connections.get(&a) == Some(&b)
                && self.connections.get(&b) == Some(&a)
                && self
                    .connections
                    .keys()
                    .filter(|end| end.slot == item.slot)
                    .count()
                    == 1,
            "original tail proxy is not a two-way terminal edge",
        )?;
        self.connections.remove(&a);
        self.connections.remove(&b);
        let gone = self
            .placements
            .pop()
            .ok_or("invalid original proxy removal")?;
        check(
            self.connections.len() == 2 * (self.placements.len() - 1),
            "stale original proxy connection after rewind",
        )?;
        Ok(Rewind {
            failed_slot,
            adjusted_j: failed_slot - 2,
            next_j: failed_slot - 1, // Original j -= 2 followed by the for-loop increment.
            removed_prefab: gone.prefab,
            removed_bounds: gone.proxy_bounds,
            freed_predecessor: a,
            freed_removed: b,
            surviving_bounds: self.placements.len(),
            surviving_connections: self.connections.len() / 2,
            consecutive_rewinds: counts.local,
            total_rewinds: counts.total,
            consumed_draws: rng.n, // Never alter RandomStream on this operation.
        })
    }
}
impl Factory {
    /// Source-backed vanilla Factory main path, including the native local rewind gate.
    /// No injected hooks, scene meshes, branches or whole-dungeon retry; reports the retry boundary.
    pub fn replay_proxy_main_path(&self, plan: &MainPathPlan) -> F<MainPathReplay> {
        check(
            (6..=32).contains(&plan.slots.len())
                && plan.flow == FLOW
                && plan.target_length == plan.slots.len() as i32
                && plan.slots.iter().enumerate().all(|(j, s)| {
                    j == s.slot && s.normalized_depth == j as f32 / (plan.slots.len() - 1) as f32
                }),
            "source main path depth must use the exact vanilla placementSlots count",
        )?;
        self.validate_proxy_collision_settings()?;
        let (initial, mut rng) = self.initial_proxy_state(plan)?;
        let mut graph = ProxyGraph {
            placements: Vec::new(),
            connections: BTreeMap::new(),
        };
        for item in initial {
            graph.add(item)?;
        }
        let flow = &self.flows[FLOW]["fields"];
        let mut cache = BTreeMap::new();
        let mut counts = RetryCounts::default();
        let mut steps = Vec::new();
        let mut rewinds = Vec::new();
        let mut slot = graph.placements.len();
        let mut stop_reason = "main-path proxy loop completed";
        while slot < plan.slots.len() {
            let (e, item) = self.next_proxy(
                flow,
                &plan.slots[slot],
                &graph.placements,
                &mut cache,
                &mut rng,
            )?;
            // Diagnostic confidence only. Never ease either authored collision threshold or
            // promote this source-proxy result to world geometry.
            let mut closest: Option<NearBounds> = None;
            for (attempt_index, attempt) in e.attempts.iter().enumerate() {
                for earlier in &graph.placements {
                    let threshold = if earlier.slot + 1 == slot { 0.01 } else { 0. };
                    let signed_margin_meters = attempt
                        .proxy_bounds
                        .native_axis_overlap(earlier.proxy_bounds)
                        .into_iter()
                        .reduce(f32::min)
                        .unwrap_or_default()
                        - threshold;
                    if signed_margin_meters.abs() <= 0.00005
                        && closest.as_ref().is_none_or(|n| {
                            signed_margin_meters.abs() < n.signed_margin_meters.abs()
                        })
                    {
                        closest = Some(NearBounds {
                            attempt_index,
                            against_slot: earlier.slot,
                            signed_margin_meters,
                        });
                    }
                }
            }
            steps.push(Step {
                near_bounds: closest,
                slot,
                depth: e.depth,
                queued: e.queued.len(),
                attempts: e.attempts.len(),
                failed_overlap_checks: e
                    .attempts
                    .iter()
                    .filter(|a| a.collision_with_slot.is_some())
                    .count(),
                accepted_prefab: item.as_ref().map(|p| p.prefab.clone()),
                previous_door: item.as_ref().and_then(|p| p.previous_door.clone()),
                incoming_door: item.as_ref().and_then(|p| p.incoming_door.clone()),
                consumed_draws: rng.n,
            });
            if let Some(item) = item {
                graph.add(item)?;
                counts.on_success();
                slot += 1;
            } else if counts.on_failure(slot) {
                let event = graph.rewind(slot, &counts, &rng)?;
                slot = event.next_j;
                rewinds.push(event);
            } else {
                stop_reason = "InnerGenerate retry requested (not executed)";
                break;
            }
        }
        // Peek only after the method-local replay ends; verifies the following draw without modifying a live stream.
        let consumed_draws = rng.n;
        let next_draw = rng.next();
        Ok(MainPathReplay {
            flow: plan.flow.clone(),
            scope: "isolated native Factory main-path proxies; no spawned rooms, branches or whole-dungeon retry",
            dungeon_seed: plan.dungeon_seed,
            placements: graph.placements,
            steps,
            rewinds,
            stop_reason,
            consumed_draws,
            next_draw,
            next_draw_bits: next_draw.to_bits(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_gate_strict_boundaries_and_success_reset() {
        let mut c = RetryCounts::default();
        for j in 0..=5 {
            assert!(!c.on_failure(j));
        }
        for _ in 0..5 {
            assert!(c.on_failure(6));
        }
        assert!(!c.on_failure(6));
        for _ in 0..3 {
            c.on_success();
            for _ in 0..5 {
                assert!(c.on_failure(6));
            }
        }
        assert_eq!(c.total, 20);
        c.on_success();
        assert_eq!(c.local, 0);
        assert!(!c.on_failure(7));
    }

    #[test]
    #[cfg(feature = "entry-oracle")]
    fn all_original_boundary_gate_vectors_match() {
        use std::{
            io::{BufRead, BufReader},
            path::Path,
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let rows = BufReader::new(
            std::fs::File::open(root.join("private/oracle/rewind.jsonl"))
                .expect("run verify-rewind.ps1"),
        );
        let (mut total, mut early_none) = (0, 0);
        for x in rows.lines() {
            let v: Value = serde_json::from_str(&x.unwrap()).unwrap();
            if v["kind"] != "gate" {
                continue;
            }
            let u = |k: &str| v[k].as_u64().unwrap() as usize;
            let (j, local, steps) = (u("slot"), u("local"), u("total"));
            let missing = v["isNull"].as_bool().unwrap();
            let mut r = RetryCounts {
                local,
                total: steps,
            };
            let got = if missing {
                r.on_failure(j)
            } else {
                r.on_success();
                false
            };
            assert_eq!(
                got,
                v["rewind"].as_bool().unwrap(),
                "{j}/{local}/{steps} missing={missing}"
            );
            if j <= 5 && missing {
                assert!(!got);
                early_none += 1;
            }
            total += 1;
        }
        assert_eq!((total, early_none), (7700, 924));
        println!("{total} independent original managed guards, including {early_none} null/early j<=5 cases");
    }
}
