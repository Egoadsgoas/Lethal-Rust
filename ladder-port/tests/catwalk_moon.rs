use lre_original_ladder_port::{
    entry_probe, entry_target, Catalogue, Endpoint, Frame, FrameEvent, Player, Press, PressKind,
    Probe, Rotation, Traversal, Vec3,
};
use lre_original_physics::{
    door::HangarDoorAnimation, CollisionFilter, PlayerCapsuleSpec, PointHit, ShipCollision,
    SweepHit, TriggerPolicy,
};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    path::{Path, PathBuf},
};

const DT: f32 = 1. / 60.;
const GAP: f32 = 0.002;
const UP: Vec3 = [0., 1., 0.];
const DOWN: Vec3 = [0., -1., 0.];
type Error = Box<dyn std::error::Error>;
type F<T> = Result<T, Error>;
fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn mul(a: Vec3, b: f32) -> Vec3 {
    a.map(|x| x * b)
}
fn norm(a: Vec3) -> f32 {
    a.iter().map(|x| x * x).sum::<f32>().sqrt()
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn rotate(q: Rotation, p: Vec3) -> Vec3 {
    let [x, y, z, w] = q.0;
    let v = [x, y, z];
    let a = cross(v, p);
    add(p, mul(add(mul(a, w), cross(v, a)), 2.))
}
fn jsonfile(path: &Path) -> F<Value> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}
fn camera_offset(file: &Path) -> F<Vec3> {
    let v = jsonfile(file)?;
    assert_eq!(v["player_controller"], "level3:6903");
    assert_eq!(v["character_controller"], "level3:4687");
    let xyz = |v: &Value| -> F<Vec3> {
        Ok([
            v["x"].as_f64().ok_or("missing x")? as f32,
            v["y"].as_f64().ok_or("missing y")? as f32,
            v["z"].as_f64().ok_or("missing z")? as f32,
        ])
    };
    let mut p = [0.; 3];
    for x in v["camera_trs_in_player"]
        .as_array()
        .ok_or("missing camera ancestry")?
        .iter()
        .rev()
    {
        let q = &x["localRotation"];
        let [a, b, c] = xyz(q)?;
        let q = Rotation([a, b, c, q["w"].as_f64().ok_or("missing w")? as f32]);
        let s = xyz(&x["localScale"])?;
        p = add(
            xyz(&x["localPosition"])?,
            rotate(q, std::array::from_fn(|i| p[i] * s[i])),
        );
    }
    Ok(p)
}
fn yaw(dir: Vec3) -> Rotation {
    let a = dir[0].atan2(dir[2]) / 2.;
    Rotation([0., a.sin(), 0., a.cos()])
}
struct Scene {
    ship: ShipCollision,
    moon: ShipCollision,
    player: PlayerCapsuleSpec,
    filters: [CollisionFilter<'static>; 2],
}
impl Scene {
    fn ray(&self, from: Vec3, to: Vec3, d: f32, f: CollisionFilter<'_>) -> F<Option<PointHit<'_>>> {
        let dir = sub(to, from);
        let a = self.ship.raycast(from, dir, d, f)?;
        let b = self.moon.raycast(from, dir, d, f)?;
        Ok(match (a, b) {
            (Some(a), Some(b)) => Some(if a.distance_m <= b.distance_m { a } else { b }),
            (a, b) => a.or(b),
        })
    }
    fn probe(&self, p: Probe) -> F<Option<PointHit<'_>>> {
        self.ray(
            p.from,
            p.to,
            norm(sub(p.from, p.to)),
            CollisionFilter {
                layer_mask: p.layer_mask,
                triggers: TriggerPolicy::Exclude,
                ..Default::default()
            },
        )
    }
    fn sweep(&self, p: Vec3, dir: Vec3, d: f32) -> F<Option<SweepHit<'_>>> {
        let a = self
            .ship
            .sweep_capsule(p, self.player.dimensions, dir, d, self.filters[0])?;
        let b = self
            .moon
            .sweep_capsule(p, self.player.dimensions, dir, d, self.filters[1])?;
        Ok(match (a, b) {
            (Some(a), Some(b)) => Some(if a.distance_m <= b.distance_m { a } else { b }),
            (a, b) => a.or(b),
        })
    }
    fn clear(&self, p: Vec3) -> F<bool> {
        Ok(self
            .ship
            .overlaps_capsule(p, self.player.dimensions, self.filters[0])?
            .is_empty()
            && self
                .moon
                .overlaps_capsule(p, self.player.dimensions, self.filters[1])?
                .is_empty())
    }
    fn ground(&self, center: Vec3, drop: f32) -> F<Option<(Vec3, String)>> {
        let Some(h) = self.sweep(center, DOWN, drop)? else {
            return Ok(None);
        };
        let p = add(center, mul(DOWN, (h.distance_m - GAP).max(0.)));
        if h.initial_penetration
            || h.collider_normal_world[1] < self.player.slope_limit_degrees.to_radians().cos()
            || !self.clear(p)?
        {
            return Ok(None);
        }
        Ok(Some((p, h.source.collider_id.clone())))
    }
    fn stride(&self, center: Vec3, dir: Vec3, d: f32) -> F<Option<(Vec3, String)>> {
        if self.sweep(center, dir, d)?.is_none() {
            if let Some(g) = self.ground(add(center, mul(dir, d)), 0.025)? {
                return Ok(Some(g));
            }
        }
        // Independent source-configured step bound; does not replace live locomotion.
        let rise = match self.sweep(center, UP, self.player.step_offset)? {
            Some(h) if h.initial_penetration => return Ok(None),
            Some(h) => (h.distance_m - GAP).max(0.),
            None => self.player.step_offset,
        };
        if rise <= GAP * 2. {
            return Ok(None);
        }
        let lifted = add(center, mul(UP, rise));
        if self.sweep(lifted, dir, d)?.is_some() {
            return Ok(None);
        }
        let maybe = self.ground(add(lifted, mul(dir, d)), rise + 0.025)?;
        Ok(maybe.filter(|(g, _)| (g[1] - center[1]).abs() <= self.player.step_offset + GAP))
    }
}
#[derive(Clone, Debug)]
struct Candidate {
    center: Vec3,
    path: Vec<Vec3>,
}
#[test]
#[ignore = "uses locally extracted ship/moon data and renderer's genuine catwalk replay"]
fn catwalk_short_ladder_6896_to_moon_terrain() -> F<()> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("original-port directory")?
        .to_owned();
    let assets = root.join("assets");
    let report = jsonfile(&root.join("renderer/private-output/client-exit-smoke.json"))?;
    let walk = &report["landed_exit_walk"];
    let recorded_eye: Vec3 = serde_json::from_value(walk["end_eye"].clone())?;
    let recorded_start: Vec3 = serde_json::from_value(walk["start_eye"].clone())?;
    let reached = walk["grounded_original_source_contacts"]
        .as_array()
        .ok_or("missing renderer catwalk replay")?;
    assert!(reached.iter().any(|id| id == "level3:4195"));
    let camera = camera_offset(&root.join("renderer/private-output/source-camera-6903.json"))?;
    let binding = jsonfile(&root.join("ship-walk/private-output/source-interaction.json"))?;
    assert_eq!(binding["player"], "level3:6903");
    let pick_d = binding["grabDistance"]
        .as_f64()
        .ok_or("missing original interaction reach")? as f32;
    let pick_filter = CollisionFilter {
        layer_mask: u32::try_from(
            binding["interactableObjectsMask"]
                .as_u64()
                .ok_or("missing picker mask")?,
        )?,
        triggers: TriggerPolicy::Include,
        ..Default::default()
    };
    let mut ship = ShipCollision::load(assets.join("ship-collision-fixture/manifest.json"))?;
    let door = HangarDoorAnimation::load(assets.join("original-ship-door-curves.json"))?;
    let (_, opened) = door.clip_range("ShipDoorOpen").ok_or("missing open")?;
    ship.apply_hangar_door_clip(&door, "ShipDoorOpen", opened)?;
    let moon = ShipCollision::load_experimentation(
        assets.join("experimentation-world-fixture/collision-manifest.json"),
    )?;
    let player = ship.original_player_capsule("level3:4687")?;
    let offset = [
        player.center_local.x,
        player.center_local.y,
        player.center_local.z,
    ];
    let filters = [
        ship.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)?,
        moon.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)?,
    ];
    let w = Scene {
        ship,
        moon,
        player,
        filters,
    };
    let original_yaw = yaw(sub(recorded_eye, recorded_start));
    let start = add(sub(recorded_eye, rotate(original_yaw, camera)), offset);
    assert!(w.clear(start)?);
    let initial = w
        .ground(start, 0.008)?
        .ok_or("true renderer endpoint has no supported capsule")?;
    assert_eq!(initial.1, "level3:4195");
    let c = Catalogue::load(assets.join("original-experimentation-traversal.json"))?;
    let mut ladder = Traversal::new(&c, "level3:6896", "level3:6903")?;
    let l = ladder.ladder.clone();
    let (pick, _) = w
        .ship
        .source(&l.collider_id)
        .ok_or("missing original ladder geometry")?;
    assert_eq!(pick.layer, 9);
    assert!(!pick.fields.trigger);
    let pick_center = pick.box_center().ok_or("expected box")?;
    let bounds = w
        .ship
        .world_bounds(&l.collider_id)
        .ok_or("missing ladder bounds")?;
    println!("start eye={recorded_eye:?} center={start:?}, camera={camera:?}, catwalk bounds={:?}, ladder bounds={bounds:?} center={pick_center:?}",w.ship.world_bounds("level3:4195"));
    let inc = 0.10;
    let mut q = VecDeque::from([(
        [0, 0],
        Candidate {
            center: start,
            path: vec![],
        },
    )]);
    let mut visited = BTreeMap::new();
    visited.insert([0i32, 0i32], ());
    let mut pickable = 0;
    let mut blockers: BTreeMap<String, usize> = BTreeMap::new();
    let mut result = None;
    while let Some((key, node)) = q.pop_front() {
        let body = sub(node.center, offset);
        for x in [0., -0.25, 0.25] {
            for y in [0., 0.35, -0.35, 0.67, -0.67] {
                for z in [0., 0.05, -0.05] {
                    let aim = add(pick_center, [x, y, z]);
                    let look_yaw = yaw(sub(aim, body));
                    let eye = add(body, rotate(look_yaw, camera));
                    let Some(hit) = w.ray(eye, aim, pick_d, pick_filter)? else {
                        continue;
                    };
                    if hit.source.collider_id != l.collider_id {
                        continue;
                    }
                    pickable += 1;
                    let dest = entry_target(
                        l.horizontal.position,
                        body[1],
                        l.bottom.position[1],
                        l.top.position[1],
                    );
                    if let Some(h) = w.probe(entry_probe(eye, dest, body[1], l.top.position[1]))? {
                        *blockers.entry(h.source.collider_id.clone()).or_default() += 1;
                        continue;
                    }
                    result = Some((node.clone(), body, aim, eye, look_yaw, hit.distance_m));
                    break;
                }
                if result.is_some() {
                    break;
                }
            }
            if result.is_some() {
                break;
            }
        }
        if result.is_some() {
            break;
        }
        for [dx, dz] in [
            [0, -1],
            [1, 0],
            [-1, 0],
            [0, 1],
            [1, -1],
            [-1, -1],
            [1, 1],
            [-1, 1],
        ] {
            let k: [i32; 2] = [key[0] + dx, key[1] + dz];
            if k[0].abs() > 55 || k[1] < -64 || k[1] > 28 || visited.contains_key(&k) {
                continue;
            }
            // Half-step check preserves a no-more-than-live-tick stride between samples.
            let delta = [dx as f32 * inc, 0., dz as f32 * inc];
            let d = norm(delta) / 2.;
            let dir = mul(delta, 1. / (d * 2.));
            if let Some((mid, _)) = w.stride(node.center, dir, d)? {
                if let Some((p, _)) = w.stride(mid, dir, d)? {
                    visited.insert(k, ());
                    let mut path = node.path.clone();
                    path.push(mid);
                    path.push(p);
                    q.push_back((k, Candidate { center: p, path }));
                }
            }
        }
    }
    println!(
        "reached {} grid cells, {} picker rays, blocked source counts {:?}",
        visited.len(),
        pickable,
        blockers
    );
    let Some((node, body, aim, eye, look_yaw, d)) = result else {
        return Err(
            "no unobstructed legitimate original ladder pickup from grounded catwalk".into(),
        );
    };
    let mut p = Player::from_pose(body, look_yaw)?;
    for _ in 0..62 {
        ladder.tick_cooldown(DT)?;
    }
    let enter = ladder.press(
        &mut p,
        Press {
            pointed_collider: Some(&l.collider_id),
            performed: true,
            locally_authorized_player: true,
            seconds_since_item_slot_switch: 4.,
            camera_position: eye,
            player_root_y: body[1],
            ..Default::default()
        },
        |probe| w.probe(probe).expect("entry ray query").is_some(),
    )?;
    assert_eq!(enter.kind, PressKind::Started);
    let mut events = vec![];
    let mut blocked = vec![];
    let mut supported_climb_sweep_hits = vec![];
    for frame in 1..=240 {
        let before = p.body_position;
        let old_stage = ladder.stage();
        let cam = add(before, rotate(p.body_rotation, camera));
        let event = ladder.frame(
            &mut p,
            Frame {
                dt: DT,
                move_y: -1.,
                player_root_position: before,
                camera_position: cam,
                ..Default::default()
            },
            |probe| w.probe(probe).expect("climb ray query").is_some(),
        )?;
        if let Some(probe) = event.probe {
            if let Some(hit) = w.probe(probe)? {
                blocked.push(hit.source.collider_id.clone());
            }
        }
        if old_stage == lre_original_ladder_port::Stage::Climbing {
            let delta = sub(p.body_position, before);
            let d = norm(delta);
            if d > 0. {
                if let Some(hit) = w.sweep(add(before, offset), delta, d)? {
                    supported_climb_sweep_hits.push((
                        frame,
                        hit.source.collider_id.to_owned(),
                        hit.distance_m,
                        hit.initial_penetration,
                    ));
                }
            }
        }
        if event.event != FrameEvent::None {
            events.push((frame, format!("{:?}", event.event), p.body_position));
        }
        if event.event == FrameEvent::ExitComplete(Endpoint::Bottom) {
            break;
        }
    }
    assert!(
        events.iter().any(|(_, s, _)| s == "ExitComplete(Bottom)"),
        "{events:?} obstructed {blocked:?}"
    );
    assert!(p.controller_enabled && !p.is_climbing);
    let exit = p.body_position;
    let mut cp = add(exit, offset);
    assert!(
        w.clear(cp)?,
        "collider already intersected exiting at {cp:?}"
    );
    assert!(
        w.ground(cp, GAP * 4.)?.is_none(),
        "exit must not magically ground"
    );
    let mut land = None;
    let mut velocity = -7.;
    for f in 1..=60 {
        let step = -velocity * DT;
        if let Some((p, s)) = w.ground(cp, step)? {
            cp = p;
            land = Some((f, s));
            break;
        }
        assert!(
            w.sweep(cp, DOWN, step)?.is_none(),
            "blocked fall is not walkable"
        );
        cp = add(cp, mul(DOWN, step));
        assert!(w.clear(cp)?);
        velocity = (velocity - 38. * DT).max(-150.);
    }
    let (fall_frames, landed_id) = land.ok_or("source controller never found ground")?;
    assert_eq!(landed_id, "level4:4325");
    assert!(exit[1] - sub(cp, offset)[1] > 0.9);
    println!(
        "end of grounded approach {body:?}; eye {eye:?}; aim {aim:?}; pick {d:0.4}m; {} samples",
        node.path.len()
    );
    println!("events {events:?}, climb ray blockers {blocked:?}, full capsule during original climb candidates {supported_climb_sweep_hits:?}");
    println!("exit {exit:?}; fell {fall_frames} x {DT}s, grounded {landed_id} with center {cp:?}");
    let evidence = json!({
        "scope":"Independent ladder course continuation; existing renderer real catwalk endpoint is initial pose, no claim of native client traversal.",
        "start_eye":recorded_eye,"start_capsule":start,"grounded_approach_samples":node.path,"approach_body":body,"approach_eye":eye,
        "aim":aim,"pick_distance_m":d,"picked":l.collider_id,"trigger":l.source_id,"entry_linecast":enter.probe.map(|p|json!({"from":p.from,"to":p.to,"layer_mask":p.layer_mask})),
        "ladder_events":events,"blocked_climb_probes":blocked,"full_capsule_climb_observations":supported_climb_sweep_hits,
        "exit_body":exit,"fall_frames":fall_frames,"landed_body":sub(cp,offset),"landed_source":landed_id,
    });
    let target = root.join("ladder-port/target");
    std::fs::create_dir_all(&target)?;
    std::fs::write(
        target.join("catwalk-6896-to-moon.json"),
        serde_json::to_string_pretty(&evidence)?,
    )?;
    Ok(())
}

#[derive(Clone, Debug)]
struct WalkNode {
    cell: [i32; 3],
    center: Vec3,
    target: Vec3,
    ground: String,
    parent: Option<usize>,
    accumulated: f32,
}
#[derive(Clone, Copy, Debug)]
struct Frontier {
    score: f32,
    token: usize,
}
impl Eq for Frontier {}
impl PartialEq for Frontier {
    fn eq(&self, b: &Self) -> bool {
        self.score.total_cmp(&b.score).is_eq() && self.token == b.token
    }
}
impl Ord for Frontier {
    fn cmp(&self, b: &Self) -> std::cmp::Ordering {
        b.score
            .total_cmp(&self.score)
            .then_with(|| b.token.cmp(&self.token))
    }
}
impl PartialOrd for Frontier {
    fn partial_cmp(&self, b: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(b))
    }
}

#[derive(Clone, Debug)]
struct Goal {
    name: &'static str,
    collider: &'static str,
    required_ground: Option<&'static str>,
    aim: Vec3,
    ladder: Option<lre_original_ladder_port::Ladder>,
}
impl Goal {
    fn horizontal(&self, x: Vec3) -> f32 {
        let d = sub(x, self.aim);
        (d[0] * d[0] + d[2] * d[2]).sqrt()
    }
    fn pick(
        &self,
        w: &Scene,
        node: &WalkNode,
        offset: Vec3,
        camera: Vec3,
        reach: f32,
        f: CollisionFilter<'_>,
    ) -> F<Option<Value>> {
        if self.horizontal(node.center) > reach + 1.6
            || self.required_ground.is_some_and(|x| node.ground != x)
        {
            return Ok(None);
        }
        let body = sub(node.center, offset);
        for z in [0., -0.35, 0.35, -0.65, 0.65] {
            for y in [0., -0.35, 0.35, 0.65, -0.65] {
                for x in [0., 0.04, -0.04] {
                    let aim = add(self.aim, [x, y, z]);
                    let eye = add(body, rotate(yaw(sub(aim, body)), camera));
                    if let Some(h) = w.ray(eye, aim, reach, f)? {
                        if h.source.collider_id == self.collider {
                            if let Some(l) = &self.ladder {
                                let dest = entry_target(
                                    l.horizontal.position,
                                    body[1],
                                    l.bottom.position[1],
                                    l.top.position[1],
                                );
                                if w.probe(entry_probe(eye, dest, body[1], l.top.position[1]))?
                                    .is_some()
                                {
                                    continue;
                                }
                            }
                            return Ok(Some(
                                json!({"center":node.center,"body":body,"eye":eye,"aim":aim,"pick_distance_m":h.distance_m,"pick_source":self.collider,"ground":node.ground,"picked_point":h.world_point}),
                            ));
                        }
                    }
                }
            }
        }
        Ok(None)
    }
}
impl Scene {
    /// Walk strictly under the sourced 0.44m step and slope limit; never
    /// turn an air gap or large fall into a grounded edge in the search.
    fn terrain_stride(
        &self,
        at: Vec3,
        dir: Vec3,
        d: f32,
        blocked: &mut BTreeMap<String, usize>,
    ) -> F<Option<(Vec3, String)>> {
        let h = self.sweep(at, dir, d)?;
        if let Some(ref h) = h {
            *blocked.entry(h.source.collider_id.clone()).or_default() += 1;
        }
        if h.is_none() {
            if let Some(g) = self.ground(add(at, mul(dir, d)), d * 1.17 + GAP)? {
                return Ok(Some(g));
            }
            return Ok(None);
        }
        // Real CharacterController step limit, but distinct Rapier response.
        let rise = match self.sweep(at, UP, self.player.step_offset)? {
            Some(h) if h.initial_penetration => return Ok(None),
            Some(h) => (h.distance_m - GAP).max(0.),
            None => self.player.step_offset,
        };
        if rise <= GAP * 2. {
            return Ok(None);
        }
        let lifted = add(at, mul(UP, rise));
        if self.sweep(lifted, dir, d)?.is_some() {
            return Ok(None);
        }
        let maybe = self.ground(add(lifted, mul(dir, d)), rise + d * 1.17 + GAP)?;
        Ok(maybe.filter(|(g, _)| {
            g[1] > at[1] + GAP * 0.1 && g[1] - at[1] <= self.player.step_offset + GAP
        }))
    }
    fn terrain_segment(
        &self,
        at: Vec3,
        to: Vec3,
        blocked: &mut BTreeMap<String, usize>,
    ) -> F<Option<Vec<(Vec3, String)>>> {
        let dx = to[0] - at[0];
        let dz = to[2] - at[2];
        let d = (dx * dx + dz * dz).sqrt();
        let dir = [dx / d, 0., dz / d];
        let n = (d / 0.073).ceil() as usize;
        let mut current = at;
        let mut path = Vec::with_capacity(n);
        for _ in 0..n {
            let Some((p, s)) = self.terrain_stride(current, dir, d / n as f32, blocked)? else {
                return Ok(None);
            };
            let hazards = self.moon.overlaps_capsule(
                p,
                self.player.dimensions,
                CollisionFilter {
                    only_source: Some("level4:4590"),
                    triggers: TriggerPolicy::Only,
                    ..Default::default()
                },
            )?;
            if !hazards.is_empty() {
                return Ok(None);
            }
            path.push((p, s));
            current = p;
        }
        Ok(Some(path))
    }
}

/// Weighted search is sufficient for *finding* a physically replayable route,
/// but it re-opens the same terrain cells repeatedly when testing bounded
/// reachability. Use an admissible horizontal distance-to-pick bound there.
#[derive(Clone, Copy)]
enum SearchOrder {
    FindWitness,
    SurveyCorridor,
}
fn route(
    w: &Scene,
    start: Vec3,
    initial: &str,
    goal: Goal,
    offset: Vec3,
    camera: Vec3,
    reach: f32,
    f: CollisionFilter<'_>,
    grid: f32,
    budget: usize,
    order: SearchOrder,
) -> F<(Value, Option<(Vec3, String)>)> {
    use std::collections::{BinaryHeap, HashMap};
    let first_cell = [0, (start[1] / 0.18).round() as i32, 0];
    let mut nodes = vec![WalkNode {
        cell: first_cell,
        center: start,
        target: start,
        ground: initial.into(),
        parent: None,
        accumulated: 0.,
    }];
    let mut fringe = BinaryHeap::from([Frontier {
        score: 0.,
        token: 0,
    }]);
    // Keep the identity of the cheapest currently queued node, not just its cost.
    let mut seen: HashMap<[i32; 3], usize> = HashMap::from([(first_cell, 0)]);
    let mut stale_pops = 0usize;
    let mut budget_exhausted = false;
    let mut blocked = BTreeMap::new();
    let mut best = 0usize;
    let mut expansions = 0usize;
    let mut pick = None;
    let mut end = 0;
    while let Some(entry) = fringe.pop() {
        let n = nodes[entry.token].clone();
        if seen.get(&n.cell) != Some(&entry.token) {
            stale_pops += 1;
            continue;
        }
        if goal.horizontal(n.center) < goal.horizontal(nodes[best].center) {
            best = entry.token;
        }
        if let Some(found) = goal.pick(w, &n, offset, camera, reach, f)? {
            pick = Some(found);
            end = entry.token;
            break;
        }
        if expansions == budget {
            budget_exhausted = true;
            break;
        }
        expansions += 1;
        for [dx, dz] in [
            [-1, 0],
            [1, 0],
            [0, -1],
            [0, 1],
            [-1, -1],
            [-1, 1],
            [1, -1],
            [1, 1],
        ] {
            let gx = ((n.center[0] - start[0]) / grid).round() as i32 + dx;
            let gz = ((n.center[2] - start[2]) / grid).round() as i32 + dz;
            let to = [
                start[0] + gx as f32 * grid,
                n.center[1],
                start[2] + gz as f32 * grid,
            ];
            if to[0] < -146. || to[0] > 18. || to[2] < -66. || to[2] > 53. {
                continue;
            }
            // Run Rapier each edge, not separately projected endpoints.
            let Some(segment) = w.terrain_segment(n.center, to, &mut blocked)? else {
                continue;
            };
            let Some((p, s)) = segment.last() else {
                continue;
            };
            let key = [gx, (p[1] / 0.18).round() as i32, gz];
            let cost = n.accumulated + norm(sub(n.center, *p)) + (p[1] - n.center[1]).abs() * 0.5;
            if seen.get(&key).is_some_and(|&old| nodes[old].accumulated <= cost + 0.001) {
                continue;
            }
            let ix = nodes.len();
            seen.insert(key, ix);
            nodes.push(WalkNode {
                cell: key,
                center: *p,
                target: to,
                ground: s.clone(),
                parent: Some(entry.token),
                accumulated: cost,
            });
            let remaining = goal.horizontal(*p);
            let estimate = match order {
                SearchOrder::FindWitness => remaining * 2.4,
                SearchOrder::SurveyCorridor => (remaining - reach - 1.6).max(0.0),
            };
            fringe.push(Frontier {
                score: cost + estimate,
                token: ix,
            });
        }
    }
    let achieved = pick.is_some();
    let end = if achieved { end } else { best };
    let mut order = vec![end];
    let mut parent = nodes[end].parent;
    while let Some(at) = parent {
        order.push(at);
        parent = nodes[at].parent;
    }
    order.reverse();
    let mut trace = vec![];
    let mut last = nodes[order[0]].center;
    let mut total = 0.;
    let mut walk_errors = BTreeMap::new();
    let mut normal_support = BTreeMap::new();
    let mut turn_points = vec![];
    let mut previous_dir = None;
    for node in order.into_iter().skip(1) {
        let last_move = sub(nodes[node].center, last);
        let move_dir = [
            (last_move[0] / grid).round() as i32,
            (last_move[2] / grid).round() as i32,
        ];
        if previous_dir.is_some_and(|v| v != move_dir) {
            turn_points.push(last);
        }
        previous_dir = Some(move_dir);
        let expected = nodes[node].center;
        let segment = w
            .terrain_segment(last, nodes[node].target, &mut walk_errors)?
            .ok_or("replaying selected edge failed")?;
        for (pose, source) in segment {
            total += norm(sub(last, pose));
            *normal_support.entry(source).or_insert(0usize) += 1;
            trace.push(pose);
            last = pose;
        }
        assert!(
            norm(sub(last, expected)) < 0.00004,
            "replayed={last:?} expected={expected:?}"
        );
    }
    turn_points.push(nodes[end].center);
    let mut blockers = blocked.into_iter().collect::<Vec<_>>();
    blockers.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    blockers.truncate(20);
    println!("{} resolution={} reachable={} expansions={} trace={}m/{} nearest={:?} support={} remaining_xz={:0.2} top_blockers={:?} picked={:?}",goal.name,grid,achieved,expansions,total,trace.len(),nodes[end].center,nodes[end].ground,goal.horizontal(nodes[end].center),blockers.get(..6),pick);
    let result = achieved.then(|| (nodes[end].center, nodes[end].ground.clone()));
    let record = json!({"name":goal.name,"requested_source":goal.collider,"required_ground":goal.required_ground,
        "success":achieved,"pick":pick,"start":start,"end":nodes[end].center,"end_source":nodes[end].ground,"distance_m":total,
        "tested_node_expansions":expansions,"stale_queue_entries_skipped":stale_pops,"search_budget_exhausted":budget_exhausted,"distinct_cells":seen.len(),"grid_m":grid,"validated_per_substep_poses":trace,"source_support_counts":normal_support,
        "turn_points":turn_points,"most_frequent_horizontal_sweep_blockers":blockers});
    Ok((record, result))
}

#[test]
#[ignore = "uses locally extracted ship/moon data, validated landing sample and catwalk course"]
fn onward_from_6896_to_supply_and_factory() -> F<()> {
    use lre_original_physics::supply::ItemShipBoxPose;
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("original-port directory")?
        .to_owned();
    let assets = root.join("assets");
    let course = jsonfile(&root.join("ladder-port/target/catwalk-6896-to-moon.json"))?;
    assert_eq!(course["landed_source"], "level4:4325");
    let body: Vec3 = serde_json::from_value(course["landed_body"].clone())?;
    let camera = camera_offset(&root.join("renderer/private-output/source-camera-6903.json"))?;
    let binding = jsonfile(&root.join("ship-walk/private-output/source-interaction.json"))?;
    let reach = binding["grabDistance"]
        .as_f64()
        .ok_or("missing original interaction reach")? as f32;
    let pick = CollisionFilter {
        layer_mask: u32::try_from(
            binding["interactableObjectsMask"]
                .as_u64()
                .ok_or("missing picker mask")?,
        )?,
        triggers: TriggerPolicy::Include,
        ..Default::default()
    };
    let mut ship = ShipCollision::load(assets.join("ship-collision-fixture/manifest.json"))?;
    let door = HangarDoorAnimation::load(assets.join("original-ship-door-curves.json"))?;
    let (_, opened) = door.clip_range("ShipDoorOpen").ok_or("missing open")?;
    ship.apply_hangar_door_clip(&door, "ShipDoorOpen", opened)?;
    let mut moon = ShipCollision::load_experimentation(
        assets.join("experimentation-world-fixture/collision-manifest.json"),
    )?;
    let supply = jsonfile(&root.join("ship-walk/private-output/supply-landed-collider-qa.json"))?;
    assert_eq!(supply["source_clip"], "sharedassets4.assets:152");
    let poses = [
        ("level4:4380", "level4:1466"),
        ("level4:4590", "level4:1963"),
        ("level4:4612", "level4:2011"),
        ("level4:4785", "level4:2151"),
        ("level4:4786", "level4:2151"),
    ]
    .into_iter()
    .map(|(id, tr)| -> F<ItemShipBoxPose> {
        let v = supply["boxes"]
            .as_array()
            .ok_or("missing source boxes")?
            .iter()
            .find(|x| x["collider_id"] == id && x["transform_id"] == tr)
            .ok_or("missing exact ItemShip matrix")?;
        Ok(ItemShipBoxPose {
            collider_id: id,
            transform_id: tr,
            unity_world: serde_json::from_value(v["unity_world"].clone())?,
            active: v["active"].as_bool().ok_or("missing source active flag")?,
        })
    })
    .collect::<F<Vec<_>>>()?;
    moon.apply_item_ship_world_poses(&poses)?;
    let player = ship.original_player_capsule("level3:4687")?;
    let offset = [
        player.center_local.x,
        player.center_local.y,
        player.center_local.z,
    ];
    let filters = [
        ship.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)?,
        moon.filter_for_unity_layer(player.layer, TriggerPolicy::Exclude)?,
    ];
    let w = Scene {
        ship,
        moon,
        player,
        filters,
    };
    let start = add(body, offset);
    assert_eq!(
        w.ground(start, 0.008)?
            .ok_or("lost original landing support")?
            .1,
        "level4:4325"
    );
    let center = |id: &str| -> F<Vec3> {
        let (x, _) = w
            .moon
            .source(id)
            .ok_or("missing original interaction target")?;
        let bounds = w
            .moon
            .world_bounds(id)
            .ok_or("missing active target world bounds")?;
        assert_eq!(x.layer, 9);
        Ok(mul(add(bounds[0], bounds[1]), 0.5))
    };
    let a = Goal {
        name: "Ladder landing to landed ItemShip",
        collider: "level4:4612",
        required_ground: None,
        ladder: None,
        aim: center("level4:4612")?,
    };
    let b = Goal {
        name: "ItemShip to factory main external doorway",
        collider: "level4:4525",
        required_ground: Some("level4:4286"),
        ladder: None,
        aim: center("level4:4525")?,
    };
    let (a_report, a_site) = route(
        &w,
        start,
        "level4:4325",
        a,
        offset,
        camera,
        reach,
        pick,
        0.44,
        20000,
        SearchOrder::FindWitness,
    )?;
    let a_site = a_site.ok_or("validated source supply route stopped before first exact pick")?;
    let cat = Catalogue::load(assets.join("original-experimentation-traversal.json"))?;
    let via = std::env::var("LRE_WALL_LADDER").unwrap_or_default();
    if via == "south" || via == "north" {
        let (trigger, collider) = if via == "south" {
            ("level4:4962", "level4:4778")
        } else {
            ("level4:4967", "level4:4795")
        };
        let l = cat
            .ladder(trigger)
            .ok_or("lost exact original ladder")?
            .clone();
        let a = Goal {
            name: "Landed supply to original raised bridge ladder",
            collider,
            required_ground: None,
            aim: l.bottom.position,
            ladder: Some(l),
        };
        let (wall_walk, reached) = route(
            &w, a_site.0, &a_site.1, a, offset, camera, reach, pick, 0.44, 28000, SearchOrder::FindWitness,
        )?;
        let (climb, climbed) = if reached.is_some() {
            climb_from_verified_pick(&w, &cat, trigger, &wall_walk, offset, camera)?
        } else {
            (
                json!({"success":false,"status":"no accepted original entry picker on validated path"}),
                None,
            )
        };
        let (factory, reached) = if let Some((p, ground)) = climbed {
            route(
                &w,
                p,
                &ground,
                b.clone(),
                offset,
                camera,
                reach,
                pick,
                0.38,
                30000,
                SearchOrder::FindWitness,
            )?
        } else {
            (
                json!({"success":false,"status":"no certified bridge-top landing"}),
                None,
            )
        };
        let mut drop_report = Value::Null;
        let mut onward = Value::Null;
        let mut reached = reached;
        if reached.is_none()
            && factory["end_source"]
                .as_str()
                .is_some_and(|id| id == "level4:4255" || id == "level4:4266")
        {
            let edge: Vec3 = serde_json::from_value(factory["end"].clone())?;
            for ratio in [0., 0.33, -0.33, 0.66, -0.66, 1., -1.] {
                let dir = [-1., 0., ratio];
                if let Some((drop, p, ground)) = try_bound_drop(&w, edge, mul(dir, 1. / norm(dir)))?
                {
                    println!("continuous west edge drop from {edge:?}, center {p:?}, source {ground:?}, {} fall frames",drop["native_port_fall_frames"]);
                    drop_report = drop;
                    let (new_leg, new_reach) = route(
                        &w,
                        p,
                        &ground,
                        b.clone(),
                        offset,
                        camera,
                        reach,
                        pick,
                        0.44,
                        36000,
                        SearchOrder::FindWitness,
                    )?;
                    onward = new_leg;
                    reached = new_reach;
                    break;
                }
            }
        }
        let record = json!({"scope":"Continuous original colliders and local ladder kernel only; no native Unity/GPU replay.", "legs":[a_report,wall_walk,climb,factory,drop_report,onward]});
        std::fs::write(
            root.join(format!(
                "ladder-port/target/6896-{via}-bridge-to-factory.json"
            )),
            serde_json::to_string_pretty(&record)?,
        )?;
        assert!(
            record["legs"][1]["success"] == true,
            "source raised bridge ladder approach regressed"
        );
        assert!(
            record["legs"][2]["outcome"].is_array(),
            "source raised bridge top exit regressed"
        );
        let expected_surface = if via == "south" {
            "level4:4255"
        } else {
            "level4:4266"
        };
        assert_eq!(record["legs"][2]["outcome"][1], expected_surface);
        if std::env::var("LRE_REQUIRE_FACTORY").as_deref() == Ok("1") {
            assert!(
                reached.is_some(),
                "unverified final leg to factory; see the private bounded route evidence"
            );
        } else if reached.is_none() {
            println!("boundary: factory doorway not reached; completed legs: supply, original ladder and original bridge.");
        }
        return Ok(());
    }
    let (b_report, b_reached) = route(
        &w, a_site.0, &a_site.1, b, offset, camera, reach, pick, 0.44, 120000, SearchOrder::SurveyCorridor,
    )?;
    std::fs::write(
        root.join("ladder-port/target/6896-supply-factory-route.json"),
        serde_json::to_string_pretty(&json!({
            "scope":"Actual Level4/HangarShip colliders and original controller dimensions; local continuous sweep search only, not a Unity or GPU replay. No jump, teleport, generated dungeon or scripted collection.",
            "supply_clip":supply["source_clip"],"supply_clip_time":supply["seconds"],"body_after_real_ladder":body,"legs":[a_report,b_report]
        }))?,
    )?;
    assert!(
        b_reached.is_some(),
        "check bounded route report for last verified progress"
    );
    Ok(())
}

fn climb_from_verified_pick(
    w: &Scene,
    cat: &Catalogue,
    trigger: &str,
    selection: &Value,
    offset: Vec3,
    camera: Vec3,
) -> F<(Value, Option<(Vec3, String)>)> {
    let obj = &selection["pick"];
    let eye: Vec3 = serde_json::from_value(obj["eye"].clone())?;
    let aim: Vec3 = serde_json::from_value(obj["aim"].clone())?;
    let body: Vec3 = serde_json::from_value(obj["body"].clone())?;
    let mut trav = Traversal::new(cat, trigger, "level3:6903")?;
    let l = trav.ladder.clone();
    assert_eq!(obj["pick_source"], l.collider_id);
    let mut p = Player::from_pose(body, yaw(sub(aim, body)))?;
    for _ in 0..62 {
        trav.tick_cooldown(DT)?;
    }
    let press = trav.press(
        &mut p,
        Press {
            pointed_collider: Some(&l.collider_id),
            performed: true,
            locally_authorized_player: true,
            seconds_since_item_slot_switch: 4.,
            camera_position: eye,
            player_root_y: body[1],
            ..Default::default()
        },
        |probe| w.probe(probe).expect("known ladder geometry").is_some(),
    )?;
    assert_eq!(press.kind, PressKind::Started);
    let mut events = vec![];
    let mut capsule_hits = vec![];
    let mut probe_hits = vec![];
    let mut exit = None;
    for frame in 1..=250 {
        let before = p.body_position;
        let old_stage = trav.stage();
        let cam = add(before, rotate(p.body_rotation, camera));
        let e = trav.frame(
            &mut p,
            Frame {
                dt: DT,
                move_y: 1.,
                player_root_position: before,
                camera_position: cam,
                ..Default::default()
            },
            |probe| w.probe(probe).expect("known original masks").is_some(),
        )?;
        if let Some(probe) = e.probe {
            if let Some(hit) = w.probe(probe)? {
                probe_hits.push((frame, hit.source.collider_id.clone(), hit.distance_m));
            }
        }
        let delta = sub(p.body_position, before);
        if matches!(old_stage, lre_original_ladder_port::Stage::Climbing) && norm(delta) > 0.001 {
            if let Some(h) = w.sweep(add(before, offset), delta, norm(delta))? {
                capsule_hits.push((
                    frame,
                    h.source.collider_id.clone(),
                    h.distance_m,
                    h.initial_penetration,
                ));
            }
        }
        if e.event != FrameEvent::None {
            events.push((frame, format!("{:?}", e.event), p.body_position));
        }
        if e.event == FrameEvent::ExitComplete(Endpoint::Top) {
            exit = Some(add(p.body_position, offset));
            break;
        }
    }
    let walked = if let Some(mut body) = exit {
        let mut floor = None;
        let mut v = -7.;
        for _ in 0..60 {
            let d = -v * DT;
            if let Some((at, g)) = w.ground(body, d)? {
                floor = Some((at, g));
                break;
            }
            if w.sweep(body, DOWN, d)?.is_some() {
                break;
            }
            body = add(body, mul(DOWN, d));
            if !w.clear(body)? {
                break;
            }
            v -= 38. * DT;
        }
        floor
    } else {
        None
    };
    println!("original moon ladder {}: events {:?}, capsule probes {:?}, wall ray probes {:?}, final support {:?}",
        trigger,events,capsule_hits,probe_hits.get(..6).unwrap_or(&probe_hits),walked);
    let report = json!({"trigger":trigger,"pick":selection["pick"],"start":body,"events":events,"physical_climb_candidate_contacts":capsule_hits,"climb_blocked_probes":probe_hits,"outcome":walked});
    if capsule_hits.is_empty() {
        Ok((report, walked))
    } else {
        Ok((report, None))
    }
}

fn try_bound_drop(w: &Scene, start: Vec3, dir: Vec3) -> F<Option<(Value, Vec3, String)>> {
    assert!(w.ground(start, 0.008)?.is_some());
    let mut at = start;
    let mut flight = 0;
    let mut trail = vec![];
    let mut v = -7.0;
    let mut blockers = BTreeMap::new();
    for frame in 1..=140 {
        let d = 0.055;
        if flight == 0 {
            if let Some((x, _)) = w.terrain_stride(at, dir, d, &mut blockers)? {
                at = x;
                trail.push(at);
                continue;
            }
        }
        let horizontal = w.sweep(at, dir, d)?;
        let advance = match horizontal {
            Some(h) if h.initial_penetration => {
                println!(
                    "drop geometric initial overlap at {at:?} / frame {frame}, {}",
                    h.source.collider_id
                );
                return Ok(None);
            }
            Some(h) => (h.distance_m - GAP).max(0.0),
            None => d,
        };
        at = add(at, mul(dir, advance));
        if flight == 0 && w.ground(at, 0.008)?.is_some() {
            trail.push(at);
            continue;
        }
        if let Some((center, ground)) = w.ground(at, -v * DT)? {
            if ground == "level4:4255" || ground == "level4:4266" || start[1] - center[1] < 0.6 {
                at = center;
                flight = 0;
                v = -7.0;
                trail.push(at);
                continue;
            }
            if v < -38.0 {
                println!("drop refused damage threshold at {center:?}; vy={v} flight_frames={flight} ground={ground}");
                return Ok(None);
            }
            let quiet = CollisionFilter {
                only_source: Some("level4:4590"),
                triggers: TriggerPolicy::Only,
                ..Default::default()
            };
            if !w
                .moon
                .overlaps_capsule(center, w.player.dimensions, quiet)?
                .is_empty()
            {
                return Ok(None);
            }
            trail.push(center);
            return Ok(Some((
                json!({"success":true,"start":start,"end":center,"landed_source":ground,"direction":dir,"native_port_fall_frames":flight,"drop_start_y_minus_ground_y":start[1]-center[1],"vertical_mps_at_support_query":v,"samples":trail,"fixed_60_hz_ticks":frame}),
                center,
                ground,
            )));
        }
        let d = match w.sweep(at, DOWN, -v * DT)? {
            Some(h) if h.initial_penetration => {
                println!(
                    "drop geometric initial overlap at {at:?} / frame {frame}, {}",
                    h.source.collider_id
                );
                return Ok(None);
            }
            Some(h) => (h.distance_m - GAP).max(0.0),
            None => -v * DT,
        };
        at = add(at, mul(DOWN, d));
        if !w.clear(at)? {
            println!("drop overlap after narrow query at {at:?}; frame={frame}");
            return Ok(None);
        }
        trail.push(at);
        flight += 1;
        v = (v - 38. * DT).max(-150.);
    }
    Ok(None)
}
