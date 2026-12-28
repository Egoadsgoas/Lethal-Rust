//! Narrow local gameplay contract for the original Company desk.
//! No networking, RPC replay, ownership bypass, live world writes or definitive sale effect.
use crate::Position;
pub const SOURCE_MAX_COUNTER_GRABBABLES: usize = 150;
pub const DROP_RAY_MASK: u32 = 1048640;
pub const DROP_RAY_MAX_DISTANCE_M: f32 = 8.0;
pub const DROP_RAY_ORIGIN_LIFT_M: f32 = 3.0;
pub const SOURCE_HOOK_SALE_EVENT_SECONDS: f32 = 1.75;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalActorGate {
    pub verified_local_actor: bool,
    pub validated_current_pickup_and_hover: bool,
    pub holding_object: bool,
    pub grabbing_object_animation: bool,
    pub desk_grabbing_objects_animation: bool,
    pub active_child_grabbables: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalReject {
    DepthOrObjectNotValidated,
    ActorNotLocal,
    NotHolding,
    Busy,
    Capacity,
}
pub fn validate_normal_local_place(g: LocalActorGate) -> Result<(), LocalReject> {
    if !g.verified_local_actor {
        return Err(LocalReject::ActorNotLocal);
    }
    if !g.validated_current_pickup_and_hover {
        return Err(LocalReject::DepthOrObjectNotValidated);
    }
    if !g.holding_object {
        return Err(LocalReject::NotHolding);
    }
    if g.grabbing_object_animation || g.desk_grabbing_objects_animation {
        return Err(LocalReject::Busy);
    }
    if g.active_child_grabbables >= SOURCE_MAX_COUNTER_GRABBABLES {
        return Err(LocalReject::Capacity);
    }
    Ok(())
}
#[derive(Clone, Copy, Debug)]
pub struct CounterRay {
    pub origin_world: Position,
    pub direction: Position,
    pub max_distance_m: f32,
    pub physics_layer_mask: u32,
    pub includes_triggers: bool,
    base: Position,
}
#[derive(Clone, Copy, Debug)]
pub enum ObservedGround {
    RealHit(Position),
    RealMiss,
    Unavailable,
}
/// XY browser UV and test luck are not accepted here: call the actual random x/z source and
/// supply the true world AABB from the previously validated bound :3052 collider.
pub fn source_placement_ray(
    g: LocalActorGate,
    sample_xz: [f32; 2],
    min: Position,
    max: Position,
) -> Result<CounterRay, String> {
    validate_normal_local_place(g).map_err(|why| format!("local desk hover/actor gate {why:?}"))?;
    if !sample_xz
        .into_iter()
        .chain(min)
        .chain(max)
        .all(f32::is_finite)
        || (0..3).any(|i| min[i] > max[i])
        || !(min[0]..=max[0]).contains(&sample_xz[0])
        || !(min[2]..=max[2]).contains(&sample_xz[1])
    {
        return Err("unobserved/out-of-bounds stock counter point".into());
    }
    let base = [sample_xz[0], min[1], sample_xz[1]];
    let mut origin_world = base;
    origin_world[1] += DROP_RAY_ORIGIN_LIFT_M;
    Ok(CounterRay {
        origin_world,
        direction: [0., -1., 0.],
        max_distance_m: DROP_RAY_MAX_DISTANCE_M,
        physics_layer_mask: DROP_RAY_MASK,
        includes_triggers: true,
        base,
    })
}
/// Return the source world position prior to the actual bound container inverse matrix.
pub fn finish_source_placement_world(
    ray: CounterRay,
    ground: ObservedGround,
    held_vertical_offset: f32,
) -> Result<Position, String> {
    let mut p = match ground {
        ObservedGround::RealMiss => ray.base,
        ObservedGround::RealHit(p) => {
            let distance = ray.origin_world[1] - p[1];
            if !p.into_iter().all(f32::is_finite)
                || (p[0] - ray.origin_world[0]).abs() > 0.0002
                || (p[2] - ray.origin_world[2]).abs() > 0.0002
                || !(-0.0002..=DROP_RAY_MAX_DISTANCE_M + 0.0002).contains(&distance)
            {
                return Err("observed hit is not on the original counter ray".into());
            }
            p
        }
        ObservedGround::Unavailable => return Err("desk physical ray is not verified".into()),
    };
    p[1] += held_vertical_offset;
    if !p.into_iter().all(f32::is_finite) {
        return Err("invalid world counter drop position".into());
    }
    Ok(p)
}
/// Active door wait path only. This is not a sale operation, and does not model other Company AI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WaitStep {
    Unchanged,
    Running(f32),
    BeginHookAnimation { reset_to_wait: f32 },
}
pub fn stock_hook_wait(
    timer: f32,
    wait_reset: f32,
    delta_time: f32,
    active_host_door_open_with_items: bool,
) -> Result<WaitStep, String> {
    if ![timer, wait_reset, delta_time]
        .into_iter()
        .all(f32::is_finite)
        || delta_time < 0.
    {
        return Err("invalid stock desk timer".into());
    }
    Ok(if !active_host_door_open_with_items {
        WaitStep::Unchanged
    } else if timer >= 0. {
        WaitStep::Running(timer - delta_time)
    } else {
        WaitStep::BeginHookAnimation {
            reset_to_wait: wait_reset,
        }
    })
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RewardEffect {
    Good,
    Bad,
}
/// The discount/credits/quota itself is already available in lre-original-runtime.
/// This maps only the native PlayRewardEffects threshold after it resolves actual credits.
pub fn reward_kind(profit: i32, latest_actual_team_credits: i32) -> RewardEffect {
    if (profit as f32) < (latest_actual_team_credits as f32) / 4.0 {
        RewardEffect::Bad
    } else {
        RewardEffect::Good
    }
}
