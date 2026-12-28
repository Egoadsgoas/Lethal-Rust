//! Bounded local game kinematics for audited original Lethal Company ladders.
//! This crate never opens Unity/network state or executes game code.
mod catalogue;
mod math;
pub use catalogue::{Anchor, Catalogue, Ladder, Restrictions, Timing};
pub use math::{
    climb_position, ordered_clamp, smooth_step_01, snap_fraction, snap_position, Rotation, Vec3,
};

/// NonSerialized defaults from this build of StartOfRound, not the PhysicsManager
/// physical collision matrix and not the interaction picker mask.
pub const ENTRY_OBSTRUCTION_MASK: u32 = 1107298561;
pub const CLIMB_OBSTRUCTION_MASK: u32 = (-1111790665_i32) as u32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProbeKind {
    EntryLinecast,
    ClimbRaycast,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub kind: ProbeKind,
    pub from: Vec3,
    pub to: Vec3,
    pub layer_mask: u32,
    pub ignore_triggers: bool,
}
pub fn entry_target(anchor: Vec3, body_y: f32, bottom_y: f32, top_y: f32) -> Vec3 {
    [
        anchor[0],
        ordered_clamp(body_y, bottom_y + 0.3, top_y - 2.2),
        anchor[2],
    ]
}
pub fn entry_probe(camera: Vec3, target: Vec3, root_y: f32, top_y: f32) -> Probe {
    let mut to = target;
    if root_y >= top_y - 0.5 {
        to[1] += 2.8;
    }
    Probe {
        kind: ProbeKind::EntryLinecast,
        from: camera,
        to,
        layer_mask: ENTRY_OBSTRUCTION_MASK,
        ignore_triggers: true,
    }
}
pub fn climb_probe(camera: Vec3, root: Vec3, up: Vec3, move_y: f32) -> Probe {
    let (from, dir) = if move_y < 0.0 {
        (root, up.map(|x| -x))
    } else {
        (std::array::from_fn(|i| camera[i] + up[i] * 0.07), up)
    };
    Probe {
        kind: ProbeKind::ClimbRaycast,
        from,
        to: std::array::from_fn(|i| from[i] + dir[i] * 0.15),
        layer_mask: CLIMB_OBSTRUCTION_MASK,
        ignore_triggers: true,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Endpoint {
    Bottom,
    Top,
}
pub fn reached_endpoint(y: f32, bottom: f32, top: f32) -> Option<Endpoint> {
    if y < bottom {
        Some(Endpoint::Bottom)
    } else if y + 2.0 > top {
        Some(Endpoint::Top)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Player {
    pub body_position: Vec3,
    pub body_rotation: Rotation,
    pub controller_enabled: bool,
    pub entering_animation: bool,
    pub in_special_animation: bool,
    pub is_climbing: bool,
    pub is_crouching: bool,
}
impl Player {
    pub fn from_pose(position: Vec3, rotation: Rotation) -> Result<Self, String> {
        finite(&position)?;
        let rotation = rotation.unit().ok_or("invalid body rotation")?;
        Ok(Self {
            body_position: position,
            body_rotation: rotation,
            controller_enabled: true,
            entering_animation: false,
            in_special_animation: false,
            is_climbing: false,
            is_crouching: false,
        })
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Press<'a> {
    /// Result of the actual local interaction-picker, not a guessed nearest ladder.
    pub pointed_collider: Option<&'a str>,
    pub performed: bool,
    pub locally_authorized_player: bool,
    pub player_dead: bool,
    pub seconds_since_item_slot_switch: f32,
    pub in_special_menu: bool,
    pub grab_animation: bool,
    pub typing_chat: bool,
    pub terminal_open: bool,
    pub throwing: bool,
    pub inspecting: bool,
    pub enemy_animation: bool,
    pub jetpack: bool,
    pub disabling_jetpack: bool,
    pub ship_suction: bool,
    pub holding_object: bool,
    pub holding_two_handed: bool,
    pub sinking: f32,
    pub disable_interact: bool,
    pub firing_players_cutscene: bool,
    pub trigger_special_animation_busy: bool,
    pub in_hangar_room: bool,
    pub camera_position: Vec3,
    pub player_root_y: f32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rejection {
    WrongCollider,
    InputOwnerOrMenu,
    BlockedByInputState,
    HeldItem,
    Sinking,
    DisabledInteract,
    BusyTrigger,
    OtherSpecialAnimation,
    Cutscene,
    NotInteractable,
    Cooldown,
    InHangarRoom,
    Obstructed,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PressKind {
    Rejected(Rejection),
    Started,
    Cancelled,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PressResult {
    pub kind: PressKind,
    pub cooldown_consumed: bool,
    pub fall_gravity_reset: bool,
    pub snap_target: Option<Vec3>,
    pub probe: Option<Probe>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Idle,
    Entering,
    Climbing,
    Exiting(Endpoint),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameEvent {
    None,
    EnterSnapComplete,
    Exiting(Endpoint),
    ExitComplete(Endpoint),
    CancelledByDeath,
    ForceCancelRequired,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub dt: f32,
    pub move_y: f32,
    pub player_root_position: Vec3,
    pub camera_position: Vec3,
    pub player_dead: bool,
    /// Sum already composed by the actual game update. Above 8magnitude, the
    /// caller must route the original StopSpecialAnimation/external force effects.
    pub external_force_magnitude: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameResult {
    pub event: FrameEvent,
    pub stage: Stage,
    pub probe: Option<Probe>,
    /// For exit only: request camera Slerp toward its actual parent, rather
    /// than assuming a renderer quaternion or synthesizing a visual pose.
    pub camera_parent_blend: Option<f32>,
    pub camera_neutral_requested: bool,
}
pub struct Traversal {
    pub ladder: Ladder,
    speed: f32,
    cooldown: f32,
    stage: Stage,
    timer: f32,
    snap_target: Vec3,
}
impl Traversal {
    /// Create a local ladder instance as if its actual InteractTrigger.OnEnable ran.
    pub fn new(
        catalogue: &Catalogue,
        ladder_id: &str,
        player_script_id: &str,
    ) -> Result<Self, String> {
        let ladder = catalogue
            .ladder(ladder_id)
            .ok_or("unsupported original ladder id")?
            .clone();
        let speed = catalogue
            .actor_speed(player_script_id)
            .ok_or("unknown original player climb profile")?;
        let initial = ladder.timing.cooldown_seconds;
        Ok(Self {
            ladder,
            speed,
            cooldown: initial,
            stage: Stage::Idle,
            timer: 0.0,
            snap_target: [0.0; 3],
        })
    }
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn cooldown(&self) -> f32 {
        self.cooldown
    }
    pub fn climb_speed(&self) -> f32 {
        self.speed
    }
    pub fn using_this_ladder(&self) -> bool {
        self.stage != Stage::Idle
    }
    fn check_press(&self, p: &Player, x: &Press<'_>) -> Option<Rejection> {
        if x.pointed_collider != Some(self.ladder.collider_id.as_str()) {
            return Some(Rejection::WrongCollider);
        }
        if !x.performed
            || !x.locally_authorized_player
            || x.player_dead
            || x.seconds_since_item_slot_switch < 0.2
            || x.in_special_menu
        {
            return Some(Rejection::InputOwnerOrMenu);
        }
        if x.grab_animation
            || x.typing_chat
            || x.terminal_open
            || x.throwing
            || x.inspecting
            || x.enemy_animation
            || x.jetpack
            || x.disabling_jetpack
            || x.ship_suction
        {
            return Some(Rejection::BlockedByInputState);
        }
        let rules = self.ladder.restrictions;
        if x.holding_object && !rules.one_handed
            || x.holding_two_handed && (!rules.two_handed || rules.special_character_animation)
        {
            return Some(Rejection::HeldItem);
        }
        if x.sinking > 0.73 {
            return Some(Rejection::Sinking);
        }
        if (p.is_climbing && !self.using_this_ladder())
            || (!p.is_climbing && p.in_special_animation && !rules.allow_use_during_animation)
        {
            return Some(Rejection::OtherSpecialAnimation);
        }
        if x.disable_interact {
            return Some(Rejection::DisabledInteract);
        }
        if x.trigger_special_animation_busy {
            return Some(Rejection::BusyTrigger);
        }
        if x.firing_players_cutscene {
            return Some(Rejection::Cutscene);
        }
        None
    }
    pub fn press(
        &mut self,
        p: &mut Player,
        input: Press<'_>,
        mut blocked: impl FnMut(Probe) -> bool,
    ) -> Result<PressResult, String> {
        finite(&p.body_position)?;
        finite(&input.camera_position)?;
        if !input.player_root_y.is_finite()
            || !input.seconds_since_item_slot_switch.is_finite()
            || !input.sinking.is_finite()
        {
            return Err("invalid original-tap context".into());
        }
        let mut result = PressResult {
            kind: PressKind::Started,
            cooldown_consumed: false,
            fall_gravity_reset: false,
            snap_target: None,
            probe: None,
        };
        let reject = |mut r: PressResult, v: Rejection| {
            r.kind = PressKind::Rejected(v);
            r
        };
        if let Some(why) = self.check_press(p, &input) {
            return Ok(reject(result, why));
        }
        if self.using_this_ladder() {
            // Interact's usingLadder branch runs before its cooldown check.
            self.cancel(p);
            result.kind = PressKind::Cancelled;
            return Ok(result);
        }
        if !self.ladder.restrictions.interactable {
            return Ok(reject(result, Rejection::NotInteractable));
        }
        if self.cooldown >= 0.0 {
            return Ok(reject(result, Rejection::Cooldown));
        }
        self.cooldown = self.ladder.timing.cooldown_seconds;
        result.cooldown_consumed = true;
        result.fall_gravity_reset = true;
        if input.in_hangar_room {
            return Ok(reject(result, Rejection::InHangarRoom));
        }
        let top = self.ladder.top.position[1];
        let target = entry_target(
            self.ladder.horizontal.position,
            p.body_position[1],
            self.ladder.bottom.position[1],
            top,
        );
        let probe = entry_probe(input.camera_position, target, input.player_root_y, top);
        self.snap_target = target; // source node gets set before obstruction check
        result.snap_target = Some(target);
        result.probe = Some(probe);
        if blocked(probe) {
            return Ok(reject(result, Rejection::Obstructed));
        }
        p.entering_animation = true;
        p.in_special_animation = true;
        p.is_crouching = false;
        p.controller_enabled = false;
        self.timer = 0.0;
        self.stage = Stage::Entering;
        Ok(result)
    }
    fn normal_phase(&self, event: FrameEvent) -> FrameResult {
        FrameResult {
            event,
            stage: self.stage,
            probe: None,
            camera_parent_blend: None,
            camera_neutral_requested: false,
        }
    }
    /// Run once per source update tick, even when nobody points at this ladder.
    /// Calling this separately from frame() is only for scheduling an idle ladder;
    /// frame() already uses it for the locally tracked ladder.
    pub fn tick_cooldown(&mut self, dt: f32) -> Result<(), String> {
        delta(dt)?;
        if self.cooldown >= 0.0 {
            self.cooldown -= dt;
        }
        Ok(())
    }
    /// One local player Update then one null-yield ladder coroutine resume.
    /// Does not carry sub-frame remainder across a stage boundary.
    pub fn frame(
        &mut self,
        p: &mut Player,
        input: Frame,
        mut blocked: impl FnMut(Probe) -> bool,
    ) -> Result<FrameResult, String> {
        delta(input.dt)?;
        finite(&input.player_root_position)?;
        finite(&input.camera_position)?;
        finite(&p.body_position)?;
        if !input.move_y.is_finite()
            || !(-1.0..=1.0).contains(&input.move_y)
            || !input.external_force_magnitude.is_finite()
            || input.external_force_magnitude < 0.0
        {
            return Err("invalid original-climb frame".into());
        }
        self.tick_cooldown(input.dt)?;
        if self.using_this_ladder() && input.player_dead {
            self.cancel(p);
            let mut out = self.normal_phase(FrameEvent::CancelledByDeath);
            out.camera_neutral_requested = true;
            return Ok(out);
        }
        let mut out = self.normal_phase(FrameEvent::None);
        match self.stage {
            Stage::Idle => {}
            Stage::Entering => {
                self.timer += input.dt;
                let t = snap_fraction(self.timer, self.ladder.timing.snap_seconds);
                p.body_position = snap_position(p.body_position, self.snap_target, t);
                p.body_rotation = p.body_rotation.lerp(self.ladder.player_node.rotation, t);
                if self.timer > self.ladder.timing.snap_seconds {
                    // TeleportPlayer(...allowInteractTrigger: true) does not override
                    // its default enableController=true. It enables during climbing.
                    p.body_position = self.snap_target;
                    p.controller_enabled = true;
                    p.entering_animation = false;
                    p.is_climbing = true;
                    self.stage = Stage::Climbing;
                    out.event = FrameEvent::EnterSnapComplete;
                }
            }
            Stage::Climbing => {
                if input.external_force_magnitude > 8.0 {
                    // StopSpecialAnimation applies additional ownership/terminal and
                    // pose effects, then may still finish this Update. Do not model
                    // the external-force path as a fabricated ordinary climb step.
                    out.event = FrameEvent::ForceCancelRequired;
                    return Ok(out);
                }
                let up = p.body_rotation.up();
                let probe = climb_probe(
                    input.camera_position,
                    input.player_root_position,
                    up,
                    input.move_y,
                );
                out.probe = Some(probe);
                if !blocked(probe) {
                    p.body_position =
                        climb_position(p.body_position, up, input.move_y, self.speed, input.dt);
                }
                if let Some(end) = reached_endpoint(
                    p.body_position[1],
                    self.ladder.bottom.position[1],
                    self.ladder.top.position[1],
                ) {
                    self.snap_target = match end {
                        Endpoint::Bottom => self.ladder.bottom.position,
                        Endpoint::Top => self.ladder.top.position,
                    };
                    p.is_climbing = false;
                    self.timer = 0.0;
                    self.stage = Stage::Exiting(end);
                    out.event = FrameEvent::Exiting(end);
                }
            }
            Stage::Exiting(end) => {
                self.timer += input.dt;
                let short = self.ladder.timing.snap_seconds / 2.0;
                let t = snap_fraction(self.timer, short);
                p.body_position = snap_position(p.body_position, self.snap_target, t);
                p.body_rotation = p.body_rotation.lerp(self.ladder.player_node.rotation, t);
                out.camera_parent_blend = Some(t);
                if self.timer > short {
                    p.in_special_animation = false;
                    p.controller_enabled = true;
                    self.stage = Stage::Idle;
                    self.cooldown = self.ladder.timing.cooldown_seconds;
                    out.event = FrameEvent::ExitComplete(end);
                    out.camera_neutral_requested = true;
                }
            }
        }
        out.stage = self.stage;
        Ok(out)
    }
    /// Source CancelLadderAnimation receipt. The source does not assign
    /// enteringSpecialAnimation here if cancelled during entry.
    pub fn cancel(&mut self, p: &mut Player) -> bool {
        if !self.using_this_ladder() {
            return false;
        }
        self.stage = Stage::Idle;
        self.cooldown = self.ladder.timing.cooldown_seconds;
        p.is_climbing = false;
        p.controller_enabled = true;
        p.in_special_animation = false;
        true
    }
}
pub fn ladder_camera_angles(pitch: f32, yaw: f32, look_delta: [f32; 2]) -> [f32; 2] {
    [
        ordered_clamp(pitch - look_delta[1] * 2.0, -60.0, 25.0),
        ordered_clamp(yaw + look_delta[0] * 2.0, -60.0, 60.0),
    ]
}
fn finite(p: &Vec3) -> Result<(), String> {
    if p.iter().all(|v| v.is_finite() && v.abs() <= 1e6) {
        Ok(())
    } else {
        Err("unsupported world coordinates".into())
    }
}
fn delta(dt: f32) -> Result<(), String> {
    if dt.is_finite() && (0.0..=5.0).contains(&dt) {
        Ok(())
    } else {
        Err("unsupported frame delta".into())
    }
}
