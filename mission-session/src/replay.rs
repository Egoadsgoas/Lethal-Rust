use crate::{assets::Sources, ArrivalRequest, HoldEvent, MissionSession, Result};
use lre_original_mission_flow::dropship::Launch;
use serde_json::{json, Value};
use std::sync::Arc;

/// Scripted, headless callback sequence. It never advances by guessing world position,
/// calling an original scene loader or taking credit for real animation playback.
pub fn author_landing(source: Arc<Sources>, m: &mut MissionSession) -> Result<ArrivalRequest> {
    let d = m
        .selected_destination()
        .ok_or("replay did not produce confirmed destination")?
        .clone();
    m.local_route_ready(&d)?;
    m.advance_lever_cooldown(source.lever_enable_cooldown_seconds())?;
    m.advance_lever_cooldown(1.0 / 60.0)?;
    if !matches!(
        m.hold_lever(source.lever_hold_seconds())?,
        HoldEvent::Waiting { .. }
    ) {
        return Err("hold completed at equality instead of strictly later".into());
    }
    if !matches!(
        m.hold_lever(1.0 / 60.0)?,
        HoldEvent::BeginSpecialAnimation { .. }
    ) {
        return Err("lever did not enter special animation after hold threshold".into());
    }
    let arrival = m.local_lever_animation_done(source.lever_animation_seconds())?;
    m.local_scene_ready(&d)?;
    m.local_opening_started()?;
    m.local_timed_doors_enabled()?;
    Ok(arrival)
}

pub fn replay(source: Arc<Sources>, buy: &str) -> Result<Value> {
    let mut m = MissionSession::new(Arc::clone(&source));
    let orbit = source.orbit().clone();
    let mut commands = Vec::new();
    for cmd in [buy, "confirm", "route experimentation", "confirm"] {
        commands.push(m.submit_terminal(cmd)?);
    }
    let paid = m.local_status();
    if m.paid_slots().is_empty() {
        return Err("replay requires one accepted original item purchase".into());
    }
    let arrival = author_landing(Arc::clone(&source), &mut m)?;
    let clock_before_landed = m.advance_frame(10.0)?;
    if clock_before_landed.clock.is_none()
        || clock_before_landed.supply.launch.is_some()
        || m.crew().landed
    {
        return Err("timed opening and landed supply gate collapsed".into());
    }
    let opening = m.local_status();
    m.local_crew_touchdown()?;
    if m.advance_frame(20.0)?.supply.launch.is_some() {
        return Err("delivery triggered at equality".into());
    }
    let la = m.advance_frame(1.0 / 60.0)?;
    if la.supply.launch != Some(Launch::Items) {
        return Err("delivery never requested".into());
    }
    let clip = source.delivery();
    if m.local_dropship_clip_time(&clip.animation_clip_ref, clip.landed_at.next_down())? {
        return Err("supply landed before the original clip event".into());
    }
    if !m.local_dropship_clip_time(&clip.animation_clip_ref, clip.landed_at)? {
        return Err("missing original supply landing event".into());
    }
    let found = m.open_supply()?;
    if m.open_supply().is_ok() {
        return Err("collection repeated".into());
    }
    if m.advance_frame(30.0)?.supply.leave_notice {
        return Err("leave triggered at equality".into());
    }
    let gone = m.advance_frame(1.0 / 60.0)?;
    if !gone.supply.leave_notice
        || gone.missed_paid_order
        || m.credits() != paid["credits"].as_i64().unwrap() as i32
    {
        return Err("unexpected departure or changed balance".into());
    }
    Ok(json!({
        "scope":"original asset/local headless callback replay, no Unity scene, user input, physics, net transport or live spawning",
        "orbit":orbit,"terminalCommands":commands,"afterPaidRouteRequest":paid,"arrival":arrival,
        "clockBeforeCrewTouchdown":opening,
        "sourceLeverTiming":{"cooldownSeconds":source.lever_enable_cooldown_seconds(),
            "holdSeconds":source.lever_hold_seconds(),"specialAnimationWaitSeconds":source.lever_animation_seconds()},
        "sourceDropTiming":{"clip":clip.animation_clip_ref,"landsAtSeconds":clip.landed_at,"clipEndSeconds":clip.clip_end},
        "collection":found,"final":m.local_status(),
    }))
}
