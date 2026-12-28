//! Durable evidence of a cleared payment. It cannot grant funds or spawn inventory.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::num::NonZeroU64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settlement {
    pub visit: NonZeroU64,
    pub sequence: NonZeroU64,
    pub removed: Vec<NonZeroU64>,
    pub raw_value: i32,
    pub rate_bits: u32,
    pub paid: i32,
    pub credits_before: i32,
    pub credits_after: i32,
    pub quota_before: i32,
    pub quota_after: i32,
    pub collected_before: i32,
    pub collected_after: i32,
}

impl Settlement {
    pub(crate) fn verify(&self) -> Result<()> {
        let ids: BTreeSet<_> = self.removed.iter().collect();
        if self.removed.is_empty() || ids.len() != self.removed.len() {
            return Err("empty or duplicated settlement roster".into());
        }
        let rate = f32::from_bits(self.rate_bits);
        let price = self.raw_value as f32 * rate;
        if !rate.is_finite() || rate < 0.0 || self.raw_value < 0
            || !(0.0..2147483648.0).contains(&price) || price as i32 != self.paid
        {
            return Err("inconsistent receipt value or rate".into());
        }
        for (old, new) in [
            (self.credits_before, self.credits_after),
            (self.quota_before, self.quota_after),
            (self.collected_before, self.collected_after),
        ] {
            if old < 0 || old.checked_add(self.paid) != Some(new) {
                return Err("inconsistent settlement account delta".into());
            }
        }
        Ok(())
    }
}

/// The net bonus is the observed change on delivery, not a quoted or recomputed bonus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ReturnAdjustment {
    Unchanged,
    QuotaApplied { net_bonus: i32, new_target: i32, completed: i32 },
}
