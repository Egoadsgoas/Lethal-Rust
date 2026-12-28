//! Test-only integration. Native collider casts/registered stock item shape,
//! exact source callbacks. Explicitly not a new game runner or claimed sale
//! from a visible client. No prototype substitutes for the original shapes.
#[path = "../../gordion-walk-qa/tests/gordion_walk.rs"]
mod walk;

use lre_original_company_sale as desk;
use lre_original_gordion_return::{
    desk_link::{DeskReceiptMailbox, MailboxStage},
    BoardingAtSourceCallback, CrewObservation, Event, GordionReturn, Phase, RolloverInputs,
    ShipObservation, Source,
};
use lre_original_runtime::quota::{Clock, Quota};
use lre_original_scrap_port::company::{
    finish_source_placement_world, source_placement_ray, LocalActorGate, ObservedGround,
};
use rapier3d::{
    na::{Matrix4, Point3, Quaternion, Translation3, UnitQuaternion, Vector3},
    parry::{
        query::intersection_test,
        shape::{Ball, Cuboid},
    },
    prelude::{
        ColliderBuilder, ColliderHandle, ColliderSet, IslandManager, Isometry, RigidBodySet,
    },
};
use serde_json::{json, Value};
use std::{num::NonZeroU64, path::Path};

type F<T> = Result<T, Box<dyn std::error::Error>>;
const SHEET: &str = "sharedassets1.assets:17553";
const STOCK_VALUE: i32 = 18; // explicit prior synchronized value in the isolated held-item test input
const VISIT: u64 = 701;
fn original<T>(v: std::result::Result<T, desk::Reject>) -> F<T> {
    v.map_err(|e| format!("original desk gate: {e:?}").into())
}
fn source_json(p: &Path) -> F<Value> {
    Ok(serde_json::from_slice(&std::fs::read(p)?)?)
}
fn pos3(v: &Value) -> F<[f32; 3]> {
    let p: [f32; 3] = serde_json::from_value(v.clone())?;
    if p.iter().any(|a| !a.is_finite()) {
        return Err("nonfinite original position".into());
    }
    Ok(p)
}
fn xyz(v: &Value) -> F<Vector3<f32>> {
    Ok(Vector3::from([
        v["x"].as_f64().ok_or("source x")? as f32,
        v["y"].as_f64().ok_or("source y")? as f32,
        v["z"].as_f64().ok_or("source z")? as f32,
    ]))
}
fn matrix(v: &Value) -> F<Matrix4<f32>> {
    let raw: [[f32; 4]; 4] = serde_json::from_value(v.clone())?;
    if raw[3] != [0., 0., 0., 1.] || raw.iter().flatten().any(|x| !x.is_finite()) {
        return Err("invalid actual source TRS".into());
    }
    Ok(Matrix4::from_fn(|r, c| raw[r][c]))
}

/// Limited underlying original :3338 bell → :2915 actual noise listener →
/// :3320 SilentCalm wake branch. The local door callback remains separate.
/// Latched only from the bench's known authored state, never a caller weather mood.
struct SilentCalmProbe {
    cooldown: f32,
    delay: f32,
    sensitivity: f32,
    loudness: f32,
    hearing: f32,
    opened_server: bool,
    open_locally_received: bool,
}
impl SilentCalmProbe {
    fn source(root: &Path, a: &Value) -> F<Self> {
        let b = &a["bell"];
        let d = &a["desk"];
        let t = &b["press_interaction"];
        assert_eq!(t["box"]["source_id"], "level7:2943");
        assert_eq!(t["source_id"], "level7:3273");
        assert_eq!(t["persistent_event"]["m_Target"]["ref"], "level7:3338");
        assert_eq!(t["persistent_event"]["m_MethodName"], "TriggerAnimation");
        assert_eq!(
            b["actuator"]["native_fields"]["triggerAnimator"]["ref"],
            "level7:3154"
        );
        assert_eq!(
            b["actuator"]["native_fields"]["thisAudioSource"]["ref"],
            "level7:3124"
        );
        assert_eq!(b["actuator"]["native_fields"]["animationString"], "press");
        assert_eq!(b["actuator"]["native_fields"]["makeAudibleNoise"], 1);
        assert_eq!(b["actuator"]["native_fields"]["triggerByChance"], 0);
        assert_eq!(
            b["original_audio_clip_pointer"]["ref"],
            "sharedassets7.assets:94"
        );
        assert_eq!(b["no_direct_sale_event"], true);
        assert_eq!(t["fields"]["holdInteraction"], 0);
        assert_eq!(t["fields"]["interactCooldown"], 1);
        assert_eq!(t["fields"]["twoHandedItemAllowed"], 0);
        assert_eq!(
            d["initial_mood_source"]["source_id"],
            "sharedassets3.assets:34524"
        );
        assert_eq!(
            d["initial_mood_source"]["native_fields"]["mustBeWokenUp"],
            1
        );
        assert_eq!(d["native_fields"]["doorOpen"], 0);
        assert_eq!(d["native_fields"]["timesHearingNoise"].as_f64(), Some(0.));
        assert_eq!(
            d["native_fields"]["currentMood"]["ref"],
            "sharedassets3.assets:34524"
        );

        // RoundManager.PlayAudibleNoise uses layer mask 8912896. Bind the actual
        // :2915 BoxCollider on the :3320 listener GameObject, not the pick :3052.
        let scene =
            source_json(&root.join("assets/gordion-world-fixture/collision-manifest.json"))?;
        let native_row: lre_original_physics::SourceCollider = serde_json::from_value(
            scene["colliders"]
                .as_array()
                .ok_or("no native colliders")?
                .iter()
                .find(|r| r["collider_id"] == "level7:2915")
                .ok_or("native source listener collider absent")?
                .clone(),
        )?;
        assert_eq!(native_row.game_object_id, "level7:171");
        assert_eq!(d["source_host"]["object_id"], "level7:171");
        assert!(native_row.is_active() && native_row.kind == "BoxCollider");
        assert_ne!(8912896_u32 & (1 << native_row.layer), 0);
        let source_cross = matrix(&d["source_host"]["worldMatrixUnityRowMajor"])?;
        let trap = native_row
            .fields
            .center
            .ok_or("no actual source collider center")?;
        let size = native_row
            .fields
            .size
            .ok_or("no actual source shape size")?;
        let col_center = source_cross.transform_point(&Point3::new(trap.x, trap.y, trap.z));
        assert_eq!(native_row.box_center(), Some(col_center.coords.into()));
        let sphere_at = pos3(&t["box"]["world_position_unity"])?;
        let desk_position = pos3(&d["source_pick_ray_host"]["box"]["world_position_unity"])?;
        assert!((Vector3::from(sphere_at) - Vector3::from(desk_position)).norm() <= 9.);
        let detect = intersection_test(
            &Isometry::translation(sphere_at[0], sphere_at[1], sphere_at[2]),
            &Ball::new(18.),
            // Authored :2915 basis is a rigid half turn and equal 1m dimensions.
            &Isometry::translation(col_center.x, col_center.y, col_center.z),
            &Cuboid::new(Vector3::new(size.x, size.y, size.z) * 0.5),
        )
        .map_err(|_| "native source sphere/box query failure")?;
        assert_eq!(size.x, 1.);
        assert_eq!(size.y, 1.);
        assert_eq!(size.z, 1.);
        assert_eq!(source_cross[(0, 0)], -1.);
        assert_eq!(source_cross[(1, 1)], 1.);
        assert_eq!(source_cross[(2, 2)], -1.);
        assert!(detect);
        let delay = t["fields"]["cooldownTime"]
            .as_f64()
            .ok_or("no original bell cooldown")? as f32;
        let loudness = b["actuator"]["native_fields"]["noiseLoudness"]
            .as_f64()
            .ok_or("no original bell loudness")? as f32;
        let sensitivity = d["initial_mood_source"]["native_fields"]["sensitivity"]
            .as_f64()
            .ok_or("no original mood sensitivity")? as f32;
        assert_eq!(delay, 0.4);
        assert_eq!(loudness, 1.25);
        assert_eq!(sensitivity, 0.7);
        Ok(Self {
            cooldown: 0.,
            delay,
            sensitivity,
            loudness,
            hearing: 0.,
            opened_server: false,
            open_locally_received: false,
        })
    }
    fn tick(&mut self, dt: f32) {
        assert!(dt.is_finite() && dt >= 0.);
        if self.cooldown >= 0. {
            self.cooldown -= dt;
        }
    }
    fn press_with_original_audible_callback(&mut self, witness: &Value) -> F<bool> {
        if self.cooldown >= 0.
            || self.opened_server
            || witness["closest_source"] != "level7:2943"
            || !(0. ..=3.)
                .contains(&(witness["distance_m"].as_f64().ok_or("native bell hit")? as f32))
        {
            return Err("stock cooldown/pick/open branch not eligible".into());
        }
        self.cooldown = self.delay;
        // Exact actor-accepted Bell :3338 emits noiseID400, with threshold
        // verified separately from target geometry/setup. This isolated branch
        // starts open ship doors, one host and no other audible scene noises.
        assert!(self.loudness > 0.4);
        self.hearing += self.sensitivity * (self.loudness + 0.3) / 1.;
        self.opened_server = self.hearing >= 5.0;
        if self.opened_server {
            self.hearing = 0.;
        }
        Ok(self.opened_server)
    }
    fn observe_local_open_shut_door(&mut self, source: &str, requested_open: bool) -> F<()> {
        if source != "level7:3320"
            || !self.opened_server
            || !requested_open
            || self.open_locally_received
        {
            return Err("unmatched original OpenShutDoor local callback".into());
        }
        self.open_locally_received = true;
        Ok(())
    }
    fn flag(&self) -> desk::ObservedDoor {
        desk::ObservedDoor {
            door_open: self.open_locally_received,
            attacking: false,
            in_grabbing_animation: false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Owner {
    HeldByOriginalPlayer,
    AuthoredCounterContainer,
}
/// Actual isolated Rapier collider handle for the source Item. Runtime
/// carrying history is an explicit observed input, not manufactured by route.
struct OneObservedProp {
    id: NonZeroU64,
    colliders: ColliderSet,
    handle: ColliderHandle,
    owner: Option<Owner>,
    offset: Vector3<f32>,
    rotation: UnitQuaternion<f32>,
}
impl OneObservedProp {
    fn from_held_source(fixture: &Value, id: NonZeroU64) -> F<Self> {
        let item = &fixture["items"][SHEET];
        assert_eq!(
            fixture["source_spawning_level"],
            "sharedassets3.assets:34528"
        );
        assert_eq!(item["source_prefab_id"], "sharedassets1.assets:7470");
        assert_eq!(item["native_pickup_fields"]["itemProperties"]["ref"], SHEET);
        assert_eq!(item["shape_source_id"], "sharedassets1.assets:15381");
        assert_eq!(item["source_prefab_layer"], 6);
        assert_eq!(item["native_item_fields"]["isScrap"], 1);
        assert_eq!(item["native_item_fields"]["twoHanded"], 0);
        let tr = &item["ancestry"][0];
        let scale = xyz(&tr["localScale"])?;
        let rot = &tr["localRotation"];
        let rotation = UnitQuaternion::new_normalize(Quaternion::from_parts(
            rot["w"].as_f64().ok_or("source held rotation")? as f32,
            xyz(rot)?,
        ));
        let c = &item["original_collider_fields"];
        let offset = xyz(&c["m_Center"])?.component_mul(&scale);
        let size = xyz(&c["m_Size"])?.component_mul(&scale) * 0.5;
        let mut colliders = ColliderSet::new();
        let handle = colliders.insert(
            ColliderBuilder::cuboid(size.x, size.y, size.z)
                .enabled(false)
                .build(),
        );
        Ok(Self {
            id,
            colliders,
            handle,
            owner: Some(Owner::HeldByOriginalPlayer),
            offset,
            rotation,
        })
    }
    fn place_under_original_counter(&mut self, p: [f32; 3], container: &Value) -> F<()> {
        if self.owner != Some(Owner::HeldByOriginalPlayer)
            || container["source_id"] != "level7:3394"
        {
            return Err("missing actual held object or original counter parent".into());
        }
        let parent = matrix(&container["owner"]["worldMatrixUnityRowMajor"])?;
        let as_point = Point3::from(p);
        let relative = parent
            .try_inverse()
            .ok_or("original counter inverse")?
            .transform_point(&as_point);
        let put = parent.transform_point(&relative);
        assert!((put - as_point).norm() < 0.00001);
        // Calculate original target center in the parent and apply the exact
        // source OBB without claiming UpdateFallPosition/Unity item bounce.
        // Authored fixture rotation is a fixed observed replay input only.
        let space = Isometry::from_parts(
            Translation3::from(put.coords + self.rotation * self.offset),
            self.rotation,
        );
        let col = self
            .colliders
            .get_mut(self.handle)
            .ok_or("no original held collider")?;
        col.set_position(space);
        assert_eq!(col.position(), &space);
        self.owner = Some(Owner::AuthoredCounterContainer);
        Ok(())
    }
    fn despawn_report(&mut self, roster: &[NonZeroU64]) -> F<Vec<NonZeroU64>> {
        if roster != [self.id] || self.owner != Some(Owner::AuthoredCounterContainer) {
            return Err("original paid ID does not match registered desk prop".into());
        }
        self.colliders
            .remove(
                self.handle,
                &mut IslandManager::new(),
                &mut RigidBodySet::new(),
                true,
            )
            .ok_or("original actor collider not registered before removal")?;
        self.owner = None;
        Ok(if self.absolute_absence() {
            vec![self.id]
        } else {
            vec![]
        })
    }
    fn absolute_absence(&self) -> bool {
        self.owner.is_none() && !self.colliders.contains(self.handle)
    }
}

/// Sample the authenticated source elevator clip at its exact membership
/// event. No free post-exit teleport: this consumes the physical lever pose.
fn original_carrier_membership_at_callback(
    assets: &Path,
    body_in_landed_space: [f32; 3],
    clip: &str,
    time: f32,
) -> F<(String, [f32; 3])> {
    use lre_original_physics::{
        departure::HangarDepartureMotion, door::HangarDoorAnimation, ShipCollision, TriggerPolicy,
    };
    let mut w = ShipCollision::load(assets.join("ship-collision-fixture/manifest.json"))?;
    let door = HangarDoorAnimation::load(assets.join("original-ship-door-curves.json"))?;
    let (_, duration) = door
        .clip_range("ShipDoorOpen")
        .ok_or("source hatch open duration")?;
    let hatch = w.apply_hangar_door_clip(&door, "ShipDoorOpen", duration)?;
    let mover = HangarDepartureMotion::load(assets)?;
    let pose = mover.apply(&mut w, clip, f64::from(time), Some(&hatch))?;
    let shift = pose.boarded_transport()?;
    let p = w.original_player_capsule("level3:4687")?;
    let c = std::array::from_fn(|i| {
        body_in_landed_space[i] + [p.center_local.x, p.center_local.y, p.center_local.z][i]
    });
    let filter = w.filter_for_unity_layer(3, TriggerPolicy::Exclude)?;
    let native = w.probe_carried_capsule(
        shift.point(c),
        shift.direction([0., 1., 0.]),
        p.dimensions,
        0.008,
        filter,
    )?;
    assert!(native.penetrating.is_empty());
    let contact = native
        .support
        .ok_or("original oriented player lost carried floor")?;
    let root = shift.point(body_in_landed_space);
    for id in ["level3:4288", "level3:4211", "level3:4252"] {
        let [lo, hi] = w.world_bounds(id).ok_or("native transported room volume")?;
        assert!((0..3).all(|i| root[i] >= lo[i] && root[i] <= hi[i]));
        let raised = [root[0], root[1] + 0.25, root[2]];
        assert!((0..3).all(|i| raised[i] >= lo[i] && raised[i] <= hi[i]));
    }
    Ok((contact.source, root))
}

#[test]
#[ignore = "uses owner-local genuine Gordion and pre-recorded source catwalk inputs; no game window"]
fn revalidated_walk_bell_counter_receipt_and_source_departure_boundary() -> F<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("owner original-port")?;
    let assets = root.join("assets");
    // The test owns a new Rust slot. Never load a selected game save or take a
    // slot name from outside this process. Keep the receipt for a separate reader.
    use lre_original_progress_save::orbit::{Commit, OrbitSlot};
    use lre_original_return_orbit_save::OrbitSources;
    let sources = OrbitSources::load(&assets)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
    let label = format!("qa-paid-{:x}-{stamp:x}", std::process::id());
    let slot = OrbitSlot::slot(&label)?;
    let revision = slot.revision(&sources.catalog)?;
    assert_eq!(revision.number(), None);
    // Run same complete capsule casts now; old generated Gordion JSON alone is not proof.
    let route = walk::replay_gordion(root)?;
    assert_eq!(route["scene"], "level7");
    assert_eq!(route["native_destination"], "sharedassets3.assets:34522");
    assert_eq!(route["first_gordion_floor"], "level7:2961");
    assert_eq!(
        route["ladder_dispatch_rejected_by"]["source"],
        "level7:2822"
    );
    assert_eq!(route["walk_ticks"], 299);
    assert_eq!(route["counter"]["closest_source"], "level7:3052");
    assert_eq!(
        route["bell_from_same_pose"]["closest_source"],
        "level7:2943"
    );
    assert_eq!(
        route["counter"]["body"],
        route["bell_from_same_pose"]["body"]
    );
    let a = source_json(&assets.join("original-gordion-deposit.json"))?;
    let mut wake = SilentCalmProbe::source(root, &a)?;
    let f = source_json(&assets.join("gordion-sale-items-fixture/manifest.json"))?;
    let mut prop = OneObservedProp::from_held_source(&f, NonZeroU64::new(811).unwrap())?;
    let gate = LocalActorGate {
        verified_local_actor: route["stock_controller"] == "level3:4687",
        validated_current_pickup_and_hover: route["counter"]["closest_source"]
            == desk::DESK_COLLIDER
            && route["counter"]["distance_m"]
                .as_f64()
                .is_some_and(|v| v <= 3.),
        holding_object: prop.owner == Some(Owner::HeldByOriginalPlayer),
        grabbing_object_animation: false,
        desk_grabbing_objects_animation: false,
        active_child_grabbables: 0,
    };
    let [min, max] = walk::replay_gordion_counter_aabb(root)?;
    // Explicit deterministic random sample of the original .bounds domain.
    let xz = [
        min[0] + (max[0] - min[0]) * 0.43,
        min[2] + (max[2] - min[2]) * 0.67,
    ];
    let actual = source_placement_ray(gate, xz, min, max)?;
    let miss = walk::replay_gordion_drop_ray(
        root,
        actual.origin_world,
        actual.direction,
        actual.max_distance_m,
        actual.physics_layer_mask,
        actual.includes_triggers,
    )?;
    assert!(
        miss.is_none(),
        "only the original empty counter modifier is scoped"
    );
    let offset = f["items"][SHEET]["native_item_fields"]["verticalOffset"]
        .as_f64()
        .ok_or("source vertical offset")? as f32;
    let pos = finish_source_placement_world(actual, ObservedGround::RealMiss, offset)?;
    assert_eq!(pos, [xz[0], min[1] + offset, xz[1]]);
    assert!(prop
        .place_under_original_counter(pos, &Value::Null)
        .is_err());
    assert_eq!(prop.owner, Some(Owner::HeldByOriginalPlayer));
    let evidence = &a["desk"];
    prop.place_under_original_counter(pos, &evidence["native_desk_item_container"])?;

    let auth = desk::Authority {
        visit: NonZeroU64::new(VISIT).unwrap(),
        original_level_pptr: desk::DESTINATION,
        original_desk_receiver_pptr: desk::DESK_RECEIVER,
        landed_and_active: true,
        is_server: true,
        local_client_is_host: true,
        connected_players: 1,
    };
    let d = original(desk::Source::load(
        &assets.join("original-gameplay-serialized.json"),
        &assets.join("original-gordion-deposit.json"),
    ))?;
    let mut d = original(d.open_desk(auth))?;
    original(
        d.place_committed(
            auth,
            desk::PlacementCommit {
                gate_before_transfer: gate,
                original_pick_collider_pptr: route["counter"]["closest_source"]
                    .as_str()
                    .ok_or("counter pick")?,
                original_interact_trigger_pptr: evidence["source_pick_ray_host"]["source_id"]
                    .as_str()
                    .ok_or("bound actual source InteractTrigger")?,
                original_selected_held_instance: prop.id,
                actual_placed_instance: prop.id,
                actual_parent_container_pptr: evidence["native_desk_item_container"]["source_id"]
                    .as_str()
                    .ok_or("parent")?,
                transfer_confirmed: prop.owner == Some(Owner::AuthoredCounterContainer)
                    && prop.colliders.contains(prop.handle),
                actual_item_pptr: SHEET,
                actual_scrap_value: STOCK_VALUE,
            },
        ),
    )?;
    assert_eq!(original(d.advance_wait(auth, wake.flag(), 11.))?, None);
    assert_eq!(d.grab_timer(), 10.);

    // Independent stock bell cursor: five valid audible callbacks, not five
    // raw keydowns; rejected if cooldown equality or aiming at the desk.
    assert!(wake
        .press_with_original_audible_callback(&route["bell_from_same_pose"])
        .is_err());
    let mut accepted = 0;
    for n in 0..5 {
        for _ in 0..26 {
            wake.tick(1. / 60.);
        }
        assert!(wake
            .press_with_original_audible_callback(&route["counter"])
            .is_err());
        assert_eq!(
            wake.press_with_original_audible_callback(&route["bell_from_same_pose"])?,
            n == 4
        );
        accepted += 1;
        if n < 4 {
            assert!(wake
                .observe_local_open_shut_door("level7:3320", true)
                .is_err());
        }
        wake.tick(0.);
        assert!(wake
            .press_with_original_audible_callback(&route["bell_from_same_pose"])
            .is_err());
    }
    assert_eq!(original(d.advance_wait(auth, wake.flag(), 12.))?, None);
    assert!(wake
        .observe_local_open_shut_door("level7:3154", true)
        .is_err());
    wake.observe_local_open_shut_door("level7:3320", true)?;
    assert_eq!(original(d.advance_wait(auth, wake.flag(), 10.))?, None);
    assert_eq!(original(d.advance_wait(auth, wake.flag(), 1. / 60.))?, None);
    let hook = original(d.advance_wait(auth, wake.flag(), 1. / 60.))?
        .ok_or("original hook never armed")?;
    let target = evidence["original_selling_callback"].clone();
    let t = target["time_s"]
        .as_f64()
        .ok_or("exact sale callback time")? as f32;
    let ev = desk::AnimationEvent {
        hook,
        animator_pptr: target["animator_ref"].as_str().ok_or("Animator identity")?,
        clip_pptr: target["clip_ref"].as_str().ok_or("original clip")?,
        receiver_pptr: target["receiver_ref"].as_str().ok_or("Receiver")?,
        original_method: target["name"].as_str().ok_or("Named source event")?,
        authored_time_s: t,
        previous_clip_s: t.next_down(),
        sampled_clip_s: t,
    };
    let source = Source::load(&assets)?;
    let mut q = Quota::new(source.clock_settings());
    q.sold = 120;
    q.credits = 40;
    q.time_left = 1080.;
    q.refresh_buying_rate(source.clock_settings());
    q.refresh_deadline(source.clock_settings());
    let mut book = desk::Accounts {
        group_credits: q.credits,
        quota_fulfilled: q.sold,
        stats_scrap_value_collected: 120,
    };
    let before = book;
    assert!(d
        .pay(
            auth,
            desk::AnimationEvent {
                sampled_clip_s: t.next_down(),
                ..ev
            },
            q.buying_rate,
            &mut book
        )
        .is_err());
    assert_eq!(book, before);
    let receipt = original(d.pay(auth, ev, q.buying_rate, &mut book))?;
    assert!(d.pay(auth, ev, q.buying_rate, &mut book).is_err());
    let profit = receipt.profit();
    assert_eq!(book.group_credits, 40 + profit);
    assert_eq!(book.quota_fulfilled, 120 + profit);
    assert_eq!(book.stats_scrap_value_collected, 120 + profit);
    let mut mailbox = DeskReceiptMailbox::new(auth.visit);
    mailbox
        .store_after_pay(receipt, q, before.stats_scrap_value_collected)
        .map_err(|e| e.why)?;
    assert!(prop.colliders.contains(prop.handle));
    assert!(mailbox.take_settled_ledger().is_none());
    mailbox.acknowledge_local_desk_frame(&mut d, auth, true, book)?;
    let roster = mailbox
        .pending_native_despawn_roster()
        .ok_or("native remove receipt")?;
    assert!(mailbox.stage() == MailboxStage::AwaitingNativeAbsence);
    let observed_absent = prop.despawn_report(roster)?;
    assert!(prop.absolute_absence());
    mailbox.observe_absent_on_native_frame(VISIT, &observed_absent)?;
    let paid = mailbox
        .take_settled_ledger()
        .ok_or("no source-paid result")?;
    assert_eq!(paid.quota().credits, book.group_credits);
    assert_eq!(paid.quota().sold, book.quota_fulfilled);
    assert_eq!(
        paid.stats_scrap_value_collected(),
        book.stats_scrap_value_collected
    );

    // This outbound route ended at the counter. Refuse to treat paid or
    // despawn as a successful return lever, aboard body, or scene detach.
    let bench_at_counter = CrewObservation {
        visit: VISIT,
        source: source.destination.clone(),
        source_scene_at_additive_index_one: true,
        loaded_scenes: 2,
        connected_players: 1,
        host: true,
        challenge: false,
        source_ship_has_landed_before_manual_leave: true,
        original_manual_leave_callback_delivered: false,
        moving_global_time_forward: false,
    };
    let clock = Clock {
        global: 100.,
        end_global: 1120.,
        local: 450.,
        ..Clock::default()
    };
    let not_yet = match GordionReturn::start_after_verified_desk_clearance(
        source.clone(),
        bench_at_counter.clone(),
        clock,
        paid,
    ) {
        Err(wait) => wait,
        Ok(_) => return Err("paid receipt fabricated a physical return".into()),
    };
    // Native return geometry separate from Unity callbacks. It recomputes
    // the forward actor and returns from exactly the same post-clear point.
    let reverse = walk::replay_gordion_reverse(root)?;
    assert_eq!(reverse["start_body"], route["counter"]["body"]);
    assert_eq!(reverse["ladder_pick"], "level3:4329");
    assert_eq!(reverse["ladder_source"], "level3:6896");
    assert_eq!(reverse["first_ship_floor"], "level3:4195");
    assert_eq!(reverse["inside_floor"], "level3:4197");
    let bounds = reverse["overlapping_stock_room_sensors"]
        .as_array()
        .ok_or("no original boarding bounds")?;
    let actually_boarded = ["level3:4288", "level3:4211", "level3:4252"]
        .iter()
        .all(|id| bounds.iter().any(|b| b == *id));
    assert!(actually_boarded);
    // Original manual lever delivery still requires its owning runtime
    // callback. This is a separate source replay on the real boarded pose.
    let ground_lever = &reverse["lever_pick"];
    assert_eq!(ground_lever["source_collider"], "level3:4268");
    assert_eq!(ground_lever["trigger"], "level3:6891");
    assert_eq!(ground_lever["actor"], "level3:7315");
    assert_eq!(ground_lever["floor"], "level3:4197");
    assert!(ground_lever["m"]
        .as_f64()
        .is_some_and(|v| (0. ..=3.).contains(&v)));
    assert_eq!(ground_lever["callback"], "PullLever");
    let timings = lre_original_mission_session::assets::Sources::load(&assets, 1)?;
    let exact_hold_s = timings.lever_hold_seconds();
    let animation_s = timings.lever_animation_seconds();
    assert_eq!(
        ground_lever["stock_hold_s"].as_f64().map(|x| x as f32),
        Some(exact_hold_s)
    );
    let after_threshold = exact_hold_s + (1. / 60.);
    assert!(after_threshold > exact_hold_s); // strict HUD hold; not an instant key click
    let mut crew = lre_original_mission_flow::landing::CrewShip {
        landed: true,
        ..Default::default()
    };
    let mut original_lever = lre_original_mission_flow::landing::Lever {
        single_player_enabled: true,
        trigger_interactable: true,
        pulled: true,
        ready_to_push: true,
        ..Default::default()
    };
    assert_eq!(
        original_lever.preview_animation(crew, false, 2, 0),
        lre_original_mission_flow::landing::LeverAnimation::PushLeave
    );
    assert_eq!(animation_s, 1.67_f32);
    // Hook delivered below in the isolated managed step, not an actual
    // Unity special-animation producer. Still uses the stock host-zero gate.
    assert_eq!(original_lever.end_game(&mut crew, false, 0), Some(0));
    assert!(crew.landed && crew.leaving && !crew.left_automatically);

    let separate_source_replay = CrewObservation {
        original_manual_leave_callback_delivered: true,
        ..bench_at_counter
    };
    let mut r = GordionReturn::start_after_verified_desk_clearance(
        source,
        separate_source_replay,
        clock,
        not_yet.paid,
    )
    .map_err(|e| e.why)?;
    assert_eq!(r.phase(), Phase::ShipLeavePlaying);
    let (clip, seconds) = r.source_clip();
    let clip = clip.to_owned();
    let (observed_support, transported_aboard) = original_carrier_membership_at_callback(
        &assets,
        pos3(&ground_lever["body"])?,
        &clip,
        seconds,
    )?;
    assert_eq!(observed_support, "level3:4197");
    assert!(r
        .advance_original_departure_clip(
            &clip,
            seconds,
            Some(BoardingAtSourceCallback {
                local_alive: true,
                is_in_elevator: false
            })
        )
        .is_err());
    assert!(r.unload_request().is_none());
    assert_eq!(r.quota().credits, book.group_credits);
    assert_eq!(
        r.verified_sale_stats_scrap_value_collected(),
        Some(book.stats_scrap_value_collected)
    );
    assert_eq!(
        r.advance_original_departure_clip(
            &clip,
            seconds,
            Some(BoardingAtSourceCallback {
                local_alive: true,
                is_in_elevator: actually_boarded && observed_support == "level3:4197"
            })
        )?,
        Some(Event::ShipHasLeftCloseHatch)
    );
    assert_eq!(
        r.advance_managed_wait(2.)?,
        Some(Event::RequestActualAdditiveUnload)
    );
    let request = r.unload_request().unwrap();
    assert_eq!(request.visit, VISIT);
    // Below is the original source callback protocol in an isolated replay;
    // no actual GPU scene/EndOfGame/revive producer ran in this test.
    let restored_ship = ShipObservation {
        visit: VISIT,
        source_scene_count: 1,
        observed_local_players: 1,
        connected_players: 1,
        loaded_scene7_on_gpu_or_physics: false,
        dungeon_generating: false,
        route_or_credit_delivery_pending: false,
    };
    assert!(r.acknowledge_actual_unload(restored_ship).is_err());
    r.acknowledge_original_unload_dispatch(&request)?;
    r.observe_next_source_frame()?;
    assert!(r
        .acknowledge_actual_unload(ShipObservation {
            loaded_scene7_on_gpu_or_physics: true,
            ..restored_ship
        })
        .is_err());
    r.acknowledge_actual_unload(restored_ship)?;
    r.receive_end_game(1, 1)?;
    assert_eq!(
        r.advance_managed_wait(1.)?,
        Some(Event::SwapMapMonitorToInfo)
    );
    assert_eq!(
        r.advance_managed_wait(0.75)?,
        Some(Event::NoTimedStatsMusic)
    );
    assert_eq!(
        r.advance_managed_wait(0.25)?,
        Some(Event::SourcePropsCleanupDue)
    );
    assert_eq!(
        r.observe_original_cleanup_done(restored_ship)?,
        Event::ImmediateReviveAfterUntimedCleanup
    );
    r.observe_revived_local_survivor(restored_ship)?;
    assert_eq!(
        r.advance_managed_wait(3.)?,
        Some(Event::DayAdvancedAndMarketRefreshDue)
    );
    r.advance_managed_wait(1.7)?;
    assert_eq!(
        r.observe_all_players_have_revived_host_gate(restored_ship, 1)?,
        Event::SetNewProfitQuotaHostDue
    );
    assert!(r
        .receive_original_set_ship_ready_to_land(restored_ship)
        .is_err());
    let Event::SourceQuotaDeliveryDue(msg) = r.calculate_original_host_quota(RolloverInputs {
        original_quota_start_furniture_luck: &[],
        original_range_zero_to_one: 0.31,
    })?
    else {
        return Err("isolated original quota host callback expected".into());
    };
    assert_eq!(r.quota().credits, book.group_credits);
    r.receive_original_local_quota_broadcast(msg)?;
    r.receive_original_set_ship_ready_to_land(restored_ship)?;
    let stable = r.sealed_stable_orbit_observation()?;
    assert_eq!(stable.quota().credits, book.group_credits + msg.overtime);
    assert_eq!(stable.quota().target, msg.target);
    assert_eq!(
        stable.verified_sale_stats_scrap_value_collected(),
        Some(book.stats_scrap_value_collected)
    );

    let cleared = stable.cleared_payment().ok_or("lost paid identity")?;
    assert_eq!(cleared.visit.get(), VISIT);
    assert_eq!(cleared.sequence, hook.sequence());
    assert_eq!(cleared.removed, [prop.id]);
    assert_eq!(cleared.paid, profit);
    assert_eq!(cleared.credits_before, before.group_credits);
    assert_eq!(cleared.credits_after, book.group_credits);
    assert_eq!(cleared.quota_before, before.quota_fulfilled);
    assert_eq!(cleared.quota_after, book.quota_fulfilled);
    let plan = stable.prepare_paid_save(&sources, &slot, &revision)?;
    assert_eq!(slot.revision(&sources.catalog)?.number(), None);
    assert_eq!(slot.commit(&sources.catalog, &plan)?, Commit::Written { revision: 1 });
    assert_eq!(slot.commit(&sources.catalog, &plan)?, Commit::AlreadyCommitted { revision: 1 });
    let updated = slot.revision(&sources.catalog)?;
    assert_eq!(updated.number(), Some(1));
    assert!(stable.prepare_paid_save(&sources, &slot, &updated).is_err());
    let saved = json!({
        "label":label, "visit":VISIT, "receipt":cleared, "revision":updated.number(),
        "route":stable.route().route_index, "scene":stable.route().scene_name,
        "credits":stable.quota().credits, "sold":stable.quota().sold,
        "target":stable.quota().target, "passed":stable.quota().fulfilled_count,
        "deadline_s":stable.quota().time_left as i32, "overtime":msg.overtime
    });
    println!("QA_PAID_WRITE={saved}");
    let summary = json!({
        "saved":saved,
        "scope":"Physical original out/back, native registered object transfer, and detached authored callbacks; no interactive game or live callback integration.",
        "route_shapes":"native 150 Level7","walk_ticks":route["walk_ticks"],
        "counter_hit_m":route["counter"]["distance_m"],"bell_hit_m":route["bell_from_same_pose"]["distance_m"],
        "source_counter_drop_y":pos[1],"counter_native_down_ray_missed":true,
        "sheet_prop_ref":"sharedassets1.assets:7470","sheet_collider":"sharedassets1.assets:15381",
        "valid_bell_callbacks":accepted,"source_hook_time_seconds":t,
        "numeric_paid":profit,"credits_after":book.group_credits,"quota_after":book.quota_fulfilled,
        "same_registered_item_removed":prop.absolute_absence(),"physical_return_aboard_bounds":bounds,"physical_return_floor":reverse["inside_floor"],"witness_manual_lever_delivery":"isolated authored callback (not runtime producer)",
        "held_loot_provenance":"explicit preexisting owned stock item in bench, not live pickup",
        "manual_return_without_external_callback_rejected":true,"physical_lever_pick_m":ground_lever["m"],"carrier_callback_floor":observed_support,"carrier_callback_player_root":transported_aboard,"post_source_quota":stable.quota().target,"post_source_orbit_credits":stable.quota().credits,"test_only_external_callbacks":["preexisting stock held loot","local original door/shipping animations","manual special-animation delivery","actual GPU and game scene detach adapter","EndOfGame/Revive","Unity draw/luck","new quota delivery","SetShipReadyToLand"],
        "untimed_return_in_isolated_external_callback_scope":true
    });
    // Preserve the original witness report. The runner captures stdout for this pass.
    if std::env::var_os("LRE_QA_CAPTURE_STDOUT").is_none() {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/gordion-route-desk-source-proof.json");
        std::fs::create_dir_all(target.parent().unwrap())?;
        std::fs::write(target, serde_json::to_string_pretty(&summary)?)?;
    }
    println!("{summary:#}");
    Ok(())
}


#[test]
#[ignore = "reads exact owner-local fixtures and the deterministic stock physical route; no game window"]
fn authored_producers_accept_fresh_bell_rays_and_emit_sale_only_on_clip_crossing() -> F<()> {
    use lre_original_gordion_return::desk_producer as producer;
    use producer::{BellPress, Error, NoiseSphere, Phase as DeskPhase, PickHit, PickRay, WorldQueries};
    use std::{cell::Cell,sync::Arc};

    struct Queries {
        actual: walk::DeskQueryFixture,
        visit: NonZeroU64,
        hits: Cell<usize>,
        overlap_counts: Cell<[usize;2]>,
    }
    impl WorldQueries for Queries {
        fn scoped_to_company_visit(&self, visit: NonZeroU64)->bool { self.visit == visit }
        fn first_stock_hover(&self, ray: PickRay) -> producer::Result<Option<PickHit<'_>>> {
            self.hits.set(self.hits.get()+1);
            let found=self.actual.hover(ray.eye,ray.forward,ray.reach_m,ray.mask)
                .map_err(|_| Error::WorldUnverified)?;
            Ok(found.map(|(r,d)| PickHit{
                collider_source_id:&r.collider_id,
                layer:r.layer,
                game_object_source_id:&r.game_object_id,
                // Both actor tag joins were verified from exact typed source serialized rows at start.
                tag:match r.game_object_id.as_str() {
                    "level7:248" | "level7:517" => "InteractTrigger",
                    _ => "",
                },
                distance_m:d,
            }))
        }
        fn desk_noise_listener_received(&self, q:NoiseSphere, collider:&str,owner:&str)
            ->producer::Result<bool> {
            assert_eq!(q.source_audio_id,"level7:3124");
            assert_eq!(q.noise_id,400);
            let (heard,n)=self.actual.noise(q.position,q.radius_m,q.layer_mask,collider,owner)
                .map_err(|details| { eprintln!("native sphere: {details}"); Error::WorldUnverified })?;
            let mut observed=self.overlap_counts.get();
            let at=usize::from(q.radius_m==18.);
            observed[at]=n;
            self.overlap_counts.set(observed);
            Ok(heard)
        }
    }

    let here=Path::new(env!("CARGO_MANIFEST_DIR"));
    let root=here.parent().ok_or("missing original-port")?;
    let assets=root.join("assets");
    let route=walk::replay_gordion(root)?;
    assert_eq!(route["first_gordion_floor"],"level7:2961");
    assert_eq!(route["walk_ticks"],299);
    let st=source_json(&assets.join("original-gordion-deposit.json"))?;
    let game=source_json(&assets.join("original-gameplay-serialized.json"))?;
    let inspect=source_json(&here.join("target/gordion-desk-producer-source.json"))?;
    let immutable=Arc::new(producer::ProducerSource::from_extracted(&game,&st,&inspect)
        .map_err(|e|format!("source binding: {e:?}"))?);
    let mut broken=st.clone();
    broken["desk"]["window_hook_animator"]["controller"]["native_layer_order"][0]["states"][2]["outgoing_in_source_order"][0]["native"]["m_TransitionOffset"]=json!(0.01);
    assert!(matches!(producer::ProducerSource::from_extracted(&game,&broken,&inspect),Err(Error::InvalidSourceAsset)));
    let mut broken=st.clone();
    broken["desk"]["window_hook_animator"]["clips"]["sharedassets7.assets:82"]["source_events"][0]["time"]=json!(1.74);
    assert!(matches!(producer::ProducerSource::from_extracted(&game,&broken,&inspect),Err(Error::InvalidSourceAsset)));
    let mut wrong_moods=inspect.clone();
    wrong_moods["TimeOfDay"]["CommonCompanyMoods"][0]=json!("sharedassets3.assets:34525");
    assert!(matches!(producer::ProducerSource::from_extracted(&game,&st,&wrong_moods),Err(Error::InvalidSourceAsset)));

    let a=desk::Authority {
        visit:NonZeroU64::new(VISIT+1).unwrap(),
        original_level_pptr:desk::DESTINATION, original_desk_receiver_pptr:desk::DESK_RECEIVER,
        landed_and_active:true, is_server:true, local_client_is_host:true, connected_players:1,
    };
    assert!(matches!(immutable.clone().start(a,"sharedassets3.assets:34525",0),Err(Error::UnsupportedMood)));
    assert!(matches!(immutable.clone().start(a,"sharedassets3.assets:34524",1),Err(Error::UnsupportedMood)));
    let fresh=|| immutable.clone().start(a, inspect["TimeOfDay"]["CommonCompanyMoods"][0]
        .as_str().expect("verified first mood"),0).map_err(|e|format!("native desk start: {e:?}"));
    let mut actor=fresh()?;
    let map=|e:Error|format!("native producer: {e:?}");
    let world=Queries {
        actual:walk::DeskQueryFixture::load(root)?,visit:a.visit,hits:Cell::new(0),
        overlap_counts:Cell::new([0,0]),
    };
    assert_eq!(st["bell"]["press_interaction"]["source_game_object_tag"],20001);
    assert_eq!(st["desk"]["source_pick_ray_host"]["source_game_object_tag"],20001);
    let aim=|route:&Value| -> F<BellPress> {
        let eye=pos3(&route["eye"])?;
        let at=pos3(&route["aim"])?;
        Ok(BellPress { eye, forward:std::array::from_fn(|i|at[i]-eye[i]),
            original_player_action_eligible:true, two_handed:false, hangar_doors_closed:false })
    };
    let bell=aim(&route["bell_from_same_pose"])?;
    let shelf=aim(&route["counter"])?;
    let look=world.actual.hover(shelf.eye,shelf.forward,3.,1_073_742_656)?.ok_or("true counter hover")?;
    assert_eq!(look.0.collider_id,desk::DESK_COLLIDER);
    assert_eq!(look.0.game_object_id,"level7:517");
    assert_eq!(look.1.to_bits(),(route["counter"]["distance_m"].as_f64().unwrap() as f32).to_bits());

    let source=Source::load(&assets)?;
    let mut q=Quota::new(source.clock_settings());
    q.sold=120; q.credits=40; q.time_left=1080.;
    q.refresh_buying_rate(source.clock_settings());
    q.refresh_deadline(source.clock_settings());
    let mut acct=desk::Accounts { group_credits:q.credits,quota_fulfilled:q.sold,stats_scrap_value_collected:120 };
    let before=acct;

    // Bell alone can open the real first-visit mood, but NO scrapped item/no timer/no pay.
    let mut empty=fresh()?;
    for _ in 0..5 {
        for _ in 0..26 { assert!(empty.update(a,1./60.,q.buying_rate,&mut acct).map_err(map)?.is_none()); }
        empty.press_bell(a,&world,bell).map_err(map)?;
    }
    for _ in 0..600 { assert!(empty.update(a,1./60.,q.buying_rate,&mut acct).map_err(map)?.is_none()); }
    assert_eq!(empty.cursor().phase,DeskPhase::Open);
    assert_eq!(empty.grab_timer(),10.);
    assert_eq!(acct,before);

    // Reuse a real modeled registered prop currently carried by the local actor. Upstream loot
    // pickup is a declared fixture input, not inferred or fabricated by the new producer.
    let f=source_json(&assets.join("gordion-sale-items-fixture/manifest.json"))?;
    let mut prop=OneObservedProp::from_held_source(&f,NonZeroU64::new(812).unwrap())?;
    let [min,max]=walk::replay_gordion_counter_aabb(root)?;
    let gate=LocalActorGate {
        verified_local_actor:true, validated_current_pickup_and_hover:true, holding_object:true,
        grabbing_object_animation:false, desk_grabbing_objects_animation:false,active_child_grabbables:0,
    };
    let xz=[(min[0]+max[0])*0.5,(min[2]+max[2])*0.5];
    let down=source_placement_ray(gate,xz,min,max)?;
    assert!(walk::replay_gordion_drop_ray(root,down.origin_world,down.direction,down.max_distance_m,
        down.physics_layer_mask,down.includes_triggers)?.is_none());
    let offset=f["items"][SHEET]["native_item_fields"]["verticalOffset"].as_f64().ok_or("stock offset")? as f32;
    prop.place_under_original_counter(finish_source_placement_world(down,ObservedGround::RealMiss,offset)?,
        &st["desk"]["native_desk_item_container"])?;
    actor.place_committed(a,desk::PlacementCommit{
        gate_before_transfer:gate, original_pick_collider_pptr:&look.0.collider_id,
        original_interact_trigger_pptr:st["desk"]["source_pick_ray_host"]["source_id"].as_str().unwrap(),
        original_selected_held_instance:prop.id, actual_placed_instance:prop.id,
        actual_parent_container_pptr:"level7:3394",transfer_confirmed:prop.owner==Some(Owner::AuthoredCounterContainer)
            && !prop.colliders.get(prop.handle).ok_or("original prop not registered")?.is_enabled(),
        actual_item_pptr:SHEET,actual_scrap_value:STOCK_VALUE,
    }).map_err(map)?;
    assert!(matches!(actor.press_bell(a,&world,bell),Err(Error::TriggerCoolingDown)));
    assert!(matches!(actor.update(a,1.,q.buying_rate,&mut acct),Err(Error::InvalidFrameDelta)));
    // A held item and a long wait never open SilentCalm by themselves.
    for _ in 0..630 { assert!(actor.update(a,1./60.,q.buying_rate,&mut acct).map_err(map)?.is_none()); }
    assert_eq!(actor.cursor().phase,DeskPhase::Closed);
    assert_eq!(actor.grab_timer(),10.);
    assert!(matches!(actor.press_bell(a,&world,shelf),Err(Error::WrongFirstHit)));
    assert!(matches!(actor.press_bell(a,&world,BellPress{two_handed:true,..bell}),Err(Error::ActorNotEligible)));
    assert!(matches!(actor.press_bell(desk::Authority{visit:NonZeroU64::new(1).unwrap(),..a},&world,bell),
        Err(Error::NoActiveLocalVisit)));
    let mut noise=Vec::new();
    for i in 0..5 {
        let heard=actor.press_bell(a,&world,BellPress {hangar_doors_closed:i==0,..bell}).map_err(map)?;
        assert_eq!(heard.animator_trigger,("level7:3154","press"));
        assert_eq!(heard.source_sound,("level7:3124","sharedassets7.assets:94"));
        assert_eq!(heard.noise.radius_m,if i==0 {9.} else {18.});
        assert!(heard.listener_received);
        assert_eq!(heard.opened_source_door,i==4);
        assert_eq!(heard.native_door_open_sfx.is_some(),i==4);
        assert!(matches!(actor.press_bell(a,&world,bell),Err(Error::TriggerCoolingDown)));
        noise.push(actor.wake_noise_total());
        if i<4 {
            // equality is still blocked, stock cooldown does not clamp to zero.
            actor.update(a,0.2,q.buying_rate,&mut acct).map_err(map)?;
            actor.update(a,0.2,q.buying_rate,&mut acct).map_err(map)?;
            assert_eq!(actor.cooldown(),0.);
            assert!(matches!(actor.press_bell(a,&world,bell),Err(Error::TriggerCoolingDown)));
            actor.update(a,1./60.,q.buying_rate,&mut acct).map_err(map)?;
        }
    }
    assert_eq!(actor.cursor().phase,DeskPhase::Opening);
    assert_eq!((actor.cursor().clip,actor.cursor().clip_s),("sharedassets7.assets:81",0.));
    assert_eq!(actor.cursor().blend_duration_s,0.07);
    assert!(actor.update(a,0.,q.buying_rate,&mut acct).map_err(map)?.is_none());
    assert_eq!(acct,before);
    while actor.grab_timer() > 0. {
        let dt=actor.grab_timer().min(0.1);
        assert!(actor.update(a,dt,q.buying_rate,&mut acct).map_err(map)?.is_none());
    }
    assert_eq!(actor.cursor().phase,DeskPhase::Open);
    assert_eq!(actor.grab_timer(),0.);
    assert!(actor.update(a,0.,q.buying_rate,&mut acct).map_err(map)?.is_none());
    assert!(actor.update(a,1./60.,q.buying_rate,&mut acct).map_err(map)?.is_none());
    assert!(actor.grab_timer()<0.);
    assert_eq!(actor.cursor().phase,DeskPhase::Open);
    assert!(actor.update(a,0.,q.buying_rate,&mut acct).map_err(map)?.is_none());
    assert_eq!(actor.cursor().phase,DeskPhase::Hook);
    assert_eq!((actor.cursor().clip,actor.cursor().clip_s),("sharedassets7.assets:82",0.));
    assert_eq!(actor.cursor().blend_duration_s,0.1);
    let before_hook=actor.cursor().source_counter_local_position;
    let crossing=actor.authored_event_s();
    while actor.cursor().clip_s + 0.1 < crossing {
        assert!(actor.update(a,0.1,q.buying_rate,&mut acct).map_err(map)?.is_none());
    }
    assert_eq!(acct,before);
    assert_ne!(before_hook,actor.cursor().source_counter_local_position);
    let before_cross=actor.cursor();
    let remaining=crossing - before_cross.clip_s;
    assert!(matches!(actor.update(a,remaining,f32::NAN,&mut acct),Err(Error::Sale(desk::Reject::UnverifiedRate))));
    assert_eq!(actor.cursor(),before_cross);
    assert_eq!(acct,before);
    let made=actor.update(a,remaining,q.buying_rate,&mut acct).map_err(map)?
        .ok_or("authored :82 playback failed to cross 1.75s")?;
    assert_eq!(made.event_s,1.75);
    assert_eq!(made.sampled_clip_s,1.75);
    assert!(made.previous_clip_s<1.75);
    assert_eq!(actor.cursor().phase,DeskPhase::Paid);
    assert_eq!(made.receipt.hook().visit(),a.visit);
    assert_eq!(made.receipt.raw_sum(),STOCK_VALUE);
    assert_eq!(made.receipt.profit(),13);
    assert_eq!(acct.group_credits,53);
    assert_eq!(acct.quota_fulfilled,133);
    assert_eq!(acct.stats_scrap_value_collected,133);
    for _ in 0..100 { assert!(actor.update(a,1./60.,q.buying_rate,&mut acct).map_err(map)?.is_none()); }
    assert!(prop.colliders.contains(prop.handle),"sale isn't registry despawn");
    let mut mb=DeskReceiptMailbox::new(a.visit);
    mb.store_after_pay(made.receipt,q,before.stats_scrap_value_collected).map_err(|e|e.why)?;
    assert!(actor.acknowledge_local_desk_frame(&mut mb,a,false,acct).is_err());
    actor.acknowledge_local_desk_frame(&mut mb,a,true,acct)?;
    let roster=mb.pending_native_despawn_roster().ok_or("expected physical clearance")?;
    let actual=prop.despawn_report(roster)?;
    mb.observe_absent_on_native_frame(a.visit.get(),&actual)?;
    let settled=mb.take_settled_ledger().ok_or("source accounts not sealed")?;
    assert_eq!(settled.quota().sold,133);

    let data=json!({
        "scope":"original bell/Company door and :82 payment produced by isolated Rust runtime, no visible game/client or Unity parity",
        "source_first_mood":inspect["TimeOfDay"]["CommonCompanyMoods"][0],
        "source_global_hit_triggers":true,"physical_shape_count":150,
        "true_first_hover_queries":world.hits.get(),"listener_overlap_9_18_m":world.overlap_counts.get(),
        "noise_hearing":noise,"opened_from_real_bell_noise":true,"native_animator":"level7:3155",
        "source_clip":"sharedassets7.assets:82","fixed_transition_seconds":0.1,
        "hook_crossing":[made.previous_clip_s,made.event_s,made.sampled_clip_s],
        "source_counter_local_positions":[before_hook,actor.cursor().source_counter_local_position],
        "no_deposit_or_wait_or_lone_bell_payment":true,
        "earned_local_bench_credits":acct.group_credits,"quota_fulfilled":acct.quota_fulfilled,
        "same_native_prop_absent_on_matching_receipt":prop.absolute_absence(),
    });
    if std::env::var_os("LRE_QA_CAPTURE_STDOUT").is_none() {
        std::fs::write(here.join("target/gordion-desk-producer-proof.json"),serde_json::to_string_pretty(&data)?)?;
    }
    println!("{data:#}");
    Ok(())
}

