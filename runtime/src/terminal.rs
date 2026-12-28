use crate::clamp_i32;

/// This is transaction processing for an already-parsed original TerminalNode.
/// It deliberately does not pretend to implement the terminal's serialized word graph.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purchase {
    Item {
        id: i32,
        credits_worth: i32,
        sale_percent: i32,
    },
    StarterBundle {
        cost_per_bundle: i32,
    },
    Vehicle {
        id: i32,
        sticker_price: i32,
        sale_percent: i32,
    },
    Route {
        level: i32,
        cost: i32,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Node {
    pub kind: Purchase,
    /// This node prompts for confirmation, therefore does not deduct credits.
    pub is_confirmation: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShipState {
    pub in_orbit: bool,
    pub travelling: bool,
    pub current_level: i32,
    pub challenge: bool,
    pub existing_vehicle: bool,
    pub delivering_vehicle: bool,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Terminal {
    pub credits: i32,
    pub queued_items: Vec<i32>,
    pub queued_vehicle: Option<i32>,
    pub warranty_ticket: bool,
    pub credits_cooldown: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Confirm { cost: i32 },
    ItemsQueued { count: i32 },
    VehicleQueued { id: i32 },
    RequestTravel { level: i32, credits: i32 },
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reject {
    InvalidAmount,
    CannotRouteNow,
    Cooldown,
    TooExpensive,
    DropshipCapacity,
    ItemsBlockVehicle,
    VehicleBlocksItems,
    VehicleAlreadyPresent,
    Challenge,
    CurrentLevel,
}
pub fn discounted_price(worth: i32, percent: i32, amount: i32) -> i32 {
    (worth as f32 * (percent as f32 / 100.0) * amount as f32) as i32
}
impl Terminal {
    pub fn transact(
        &mut self,
        ship: ShipState,
        node: Node,
        parsed_amount: i32,
    ) -> Result<Action, Reject> {
        use Purchase::*;
        let amount = match node.kind {
            Route { .. } => {
                if !ship.in_orbit || ship.travelling {
                    return Err(Reject::CannotRouteNow);
                }
                1
            }
            _ => parsed_amount,
        };
        if self.credits_cooldown {
            return Err(Reject::Cooldown);
        }
        // Direct-runtime boundary: unlike the trusted terminal graph, external callers can
        // supply a negative parsed count. Zero is accepted by the original parser and queues no items.
        if amount < 0 {
            return Err(Reject::InvalidAmount);
        }

        let (cost, slots, discounted_by_warranty) = match node.kind {
            Item {
                credits_worth,
                sale_percent,
                ..
            } => (
                discounted_price(credits_worth, sale_percent, amount),
                amount,
                false,
            ),
            StarterBundle { cost_per_bundle } => (
                cost_per_bundle.wrapping_mul(amount),
                amount.saturating_mul(9),
                false,
            ),
            Vehicle {
                sticker_price,
                sale_percent,
                ..
            } => (
                discounted_price(sticker_price, sale_percent, 1),
                0,
                self.warranty_ticket,
            ),
            Route { cost, .. } => (cost, 0, false),
        };
        if self.credits < cost && !discounted_by_warranty {
            return Err(Reject::TooExpensive);
        }
        if amount > 12 || self.queued_items.len().saturating_add(slots as usize) > 12 {
            return Err(Reject::DropshipCapacity);
        }
        match node.kind {
            Vehicle { .. } => {
                if !self.queued_items.is_empty() {
                    return Err(Reject::ItemsBlockVehicle);
                }
                if self.queued_vehicle.is_some() || ship.existing_vehicle || ship.delivering_vehicle
                {
                    return Err(Reject::VehicleAlreadyPresent);
                }
            }
            Item { .. } | StarterBundle { .. } => {
                if self.queued_vehicle.is_some() {
                    return Err(Reject::VehicleBlocksItems);
                }
            }
            Route { level, .. } => {
                if ship.challenge {
                    return Err(Reject::Challenge);
                }
                if ship.current_level == level {
                    return Err(Reject::CurrentLevel);
                }
            }
        }
        if node.is_confirmation {
            return Ok(Action::Confirm { cost });
        }
        if !discounted_by_warranty {
            self.credits = clamp_i32(self.credits.wrapping_sub(cost), 0, 10_000_000);
        }
        Ok(match node.kind {
            Item { id, .. } => {
                self.queued_items
                    .extend(std::iter::repeat_n(id, amount as usize));
                Action::ItemsQueued { count: slots }
            }
            StarterBundle { .. } => {
                for _ in 0..amount {
                    self.queued_items.extend([5, 1, 1, 1, 1, 6, 6, 6, 6]);
                }
                Action::ItemsQueued { count: slots }
            }
            Vehicle { id, .. } => {
                self.queued_vehicle = Some(id);
                Action::VehicleQueued { id }
            }
            Route { level, .. } => {
                self.credits_cooldown = true;
                Action::RequestTravel {
                    level,
                    credits: self.credits,
                }
            }
        })
    }
}
