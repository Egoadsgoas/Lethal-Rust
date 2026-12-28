#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trigger {
    pub interactable: bool,
    pub one_handed_item_allowed: bool,
    pub two_handed_item_allowed: bool,
    pub hold_interaction: bool,
    pub time_to_hold: f32,
    pub time_to_hold_speed_multiplier: f32,
    pub held: bool,
    pub trigger_once: bool,
    pub has_triggered: bool,
    pub cooldown_enabled: bool,
    pub cooldown_time: f32,
    pub cooldown: f32,
    pub random_gate: bool,
    pub random_chance: i32,
    pub playing_special_animation: bool,
    pub allow_use_while_in_animation: bool,
    pub special_character_animation: bool,
    pub is_ladder: bool,
    pub using_ladder: bool,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actor {
    pub crew_firing_cutscene: bool,
    pub actor_in_special_animation: bool,
    pub actor_climbing_ladder: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    None,
    Invoke,
    CancelLadder,
    NeedsAnimationPath,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoldProgress {
    pub normalized_event: f32,
    pub invoke_early: bool,
}
impl Trigger {
    pub fn on_enable(&mut self) {
        if self.cooldown_enabled {
            self.cooldown = self.cooldown_time;
        }
    }
    pub fn update_cooldown(&mut self, dt: f32) {
        if self.cooldown >= 0.0 {
            self.cooldown -= dt;
        }
    }
    pub fn stop_interaction(&mut self) -> bool {
        let invoke_stop = self.held && self.cooldown <= 0.0;
        if invoke_stop {
            self.held = false;
        }
        invoke_stop
    }
    /// Takes the existing HUD accumulator, not a reconstruction of button timing/RNG.
    pub fn hold_not_filled(&mut self, hud_hold_fill: f32) -> HoldProgress {
        let plain = !self.special_character_animation && !self.is_ladder;
        let invoke_early = plain && !self.held;
        if plain {
            self.held = true;
        }
        HoldProgress {
            normalized_event: hud_hold_fill / self.time_to_hold,
            invoke_early,
        }
    }
    /// Interaction logic starts *after* original per-player selection/raycast/held-item handling.
    /// Random draw is the original caller's [0,100] sample when the trigger has a random gate.
    pub fn interact(&mut self, actor: Actor, random_sample: i32) -> Interaction {
        if (self.trigger_once && self.has_triggered) || actor.crew_firing_cutscene {
            return Interaction::None;
        }
        self.has_triggered = true;
        if self.random_gate && random_sample > self.random_chance {
            return Interaction::None;
        }
        if !self.interactable || self.playing_special_animation || self.using_ladder {
            return if self.using_ladder {
                Interaction::CancelLadder
            } else {
                Interaction::None
            };
        }
        if actor.actor_in_special_animation
            && !actor.actor_climbing_ladder
            && !self.allow_use_while_in_animation
        {
            return Interaction::None;
        }
        if self.cooldown_enabled {
            if self.cooldown >= 0.0 {
                return Interaction::None;
            }
            self.cooldown = self.cooldown_time;
            self.held = false;
        }
        if self.special_character_animation || self.is_ladder {
            Interaction::NeedsAnimationPath
        } else {
            Interaction::Invoke
        }
    }
}
