//! Joins two independently verified source kernels. A native game caller
//! must still report the successful original physical placement and actual
//! desk object despawns; this bridge cannot synthesize either.
use super::{CrewObservation, GordionReturn, Result, Source};
use lre_original_company_sale::{Accounts, Authority, Desk, Hook, Instance, Receipt};
use lre_original_runtime::quota::{Clock, Quota};
use lre_original_progress_save::settlement::Settlement;
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Debug)]
pub struct LinkError {
    pub why: String,
    /// Unconsumed on failure: callers can retry *the same* original receipt.
    pub receipt: Receipt,
}

#[derive(Debug)]
pub struct PendingDeskDespawn {
    hook: Hook,
    settlement: Settlement,
    quota_after: Quota,
    stats_after: i32,
}
impl PendingDeskDespawn {
    pub fn source_instances_to_remove_if_present(&self) -> &[Instance] {
        &self.settlement.removed
    }
    pub fn hook(&self) -> Hook {
        self.hook
    }

    /// Requires an observation of each actual original object identity after
    /// clearance, not the number of items on the counter or a timeout.
    pub fn observe_actual_absent(
        self,
        visit: u64,
        observed_absent_in_native_registry: &[Instance],
    ) -> std::result::Result<SettledDeskEconomy, Self> {
        let expected = self.settlement.removed.iter().copied().collect::<BTreeSet<_>>();
        let observed = observed_absent_in_native_registry
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        if visit != self.hook.visit().get()
            || self.settlement.removed.len() != expected.len()
            || observed.len() != observed_absent_in_native_registry.len()
            || observed != expected
        {
            return Err(self);
        }
        Ok(SettledDeskEconomy {
            hook: self.hook,
            settlement: self.settlement,
            quota_after: self.quota_after,
            stats_after: self.stats_after,
        })
    }
}
/// A successful original desk payment and correlated local clearance, with
/// the exact post-payment ledger and no fabricated cents. Cannot be cloned.
#[derive(Debug)]
pub struct SettledDeskEconomy {
    hook: Hook,
    settlement: Settlement,
    quota_after: Quota,
    stats_after: i32,
}
impl SettledDeskEconomy {
    pub fn stats_scrap_value_collected(&self) -> i32 {
        self.stats_after
    }
    pub fn quota(&self) -> Quota {
        self.quota_after
    }
}
pub fn link_original_desk_clearance(
    desk: &mut Desk,
    authority: Authority<'_>,
    receipt: Receipt,
    actual_local_clearance_delivery: bool,
    quota_before_payment: Quota,
    stats_before_payment: i32,
    accounts_now: Accounts,
) -> std::result::Result<PendingDeskDespawn, LinkError> {
    let before = receipt.accounts_before();
    let after = receipt.accounts_after();
    let hook = receipt.hook();
    if authority.visit != hook.visit()
        || quota_before_payment.credits != before.group_credits
        || quota_before_payment.sold != before.quota_fulfilled
        || stats_before_payment != before.stats_scrap_value_collected
        || quota_before_payment.buying_rate.to_bits() != receipt.buying_rate().to_bits()
        || after != accounts_now
    {
        return Err(LinkError {
            why: "wrong original desk visit, rate, or pre/post desk account".into(),
            receipt,
        });
    }
    let raw_value = receipt.raw_sum();
    let rate_bits = receipt.buying_rate().to_bits();
    let paid = receipt.profit();
    let acknowledged = desk
        .complete_local_clearance(authority, receipt, actual_local_clearance_delivery)
        .map_err(|(why, receipt)| LinkError {
            why: format!("{why:?}"),
            receipt,
        })?;
    let mut quota_after = quota_before_payment;
    // Already paid in the original desk source path. Do not add profit again.
    quota_after.credits = after.group_credits;
    quota_after.sold = after.quota_fulfilled;
    Ok(PendingDeskDespawn {
        hook: acknowledged.hook,
        settlement: Settlement {
            visit: hook.visit(),
            sequence: hook.sequence(),
            removed: acknowledged.despawn_if_present,
            raw_value,
            rate_bits,
            paid,
            credits_before: before.group_credits,
            credits_after: after.group_credits,
            quota_before: before.quota_fulfilled,
            quota_after: after.quota_fulfilled,
            collected_before: before.stats_scrap_value_collected,
            collected_after: after.stats_scrap_value_collected,
        },
        quota_after,
        stats_after: after.stats_scrap_value_collected,
    })
}
#[derive(Debug)]
pub struct BeginBoundReturnError {
    pub why: String,
    /// Recoverable: an incorrect visit notification does not discard the paid ledger.
    pub paid: SettledDeskEconomy,
}

impl GordionReturn {
    /// Production-facing option for an already sold and cleared solo desk.
    /// No fallback to a paid clipboard value. Raw observations are for the isolated replay.
    pub fn start_after_verified_desk_clearance(
        source: Arc<Source>,
        observation: CrewObservation,
        clock: Clock,
        paid: SettledDeskEconomy,
    ) -> std::result::Result<Self, BeginBoundReturnError> {
        if observation.visit != paid.hook.visit().get() {
            return Err(BeginBoundReturnError {
                why: "paid receipt belongs to a different Gordion visit".into(),
                paid,
            });
        }
        let mut state =
            match Self::start_after_manual_leave(source, observation, clock, paid.quota_after) {
                Ok(valid) => valid,
                Err(why) => return Err(BeginBoundReturnError { why, paid }),
            };
        state.verified_paid_session_stats = Some(paid.stats_after);
        state.settlement = Some(paid.settlement);
        Ok(state)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MailboxStage {
    Empty,
    AwaitingOriginalLocalDelivery,
    AwaitingNativeAbsence,
    LedgerReady,
}
enum Stored {
    Open,
    Paid {
        receipt: Receipt,
        before: Quota,
        stats_before: i32,
    },
    Clearing(PendingDeskDespawn),
    Ready(SettledDeskEconomy),
}
/// Visit-owned, non-cloneable receipt storage between active frames. It does
/// not tick payment, elapsed animations, hidden despawn, or original saves.
pub struct DeskReceiptMailbox {
    visit: std::num::NonZeroU64,
    last_accepted_sequence: Option<std::num::NonZeroU64>,
    stored: Stored,
}
impl DeskReceiptMailbox {
    pub fn new(visit: std::num::NonZeroU64) -> Self {
        Self {
            visit,
            last_accepted_sequence: None,
            stored: Stored::Open,
        }
    }
    pub fn stage(&self) -> MailboxStage {
        match self.stored {
            Stored::Open => MailboxStage::Empty,
            Stored::Paid { .. } => MailboxStage::AwaitingOriginalLocalDelivery,
            Stored::Clearing(_) => MailboxStage::AwaitingNativeAbsence,
            Stored::Ready(_) => MailboxStage::LedgerReady,
        }
    }
    pub fn store_after_pay(
        &mut self,
        receipt: Receipt,
        before: Quota,
        stats_before: i32,
    ) -> std::result::Result<(), LinkError> {
        let hook = receipt.hook();
        let original = receipt.accounts_before();
        if self.stage() != MailboxStage::Empty
            || hook.visit() != self.visit
            || self
                .last_accepted_sequence
                .is_some_and(|s| hook.sequence() <= s)
            || before.credits != original.group_credits
            || before.sold != original.quota_fulfilled
            || stats_before != original.stats_scrap_value_collected
            || before.buying_rate.to_bits() != receipt.buying_rate().to_bits()
        {
            return Err(LinkError {
                why: "wrong staged original desk receipt; existing one retained".into(),
                receipt,
            });
        }
        self.last_accepted_sequence = Some(hook.sequence());
        self.stored = Stored::Paid {
            receipt,
            before,
            stats_before,
        };
        Ok(())
    }
    pub fn acknowledge_local_desk_frame(
        &mut self,
        desk: &mut Desk,
        auth: Authority<'_>,
        original_receipt_delivered: bool,
        live_accounts: Accounts,
    ) -> Result<()> {
        match std::mem::replace(&mut self.stored, Stored::Open) {
            Stored::Paid {
                receipt,
                before,
                stats_before,
            } => {
                match link_original_desk_clearance(
                    desk,
                    auth,
                    receipt,
                    original_receipt_delivered,
                    before,
                    stats_before,
                    live_accounts,
                ) {
                    Ok(pending) => {
                        self.stored = Stored::Clearing(pending);
                        Ok(())
                    }
                    Err(e) => {
                        self.stored = Stored::Paid {
                            receipt: e.receipt,
                            before,
                            stats_before,
                        };
                        Err(e.why)
                    }
                }
            }
            other => {
                self.stored = other;
                Err("no original desk receipt waiting for local delivery".into())
            }
        }
    }
    pub fn pending_native_despawn_roster(&self) -> Option<&[Instance]> {
        let Stored::Clearing(p) = &self.stored else {
            return None;
        };
        Some(p.source_instances_to_remove_if_present())
    }
    pub fn observe_absent_on_native_frame(
        &mut self,
        visit: u64,
        removed: &[Instance],
    ) -> Result<()> {
        match std::mem::replace(&mut self.stored, Stored::Open) {
            Stored::Clearing(pending) => match pending.observe_actual_absent(visit, removed) {
                Ok(ledger) => {
                    self.stored = Stored::Ready(ledger);
                    Ok(())
                }
                Err(pending) => {
                    self.stored = Stored::Clearing(pending);
                    Err("original paid roster has not actually disappeared".into())
                }
            },
            other => {
                self.stored = other;
                Err("original receipt not yet delivered for cleanup".into())
            }
        }
    }
    pub fn take_settled_ledger(&mut self) -> Option<SettledDeskEconomy> {
        match std::mem::replace(&mut self.stored, Stored::Open) {
            Stored::Ready(ledger) => Some(ledger),
            other => {
                self.stored = other;
                None
            }
        }
    }
}
