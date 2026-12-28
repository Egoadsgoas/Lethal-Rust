//! Bound source ItemDropship animation cursor. Collision/render consumers must both use this sample.
//! A requested frame by itself does not acknowledge the original landed event or instantiate cargo.
use super::{check, source::json_file, Path, F};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SupplyAnimation {
    IdleGone = 0,
    Landing = 1,
    Opening = 2,
    Leaving = 3,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct SupplyClip {
    pub source_ref: &'static str,
    pub name: &'static str,
    end: f32,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct SupplySample {
    pub clip: SupplyClip,
    pub seconds: f32,
    pub crosses_landed_event: bool,
}
pub(crate) struct SupplyPlayback {
    clips: [SupplyClip; 4],
    landed_event: f32,
    state: SupplyAnimation,
    committed: f32,
}
fn scalar(row: &Value, field: &str) -> F<f32> {
    row[field]
        .as_f64()
        .map(|x| x as f32)
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("missing finite ItemShip {field}").into())
}
impl SupplyPlayback {
    pub fn load(original_assets: &Path) -> F<Self> {
        let j = json_file(&original_assets.join("original-ship-mission.json"))?;
        let source = &j["classes"]["ItemDropship"][0];
        let trigger = &source["triggers"][0];
        let binding = &trigger["events"][0];
        let animator = &source["attached_animators"][0];
        check(
            source["id"] == "level4:4982"
                && source["object_id"] == "level4:108"
                && source["fields"]["shipAnimator"]["ref"] == "level4:4831"
                && source["fields"]["triggerScript"]["ref"] == "level4:4961"
                && trigger["id"] == "level4:4961"
                && trigger["fields"]["holdInteraction"] == 0
                && binding["method"] == "TryOpeningShip"
                && binding["target"]["ref"] == "level4:4982"
                && animator["id"] == "level4:4831"
                && animator["controller_id"] == "sharedassets4.assets:180",
            "source ItemDropship trigger/animator binding mismatch",
        )?;
        let rows = animator["clips"]
            .as_array()
            .ok_or("no original ItemShip clips")?;
        let mut clips = Vec::new();
        let mut landed_event = None;
        for (i, (name, source_ref)) in [
            ("ItemShipIdleGone", "sharedassets4.assets:151"),
            ("ItemShipLand", "sharedassets4.assets:152"),
            ("ItemShipOpenDoors", "sharedassets4.assets:154"),
            ("ItemShipLeave", "sharedassets4.assets:153"),
        ]
        .into_iter()
        .enumerate()
        {
            let item = rows
                .iter()
                .find(|r| r["name"] == name && r["id"] == source_ref)
                .ok_or("source ItemDropship clip mismatch")?;
            let end = scalar(item, "stop")?;
            check(
                scalar(item, "start")? == 0. && end > 0. && end <= 15.,
                "invalid source ItemShip range",
            )?;
            check(
                rows.iter()
                    .filter(|r| r["name"] == name || r["id"] == source_ref)
                    .count()
                    == 1,
                "duplicate ItemDropship clip binding",
            )?;
            if i == SupplyAnimation::Landing as usize {
                let mut events = item["events"]
                    .as_array()
                    .ok_or("missing ItemShip events")?
                    .iter()
                    .filter(|r| r["functionName"] == "ShipLandedAnimationEvent");
                let t = scalar(events.next().ok_or("missing source landing event")?, "time")?;
                check(
                    events.next().is_none() && t > 0. && t < end,
                    "invalid authoritative ItemShipLand event",
                )?;
                landed_event = Some(t);
            }
            clips.push(SupplyClip {
                source_ref,
                name,
                end,
            });
        }
        Ok(Self {
            clips: clips
                .try_into()
                .map_err(|_| "missing clipped ItemShip content")?,
            landed_event: landed_event.ok_or("no original ItemShipLand timestamp")?,
            state: SupplyAnimation::IdleGone,
            committed: 0.,
        })
    }
    pub fn committed(&self) -> SupplySample {
        SupplySample {
            clip: self.clips[self.state as usize],
            seconds: self.committed,
            crosses_landed_event: false,
        }
    }
    /// Map elapsed simulation time to a source cursor without acknowledging a
    /// pose. Arrival is the clip's callback, while opening ends at the last pose.
    pub fn native_target_seconds(&self, elapsed: f64) -> Option<f32> {
        let end = self.clips[self.state as usize].end;
        let source_seconds = match self.state {
            SupplyAnimation::Landing => elapsed * f64::from(self.landed_event) / 3.0,
            SupplyAnimation::Opening => elapsed * f64::from(end) / 0.5,
            SupplyAnimation::IdleGone | SupplyAnimation::Leaving => return None,
        };
        Some((source_seconds as f32).min(end))
    }
    pub fn begin(&mut self, next: SupplyAnimation) -> F<SupplySample> {
        let allowed = match (self.state, next) {
            (SupplyAnimation::IdleGone, SupplyAnimation::Landing) => true,
            (SupplyAnimation::Landing, SupplyAnimation::Opening | SupplyAnimation::Leaving) => {
                self.committed >= self.landed_event
            }
            (SupplyAnimation::Opening, SupplyAnimation::Leaving) => true,
            (SupplyAnimation::Leaving, SupplyAnimation::IdleGone) => {
                self.committed >= self.clips[self.state as usize].end
            }
            _ => false,
        };
        check(allowed, "unsourced ItemShip animator switch")?;
        self.state = next;
        self.committed = 0.;
        Ok(self.committed())
    }
    /// Candidate must go through geometry consumers before updating the logical event.
    pub fn sample(&self, dt: f32) -> F<SupplySample> {
        check(
            dt.is_finite() && (0.0..=0.25).contains(&dt),
            "invalid ItemShip advance delta",
        )?;
        let clip = self.clips[self.state as usize];
        let seconds = (self.committed + dt).min(clip.end);
        let crosses_landed_event = self.state == SupplyAnimation::Landing
            && self.committed < self.landed_event
            && seconds >= self.landed_event;
        Ok(SupplySample {
            clip,
            seconds,
            crosses_landed_event,
        })
    }
    pub fn commit_render_collision_sample(&mut self, sample: SupplySample) -> F<()> {
        let clip = self.clips[self.state as usize];
        check(
            sample.seconds.is_finite()
                && sample.seconds >= self.committed
                && sample.seconds <= clip.end
                && sample.seconds - self.committed <= 0.250001
                && sample.clip.source_ref == clip.source_ref
                && sample.clip.name == clip.name
                && sample.crosses_landed_event
                    == (self.state == SupplyAnimation::Landing
                        && self.committed < self.landed_event
                        && sample.seconds >= self.landed_event),
            "ItemShip frame acknowledgment mismatch",
        )?;
        self.committed = sample.seconds;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_item_ship_landing_callback_uses_the_same_monotonic_frame() -> F<()> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets");
        let mut p = SupplyPlayback::load(&assets)?;
        assert_eq!(p.committed().clip.source_ref, "sharedassets4.assets:151");
        assert!(p.begin(SupplyAnimation::Opening).is_err());
        assert_eq!(p.begin(SupplyAnimation::Landing)?.seconds, 0.);
        for _ in 0..25 {
            let s = p.sample(0.25)?;
            assert!(!s.crosses_landed_event);
            p.commit_render_collision_sample(s)?;
        }
        assert_eq!(p.committed().seconds, 6.25);
        assert!(p.begin(SupplyAnimation::Opening).is_err());
        let land = p.sample(0.017)?;
        assert!(land.crosses_landed_event);
        let mut forged = land;
        forged.clip.source_ref = "sharedassets4.assets:154";
        assert!(p.commit_render_collision_sample(forged).is_err());
        assert_eq!(p.committed().seconds, 6.25);
        p.commit_render_collision_sample(land)?;
        assert!(!p.sample(0.25)?.crosses_landed_event);
        assert_eq!(
            p.begin(SupplyAnimation::Opening)?.clip.source_ref,
            "sharedassets4.assets:154"
        );
        assert_eq!(
            p.begin(SupplyAnimation::Leaving)?.clip.source_ref,
            "sharedassets4.assets:153"
        );
        assert!(p.begin(SupplyAnimation::IdleGone).is_err());
        for _ in 0..25 {
            let s = p.sample(0.25)?;
            p.commit_render_collision_sample(s)?;
        }
        assert_eq!(p.begin(SupplyAnimation::IdleGone)?.seconds, 0.);
        Ok(())
    }
}
