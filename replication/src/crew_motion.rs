//! Ship-space owner input for the native loopback lobby. No client-supplied coordinates.
//! Motion uses the same LiveShip walk/collision/camera backend as the native graphical client.
//! Actors currently share the first stock spawn anchor and static hull, not dynamic props or a mission.
use lre_original_ship_walk::{Input, LiveShip};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Instant};

pub const MAX_BATCH: u8 = 6;
const UNIT: u64 = 1_000_000_000;
const CAP_CREDIT: u64 = MAX_BATCH as u64 * UNIT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrewInput {
    /// Signed axes in percent, not displacements. Diagonal normalization is LiveShip's.
    pub forward: i8,
    pub right: i8,
    /// Hundredths of a degree, applied once per batch, not per tick.
    pub yaw_cdeg: i16,
    pub pitch_cdeg: i16,
    pub ticks: u8,
    #[serde(default)]
    pub sprint: bool,
    #[serde(default)]
    pub jump: bool,
}
impl CrewInput {
    pub fn valid(self) -> bool {
        (1..=MAX_BATCH).contains(&self.ticks)
            && (-100..=100).contains(&self.forward)
            && (-100..=100).contains(&self.right)
            && (-18000..=18000).contains(&self.yaw_cdeg)
            && (-9000..=9000).contains(&self.pitch_cdeg)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrewPose {
    pub tick: u64,
    /// Player root (not eyes) in Unity ship-world axes, millimetres.
    pub root_mm: [i32; 3],
    pub yaw_cdeg: i16,
    pub pitch_cdeg: i16,
    pub grounded: bool,
    pub walking: bool,
    pub sprinting: bool,
    pub jumping: bool,
}
struct Credit {
    last: Instant,
    credit: u64,
}
impl Credit {
    fn new() -> Self {
        Self {
            last: Instant::now(),
            credit: CAP_CREDIT,
        }
    }
    fn take(&mut self, now: Instant, ticks: u8) -> bool {
        let refill = now
            .saturating_duration_since(self.last)
            .as_nanos()
            .saturating_mul(60)
            .min(CAP_CREDIT as u128) as u64;
        self.last = now;
        self.credit = (self.credit + refill).min(CAP_CREDIT);
        let cost = ticks as u64 * UNIT;
        if self.credit < cost {
            return false;
        }
        self.credit -= cost;
        true
    }
}
pub(crate) struct Pilot {
    ship: LiveShip,
    credit: Credit,
    tick: u64,
}
impl Pilot {
    pub(crate) fn load(project_root: &Path) -> Result<Self, String> {
        Ok(Self {
            ship: LiveShip::load(project_root).map_err(|e| e.to_string())?,
            credit: Credit::new(),
            tick: 0,
        })
    }
    pub(crate) fn use_terminal(&mut self) -> Result<bool, String> {
        self.ship.interact().map_err(|e| e.to_string())
    }
    pub(crate) fn close_terminal(&mut self) {
        self.ship.close_terminal();
    }
    pub(crate) fn advance(
        &mut self,
        cmd: CrewInput,
        now: Instant,
    ) -> Result<Option<CrewPose>, String> {
        if !cmd.valid() {
            return Err("invalid crew input".into());
        }
        if !self.credit.take(now, cmd.ticks) {
            return Ok(None);
        }
        if cmd.jump {
            self.ship.press_jump();
        }
        for step in 0..cmd.ticks {
            let turn = if step == 0 { 0.01 } else { 0.0 };
            self.ship
                .tick_with_sprint(
                    Input {
                        forward: cmd.forward as f32 * 0.01,
                        right: cmd.right as f32 * 0.01,
                        yaw_delta_deg: cmd.yaw_cdeg as f32 * turn,
                        pitch_delta_deg: cmd.pitch_cdeg as f32 * turn,
                    },
                    cmd.sprint,
                )
                .map_err(|e| e.to_string())?;
        }
        self.tick = self
            .tick
            .checked_add(u64::from(cmd.ticks))
            .ok_or("tick overflow")?;
        let (root, yaw) = self.ship.player_body_pose();
        let camera = self.ship.view();
        let pitch = (camera.look[1] - camera.eye[1]).clamp(-1., 1.).asin();
        if !root.iter().all(|&v| v.is_finite() && v.abs() < 2_000_000.)
            || !yaw.is_finite()
            || !pitch.is_finite()
        {
            return Err("nonrepresentable authoritative pose".into());
        }
        let (walking, sprinting, _, _) = self.ship.gait_observation();
        Ok(Some(CrewPose {
            tick: self.tick,
            root_mm: root.map(|v| (v * 1000.).round() as i32),
            yaw_cdeg: (yaw.to_degrees() * 100.).round() as i16,
            pitch_cdeg: (pitch.to_degrees() * 100.).round() as i16,
            grounded: self.ship.on_ground(),
            walking,
            sprinting,
            jumping: self.ship.jump_in_progress(),
        }))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn host_uses_real_ship_capsule_floor_and_stops_at_geometry() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut p = Pilot::load(&root).unwrap();
        let mut reference = LiveShip::load(&root).unwrap();
        let t = Instant::now();
        let mut trail = Vec::new();
        for step in 0..=150 {
            let forward = if step == 0 { 0 } else { 100 };
            let cmd = CrewInput {
                forward,
                right: 0,
                ticks: 6,
                yaw_cdeg: if step == 1 { 2500 } else { 0 },
                pitch_cdeg: 0,
                sprint: false,
                jump: false,
            };
            let pose = p
                .advance(cmd, t + Duration::from_millis(101 * step))
                .unwrap()
                .unwrap();
            for i in 0..6 {
                reference
                    .tick_with_sprint(
                        Input {
                            forward: f32::from(forward) * 0.01,
                            right: 0.,
                            yaw_delta_deg: if i == 0 && step == 1 { 25. } else { 0. },
                            pitch_delta_deg: 0.,
                        },
                        false,
                    )
                    .unwrap();
            }
            let (body, yaw) = reference.player_body_pose();
            assert_eq!(pose.root_mm, body.map(|x| (x * 1000.).round() as i32));
            assert_eq!(pose.yaw_cdeg, (yaw.to_degrees() * 100.).round() as i16);
            trail.push(pose);
        }
        let first = trail[0];
        let last = trail[150];
        let earlier = trail[120];
        assert!(first.grounded && last.grounded && p.ship.current_floor_source().is_some());
        let distance = |a: CrewPose, b: CrewPose| {
            let x = (a.root_mm[0] - b.root_mm[0]) as f32;
            let z = (a.root_mm[2] - b.root_mm[2]) as f32;
            x.hypot(z)
        };
        assert!(
            distance(first, last) > 50.,
            "no initial movement: {first:?} {last:?}"
        );
        assert!(
            distance(earlier, last) < 20.,
            "held walk did not meet stationary hull: {first:?} {earlier:?} {last:?}"
        );
        println!(
            "SHIP_HULL: input_ticks={} movement_mm={:.0} final_180_ticks_mm={:.0} floor={:?}",
            last.tick,
            distance(first, last),
            distance(earlier, last),
            p.ship.current_floor_source()
        );
    }
    #[test]
    fn credit_is_host_timed_and_capped_even_after_idle() {
        let mut c = Credit::new();
        let t = c.last;
        assert!(c.take(t, 6));
        assert!(!c.take(t, 1));
        assert!(!c.take(t + Duration::from_millis(16), 1));
        assert!(c.take(t + Duration::from_millis(17), 1));
        let later = t + Duration::from_secs(3600);
        assert!(c.take(later, 6));
        assert!(!c.take(later, 1));
    }
}
