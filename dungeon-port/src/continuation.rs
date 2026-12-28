//! Reusable unmodified-Factory ordered main-path prefix, bounded to verified source proxies.
//! Source main-path loop and bounded local rewind only. No injected tiles, scene instantiation, or whole-generation retry.
#[path = "rewind.rs"]
mod rewind;
use super::*;
use crate::entry::Slot;
pub use rewind::{MainPathReplay, NearBounds, RestoredDoorway, Rewind, Step};
use std::collections::BTreeMap;

#[path = "branches.rs"]
pub mod branches;

struct Selection<'a> {
    append_index: usize,
    archetype: Option<&'a str>,
    special_node: Option<&'a str>,
    rows: Vec<crate::entry::TileWeights>,
    normalized_depth: f32,
    on_main_path: bool,
    predecessor: &'a Placement,
    occupied_doors: &'a [&'a str],
    straightening_incoming: Option<&'a str>,
}

const Q_ID: Quat = [0., 0., 0., 1.];
const UP: Vec3 = [0., 1., 0.];
const FORWARD: Vec3 = [0., 0., 1.];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    pub slot: usize,
    pub prefab: String,
    pub tile: String,
    pub tile_set: String,
    pub position_local_to_root: Vec3,
    pub rotation_local_to_root: Quat,
    pub proxy_bounds: Bounds,
    pub world_socket_point_local_to_root: Vec3,
    pub source_socket: String,
    pub previous_door: Option<String>,
    pub incoming_door: Option<String>,
    pub consumed_draws: u32,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pair {
    pub prefab: String,
    pub tile_set: String,
    pub weight_row: usize,
    pub source_socket: String,
    pub previous_door: String,
    pub next_door: String,
    pub tile_weight: f32,
    pub doorway_weight: f32,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub pair: Pair,
    pub position_local_to_root: Vec3,
    pub rotation_local_to_root: Quat,
    pub proxy_bounds: Bounds,
    pub collision_with_slot: Option<usize>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Extension {
    pub slot: usize,
    pub depth: f32,
    pub weight_rows: Vec<String>,
    pub queued: Vec<Pair>,
    pub attempts: Vec<Attempt>,
    pub consumed_draws: u32,
    pub accepted: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefix {
    pub flow: String,
    pub scope: &'static str,
    pub dungeon_seed: i32,
    pub placements: Vec<Placement>,
    pub extensions: Vec<Extension>,
    pub stop_reason: &'static str,
}
#[derive(Clone)]
struct Candidate {
    row: usize,
    prev: Door,
    next: Door,
    tile_weight: f32,
    doorway_weight: f32,
}
fn original_proxy_bounds(t: &Value) -> F<Bounds> {
    let f = &t["tile"]["fields"];
    let stored = &f["placement"]["localBounds"];
    let cached = xyz(&stored["m_Extent"])?;
    if dot(cached, cached) > 0. {
        return bounds(t);
    }
    // Exact fallback from TileProxy -> Tile.HasValidBounds=false -> RecalculateBounds:
    // original CatwalkTile2x1 :8325 serializes zero cached bounds but a nonzero authored override.
    check(
        flag(f, "OverrideAutomaticTileBounds")?,
        "automatic renderer-derived Tile bounds are not extracted",
    )?;
    let b = &f["TileBoundsOverride"];
    let extents = xyz(&b["m_Extent"])?;
    check(
        extents.into_iter().all(|x| x > 0.),
        "original manual tile bounds are unusable",
    )?;
    Ok(Bounds {
        center: xyz(&b["m_Center"])?,
        extents,
    })
}

fn weighted_slot_order(weights: &[f32], rng: &mut Draws) -> F<Vec<usize>> {
    check(
        (1..=64).contains(&weights.len()) && weights.iter().all(|w| w.is_finite() && *w >= 0.),
        "unsupported source roulette weights",
    )?;
    let mut order = Vec::new();
    let mut remaining: Vec<usize> = (0..weights.len()).collect();
    for _ in 0..192 {
        if !remaining.iter().any(|&i| weights[i] > 0.) {
            return Ok(order);
        }
        let mut pick =
            (rng.next() * f64::from(remaining.iter().fold(0f32, |s, &v| s + weights[v]))) as f32;
        let found = remaining.iter().position(|&i| {
            let w = weights[i];
            if pick < w {
                true
            } else {
                pick -= w;
                false
            }
        });
        if let Some(ix) = found {
            order.push(remaining.remove(ix));
        }
    }
    Err("original roulette exceeded bounded replay".into())
}
fn compatible_doors(t: &Value) -> F<Vec<Door>> {
    let mut rows = Vec::new();
    for r in vec(t, "doors")? {
        let o = &r["original"];
        let a = vec(r, "ancestry")?;
        let [root, relative @ ..] = a.as_slice() else {
            return Err("missing original doorway hierarchy".into());
        };
        if !a.iter().all(|x| x["active_self"] == true) {
            continue;
        }
        check(
            a.len() <= 16
                && root["id"] == t["root_transform"]
                && root["game_object"] == t["prefab"]
                && xyz(&root["scale"])? == [1.; 3]
                && a.last()
                    .is_some_and(|x| x["game_object"] == o["gameObject"]),
            "unverified source doorway root hierarchy",
        )?;
        // TileProxy zeros root TR, reads instantiated Transform.position and Transform.rotation.
        // Scale affects translated child positions, but Transform.rotation composes quaternion only.
        let mut p = [0.; 3];
        let mut q = Q_ID;
        for x in relative.iter().rev() {
            let s = xyz(&x["scale"])?;
            let a = xyz(&x["position"])?;
            let r = xyzw(&x["rotation"])?;
            check(
                s.into_iter().all(|x| x.abs() > 1e-6),
                "degenerate original doorway ancestor scale",
            )?;
            p = add(a, rot(r, std::array::from_fn(|i| p[i] * s[i])));
            q = qmul(r, q);
        }
        let id = string(o, "id")?.to_owned();
        let socket = ptr(&o["fields"]["socket"])?.ok_or("missing source doorway socket")?;
        check(
            !rows.iter().any(|d: &Door| d.id == id),
            "non-unique original doorway",
        )?;
        rows.push(Door {
            id,
            socket,
            position: p,
            rotation: q,
        });
    }
    check(!rows.is_empty(), "no active original doorways")?;
    Ok(rows)
}
fn world_dir(p: &Placement, d: &Door, v: Vec3) -> Vec3 {
    rot(qmul(p.rotation_local_to_root, d.rotation), v)
}
fn world_pt(p: &Placement, d: &Door) -> Vec3 {
    add(
        p.position_local_to_root,
        rot(p.rotation_local_to_root, d.position),
    )
}
fn angle(a: Vec3, b: Vec3) -> f32 {
    let l = (dot(a, a) * dot(b, b)).sqrt();
    if l < 1e-15 {
        0.
    } else {
        (dot(a, b) / l).clamp(-1., 1.).acos().to_degrees()
    }
}
fn look(f: Vec3, u: Vec3) -> F<Quat> {
    let f = norm(f)?;
    let r = norm(cross(u, f))?;
    let y = cross(f, r);
    let sum = r[0] + y[1] + f[2];
    let q = if sum > 0. {
        let s = (sum + 1.).sqrt() * 2.;
        [
            (y[2] - f[1]) / s,
            (f[0] - r[2]) / s,
            (r[1] - y[0]) / s,
            0.25 * s,
        ]
    } else if r[0] >= y[1] && r[0] >= f[2] {
        let s = (1. + r[0] - y[1] - f[2]).sqrt() * 2.;
        [
            0.25 * s,
            (r[1] + y[0]) / s,
            (r[2] + f[0]) / s,
            (y[2] - f[1]) / s,
        ]
    } else if y[1] >= f[2] {
        let s = (1. + y[1] - r[0] - f[2]).sqrt() * 2.;
        [
            (r[1] + y[0]) / s,
            0.25 * s,
            (y[2] + f[1]) / s,
            (f[0] - r[2]) / s,
        ]
    } else {
        let s = (1. + f[2] - r[0] - y[1]).sqrt() * 2.;
        [
            (r[2] + f[0]) / s,
            (y[2] + f[1]) / s,
            0.25 * s,
            (r[1] - y[0]) / s,
        ]
    };
    check(
        q.into_iter().all(f32::is_finite),
        "nonfinite original PositionBySocket",
    )?;
    Ok(q)
}
fn connect_pose(prev: &Placement, c: &Candidate) -> F<(Vec3, Quat)> {
    let q = qmul(
        look(
            scale(world_dir(prev, &c.prev, FORWARD), -1.),
            world_dir(prev, &c.prev, UP),
        )?,
        qinv(c.next.rotation),
    );
    Ok((sub(world_pt(prev, &c.prev), rot(q, c.next.position)), q))
}
fn cpair(c: &Candidate, rows: &[crate::entry::TileWeights]) -> Pair {
    let w = &rows[c.row];
    Pair {
        prefab: w.prefab.clone(),
        tile_set: w.tile_set.clone(),
        weight_row: c.row,
        source_socket: c.next.socket.clone(),
        previous_door: c.prev.id.clone(),
        next_door: c.next.id.clone(),
        tile_weight: c.tile_weight,
        doorway_weight: c.doorway_weight,
    }
}
impl Factory {
    /// Bounded vanilla main-path append with the original authored candidate queues and proxy bounds.
    /// No later room is fabricated when all pairs collide: native backtracking/retry remains separate.
    pub fn plan_proxy_prefix(&self, plan: &MainPathPlan, limit: usize) -> F<Prefix> {
        check(
            (3..=32).contains(&limit) && limit <= plan.slots.len() && plan.flow == FLOW,
            "only a bounded original Factory main-path prefix is supported",
        )?;
        let (placements, mut rng) = self.initial_proxy_state(plan)?;
        let mut result = Prefix {
            flow: plan.flow.clone(),
            scope: "authored Factory native proxy choices and bounds in initial isolated scope; no room meshes/backtracking/branches",
            dungeon_seed: plan.dungeon_seed,
            placements,
            extensions: Vec::new(),
            stop_reason: "bound reached",
        };
        let flow = &self.flows[FLOW]["fields"];
        let mut templates = BTreeMap::new();
        self.validate_proxy_collision_settings()?;
        for slot in plan.slots.iter().take(limit).skip(2) {
            let next = self.next_proxy(flow, slot, &result.placements, &mut templates, &mut rng)?;
            let commit = next.1;
            result.extensions.push(next.0);
            let Some(p) = commit else {
                result.stop_reason = "native exhausted all pairs; retry/backtracking out of scope";
                break;
            };
            result.placements.push(p);
        }
        Ok(result)
    }
    fn initial_proxy_state(&self, plan: &MainPathPlan) -> F<(Vec<Placement>, Draws)> {
        let old = self.propose_second(plan)?;
        check(
            !old.predecessor_blocks && old.checks_other_dungeons,
            "unrecognized initial native placement or collision scope",
        )?;
        let src = &self.tiles[PREDECESSOR];
        let d = compatible_doors(src)?;
        let [connector] = d.as_slice() else {
            return Err("wrong original first connector".into());
        };
        let second = &self.tiles[&old.prefab];
        let d2 = compatible_doors(second)?;
        let attached = d2
            .iter()
            .find(|x| x.id == old.next_door)
            .ok_or("missing source connected StartRoom socket")?;
        let root_pose = Placement {
            slot: 0,
            prefab: PREDECESSOR.into(),
            tile: plan.entry_pair.tile_component.clone(),
            tile_set: plan.entry_pair.tile_set.clone(),
            position_local_to_root: [0.; 3],
            rotation_local_to_root: Q_ID,
            proxy_bounds: old.previous_proxy_bounds,
            world_socket_point_local_to_root: connector.position,
            source_socket: connector.socket.clone(),
            previous_door: None,
            incoming_door: None,
            consumed_draws: plan.entry_pair.consumed_draws,
        };
        let start = Placement {
            slot: 1,
            prefab: old.prefab,
            tile: old.tile,
            tile_set: old.tile_set,
            position_local_to_root: old.position_local_to_root,
            rotation_local_to_root: old.rotation_local_to_root,
            proxy_bounds: old.proposed_proxy_bounds,
            world_socket_point_local_to_root: connector.position,
            source_socket: attached.socket.clone(),
            previous_door: Some(old.previous_door),
            incoming_door: Some(old.next_door),
            consumed_draws: old.consumed_draws,
        };
        let mut rng = Draws {
            r: ExplicitLevelRandom::new(plan.dungeon_seed),
            n: 0,
        };
        for _ in 0..old.consumed_draws {
            let _ = rng.next();
        }
        Ok((vec![root_pose, start], rng))
    }
    fn validate_proxy_collision_settings(&self) -> F<()> {
        let settings = &self.native_collision_settings;
        check(
            !flag(settings, "DisallowOverhangs")?
                && flag(settings, "AvoidCollisionsWithOtherDungeons")?
                && num(settings, "Padding")? == 0.
                && num(settings, "OverlapThreshold")? == 0.01,
            "unverified native room collision settings",
        )
    }
    fn next_proxy(
        &self,
        flow: &Value,
        slot: &Slot,
        placed: &[Placement],
        cache: &mut BTreeMap<String, Vec<Door>>,
        rng: &mut Draws,
    ) -> F<(Extension, Option<Placement>)> {
        let prev = placed.last().ok_or("missing original predecessor")?;
        check(
            slot.slot == prev.slot + 1 && slot.slot == placed.len(),
            "unsupported non-append placement",
        )?;
        let incoming = prev
            .incoming_door
            .as_deref()
            .ok_or("previous original doorway was not connected")?;
        self.evaluate_pairs(
            flow,
            Selection {
                append_index: slot.slot,
                archetype: slot.placed_archetype.as_deref(),
                special_node: slot.special_node.as_deref(),
                rows: self.ordered_candidates(slot)?,
                normalized_depth: slot.normalized_depth,
                on_main_path: true,
                predecessor: prev,
                occupied_doors: &[incoming],
                straightening_incoming: Some(incoming),
            },
            placed,
            cache,
            rng,
        )
    }

    fn evaluate_pairs(
        &self,
        flow: &Value,
        selection: Selection<'_>,
        placed: &[Placement],
        cache: &mut BTreeMap<String, Vec<Door>>,
        rng: &mut Draws,
    ) -> F<(Extension, Option<Placement>)> {
        let Selection {
            append_index,
            archetype,
            special_node,
            rows,
            normalized_depth,
            on_main_path,
            predecessor: prev,
            occupied_doors,
            straightening_incoming,
        } = selection;
        let previous = &self.tiles[&prev.prefab];
        let previous_doors = compatible_doors(previous)?;
        check(
            occupied_doors
                .iter()
                .all(|d| previous_doors.iter().any(|x| x.id == *d)),
            "connected original doorway not in authored prefab",
        )?;
        let pf = &previous["tile"]["fields"];
        let exits = ids(pf, "Exits")?;
        let unused = previous_doors
            .iter()
            .filter(|x| !occupied_doors.contains(&x.id.as_str()))
            .collect::<Vec<_>>();
        let has_exit = unused.iter().any(|x| exits.contains(&x.id));
        let weights = rows
            .iter()
            .map(|w| {
                let base = if on_main_path {
                    w.main_path_weight
                } else {
                    w.branch_path_weight
                };
                Ok(base * curve(&w.raw_depth_weight_curve, normalized_depth)?)
            })
            .collect::<F<Vec<_>>>()?;
        let order = weighted_slot_order(&weights, rng)?;
        let global = &flow["GlobalStraighteningSettings"];
        let straight = if let Some(archetype) = archetype {
            &self
                .archetypes
                .get(archetype)
                .ok_or("missing original used archetype")?["fields"]["StraighteningSettings"]
        } else {
            let label = special_node.ok_or("missing original graph special node")?;
            &vec(flow, "Nodes")?
                .iter()
                .find(|n| n["Label"] == label)
                .ok_or("missing original graph node")?["StraighteningSettings"]
        };
        let (override_key, enabled_key) = if on_main_path {
            ("OverrideCanStraightenMainPath", "CanStraightenMainPath")
        } else {
            (
                "OverrideCanStraightenBranchPaths",
                "CanStraightenBranchPaths",
            )
        };
        let enabled = if flag(straight, override_key)? {
            if special_node.is_some() {
                on_main_path
            } else {
                flag(straight, enabled_key)?
            }
        } else {
            flag(global, enabled_key)?
        };
        let probability = if flag(straight, "OverrideStraightenChance")? {
            num(straight, "StraightenChance")?
        } else {
            num(global, "StraightenChance")?
        };
        let rng_selected_straighten = enabled && rng.next() < f64::from(probability);
        let direction = if rng_selected_straighten {
            straightening_incoming
                .and_then(|id| previous_doors.iter().find(|d| d.id == id))
                .map(|incoming| scale(world_dir(prev, incoming, FORWARD), -1.))
        } else {
            None
        };
        let mut queue = Vec::new();
        for door in unused {
            if has_exit && !exits.contains(&door.id) {
                continue;
            }
            let heading = world_dir(prev, door, FORWARD);
            for (ix, c) in rows.iter().enumerate() {
                let Some(rank) = order.iter().position(|x| *x == ix) else {
                    continue;
                };
                let mesh = &self.tiles[&c.prefab];
                let tf = &mesh["tile"]["fields"];
                let allowed = match int(tf, "RepeatMode")? {
                    0 => true,
                    1 => c.prefab != prev.prefab,
                    2 => !placed.iter().any(|p| p.prefab == c.prefab),
                    _ => return Err("unknown original repeat policy".into()),
                };
                if !allowed || !tags_match(flow, previous, mesh)? {
                    continue;
                }
                let n_ent = ids(tf, "Entrances")?;
                let n_exit = ids(tf, "Exits")?;
                if !cache.contains_key(&c.prefab) {
                    cache.insert(c.prefab.clone(), compatible_doors(mesh)?);
                }
                for next in &cache[&c.prefab] {
                    if next.socket != door.socket
                        || !n_ent.is_empty() && !n_ent.contains(&next.id)
                        || n_exit.len() == 1 && n_exit[0] == next.id
                    {
                        continue;
                    }
                    // Managed IsValidDoorwayPairing limits vertical pairs, and all poses when the
                    // next prefab forbids rotation. Ordinary rotatable horizontal poses proceed.
                    let opposite = if angle(heading, UP) < 1. {
                        Some(scale(UP, -1.))
                    } else if angle(heading, scale(UP, -1.)) < 1. {
                        Some(UP)
                    } else if !flag(tf, "AllowRotation")? {
                        Some(scale(heading, -1.))
                    } else {
                        None
                    };
                    if opposite.is_some_and(|a| angle(a, rot(next.rotation, FORWARD)) > 1.) {
                        continue;
                    }
                    let random = rng.next() as f32;
                    let directional = direction.is_none_or(|d| dot(d, heading) >= 0.99);
                    if random > 0. && directional {
                        queue.push(Candidate {
                            row: ix,
                            prev: door.clone(),
                            next: next.clone(),
                            tile_weight: (order.len() - rank) as f32,
                            doorway_weight: random,
                        });
                    }
                }
            }
        }
        queue.sort_by(|a, b| {
            b.tile_weight
                .total_cmp(&a.tile_weight)
                .then_with(|| b.doorway_weight.total_cmp(&a.doorway_weight))
        });
        check(
            !queue.windows(2).any(|p| {
                p[0].tile_weight == p[1].tile_weight && p[0].doorway_weight == p[1].doorway_weight
            }),
            "equal native pair order needs original introsort replay",
        )?;
        let mut record = Extension {
            slot: append_index,
            depth: normalized_depth,
            weight_rows: order
                .iter()
                .map(|&i| format!("{}|{}|{i}", rows[i].tile_set, rows[i].prefab))
                .collect(),
            queued: queue.iter().map(|c| cpair(c, &rows)).collect(),
            attempts: Vec::new(),
            consumed_draws: rng.n,
            accepted: false,
        };
        for c in queue {
            let item = &rows[c.row];
            let mesh = &self.tiles[&item.prefab];
            let (pos, rot) = connect_pose(prev, &c)?;
            let b = original_proxy_bounds(mesh)?.transformed_like_tile_proxy(pos, rot);
            // Original managed overlap uses next-vs-predecessor with 0.01 tolerance, then other tiles with 0.
            // Source broadphase ordering of other overlapping bounds doesn't alter reject/accept; output records
            // the earliest source index as diagnostic, not native broadphase visitation order.
            let blocks = |p: &Placement, limit: f32| {
                b.native_axis_overlap(p.proxy_bounds)
                    .into_iter()
                    .reduce(f32::min)
                    .unwrap_or(0.)
                    > limit
            };
            let block = if blocks(prev, 0.01) {
                Some(prev.slot)
            } else {
                placed
                    .iter()
                    .find(|p| p.slot != prev.slot && blocks(p, 0.))
                    .map(|p| p.slot)
            };
            let pair = cpair(&c, &rows);
            record.attempts.push(Attempt {
                pair: pair.clone(),
                position_local_to_root: pos,
                rotation_local_to_root: rot,
                proxy_bounds: b,
                collision_with_slot: block,
            });
            if block.is_none() {
                record.accepted = true;
                let out = Placement {
                    slot: append_index,
                    prefab: pair.prefab,
                    tile: string(&mesh["tile"], "id")?.into(),
                    tile_set: pair.tile_set,
                    position_local_to_root: pos,
                    rotation_local_to_root: rot,
                    proxy_bounds: b,
                    world_socket_point_local_to_root: world_pt(prev, &c.prev),
                    source_socket: c.next.socket,
                    previous_door: Some(c.prev.id),
                    incoming_door: Some(c.next.id),
                    consumed_draws: rng.n,
                };
                return Ok((record, Some(out)));
            }
        }
        Ok((record, None))
    }
}
