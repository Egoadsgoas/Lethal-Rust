use super::*;

impl LiveShip {
    pub fn smart_ready(&self) -> bool {
        self.interact_open
            && self.used
            && self
                .screen
                .current
                .as_ref()
                .and_then(|id| self.graph.nodes.get(id))
                .is_some_and(|n| !n.accept_anything)
    }

    pub fn smart_pending(&self) -> bool {
        self.smart_ready()
            && match &self.session {
                TerminalMode::Mission(m) => m.session.smart_pending(),
                TerminalMode::ShipOnly(s) => s.terminal_pending(),
            }
    }

    pub fn smart_unknown(&self, text: &str) -> bool {
        if !self.smart_ready()
            || text.trim().is_empty()
            || text.contains(['\r', '\n', '\0'])
            || text.encode_utf16().count() > self.max_terminal_input()
        {
            return false;
        }
        let canonical = lre_original_terminal::localized::normalize(text);
        match &self.session {
            TerminalMode::Mission(m) => m.session.smart_unknown(&canonical),
            TerminalMode::ShipOnly(s) => s.terminal_unknown(&canonical),
        }
    }

    pub fn smart_items(&self) -> Vec<SmartRow> {
        match &self.session {
            TerminalMode::Mission(m) => m
                .session
                .smart_items_checked(|p| m.supply.supports_delivery(p)),
            TerminalMode::ShipOnly(s) => preview_only(s.item_offers()),
        }
    }

    pub fn smart_moons(&self) -> Vec<SmartRow> {
        match &self.session {
            TerminalMode::Mission(m) => m.session.smart_moons(),
            TerminalMode::ShipOnly(s) => preview_only(s.route_offers()),
        }
    }

    pub fn smart_checkout(&mut self, lines: &[(i32, u32, i32)]) -> Result<(), String> {
        if !self.smart_ready() {
            return Err("Open the terminal and complete setup".into());
        }
        let TerminalMode::Mission(m) = &mut self.session else {
            return Err("No delivery service in preview".into());
        };
        let result = m
            .session
            .smart_checkout_checked(lines, |p| m.supply.supports_delivery(p))?;
        self.smart_receipt(result);
        Ok(())
    }

    pub fn smart_route(&mut self, id: i32, quoted_price: i32) -> Result<(), String> {
        if !self.smart_ready() {
            return Err("Open the terminal and complete setup".into());
        }
        let TerminalMode::Mission(m) = &mut self.session else {
            return Err("No routes in preview".into());
        };
        let result = m.session.smart_route(id, quoted_price)?;
        self.smart_receipt(result);
        Ok(())
    }

    fn smart_receipt(&mut self, result: Value) {
        // The transaction already committed. A display error must never
        // encourage the caller to submit the same cart a second time.
        if let Err(error) = self.present_terminal_action(result) {
            self.notice = format!("Confirmed. Receipt unavailable ({error})");
        }
    }
}

fn preview_only(mut rows: Vec<SmartRow>) -> Vec<SmartRow> {
    for row in &mut rows {
        row.available = false;
        row.detail = "Preview only".into();
    }
    rows
}
