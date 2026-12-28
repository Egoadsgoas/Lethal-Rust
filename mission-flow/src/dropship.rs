//! ItemDropship state and requests. The order holder receives only already-paid catalogue entries;
//! no charge/refund API exists here. Physics prefabs, sounds and transport are external.

pub struct Orders<'a> {
    pub items: &'a mut Vec<i32>,
    pub vehicle: &'a mut Option<i32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launch {
    Items,
    Vehicle(i32),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    pub radius: f32,
    pub loudness: f32,
    pub repeat: i32,
    pub inside_closed_ship: bool,
    pub id: i32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TickEvents {
    pub launch: Option<Launch>,
    pub untether_vehicle: bool,
    pub finish_vehicle: bool,
    pub leave_notice: bool,
    pub noise: Option<Noise>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalEffects {
    pub animator_landing: Option<bool>,
    pub animator_doors_open: Option<bool>,
    pub trigger_interactable: Option<bool>,
    pub reset_terminal_items_count: bool,
    pub animator_vehicle_landing_trigger: bool,
    pub clear_terminal_vehicle_flag: bool,
    pub notify_unclaimed: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dropship {
    pub delivering_order: bool,
    pub landed: bool,
    pub doors_opened: bool,
    pub timer: f32,
    pub first_order: bool,
    pub payload: Vec<i32>,
    pub noise_interval: f32,
    pub noise_count: i32,
    pub delivering_vehicle: bool,
    pub untethered_vehicle: bool,
}
impl Dropship {
    /// Actual asset state will override these managed-constructor/runtime initial flags.
    pub fn new() -> Self {
        Self {
            first_order: true,
            ..Self::default()
        }
    }

    /// The crew ship's landed state advances the order timer; the dropship's own landed state
    /// begins the separate collection timeout. Leaving, animation completion and client-side
    /// acknowledgements are applied by the caller in the actual event sequence.
    pub fn update(
        &mut self,
        is_server: bool,
        crew_ship_landed: bool,
        dt: f32,
        orders: Orders<'_>,
    ) -> TickEvents {
        self.update_with_policy(is_server, crew_ship_landed, dt, orders, false)
    }
    /// A paid item order dispatches on the first eligible landed simulation step.
    /// The physical flight owns the arrival time. Vehicles and replays retain
    /// their separate dispatch thresholds.
    pub fn update_fast_items(
        &mut self, is_server: bool, crew_ship_landed: bool, dt: f32, orders: Orders<'_>,
    ) -> TickEvents {
        self.update_with_policy(is_server, crew_ship_landed, dt, orders, true)
    }
    fn update_with_policy(
        &mut self, is_server: bool, crew_ship_landed: bool, dt: f32, orders: Orders<'_>,
        fast_items: bool,
    ) -> TickEvents {
        let mut events = TickEvents::default();
        if !is_server {
            return events;
        }
        if !self.delivering_order {
            if orders.items.is_empty() && orders.vehicle.is_none() {
                return events;
            }
            let quick = fast_items && orders.vehicle.is_none();
            if quick {
                if !crew_ship_landed || !dt.is_finite() || dt <= 0.0 {
                    return events;
                }
            } else {
                if crew_ship_landed {
                    self.timer += dt;
                }
                if self.first_order {
                    self.first_order = false;
                    self.timer = 20.0;
                }
            }
            if quick || self.timer > 40.0 {
                self.timer = 0.0;
                self.delivering_order = true;
                if let Some(vehicle) = orders.vehicle.take() {
                    self.untethered_vehicle = false;
                    self.delivering_vehicle = true;
                    events.launch = Some(Launch::Vehicle(vehicle));
                } else {
                    self.payload = std::mem::take(orders.items);
                    self.first_order = false;
                    events.launch = Some(Launch::Items);
                }
            }
            return events;
        }
        if self.delivering_vehicle {
            self.timer += dt;
            if self.timer > 6.0 {
                if self.untethered_vehicle {
                    self.finish_vehicle_delivery();
                    events.finish_vehicle = true;
                } else {
                    self.untether_vehicle();
                    events.untether_vehicle = true;
                }
            }
        }
        if self.landed {
            self.timer += dt;
            // Fast dispatch removes the lead time that walkers used to have.
            let unclaimed = fast_items && !self.delivering_vehicle
                && !self.doors_opened && !self.payload.is_empty();
            let limit = if unclaimed { 60.0 } else { 30.0 };
            if self.timer > limit {
                self.noise_count = 0;
                self.landed = false;
                events.leave_notice = true;
            }
            if self.noise_interval <= 0.0 {
                self.noise_interval = 1.0;
                self.noise_count = self.noise_count.wrapping_add(1);
                events.noise = Some(Noise {
                    radius: 60.0,
                    loudness: 1.3,
                    repeat: self.noise_count,
                    inside_closed_ship: false,
                    id: 94,
                });
            } else {
                self.noise_interval -= dt;
            }
        }
        events
    }

    pub fn apply_item_landing_notice(&self) -> LocalEffects {
        LocalEffects {
            animator_landing: Some(true),
            trigger_interactable: Some(true),
            reset_terminal_items_count: true,
            ..LocalEffects::default()
        }
    }
    pub fn apply_vehicle_landing_notice(&mut self, vehicle: &mut Option<i32>) -> LocalEffects {
        *vehicle = None;
        self.delivering_vehicle = true;
        LocalEffects {
            animator_vehicle_landing_trigger: true,
            trigger_interactable: Some(false),
            clear_terminal_vehicle_flag: true,
            ..LocalEffects::default()
        }
    }
    pub fn landed_in_animation(&mut self) {
        self.landed = true;
    }
    pub fn untether_vehicle(&mut self) {
        self.timer = 0.0;
        self.untethered_vehicle = true;
    }
    pub fn finish_vehicle_delivery(&mut self) {
        self.timer = 0.0;
        self.delivering_order = false;
        self.delivering_vehicle = false;
    }
    pub fn try_open(&mut self, is_server: bool) -> OpenCommand {
        if self.doors_opened {
            return OpenCommand::None;
        }
        if is_server {
            if let Some(items) = self.open_on_server() {
                OpenCommand::SendOpened(items)
            } else {
                OpenCommand::None
            }
        } else {
            OpenCommand::RequestHost
        }
    }
    /// Server open releases the pending order once into four repeating source position slots.
    /// The client animation/notified flag is distinct and applied by `apply_open_notice`.
    pub fn open_on_server(&mut self) -> Option<Vec<SpawnItem>> {
        if !self.landed || self.doors_opened {
            return None;
        }
        Some(
            self.payload
                .drain(..)
                .enumerate()
                .map(|(index, catalogue_index)| SpawnItem {
                    catalogue_index,
                    spawn_slot: (index % 4) as u8,
                })
                .collect(),
        )
    }
    pub fn apply_open_notice(&mut self) -> LocalEffects {
        self.doors_opened = true;
        LocalEffects {
            animator_doors_open: Some(true),
            trigger_interactable: Some(false),
            ..LocalEffects::default()
        }
    }
    /// Called only on the explicit original leave notice. Terminal's newly queued purchases
    /// remain in the ordered-items vector; its separate visible count is reset.
    pub fn apply_leave_notice(&mut self) -> LocalEffects {
        self.doors_opened = false;
        self.landed = false;
        self.delivering_order = false;
        let notify_unclaimed = !self.payload.is_empty();
        self.payload.clear();
        LocalEffects {
            animator_doors_open: Some(false),
            animator_landing: Some(false),
            reset_terminal_items_count: true,
            notify_unclaimed,
            ..LocalEffects::default()
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnItem {
    pub catalogue_index: i32,
    pub spawn_slot: u8,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenCommand {
    None,
    RequestHost,
    SendOpened(Vec<SpawnItem>),
}

#[cfg(test)]
mod fast_item_tests {
    use super::*;
    #[test]
    fn fast_item_dispatch_is_landed_only_and_no_duplicate() {
        let mut s = Dropship::new();
        let mut items = vec![1,1];
        let mut vehicle = None;
        for _ in 0..120 {
            assert!(s.update_fast_items(true,false,1./60.,Orders{items:&mut items,vehicle:&mut vehicle}).launch.is_none());
        }
        assert_eq!(items, vec![1,1]);
        let mut launches = 0;
        let mut at = 0;
        for frame in 1..=120 {
            if s.update_fast_items(true,true,1./60.,Orders{items:&mut items,vehicle:&mut vehicle}).launch.is_some(){launches+=1;at=frame;}
        }
        assert_eq!(launches,1);
        assert_eq!(at, 1);
        assert_eq!(s.payload,vec![1,1]);
        assert!(items.is_empty());
        assert!(!s.landed);
        assert!(s.open_on_server().is_none());
    }

    #[test]
    fn subsequent_order_waits_for_existing_payload_but_has_no_extra_cooldown() {
        let mut s = Dropship::new();
        let mut items = vec![1, 1];
        let mut vehicle = None;
        let mut tick = |ship: &mut Dropship, queue: &mut Vec<i32>, server, dt| {
            ship.update_fast_items(server, true, dt, Orders { items: queue, vehicle: &mut vehicle })
        };
        assert_eq!(tick(&mut s, &mut items, false, 0.1).launch, None);
        assert_eq!(tick(&mut s, &mut items, true, 0.).launch, None);
        assert_eq!(tick(&mut s, &mut items, true, 0.1).launch, Some(Launch::Items));
        s.landed_in_animation();
        items.push(1);
        assert_eq!(tick(&mut s, &mut items, true, 0.1).launch, None);
        assert_eq!(s.open_on_server().unwrap().len(), 2);
        s.apply_open_notice();
        assert!(s.open_on_server().is_none());
        assert_eq!(items, vec![1]);
        assert!(tick(&mut s, &mut items, true, 30.).leave_notice);
        assert!(!s.apply_leave_notice().notify_unclaimed);
        assert_eq!(tick(&mut s, &mut items, true, 1. / 60.).launch, Some(Launch::Items));
        assert_eq!(s.payload, vec![1]);
        assert!(items.is_empty());
        assert_eq!(s.timer, 0.);
        assert!(!s.landed);
    }

    #[test]
    fn fast_items_do_not_accelerate_vehicle_dispatch() {
        let mut s = Dropship::new();
        let mut items = vec![1];
        let mut vehicle = Some(7);
        for dt in [0.1, 20.] {
            assert_eq!(s.update_fast_items(true, true, dt, Orders {
                items: &mut items, vehicle: &mut vehicle,
            }).launch, None);
        }
        assert_eq!(s.update_fast_items(true, true, 0.1, Orders {
            items: &mut items, vehicle: &mut vehicle,
        }).launch, Some(Launch::Vehicle(7)));
        assert_eq!(items, vec![1]);
    }
    #[test]
    fn fast_unclaimed_order_survives_walk_but_still_expires() {
        let mut ship = Dropship::new();
        let mut items = vec![1, 1];
        let mut vehicle = None;
        let mut advance = |s: &mut Dropship, dt| s.update_fast_items(true, true, dt,
            Orders { items: &mut items, vehicle: &mut vehicle });
        assert_eq!(advance(&mut ship, 0.1).launch, Some(Launch::Items));
        ship.landed_in_animation();
        assert!(!advance(&mut ship, 34.0).leave_notice);
        assert_eq!(ship.payload, vec![1, 1]);
        assert!(advance(&mut ship, 26.1).leave_notice);
    }
}
