use super::*;
// Commands are built from the original keyword graph (not a hand-written catalogue).
// Test input quantities are controlled, while every node ID, slot, price and level comes from the game.
impl Game {
    pub fn catalogue_matrix(self: &Arc<Self>) -> F<Value> {
        use std::collections::BTreeSet;
        let mut replays = Vec::new();
        let mut skipped = Vec::new();
        let mut slots = BTreeSet::new();
        let mut routes = BTreeSet::new();
        let mut delivered_slots = BTreeSet::new();
        let mut requested_destinations = BTreeSet::new();
        // Sufficient-balance test precondition is derived from the catalogue, never treated as an earned balance or a save file.
        let max_item = self
            .store
            .iter()
            .map(|id| num(&self.items[id]["fields"], "creditsWorth"))
            .collect::<F<Vec<_>>>()?
            .into_iter()
            .max()
            .ok_or("empty store")?;
        let max_route = self
            .nodes
            .values()
            .filter(|n| {
                n["fields"]["buyRerouteToMoon"]
                    .as_i64()
                    .is_some_and(|x| x >= 0)
            })
            .map(|n| num(&n["fields"], "itemCost"))
            .collect::<F<Vec<_>>>()?
            .into_iter()
            .max()
            .ok_or("no travel destinations")?;
        let funded = std::cmp::max(max_item, max_route);
        let mut seen = BTreeSet::new();
        for verb in &self.cat.ordered[..self.cat.active_len] {
            if !matches!(verb.word.as_str(), "buy" | "route") || !verb.verb {
                continue;
            }
            for (key, result) in &verb.nouns {
                let noun = &self.cat.ordered[self.cat.keys[key]];
                let f = &self.nodes[result]["fields"];
                let is_item = num(f, "buyItemIndex")? >= 0;
                let is_offer = num(f, "buyRerouteToMoon")? == -2 || self.route_menu(result);
                if !is_item && !is_offer {
                    continue;
                }
                let base = format!("{} {}", verb.word, noun.word);
                if !seen.insert(base.clone()) {
                    continue;
                }
                let probe = self.cat.parse(&Case {
                    input: base.clone(),
                    ..Default::default()
                });
                if probe.node.as_ref() != Some(result) {
                    skipped.push(json!({"command":base,"assetGraphNode":result,"actualTypedNode":probe.node}));
                    continue;
                }
                let pick = if is_item {
                    0
                } else {
                    let preview = self.cat.parse(&Case {
                        input: "confirm".into(),
                        current: Some(result.clone()),
                        amount: 1,
                        ..Default::default()
                    });
                    let target = preview
                        .node
                        .ok_or("route without confirmation destination")?;
                    if num(&self.nodes[&target]["fields"], "buyRerouteToMoon")? == 0 {
                        1
                    } else {
                        0
                    }
                };
                let mut fixture = self.session(pick);
                fixture.terminal.credits = funded;
                fixture.quota.credits = funded;
                let initial = fixture.snapshot();
                let first = fixture.dispatch(&base)?;
                let commit = fixture.dispatch("confirm")?;
                if is_item {
                    if commit["event"]["type"] != "itemsQueued" || commit["event"]["count"] != 1 {
                        return Err(format!("funded order failed: {base}"));
                    }
                    delivered_slots.insert(num(f, "buyItemIndex")?);
                } else {
                    if commit["event"]["type"] != "travelRequest" {
                        return Err(format!("funded route failed: {base}"));
                    }
                    requested_destinations.insert(
                        commit["event"]["level"]
                            .as_i64()
                            .ok_or("missing selected destination")?,
                    );
                }
                replays.push(json!({"name":format!("funded precondition / {base}"),"precondition":{"groupCredits":funded,"currentLevel":pick},"initial":initial,"steps":[first,commit],"final":fixture.snapshot()}));
                let amounts: &[i32] = if is_item { &[0, 1, 2, 10] } else { &[1] };
                for qty in amounts {
                    for choose in ["confirm", "deny"] {
                        let cmd = if is_item {
                            format!("{base} {qty}")
                        } else {
                            base.clone()
                        };
                        let mut s = self.session(0);
                        let initial = s.snapshot();
                        let first = s.dispatch(&cmd)?;
                        if is_item {
                            slots.insert(num(f, "buyItemIndex")?);
                        }
                        let offered = matches!(
                            first["event"]["type"].as_str(),
                            Some("quote" | "routeOffer" | "routeMenu")
                        );
                        let mut steps = vec![first];
                        if offered {
                            let next = s.dispatch(choose)?;
                            if let Some(ix) = next["source"]["levelIndex"].as_i64() {
                                routes.insert(ix);
                            }
                            steps.push(next);
                        } else if choose == "deny" {
                            continue;
                        }
                        replays.push(json!({"name":format!("{} / {}",cmd,choose),"initial":initial,"steps":steps,"final":s.snapshot()}));
                    }
                }
            }
        }
        let missed = (0..self.store.len() as i32)
            .filter(|i| !slots.contains(i))
            .collect::<Vec<_>>();
        Ok(
            json!({"schema":1,"sources":self.source_ids(),"scope":"Fresh-credit and explicitly funded controlled sessions (no random sales), graph-discovered catalogue names. Non-commerce commands are not part of this matrix.","coverage":{"storeSlots":slots,"unreachedStoreSlots":missed,"routeLevelIndices":routes,"positiveOrdersByStoreSlot":delivered_slots,"acceptedTravelRequestsByLevel":requested_destinations,"fundedFixtureCredits":funded,"ambiguousOrUnreachableLabels":skipped},"replays":replays}),
        )
    }
}
