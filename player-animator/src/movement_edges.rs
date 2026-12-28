//! Original Animator consequences at movement/interaction boundaries.
//! These are not a second jump, collision, or crouch-speed simulator.
use crate::{State, Write};

#[derive(Clone, Copy, Debug, Default)]
pub struct CrouchInput {
    pub performed: bool,
    pub locally_authorized: bool,
    pub menu: bool,
    pub special: bool,
    pub grounded: bool,
    pub typing: bool,
    pub jumping: bool,
    pub sources_causing_sinking: i32,
    pub sinking_value: f32,
    /// Source 1.1m camera→up collision with original room mask.
    pub ceiling_blocks: bool,
}
impl State {
    /// Stock Crouch_performed invokes Crouch(!state) after the owner/capsule
    /// gates; returns whether the player and animation actually changed.
    pub fn crouch_performed(
        &mut self,
        x: CrouchInput,
        mut emit: impl FnMut(Write<'static>),
    ) -> bool {
        if !x.performed
            || !x.locally_authorized
            || x.menu
            || x.special
            || !x.grounded
            || x.typing
            || x.jumping
            || self.sprinting
        {
            return false;
        }
        let crouch = !self.crouching;
        if crouch {
            if x.sources_causing_sinking > 0 && x.sinking_value > 0.6 {
                return false;
            }
            self.crouching = true;
            emit(Write::Trigger("startCrouching"));
            emit(Write::Bool("crouching", true));
        } else {
            if x.ceiling_blocks {
                return false;
            }
            self.crouching = false;
            emit(Write::Bool("crouching", false));
        }
        true
    }
    /// Post-Move branch of original Update (after the original force integration).
    /// Caller owns authority and simulated capsule and provides stock flags.
    /// No claim that a Rapier frame is the same PhysX contact frame.
    pub fn after_character_move(
        &mut self,
        x: PostMove,
        mut emit: impl FnMut(Write<'static>),
    ) -> FallObservation {
        let mut edge = FallObservation {
            falling_without_jump: x.falling_without_jump,
            ..Default::default()
        };
        if x.special && !x.shocking {
            return edge;
        }
        if !x.grounded {
            if !x.jumping && !x.falling_from_jump {
                if !x.falling_without_jump {
                    edge.falling_without_jump = true;
                    edge.entered_air_without_jump = true;
                } else if x.fall_value < -20. {
                    self.crouching = false;
                    emit(Write::Bool("crouching", false));
                    emit(Write::Bool("FallNoJump", true));
                }
            }
        } else {
            if !x.jumping && x.falling_without_jump {
                edge.falling_without_jump = false;
                edge.ordinary_landing = true;
                if !self.crouching && x.fall_value < -9. {
                    emit(Write::Trigger("ShortFallLanding"));
                }
            }
            emit(Write::Bool("FallNoJump", false));
        }
        edge
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PostMove {
    pub grounded: bool,
    pub jumping: bool,
    pub falling_from_jump: bool,
    pub falling_without_jump: bool,
    pub special: bool,
    pub shocking: bool,
    /// fallValue after source gravity and before the authored ground reset.
    pub fall_value: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FallObservation {
    pub falling_without_jump: bool,
    pub entered_air_without_jump: bool,
    pub ordinary_landing: bool,
}

/// Source PlayerJump coroutine's two Animator calls. The leading 0.15s before
/// the velocity impulse, extra 0.1s, and WaitUntil(grounded) belong to original
/// gameplay timing, not a clip-duration approximation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JumpAnimationEvent {
    AcceptedCoroutineStart,
    CoroutineObservedLanding,
}
pub fn jump_animation(event: JumpAnimationEvent, mut emit: impl FnMut(Write<'static>)) {
    emit(Write::Bool(
        "Jumping",
        event == JumpAnimationEvent::AcceptedCoroutineStart,
    ));
}
