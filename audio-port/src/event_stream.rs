//! Session-scoped events. The caller owns transport, actor authorization and playback.
//! Keep one sender per actor for the entire session. Use a fresh session ID on restart.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// No eviction within a session. An evicted actor's old events could otherwise replay.
pub const MAX_ACTORS: usize = 256;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Event {
    pub session: u64,
    pub actor: u64,
    pub sequence: u64,
    pub tick: u64,
    pub name: String,
    pub position: Option<[f32; 3]>,
}

fn validate_payload(name: &str, position: Option<[f32; 3]>) -> Result<(), String> {
    if !(1..=96).contains(&name.len())
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return Err("event name must match [A-Za-z0-9._-]{1,96}".into());
    }
    if let Some(xyz) = position {
        if !xyz.iter().all(|v| v.is_finite()) {
            return Err("event position must be finite".into());
        }
    }
    Ok(())
}

#[derive(Debug)]
pub struct Sender {
    session: u64,
    actor: u64,
    sequence: u64,
    last_tick: u64,
}

impl Sender {
    pub fn new(session: u64, actor: u64) -> Result<Self, String> {
        if session == 0 || actor == 0 {
            return Err("session and actor must be nonzero".into());
        }
        Ok(Self {
            session,
            actor,
            sequence: 0,
            last_tick: 0,
        })
    }

    /// Multiple events can share a tick. A failed emission consumes no sequence number.
    pub fn emit(
        &mut self,
        tick: u64,
        name: &str,
        position: Option<[f32; 3]>,
    ) -> Result<Event, String> {
        if tick < self.last_tick {
            return Err("event tick went backwards".into());
        }
        validate_payload(name, position)?;
        let sequence = self
            .sequence
            .checked_add(1)
            .ok_or("event sequence exhausted")?;
        self.sequence = sequence;
        self.last_tick = tick;
        Ok(Event {
            session: self.session,
            actor: self.actor,
            sequence,
            tick,
            name: name.to_owned(),
            position,
        })
    }
}

#[derive(Debug, Default)]
struct Window {
    latest: u64,
    // Bit i records that sequence latest - i has already been accepted.
    seen: u64,
}

impl Window {
    fn insert(&mut self, sequence: u64) -> bool {
        if sequence > self.latest {
            let gap = sequence - self.latest;
            self.seen = if gap >= 64 { 0 } else { self.seen << gap };
            self.latest = sequence;
        }
        let age = self.latest - sequence;
        if age >= 64 {
            return false;
        }
        let bit = 1u64 << age;
        if self.seen & bit != 0 {
            return false;
        }
        self.seen |= bit;
        true
    }
}

#[derive(Debug)]
pub struct Receiver {
    session: u64,
    actors: BTreeMap<u64, Window>,
}

impl Receiver {
    pub fn new(session: u64) -> Result<Self, String> {
        if session == 0 {
            return Err("session must be nonzero".into());
        }
        Ok(Self {
            session,
            actors: BTreeMap::new(),
        })
    }

    /// Returns true once per (session, actor, sequence) within the 64-sequence window.
    /// Duplicates and stale events return false. Invalid events, foreign sessions
    /// and excess actors return errors without changing the window.
    pub fn accept(&mut self, event: &Event) -> Result<bool, String> {
        if event.session != self.session {
            return Err("event belongs to a different session".into());
        }
        if event.actor == 0 || event.sequence == 0 {
            return Err("actor and sequence must be nonzero".into());
        }
        validate_payload(&event.name, event.position)?;
        if self.actors.len() >= MAX_ACTORS && !self.actors.contains_key(&event.actor) {
            return Err("event actor limit reached".into());
        }
        let window = self.actors.entry(event.actor).or_default();
        Ok(window.insert(event.sequence))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(actor: u64, sequence: u64) -> Event {
        Event {
            session: 1,
            actor,
            sequence,
            tick: sequence,
            name: "test.A-0_b".into(),
            position: None,
        }
    }

    #[test]
    fn sender_preserves_fields_and_allows_equal_ticks() {
        assert!(Sender::new(0, 3).is_err());
        assert!(Sender::new(1, 0).is_err());
        let mut tx = Sender::new(1, 3).unwrap();
        let mut first = sample(3, 1);
        first.tick = 0;
        first.position = Some([-1.0, 2.0, 3.0]);
        assert_eq!(tx.emit(0, &first.name, first.position).unwrap(), first);
        assert_eq!(tx.emit(4, "a", None).unwrap().sequence, 2);
        assert!(tx.emit(3, "a", None).is_err());
        assert!(tx.emit(5, "", None).is_err());
        assert_eq!(tx.emit(4, &"b".repeat(96), None).unwrap().sequence, 3);
        tx.sequence = u64::MAX - 1;
        assert_eq!(tx.emit(5, "a", None).unwrap().sequence, u64::MAX);
        assert!(tx.emit(6, "a", None).is_err());
    }

    #[test]
    fn both_ends_validate_payload_before_committing() {
        let mut tx = Sender::new(1, 1).unwrap();
        let mut rx = Receiver::new(1).unwrap();
        let mut bad = sample(1, 1);
        for name in ["", "a b", "a/b", "a:b", "a\n", "\u{e9}", &"a".repeat(97)] {
            bad.name = name.into();
            assert!(tx.emit(5, name, None).is_err());
            assert!(rx.accept(&bad).is_err());
        }
        bad.name = "ok".into();
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            bad.position = Some([0.0, v, 0.0]);
            assert!(tx.emit(5, &bad.name, bad.position).is_err());
            assert!(rx.accept(&bad).is_err());
        }
        assert!(rx.actors.is_empty());
        let valid = tx.emit(0, "ok", None).unwrap();
        assert_eq!(valid.sequence, 1);
        assert!(rx.accept(&valid).unwrap());
    }

    #[test]
    fn invalid_identity_cannot_advance_or_allocate_windows() {
        assert!(Receiver::new(0).is_err());
        let mut rx = Receiver::new(1).unwrap();
        assert!(rx.accept(&sample(0, 1)).is_err());
        assert!(rx.accept(&sample(1, 0)).is_err());
        for session in [0, 2] {
            let mut other = sample(1, u64::MAX);
            other.session = session;
            assert!(rx.accept(&other).is_err());
        }
        assert!(rx.actors.is_empty());
        assert!(rx.accept(&sample(1, 1)).unwrap());
    }

    #[test]
    fn window_tracks_reordered_events_and_ignores_changed_duplicate_payloads() {
        let mut rx = Receiver::new(1).unwrap();
        assert!(rx.accept(&sample(1, 2)).unwrap());
        assert!(rx.accept(&sample(1, 4)).unwrap());
        assert!(rx.accept(&sample(1, 3)).unwrap());
        assert!(rx.accept(&sample(2, 3)).unwrap());
        assert!(!rx.accept(&sample(1, 2)).unwrap());
        let mut replay = sample(1, 3);
        replay.name = "other".into();
        replay.tick = 10;
        assert!(!rx.accept(&replay).unwrap());
        assert!(rx.accept(&sample(1, 65)).unwrap());
        assert!(!rx.accept(&sample(1, 1)).unwrap());
        assert!(!rx.accept(&sample(1, 2)).unwrap());
        assert!(rx.accept(&sample(1, 129)).unwrap());
        assert!(!rx.accept(&sample(1, 65)).unwrap());
        assert!(rx.accept(&sample(1, 66)).unwrap());
        assert!(!rx.accept(&sample(1, 66)).unwrap());
        assert!(rx.accept(&sample(1, u64::MAX)).unwrap());
        assert!(rx.accept(&sample(1, u64::MAX - 63)).unwrap());
        assert!(!rx.accept(&sample(1, u64::MAX - 64)).unwrap());
    }

    #[test]
    fn actor_limit_preserves_existing_windows() {
        let mut rx = Receiver::new(1).unwrap();
        for actor in 1..=MAX_ACTORS as u64 {
            assert!(rx.accept(&sample(actor, 1)).unwrap());
        }
        assert!(rx.accept(&sample(MAX_ACTORS as u64 + 1, 1)).is_err());
        assert!(!rx.accept(&sample(1, 1)).unwrap());
        assert!(rx.accept(&sample(1, 2)).unwrap());
        assert_eq!(rx.actors.len(), MAX_ACTORS);
    }
}
