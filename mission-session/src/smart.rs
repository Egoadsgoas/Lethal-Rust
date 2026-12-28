//! Keep a cart as a single bounded, speculative terminal replay. No partial
//! orders or prompts are retained if any line, route or payload check fails.
use super::*;
use lre_original_integration::{Session, SmartRow};

fn disable(row: &mut SmartRow, reason: &str) {
    row.available = false;
    row.detail = reason.into();
}

impl MissionSession {
    pub fn smart_pending(&self) -> bool {
        let Some(node) = &self.terminal_node else {
            return false;
        };
        self.terminal_origin().map_or(true, |mut s| {
            s.present_node(node).is_err() || s.terminal_pending()
        })
    }

    pub fn smart_unknown(&self, input: &str) -> bool {
        self.phase == Phase::OrbitTerminal
            && self
                .terminal_trial()
                .is_ok_and(|s| s.terminal_unknown(input))
    }

    fn smart_gate(&self) -> Result<()> {
        self.expect(Phase::OrbitTerminal)?;
        if !self.crew.in_ship_phase
            || self.crew.landed
            || self.crew.travelling
            || self.crew.loading
            || self.crew.leaving
            || self.vehicle.is_some()
        {
            return Err("Terminal requires an idle ship in orbit".into());
        }
        if self.smart_pending() {
            return Err("Finish the terminal prompt first".into());
        }
        if self.orbital_commands.len() + 2 > MAX_TERMINAL_COMMANDS {
            return Err("Terminal history full".into());
        }
        Ok(())
    }

    pub fn smart_items_checked(
        &self,
        can_deliver: impl Fn(&CollectionIntent) -> bool,
    ) -> Vec<SmartRow> {
        let Ok(origin) = self.terminal_origin() else {
            return vec![];
        };
        let mut rows = origin.item_offers();
        let gate = self.smart_gate();
        for row in &mut rows {
            if !row.available {
                continue;
            }
            if !self
                .source
                .collection_intent(row.id, (self.queued.len() % 4) as u8)
                .is_ok_and(|p| can_deliver(&p))
            {
                disable(row, "No physical delivery");
            } else if let Err(reason) = &gate {
                disable(row, reason);
            } else if self.queued.len() >= 12 {
                disable(row, "Delivery queue full");
            } else if row.price > self.credits() {
                disable(row, "Insufficient credits");
            } else {
                let destination = &self.source.destination.planet_name;
                if !row.detail.is_empty() {
                    row.detail.push_str(" / ");
                }
                row.detail.push_str(destination);
            }
        }
        rows
    }

    pub fn smart_moons(&self) -> Vec<SmartRow> {
        let Ok(origin) = self.terminal_origin() else {
            return vec![];
        };
        let mut rows = origin.route_offers();
        let gate = self.smart_gate();
        for row in &mut rows {
            if !row.available {
                continue;
            }
            let delivery = row.id == self.source.destination.route_index;
            let verified = delivery
                || row.id == self.source.company.route_index
                || self
                    .source
                    .march
                    .as_ref()
                    .is_some_and(|(d, _)| d.route_index == row.id)
                || self
                    .source
                    .additional_mesh_destinations()
                    .any(|d| d.route_index == row.id);
            if !verified {
                disable(row, "Route not installed");
            } else if let Err(reason) = &gate {
                disable(row, reason);
            } else if !delivery && !self.queued.is_empty() {
                disable(row, "Paid cargo on board");
            } else if row.price > self.credits() {
                disable(row, "Insufficient credits");
            } else if delivery {
                row.detail = "Delivery available".into();
            }
        }
        rows
    }

    fn smart_trial(&self) -> Result<Session> {
        self.smart_gate()?;
        let trial = self.terminal_trial()?;
        if trial.credits() != self.credits()
            || trial.snapshot()["orderedStoreSlots"] != json!(&self.queued)
        {
            return Err("Terminal balance or cargo changed".into());
        }
        Ok(trial)
    }

    pub fn smart_checkout_checked(
        &mut self,
        lines: &[(i32, u32, i32)],
        can_deliver: impl Fn(&CollectionIntent) -> bool,
    ) -> Result<Value> {
        if lines.is_empty() || lines.len() > 12 {
            return Err("Cart must contain 1 to 12 items".into());
        }
        let mut trial = self.smart_trial()?;
        let rows = self.smart_items_checked(&can_deliver);
        let mut proposed = self.queued.clone();
        let mut balance = self.credits();
        let mut commands = vec![];
        let mut receipt = None;
        for &(slot, quantity, locked) in lines {
            let row = rows
                .iter()
                .find(|row| row.id == slot)
                .ok_or("Unknown store slot")?;
            if locked < 0 || row.price != locked {
                return Err(format!("{} price changed", row.name));
            }
            if !row.available {
                return Err(format!("{} / {}", row.name, row.detail));
            }
            if quantity == 0 || quantity > 12 || proposed.len() + quantity as usize > 12 {
                return Err("Delivery queue limit is 12 items".into());
            }
            let amount = i32::try_from(quantity).map_err(|_| "Invalid quantity")?;
            let cost = locked.checked_mul(amount).ok_or("Order total overflow")?;
            balance = balance
                .checked_sub(cost)
                .filter(|remaining| *remaining >= 0)
                .ok_or("Insufficient credits")?;
            let command = trial.item_command(slot)?.to_owned();
            // Native input caps each line at ten and truncates fractional sales
            // after multiplying. Never accept a changed quantity or total.
            let mut remaining = amount;
            while remaining > 0 {
                let count = remaining.min(10);
                let input = format!("{command} {count}");
                let quote = trial.dispatch(&input)?;
                if quote["event"]["type"] != "quote"
                    || quote["source"]["slot"] != slot
                    || quote["amount"] != count
                    || quote["event"]["cost"] != locked * count
                {
                    return Err("Native total differs from quote. Order single units.".into());
                }
                let result = trial.dispatch("confirm")?;
                proposed.extend(std::iter::repeat_n(slot, count as usize));
                if result["event"]["type"] != "itemsQueued"
                    || result["event"]["count"] != count
                    || result["after"]["orderedStoreSlots"] != json!(&proposed)
                {
                    return Err("Terminal rejected cart contents".into());
                }
                commands.extend([input, "confirm".into()]);
                receipt = Some(result);
                remaining -= count;
            }
            if trial.credits() != balance {
                return Err("Charge does not match quoted total".into());
            }
        }
        self.commit_terminal(trial, receipt.ok_or("Empty cart")?, commands, can_deliver)
    }

    pub fn smart_route(&mut self, id: i32, locked: i32) -> Result<Value> {
        let mut trial = self.smart_trial()?;
        let row = self
            .smart_moons()
            .into_iter()
            .find(|row| row.id == id)
            .ok_or("Unknown route")?;
        if !row.available {
            return Err(row.detail);
        }
        if locked < 0 || locked != row.price {
            return Err("Route price changed".into());
        }
        let input = trial.route_command(id)?.to_owned();
        let offer = trial.dispatch(&input)?;
        if !matches!(
            offer["event"]["type"].as_str(),
            Some("routeOffer" | "routeMenu")
        ) {
            return Err("No route offer".into());
        }
        let result = trial.dispatch("confirm")?;
        if result["event"]["type"] != "travelRequest"
            || result["event"]["level"] != id
            || self.credits().checked_sub(locked) != Some(trial.credits())
            || result["after"]["orderedStoreSlots"] != json!(&self.queued)
        {
            return Err("Route confirmation refused".into());
        }
        self.commit_terminal(trial, result, vec![input, "confirm".into()], |_| false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn session() -> Result<MissionSession> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        Ok(MissionSession::new_native(Sources::load(&assets, 1)?))
    }

    #[test]
    fn smart_multi_slot_replay_is_all_or_nothing() -> Result<()> {
        let mut ship = session()?;
        let before = ship.local_status();
        // The test-only receiver allows two real store configurations.
        let accepts = |p: &CollectionIntent| matches!(p.store_slot, 0 | 1);
        for lines in [
            vec![],
            vec![(1, 1, 15), (0, 1, 11)],
            vec![(1, 1, 15), (0, 5, 10)],
            vec![(1, 1, 15), (0, 0, 10)],
            vec![(1, 1, 15), (0, u32::MAX, 10)],
            vec![(1, 1, 15), (-1, 1, 10)],
            vec![(1, 1, 15), (0, 1, -1)],
        ] {
            assert!(ship.smart_checkout_checked(&lines, accepts).is_err());
            assert_eq!(ship.local_status(), before);
            assert!(ship.orbital_commands.is_empty());
        }
        let lines = [(1, 2, 15), (0, 1, 10)];
        // Reject only on the final spawn transform, after both trial orders.
        assert!(ship
            .smart_checkout_checked(&lines, |p| p.spawn_slot < 2)
            .is_err());
        assert_eq!(ship.local_status(), before);
        assert!(ship.orbital_commands.is_empty());
        ship.smart_checkout_checked(&lines, accepts)?;
        assert_eq!(ship.credits(), 20);
        assert_eq!(ship.paid_slots(), &[1, 1, 0]);
        assert_eq!(
            ship.terminal_trial()?.snapshot()["orderedStoreSlots"],
            json!([1, 1, 0])
        );
        ship.submit_terminal_checked("buy flashlight", accepts)?;
        assert!(ship.smart_pending());
        assert!(ship.smart_checkout_checked(&[(0, 1, 10)], accepts).is_err());
        ship.submit_terminal_checked("confirm", accepts)?;
        assert_eq!(ship.credits(), 5);
        assert_eq!(ship.paid_slots(), &[1, 1, 0, 1]);
        Ok(())
    }

    #[test]
    fn smart_post_day_quotes_and_capacity_stay_bound_to_the_ledger() -> Result<()> {
        let mut ship = session()?;
        ship.continued_terminal = Some(continuation::OrbitTerminalOrigin {
            destination: ship.present_destination().clone(),
            quota: ship.quota(),
            paid_slots: vec![],
            sales_percentages: None,
        });
        assert!(ship
            .smart_items_checked(|_| true)
            .iter()
            .all(|r| !r.available && r.price < 0));
        assert!(ship
            .smart_checkout_checked(&[(1, 1, 15)], |_| true)
            .is_err());
        let mut sales = vec![100; 16];
        sales[0] = 20;
        sales[1] = 70;
        ship.continued_terminal.as_mut().unwrap().sales_percentages = Some(sales);
        assert_eq!(ship.smart_items_checked(|_| true)[1].price, 10);
        // Native grouped price truncates after multiplying 10.5 by 2.
        assert!(ship
            .smart_checkout_checked(&[(1, 2, 10)], |_| true)
            .is_err());
        assert!(ship
            .smart_checkout_checked(&[(1, 1, 15)], |_| true)
            .is_err());
        assert_eq!(ship.credits(), 60);
        ship.smart_checkout_checked(&[(0, 11, 2)], |_| true)?;
        assert_eq!(ship.credits(), 38);
        assert_eq!(ship.paid_slots(), &[0; 11]);
        assert!(ship
            .smart_checkout_checked(&[(0, 1, 2), (1, 1, 10)], |_| true)
            .is_err());
        assert_eq!(ship.credits(), 38);
        assert_eq!(ship.paid_slots(), &[0; 11]);
        ship.smart_checkout_checked(&[(1, 1, 10)], |_| true)?;
        assert_eq!(ship.credits(), 28);
        assert_eq!(ship.paid_slots().len(), 12);
        assert!(ship
            .smart_items_checked(|_| true)
            .iter()
            .all(|r| !r.available));
        ship.crew.landed = true;
        assert!(ship.smart_route(0, 0).is_err());
        assert_eq!(ship.credits(), 28);
        Ok(())
    }
}
