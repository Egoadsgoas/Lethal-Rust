use lre_original_dungeon::placement::{
    entrance::runtime::{Frame, Gates, Outcome, Player},
    ingress_packet::DetachedIngress,
};
use lre_original_movement::{
    assets::{controllers, PlayerTuning},
    evaluate_landing, JumpGate, JumpState, VerticalVelocity, WalkFrame,
};
use lre_original_physics::{
    CollisionFilter, PlayerCapsuleSpec, PointHit, ShipCollision, SweepHit, TriggerPolicy, Vec3,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};
type F<T> = Result<T, Box<dyn std::error::Error>>;
const DT: f32 = 1. / 60.;
const GAP: f32 = 0.002;
const D: Vec3 = [0., -1., 0.];
const U: Vec3 = [0., 1., 0.];
const ZERO: Vec3 = [0.; 3];
fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn mul(a: Vec3, k: f32) -> Vec3 {
    a.map(|x| x * k)
}
fn len(a: Vec3) -> f32 {
    a.into_iter().map(|x| x * x).sum::<f32>().sqrt()
}
fn xz(a: Vec3) -> f32 {
    a[0].hypot(a[2])
}
fn unit(a: Vec3) -> Vec3 {
    let n = len(a);
    if n > 1e-8 {
        mul(a, 1. / n)
    } else {
        ZERO
    }
}
fn vaxis(v: &Value, key: &str) -> f32 {
    v[key].as_f64().unwrap() as f32
}
fn read(p: &Path) -> F<Value> {
    Ok(serde_json::from_slice(&std::fs::read(p)?)?)
}
fn eye_from_profile(path: &Path) -> F<Vec3> {
    let d = read(path)?;
    assert_eq!(d["camera_component"], "level3:3645");
    assert_eq!(d["player_controller"], "level3:6903");
    let mut p = ZERO;
    for r in d["camera_trs_in_player"]
        .as_array()
        .ok_or("missing source camera chain")?
        .iter()
        .rev()
    {
        let a = &r["localPosition"];
        let b = &r["localRotation"];
        let c = &r["localScale"];
        let scl = std::array::from_fn(|i| p[i] * vaxis(c, ["x", "y", "z"][i]));
        let q = [vaxis(b, "x"), vaxis(b, "y"), vaxis(b, "z")];
        let w = vaxis(b, "w");
        let cross = |a: Vec3, b: Vec3| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let k = mul(cross(q, scl), 2.);
        p = add(
            [vaxis(a, "x"), vaxis(a, "y"), vaxis(a, "z")],
            add(scl, add(mul(k, w), cross(q, k))),
        );
    }
    Ok(p)
}
struct World {
    moon: ShipCollision,
    filter: CollisionFilter<'static>,
    capsule: PlayerCapsuleSpec,
    settings: PlayerTuning,
    offset: Vec3,
    eye: Vec3,
    target: Vec3,
}
impl World {
    fn load(root: &Path) -> F<Self> {
        let a = root.join("assets");
        let moon = ShipCollision::load_experimentation(
            a.join("experimentation-world-fixture/collision-manifest.json"),
        )?;
        let source_player = ShipCollision::load(a.join("ship-collision-fixture/manifest.json"))?;
        let capsule = source_player.original_player_capsule("level3:4687")?;
        assert_eq!(capsule.layer, 3);
        let filter = moon.filter_for_unity_layer(capsule.layer, TriggerPolicy::Exclude)?;
        assert_eq!(filter.layer_mask, 0xf3ab2b37);
        let settings = controllers(&a.join("original-player-serialized.json"))?
            .into_iter()
            .find(|x| x.id == "level3:6903")
            .ok_or("no original player")?
            .fields;
        assert_eq!(settings.jump_force, 13.);
        let offset = [
            capsule.center_local.x,
            capsule.center_local.y,
            capsule.center_local.z,
        ];
        let eye = eye_from_profile(&root.join("renderer/private-output/source-camera-6903.json"))?;
        let b = moon
            .world_bounds("level4:4525")
            .ok_or("no original entrance")?;
        let target = mul(add(b[0], b[1]), 0.5);
        Ok(Self {
            moon,
            filter,
            capsule,
            settings,
            offset,
            eye,
            target,
        })
    }
    fn sweep(&self, c: Vec3, dir: Vec3, m: f32) -> F<Option<SweepHit<'_>>> {
        Ok(self
            .moon
            .sweep_capsule(c, self.capsule.dimensions, dir, m, self.filter)?)
    }
    fn ground(&self, c: Vec3, d: f32) -> F<Option<SweepHit<'_>>> {
        Ok(self.sweep(c, D, d)?.filter(|x| {
            !x.initial_penetration
                && x.collider_normal_world[1] >= self.capsule.slope_limit_degrees.to_radians().cos()
        }))
    }
    fn original_eye(&self, c: Vec3, target: Vec3) -> Vec3 {
        let body = sub(c, self.offset);
        let t = unit([target[0] - body[0], 0., target[2] - body[2]]);
        add(
            body,
            [
                self.eye[2] * t[0] + self.eye[0] * t[2],
                self.eye[1],
                self.eye[2] * t[2] - self.eye[0] * t[0],
            ],
        )
    }
    fn hit(&self, c: Vec3) -> F<Option<(PointHit<'_>, Vec3, Vec3)>> {
        if xz(sub(c, self.target)) > 4.5 {
            return Ok(None);
        }
        for y in [0., -0.45, 0.45, 0.9, -0.9] {
            for z in [0., -0.45, 0.45, 0.9, -0.9] {
                let target = add(self.target, [0., y, z]);
                let eye = self.original_eye(c, target);
                let d = unit(sub(target, eye));
                if let Some(h) = self.moon.raycast(
                    eye,
                    d,
                    3.,
                    CollisionFilter {
                        layer_mask: 0x40000340,
                        triggers: TriggerPolicy::Include,
                        ..Default::default()
                    },
                )? {
                    if h.source.collider_id == "level4:4525" {
                        return Ok(Some((h, eye, d)));
                    }
                }
            }
        }
        Ok(None)
    }
}
#[derive(Clone, Debug)]
struct Driver {
    c: Vec3,
    force: Vec3,
    normal: Vec3,
    id: Option<String>,
    v: VerticalVelocity,
    slope: f32,
    jump: JumpState,
    jump_frames: Option<u32>,
    falling_no_jump: bool,
    maximum_damage: i32,
}
#[derive(Clone, Copy, Debug, Serialize)]
struct Input {
    motion: Vec3,
    jump: bool,
}
#[derive(Clone, Debug, Serialize)]
struct Recorded {
    input: Input,
    center: Vec3,
    ground: Option<String>,
    blockers: Vec<String>,
    v_y: f32,
    jump_active: bool,
    stamina: f32,
    damage: i32,
}
impl Driver {
    fn start(w: &World, c: Vec3, expected_ground: &str) -> F<Self> {
        let h = w
            .ground(c, 0.008)?
            .ok_or("bridge witness loses native floor")?;
        if h.source.collider_id != expected_ground {
            return Err("bridge proof refers to different native surface".into());
        }
        Ok(Self {
            c,
            force: ZERO,
            normal: h.collider_normal_world,
            id: Some(expected_ground.into()),
            v: VerticalVelocity {
                capped: -7.,
                uncapped: -7.,
            },
            slope: 0.,
            jump: JumpState {
                jumping: false,
                slide_seconds: 0.,
                meter: 1.,
            },
            jump_frames: None,
            falling_no_jump: false,
            maximum_damage: 0,
        })
    }
    fn slide_stop(
        &mut self,
        w: &World,
        delta: Vec3,
        horizontal: bool,
        blockers: &mut Vec<String>,
    ) -> F<bool> {
        let mag = len(delta);
        if mag < w.capsule.min_move_distance {
            return Ok(false);
        }
        let dir = unit(delta);
        let Some(hit) = w.sweep(self.c, dir, mag)? else {
            self.c = add(self.c, delta);
            return Ok(false);
        };
        let id = hit.source.collider_id.clone();
        if hit.initial_penetration {
            return Err(format!("initial overlap at {:?} with {id}", self.c).into());
        }
        if horizontal && self.id.is_some() {
            let up = w.sweep(self.c, U, w.capsule.step_offset)?;
            let rise = up.map_or(w.capsule.step_offset, |h| {
                if h.initial_penetration {
                    0.
                } else {
                    (h.distance_m - GAP).max(0.)
                }
            });
            if rise > GAP * 2. {
                let elevated = add(self.c, mul(U, rise));
                if w.sweep(elevated, dir, mag)?.is_none() {
                    let beyond = add(elevated, delta);
                    if let Some(floor) = w.ground(beyond, rise + GAP * 2.)? {
                        let proposed = add(beyond, mul(D, (floor.distance_m - GAP).max(0.)));
                        let lifted = proposed[1] - self.c[1];
                        if (GAP * 0.1..=w.capsule.step_offset).contains(&lifted) {
                            self.c = proposed;
                            return Ok(false);
                        }
                    }
                }
            }
        }
        self.c = add(self.c, mul(dir, (hit.distance_m - GAP).max(0.)));
        if horizontal || delta[1] > 0. {
            blockers.push(id);
        }
        Ok(true)
    }
    fn update(&mut self, w: &World, input: Input) -> F<Recorded> {
        if len(input.motion) > 1.0001 || input.motion[1] != 0. {
            return Err("invalid unit original movement input".into());
        }
        let before_ground = self.id.is_some();
        let mut blockers = Vec::new();
        if input.jump
            && self.jump_frames.is_none()
            && self.jump.perform(JumpGate {
                owns_player: true,
                player_controlled: true,
                on_ground: before_ground,
                exhausted: self.jump.meter <= 0.,
                ..Default::default()
            })
        {
            self.jump_frames = Some(0);
        }
        // Fixed QA frame scheduler: source coroutine waits 0.15 s before impulse; 0.1 s later enters falling-from-jump.
        if self.jump_frames == Some(9) {
            self.v.apply_jump_impulse(w.settings.jump_force);
        }
        if self.jump_frames == Some(15) {
            self.jump.jumping = false;
        }
        let falling_jump = self.jump_frames.is_some_and(|x| x >= 15);
        let settings = w.settings;
        let f = WalkFrame {
            dt: DT,
            movement_speed: settings.movement_speed,
            carry_weight: settings.carry_weight,
            sinking: 0.,
            crouching: false,
            critically_injured: false,
            limp_multiplier: 1.,
            hindered_previous: 0,
            hindered_multiplier: 1.,
            drunkness: 0.,
            drunkness_curve_sample: 0.,
            poison: 0.,
            crouch_meter: 0.,
            floor_normal: self.normal,
            walk_force: self.force,
            slope_modifier: self.slope,
            slope_modifier_speed: settings.slope_modifier_speed,
            slope_intensity: settings.slope_intensity,
        }
        .calculate();
        self.slope = f.slope_modifier;
        let d = sub(input.motion, self.force);
        let budget = if falling_jump || self.falling_no_jump {
            1.33
        } else {
            10. / settings.carry_weight
        } * DT;
        self.force = add(self.force, mul(unit(d), len(d).min(budget)));
        self.slide_stop(w, mul(self.force, f.speed * DT), true, &mut blockers)?;
        let ceiling = self.slide_stop(w, [0., self.v.capped * DT, 0.], false, &mut blockers)?
            && self.v.capped > 0.;
        let floor = w.ground(self.c, 0.008)?;
        self.id = floor.as_ref().map(|h| h.source.collider_id.clone());
        self.normal = floor.as_ref().map_or(U, |h| h.collider_normal_world);
        if self.id.is_none() {
            self.v.capped = (self.v.capped - 38. * DT).clamp(-150., settings.jump_force);
            self.v.uncapped -= 38. * DT;
            if ceiling {
                self.v.capped = self.v.capped.min(0.);
            }
            if self.jump_frames.is_none() && !self.falling_no_jump {
                self.v = VerticalVelocity {
                    capped: -7.,
                    uncapped: -7.,
                };
                self.falling_no_jump = true;
            }
        } else if !self.jump.jumping {
            if falling_jump || self.falling_no_jump {
                let damage =
                    evaluate_landing(self.v.capped, self.v.uncapped, self.v.uncapped < -35.).damage;
                self.maximum_damage = self.maximum_damage.max(damage);
                self.jump_frames = None;
                self.falling_no_jump = false;
            }
            self.v.capped = -7. - (12. * self.slope).clamp(0., 100.);
            self.v.uncapped = self.v.capped;
        }
        if let Some(x) = self.jump_frames.as_mut() {
            *x += 1;
        }
        let overlap = w
            .moon
            .overlaps_capsule(self.c, w.capsule.dimensions, w.filter)?;
        if let Some(h) = overlap.first() {
            return Err(format!("verified capsule overlap {:?}, {}", self.c, h.collider_id).into());
        }
        let hazard = w.moon.overlaps_capsule(
            self.c,
            w.capsule.dimensions,
            CollisionFilter {
                only_source: Some("level4:4590"),
                triggers: TriggerPolicy::Only,
                ..Default::default()
            },
        )?;
        if !hazard.is_empty() {
            return Err("entered rejected original volume level4:4590".into());
        }
        if self.maximum_damage > 0 {
            return Err("original fall-damage condition applies; probe stops".into());
        }
        Ok(Recorded {
            input,
            center: self.c,
            ground: self.id.clone(),
            blockers,
            v_y: self.v.capped,
            jump_active: self.jump_frames.is_some(),
            stamina: self.jump.meter,
            damage: self.maximum_damage,
        })
    }
}
fn source_start(root: &Path, side: &str) -> F<(Vec3, String)> {
    assert!(matches!(side, "south" | "north"));
    let v = read(&root.join(format!(
        "ladder-port/target/6896-{side}-bridge-to-factory.json"
    )))?;
    assert_eq!(v["legs"][0]["success"], true);
    assert_eq!(v["legs"][1]["success"], true);
    assert!(v["legs"][2]["outcome"].is_array());
    let last = &v["legs"][3];
    let witness = last["validated_per_substep_poses"]
        .as_array()
        .ok_or("no previous route ray witness")?;
    assert_eq!(witness.last(), Some(&last["end"]));
    let c = serde_json::from_value(last["end"].clone())?;
    let surface = last["end_source"]
        .as_str()
        .ok_or("no authored bridge surface")?
        .to_owned();
    assert_eq!(
        surface,
        if side == "south" {
            "level4:4255"
        } else {
            "level4:4266"
        }
    );
    Ok((c, surface))
}

fn initial_jump_script(start: &Driver, w: &World) -> F<(Driver, Vec<Recorded>)> {
    let mut k = start.clone();
    let mut jumps = 0;
    let mut records = Vec::new();
    for _ in 0..220 {
        let jump = k.id.is_some() && k.jump_frames.is_none() && jumps < 3;
        if jump {
            jumps += 1;
        }
        records.push(k.update(
            w,
            Input {
                motion: [-1., 0., 0.],
                jump,
            },
        )?);
    }
    assert_eq!(jumps, 3);
    assert_eq!(k.id.as_deref(), Some("level4:4325"));
    assert!(k.c[0] < -90.);
    Ok((k, records))
}
fn steering(
    start: &Driver,
    w: &World,
    way: &[Vec3],
    jumps_allowed: bool,
) -> F<(Driver, Vec<Recorded>, Option<String>)> {
    let mut k = start.clone();
    let mut out = Vec::new();
    let mut continuous_stuck = 0usize;
    let mut remain_jumps = if jumps_allowed { 3 } else { 0 };
    for &dest in way {
        for _ in 0..1300 {
            if k.id.is_some() && w.hit(k.c)?.is_some() {
                return Ok((k, out, None));
            }
            let d = [dest[0] - k.c[0], 0., dest[2] - k.c[2]];
            let rem = len(d);
            if rem < 0.24 {
                break;
            }
            let gain = (rem * 4.).min(1.0);
            let jump = remain_jumps > 0
                && continuous_stuck > 12
                && k.id.is_some()
                && k.jump_frames.is_none();
            if jump {
                remain_jumps -= 1;
                continuous_stuck = 0;
            }
            let frame = Input {
                motion: mul(unit(d), gain),
                jump,
            };
            let before = k.c;
            let r = match k.update(w, frame) {
                Ok(x) => x,
                Err(e) => return Ok((k, out, Some(e.to_string()))),
            };
            continuous_stuck = if xz(sub(k.c, before)) > 0.005 {
                0
            } else {
                continuous_stuck + 1
            };
            out.push(r);
            if continuous_stuck >= 80 {
                return Ok((
                    k,
                    out,
                    Some(format!(
                        "stalled targeting authored collision region {dest:?}"
                    )),
                ));
            }
        }
    }
    Ok((k, out, None))
}

fn use_from_continuous_route(
    root: &Path,
    w: &World,
    k: &mut Driver,
    input_index: usize,
) -> F<(Value, Vec<Recorded>)> {
    let held_ray = |k: &Driver| -> F<_> {
        let (h, p, d) = w
            .hit(k.c)?
            .ok_or("lost original entrance collider during controlled braking or hold")?;
        Ok((h.distance_m, p, d))
    };
    let mut trace = Vec::new();
    for _ in 0..15 {
        trace.push(k.update(
            w,
            Input {
                motion: ZERO,
                jump: false,
            },
        )?);
    }
    assert_eq!(k.id.as_deref(), Some("level4:4286"));
    let (near, eye, dir) = held_ray(k)?;
    let original_body = sub(k.c, w.offset);
    let mut player = Player {
        world_position: original_body,
        server_position: original_body,
        body_euler: [0., dir[0].atan2(dir[2]).to_degrees(), 0.],
        inside_factory: false,
        in_elevator: false,
        in_hangar_ship_room: false,
        controller_enabled: true,
        teleporting_this_frame: false,
        teleported_last_frame: false,
        time_since_taking_gravity_damage: 1.,
        average_velocity: 0.,
        item_slots_in_factory: vec![],
        item_only_slot_in_factory: None,
    };
    let mut ingress = DetachedIngress::load(root, 42)?;
    let view = |t: usize, hold: bool, p: Vec3, d: Vec3| Frame {
        camera_position: p,
        camera_forward: d,
        dt: DT,
        realtime_seconds: (input_index + t) as f32 * DT,
        interact_held: hold,
        gates: Gates::default(),
    };
    let raw_pick = ingress
        .pick(&view(trace.len(), true, eye, dir), &player)?
        .ok_or("assembled ingress rejected valid continued source camera pick")?;
    assert_eq!(raw_pick.source_box, "level4:4525");
    assert!((raw_pick.distance_m - near).abs() < 2e-6);
    let mut attempts = Vec::new();
    let mut elapsed_frames = 0usize;
    for rejoin in [false, true] {
        let mut outcome = None;
        if rejoin {
            ingress.activate_detached_postgen_replay()?;
            for _ in 0..66 {
                trace.push(k.update(
                    w,
                    Input {
                        motion: ZERO,
                        jump: false,
                    },
                )?);
                let (_, p, d) = held_ray(k)?;
                let quiet = ingress.step(view(trace.len(), false, p, d), &mut player)?;
                assert!(matches!(quiet.result.outcome, Outcome::Idle));
                assert!(!quiet.may_publish_live);
            }
        }
        let mut count = 0usize;
        for _ in 0..110 {
            trace.push(k.update(
                w,
                Input {
                    motion: ZERO,
                    jump: false,
                },
            )?);
            let (_, p, d) = held_ray(k)?;
            assert_eq!(sub(k.c, w.offset), original_body);
            count += 1;
            let response = ingress.step(view(trace.len(), true, p, d), &mut player)?;
            assert!(!response.may_publish_live);
            match &response.result.outcome {
                Outcome::Holding { .. } => {}
                Outcome::Blocked { .. } if !rejoin => {
                    outcome = Some(response);
                    break;
                }
                Outcome::Travel {
                    now_inside: true, ..
                } if rejoin => {
                    outcome = Some(response);
                    break;
                }
                other => {
                    return Err(format!("unverified source entrance progression {other:?}").into())
                }
            }
        }
        let step = outcome.ok_or("original hold never completed")?;
        assert!((90..=92).contains(&count));
        if !rejoin {
            assert_eq!(player.world_position, original_body);
        }
        attempts.push(
            json!({"explicit_detached_postgen_callback":rejoin,"hold_frames":count,"event":step}),
        );
        elapsed_frames += count;
    }
    assert!(player.inside_factory);
    assert_eq!(player.world_position, [-16.356899, -219.46164, 65.89084]);
    assert!(
        ingress.readiness().is_err(),
        "isolated handoff must not promote live state"
    );
    Ok((
        json!({"actual_original_site_start":original_body,"pick_at_rest":raw_pick,"source_frames_taken_for_brake_wait_holds":trace.len(),
        "held_input_frames":elapsed_frames,"attempts":attempts,"final_detached_position":player.world_position,"live_ready":false}),
        trace,
    ))
}

fn route_main(root: &Path, here: &Path, w: &World) -> F<()> {
    let (c, s) = source_start(root, "south")?;
    let start = Driver::start(w, c, &s)?;
    let (base, lead) = initial_jump_script(&start, w)?;
    let tgt = [-112.65, 0., -17.65];
    let routes: Vec<Vec<Vec3>> = vec![
        vec![tgt],
        vec![[-91.8, 0., -17.65], tgt],
        vec![[-112.65, 0., -43.98], tgt],
        vec![[-96., 0., -38.], [-105., 0., -35.], [-109., 0., -23.], tgt],
        vec![[-90., 0., -36.], [-91., 0., -22.], [-112.65, 0., -22.], tgt],
        vec![[-98., 0., -43.], [-100., 0., -29.], [-106., 0., -22.], tgt],
        vec![
            [-92.65, 0., -49.],
            [-119., 0., -44.],
            [-118., 0., -24.],
            tgt,
        ],
    ];
    let mut best = None::<(f32, Driver, Vec<Recorded>, Vec<Vec3>, bool, Option<String>)>;
    for (i, way) in routes.into_iter().enumerate() {
        for jumps in [false, true] {
            let (last, path, error) = steering(&base, w, &way, jumps)?;
            let dist = xz(sub(last.c, w.target));
            let hit = w.hit(last.c)?;
            let blockers = path.iter().flat_map(|r| &r.blockers).fold(
                BTreeMap::<String, usize>::new(),
                |mut m, b| {
                    *m.entry(b.clone()).or_default() += 1;
                    m
                },
            );
            println!("Route {i}, jump recovery {jumps}, end={:?}; floor={:?}, distance XZ={dist:.3}, hit={:?}, frames={}, blockers={blockers:?}, error={error:?}",last.c,last.id,hit.as_ref().map(|h|h.0.distance_m),path.len());
            if hit.is_some() || best.as_ref().is_none_or(|b| dist < b.0) {
                best = Some((dist, last, path, way.clone(), jumps, error));
            }
            if hit.is_some() {
                break;
            }
        }
        if let Some((_, last, ..)) = &best {
            if w.hit(last.c)?.is_some() {
                break;
            }
        }
    }
    let (dist, last, path, way, jumps, error) = best.ok_or("no path evidence")?;
    let mut all = lead.clone();
    all.extend(path.clone());
    // Re-evaluate the selected complete input trace from the original bridge witness, independent of waypoint steering.
    let mut replay = start;
    let mut meters = 0.;
    let mut rec = Vec::new();
    for row in &all {
        let at = replay.c;
        let r = replay.update(w, row.input)?;
        if r.center != row.center || r.ground != row.ground || r.damage != row.damage {
            return Err("source fixed-update replay diverged".into());
        }
        meters += len(sub(r.center, at));
        rec.push(r);
    }
    assert_eq!(replay.c, last.c);
    let mut hit = Value::Null;
    if let Some((h, eye, d)) = w.hit(replay.c)? {
        hit = json!({"collider":h.source.collider_id,"distance":h.distance_m,"position":h.world_point,"camera_eye":eye,"camera_forward":d});
    }
    let (interaction, hooks) = if hit.is_null() {
        (Value::Null, Vec::new())
    } else {
        use_from_continuous_route(root, w, &mut replay, rec.len())?
    };
    let supports = rec.iter().filter_map(|x| x.ground.clone()).fold(
        BTreeMap::<String, usize>::new(),
        |mut m, b| {
            *m.entry(b).or_default() += 1;
            m
        },
    );
    let nav = read(&root.join("assets/original-experimentation-nav-source.json"))?;
    let report = json!({
        "scope":"original bridge witness onward, fixed Rust source-movement/Rapier capsule replay; no live game, no PhysX or completed dungeon",
        "source_nav_metadata_only":{"p_ptr":nav["typed_data_ref"],"tile_count":nav["tile_total"],"geometry_or_connectivity_used":false},
        "original_player":"level3:6903","capsule":"level3:4687","original_camera":"level3:3645","collision_mask":w.filter.layer_mask,
        "start":c,"start_support":s,"bridge_jump_end":base.c,"bridge_jump_end_support":base.id,"end":last.c,"ground":last.id,
        "waypoints":way,"recovery_jumps_allowed":jumps,"bridge_prefix_frames":lead.len(),"input_frames":rec.len(),"distance_m":meters,
        "closest_horizontal_at_selected_plan_end_m":dist,"source_support_frames":supports,"raw_query_hit":hit,"traversable_approach":!hit.is_null(),
        "no_initial_overlap_replayed":true,"max_fall_damage":last.maximum_damage,"final_candidate_termination":error,"input_trace":rec,
        "held_input_boundary":interaction,"brake_and_standing_input_trace":hooks
    });
    let path = here.join("private/bridge-to-factory-entrance.json");
    std::fs::write(&path, serde_json::to_string_pretty(&report)?)?;
    println!(
        "Verified route report: {path:?}. Reach={} frames={} {:.3}m",
        !hit.is_null(),
        all.len(),
        meters
    );
    Ok(())
}

fn main() -> F<()> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.parent().ok_or("missing root")?;
    let w = World::load(root)?;
    if std::env::args().nth(1).as_deref() != Some("--scout") {
        return route_main(root, here, &w);
    }
    println!(
        "original controller offset {:?}, height={}, radius={}, steps={}, slope={}",
        w.offset,
        w.capsule.dimensions.height,
        w.capsule.dimensions.radius,
        w.capsule.step_offset,
        w.capsule.slope_limit_degrees
    );
    let mut summaries = Vec::new();
    for side in ["south", "north"] {
        let (c, s) = source_start(root, side)?;
        let start = Driver::start(&w, c, &s)?;
        for ratio in [0., 0.2, -0.2, 0.4, -0.4, 0.7, -0.7, 1., -1.] {
            for mode in [0, 1] {
                let mut k = start.clone();
                let mut jumps = 0;
                let mut record = Vec::new();
                let dir = unit([-1., 0., ratio]);
                let mut error = None;
                for i in 0..220 {
                    let jump = k.id.is_some()
                        && k.jump_frames.is_none()
                        && jumps < 3
                        && (mode == 0 || i > 11);
                    if jump {
                        jumps += 1;
                    }
                    match k.update(&w, Input { motion: dir, jump }) {
                        Ok(r) => record.push(r),
                        Err(e) => {
                            error = Some(e.to_string());
                            break;
                        }
                    }
                }
                let mut blocks = BTreeMap::<String, usize>::new();
                for r in &record {
                    for b in &r.blockers {
                        *blocks.entry(b.clone()).or_default() += 1;
                    }
                }
                let close = record
                    .iter()
                    .map(|r| r.center[0])
                    .reduce(f32::min)
                    .unwrap_or(start.c[0]);
                println!("{side} ratio {ratio}, delay {mode}: best {close:0.3}, end {:?} floor={:?} J={jumps}, block {blocks:?} error {error:?}",k.c,k.id);
                summaries.push(json!({"side":side,"ratio":ratio,"delay_kind":mode,"max_west_x":close,"end":k.c,"ground":k.id,"error":error,"trace":record}));
            }
        }
    }
    std::fs::write(
        here.join("private/bridge-jump-scout.json"),
        serde_json::to_string(&summaries)?,
    )?;
    Ok(())
}
