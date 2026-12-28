//! Game-facing adapter for a confirmed Crawler spawn. This is a local actor, not a spawner,
//! renderer, network authority, or substitute for a NavMesh. Positions are world metres.
use crate::crawler_brain::{
    accepted_contact, Brain, ContactDamage, Event, Mode, PlayerObservation, Vision,
};
use crate::crawler_combat::{CrawlerCombat, HitEffects};
use crate::perception::{first_visible, PlayerCamera, Position, Sight, Targetable};

#[derive(Clone, Copy, Debug)]
pub struct Observer {
    pub eye: Position,
    pub forward: Position,
    pub outside: bool,
    pub foggy: bool,
    pub sees_through_fog: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Sequence within this actor incarnation, not a wall-clock/network timestamp.
    pub seq: u64,
    pub dt: f32,
    pub local_player: u64,
    pub is_owner: bool,
    pub stun: f32,
    pub special_animation: bool,
    pub stunned_by: Option<PlayerObservation>,
}
/// Separate camera and body coordinates: LOS goes to the eyes; last seen is the body.
#[derive(Clone, Copy, Debug)]
pub struct PlayerPose {
    pub camera: PlayerCamera,
    pub root: Position,
}
#[derive(Clone, Copy, Debug)]
pub struct ColliderContact {
    /// None when the touching collider has no player component on that GameObject.
    pub player_component: Option<u64>,
    pub local_player: u64,
    pub vent_finished: bool,
    pub stun: f32,
    pub targetability: Targetable,
    /// Must come from the actual elevator query when the preceding checks pass.
    pub separated_by_elevator: Option<bool>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    spawn_id: u64,
    brain: Brain,
    combat: CrawlerCombat,
    since_bite: f32,
    last_frame: Option<u64>,
}
impl Actor {
    /// Use once per confirmed source spawn, never merely from a weighted spawn choice.
    pub fn new(spawn_id: u64, movement: CrawlerCombat) -> Result<Self, &'static str> {
        if movement.is_dead
            || movement.hp != 4
            || ![
                movement.agent_speed,
                movement.signed_speed,
                movement.average_velocity,
                movement.last_hit_realtime,
            ]
            .into_iter()
            .all(f32::is_finite)
        {
            return Err("not a fresh observed crawler spawn");
        }
        Ok(Self {
            spawn_id,
            brain: Brain::default(),
            combat: movement,
            since_bite: 0.,
            last_frame: None,
        })
    }
    pub fn spawn_id(&self) -> u64 {
        self.spawn_id
    }
    pub fn brain(&self) -> &Brain {
        &self.brain
    }
    pub fn combat(&self) -> &CrawlerCombat {
        &self.combat
    }
    pub fn tick(
        &mut self,
        f: Frame,
        obs: Observer,
        players: &[PlayerPose],
        blocked: impl FnMut(Position, Position, u32, bool) -> Result<bool, &'static str>,
    ) -> Result<Vec<Event>, &'static str> {
        if self.last_frame == Some(f.seq) {
            return Ok(Vec::new());
        }
        if self.last_frame.is_some_and(|n| n > f.seq) {
            return Err("out-of-order crawler frame");
        }
        if !f.dt.is_finite() || f.dt < 0. || !f.stun.is_finite() {
            return Err("invalid actor frame");
        }
        if self.combat.is_dead {
            self.last_frame = Some(f.seq);
            return Ok(Vec::new());
        }
        let next_clock = self.since_bite + f.dt;
        if !next_clock.is_finite() {
            return Err("invalid crawler clock");
        }
        let special = f.is_owner && f.special_animation;
        let search = self.brain.mode == Mode::Searching;
        let query = self.brain.vision_due(f.is_owner, f.stun)
            && !(search && f.stunned_by.is_some())
            && !(!search && special);
        let vision = if query {
            let tracking = !search && !self.brain.lost;
            let sight = Sight {
                eye: obs.eye,
                forward: obs.forward,
                degrees: if tracking { 65. } else { 55. },
                range: if tracking { 80 } else { 60 },
                proximity_awareness: -1,
                outside: obs.outside,
                can_see_through_fog: obs.sees_through_fog,
                foggy: obs.foggy,
            };
            // Scan source order without a per-enemy camera vector or quadratic ID scan.
            let mut blocked = blocked;
            let mut seen = Vision::NoPlayer;
            // Validate the eye even when this instance has zero player cameras.
            first_visible(sight, &[], &mut blocked)?;
            for pose in players {
                if first_visible(sight, std::slice::from_ref(&pose.camera), &mut blocked)?.is_some()
                {
                    if players
                        .iter()
                        .filter(|q| q.camera.id == pose.camera.id)
                        .count()
                        != 1
                    {
                        return Err("duplicate visible player ID");
                    }
                    seen = Vision::Player(PlayerObservation {
                        id: pose.camera.id,
                        position: pose.root,
                    });
                    break;
                }
            }
            seen
        } else {
            Vision::NotObserved
        };
        let mut pending = self.brain.clone();
        let events = pending.tick_notice(
            f.dt,
            f.local_player,
            f.is_owner,
            f.stun,
            special,
            f.stunned_by,
            vision,
        )?;
        self.brain = pending;
        self.since_bite = next_clock;
        self.last_frame = Some(f.seq);
        self.combat.in_special_animation = special;
        Ok(events)
    }
    /// Call only on validated authoritative acknowledgement, including remotely initiated chases.
    pub fn confirm_chase(&mut self, target: u64) -> Vec<Event> {
        if self.combat.is_dead
            || (self.brain.mode == Mode::Chasing && self.brain.target == Some(target))
        {
            return vec![];
        }
        self.brain.confirm_begin_chase(target)
    }
    pub fn confirm_search(&mut self) {
        if !self.combat.is_dead && self.brain.mode != Mode::Searching {
            self.brain.confirm_searching()
        }
    }
    /// Only call for a physics contact. Distance/visibility alone never generates damage.
    pub fn contact(&mut self, c: ColliderContact) -> Result<Option<ContactDamage>, &'static str> {
        if self.combat.is_dead || self.since_bite < 0.65 || !c.vent_finished {
            return Ok(None);
        }
        if !c.stun.is_finite() {
            return Err("invalid stun observation");
        }
        if c.stun >= 0. || c.player_component != Some(c.local_player) {
            return Ok(None);
        }
        let gate = Targetable {
            cannot_be_in_ship: false,
            override_inside_factory_check: false,
            ..c.targetability
        };
        if !gate.evaluate()?
            || c.separated_by_elevator
                .ok_or("missing elevator observation")?
        {
            return Ok(None);
        }
        let effect = accepted_contact(&mut self.since_bite, c.player_component);
        if let Some(e) = effect {
            self.combat.agent_speed = e.new_agent_speed
        }
        Ok(effect)
    }
    /// A single already-validated gameplay hit, not an untrusted remote message.
    pub fn hit(
        &mut self,
        force: i32,
        owner: bool,
        rng: Option<f32>,
        realtime: Option<f32>,
    ) -> Result<Option<HitEffects>, &'static str> {
        if force < 0 {
            return Err("negative damage not a validated attack");
        }
        self.combat.hit(force, owner, rng, realtime)
    }
    /// Authoritative non-destroy KillEnemy acknowledgement. The indoor Crawler
    /// prefab costs 3 power; the base KillEnemy releases it once. Historical
    /// power without deaths and diversity are deliberately not decremented.
    pub fn confirm_death(&mut self, round: &mut crate::IndoorState) -> Result<bool, &'static str> {
        if self.combat.is_dead {
            return Ok(false);
        }
        if !round.power.is_finite() || round.power < 0. {
            return Err("invalid indoor power");
        }
        self.combat.confirm_authoritative_death();
        round.power = (round.power - 3.).max(0.);
        round.cannot_spawn_more = false;
        Ok(true)
    }
}
