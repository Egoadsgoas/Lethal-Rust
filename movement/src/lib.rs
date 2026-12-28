//! Standalone translation of selected scalar PlayerControllerB mechanics.
//! Collisions, movement inputs, animation and networking are deliberately not emulated.
pub mod assets;
pub mod first_person;
pub mod first_person_skin;
pub mod vitals;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VerticalVelocity {
    pub capped: f32,
    pub uncapped: f32,
}
impl VerticalVelocity {
    /// Called by the jump timeline when the first original wait expires.
    /// The original coroutine waits 0.15 s before this assignment; clock scheduling is external.
    pub fn apply_jump_impulse(&mut self, serialized_jump_force: f32) {
        self.capped = serialized_jump_force;
        self.uncapped = serialized_jump_force;
    }
}

fn clamp(x: f32, min: f32, max: f32) -> f32 {
    if x < min {
        min
    } else if x > max {
        max
    } else {
        x
    }
}
fn move_towards(current: f32, target: f32, max_delta: f32) -> f32 {
    let d = target - current;
    if d.abs() <= max_delta {
        target
    } else {
        current + (if d >= 0.0 { 1.0 } else { -1.0 }) * max_delta
    }
}

/// Incremental weight, not a resummation of inventory. The original applies the clamping
/// per event, so items discarded after upper saturation do not recover an unseen surplus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarryWeight(pub f32);
impl Default for CarryWeight {
    fn default() -> Self {
        Self(1.0)
    }
}
impl CarryWeight {
    pub fn grab(&mut self, serialized_item_weight: f32) {
        self.0 = clamp(self.0 + (serialized_item_weight - 1.0), 1.0, 10.0);
    }
    pub fn discard(&mut self, serialized_item_weight: f32) {
        self.0 = clamp(self.0 - (serialized_item_weight - 1.0), 1.0, 10.0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SprintState {
    pub meter: f32,
    pub exhausted: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SprintFrame {
    pub dt: f32,
    pub sprint_time: f32,
    pub carry_weight: f32,
    pub sprinting: bool,
    pub walking: bool,
    pub movement_hindered: i32,
    pub drunkness: f32,
    /// Sample already evaluated by external Unity-compatible AnimationCurve input.
    pub drunkness_curve_sample: f32,
}
impl SprintState {
    /// LateUpdate stamina section, after original owner/gameplay gating.
    pub fn late_update(&mut self, frame: SprintFrame) {
        let factor = if frame.drunkness > 0.02 {
            (frame.drunkness_curve_sample - 1.25).abs()
        } else {
            1.0
        };
        if frame.sprinting {
            self.meter = clamp(
                self.meter - frame.dt / frame.sprint_time * frame.carry_weight * factor,
                0.0,
                1.0,
            );
        } else if frame.movement_hindered > 0 {
            if frame.walking {
                self.meter = clamp(
                    self.meter - frame.dt / frame.sprint_time * factor * 0.5,
                    0.0,
                    1.0,
                );
            }
        } else {
            let time = frame.sprint_time + if frame.walking { 9.0 } else { 4.0 };
            self.meter = clamp(self.meter + frame.dt / time * factor, 0.0, 1.0);
            if self.exhausted && self.meter > 0.2 {
                self.exhausted = false;
            }
        }
    }
}

/// The call site is the original walking Update branch. This does not decide when
/// entering that branch or the preceding sprint action/animation are permitted.
pub fn smooth_sprint_factor(current: f32, sprinting: bool, dt: f32) -> f32 {
    let (end, alpha) = if sprinting {
        (2.25, dt * 1.0)
    } else {
        (1.0, 10.0 * dt)
    };
    current + (end - current) * clamp(alpha, 0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkFrame {
    pub dt: f32,
    pub movement_speed: f32,
    pub carry_weight: f32,
    pub sinking: f32,
    pub crouching: bool,
    pub critically_injured: bool,
    pub limp_multiplier: f32,
    pub hindered_previous: i32,
    pub hindered_multiplier: f32,
    pub drunkness: f32,
    pub drunkness_curve_sample: f32,
    pub poison: f32,
    pub crouch_meter: f32,
    pub floor_normal: [f32; 3],
    pub walk_force: [f32; 3],
    pub slope_modifier: f32,
    pub slope_modifier_speed: f32,
    pub slope_intensity: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkResult {
    pub speed: f32,
    pub slope_modifier: f32,
}
impl WalkFrame {
    /// Ordinary movement branch (legacy developer debug override excluded).
    pub fn calculate(self) -> WalkResult {
        let mut speed = self.movement_speed / self.carry_weight;
        let mut slope_modifier = self.slope_modifier;
        if self.sinking > 0.73 {
            return WalkResult {
                speed: 0.0,
                slope_modifier,
            };
        }
        if self.crouching {
            speed /= 1.5;
        } else if self.critically_injured {
            speed *= self.limp_multiplier;
        }
        if self.hindered_previous > 0 {
            speed /= 2.0 * self.hindered_multiplier;
        }
        if self.drunkness > 0.0 {
            speed *= self.drunkness_curve_sample / 5.0 + 1.0;
        }
        if self.poison > 0.0 {
            speed *= 0.75;
        }
        if !self.crouching && self.crouch_meter > 1.2 {
            speed *= 0.5;
        }
        if !self.crouching {
            let [ax, ay, az] = self.floor_normal;
            let [bx, by, bz] = self.walk_force;
            let dot = ax * bx + ay * by + az * bz;
            let slope_rate = if dot > 0.05 {
                self.slope_modifier_speed + 0.45
            } else {
                self.slope_modifier_speed / 2.0
            };
            slope_modifier = move_towards(slope_modifier, dot, slope_rate * self.dt);
            let min = speed * 0.8;
            let adjusted = speed + self.slope_intensity * slope_modifier;
            speed = if min > adjusted { min } else { adjusted };
        }
        WalkResult {
            speed,
            slope_modifier,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JumpGate {
    pub menu_open: bool,
    pub owns_player: bool,
    pub player_controlled: bool,
    pub is_server: bool,
    pub is_host_player: bool,
    pub testing_player: bool,
    pub special_interaction: bool,
    pub chat_typing: bool,
    pub movement_hindered: i32,
    pub underwater: bool,
    pub exhausted: bool,
    pub on_ground: bool,
    pub near_ground: bool,
    pub sliding: bool,
    pub crouching: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JumpState {
    pub jumping: bool,
    pub slide_seconds: f32,
    pub meter: f32,
}
impl JumpState {
    /// Original Jump_performed up to the point where it sends game/animation events.
    pub fn perform(&mut self, gate: JumpGate) -> bool {
        let authority =
            gate.owns_player && gate.player_controlled && (!gate.is_server || gate.is_host_player);
        let slide_allows = !gate.sliding || self.slide_seconds > 2.5;
        let eligible = !gate.menu_open
            && (authority || gate.testing_player)
            && !gate.special_interaction
            && !gate.chat_typing
            && (gate.movement_hindered <= 0 || gate.underwater)
            && !gate.exhausted
            && (gate.on_ground || (!self.jumping && gate.near_ground))
            && !self.jumping
            && slide_allows
            && !gate.crouching;
        if eligible {
            self.slide_seconds = 0.0;
            self.jumping = true;
            self.meter = clamp(self.meter - 0.08, 0.0, 1.0);
        }
        eligible
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub sound: Option<GroundSound>,
    pub noise_distance: Option<f32>,
    pub damage: i32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundSound {
    pub hard: bool,
    pub loud: bool,
}
pub fn evaluate_landing(vertical: f32, uncapped: f32, taking_fall_damage: bool) -> Landing {
    // Match which speed field is consulted at each actual branch.
    let damage = if !taking_fall_damage {
        0
    } else if uncapped < -48.5 {
        100
    } else if uncapped < -45.0 {
        80
    } else if uncapped < -40.0 {
        50
    } else if vertical < -38.0 {
        30
    } else {
        0
    };
    Landing {
        sound: (vertical < -9.0).then_some(GroundSound {
            hard: vertical < -16.0,
            loud: vertical < -1.0,
        }),
        noise_distance: (vertical < -16.0).then_some(7.0),
        damage,
    }
}
