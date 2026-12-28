//! The installed build's Company desk semantically bounded to an observed, settled sole-local-host visit.
//! The caller owns actual interaction/raycast, held-object transfer, clip sampling, and scene object lifetime.
//! No player inputs, animator updates, game launches, RPC traffic, or off-machine asset publishing.
pub mod placement_random;
pub use lre_original_scrap_port::company::{source_placement_ray,finish_source_placement_world,ObservedGround};
pub use lre_original_scrap_port::company::{
    stock_hook_wait, validate_normal_local_place, LocalActorGate, LocalReject, WaitStep,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

// Hooks live in this process only. Visit and sequence are reused when an
// adapter is reconstructed. Never let a former adapter authorize the new one.
static NEXT_ISSUER: AtomicU64 = AtomicU64::new(1);

pub const DESTINATION: &str = "sharedassets3.assets:34522";
pub const DESK_RECEIVER: &str = "level7:3320";
pub const DESK_COLLIDER: &str = "level7:3052";
pub const DESK_TRIGGER: &str = "level7:3277";
pub const DESK_CONTAINER: &str = "level7:3394";
pub const DESK_ANIMATOR: &str = "level7:3155";
pub const HOOK_CLIP: &str = "sharedassets7.assets:82";
pub const SELL_EVENT: &str = "SellItemsOnServer";
pub const SELL_EVENT_S: f32 = 1.75;
pub type Instance = NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    InactiveVisit,
    UnverifiedTable,
    UnverifiedPhysicalPlacement,
    LocalGate(LocalReject),
    WrongItem,
    DuplicateInstance,
    HookBusy,
    StaleHook,
    WrongAnimationEvent,
    AwaitingPhysicalClearance,
    WrongLocalClearance,
    InvalidTime,
    UnverifiedRate,
    OutsideVerifiedNumericRange,
    ExhaustedHookIds,
}
#[derive(Clone, Copy, Debug)]
struct Item {
    id: i32,
    scrap: bool,
}
#[derive(Clone)]
pub struct Source {
    items_by_pptr: Arc<BTreeMap<String, Item>>,
    wait_reset: f32,
}
impl Source {
    /// Reads the already extracted owner-local snapshots. Never falls back to guessed ids.
    pub fn load(gameplay: &Path, gordion: &Path) -> Result<Self, Reject> {
        fn json(path: &Path) -> Result<Value, Reject> {
            let bytes = std::fs::read(path).map_err(|_| Reject::UnverifiedTable)?;
            serde_json::from_slice(&bytes).map_err(|_| Reject::UnverifiedTable)
        }
        let game = json(gameplay)?;
        let fixture = json(gordion)?;
        Self::from_extracted(&game, &fixture)
    }
    pub fn from_extracted(game: &Value, fixture: &Value) -> Result<Self, Reject> {
        let d = &fixture["desk"];
        let authored = &d["native_fields"];
        let click = &d["source_pick_ray_host"];
        let event = &d["original_selling_callback"];
        let dest = &fixture["typed_stock_destination"];
        if fixture["schema"] != 1
            || fixture["source_scene"] != "level7"
            || dest["ref"] != DESTINATION
            || dest["fields"]["sceneName"] != "CompanyBuilding"
            || dest["fields"]["levelID"] != 3
            || dest["fields"]["planetHasTime"] != 0
            || d["source_id"] != DESK_RECEIVER
            || d["typed_script"]["class"] != "DepositItemsDesk"
            || d["typed_script"]["source_id"] != "globalgamemanagers.assets:2678"
            || authored["inGrabbingObjectsAnimation"] != 0
            || authored["attacking"] != 0
            || authored["doorOpen"] != 0
            || authored["itemsOnCounterAmount"] != 0
            || authored["itemsOnCounter"]
                .as_array()
                .is_none_or(|a| !a.is_empty())
            || authored["itemsOnCounterNetworkObjects"]
                .as_array()
                .is_none_or(|a| !a.is_empty())
            || authored["grabObjectsWaitTime"] != 10.
            || authored["triggerCollider"]["ref"] != DESK_COLLIDER
            || authored["triggerScript"]["ref"] != DESK_TRIGGER
            || authored["deskObjectsContainer"]["ref"] != DESK_CONTAINER
            || authored["depositDeskAnimator"]["ref"] != DESK_ANIMATOR
            || click["box"]["source_id"] != DESK_COLLIDER
            || click["box"]["layer"] != 9
            || click["persistent_event"]["m_Target"]["ref"] != DESK_RECEIVER
            || click["persistent_event"]["m_MethodName"] != "PlaceItemOnCounter"
            || click["persistent_event"]["m_Mode"] != 0
            || click["persistent_event"]["m_CallState"] != 2
            || event["name"] != SELL_EVENT
            || event["time_s"] != SELL_EVENT_S
            || event["receiver_ref"] != DESK_RECEIVER
            || event["animator_ref"] != DESK_ANIMATOR
            || event["clip_ref"] != HOOK_CLIP
        {
            return Err(Reject::UnverifiedTable);
        }
        let mut items_by_pptr = BTreeMap::new();
        for row in game["classes"]["Item"]
            .as_array()
            .ok_or(Reject::UnverifiedTable)?
        {
            let key = row["id"].as_str().ok_or(Reject::UnverifiedTable)?;
            let (file, id) = key.split_once(':').ok_or(Reject::UnverifiedTable)?;
            if !file.ends_with(".assets") || id.parse::<NonZeroU64>().is_err() {
                return Err(Reject::UnverifiedTable);
            }
            let id = row["fields"]["itemId"]
                .as_i64()
                .and_then(|i| i.try_into().ok())
                .ok_or(Reject::UnverifiedTable)?;
            let scrap = match row["fields"]["isScrap"].as_i64() {
                Some(0) => false,
                Some(1) => true,
                _ => return Err(Reject::UnverifiedTable),
            };
            if items_by_pptr
                .insert(key.to_owned(), Item { id, scrap })
                .is_some()
            {
                return Err(Reject::UnverifiedTable);
            }
        }
        // This is the pinned installed resource set, not a modded catalogue.
        if items_by_pptr.len() != 93
            || !matches!(
                items_by_pptr.get("sharedassets1.assets:17513"),
                Some(Item {
                    id: 14,
                    scrap: false
                })
            )
            || !matches!(
                items_by_pptr.get("sharedassets1.assets:17533"),
                Some(Item { scrap: true, .. })
            )
            || !matches!(
                items_by_pptr.get("sharedassets1.assets:17553"),
                Some(Item { scrap: true, .. })
            )
        {
            return Err(Reject::UnverifiedTable);
        }
        Ok(Self {
            items_by_pptr: Arc::new(items_by_pptr),
            wait_reset: 10.,
        })
    }
    pub fn open_desk(&self, authority: Authority<'_>) -> Result<Desk, Reject> {
        let visit = authority.visit;
        authority.validate(visit)?;
        let issuer = NEXT_ISSUER
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| Reject::ExhaustedHookIds)?;
        Ok(Desk {
            issuer,
            source: self.clone(),
            visit,
            timer: self.wait_reset,
            next_sequence: 1,
            members: Vec::new(),
            processed_instances: BTreeSet::new(),
            stage: Stage::Idle,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Authority<'a> {
    /// A unique nonrepeating world visit identity supplied by the owning session.
    pub visit: NonZeroU64,
    pub original_level_pptr: &'a str,
    pub original_desk_receiver_pptr: &'a str,
    /// Set only after the actual Company scene/desk is active for this local session.
    pub landed_and_active: bool,
    pub is_server: bool,
    pub local_client_is_host: bool,
    /// Exactly one local client. This crate does not implement a multiplayer acknowledger.
    pub connected_players: u32,
}
impl Authority<'_> {
    fn validate(self, visit: NonZeroU64) -> Result<(), Reject> {
        if self.visit != visit
            || self.original_level_pptr != DESTINATION
            || self.original_desk_receiver_pptr != DESK_RECEIVER
            || !self.landed_and_active
            || !self.is_server
            || !self.local_client_is_host
            || self.connected_players != 1
        {
            return Err(Reject::InactiveVisit);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug)]
pub struct PlacementCommit<'a> {
    /// Existing original LocalActorGate belongs to the validated input ray/cargo owner.
    pub gate_before_transfer: LocalActorGate,
    pub original_pick_collider_pptr: &'a str,
    pub original_interact_trigger_pptr: &'a str,
    pub original_selected_held_instance: Instance,
    pub actual_placed_instance: Instance,
    pub actual_parent_container_pptr: &'a str,
    /// Owner observed the held object successfully leave its inventory and transfer under the desk.
    pub transfer_confirmed: bool,
    pub actual_item_pptr: &'a str,
    /// Read actual live GrabbableObject.scrapValue from the instance; not its template min/max.
    pub actual_scrap_value: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hook {
    issuer: u64,
    visit: NonZeroU64,
    sequence: NonZeroU64,
}
impl Hook {
    pub fn sequence(self) -> NonZeroU64 {
        self.sequence
    }
    pub fn visit(self) -> NonZeroU64 {
        self.visit
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ObservedDoor {
    pub door_open: bool,
    pub attacking: bool,
    pub in_grabbing_animation: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct AnimationEvent<'a> {
    pub hook: Hook,
    pub animator_pptr: &'a str,
    pub clip_pptr: &'a str,
    pub receiver_pptr: &'a str,
    pub original_method: &'a str,
    pub authored_time_s: f32,
    /// Must be a forward event crossing from the currently armed source playback, not a timer/click.
    pub previous_clip_s: f32,
    pub sampled_clip_s: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accounts {
    pub group_credits: i32,
    pub quota_fulfilled: i32,
    pub stats_scrap_value_collected: i32,
}

#[derive(Debug)]
pub struct Receipt {
    hook: Hook,
    raw_sum: i32,
    buying_rate: f32,
    profit: i32,
    before: Accounts,
    after: Accounts,
    to_despawn: Vec<Instance>,
}
impl Receipt {
    pub fn hook(&self) -> Hook {
        self.hook
    }
    pub fn raw_sum(&self) -> i32 {
        self.raw_sum
    }
    pub fn buying_rate(&self) -> f32 {
        self.buying_rate
    }
    pub fn profit(&self) -> i32 {
        self.profit
    }
    pub fn accounts_before(&self) -> Accounts {
        self.before
    }
    pub fn accounts_after(&self) -> Accounts {
        self.after
    }
    /// Merely the roster; complete_local_clearance authorizes world cleanup after host receipt.
    pub fn paid_roster_in_source_order(&self) -> &[Instance] {
        &self.to_despawn
    }
    /// Stock desk managed code never assigns the current roster length to this legacy RPC field.
    pub fn source_items_on_counter_amount(&self) -> i32 {
        0
    }
}

#[derive(Debug)]
pub struct Cleared {
    pub hook: Hook,
    /// Ordered GrabbableObject instance ids; caller despawns only actual still-present objects.
    pub despawn_if_present: Vec<Instance>,
}
struct Member {
    instance: Instance,
    item: Item,
    actual_value: i32,
}
enum Stage {
    Idle,
    Scheduled(Hook),
    Paid(Hook),
}

pub struct Desk {
    issuer: u64,
    source: Source,
    visit: NonZeroU64,
    timer: f32,
    next_sequence: u64,
    members: Vec<Member>,
    processed_instances: BTreeSet<Instance>,
    stage: Stage,
}
impl Desk {
    pub fn waiting_count(&self) -> usize {
        self.members.len()
    }
    pub fn grab_timer(&self) -> f32 {
        self.timer
    }
    pub fn place_committed(
        &mut self,
        authority: Authority<'_>,
        p: PlacementCommit<'_>,
    ) -> Result<(), Reject> {
        authority.validate(self.visit)?;
        if !matches!(self.stage, Stage::Idle) {
            return Err(Reject::HookBusy);
        }
        validate_normal_local_place(p.gate_before_transfer).map_err(Reject::LocalGate)?;
        if p.original_pick_collider_pptr != DESK_COLLIDER
            || p.original_interact_trigger_pptr != DESK_TRIGGER
            || p.original_selected_held_instance != p.actual_placed_instance
            || p.actual_parent_container_pptr != DESK_CONTAINER
            || !p.transfer_confirmed
            || p.gate_before_transfer.active_child_grabbables != self.members.len()
        {
            return Err(Reject::UnverifiedPhysicalPlacement);
        }
        let item = *self
            .source
            .items_by_pptr
            .get(p.actual_item_pptr)
            .ok_or(Reject::WrongItem)?;
        if !self.processed_instances.insert(p.actual_placed_instance) {
            return Err(Reject::DuplicateInstance);
        }
        self.members.push(Member {
            instance: p.actual_placed_instance,
            item,
            actual_value: p.actual_scrap_value,
        });
        // Only a new AddObjectToDeskServerRpc body execution extends the timer.
        self.timer = (self.timer + 6.).clamp(0., 10.);
        Ok(())
    }
    /// Corresponds to original server Update's open-door, idle, nonempty branch only.
    /// No inferred wake, bell strike, delayed audio, or monster decision.
    pub fn advance_wait(
        &mut self,
        authority: Authority<'_>,
        door: ObservedDoor,
        dt: f32,
    ) -> Result<Option<Hook>, Reject> {
        authority.validate(self.visit)?;
        if !matches!(self.stage, Stage::Idle) {
            return Ok(None);
        }
        let active = door.door_open
            && !door.attacking
            && !door.in_grabbing_animation
            && !self.members.is_empty();
        match stock_hook_wait(self.timer, self.source.wait_reset, dt, active)
            .map_err(|_| Reject::InvalidTime)?
        {
            WaitStep::Unchanged => Ok(None),
            WaitStep::Running(t) => {
                self.timer = t;
                Ok(None)
            }
            WaitStep::BeginHookAnimation { reset_to_wait } => {
                let sequence =
                    NonZeroU64::new(self.next_sequence).ok_or(Reject::ExhaustedHookIds)?;
                self.next_sequence = self
                    .next_sequence
                    .checked_add(1)
                    .ok_or(Reject::ExhaustedHookIds)?;
                let hook = Hook {
                    issuer: self.issuer,
                    visit: self.visit,
                    sequence,
                };
                self.stage = Stage::Scheduled(hook);
                self.timer = reset_to_wait;
                Ok(Some(hook))
            }
        }
    }
    /// Bind one observed authored AnimationEvent to one armed roster and commit all balances together.
    /// buying_rate must be current StartOfRound rate observed at callback, not a quote cached on input.
    pub fn pay(
        &mut self,
        authority: Authority<'_>,
        ev: AnimationEvent<'_>,
        buying_rate: f32,
        accounts: &mut Accounts,
    ) -> Result<Receipt, Reject> {
        authority.validate(self.visit)?;
        let hook = match self.stage {
            Stage::Scheduled(hook) if hook == ev.hook => hook,
            Stage::Paid(_) => return Err(Reject::AwaitingPhysicalClearance),
            _ => return Err(Reject::StaleHook),
        };
        if ev.animator_pptr != DESK_ANIMATOR
            || ev.clip_pptr != HOOK_CLIP
            || ev.receiver_pptr != DESK_RECEIVER
            || ev.original_method != SELL_EVENT
            || ev.authored_time_s.to_bits() != SELL_EVENT_S.to_bits()
            || !ev.previous_clip_s.is_finite()
            || !ev.sampled_clip_s.is_finite()
            || !(0. ..SELL_EVENT_S).contains(&ev.previous_clip_s)
            || ev.sampled_clip_s < SELL_EVENT_S
        {
            return Err(Reject::WrongAnimationEvent);
        }
        let raw_sum = self
            .members
            .iter()
            .filter(|m| m.item.scrap || m.item.id == 14)
            .fold(0_i32, |sum, m| sum.wrapping_add(m.actual_value));
        let before = *accounts;
        let (profit, after) = pure_profit_application(raw_sum, buying_rate, before)?;
        let to_despawn = self.members.iter().map(|m| m.instance).collect();
        let receipt = Receipt {
            hook,
            raw_sum,
            buying_rate,
            profit,
            before,
            after,
            to_despawn,
        };
        *accounts = after;
        self.stage = Stage::Paid(hook);
        Ok(receipt)
    }
    /// Explicit source local receipt/delivery acknowledgement. Never inferred from time or rendering.
    pub fn complete_local_clearance(
        &mut self,
        authority: Authority<'_>,
        receipt: Receipt,
        delivered_to_local_host: bool,
    ) -> Result<Cleared, (Reject, Receipt)> {
        if let Err(why) = authority.validate(self.visit) {
            return Err((why, receipt));
        }
        if !delivered_to_local_host
            || !matches!(self.stage, Stage::Paid(h) if h == receipt.hook)
            || !self.members.iter().map(|m| m.instance).eq(receipt.to_despawn.iter().copied())
        {
            return Err((Reject::WrongLocalClearance, receipt));
        }
        self.members.clear();
        self.stage = Stage::Idle;
        Ok(Cleared {
            hook: receipt.hook,
            despawn_if_present: receipt.to_despawn,
        })
    }
}
fn pure_profit_application(
    raw_sum: i32,
    buying_rate: f32,
    before: Accounts,
) -> Result<(i32, Accounts), Reject> {
    if !buying_rate.is_finite() {
        return Err(Reject::UnverifiedRate);
    }
    let paid = raw_sum as f32 * buying_rate;
    // Do not assume .NET JIT/Unity Mono agree on an out-of-range conv.i4. Ordinary authored
    // prices/stock cadence have no dependence on that undefined conversion.
    if !(-2_147_483_648. ..2_147_483_648.).contains(&paid) {
        return Err(Reject::OutsideVerifiedNumericRange);
    }
    let profit = paid as i32;
    Ok((
        profit,
        Accounts {
            group_credits: before.group_credits.wrapping_add(profit),
            quota_fulfilled: before.quota_fulfilled.wrapping_add(profit),
            stats_scrap_value_collected: before.stats_scrap_value_collected.wrapping_add(profit),
        },
    ))
}
