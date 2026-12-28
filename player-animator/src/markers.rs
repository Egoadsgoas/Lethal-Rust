//! Optional user-authored clip markers. Labels are inert data for the caller.
//! Each independent playback clock needs its own stream ID.

use serde::Deserialize;
use std::collections::BTreeMap;

const MAX_TRACKS: usize = 4096;
const MAX_STREAMS: usize = 4096;
const MAX_MARKERS: usize = 65_536;
const MAX_EVENTS: usize = 4096; // Per track and per call.
const MAX_CLIP_BYTES: usize = 1024;
const MAX_EVENT_BYTES: usize = 256;

#[derive(Clone, Debug, Deserialize)]
pub struct Marker {
    pub seconds: f64,
    pub event: String,
}

#[derive(Default)]
pub struct Timeline {
    tracks: BTreeMap<String, Vec<Marker>>,
    streams: BTreeMap<u64, (String, f64, Option<f64>)>,
}

fn valid_name(name: &str, limit: usize) -> bool {
    name.len() <= limit && !name.trim().is_empty() && !name.chars().any(char::is_control)
}

impl Timeline {
    /// Equal-time markers retain their declaration order.
    pub fn new(mut tracks: BTreeMap<String, Vec<Marker>>) -> Result<Self, String> {
        if tracks.len() > MAX_TRACKS {
            return Err("too many marker tracks".into());
        }
        let mut count = 0;
        for (clip, markers) in &mut tracks {
            if !valid_name(clip, MAX_CLIP_BYTES) {
                return Err("invalid marker clip name".into());
            }
            if markers.len() > MAX_EVENTS || markers.len() > MAX_MARKERS - count {
                return Err(format!("marker capacity exceeded at {clip}"));
            }
            count += markers.len();
            for (index, marker) in markers.iter().enumerate() {
                if !marker.seconds.is_finite()
                    || marker.seconds < 0.0
                    || !valid_name(&marker.event, MAX_EVENT_BYTES)
                {
                    return Err(format!("invalid marker {index} on {clip}"));
                }
            }
            markers.sort_by(|a, b| a.seconds.partial_cmp(&b.seconds).expect("finite times"));
        }
        tracks.retain(|_, markers| !markers.is_empty());
        Ok(Self {
            tracks,
            streams: BTreeMap::new(),
        })
    }

    /// Observe a nonlooping clip. First observation includes time zero. Moving
    /// backwards silently seeks, so later forward motion can cross markers again.
    pub fn advance(
        &mut self,
        stream: u64,
        clip: &str,
        time_seconds: f64,
    ) -> Result<Vec<String>, String> {
        if !valid_name(clip, MAX_CLIP_BYTES) || !time_seconds.is_finite() || time_seconds < 0.0 {
            return Err("invalid marker clock or clip name".into());
        }
        let Some(markers) = self.tracks.get(clip) else {
            self.streams.remove(&stream);
            return Ok(Vec::new());
        };
        let start = match self.streams.get_mut(&stream) {
            Some((name, last, None)) if name.as_str() == clip => {
                let previous = std::mem::replace(last, time_seconds);
                if time_seconds <= previous {
                    return Ok(Vec::new());
                }
                markers.partition_point(|m| m.seconds <= previous)
            }
            _ => {
                if self.streams.len() >= MAX_STREAMS && !self.streams.contains_key(&stream) {
                    return Err("too many active marker streams".into());
                }
                self.streams.insert(stream, (clip.to_owned(), time_seconds, None));
                0
            }
        };
        let end = markers.partition_point(|m| m.seconds <= time_seconds);
        Ok(markers[start..end].iter().map(|m| m.event.clone()).collect())
    }

    /// Observe an unwrapped looping clock. On initial attachment, emit only the current
    /// cycle's markers up through the sampled phase (not missed, invisible whole cycles).
    /// Subsequent observations traverse the complete signed interval. A paused clock
    /// emits nothing. stop() resets either clock type. Bound failures do not move the cursor.
    pub fn advance_looping(
        &mut self,
        stream: u64,
        clip: &str,
        seconds: f64,
        duration: f64,
    ) -> Result<Vec<String>, String> {
        if !valid_name(clip, MAX_CLIP_BYTES) || !seconds.is_finite()
            || !duration.is_finite() || duration <= 0.0
            || (seconds / duration).abs() >= (1_u64 << 52) as f64
        {
            return Err("invalid looping marker clock".into());
        }
        let Some(markers) = self.tracks.get(clip) else {
            self.streams.remove(&stream);
            return Ok(Vec::new());
        };
        let prior = self.streams.get(&stream);
        if prior.is_none() && self.streams.len() >= MAX_STREAMS {
            return Err("too many active marker streams".into());
        }
        if markers.last().is_some_and(|m| m.seconds > duration) {
            return Err(format!("marker beyond clip duration on {clip}"));
        }
        let events = match prior {
            Some((name, previous, Some(period))) if name == clip && *period == duration => {
                self.traverse(clip, *previous, seconds, duration)?
            }
            _ => {
                // Use the rounded canonical seam coordinates, matching traverse(). Remainder
                // alone maps e.g. (3 * 0.1) to an epsilon past zero even at the exact seam.
                let cycle = (seconds / duration).round();
                let phase = if cycle * duration == seconds { 0.0 }
                            else { seconds.rem_euclid(duration) };
                let n = markers.partition_point(|m| m.seconds < duration && m.seconds <= phase);
                markers[..n].iter().map(|m| m.event.clone()).collect()
            }
        };
        if let Some((name, last, period)) = self.streams.get_mut(&stream) {
            if name != clip { name.clear(); name.push_str(clip); }
            *last = seconds;
            *period = Some(duration);
        } else {
            self.streams.insert(stream, (clip.to_owned(), seconds, Some(duration)));
        }
        Ok(events)
    }

    /// Release this stream. Replaying even the same clip starts a fresh interval.
    pub fn stop(&mut self, stream: u64) {
        self.streams.remove(&stream);
    }

    /// Visit looping clip markers in travel order, excluding departure and
    /// including arrival. Times are unwrapped and may be negative. At a seam,
    /// the ending cycle's duration markers precede the next cycle's zero markers.
    /// This operation leaves all observation streams unchanged.
    pub fn traverse(
        &self,
        clip: &str,
        from: f64,
        to: f64,
        duration: f64,
    ) -> Result<Vec<String>, String> {
        if !valid_name(clip, MAX_CLIP_BYTES)
            || !from.is_finite()
            || !to.is_finite()
            || !duration.is_finite()
            || duration <= 0.0
        {
            return Err("invalid marker traversal".into());
        }
        let Some(markers) = self.tracks.get(clip) else {
            return Ok(Vec::new());
        };
        if markers.last().is_some_and(|m| m.seconds > duration) {
            return Err(format!("marker beyond clip duration on {clip}"));
        }
        if from == to {
            return Ok(Vec::new());
        }

        let first = (from.min(to) / duration).floor();
        let last = (from.max(to) / duration).floor();
        // Keep adjacent cycle indices distinct in f64 and bound work before
        // iterating, even for an extremely short duration or a large seek.
        const CYCLE_LIMIT: f64 = (1_u64 << 52) as f64;
        if first.abs() >= CYCLE_LIMIT || last.abs() >= CYCLE_LIMIT {
            return Err("marker cycle index out of range".into());
        }
        if last - first > (MAX_EVENTS / markers.len() + 2) as f64 {
            return Err("too many marker crossings".into());
        }

        let mut hits = Vec::new();
        // Include neighboring cycles for endpoint markers and rounded division.
        for cycle in (first as i64 - 1)..=(last as i64 + 1) {
            for marker in markers {
                let at = if marker.seconds == duration {
                    // Both representations of a seam must evaluate the very same expression.
                    // Platform mul_add implementations may otherwise place a duration marker
                    // one ULP on the opposite side of the next cycle's zero marker.
                    (cycle + 1) as f64 * duration
                } else if marker.seconds == 0. {
                    cycle as f64 * duration
                } else {
                    (cycle as f64).mul_add(duration, marker.seconds)
                };
                if (from < at && at <= to) || (to <= at && at < from) {
                    if hits.len() == MAX_EVENTS {
                        return Err("too many marker crossings".into());
                    }
                    hits.push((at, &marker.event));
                }
            }
        }
        if to < from {
            // Stable ordering also preserves simultaneous events in reverse.
            hits.sort_by(|a, b| b.0.partial_cmp(&a.0).expect("finite crossing"));
        }
        Ok(hits.into_iter().map(|(_, label)| label.clone()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(seconds: f64, event: &str) -> Marker {
        Marker {
            seconds,
            event: event.to_owned(),
        }
    }

    fn example() -> Timeline {
        Timeline::new(BTreeMap::from([
            (
                "one".into(),
                vec![
                    marker(0.75, "late"),
                    marker(0.25, "first"),
                    marker(0.0, "start"),
                    marker(0.25, "second"),
                    marker(1.0, "end"),
                ],
            ),
            ("two".into(), vec![marker(0.0, "other")]),
        ]))
        .unwrap()
    }

    #[test]
    fn paused_seek_resume_and_independent_streams() {
        let mut timeline = example();
        assert_eq!(
            timeline.advance(1, "one", 0.25).unwrap(),
            ["start", "first", "second"]
        );
        assert!(timeline.advance(1, "one", 0.25).unwrap().is_empty());
        assert_eq!(timeline.advance(2, "one", 0.0).unwrap(), ["start"]);
        assert!(timeline.advance(1, "one", 0.125).unwrap().is_empty());
        assert_eq!(
            timeline.advance(1, "one", 1.5).unwrap(),
            ["first", "second", "late", "end"]
        );
        assert!(timeline.advance(1, "one", 2.0).unwrap().is_empty());
    }

    #[test]
    fn stop_and_switch_including_unmarked_clips() {
        let mut timeline = example();
        assert_eq!(timeline.advance(1, "one", 0.0).unwrap(), ["start"]);
        assert_eq!(timeline.advance(1, "two", 0.0).unwrap(), ["other"]);
        assert!(timeline.advance(1, "empty", 2.0).unwrap().is_empty());
        assert_eq!(timeline.advance(1, "two", 0.0).unwrap(), ["other"]);
        timeline.stop(1);
        assert_eq!(timeline.advance(1, "two", 0.0).unwrap(), ["other"]);
    }

    #[test]
    fn traversal_crosses_seams_in_both_directions_without_repeating_departure() {
        let timeline = example();
        assert_eq!(
            timeline.traverse("one", 0.0, 1.25, 1.0).unwrap(),
            ["first", "second", "late", "end", "start", "first", "second"]
        );
        assert_eq!(
            timeline.traverse("one", 1.25, -0.25, 1.0).unwrap(),
            ["end", "start", "late", "first", "second", "end", "start", "late"]
        );
        assert_eq!(
            timeline.traverse("one", -0.25, 0.0, 1.0).unwrap(),
            ["end", "start"]
        );
        assert!(timeline.traverse("one", 0.0, 0.0, 1.0).unwrap().is_empty());
        assert!(timeline.traverse("one", 0.0, -0.125, 1.0).unwrap().is_empty());
    }

    #[test]
    fn invalid_inputs_do_not_change_streams() {
        for bad in [
            marker(-1.0, "a"),
            marker(f64::NAN, "a"),
            marker(0.0, " "),
            marker(0.0, "a\nb"),
            marker(0.0, &"x".repeat(MAX_EVENT_BYTES + 1)),
        ] {
            assert!(Timeline::new(BTreeMap::from([("one".into(), vec![bad])])).is_err());
        }
        let mut timeline = example();
        timeline.advance(1, "one", 0.0).unwrap();
        assert!(timeline.advance(1, "", 0.0).is_err());
        assert!(timeline.advance(1, "two", f64::INFINITY).is_err());
        assert!(timeline.advance(1, "one", -0.1).is_err());
        assert!(timeline.traverse("one", 0.0, 1.0, 0.5).is_err());
        assert!(timeline.traverse("two", 0.0, 1.0, 0.0).is_err());
        assert!(timeline.traverse("two", 0.0, f64::NAN, 1.0).is_err());
        assert!(timeline.advance(1, "one", 0.0).unwrap().is_empty());
    }

    #[test]
    fn capacity_is_checked_before_returning_any_crossings() {
        let many = vec![marker(0.0, "a"); MAX_EVENTS + 1];
        assert!(Timeline::new(BTreeMap::from([("one".into(), many)])).is_err());
        let timeline = example();
        let limit = MAX_EVENTS as f64;
        assert_eq!(
            timeline.traverse("two", 0.0, limit, 1.0).unwrap().len(),
            MAX_EVENTS
        );
        assert!(timeline.traverse("two", 0.0, limit + 1.0, 1.0).is_err());
        assert!(timeline.traverse("two", 0.0, f64::MAX, 1.0).is_err());
    }

    #[test]
    fn loop_stream_skipped_cycles_reverse_pause_reset_and_atomic_errors() {
        let mut t = example();
        assert_eq!(t.advance_looping(5, "one", 0.75, 1.).unwrap(),
                   ["start", "first", "second", "late"]);
        let expected = t.traverse("one", 0.75, 3.25, 1.).unwrap();
        assert_eq!(expected.iter().filter(|x| *x == "end").count(), 3);
        assert_eq!(t.advance_looping(5, "one", 3.25, 1.).unwrap(), expected);
        assert!(t.advance_looping(5, "one", 3.25, 1.).unwrap().is_empty());
        assert!(t.advance_looping(5, "one", 1e5, 1.).is_err());
        assert!(t.advance_looping(5, "one", 3., 0.5).is_err());
        assert_eq!(t.advance_looping(5, "one", 2.75, 1.).unwrap(), ["end", "start", "late"]);
        assert_eq!(t.advance_looping(7, "one", 17., 1.).unwrap(), ["start"]);
        assert_eq!(t.advance(5, "one", 0.25).unwrap(), ["start", "first", "second"]);
        assert_eq!(t.advance_looping(5, "one", 0., 1.).unwrap(), ["start"]);
        t.stop(5);
        assert_eq!(t.advance_looping(5, "one", -100., 1.).unwrap(), ["start"]);
        assert!(t.advance_looping(7, "one", 17., 1.).unwrap().is_empty());
    }

    #[test]
    fn partitions_and_negative_cycles_preserve_order_at_authored_decimal_seams() {
        let d = 0.1;
        let mut t = Timeline::new(BTreeMap::from([("run".into(), vec![
            marker(0., "on"), marker(d/2., "step"), marker(d, "off"),
        ])])).unwrap();
        for direction in [-1., 1.] {
            let from = 3. * d * direction;
            let to = -5. * d * direction;
            let expected = t.traverse("run", from, to, d).unwrap();
            t.stop(1);
            assert_eq!(t.advance_looping(1, "run", from, d).unwrap(), ["on"]);
            let mut observed = vec![];
            for index in 1..=16 {
                let position = if index == 16 { to } else { from + (to-from)*index as f64/16. };
                observed.extend(t.advance_looping(1, "run", position, d).unwrap());
            }
            assert_eq!(observed, expected);
            assert_eq!(observed.len(), 24);
        }
    }

    #[test]
    fn actual_player_sample_reports_original_period_without_rebuilding_from_wrapped_times() {
        use crate::{graph::Catalogue, playback::{Playback, Pose}};
        let cat = Catalogue::load(concat!(env!("CARGO_MANIFEST_DIR"),
                                          "/../assets/original-player-animators.json")).unwrap();
        let p = Playback::new(&cat).unwrap();
        let layers = p.sample().unwrap();
        let base = layers.iter().find(|l| l.source_layer == 0).unwrap();
        let Pose::State(idle) = &base.pose else { panic!("initial base state should not fade"); };
        let clip = &idle.clips[0];
        let source = cat.clip(&clip.source_id).unwrap();
        assert!(source.timing_flags.looping);
        let period = f64::from(source.authored_end_s) - f64::from(source.authored_begin_s);
        assert_eq!(clip.loop_duration_s, Some(period));
        assert!(period > 0.);
    }
}
