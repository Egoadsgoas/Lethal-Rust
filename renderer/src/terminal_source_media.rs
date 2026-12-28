//! Source-backed terminal node audio for a standalone local player; not a networking implementation.
use lre_original_audio::cues::{CueBank, NodeAudio, ShopAudio};
use std::path::Path;
type Result<T> = std::result::Result<T, String>;

pub struct TerminalMedia {
    pub(crate) bank: CueBank,
    ledger: ShopAudio,
}

impl TerminalMedia {
    /// Returns None for an export or a QA root without the opt-in local source manifests.
    pub fn load(root: &Path) -> Result<Option<Self>> {
        let local = root.join("audio-port").join("private");
        let manifest = local.join("cues-manifest.json");
        if !manifest.try_exists().map_err(|e| e.to_string())? {
            return Ok(None);
        }
        for path in [root.join("audio-port"), local.clone(), manifest, local.join("audio-manifest.json")] {
            let metadata = path.symlink_metadata().map_err(|e| e.to_string())?;
            if metadata.is_symlink() { return Err("terminal media symlink".into()); }
            #[cfg(windows)] {
                use std::os::windows::fs::MetadataExt;
                if metadata.file_attributes() & 0x400 != 0 { return Err("terminal media reparse point".into()); }
            }
        }
        Ok(Some(Self { bank: CueBank::load(&local)?, ledger: ShopAudio::default() }))
    }
    /// Only call after a node was really presented. Immediate receipt is correct for this
    /// in-process single-player recipient; network clients must wait for actual RPC delivery.
    pub fn present_local(&mut self, generation: u64, node: &str) -> Result<Option<&'static str>> {
        let intent = self.ledger.node_loaded(&self.bank, generation, node, None)?;
        let NodeAudio::WaitForDelivery {transition, index} = intent else { return Ok(None) };
        let observed = self.ledger.deliver(&self.bank, transition, index, true, None)?;
        Ok(match observed.filter(|c| c.available_locally).as_ref().map(|c| (index, c.clip.as_str())) {
            Some((0,"sharedassets3.assets:1781")) => Some("terminal.source.synced0"),
            Some((1,"sharedassets3.assets:1707")) => Some("terminal.source.synced1"),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verify_local_node_delivery_and_duplicate_control() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut t = TerminalMedia::load(root).unwrap().expect("private cue manifest is needed for this parity test");
        assert_eq!(t.present_local(1, "sharedassets3.assets:34815").unwrap(), None); // Pending buyFlash.
        assert_eq!(t.present_local(2, "sharedassets3.assets:34816").unwrap(), Some("terminal.source.synced0"));
        assert_eq!(t.present_local(2, "sharedassets3.assets:34816").unwrap(), None); // Retransmission.
        assert_eq!(t.present_local(3, "sharedassets3.assets:34790").unwrap(), Some("terminal.source.synced1"));
        assert_eq!(t.present_local(4, "sharedassets3.assets:34565").unwrap(), None); // Known node but no local sample.
        assert_eq!(t.present_local(1, "sharedassets3.assets:34816").unwrap(), None); // Stale transaction.
    }
}
