//! Private deterministic port of selected original managed Animator inputs.
//! No clip is selected by this module, and a managed write is not a GPU pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Write<'a> {
    Bool(&'a str, bool),
    Float(&'a str, f32),
    Int(&'a str, i32),
    Trigger(&'a str),
    Reset(&'a str),
    Layer(&'a str, f32),
}

/// Caller follows the stock owner/test-player gate before providing this frame.
/// Collision, raw input, and prior movement/sprint meter are observed, not inferred.
#[derive(Clone, Copy, Debug, Default)]
pub struct LocomotionInput {
    pub dt: f32,
    pub move_input: [f32; 2],
    pub flip_camera: bool,
    pub sprint: f32,
    pub toggle_sprint: bool,
    pub menu: bool,
    pub typing: bool,
    pub disable_move: bool,
    pub free_camera: bool,
    pub special: bool,
    pub entering: bool,
    pub ladder: bool,
    pub shocking: bool,
    pub vehicle: bool,
    pub hindered_previous: i32,
    pub hindered: i32,
    pub critically_injured: bool,
    pub sprint_meter: f32,
    pub slope_modifier: f32,
    /// Source Crouch(false) independently probes upward 1.1m. Do not pass false
    /// merely because the caller hasn't done that query.
    pub ceiling_blocks_uncrouch: bool,
    pub dead: bool,
    pub jumping: bool,
    pub grabbing: bool,
    pub terminal: bool,
}

/// Stock method inputs not implicit in a physics speed or animation enum.
#[derive(Clone, Copy, Debug, Default)]
pub struct LayerInput {
    pub dt: f32,
    pub special: bool,
    pub quick_special: bool,
    pub holding: bool,
    pub grabbing: bool,
    pub two_handed: bool,
    pub two_handed_animation: bool,
    pub disable_hands_on_wall: bool,
    /// Predicate from actual source 0.53m ray, not a generic collision check.
    pub hands_wall_ray: bool,
    pub shocking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub walking: bool,
    pub sprinting: bool,
    pub crouching: bool,
    pub exhausted: bool,
    pub sidling: bool,
    pub moving_forward: bool,
    pub sprint_latch: bool,
    pub sprint_released: bool,
    pub sprint_multiplier: f32,
    pub performing_emote: bool,
    pub emote_age: f32,
    pub special_weight: f32,
    pub hands_on_wall_weight: f32,
    pub upper_body_emote_remaining: f32,
    pub emote_weight: f32,
    pub upper_body_weight: f32,
    pub tired: f32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            walking: false,
            sprinting: false,
            crouching: false,
            exhausted: false,
            sidling: false,
            moving_forward: false,
            sprint_latch: false,
            sprint_released: false,
            sprint_multiplier: 1.,
            performing_emote: false,
            emote_age: 0.,
            special_weight: 0.,
            hands_on_wall_weight: 0.,
            upper_body_emote_remaining: 0.,
            emote_weight: 0.,
            upper_body_weight: 0.,
            tired: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocomotionOutput {
    pub move_input: [f32; 2],
    /// The original event happens before the below mutates the input vector.
    pub player_move_input_event: bool,
    pub emote_stopped: bool,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0., 1.)
}

impl State {
    fn allows_emote(&self, x: LocomotionInput) -> bool {
        !x.special
            && !x.dead
            && !x.jumping
            && !self.walking
            && !self.crouching
            && !x.ladder
            && !x.grabbing
            && !x.terminal
            && !x.typing
    }

    /// Stock PerformEmote only accepts these stock buttons. Invoking a mod or arbitrary
    /// emote API takes independent validation; this adapter won't invent the animation.
    pub fn perform_stock_emote(
        &mut self,
        performed: bool,
        locally_authorized: bool,
        slot: u8,
        x: LocomotionInput,
        mut emit: impl FnMut(Write<'static>),
    ) -> bool {
        if !performed
            || !locally_authorized
            || !matches!(slot, 1 | 2)
            || !self.allows_emote(x)
            || self.emote_age < 0.5
        {
            return false;
        }
        self.emote_age = 0.;
        self.performing_emote = true;
        emit(Write::Int("emoteNumber", i32::from(slot)));
        true
    }

    /// Original early PlayerControllerB.Update: movement, sprint, sideways, speed,
    /// emote stop, hinderedMovement. In particular speed follows the branch that
    /// the tick ENTERED, even when that branch just turned Walking off.
    pub fn locomotion(
        &mut self,
        x: LocomotionInput,
        mut emit: impl FnMut(Write<'static>),
    ) -> LocomotionOutput {
        let [mut horizontal, mut vertical] = x.move_input;
        if x.flip_camera {
            horizontal = -horizontal;
        }
        let sqr = |h: f32, v: f32| h * h + v * v;
        let move_event = sqr(horizontal, vertical).sqrt() > 0.2;
        if x.toggle_sprint {
            if x.sprint > 0.3 && self.sprint_released {
                self.sprint_latch = !self.sprint_latch;
                self.sprint_released = false;
            } else if x.sprint < 0.1 {
                self.sprint_released = true;
            }
        } else {
            self.sprint_latch = false;
        }
        let sprint_requested = x.sprint > 0.3 || self.sprint_latch;
        let ordinary_special = x.special && !x.ladder && !x.shocking;
        if x.menu || x.typing || x.disable_move || ordinary_special {
            horizontal = 0.;
            vertical = 0.;
        }
        if self.walking {
            if x.free_camera || sqr(horizontal, vertical) <= 0.19 || ordinary_special {
                self.walking = false;
                self.sprinting = false;
                self.sprint_latch = false;
                emit(Write::Bool("Walking", false));
                emit(Write::Bool("Sprinting", false));
                emit(Write::Bool("Sideways", false));
            } else if sprint_requested
                && x.hindered_previous <= 0
                && !x.critically_injured
                && x.sprint_meter > 0.1
            {
                if !self.sprinting && x.sprint_meter < 0.3 {
                    self.exhausted = true;
                } else {
                    if self.crouching && !x.ceiling_blocks_uncrouch {
                        self.crouching = false;
                        emit(Write::Bool("crouching", false));
                    }
                    self.sprinting = true;
                    emit(Write::Bool("Sprinting", true));
                }
            } else {
                self.sprinting = false;
                self.sprint_latch = false;
                if x.sprint_meter < 0.1 {
                    self.exhausted = true;
                }
                emit(Write::Bool("Sprinting", false));
            }
            self.sprint_multiplier = if self.sprinting {
                lerp(self.sprint_multiplier, 2.25, x.dt)
            } else {
                lerp(self.sprint_multiplier, 1., 10. * x.dt)
            };
            self.sidling = vertical < 0.2 && vertical > -0.2 && !x.special;
            emit(Write::Bool("Sideways", self.sidling));
            if !x.vehicle {
                if x.entering {
                    emit(Write::Float("animationSpeed", 1.));
                } else {
                    self.moving_forward = !(vertical < 0.5 && horizontal < 0.5);
                    let slope = (x.slope_modifier + 1.).clamp(0.7, 1.4);
                    emit(Write::Float(
                        "animationSpeed",
                        if self.moving_forward { slope } else { -slope },
                    ));
                }
            }
        } else {
            if x.entering {
                emit(Write::Float("animationSpeed", 1.));
            } else if x.ladder {
                emit(Write::Float("animationSpeed", 0.));
            }
            if !x.free_camera && sqr(horizontal, vertical) >= 0.19 && !ordinary_special {
                self.walking = true;
                emit(Write::Bool("Walking", true));
            }
        }
        let emote_stopped = self.performing_emote && !self.allows_emote(x);
        if emote_stopped {
            self.performing_emote = false;
            self.emote_age = 0.;
        }
        self.emote_age += x.dt;
        emit(Write::Bool("hinderedMovement", x.hindered > 0));
        LocomotionOutput {
            move_input: [horizontal, vertical],
            player_move_input_event: move_event,
            emote_stopped,
        }
    }

    /// Original late section of the same managed Update, not MonoBehaviour LateUpdate.
    /// Pass flags WHEN that section is evaluated, not a predicted clip or a stale pose.
    pub fn layers(&mut self, x: LayerInput, mut emit: impl FnMut(Write<'static>)) {
        self.special_weight = if x.special {
            lerp(self.special_weight, 1., x.dt * 20.)
        } else if x.quick_special {
            1.
        } else {
            lerp(self.special_weight, 0., x.dt * 12.)
        };
        let pull_on_wall = self.upper_body_emote_remaining > 0.
            || (!x.two_handed && !x.disable_hands_on_wall && x.hands_wall_ray);
        if pull_on_wall {
            self.upper_body_emote_remaining -= x.dt;
        }
        self.hands_on_wall_weight = lerp(
            self.hands_on_wall_weight,
            if pull_on_wall { 1. } else { 0. },
            15. * x.dt,
        );
        emit(Write::Layer("UpperBodyEmotes", self.hands_on_wall_weight));
        self.emote_weight = lerp(
            self.emote_weight,
            if self.performing_emote { 1. } else { 0. },
            10. * x.dt,
        );
        emit(Write::Layer("EmotesNoArms", self.emote_weight));
        let animate_hold = x.holding || x.grabbing || x.shocking;
        self.upper_body_weight = lerp(
            self.upper_body_weight,
            if animate_hold { 1. } else { 0. },
            25. * x.dt,
        );
        emit(Write::Layer(
            "HoldingItemsRightHand",
            self.upper_body_weight,
        ));
        let both = if animate_hold && !x.two_handed_animation && !x.shocking {
            (self.upper_body_weight - 1.).abs()
        } else {
            self.upper_body_weight
        };
        emit(Write::Layer("HoldingItemsBothHands", both));
        emit(Write::Layer("SpecialAnimations", self.special_weight));
        self.tired = lerp(self.tired, if self.exhausted { 1. } else { 0. }, 10. * x.dt);
        emit(Write::Float("tiredAmount", self.tired));
    }

    pub fn ladder(&mut self, x: LadderEvent, mut emit: impl FnMut(Write<'static>)) {
        match x {
            LadderEvent::Started => {
                self.crouching = false;
                emit(Write::Bool("crouching", false));
                emit(Write::Trigger("EnterLadder"));
            }
            LadderEvent::SnapCompleted => emit(Write::Bool("ClimbingLadder", true)),
            LadderEvent::ExitStarted | LadderEvent::Cancelled => {
                emit(Write::Bool("ClimbingLadder", false))
            }
            LadderEvent::ExitCompleted => {}
        }
    }
}

/// Actual source coroutine/guard boundary, not a rendered pose. On normal
/// completion BeginExit already cleared ClimbingLadder, so no repeat on ExitCompleted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LadderEvent {
    Started,
    SnapCompleted,
    ExitStarted,
    Cancelled,
    ExitCompleted,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ItemAnimation<'a> {
    /// itemProperties.grabAnim. Blank for source normal and Pro-flashlight.
    pub grab: &'a str,
    pub pocket: &'a str,
    pub two_handed_animation: bool,
}
fn grab<'a>(item: ItemAnimation<'a>, value: bool, emit: &mut impl FnMut(Write<'a>)) {
    emit(Write::Bool("Grab", value));
    if !item.grab.is_empty() {
        emit(Write::Bool(item.grab, value));
    }
}

/// Accepted real BeginGrabObject only, after game guard/blocking checks.
pub fn item_begin<'a>(item: ItemAnimation<'a>, mut emit: impl FnMut(Write<'a>)) {
    emit(Write::Bool("GrabInvalidated", false));
    emit(Write::Bool("GrabValidated", false));
    emit(Write::Bool("cancelHolding", false));
    emit(Write::Reset("Throw"));
    grab(item, true, &mut emit);
}
/// Call when the source wait/validation callback fires; not on initial ray contact.
pub fn item_grab_validated(mut emit: impl FnMut(Write<'static>)) {
    emit(Write::Bool("GrabValidated", true));
}
pub fn item_grab_invalidated<'a>(
    item: ItemAnimation<'a>,
    still_holding: bool,
    mut emit: impl FnMut(Write<'a>),
) {
    grab(item, false, &mut emit);
    if still_holding {
        emit(Write::Bool("Grab", true));
    }
    emit(Write::Bool("GrabInvalidated", true));
}
/// Stock local accepted Utility/SwitchItem; source prior item can be None.
pub fn item_slot_switch<'a>(
    prior: Option<ItemAnimation<'a>>,
    next: Option<ItemAnimation<'a>>,
    mut emit: impl FnMut(Write<'a>),
) {
    emit(Write::Bool("GrabValidated", false));
    item_equip_slot(prior, next, emit);
}
/// Exact accepted original SwitchToItemSlot. Used by the successful GrabObjectClientRpc
/// as well as manual slot changes, with no synthetic reset on pickup confirmation.
pub fn item_equip_slot<'a>(
    prior: Option<ItemAnimation<'a>>,
    next: Option<ItemAnimation<'a>>,
    mut emit: impl FnMut(Write<'a>),
) {
    if let Some(item) = prior {
        grab(item, false, &mut emit);
        if let Some(to) = next.filter(|to| !to.pocket.is_empty()) {
            emit(Write::Trigger(to.pocket));
        }
    }
    if let Some(to) = next {
        grab(to, true, &mut emit);
        if let Some(item) = prior {
            if item.two_handed_animation || to.two_handed_animation {
                emit(Write::Reset("SwitchHoldAnimationTwoHanded"));
                emit(Write::Trigger("SwitchHoldAnimationTwoHanded"));
            }
            emit(Write::Reset("SwitchHoldAnimation"));
            emit(Write::Trigger("SwitchHoldAnimation"));
        }
        emit(Write::Bool("GrabValidated", true));
        emit(Write::Bool("cancelHolding", false));
    } else {
        emit(Write::Bool("cancelHolding", true));
    }
}

pub mod graph;
pub mod markers;

pub mod playback;

pub mod movement_edges;

pub mod crawler;
