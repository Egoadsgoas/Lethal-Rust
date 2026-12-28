fn clamp_unit(v: f32) -> f32 {
    if v < 0.0 {
        0.0
    } else if v > 1.0 {
        1.0
    } else {
        v
    }
}

/// Externally shown state follows the original client's local player or spectated player.
/// Engine uses None for a missing GameNetworkManager/local PlayerControllerB.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Observer {
    pub player_dead: bool,
    pub player_in_elevator: bool,
    pub spectated_player_in_elevator: Option<bool>,
}
impl Observer {
    pub fn sees_hydraulics(self) -> bool {
        if self.player_dead {
            self.spectated_player_in_elevator.unwrap_or(true)
        } else {
            self.player_in_elevator
        }
    }
}

/// Door animation's visual flag and the authoritative gameplay flag are not the same.
/// SetDoorOpen/SetDoorClosed or another original owner update is applied separately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShipDoorState {
    pub landed: bool,
    pub logically_closed: bool,
}
impl ShipDoorState {
    /// StartOfRound.SetShipDoorsClosed updates the flag and requests safe-state refresh.
    /// Engine/AI visibility is the caller's responsibility.
    pub fn set_closed(&mut self, closed: bool) -> RefreshPlayerSafeState {
        self.logically_closed = closed;
        RefreshPlayerSafeState
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefreshPlayerSafeState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DoorEvents {
    pub display_active: Option<bool>,
    pub meter_percent: Option<i32>,
    pub animator_closed: Option<bool>,
    /// The original Update calls the overheat ServerRpc even if animator buttons are disabled.
    /// The port returns a request, never sends game network messages.
    pub request_overheat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    pub buttons_enabled: bool,
    pub power: f32,
    pub power_duration: f32,
    pub overheated: bool,
    pub trigger_interactable: bool,
    pub hydraulics_displayed: bool,
    pub previous_meter: i32,
}
impl Door {
    pub fn new(
        door_power: f32,
        power_duration: f32,
        buttons_enabled: bool,
        overheated: bool,
        trigger_interactable: bool,
    ) -> Self {
        Self {
            buttons_enabled,
            power: door_power,
            power_duration,
            overheated,
            trigger_interactable,
            hydraulics_displayed: true,
            previous_meter: 0,
        }
    }

    pub fn set_buttons_enabled(&mut self, enabled: bool) {
        self.buttons_enabled = enabled;
    }

    /// The animator request deliberately does not change the gameplay state.
    pub fn play_door_animation(&self, closed: bool) -> Option<bool> {
        self.buttons_enabled.then_some(closed)
    }
    pub fn update(
        &mut self,
        ship: ShipDoorState,
        observer: Option<Observer>,
        dt: f32,
        is_server: bool,
    ) -> DoorEvents {
        let mut events = DoorEvents::default();
        let Some(observer) = observer else {
            return events;
        };
        let visible = observer.sees_hydraulics();
        if self.hydraulics_displayed != visible {
            self.hydraulics_displayed = visible;
            events.display_active = Some(visible);
        }
        if ship.logically_closed && ship.landed {
            self.overheated = false;
            self.trigger_interactable = true;
            if self.power > 0.0 {
                self.power = clamp_unit(self.power - dt / self.power_duration);
            } else if is_server {
                events.animator_closed = self.play_door_animation(false);
                events.request_overheat = true;
            }
        } else {
            self.power = clamp_unit(self.power + dt / (self.power_duration * 0.22));
            if self.overheated && self.power >= 1.0 {
                self.overheated = false;
                self.trigger_interactable = true;
            }
        }
        // Unity Mathf.RoundToInt(float) delegates to Math.Round(double) using ties to even.
        let percentage = (self.power * 100.0).round_ties_even() as i32;
        if self.previous_meter != percentage {
            self.previous_meter = percentage;
            events.meter_percent = Some(percentage);
        }
        events
    }

    /// Apply the effect only after the external game-equivalent event is delivered to a client.
    /// The Update initiator's server-side animation request does not execute this client branch.
    pub fn apply_overheat_delivery(&mut self, is_server: bool) -> DoorEvents {
        if is_server {
            return DoorEvents::default();
        }
        let animator_closed = self.play_door_animation(false);
        self.overheated = true;
        self.trigger_interactable = false;
        DoorEvents {
            animator_closed,
            ..DoorEvents::default()
        }
    }
}
