//! Bridge from the existing source-backed indoor allocator to a real vent owner.
//! Never promotes a source marker census, diagnostic navmesh or raw proximity into a spawn.
use crate::crawler_actor::Actor;
use crate::crawler_combat::{CrawlerCombat, CONFIG_REF, PREFAB_REF};
use crate::{
    select_indoor, Curve, EnemySlot, EnemyType, IndoorContext, IndoorResult, IndoorState,
    SelectionError, SpawnRandom,
};

/// Constructed by the host after successful SpawnSyncedProps and collection of a live
/// EnemyVent. FloorNode pose and array order are observed, not inferred from tile candidates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveVent {
    pub id: u64,
    pub floor_position: [f32; 3],
    pub yaw_degrees: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SpawnTicket {
    pub vent: LiveVent,
    pub serial: u64,
    pub spawn_time: f32,
    pub enemy_slot: usize,
    pub type_ref: String,
}
#[derive(Debug)]
struct Entry {
    vent: LiveVent,
    ticket: Option<SpawnTicket>,
    inflight: bool,
}
pub struct VentTable {
    entries: Vec<Entry>,
    next_serial: u64,
}
#[derive(Debug, PartialEq)]
pub enum VentError {
    Invalid(&'static str),
    Selection(SelectionError),
}

impl VentTable {
    /// The order of this iterator must equal the authoritative allEnemyVents discovery.
    pub fn from_live(vents: impl IntoIterator<Item = LiveVent>) -> Result<Self, VentError> {
        let mut e: Vec<Entry> = Vec::new();
        for vent in vents {
            if !vent.floor_position.into_iter().all(f32::is_finite)
                || !vent.yaw_degrees.is_finite()
                || e.iter().any(|q| q.vent.id == vent.id)
            {
                return Err(VentError::Invalid("invalid or duplicate live vent"));
            }
            e.push(Entry {
                vent,
                ticket: None,
                inflight: false,
            });
        }
        Ok(Self {
            entries: e,
            next_serial: 1,
        })
    }
    /// Source list of still available vents; host owns hourly random roll and clock.
    pub fn free_vents(&self) -> impl Iterator<Item = LiveVent> + '_ {
        self.entries
            .iter()
            .filter(|v| v.ticket.is_none())
            .map(|v| v.vent)
    }
    /// AssignRandomEnemyToVent's existing selection changes the indoor power budget
    /// at reservation time (not when the scheduled enemy physically spawns).
    pub fn reserve(
        &mut self,
        id: u64,
        spawn_time: f32,
        state: &mut IndoorState,
        enemies: &mut [EnemyType],
        slots: &[EnemySlot],
        type_refs: &[&str],
        ctx: IndoorContext,
        random: &mut impl SpawnRandom,
        curve: impl FnMut(usize, Curve, f32) -> Result<f32, SelectionError>,
    ) -> Result<IndoorResult, VentError> {
        if !spawn_time.is_finite()
            || spawn_time < 0.
            || type_refs.len() != enemies.len()
            || type_refs.iter().any(|x| x.is_empty())
        {
            return Err(VentError::Invalid("invalid schedule or source roster"));
        }
        let entry = self
            .entries
            .iter_mut()
            .find(|v| v.vent.id == id)
            .ok_or(VentError::Invalid("unknown live vent"))?;
        if entry.ticket.is_some() {
            return Err(VentError::Invalid("vent already reserved"));
        }
        let serial = self.next_serial;
        let new_serial = serial
            .checked_add(1)
            .ok_or(VentError::Invalid("spawn serial exhausted"))?;
        let result = select_indoor(state, enemies, slots, ctx, random, curve)
            .map_err(VentError::Selection)?;
        if let Some(index) = result.selected_slot {
            entry.ticket = Some(SpawnTicket {
                vent: entry.vent,
                serial,
                spawn_time,
                enemy_slot: index,
                type_ref: type_refs[slots[index].enemy].to_string(),
            });
            self.next_serial = new_serial;
        }
        Ok(result)
    }
    /// Actual source tick: occupied && current day time strictly exceeds spawnTime.
    /// A request is not a spawned object. Repeated frames do not cause duplicate requests.
    pub fn request_due(&mut self, daytime: f32) -> Result<Vec<SpawnTicket>, VentError> {
        if !daytime.is_finite() {
            return Err(VentError::Invalid("invalid round clock"));
        }
        let mut out = vec![];
        for entry in &mut self.entries {
            if let Some(t) = &entry.ticket {
                if !entry.inflight && daytime > t.spawn_time {
                    entry.inflight = true;
                    out.push(t.clone());
                }
            }
        }
        Ok(out)
    }
    fn match_pending(&mut self, t: &SpawnTicket) -> Result<&mut Entry, VentError> {
        let e = self
            .entries
            .iter_mut()
            .find(|v| v.vent.id == t.vent.id)
            .ok_or(VentError::Invalid("unknown live vent"))?;
        if !e.inflight || e.ticket.as_ref() != Some(t) {
            return Err(VentError::Invalid(
                "stale or mismatched spawn acknowledgement",
            ));
        }
        Ok(e)
    }
    /// A transient engine failure does not clear the reservation or release budget;
    /// the host may retry the same ticket next round update. No fabricated success.
    pub fn retry_failed_spawn(&mut self, t: &SpawnTicket) -> Result<(), VentError> {
        self.match_pending(t)?.inflight = false;
        Ok(())
    }
    /// Clears the occupied flag only after an actual host instantiate/network Spawn and
    /// OpenVent transition. Host must check the network object's exact EnemyType before calling.
    pub fn confirm_spawn(
        &mut self,
        t: &SpawnTicket,
        entity_id: u64,
        actual_type: &str,
    ) -> Result<ConfirmedSpawn, VentError> {
        if actual_type != t.type_ref {
            return Err(VentError::Invalid(
                "spawned EnemyType differs from reservation",
            ));
        }
        let e = self.match_pending(t)?;
        let ticket = e
            .ticket
            .take()
            .ok_or(VentError::Invalid("lost reservation"))?;
        e.inflight = false;
        Ok(ConfirmedSpawn { entity_id, ticket })
    }
}
#[derive(Debug)]
pub struct ConfirmedSpawn {
    entity_id: u64,
    ticket: SpawnTicket,
}
impl ConfirmedSpawn {
    pub fn entity_id(&self) -> u64 {
        self.entity_id
    }
    pub fn ticket(&self) -> &SpawnTicket {
        &self.ticket
    }
    /// Consumed exactly once. Only supported Crawler identity and actually observed fresh
    /// movement may mount the Crawler actor; unknown enemies must use their own implementation.
    pub fn mount_crawler(
        self,
        actual_prefab: &str,
        movement: CrawlerCombat,
    ) -> Result<Actor, VentError> {
        if self.ticket.type_ref != CONFIG_REF || actual_prefab != PREFAB_REF {
            return Err(VentError::Invalid("not actual Crawler prefab/type"));
        }
        Actor::new(self.entity_id, movement).map_err(VentError::Invalid)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SeededRandom, SpecialRarity};
    #[test]
    fn reservation_due_confirmation_and_actor_mount() {
        let mut table = VentTable::from_live([
            LiveVent {
                id: 8,
                floor_position: [1., 2., 3.],
                yaw_degrees: 15.,
            },
            LiveVent {
                id: 9,
                floor_position: [2., 3., 4.],
                yaw_degrees: 25.,
            },
        ])
        .unwrap();
        let mut state = IndoorState {
            max_power: 4.,
            max_diversity: 100,
            power: 0.,
            power_without_deaths: 0.,
            diversity: 0,
            first_spawn: true,
            cannot_spawn_more: false,
        };
        let mut enemy = [EnemyType {
            power_level: 3.,
            diversity_power: 1,
            max_count: 4,
            count: 0,
            ever_spawned: false,
            disabled: false,
            use_count_falloff: false,
            favored_interior: -1,
        }];
        let slots = [EnemySlot {
            enemy: 0,
            rarity: 16,
        }];
        let ctx = IndoorContext {
            hour_length: 60.,
            current_hour: 1,
            total_time: 960.,
            rush_index: -1,
            increased_index: -1,
            dungeon_type: 1,
            special: Some(SpecialRarity {
                enemy: 0,
                percentage: 1.,
            }),
            rng_initialized: true,
        };
        let mut rng = SeededRandom::new(139);
        let r = table
            .reserve(
                8,
                75.,
                &mut state,
                &mut enemy,
                &slots,
                &[CONFIG_REF],
                ctx,
                &mut rng,
                |_, _, _| Ok(1.),
            )
            .unwrap();
        assert_eq!(r.selected_slot, Some(0));
        assert_eq!(state.power, 3.);
        assert_eq!(state.power_without_deaths, 3.);
        assert_eq!(
            table.free_vents().map(|v| v.id).collect::<Vec<_>>(),
            vec![9]
        );
        assert!(table
            .reserve(
                8,
                76.,
                &mut state,
                &mut enemy,
                &slots,
                &[CONFIG_REF],
                ctx,
                &mut rng,
                |_, _, _| panic!()
            )
            .is_err());
        assert!(table.request_due(75.).unwrap().is_empty());
        let t = table.request_due(75.01).unwrap().pop().unwrap();
        assert!(table.request_due(75.02).unwrap().is_empty());
        assert!(table.confirm_spawn(&t, 71, "wrong").is_err());
        assert_eq!(table.free_vents().count(), 1);
        table.retry_failed_spawn(&t).unwrap();
        assert_eq!(table.request_due(75.03).unwrap(), vec![t.clone()]);
        let receipt = table.confirm_spawn(&t, 71, CONFIG_REF).unwrap();
        assert!(table.confirm_spawn(&t, 71, CONFIG_REF).is_err());
        assert_eq!(table.free_vents().count(), 2);
        assert_eq!(state.power, 3.);
        let mut actor = receipt
            .mount_crawler(
                PREFAB_REF,
                CrawlerCombat::from_observed_movement(0., 0., 0., 0.),
            )
            .unwrap();
        assert_eq!(actor.spawn_id(), 71);
        assert!(actor.confirm_death(&mut state).unwrap());
        assert_eq!((state.power, state.power_without_deaths), (0., 3.));
    }
}
