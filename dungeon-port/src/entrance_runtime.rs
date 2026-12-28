//! Exact offline main-entrance ray/hold and local pose effects on the two-room fixture.
//! Requires host-supplied local camera and observed original generation phase; no continuous route,
//! Unity PhysX parity, actual renderer movement, animation/audio/RPC callbacks, or extra game worlds.
use super::{EntranceScene, FactoryEcs, INSIDE, OUTSIDE};
use crate::{check, fail, num, ptr, read, Value, F};
use lre_original_physics::{CollisionFilter, ShipCollision, TriggerPolicy};
use serde::Serialize;
use std::path::Path;
const OUT_BOX: &str = "level4:4525";
const IN_BOX: &str = "sharedassets1.assets:15601";
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
pub enum Side {
    Outside,
    Inside,
}
impl Side {
    fn index(self) -> usize {
        match self {
            Self::Outside => 0,
            Self::Inside => 1,
        }
    }
    fn endpoint(self) -> &'static str {
        match self {
            Self::Outside => OUTSIDE,
            Self::Inside => INSIDE,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Gates {
    pub is_owner: bool,
    pub is_player_controlled: bool,
    pub is_server: bool,
    pub is_host_player_object: bool,
    pub is_testing_player: bool,
    pub quick_menu: bool,
    pub special_menu: bool,
    pub grabbing: bool,
    pub typing: bool,
    pub special_interaction: bool,
    pub throwing: bool,
    pub holding_item: bool,
    pub two_handed: bool,
    pub firing_cutscene: bool,
}
impl Default for Gates {
    fn default() -> Self {
        Self {
            is_owner: true,
            is_player_controlled: true,
            is_server: false,
            is_host_player_object: false,
            is_testing_player: false,
            quick_menu: false,
            special_menu: false,
            grabbing: false,
            typing: false,
            special_interaction: false,
            throwing: false,
            holding_item: false,
            two_handed: false,
            firing_cutscene: false,
        }
    }
}
impl Gates {
    pub fn original_local_update(self) -> bool {
        (self.is_owner
            && self.is_player_controlled
            && (!self.is_server || self.is_host_player_object))
            || self.is_testing_player
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub camera_position: [f32; 3],
    pub camera_forward: [f32; 3],
    pub dt: f32,
    pub realtime_seconds: f32,
    pub interact_held: bool,
    pub gates: Gates,
}
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Hover {
    pub side: Side,
    pub source_box: &'static str,
    pub distance_m: f32,
}
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Player {
    pub world_position: [f32; 3],
    pub server_position: [f32; 3],
    pub body_euler: [f32; 3],
    pub inside_factory: bool,
    pub in_elevator: bool,
    pub in_hangar_ship_room: bool,
    pub controller_enabled: bool,
    pub teleporting_this_frame: bool,
    pub teleported_last_frame: bool,
    pub time_since_taking_gravity_damage: f32,
    pub average_velocity: f32,
    /// None means an unoccupied slot, not a held object's indoor flag.
    pub item_slots_in_factory: Vec<Option<bool>>,
    pub item_only_slot_in_factory: Option<bool>,
}
#[derive(Debug, Serialize)]
pub enum Outcome {
    Idle,
    Holding {
        side: Side,
        fill_seconds: f32,
        required_seconds: f32,
    },
    Blocked {
        title: &'static str,
        message: &'static str,
    },
    Travel {
        source: String,
        destination: String,
        target_position: [f32; 3],
        target_yaw: f32,
        now_inside: bool,
    },
}
#[derive(Debug, Serialize)]
pub struct Step {
    pub hover: Option<Hover>,
    pub outcome: Outcome,
    // These are notifications at their source managed call sites; animation, sound and culling
    // are not run by this fixture.
    pub request_start_opening: Option<Side>,
    pub request_finish_opening_on_release: Option<Side>,
    pub request_finish_after_teleport: Option<Side>,
}
#[derive(Clone, Copy, Debug)]
struct Trigger {
    time: f32,
    speed: f32,
    cooldown_time: f32,
    initial_cooldown: f32,
    allowed_one: bool,
    allowed_two: bool,
}
impl Trigger {
    fn load(v: &Value, side: Side) -> F<Self> {
        let fields = &v["gameplay_fields"];
        let id = match side {
            Side::Outside => "level4:4957",
            Side::Inside => "sharedassets1.assets:18287",
        };
        check(
            v["interaction"] == id
                && v["teleport"] == side.endpoint()
                && v["tag"] == "InteractTrigger"
                && v["events"]["onInteract"] == "TeleportPlayer"
                && v["events"]["onInteractEarly"] == "StartOpeningEntrance"
                && v["events"]["onStopInteract"] == "FinishOpeningEntrance"
                && fields["holdInteraction"] == 1
                && fields["interactable"] == 1
                && fields["interactCooldown"] == 1,
            "original hold trigger owner/event changed",
        )?;
        for key in [
            "specialCharacterAnimation",
            "isLadder",
            "allowUseWhileInAnimation",
            "isPlayingSpecialAnimation",
            "usingLadder",
            "triggerOnce",
            "RandomChanceTrigger",
        ] {
            check(
                fields[key] == 0,
                "unsupported modifier on source entrance InteractTrigger",
            )?;
        }
        let time = num(fields, "timeToHold")?;
        let speed = num(fields, "timeToHoldSpeedMultiplier")?;
        let cooldown_time = num(fields, "cooldownTime")?;
        let initial_cooldown = num(fields, "currentCooldownValue")?;
        check(
            (0.2..=3.).contains(&time)
                && speed == 1.
                && cooldown_time == 1.
                && initial_cooldown == 0.,
            "unverified original hold/cooldown bounds",
        )?;
        Ok(Self {
            time,
            speed,
            cooldown_time,
            initial_cooldown,
            allowed_one: fields["oneHandedItemAllowed"] == 1,
            allowed_two: fields["twoHandedItemAllowed"] == 1,
        })
    }
}
pub struct EntranceRuntime {
    range: f32,
    mask: u32,
    config: [Trigger; 2],
    cooldown: [f32; 2],
    recent_hover: Option<Side>,
    held_by_player: [bool; 2],
    fill_seconds: f32,
    used_at: [Option<f32>; 2],
}
/// Genuine scalar body of HUDManager.HoldInteractionFill, separated for the local original C# oracle.
pub fn hold_fill_step(fill: &mut f32, dt: f32, hold_seconds: f32, speed: f32) -> bool {
    if hold_seconds == -1. {
        return false;
    }
    *fill += dt * speed;
    if *fill > hold_seconds {
        *fill = 0.;
        true
    } else {
        false
    }
}
/// Genuine InteractTrigger.Update update of the local countdown; no update once negative.
pub fn countdown_step(cooldown: &mut f32, dt: f32) {
    if *cooldown >= 0. {
        *cooldown -= dt;
    }
}
impl EntranceRuntime {
    pub fn load(source: &Path, controller_proof: &Path) -> F<Self> {
        let original = read(source)?;
        let v = &original["runtime_input"];
        let profile = read(controller_proof)?;
        check(
            v["controller"] == "level3:6903"
                && ptr(&v["camera"])?.as_deref() == Some("level3:3645")
                && v["source_physics"] == "globalgamemanagers:10"
                && v["queries_hit_triggers"] == true
                && v["queries_hit_backfaces"] == false
                && profile["player"] == v["controller"]
                && profile["gameplayCamera"] == "level3:3645"
                && profile["grabDistance"] == v["grab_distance"]
                && profile["interactableObjectsMaskSource"]
                    == "original nonserialized managed field initializer",
            "invalid original query provenance",
        )?;
        let range = num(v, "grab_distance")?;
        let mask = u32::try_from(
            profile["interactableObjectsMask"]
                .as_u64()
                .ok_or("missing source Physics.Raycast mask")?,
        )
        .map_err(fail)?;
        check(
            range == 3. && mask == 0x40000340,
            "unexpected original gameplay camera ray contract",
        )?;
        let a = Trigger::load(&v["trigger_config"]["outside"], Side::Outside)?;
        let b = Trigger::load(&v["trigger_config"]["inside"], Side::Inside)?;
        Ok(Self {
            range,
            mask,
            config: [a, b],
            cooldown: [a.initial_cooldown, b.initial_cooldown],
            recent_hover: None,
            held_by_player: [false; 2],
            fill_seconds: 0.,
            used_at: [None; 2],
        })
    }
    pub fn active_cooldown(&self, side: Side) -> f32 {
        self.cooldown[side.index()]
    }
    pub fn used_at(&self, side: Side) -> Option<f32> {
        self.used_at[side.index()]
    }
    pub fn pick(
        &self,
        pose: &Frame,
        inside: bool,
        moon: &ShipCollision,
        factory: &FactoryEcs,
        link: &EntranceScene,
    ) -> F<Option<Hover>> {
        let d = pose.camera_forward;
        let p = pose.camera_position;
        check(
            p.into_iter().chain(d).all(f32::is_finite)
                && d.into_iter().map(|x| x * x).sum::<f32>() > 1e-8,
            "invalid finite local camera ray",
        )?;
        if !pose.gates.original_local_update()
            || pose.gates.grabbing
            || pose.gates.quick_menu
            || pose.gates.special_menu
        {
            return Ok(None);
        }
        if !inside {
            check(
                moon.source_scene == "level4",
                "entrance source ray is not verified Experimentation scene",
            )?;
            // No only_source cast: nearer colliders in the actual original query mask must occlude the target.
            let h = moon
                .raycast(
                    p,
                    d,
                    self.range,
                    CollisionFilter {
                        layer_mask: self.mask,
                        triggers: TriggerPolicy::Include,
                        ..Default::default()
                    },
                )
                .map_err(fail)?;
            return Ok(h
                .filter(|h| h.source.collider_id == OUT_BOX && h.source.layer == 9)
                .map(|hit| Hover {
                    side: Side::Outside,
                    source_box: OUT_BOX,
                    distance_m: hit.distance_m,
                }));
        }
        let (Some(spawned), Some(collider)) = (&link.spawned, &link.shape) else {
            return Ok(None);
        };
        check(
            spawned.endpoint.collider == IN_BOX
                && spawned.trigger_layer == 9
                && self.mask & (1 << 9) != 0,
            "invalid source indoor interaction shape",
        )?;
        let ray = rapier3d::prelude::Ray::new(
            rapier3d::prelude::Point::from(p),
            rapier3d::prelude::Vector::from(d).normalize(),
        );
        // Unity Physics.Raycast does not detect the queried collider if the ray origin is inside it.
        if collider
            .shape()
            .contains_point(collider.position(), &ray.origin)
        {
            return Ok(None);
        }
        let Some(target) = collider
            .shape()
            .cast_ray(collider.position(), &ray, self.range, true)
        else {
            return Ok(None);
        };
        let obstacle = factory.raycast_with_triggers(p, d, self.range, self.mask, None, true)?;
        Ok(match obstacle {
            Some(h) if h.distance_m <= target => None,
            _ => Some(Hover {
                side: Side::Inside,
                source_box: IN_BOX,
                distance_m: target,
            }),
        })
    }
    fn stop(&mut self, side: Side) -> Option<Side> {
        let i = side.index();
        if self.held_by_player[i] && self.cooldown[i] <= 0. {
            self.held_by_player[i] = false;
            Some(side)
        } else {
            None
        }
    }
    /// Run once per controlled-player update in the explicitly loaded local scene. This models
    /// cooldown update before hold input and returns scoped source events; it does not dispatch them.
    pub fn step(
        &mut self,
        frame: Frame,
        player: &mut Player,
        moon: &ShipCollision,
        factory: &FactoryEcs,
        link: &EntranceScene,
    ) -> F<Step> {
        check(
            frame.dt.is_finite()
                && (0.0..=0.25).contains(&frame.dt)
                && frame.realtime_seconds.is_finite()
                && frame.realtime_seconds >= 0.
                && player.body_euler.into_iter().all(f32::is_finite),
            "invalid source input step",
        )?;
        let hover = self.pick(&frame, player.inside_factory, moon, factory, link)?;
        countdown_step(&mut self.cooldown[0], frame.dt);
        if link.spawned.is_some() {
            countdown_step(&mut self.cooldown[1], frame.dt);
        }
        let mut step = Step {
            hover,
            outcome: Outcome::Idle,
            request_start_opening: None,
            request_finish_opening_on_release: None,
            request_finish_after_teleport: None,
        };
        if !frame.gates.original_local_update() {
            return Ok(step);
        }
        let side = hover.map(|h| h.side);
        let last = self.recent_hover;
        if last != side {
            if let Some(previous) = last {
                step.request_finish_opening_on_release = self.stop(previous);
                self.held_by_player[previous.index()] = false;
            }
        }
        self.recent_hover = side;
        let Some(side) = side else {
            self.fill_seconds = 0.;
            return Ok(step);
        };
        let i = side.index();
        let c = self.config[i];
        let g = frame.gates;
        if !frame.interact_held
            || self.cooldown[i] > 0.
            || g.grabbing
            || g.typing
            || g.special_interaction
            || g.throwing
            || g.holding_item && !c.allowed_one
            || g.two_handed && !c.allowed_two
        {
            self.fill_seconds = 0.;
            step.request_finish_opening_on_release = step
                .request_finish_opening_on_release
                .or_else(|| self.stop(side));
            return Ok(step);
        }
        if !hold_fill_step(&mut self.fill_seconds, frame.dt, c.time, c.speed) {
            if !self.held_by_player[i] {
                step.request_start_opening = Some(side);
            }
            self.held_by_player[i] = true;
            step.outcome = Outcome::Holding {
                side,
                fill_seconds: self.fill_seconds,
                required_seconds: c.time,
            };
            return Ok(step);
        }
        // ClickHoldInteraction tests cooldown > 0; Interact itself tests >= 0. Keep distinct.
        if g.firing_cutscene || self.cooldown[i] >= 0. {
            return Ok(step);
        }
        self.cooldown[i] = c.cooldown_time;
        self.held_by_player[i] = false;
        let Some(dest) = link.target(side.endpoint()) else {
            step.outcome = Outcome::Blocked {
                title: "???",
                message: "The entrance appears to be blocked.",
            };
            return Ok(step);
        };
        let entering = side == Side::Outside;
        check(
            dest.entrance_id == 0
                && dest.to_inside != entering
                && (entering && dest.component == INSIDE || !entering && dest.component == OUTSIDE),
            "unverified original main entrance counterpart",
        )?;
        let pos = dest.target_position.map(|x| x as f32);
        let yaw = dest.target_yaw_deg as f32;
        // PlayerControllerB.TeleportPlayer default withRotation=false, enableController=true;
        // EntranceTeleport then changes body Y only and sets the original current-scene/item flags.
        player.server_position = pos;
        player.world_position = pos;
        player.controller_enabled = true;
        player.teleporting_this_frame = true;
        player.teleported_last_frame = true;
        player.time_since_taking_gravity_damage = 1.;
        player.average_velocity = 0.;
        player.in_elevator = false;
        player.in_hangar_ship_room = false;
        player.body_euler[1] = yaw;
        for v in player.item_slots_in_factory.iter_mut().flatten() {
            *v = entering;
        }
        if let Some(v) = player.item_only_slot_in_factory.as_mut() {
            *v = entering;
        }
        player.inside_factory = entering;
        self.used_at[i] = Some(frame.realtime_seconds);
        step.request_finish_after_teleport = Some(side);
        step.outcome = Outcome::Travel {
            source: side.endpoint().into(),
            destination: dest.component.clone(),
            target_position: pos,
            target_yaw: yaw,
            now_inside: entering,
        };
        Ok(step)
    }
}
