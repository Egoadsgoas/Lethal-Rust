//! Run after the writer has exited. The only input from the writer is a QA slot label.
use lre_original_progress_save::{orbit::OrbitSlot, Defaults};
use lre_original_return_orbit_save::OrbitSources;
use serde_json::json;
use std::path::Path;

#[test]
#[ignore = "requires a completed isolated witness in a separate process"]
fn reopens_paid_qa_slot_from_disk() -> Result<(), Box<dyn std::error::Error>> {
    let label = std::env::var("LRE_QA_READ_SLOT")?;
    assert!(label.starts_with("qa-paid-"));
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
    let sources = OrbitSources::load(&assets)?;
    let slot = OrbitSlot::slot(&label)?;
    let revision = slot.revision(&sources.catalog)?;
    let data = serde_json::from_slice(&std::fs::read(assets.join("original-gameplay-serialized.json"))?)?;
    // Only the time basis is used. A missing seed stays None.
    let defaults = Defaults::from_extracted(&data, 0, 0)?;
    let state = revision.read(&sources.catalog, &defaults)?.ok_or("missing saved visit")?;
    assert_eq!(revision.number(), Some(1));
    assert_eq!(state.settlements.len(), 1);
    let receipt = &state.settlements[0];
    assert_eq!(receipt.removed.len(), 1);
    assert_eq!(receipt.credits_before.checked_add(receipt.paid), Some(receipt.credits_after));
    assert_eq!(receipt.quota_before.checked_add(receipt.paid), Some(receipt.quota_after));
    let row = json!({
        "label":label, "revision":revision.number(), "visit":receipt.visit, "receipt":receipt,
        "route":state.route.index, "scene":state.route.scene,
        "credits":state.credits, "sold":state.quota_fulfilled, "target":state.profit_quota,
        "passed":state.quotas_passed, "deadline_s":state.deadline_s,
        "overtime":state.credits.checked_sub(receipt.credits_after).ok_or("bad overtime")?,
    });
    println!("QA_PAID_READ={row}");
    println!("derived remaining time: {} days, {} hours; observed seed: {:?}", state.days_left, state.hours_left, state.optional.seed);
    Ok(())
}
