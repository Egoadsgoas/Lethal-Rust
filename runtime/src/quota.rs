use crate::{clamp_f32, clamp_i32};

/// Fields serialized by Unity. No assumed asset defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub hour_length: f32,
    pub hours_per_day: i32,
    pub global_speed: f32,
    pub starting_quota: i32,
    pub starting_credits: i32,
    pub initial_days: i32,
    pub steepness: f32,
    pub base_increase: f32,
    pub randomizer_multiplier: f32,
}
impl Settings {
    pub fn day_length(self) -> f32 {
        self.hour_length * self.hours_per_day as f32
    }
}

/// Corresponds to SelectableLevel's timing fields. It is not a map identifier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Planet {
    pub has_time: bool,
    pub offset: f32,
    pub speed: f32,
}
impl Planet {
    pub fn time(self, global_time: f32, day_length: f32) -> f32 {
        (global_time + self.offset) * self.speed % (day_length + 1.0)
    }
}

/// Underlying discriminants match the checked managed build's GetDayPhase results.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum Phase {
    Dawn = 0,
    Noon = 1,
    Sundown = 2,
    Midnight = 3,
}
impl Phase {
    pub fn from_normalized(time: f32) -> Self {
        if time >= 0.9 {
            Self::Midnight
        } else if time >= 0.63 {
            Self::Sundown
        } else if time >= 0.33 {
            Self::Noon
        } else {
            Self::Dawn
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quota {
    pub fulfilled_count: i32,
    pub target: i32,
    pub sold: i32,
    pub credits: i32,
    pub time_left: f32,
    pub days_left: i32,
    pub hours_left: i32,
    pub buying_rate: f32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CounterItem {
    pub id: i32,
    pub is_scrap: bool,
    pub scrap_value: i32,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoundGate {
    Challenge,
    ActiveContract,
    FireCrew,
    Rollover { overtime: i32 },
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QuotaBroadcast {
    pub target: i32,
    pub overtime: i32,
    pub fulfilled_count: i32,
}

impl Quota {
    pub fn new(settings: Settings) -> Self {
        let mut state = Self {
            fulfilled_count: 0,
            target: settings.starting_quota,
            sold: 0,
            credits: settings.starting_credits,
            time_left: (settings.day_length() * settings.initial_days as f32) as i32 as f32,
            days_left: 0,
            hours_left: 0,
            buying_rate: 0.0,
        };
        state.refresh_buying_rate(settings);
        state.refresh_deadline(settings);
        state
    }

    pub fn refresh_deadline(&mut self, settings: Settings) {
        self.days_left = (self.time_left / settings.day_length()).floor() as i32;
        self.hours_left = (self.time_left / settings.hour_length) as i32
            - self.days_left * settings.hours_per_day;
    }

    /// Buying rate is refreshed on the game's day-change boundary, not every frame.
    pub fn refresh_buying_rate(&mut self, settings: Settings) {
        self.days_left = (self.time_left / settings.day_length()).floor() as i32;
        self.buying_rate = if self.days_left == 0 {
            1.0
        } else {
            (1.0_f32 - 0.3) / settings.initial_days as f32
                * settings.initial_days.wrapping_sub(self.days_left) as f32
                + 0.3
        };
    }

    pub fn counter_sale(&mut self, items: &[CounterItem]) -> i32 {
        let raw = items
            .iter()
            .filter(|item| item.is_scrap || item.id == 14)
            .fold(0_i32, |sum, item| sum.wrapping_add(item.scrap_value));
        let profit = (raw as f32 * self.buying_rate) as i32;
        self.credits = self.credits.wrapping_add(profit);
        self.sold = self.sold.wrapping_add(profit);
        profit
    }

    /// This step represents the host check after all players revive.
    /// Curve evaluation is explicitly injected; no guessed Unity RNG, weighted/wrap interpolation
    /// or application-layer furniture/advert RPC is hidden behind this operation.
    pub fn after_revive(
        &mut self,
        settings: Settings,
        is_challenge: bool,
        luck: f32,
        native_random: f32,
        evaluate_curve: impl FnOnce(f32) -> f32,
    ) -> RoundGate {
        if is_challenge {
            return RoundGate::Challenge;
        }
        if self.target.wrapping_sub(self.sold) > 0 {
            return if self.time_left <= 0.0 {
                RoundGate::FireCrew
            } else {
                RoundGate::ActiveContract
            };
        }
        let overtime = self.rollover(settings, luck, native_random, evaluate_curve);
        RoundGate::Rollover { overtime }
    }

    pub fn rollover(
        &mut self,
        settings: Settings,
        luck: f32,
        native_random: f32,
        evaluate_curve: impl FnOnce(f32) -> f32,
    ) -> i32 {
        let response = self.rollover_host(settings, luck, native_random, evaluate_curve);
        self.apply_quota_broadcast(settings, response);
        response.overtime
    }

    /// Take the host's provisional step without assuming a client-applied update.
    pub fn rollover_host(
        &mut self,
        settings: Settings,
        luck: f32,
        native_random: f32,
        evaluate_curve: impl FnOnce(f32) -> f32,
    ) -> QuotaBroadcast {
        self.fulfilled_count = self.fulfilled_count.wrapping_add(1);
        let surplus = self.sold.wrapping_sub(self.target);
        let count = self.fulfilled_count as f32;
        let growth = clamp_f32(1.0 + count * (count / settings.steepness), 0.0, 10000.0);
        let draw = clamp_f32(native_random + luck * 1.5, 0.0, 1.0);
        let added = settings.base_increase
            * growth
            * (evaluate_curve(draw) * settings.randomizer_multiplier + 1.0);
        self.target = clamp_f32(self.target as f32 + added, 0.0, 1.0e9) as i32;
        self.sold = 0;
        // The build uses a constant 4 here, not the serialized initial-days value.
        self.time_left = settings.day_length() * 4.0;
        // Use the cached pre-rollover day count, as the original does.
        let overtime = (surplus / 5).wrapping_add(15_i32.wrapping_mul(self.days_left));
        QuotaBroadcast {
            target: self.target,
            overtime,
            fulfilled_count: self.fulfilled_count,
        }
    }

    /// Applies a confirmed session update, not a second local award.
    pub fn apply_quota_broadcast(&mut self, settings: Settings, response: QuotaBroadcast) {
        self.sold = 0;
        self.target = response.target;
        self.fulfilled_count = response.fulfilled_count;
        self.time_left = settings.day_length() * settings.initial_days as f32;
        self.buying_rate = 0.3;
        self.credits = clamp_i32(
            self.credits.wrapping_add(response.overtime),
            self.credits,
            100_000_000,
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub global: f32,
    pub end_global: f32,
    pub local: f32,
    pub local_hour: i32,
    pub normalized: f32,
    pub departure_threshold: f32,
    pub warned: bool,
    pub auto_departed: bool,
}
impl Default for Clock {
    fn default() -> Self {
        Self {
            global: 100.0,
            end_global: 0.0,
            local: 0.0,
            local_hour: 0,
            normalized: 0.0,
            departure_threshold: 0.998,
            warned: false,
            auto_departed: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub phase: Phase,
    pub hour_changed: bool,
    pub leaving_warning: bool,
    pub request_auto_departure: bool,
}
impl Clock {
    pub fn start_day(&mut self, settings: Settings, planet: Planet) {
        self.warned = false;
        self.auto_departed = false;
        // Set at first timed frame, overrides the Component's serialized value.
        self.departure_threshold = 0.998;
        self.local = planet.time(self.global, settings.day_length());
        self.local_hour = (self.local / settings.hour_length) as i32;
        self.normalized = self.local / settings.day_length();
        self.end_global = self.global + (settings.day_length() - self.local) / planet.speed;
    }

    /// Call only where the original's currentDayTimeStarted is true.
    /// The caller controls the landing/round lifecycle, ship flags and vote changes.
    pub fn tick(
        &mut self,
        settings: Settings,
        planet: Planet,
        quota: &mut Quota,
        dt: f32,
        is_server: bool,
        ship_leaving: bool,
    ) -> Tick {
        let before = self.global;
        self.global = clamp_f32(
            self.global + dt * settings.global_speed,
            0.0,
            self.end_global,
        );
        quota.time_left -= self.global - before;
        self.local = planet.time(self.global, settings.day_length());
        let prev_hour = self.local_hour;
        self.local_hour = (self.local / settings.hour_length) as i32;
        self.normalized = self.local / settings.day_length();
        let phase = Phase::from_normalized(self.normalized);
        let (mut leaving_warning, mut request_auto_departure) = (false, false);
        if planet.has_time && !ship_leaving {
            if !self.warned && self.normalized > 0.9 {
                self.warned = true;
                leaving_warning = true;
            }
            if is_server && !self.auto_departed && self.normalized >= self.departure_threshold {
                self.auto_departed = true;
                request_auto_departure = true;
            }
        }
        Tick {
            phase,
            hour_changed: self.local_hour != prev_hour,
            leaving_warning,
            request_auto_departure,
        }
    }

    /// StartOfRound.PassTimeToNextDay, excluding calls into weather, map and terminal UI.
    pub fn finish_day(
        &mut self,
        settings: Settings,
        planet: Planet,
        quota: &mut Quota,
        is_challenge: bool,
    ) {
        if is_challenge {
            self.global = 100.0;
            return;
        }
        if planet.has_time || quota.days_left <= 0 {
            quota.time_left -= self.end_global - self.global;
            quota.refresh_buying_rate(settings);
        }
        self.global = 100.0;
        quota.refresh_deadline(settings);
    }
}
