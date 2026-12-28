use lre_original_scrap_port::{company::*, Source};
use std::path::Path;
fn g() -> LocalActorGate {
    LocalActorGate {
        verified_local_actor: true,
        validated_current_pickup_and_hover: true,
        holding_object: true,
        grabbing_object_animation: false,
        desk_grabbing_objects_animation: false,
        active_child_grabbables: 149,
    }
}
#[test]
fn source_bounded_counter_placement() {
    let q =
        Source::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("original-scrap-sources.json"))
            .unwrap();
    let d = q.company_desk;
    assert_eq!(d["trigger_collider"], "level7:3052");
    let num = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    let m = &d["trigger_box_world"];
    let t = [num(&m[0][3]), num(&m[1][3]), num(&m[2][3])];
    let h = &d["trigger_collider_fields"]["m_Size"];
    let h = [num(&h["x"]) * 0.5, num(&h["y"]) * 0.5, num(&h["z"]) * 0.5];
    let mut center = t;
    center[1] += num(&d["trigger_collider_fields"]["m_Center"]["y"]);
    let min = std::array::from_fn(|i| center[i] - h[i]);
    let max = std::array::from_fn(|i| center[i] + h[i]);
    let r = source_placement_ray(g(), [t[0], t[2]], min, max).unwrap();
    assert_eq!(r.physics_layer_mask, 1048640);
    assert_eq!(r.direction, [0., -1., 0.]);
    assert!(r.includes_triggers);
    assert_eq!(r.max_distance_m, 8.);
    assert_eq!(r.origin_world, [t[0], min[1] + 3., t[2]]);
    assert!(finish_source_placement_world(r, ObservedGround::Unavailable, 0.).is_err());
    assert!(
        finish_source_placement_world(r, ObservedGround::RealHit([t[0] + 1., t[1], t[2]]), 0.)
            .is_err()
    );
    let key = q.items.iter().find(|i| i.item_id == 14).unwrap();
    // Miss vs hit are control inputs; this test does not claim either real physical observation.
    assert_eq!(
        finish_source_placement_world(r, ObservedGround::RealMiss, key.vertical_offset).unwrap(),
        [t[0], min[1] + key.vertical_offset, t[2]]
    );
    assert_eq!(
        validate_normal_local_place(LocalActorGate {
            active_child_grabbables: 150,
            ..g()
        }),
        Err(LocalReject::Capacity)
    );
    assert_eq!(
        validate_normal_local_place(LocalActorGate {
            verified_local_actor: false,
            ..g()
        }),
        Err(LocalReject::ActorNotLocal)
    );
    assert_eq!(
        validate_normal_local_place(LocalActorGate {
            validated_current_pickup_and_hover: false,
            ..g()
        }),
        Err(LocalReject::DepthOrObjectNotValidated)
    );
}
#[test]
fn stock_hook_and_sale_reward_are_distinct() {
    assert_eq!(
        stock_hook_wait(0., 10., 0.02, true).unwrap(),
        WaitStep::Running(-0.02)
    );
    assert_eq!(
        stock_hook_wait(-0.02, 10., 0.02, true).unwrap(),
        WaitStep::BeginHookAnimation { reset_to_wait: 10. }
    );
    assert_eq!(
        stock_hook_wait(-0.02, 10., 0.02, false).unwrap(),
        WaitStep::Unchanged
    );
    assert_eq!(reward_kind(30, 120), RewardEffect::Good);
    assert_eq!(reward_kind(30, 121), RewardEffect::Bad);
    assert_eq!(SOURCE_HOOK_SALE_EVENT_SECONDS, 1.75);
}
