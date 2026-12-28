//! Locally joins original asset references with the independent command decoder and transaction runtime.
//! No fallback catalogue, proprietary assets, Unity runtime or game connection are embedded.
pub mod market;
pub mod item_order;
pub mod item_definition;
mod smart;
pub use smart::SmartRow;
pub use lre_original_terminal::localized::normalize as localized_terminal_input;
use lre_original_runtime::{
    assets::AssetInput,
    quota::{Clock, Quota},
    terminal::{Action, Node, Purchase, Reject, ShipState, Terminal},
};
use lre_original_terminal::{Case, Catalogue};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

type F<T> = Result<T, String>;
fn txt<'a>(v: &'a Value, k: &str) -> F<&'a str> {
    v[k].as_str()
        .ok_or_else(|| format!("missing text field: {k}"))
}
fn num(v: &Value, k: &str) -> F<i32> {
    v[k].as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| format!("missing integral field: {k}"))
}
fn arr<'a>(v: &'a Value, k: &str) -> F<&'a Vec<Value>> {
    v[k].as_array().ok_or_else(|| format!("missing array: {k}"))
}
fn ptr(p: &Value) -> F<&str> {
    let id = txt(p, "ref")?;
    if !id
        .rsplit_once(':')
        .is_some_and(|(_, path)| Some(path) == p["path_id"].as_str())
    {
        return Err(format!("invalid PPtr: {id}"));
    }
    Ok(id)
}
fn one<'a>(c: &'a Value, cls: &str) -> F<&'a Value> {
    let v = arr(c, cls)?;
    if v.len() != 1 {
        return Err(format!("need exactly one {cls}, found {}", v.len()));
    }
    Ok(&v[0])
}
fn by_id(c: &Value, cls: &str) -> F<BTreeMap<String, Value>> {
    let mut m = BTreeMap::new();
    for record in arr(c, cls)? {
        let k = txt(record, "id")?;
        if m.insert(k.into(), record.clone()).is_some() {
            return Err(format!("duplicate {cls} {k}"));
        }
    }
    Ok(m)
}
fn rejection(r: Reject) -> F<usize> {
    Ok(match r {
        Reject::TooExpensive => 2,
        Reject::CannotRouteNow => 3,
        Reject::DropshipCapacity => 4,
        Reject::Cooldown => 5,
        Reject::CurrentLevel => 8,
        Reject::Challenge => 24,
        Reject::VehicleBlocksItems => 25,
        Reject::VehicleAlreadyPresent => 26,
        Reject::ItemsBlockVehicle => 27,
        Reject::InvalidAmount => return Err("unrepresentable input quantity".into()),
    })
}
pub struct Game {
    cat: Catalogue,
    assets: AssetInput,
    store: Vec<String>,
    source_vehicle_count: Option<usize>,
    items: BTreeMap<String, Value>,
    nodes: BTreeMap<String, Value>,
    terminal_id: String,
    keywords_id: String,
    time_id: String,
    moons: Vec<String>,
    levels: BTreeMap<String, Value>,
    ordered_levels: Option<Vec<String>>,
    level_order_owner: Option<String>,
    smart_links: std::sync::OnceLock<smart::Links>,
}
impl Game {
    pub fn load(path: &Path) -> F<Arc<Self>> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let j: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        let c = &j["classes"];
        let cat = Catalogue::load(&j)?;
        let term = one(c, "Terminal")?;
        let list = one(c, "TerminalNodesList")?;
        if ptr(&term["fields"]["terminalNodes"])? != txt(list, "id")? {
            return Err("scene terminal does not reference loaded keyword catalogue".into());
        }
        let items = by_id(c, "Item")?;
        let nodes = by_id(c, "TerminalNode")?;
        let ids = |v: &Value, k: &str| -> F<Vec<String>> {
            arr(v, k)?
                .iter()
                .map(|p| ptr(p).map(str::to_owned))
                .collect()
        };
        let store = ids(&term["fields"], "buyableItemsList")?;
        let levels = by_id(c, "SelectableLevel")?;
        for id in &store {
            let item = items
                .get(id)
                .ok_or_else(|| format!("unresolved store Item {id}"))?;
            num(&item["fields"], "creditsWorth")?;
            txt(&item["fields"], "itemName")?;
        }
        let moons = ids(&term["fields"], "moonsCatalogueList")?;
        for m in &moons {
            if !levels.contains_key(m) {
                return Err(format!("unresolved Terminal moon: {m}"));
            }
        }
        let mut ordered_levels = None;
        let mut level_order_owner = None;
        if let Some(rs) = c["StartOfRound"].as_array() {
            for r in rs {
                if r["fields"]["levels"].is_array() {
                    let list = ids(&r["fields"], "levels")?;
                    if ordered_levels.as_ref().is_some_and(|old| old != &list) {
                        return Err("conflicting scene level arrays".into());
                    }
                    level_order_owner = Some(txt(r, "id")?.to_owned());
                    ordered_levels = Some(list)
                }
            }
        }
        if ordered_levels.is_none() {
            let side = path.with_file_name("original-spawn-serialized.json");
            if side.exists() {
                let data: Value =
                    serde_json::from_slice(&std::fs::read(&side).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                if !data["unity_version"].is_null() && data["unity_version"] != j["unity_version"] {
                    return Err("incompatible Unity version for StartOfRound scene".into());
                }
                if data["schema"] != 1 {
                    return Err("unknown companion extract schema".into());
                }
                let owner = one(&data["classes"], "StartOfRound")?;
                ordered_levels = Some(ids(&owner["fields"], "levels")?);
                level_order_owner = Some(txt(owner, "id")?.to_owned());
            }
        }
        if let Some(order) = &ordered_levels {
            for id in order {
                if !levels.contains_key(id) {
                    return Err(format!("unresolved level in StartOfRound.levels: {id}"));
                }
            }
        }
        Ok(Arc::new(Self {
            cat,
            assets: AssetInput::load(path)?,
            store,
            source_vehicle_count: term["fields"]["buyableVehicles"].as_array().map(Vec::len),
            items,
            nodes,
            moons,
            levels,
            ordered_levels,
            level_order_owner,
            smart_links: Default::default(),
            terminal_id: txt(term, "id")?.into(),
            keywords_id: txt(list, "id")?.into(),
            time_id: txt(one(c, "TimeOfDay")?, "id")?.into(),
        }))
    }
    /// Controlled local host input: fresh orbit, empty cargo, no concurrent credit RPC, all shop prices
    /// at InitializeItemSalesPercentages default (100), not randomized discounts or a persisted save.
    pub fn session(self: &Arc<Self>, current_level: i32) -> Session {
        let quota = Quota::new(self.assets.settings);
        Session {
            game: Arc::clone(self),
            current: None,
            amount: 0,
            terminal: Terminal {
                credits: quota.credits,
                ..Default::default()
            },
            quota,
            sale_percentages: SalePercentages::Initial,
            ship: ShipState {
                in_orbit: true,
                travelling: false,
                current_level,
                challenge: false,
                existing_vehicle: false,
                delivering_vehicle: false,
            },
        }
    }
    /// Supplies a separately observed original orbit economy; does not mint
    /// a StableOrbit or rerun/recharge prior terminal actions. None pricing
    /// deliberately blocks priced commands after original PassTimeToNextDay.
    pub fn session_with_observed_orbit(
        self: &Arc<Self>,
        current_level: i32,
        level_asset: &str,
        quota: Quota,
        paid_item_slots: &[i32],
        sales_percentages: Option<&[i32]>,
    ) -> F<Session> {
        let known_asset = u32::try_from(current_level)
            .ok()
            .and_then(|i| self.ordered_levels.as_ref()?.get(i as usize))
            .ok_or("current orbit route is absent from the source ordered levels")?;
        if known_asset != level_asset
            || paid_item_slots.len() > 12
            || paid_item_slots.iter().any(|i| {
                usize::try_from(*i)
                    .ok()
                    .and_then(|idx| self.store.get(idx))
                    .is_none_or(|id| !self.items.contains_key(id))
            })
            || !(0..=100_000_000).contains(&quota.credits)
            || quota.fulfilled_count < 0
            || !quota.time_left.is_finite()
            || !quota.buying_rate.is_finite()
        {
            return Err("unbound original continuation economy or paid cargo".into());
        }
        if let Some(p) = sales_percentages {
            let vehicles = self
                .source_vehicle_count
                .ok_or("source Terminal.buyableVehicles layout not present")?;
            if p.len() != self.store.len() + vehicles
                || p.iter().any(|n| !(10..=100).contains(n) || n % 10 != 0)
            {
                return Err(
                    "source post-day sale table does not match all original buyable slots".into(),
                );
            }
        }
        let mut orbit = self.session(current_level);
        orbit.quota = quota;
        orbit.terminal.credits = quota.credits;
        orbit.terminal.queued_items = paid_item_slots.to_vec();
        orbit.sale_percentages = match sales_percentages {
            Some(p) => SalePercentages::Observed(p.to_vec()),
            None => SalePercentages::MissingAfterDayChange,
        };
        Ok(orbit)
    }

    fn route_menu(&self, id: &str) -> bool {
        let f = &self.nodes[id]["fields"];
        if f["buyItemIndex"] != -1
            || f["buyVehicleIndex"] != -1
            || f["buyRerouteToMoon"] != -1
            || f["shipUnlockableID"] != -1
            || f["creatureFileID"] != -1
            || f["storyLogFileID"] != -1
        {
            return false;
        }
        self.cat.nodes[id].options.iter().any(|(key, result)| {
            self.cat.ordered[self.cat.keys[key]].word == "confirm"
                && self.nodes[result]["fields"]["buyRerouteToMoon"]
                    .as_i64()
                    .is_some_and(|x| x >= 0)
        })
    }
    pub fn source_ids(&self) -> Value {
        json!({"terminal":self.terminal_id,"terminalNodes":self.keywords_id,"timeOfDay":self.time_id,"startOfRound":self.level_order_owner,"purchasableItems":self.store.len(),"resolvesStartOfRoundLevelOrder":self.ordered_levels.is_some()})
    }
}
enum SalePercentages {
    Initial,
    Observed(Vec<i32>),
    MissingAfterDayChange,
}

pub struct Session {
    game: Arc<Game>,
    current: Option<String>,
    amount: i32,
    terminal: Terminal,
    quota: Quota,
    sale_percentages: SalePercentages,
    pub ship: ShipState,
}
impl Session {
    /// Synchronizes the parser with an Original Terminal entry or documented accept-anything node.
    pub fn present_node(&mut self, original: &str) -> F<()> {
        if !self.game.nodes.contains_key(original) {
            return Err(format!("unresolved display node {original}"));
        }
        self.current = Some(original.into());
        Ok(())
    }
    pub fn amount(&self) -> i32 {
        self.amount
    }
    fn sale_percent(&self, slot: usize) -> F<i32> {
        match &self.sale_percentages {
            SalePercentages::Initial => Ok(100),
            SalePercentages::Observed(table) => table
                .get(slot)
                .copied()
                .ok_or("missing source buyable sale slot".into()),
            SalePercentages::MissingAfterDayChange => {
                Err("post-day original Terminal.SetItemSales result has not been observed".into())
            }
        }
    }

    pub fn credits(&self) -> i32 {
        self.terminal.credits
    }
    pub fn ordered_count(&self) -> usize {
        self.terminal.queued_items.len()
    }
    pub fn buying_rate(&self) -> f32 {
        self.quota.buying_rate
    }
    pub fn travel_pending(&self) -> bool {
        self.terminal.credits_cooldown
    }
    pub fn snapshot(&self) -> Value {
        json!({"credits":self.terminal.credits,"orderedStoreSlots":self.terminal.queued_items,"creditRpcPending":self.terminal.credits_cooldown,"quota":self.quota.target,"daysLeft":self.quota.days_left,"currentNode":self.current,"currentLevel":self.ship.current_level})
    }
    pub fn clock_probe(&self, id: &str, dts: &[f32]) -> F<Value> {
        // Isolated clock experiment, not an invented confirmation of physical landing or a server RPC.
        let r = self
            .game
            .levels
            .get(id)
            .ok_or_else(|| format!("unresolved moon {id}"))?;
        let fields = &r["fields"];
        let level = self
            .game
            .assets
            .levels
            .iter()
            .find(|l| {
                l.id == num(fields, "levelID").unwrap_or(i32::MIN) && l.scene == fields["sceneName"]
            })
            .ok_or("timing join failed")?;
        if !level.timing.has_time {
            return Err("untimed moon is outside clock probe".into());
        }
        let mut clock = Clock::default();
        let mut q = self.quota;
        let cfg = self.game.assets.settings;
        clock.start_day(cfg, level.timing);
        let (base_clock, base_time) = (clock.global, q.time_left);
        for dt in dts {
            if !dt.is_finite() || *dt < 0.0 {
                return Err("invalid frame delta".into());
            }
            clock.tick(cfg, level.timing, &mut q, *dt, true, false);
        }
        q.refresh_deadline(cfg);
        Ok(
            json!({"level":id,"name":level.name,"scene":level.scene,"frames":dts.len(),"fromGlobal":base_clock,"toGlobal":clock.global,"fromDeadline":base_time,"toDeadline":q.time_left,"daysLeft":q.days_left,"hoursLeft":q.hours_left,"normalizedLocalTime":clock.normalized}),
        )
    }
    pub fn dispatch(&mut self, input: &str) -> F<Value> {
        let game = &self.game;
        let before = self.snapshot();
        let parsed = game.cat.parse(&Case {
            input: input.to_string(),
            current: self.current.clone(),
            amount: self.amount,
            server: true,
            ..Default::default()
        });
        if let Some(err) = parsed.error {
            return Err(format!("parser: {err}"));
        }
        if !parsed.effects.is_empty() || parsed.broadcast {
            return Err("parser requested external effect beyond the transaction replay".into());
        }
        let Some(id) = parsed.node else {
            return Err("command did not resolve to a node".into());
        };
        let node = game
            .nodes
            .get(&id)
            .ok_or("parsed node not in asset index")?;
        let f = &node["fields"];
        let item = num(f, "buyItemIndex")?;
        let route = num(f, "buyRerouteToMoon")?;
        let vehicle = num(f, "buyVehicleIndex")?;
        let mut shown = id.clone();
        let mut extra = Value::Null;
        let event: Value;
        let kind = if item >= 0 {
            let item_id = game
                .store
                .get(item as usize)
                .ok_or("store slot out of range")?;
            let definition = game.store_item_definition(item as usize)?;
            let worth = definition.credits_worth;
            let sale = self.sale_percent(item as usize)?;
            extra = json!({"slot":item,"item":item_id,"displayName":definition.name,"creditsWorth":worth,"salePercent":sale});
            Some(Purchase::Item {
                id: item,
                credits_worth: worth,
                sale_percent: sale,
            })
        } else if item == -7 {
            extra = json!({"bundleNodeCost":num(f,"itemCost")?});
            Some(Purchase::StarterBundle {
                cost_per_bundle: num(f, "itemCost")?,
            })
        } else if vehicle >= 0 {
            let sticker_price = num(f, "itemCost")?;
            let sale = self.sale_percent(game.store.len() + vehicle as usize)?;
            extra = json!({"vehicleSlot":vehicle,"stickerPrice":sticker_price,"salePercent":sale});
            Some(Purchase::Vehicle {
                id: vehicle,
                sticker_price,
                sale_percent: sale,
            })
        } else if route >= 0 {
            let mut details = json!({"levelIndex":route});
            if let Some(levels) = &game.ordered_levels {
                let level = levels
                    .get(route as usize)
                    .ok_or("invalid original route index")?;
                let rec = game
                    .levels
                    .get(level)
                    .ok_or("unresolved route destination")?;
                details["verifiedDestination"] = json!({"asset":level,"name":rec["fields"]["PlanetName"],"scene":rec["fields"]["sceneName"]});
            } else {
                // This is an independently verified catalogue candidate, *not* proof of StartOfRound.levels ordering.
                let matched = game
                    .moons
                    .iter()
                    .filter(|id| game.levels[*id]["fields"]["levelID"] == route)
                    .collect::<Vec<_>>();
                if let [candidate] = matched.as_slice() {
                    let rec = &game.levels[*candidate];
                    details["catalogueCandidateByLevelId"] = json!({"asset":candidate,"name":rec["fields"]["PlanetName"],"scene":rec["fields"]["sceneName"]});
                }
            }
            extra = details;
            Some(Purchase::Route {
                level: route,
                cost: num(f, "itemCost")?,
            })
        } else {
            None
        };
        self.amount = parsed.amount;
        if let Some(k) = kind {
            if route >= 0 && self.ship.in_orbit && !self.ship.travelling {
                self.amount = 1;
            }
            let prompt = match num(f, "isConfirmationNode")? {
                0 => false,
                1 => true,
                _ => return Err("invalid prompt flag".into()),
            };
            match self.terminal.transact(
                self.ship,
                Node {
                    kind: k,
                    is_confirmation: prompt,
                },
                self.amount,
            ) {
                Ok(Action::Confirm { cost }) => {
                    event = json!({"type":"quote","cost":cost});
                }
                Ok(Action::ItemsQueued { count }) => {
                    event = json!({"type":"itemsQueued","count":count});
                }
                Ok(Action::RequestTravel { level, credits }) => {
                    event = json!({"type":"travelRequest","level":level,"credits":credits});
                }
                Ok(Action::VehicleQueued { id }) => {
                    event = json!({"type":"vehicleQueued","id":id});
                }
                Err(r) => {
                    let ix = rejection(r)?;
                    shown = game
                        .cat
                        .special
                        .get(ix)
                        .ok_or("unresolved rejection node")?
                        .clone();
                    event = json!({"type":"rejected","reason":format!("{r:?}"),"specialIndex":ix});
                }
            }
        } else if route == -2 {
            event = json!({"type":"routeOffer","cost":num(f,"itemCost")?});
        } else if game.route_menu(&id) {
            event = json!({"type":"routeMenu"});
        } else {
            // Allow only the graph-declared denial destination of the last open prompt; do not silently
            // declare any other TerminalNode implemented just because it has no purchase index.
            let denied = self
                .current
                .as_ref()
                .and_then(|cur| game.cat.nodes.get(cur))
                .is_some_and(|n| {
                    n.options.iter().any(|(key, result)| {
                        result == &id && game.cat.ordered[game.cat.keys[key]].word == "deny"
                    })
                });
            if denied {
                event = json!({"type":"cancelled"});
            } else if item == -1
                && route == -1
                && f["buyVehicleIndex"] == -1
                && f["shipUnlockableID"] == -1
                && f["creatureFileID"] == -1
                && f["storyLogFileID"] == -1
                && f["terminalEvent"]
                    .as_str()
                    .is_some_and(|x| x.trim().is_empty())
            {
                event = json!({"type":"display"});
            } else {
                return Err(format!(
                    "this local build cannot execute the original side effect of node {id}"
                ));
            }
        }
        self.current = Some(shown.clone());
        self.quota.credits = self.terminal.credits;
        Ok(
            json!({"input":input,"node":id,"nodeName":node["name"],"loadedNode":shown,"amount":self.amount,"source":extra,"event":event,"before":before,"after":self.snapshot()}),
        )
    }
}

mod matrix;
