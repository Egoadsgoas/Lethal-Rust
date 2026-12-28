//! Rust-only stable host orbit checkpoints. No invoking Unity, ES3, or original saves.
use crate::{restore, save, store::Store, Defaults, Progress, Quota, Result, SaveCase, Terminal};
use crate::settlement::{ReturnAdjustment, Settlement};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: u32 = 1;
const SETTLED_SCHEMA: u32 = 2; // Early QA slots, read without inventing a bonus.
const RECONCILED_SCHEMA: u32 = 3;
const CARGO_SCHEMA: u32 = 4;
/// Deliberate native improvement; reject excess instead of truncating the ship.
pub const SHIP_CARGO_LIMIT: usize = 256;
const MAGIC: &str = "LRE.StableHostOrbit";
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// StartOfRound.levels index, the original CurrentPlanetID slot value.
    pub index: i32,
    /// SelectableLevel.levelID can differ; never use it as an array index.
    pub serialized_level_id: i32,
    pub asset: String,
    pub scene: String,
}
#[derive(Clone, Debug)]
pub struct RouteCatalog(Vec<Route>);
impl RouteCatalog {
    /// OriginalGameplay stores SelectableLevel fields, OriginalSpawn owns ordered
    /// StartOfRound.levels pointers. No route string guessing or scene-ID sorting.
    pub fn from_extracted(gameplay: &Value, spawn: &Value) -> Result<Self> {
        if gameplay["schema"] != 1 || spawn["schema"] != 1 {
            return Err("unsupported original orbital route contract".into());
        }
        let start = spawn["classes"]["StartOfRound"]
            .as_array()
            .ok_or("missing original StartOfRound")?;
        if start.len() != 1 || start[0]["id"] != "level3:6899" {
            return Err("unexpected original StartOfRound asset".into());
        }
        let order = start[0]["fields"]["levels"]
            .as_array()
            .ok_or("missing original levels array")?;
        let source = gameplay["classes"]["SelectableLevel"]
            .as_array()
            .ok_or("missing original SelectableLevel rows")?;
        if order.is_empty() || order.len() > 128 {
            return Err("unreviewed size of the original orbit table".into());
        }
        let mut ids = BTreeMap::new();
        for row in source {
            let id = row["id"]
                .as_str()
                .ok_or("invalid original SelectableLevel PPtr")?;
            if ids.insert(id, row).is_some() {
                return Err("duplicate original SelectableLevel PPtr".into());
            }
        }
        let mut seen = BTreeSet::new();
        let routes = order
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let id = row["ref"]
                    .as_str()
                    .ok_or("unresolved StartOfRound level pointer")?;
                if !seen.insert(id) {
                    return Err("ambiguous original StartOfRound level order".into());
                }
                let lev = &ids.get(id).ok_or("missing original orbit choice")?["fields"];
                let scene = lev["sceneName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("unresolved original route scene")?;
                let serialized_level_id = lev["levelID"]
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                    .ok_or("original SelectableLevel is missing its serialized ID")?;
                Ok(Route {
                    index: i as i32,
                    serialized_level_id,
                    asset: id.into(),
                    scene: scene.into(),
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self(routes))
    }
    pub fn route(&self, index: i32) -> Result<&Route> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.0.get(i))
            .ok_or_else(|| "invalid original CurrentPlanetID index".into())
    }
    pub fn routes(&self) -> &[Route] {
        &self.0
    }
    fn check(&self, index: i32, asset: &str) -> Result<&Route> {
        let route = self.route(index)?;
        if route.asset != asset {
            return Err("original route index does not match observed SelectableLevel PPtr".into());
        }
        Ok(route)
    }
}

/// Caller must directly observe the chosen original lifecycle callback.
/// These aren't native RPCs and no in-ship state is advanced by this crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boundary {
    HostDisconnectBeforeReset,
    ShipReadyAfterReviveAutosave,
    ShipReadyAfterFiringResetAutosave,
}
/// These guards must come from the same authoritative snapshot as economics and route.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    pub boundary: Boundary,
    pub host: bool,
    pub challenge: bool,
    pub in_ship_phase: bool,
    pub ship_landed: bool,
    pub travelling: bool,
    pub loading_level: bool,
    pub dungeon_generating: bool,
    /// Additional conservative port guard: an incompletely applied route is never persisted.
    pub route_or_credit_delivery_pending: bool,
}
impl Gate {
    fn verify(self) -> Result<()> {
        if !self.host || self.challenge {
            return Err("native orbit progress needs the non-challenge host".into());
        }
        if !self.in_ship_phase
            || self.ship_landed
            || self.travelling
            || self.loading_level
            || self.dungeon_generating
        {
            return Err("native orbit progress needs original inShipPhase and no level load or dungeon generation".into());
        }
        if self.route_or_credit_delivery_pending {
            return Err(
                "native orbit progress waits for authoritative terminal/route delivery".into(),
            );
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OptionalOriginal {
    pub seed: Option<i32>,
    pub shown_ad: Option<bool>,
    pub story_logs: Option<Vec<i32>>,
    pub enemy_scans: Option<Vec<i32>>,
    pub warranty_ticket: Option<bool>,
}
#[derive(Clone, Debug)]
pub struct Observed {
    pub gate: Gate,
    pub game_version: i32,
    pub level_index: i32,
    pub current_level_asset: String,
    pub credits: i32,
    pub quota_fulfilled: i32,
    pub quotas_passed: i32,
    pub profit_quota: i32,
    pub deadline_s: f32,
    pub optional: OptionalOriginal,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Keys {
    #[serde(rename = "FileGameVers")]
    first_game_version: i32,
    #[serde(rename = "CurrentPlanetID")]
    level_idx: i32,
    #[serde(rename = "GroupCredits")]
    credits: i32,
    #[serde(rename = "QuotaFulfilled")]
    quota_fulfilled: i32,
    #[serde(rename = "QuotasPassed")]
    quotas_passed: i32,
    #[serde(rename = "ProfitQuota")]
    profit_quota: i32,
    #[serde(rename = "DeadlineTime")]
    deadline_s: i32,
    #[serde(
        rename = "RandomSeed",
        default,
        deserialize_with = "non_null_optional",
        skip_serializing_if = "Option::is_none"
    )]
    seed: Option<i32>,
    #[serde(
        rename = "ShownAdThisQuota",
        default,
        deserialize_with = "non_null_optional",
        skip_serializing_if = "Option::is_none"
    )]
    shown_ad: Option<bool>,
    #[serde(
        rename = "StoryLogs",
        default,
        deserialize_with = "non_null_optional",
        skip_serializing_if = "Option::is_none"
    )]
    story_logs: Option<Vec<i32>>,
    #[serde(
        rename = "EnemyScans",
        default,
        deserialize_with = "non_null_optional",
        skip_serializing_if = "Option::is_none"
    )]
    enemy_scans: Option<Vec<i32>>,
    #[serde(
        rename = "VehicleWarrantyTicket",
        default,
        deserialize_with = "non_null_optional",
        skip_serializing_if = "Option::is_none"
    )]
    warranty_ticket: Option<bool>,
}
fn non_null_optional<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
impl Keys {
    fn logical(&self) -> Result<Progress> {
        let v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let keys = serde_json::from_value(v).map_err(|e| e.to_string())?;
        Ok(Progress { schema: 1, keys })
    }
    fn maybe(&self) -> OptionalOriginal {
        OptionalOriginal {
            seed: self.seed,
            shown_ad: self.shown_ad,
            story_logs: self.story_logs.clone(),
            enemy_scans: self.enemy_scans.clone(),
            warranty_ticket: self.warranty_ticket,
        }
    }
    fn verify(&self) -> Result<()> {
        if self.first_game_version <= 0
            || self.credits < 0
            || self.quota_fulfilled < 0
            || self.quotas_passed < 0
            || self.profit_quota <= 0
            || !(0..=99999).contains(&self.deadline_s)
        {
            return Err("native orbit progress contains malformed economy values".into());
        }
        for list in [&self.story_logs, &self.enemy_scans].into_iter().flatten() {
            if list.is_empty() || list.len() > 4096 || list.iter().any(|&v| v < 0) {
                return Err(
                    "native orbit checkpoint contains an unsupported terminal ID list".into(),
                );
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct PaidRevision {
    revision: u64,
    visit: std::num::NonZeroU64,
    adjustment: ReturnAdjustment,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ShipItem {
    pub id:u64,
    pub source_item:String,
    pub scrap_value:Option<i32>,
    pub ship_position:[f64;3],
    pub ship_rotation:[f64;4],
    pub battery_charge:Option<f32>,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ShipCargo {
    pub next_instance:u64,
    pub items:Vec<ShipItem>,
}
impl ShipCargo {
    fn verify(&self,settlements:&[Settlement])->Result<()> {
        if self.items.len()>SHIP_CARGO_LIMIT || self.next_instance<1{return Err("unsupported ship cargo count or exhausted identity".into());}
        let sold:BTreeSet<_>=settlements.iter().flat_map(|x|x.removed.iter().map(|id|id.get())).collect();
        if sold.iter().any(|id|*id>=self.next_instance){return Err("next ship item identity would reuse a sold identity".into());}
        let mut ids=BTreeSet::new();
        for row in &self.items{
            if row.id==0||row.id>=self.next_instance||sold.contains(&row.id)||!ids.insert(row.id)
                || row.ship_position.iter().any(|x|!x.is_finite()||x.abs()>64.)
                || row.ship_rotation.iter().any(|x|!x.is_finite())
                || (row.ship_rotation.iter().map(|x|x*x).sum::<f64>()-1.).abs()>1e-4{
                return Err("invalid or duplicate placed ship item".into());
            }
            match row.source_item.as_str(){
                "sharedassets1.assets:17510"|"sharedassets1.assets:17517" if row.scrap_value.is_none()
                    && row.battery_charge.is_some_and(|x|x.is_finite()&&(0.0..=1.0).contains(&x))=>{},
                "sharedassets1.assets:17515" if row.scrap_value==Some(80)&&row.battery_charge.is_none()=>{},
                _=>return Err("unsupported/corrupt ship item source or item-specific data".into()),
            }
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Record {
    kind: String,
    schema: u32,
    revision: u64,
    /// Rust-only identity guard; game logical CurrentPlanetID remains an integer.
    route_asset: String,
    keys: Keys,
    // Preserve the v1 envelope byte layout for slots without a payment.
    #[serde(default, deserialize_with = "non_null_optional", skip_serializing_if = "Option::is_none")]
    settlements: Option<Vec<Settlement>>,
    #[serde(default, deserialize_with = "non_null_optional", skip_serializing_if = "Option::is_none")]
    paid_revision: Option<PaidRevision>,
    #[serde(default, deserialize_with = "non_null_optional", skip_serializing_if="Option::is_none")]
    cargo:Option<ShipCargo>,
}
impl Record {
    fn verify(&self, catalog: &RouteCatalog) -> Result<()> {
        let schema = match (&self.settlements, &self.paid_revision) {
            (None, None) => SCHEMA,
            (Some(_), None) => SETTLED_SCHEMA,
            (Some(_), Some(_)) => RECONCILED_SCHEMA,
            (None, Some(_)) => return Err("paid revision without receipt".into()),
        };
        let schema=if let Some(cargo)=&self.cargo {
            cargo.verify(self.settlements.as_deref().unwrap_or(&[]))?;
            CARGO_SCHEMA
        }else{schema};
        if self.kind != MAGIC || self.schema != schema || self.revision == 0 {
            return Err("not a supported Rust stable host orbit checkpoint".into());
        }
        if let Some(rows) = &self.settlements {
            if rows.is_empty() || rows.len() as u64 > self.revision {
                return Err("invalid orbit receipt count".into());
            }
            let mut visits = BTreeSet::new();
            for row in rows {
                row.verify()?;
                if !visits.insert(row.visit) {
                    return Err("already settled visit in orbit record".into());
                }
            }
        }
        if let Some(paid) = &self.paid_revision {
            let history = self.settlements.as_deref().ok_or("missing receipt history")?;
            let receipt = history.last().ok_or("missing paid receipt")?;
            if paid.visit != receipt.visit || paid.revision > self.revision
                || paid.revision < history.len() as u64
            {
                return Err("invalid payment revision or visit".into());
            }
            // Later ordinary saves may spend credits. Never reapply a past settlement.
            let (credits, fulfilled) = match paid.adjustment {
                ReturnAdjustment::Unchanged => (receipt.credits_after, receipt.quota_after),
                ReturnAdjustment::QuotaApplied { net_bonus, new_target, completed } => {
                    if net_bonus < 0 || new_target <= 0 || completed <= 0 {
                        return Err("invalid applied quota adjustment".into());
                    }
                    if self.revision == paid.revision &&
                        (self.keys.profit_quota != new_target || self.keys.quotas_passed != completed)
                    {
                        return Err("applied quota does not match settlement".into());
                    }
                    (receipt.credits_after.checked_add(net_bonus).ok_or("credit overflow")?, 0)
                }
            };
            if self.revision == paid.revision &&
                (self.keys.credits != credits || self.keys.quota_fulfilled != fulfilled)
            {
                return Err("orbit accounts do not match settlement".into());
            }
        }
        self.keys.verify()?;
        catalog.check(self.keys.level_idx, &self.route_asset)?;
        Ok(())
    }
    fn decode(b: &[u8], catalog: &RouteCatalog) -> Result<Self> {
        let p: Self = serde_json::from_slice(b)
            .map_err(|e| format!("unreadable Rust orbit checkpoint: {e}"))?;
        p.verify(catalog)?;
        Ok(p)
    }
}
#[derive(Debug)]
pub struct OrbitSlot {
    name: String,
    store: Store,
}
#[derive(Clone, Debug)]
pub struct Revision {
    slot: String,
    record: Option<Record>,
}
impl Revision {
    pub fn number(&self) -> Option<u64> {
        self.record.as_ref().map(|v| v.revision)
    }
    /// None means no local slot exists (not "a new game defaults to a guessed planet").
    pub fn read(&self, catalog: &RouteCatalog, time_basis: &Defaults) -> Result<Option<Resume>> {
        let Some(v) = &self.record else {
            return Ok(None);
        };
        let route = catalog.check(v.keys.level_idx, &v.route_asset)?.clone();
        let t = restore(&v.keys.logical()?, time_basis)?;
        Ok(Some(Resume {
            route,
            credits: t.credits,
            quota_fulfilled: t.fulfilled,
            quotas_passed: t.passed,
            profit_quota: t.target,
            deadline_s: v.keys.deadline_s,
            days_left: t.days_left,
            hours_left: t.hours_left,
            optional: v.keys.maybe(),
            settlements: v.settlements.clone().unwrap_or_default(),
            cargo:v.cargo.clone(),
        }))
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Resume {
    pub route: Route,
    pub credits: i32,
    pub quota_fulfilled: i32,
    pub quotas_passed: i32,
    pub profit_quota: i32,
    pub deadline_s: i32,
    pub days_left: i32,
    pub hours_left: i32,
    /// Receipts are for reconciliation only. The restored balance already includes payments.
    pub settlements: Vec<Settlement>,
    pub cargo:Option<ShipCargo>,
    /// None remains unknown. Save-applying code must not replace an unknown field with zeros.
    pub optional: OptionalOriginal,
}
#[derive(Clone, Debug)]
pub struct Prepared {
    slot: String,
    base: Option<Record>,
    desired: Record,
    changed: bool,
    pub boundary: Boundary,
    new_cargo:bool,
}
impl Prepared{
    /// The caller has physically verified all retained items in this return.
    /// No implicit carry-forward of an older cargo list.
    pub fn with_ship_cargo(mut self,cargo:ShipCargo)->Result<Self>{
        if self.boundary!=Boundary::ShipReadyAfterReviveAutosave{
            return Err("cargo snapshot requires a sealed ship-ready orbit revision".into());
        }
        cargo.verify(self.desired.settlements.as_deref().unwrap_or(&[]))?;
        let cargo_changed=self.base.as_ref().and_then(|b|b.cargo.as_ref())!=Some(&cargo);
        if cargo_changed&&!self.changed{
            self.changed=true;self.desired.revision=self.desired.revision.checked_add(1).ok_or("Rust cargo revision overflow")?;
        }
        self.desired.cargo=Some(cargo); self.desired.schema=CARGO_SCHEMA;self.new_cargo=true;
        Ok(self)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Commit {
    Written { revision: u64 },
    AlreadyCommitted { revision: u64 },
    Unchanged { revision: u64 },
    Conflict { current: Option<u64> },
}

impl OrbitSlot {
    /// Logical label only. Lowercase avoids ambiguous Windows aliases. Generic
    /// Store::slot refuses the reserved namespace so it cannot overwrite this format.
    pub fn slot(name: &str) -> Result<Self> {
        let ascii = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        if name.is_empty()
            || name.len() > 28
            || !name.bytes().all(|b| ascii(b) || b == b'-' || b == b'_')
            || !name.as_bytes().first().is_some_and(|&b| ascii(b))
            || !name.as_bytes().last().is_some_and(|&b| ascii(b))
        {
            return Err("invalid Rust orbit slot label (not a filesystem path)".into());
        }
        Ok(Self {
            name: name.into(),
            store: Store::orbit_slot(name)?,
        })
    }
    pub fn selected_campaign(port_root:&std::path::Path,name:&str)->Result<Self>{
        Ok(Self {name:name.into(),store:Store::campaign_slot(port_root,name)?})
    }
    pub fn revision(&self, catalog: &RouteCatalog) -> Result<Revision> {
        let record = self
            .store
            .load_raw()?
            .as_deref()
            .map(|b| Record::decode(b, catalog))
            .transpose()?;
        Ok(Revision {
            slot: self.name.clone(),
            record,
        })
    }
    /// Reuse the audited original logical SaveGameValues planner, while taking
    /// only the exact stable orbit fields actually observed by the current port.
    /// No default item, vehicle, stats or mold state can leak from these trials.
    pub fn prepare(
        &self,
        catalog: &RouteCatalog,
        expected: &Revision,
        observed: &Observed,
    ) -> Result<Prepared> {
        self.prepare_inner(catalog, expected, observed, None)
    }

    /// Append the terminal receipt of a verified visit to the same CAS write as the
    /// post-return balances. A retry must reuse Prepared, never rebase the old receipt.
    pub fn prepare_settled(
        &self,
        catalog: &RouteCatalog,
        expected: &Revision,
        observed: &Observed,
        receipt: &Settlement,
        adjustment: ReturnAdjustment,
    ) -> Result<Prepared> {
        if observed.gate.boundary != Boundary::ShipReadyAfterReviveAutosave {
            return Err("payment requires a completed return".into());
        }
        receipt.verify()?;
        self.prepare_inner(catalog, expected, observed, Some((receipt, adjustment)))
    }

    fn prepare_inner(
        &self,
        catalog: &RouteCatalog,
        expected: &Revision,
        observed: &Observed,
        settlement: Option<(&Settlement, ReturnAdjustment)>,
    ) -> Result<Prepared> {
        if self.name != expected.slot {
            return Err("native revision belongs to another slot".into());
        }
        let gate = observed.gate;
        gate.verify()?;
        if observed.game_version <= 0 {
            return Err("nonpositive observed original game version".into());
        }
        catalog.check(observed.level_index, &observed.current_level_asset)?;
        let base = expected.record.as_ref();
        if let Some(record) = base {
            record.verify(catalog)?;
        }
        let prior = base
            .map(|v| v.keys.logical())
            .transpose()?
            .unwrap_or_default();
        let previous_optional = base.map(|v| v.keys.maybe()).unwrap_or_default();
        let new_o = &observed.optional;
        let c = SaveCase {
            host: gate.host,
            challenge: gate.challenge,
            in_ship_phase: gate.in_ship_phase,
            loading_level: gate.loading_level,
            dungeon_generating: gate.dungeon_generating,
            game_version: observed.game_version,
            current_level_idx: observed.level_index,
            seed: new_o.seed.or(previous_optional.seed).unwrap_or_default(),
            quota: Quota {
                fulfilled: observed.quota_fulfilled,
                passed: observed.quotas_passed,
                target: observed.profit_quota,
                deadline: observed.deadline_s,
                shown_ad: new_o
                    .shown_ad
                    .or(previous_optional.shown_ad)
                    .unwrap_or_default(),
                ..Default::default()
            },
            terminal: Some(Terminal {
                credits: observed.credits,
                story: new_o.story_logs.clone().unwrap_or_default(),
                scans: new_o.enemy_scans.clone().unwrap_or_default(),
                warranty: new_o
                    .warranty_ticket
                    .or(previous_optional.warranty_ticket)
                    .unwrap_or_default(),
            }),
            ..Default::default()
        };
        let planned = save(&prior, &Progress::default(), &c)?.main;
        fn need<T: serde::de::DeserializeOwned>(p: &Progress, k: &str) -> Result<T> {
            p.get(k)?
                .ok_or_else(|| format!("source plan did not write original orbit key {k}"))
        }
        let keys = Keys {
            first_game_version: need(&planned, "FileGameVers")?,
            level_idx: need(&planned, "CurrentPlanetID")?,
            credits: need(&planned, "GroupCredits")?,
            quota_fulfilled: need(&planned, "QuotaFulfilled")?,
            quotas_passed: need(&planned, "QuotasPassed")?,
            profit_quota: need(&planned, "ProfitQuota")?,
            deadline_s: need(&planned, "DeadlineTime")?,
            seed: new_o
                .seed
                .or(previous_optional.seed)
                .map(|_| need(&planned, "RandomSeed"))
                .transpose()?,
            shown_ad: new_o
                .shown_ad
                .or(previous_optional.shown_ad)
                .map(|_| need(&planned, "ShownAdThisQuota"))
                .transpose()?,
            story_logs: planned.get("StoryLogs")?,
            enemy_scans: planned.get("EnemyScans")?,
            warranty_ticket: new_o
                .warranty_ticket
                .or(previous_optional.warranty_ticket)
                .map(|_| need(&planned, "VehicleWarrantyTicket"))
                .transpose()?,
        };
        keys.verify()?;
        let mut settlements = base.and_then(|r| r.settlements.clone());
        if let Some((receipt, _)) = settlement {
            let history = settlements.get_or_insert_with(Vec::new);
            if history.iter().any(|r| r.visit == receipt.visit) {
                return Err("visit already settled in this slot".into());
            }
            history.push(receipt.clone());
        }
        let changed = settlement.is_some()
            || !base.is_some_and(|r| r.keys == keys && r.route_asset == observed.current_level_asset);
        let prior_number = expected.number().unwrap_or(0);
        let next = if changed {
            prior_number
                .checked_add(1)
                .ok_or("Rust native orbit revision overflow")?
        } else {
            prior_number
        };
        let paid_revision = match settlement {
            Some((receipt, adjustment)) => Some(PaidRevision {
                revision: next,
                visit: receipt.visit,
                adjustment,
            }),
            None => base.and_then(|r| r.paid_revision.clone()),
        };
        let desired = Record {
            kind: MAGIC.into(),
            schema: if paid_revision.is_some() { RECONCILED_SCHEMA }
                else if settlements.is_some() { SETTLED_SCHEMA } else { SCHEMA },
            paid_revision,
            settlements,
            cargo:None,
            revision: next,
            route_asset: observed.current_level_asset.clone(),
            keys,
        };
        desired.verify(catalog)?;
        Ok(Prepared {
            slot: self.name.clone(),
            base: expected.record.clone(),
            desired,
            changed,
            boundary: gate.boundary,
            new_cargo:false,
        })
    }
    /// Commit under exclusive lock, with idempotent retry of the same prepared
    /// immutable payload. A later host snapshot always wins over a stale one.
    pub fn commit(&self, catalog: &RouteCatalog, p: &Prepared) -> Result<Commit> {
        if p.slot != self.name {
            return Err("prepared Rust orbit save belongs to another slot".into());
        }
        if p.base.as_ref().is_some_and(|b|b.cargo.is_some()) && !p.new_cargo{
            return Err("refusing to overwrite saved ship cargo without a fresh physical snapshot".into());
        }
        p.desired.verify(catalog)?;
        self.store.update_raw(|old| {
            let current = old.map(|b| Record::decode(b, catalog)).transpose()?;
            if current.as_ref() == Some(&p.desired) {
                let revision = p.desired.revision;
                return Ok((
                    None,
                    if p.changed {
                        Commit::AlreadyCommitted { revision }
                    } else {
                        Commit::Unchanged { revision }
                    },
                ));
            }
            if current != p.base {
                return Ok((
                    None,
                    Commit::Conflict {
                        current: current.as_ref().map(|v| v.revision),
                    },
                ));
            }
            if !p.changed {
                return Err("missing native orbit state for unchanged checkpoint".into());
            }
            let bytes = serde_json::to_vec_pretty(&p.desired).map_err(|e| e.to_string())?;
            Ok((
                Some(bytes),
                Commit::Written {
                    revision: p.desired.revision,
                },
            ))
        })
    }
}
