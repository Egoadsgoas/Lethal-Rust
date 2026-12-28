//! Continues the same verified Experimentation route after the genuine
//! SetShipReadyToLand callback. No new profile, original save, game process,
//! invented day/seed, or store pricing.
use crate::{assets::Sources, departure::StableOrbit, Destination, MissionSession, Result};
use lre_original_interactions::trigger::Trigger;
use lre_original_mission_flow::landing::Lever;
use lre_original_runtime::quota::{Clock, Quota};
use std::sync::Arc;

pub(crate) struct DepartureManifest {
    pub source: Arc<Sources>,
    pub fast_delivery: bool,
    pub queued: Vec<i32>,
    pub vehicle_unsupported: bool,
    pub previously_started: bool,
    pub lever_trigger: Trigger,
    pub carried_item_delivery_payload: usize,
}

pub(crate) struct OrbitTerminalOrigin {
    pub destination: Destination,
    pub quota: Quota,
    pub paid_slots: Vec<i32>,
    pub sales_percentages: Option<Vec<i32>>,
}

pub struct ResumedSortie {
    session: MissionSession,
    /// Original same-scene ItemDropship's old payload doesn't persist in the
    /// ship Terminal list; only never-dispatched paid Terminal slots do.
    /// No refund or duplicate delivery is minted.
    unclaimed_moon_payload_not_requeued: usize,
}
impl ResumedSortie {
    pub fn session(&self) -> &MissionSession {
        &self.session
    }

    pub fn into_session(self) -> MissionSession {
        self.session
    }

    pub fn unclaimed_moon_payload_not_requeued(&self) -> usize {
        self.unclaimed_moon_payload_not_requeued
    }
}

pub(crate) fn resume(
    evidence: &DepartureManifest,
    sealed: &StableOrbit,
    lever: Lever,
    clock: Clock,
    observed_post_day_sales: Option<&[i32]>,
) -> Result<ResumedSortie> {
    let source = &evidence.source;
    let d = sealed.destination();
    let crew = sealed.crew();
    if (d != &source.destination && !source.march.as_ref().is_some_and(|(march,_)|march==d) && !source.additional_mesh_destinations().any(|extra|extra==d))
        || !evidence.previously_started
        || evidence.vehicle_unsupported
        || !crew.in_ship_phase
        || crew.landed
        || crew.leaving
        || crew.left_automatically
        || crew.loading
        || crew.travelling
        || clock.global != 100.0
    {
        return Err("unsupported original post-revive continuation state".into());
    }
    for &slot in &evidence.queued {
        source.collection_intent(slot, 0)?;
    }
    let quota = sealed.quota();
    source.game.session_with_observed_orbit(
        d.route_index,
        &d.level_asset_ref,
        quota,
        &evidence.queued,
        observed_post_day_sales,
    )?;

    let mut m = if evidence.fast_delivery { MissionSession::new_native(Arc::clone(source)) } else { MissionSession::new(Arc::clone(source)) };
    m.continued_terminal = Some(OrbitTerminalOrigin {
        destination: d.clone(),
        quota,
        paid_slots: evidence.queued.clone(),
        sales_percentages: observed_post_day_sales.map(|x| x.to_vec()),
    });
    m.sealed_destination = Some(d.clone());
    m.clock = clock;
    m.quota = quota;
    m.crew = crew;
    m.lever = lever;
    m.lever_trigger = evidence.lever_trigger;
    if m.lever_trigger.cooldown > 0. {
        // StartOfRound waits far longer than the original 2s InteractTrigger
        // cooldown, while the level3 player and trigger remain resident.
        m.lever_trigger.update_cooldown(m.lever_trigger.cooldown);
    }
    m.lever_trigger.interactable = lever.trigger_interactable;
    m.lever_trigger.playing_special_animation = false;
    m.lever_trigger.held = false;
    m.queued = evidence.queued.clone();
    m.paid_count = m.queued.len();
    // StartOfRound.isGameStarted is not reset by SetShipReadyToLand. The next
    // scene load must not take the first-day lobby-exit branch a second time.
    m.is_game_started = true;

    Ok(ResumedSortie {
        session: m,
        unclaimed_moon_payload_not_requeued: evidence.carried_item_delivery_payload,
    })
}

/// The selected native survivor fields, at the exact ReviveDeadPlayers event.
/// Source: StartOfRound.ReviveDeadPlayers + PlayerControllerB.ResetZAndXRotation.
/// The actual renderer/physics owner must supply its live actor and inventory;
/// the function patches in place and never creates a character or duplicates items.
pub struct SurvivorPlayer<T> {
    pub controlled: bool,
    pub dead: bool,
    pub in_elevator: bool,
    pub in_special_animation: bool,
    pub transform_position: [f32; 3],
    pub body_local_euler: [f32; 3],
    pub camera_local_euler: [f32; 3],
    pub health: i32,
    pub previously_injured: bool,
    pub critically_injured: bool,
    pub bleeding_heavily: bool,
    pub limp_animator_flag: bool,
    pub climbing_ladder: bool,
    pub clamp_look: bool,
    pub vehicle_animation: bool,
    pub override_poison: bool,
    pub disable_move: bool,
    pub controller_enabled: bool,
    pub disable_look: bool,
    pub disable_interact: bool,
    pub night_vision_radar: bool,
    pub sprint_meter: f32,
    pub crouching: bool,
    pub carry_weight: f32,
    pub inventory: T,
}

impl<T> SurvivorPlayer<T> {
    /// Called only on the already-living, controlled local player's branch.
    /// No dead-player teleport, item removal, or special exit-animation code.
    pub fn apply_original_local_revive(&mut self) -> Result<()> {
        if self.dead
            || !self.controlled
            || !self.in_elevator
            || self.in_special_animation
            || self
                .transform_position
                .iter()
                .chain(self.body_local_euler.iter())
                .chain(self.camera_local_euler.iter())
                .any(|x| !x.is_finite())
        {
            return Err("unsupported original player branch at ReviveDeadPlayers".into());
        }
        self.climbing_ladder = false;
        self.clamp_look = false;
        self.camera_local_euler[1] = 0.;
        self.vehicle_animation = false;
        self.override_poison = false;
        self.disable_move = false;
        self.body_local_euler[0] = 0.;
        self.body_local_euler[2] = 0.;
        self.controller_enabled = true;
        self.health = 100;
        self.previously_injured = false;
        self.disable_look = false;
        self.disable_interact = false;
        self.night_vision_radar = false;
        self.bleeding_heavily = false;
        self.critically_injured = false;
        self.limp_animator_flag = false;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OriginalPropAtRoundCleanup {
    pub is_held: bool,
    pub has_holder: bool,
    pub is_in_ship_room: bool,
    pub deactivated: bool,
    pub is_scrap: bool,
    pub in_round_sync_tracking: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OriginalPropOperation {
    KeepMarkPersisted,
    Remove,
    DropHeldThenRemove,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OriginalPropCleanup {
    pub operation: OriginalPropOperation,
    pub clear_round_sync_tracking: bool,
}
impl OriginalPropAtRoundCleanup {
    /// RoundManager.DespawnPropsAtEndOfRound direct predicate. Caller must
    /// already have accounted for actual nested BeltBag membership (if any).
    /// Physical item/membership state is observed, not inferred from proximity.
    pub fn classify(self, despawn_all_items: bool, all_players_dead: bool) -> OriginalPropCleanup {
        let remove = despawn_all_items
            || (!self.is_held && !self.is_in_ship_room)
            || self.deactivated
            || (all_players_dead && self.is_scrap);
        let operation = if !remove {
            OriginalPropOperation::KeepMarkPersisted
        } else if self.is_held && self.has_holder {
            OriginalPropOperation::DropHeldThenRemove
        } else {
            OriginalPropOperation::Remove
        };
        OriginalPropCleanup {
            operation,
            clear_round_sync_tracking: self.in_round_sync_tracking,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn actual_owned_or_inside_ship_prop_survives_the_original_normal_round_cleanup() {
        let moon = OriginalPropAtRoundCleanup {
            is_held: false,
            has_holder: false,
            is_in_ship_room: false,
            deactivated: false,
            is_scrap: false,
            in_round_sync_tracking: true,
        };
        let held = OriginalPropAtRoundCleanup {
            is_held: true,
            has_holder: true,
            ..moon
        };
        let ship = OriginalPropAtRoundCleanup {
            is_in_ship_room: true,
            ..moon
        };
        assert_eq!(
            held.classify(false, false).operation,
            OriginalPropOperation::KeepMarkPersisted
        );
        assert_eq!(
            ship.classify(false, false).operation,
            OriginalPropOperation::KeepMarkPersisted
        );
        assert_eq!(
            moon.classify(false, false).operation,
            OriginalPropOperation::Remove
        );
        assert!(held.classify(false, false).clear_round_sync_tracking);
        assert_eq!(
            held.classify(true, false).operation,
            OriginalPropOperation::DropHeldThenRemove
        );
        assert_eq!(
            OriginalPropAtRoundCleanup {
                deactivated: true,
                ..ship
            }
            .classify(false, false)
            .operation,
            OriginalPropOperation::Remove
        );
        assert_eq!(
            OriginalPropAtRoundCleanup {
                is_scrap: true,
                ..ship
            }
            .classify(false, true)
            .operation,
            OriginalPropOperation::Remove
        );
        assert_eq!(
            ship.classify(false, true).operation,
            OriginalPropOperation::KeepMarkPersisted
        );
    }
}

/// Restore exactly the stable native orbit economy into a fresh native ship.
impl MissionSession {
 pub fn restore_campaign_orbit(&mut self,route:i32,asset:&str,credits:i32,sold:i32,completed:i32,target:i32,deadline:i32,days:i32,hours:i32)->Result<()> {
    self.expect(crate::Phase::OrbitTerminal)?;
    if self.continued_terminal.is_some() || !self.queued.is_empty() || self.is_game_started ||
        credits<0 || sold<0 || completed<0 || target<=0 || deadline<0 {
        return Err("unsupported campaign restore".into());
    }
    let d=std::iter::once(&self.source.destination).chain(std::iter::once(&self.source.company))
        .chain(self.source.march.iter().map(|(d,_)|d)).chain(self.source.additional_mesh_destinations())
        .find(|d|d.route_index==route&&d.level_asset_ref==asset)
        .cloned().ok_or("saved moon has no verified native route")?;
    let settings=self.source.runtime.settings;
    let mut q=Quota{credits,sold,fulfilled_count:completed,target,time_left:deadline as f32,..Quota::new(settings)};
    q.refresh_buying_rate(settings); q.refresh_deadline(settings);
    if q.days_left!=days || q.hours_left!=hours {return Err("saved deadline does not match the live clock basis".into());}
    self.source.game.session_with_observed_orbit(route,asset,q,&[],None)?;
    self.continued_terminal=Some(OrbitTerminalOrigin{destination:d.clone(),quota:q,paid_slots:vec![],sales_percentages:None});
    self.sealed_destination=Some(d); self.quota=q; self.clock=Clock::default();self.is_game_started=true;
    Ok(())
 }
}
/// Host adapter after the separately sealed untimed Gordion ship-ready event. Does
/// not credit a sale, reopen an unpaid desk, reset ordered slots or create items.
impl MissionSession {
 pub fn resume_untimed_company_from_ship_ready(&self,route:&Destination,quota:Quota,clock:Clock)->Result<Self>{
    if self.phase!=crate::Phase::CrewLandedCallback || !self.company_selected() || route!=self.present_destination() ||
       !self.is_game_started || self.vehicle.is_some() || !self.crew.landed || clock.global!=100. ||
       self.quota.credits!=quota.credits || self.quota.sold!=quota.sold || self.quota.fulfilled_count!=quota.fulfilled_count {
       return Err("no matching settled local Company ledger/untimed ship-ready".into())
    }
    for &slot in &self.queued{self.source.collection_intent(slot,0)?;}
    self.source.game.session_with_observed_orbit(route.route_index,&route.level_asset_ref,quota,&self.queued,None)?;
    let mut m=if self.fast_delivery{Self::new_native(Arc::clone(&self.source))}else{Self::new(Arc::clone(&self.source))};
    m.continued_terminal=Some(OrbitTerminalOrigin{destination:route.clone(),quota,paid_slots:self.queued.clone(),sales_percentages:None});
    m.sealed_destination=Some(route.clone());m.quota=quota;m.clock=clock;m.is_game_started=true;
    m.crew=self.crew;m.crew.in_ship_phase=true;m.crew.landed=false;m.crew.leaving=false;m.crew.loading=false;m.crew.travelling=false;m.crew.left_automatically=false;
    m.lever=self.lever;m.lever.pulled=false;m.lever.trigger_interactable=true;
    m.lever_trigger=self.lever_trigger;if m.lever_trigger.cooldown>0.{m.lever_trigger.update_cooldown(m.lever_trigger.cooldown);}
    m.lever_trigger.playing_special_animation=false;m.lever_trigger.held=false;m.lever_trigger.interactable=true;
    m.queued=self.queued.clone();m.paid_count=m.queued.len();Ok(m)
 }
}
