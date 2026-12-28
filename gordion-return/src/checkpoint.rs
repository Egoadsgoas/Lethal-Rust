//! Persist the final host state, without replaying the sale or the quota payment.
use super::{Result, StableGordionOrbit};
use lre_original_progress_save::{
    orbit::{Boundary, Gate, Observed, OptionalOriginal, OrbitSlot, Prepared, Revision},
    settlement::Settlement,
};
use lre_original_return_orbit_save::OrbitSources;

impl StableGordionOrbit {
    pub fn cleared_payment(&self) -> Option<&Settlement> {
        self.settlement.as_ref()
    }

    /// The caller retains the revision read before this visit, and retries
    /// the identical Prepared value on an uncertain I/O result.
    pub fn prepare_paid_save(
        &self,
        sources: &OrbitSources,
        slot: &OrbitSlot,
        revision: &Revision,
    ) -> Result<Prepared> {
        let payment = self.cleared_payment().ok_or("no verified cleared payment")?;
        let ship = self.ship_ready;
        if payment.visit.get() != self.visit || ship.visit != self.visit
            || self.sale_stats != Some(payment.collected_after)
        {
            return Err("unrelated settlement at return".into());
        }
        let route = sources.catalog.route(self.route.route_index)?;
        if route.asset != self.route.level_asset_ref
            || route.scene != self.route.scene_name
            || route.serialized_level_id != self.route.serialized_level_id
        {
            return Err("paid return route changed".into());
        }
        // Host, non-challenge and completed return are invariants of the sealed
        // token. In-flight values come from the last accepted ship observation.
        let observed = Observed {
            gate: Gate {
                boundary: Boundary::ShipReadyAfterReviveAutosave,
                host: true,
                challenge: false,
                in_ship_phase: true,
                ship_landed: ship.loaded_scene7_on_gpu_or_physics,
                travelling: false,
                loading_level: ship.source_scene_count != 1,
                dungeon_generating: ship.dungeon_generating,
                route_or_credit_delivery_pending: ship.route_or_credit_delivery_pending,
            },
            game_version: sources.game_version(),
            level_index: route.index,
            current_level_asset: route.asset.clone(),
            credits: self.quota.credits,
            quota_fulfilled: self.quota.sold,
            quotas_passed: self.quota.fulfilled_count,
            profit_quota: self.quota.target,
            deadline_s: self.quota.time_left,
            optional: OptionalOriginal::default(),
        };
        slot.prepare_settled(&sources.catalog, revision, &observed, payment, self.adjustment)
    }
}
