//! Solo, bounded item-slot and accepted local grab behavior for the exact delivered flashlight.
//! Original Animator, networking and later drop are not simulated here.
use super::flashlight_power::{PowerProfile, PowerState};
use super::{FlashlightEvent, FlashlightPlacement};

const UTILITY_SLOT: u8 = 50;
pub(crate) struct HeldEntry {
    pub placement: FlashlightPlacement,
    pub power: Option<PowerState>,
    using_player_helmet: bool,
}
#[derive(Clone, Copy)]
pub(crate) struct ItemRules {
    pub scrap: bool,
    pub two_handed: bool,
    pub disallow_utility: bool,
}
pub(crate) struct HeldFlashlights {
    utility: Option<HeldEntry>,
    // PlayerControllerB.Awake creates exactly four normal ItemSlots.
    normal: [Option<HeldEntry>; 4],
    two_hand: Option<(u64,u8,bool)>,
    selected: u8,
    helmet_slot: Option<u8>,
    helmet_enabled: bool,
}
impl Default for HeldFlashlights {
    fn default() -> Self {
        Self {
            utility: None,
            normal: std::array::from_fn(|_| None),
            two_hand: None,
            selected: 0,
            helmet_slot: None,
            helmet_enabled: false,
        }
    }
}
impl HeldFlashlights {
    pub fn two_hand_id(&self)->Option<u64>{self.two_hand.map(|a|a.0)}
    pub fn reserve_two_hand(&mut self,id:u64,inside:bool)->Option<u8>{let s=self.first_empty(ItemRules{scrap:true,two_handed:true,disallow_utility:false})?;self.equip(s);self.two_hand=Some((id,s,inside));Some(s)}
    pub fn release_two_hand(&mut self,id:u64)->bool{if self.two_hand_id()==Some(id){self.two_hand=None;true}else{false}}
    pub fn selected_entry(&self)->Option<&HeldEntry>{self.entry(self.selected)}
    pub fn remove_selected(&mut self,expected:u64)->Option<HeldEntry>{
        if self.selected_entry()?.placement.instance_id!=expected{return None}
        let mut held=if self.selected==UTILITY_SLOT {self.utility.take()?}else{self.normal.get_mut(self.selected as usize)?.take()?};
        held.using_player_helmet=false; self.helmet_enabled=false; self.helmet_slot=None;Some(held)
    }
    pub fn restore_power(&mut self,slot:u8,power:PowerState)->bool{
        let Some(e)=self.entry_mut(slot) else{return false};if e.power.is_some(){return false}e.power=Some(power);true
    }
    pub fn slot_ids(&self)->[Option<u64>;5]{[0,1,2,3,UTILITY_SLOT].map(|i|self.entry(i).map(|e|e.placement.instance_id).or(self.two_hand.filter(|x|x.1==i).map(|x|x.0)))}
    /// Normal slots have no meter unless that instance owns a battery.
    pub fn normal_charges(&self) -> [Option<f32>; 4] {
        std::array::from_fn(|i| Some(self.normal[i].as_ref()?.power?.charge()))
    }
    /// Four normal slots followed by PlayerControllerB's distinct item-only slot.
    pub fn factory_sides(&self)->[Option<bool>;5]{
        [0,1,2,3,UTILITY_SLOT].map(|i|self.entry(i).map(|e|e.placement.inside_factory).or(self.two_hand.filter(|x|x.1==i).map(|x|x.2)))
    }
    pub fn apply_factory_sides(&mut self,normal:&[Option<bool>],utility:Option<bool>){
        debug_assert_eq!(normal.len(),self.normal.len());
        for (i,(entry,side)) in self.normal.iter_mut().zip(normal.iter().copied())
            .chain(std::iter::once((&mut self.utility,utility))).enumerate(){
            if let Some(t)=self.two_hand.as_mut().filter(|t|t.1 as usize==i){if let Some(inside)=side{t.2=inside;}continue;}
            debug_assert_eq!(entry.is_some(),side.is_some());
            if let (Some(e),Some(inside))=(entry.as_mut(),side){e.placement.inside_factory=inside;}
        }
    }
    pub fn first_empty(&self, item: ItemRules) -> Option<u8> {
        if self.two_hand.is_some(){return None}
        if self.utility.is_none() && !item.scrap && !item.two_handed && !item.disallow_utility {
            return Some(UTILITY_SLOT);
        }
        let current = usize::from(self.selected);
        if current < self.normal.len() && self.normal[current].is_none() {
            return Some(self.selected);
        }
        self.normal
            .iter()
            .position(Option::is_none)
            .map(|i| i as u8)
    }
    pub fn accept_local(
        &mut self,
        item: FlashlightPlacement,
        expected: u8,
        rules: ItemRules,
    ) -> bool {
        if self.first_empty(rules) != Some(expected) {
            return false;
        }
        if expected == UTILITY_SLOT {
            self.utility = Some(HeldEntry {
                placement: item,
                power: None,
                using_player_helmet: false,
            });
        } else {
            self.normal[usize::from(expected)] = Some(HeldEntry {
                placement: item,
                power: None,
                using_player_helmet: false,
            });
        }
        self.equip(expected);
        true
    }
    fn equip(&mut self, slot: u8) {
        let old = self.selected;
        if old != slot {
            // Original SwitchToItemSlot pockets the previous owner held item, then equips new.
            if let Some(previous) = self.entry_mut(old) {
                let on = previous.power.as_ref().is_some_and(PowerState::on);
                previous.using_player_helmet = on;
                if on {
                    self.helmet_slot = Some(old);
                    self.helmet_enabled = true;
                }
            }
        }
        self.selected = slot;
        if let Some(e) = self.entry_mut(slot) {
            e.using_player_helmet = false;
            self.helmet_enabled = false;
        }
    }
    pub fn select_normal(&mut self, slot: u8) -> Option<u8> {
        if usize::from(slot) >= self.normal.len() || self.two_hand.is_some()
            || self.selected == slot || self.count() == 0
        {
            return None;
        }
        // As with the wheel, an empty hand is a valid destination. Pocket the
        // previous item once without passing through any intervening slots.
        self.equip(slot);
        Some(slot)
    }
    pub fn scroll(&mut self, forward: bool) -> u8 {
        if self.two_hand.is_some(){return self.selected}
        // Original NextItemSlot, including empty slots and the utility-to-main endpoints.
        let slot = if self.selected == UTILITY_SLOT {
            if forward {
                0
            } else {
                3
            }
        } else if forward {
            (self.selected + 1) % 4
        } else {
            (self.selected + 3) % 4
        };
        self.equip(slot);
        slot
    }
    pub fn utility(&mut self) -> u8 {
        if self.two_hand.is_some(){return self.selected}
        // Original UseUtilitySlot, FirstEmptyItemSlot with no item falls through to main slots.
        let slot = if self.selected == UTILITY_SLOT {
            self.normal.iter().position(Option::is_none).unwrap_or(0) as u8
        } else {
            UTILITY_SLOT
        };
        self.equip(slot);
        slot
    }
    pub fn helmet_power(&self) -> Option<(u8, PowerState)> {
        if !self.helmet_enabled {
            return None;
        }
        let slot = self.helmet_slot?;
        let e = self.entry(slot)?;
        let p = e.power?;
        (e.using_player_helmet && p.on()).then_some((slot, p))
    }
    pub(crate) fn entry(&self, slot: u8) -> Option<&HeldEntry> {
        if slot == UTILITY_SLOT {
            self.utility.as_ref()
        } else {
            self.normal.get(usize::from(slot))?.as_ref()
        }
    }
    fn entry_mut(&mut self, slot: u8) -> Option<&mut HeldEntry> {
        if slot == UTILITY_SLOT {
            self.utility.as_mut()
        } else {
            self.normal.get_mut(usize::from(slot))?.as_mut()
        }
    }
    pub fn attach_power(&mut self, source: &PowerProfile, slot: u8) -> bool {
        let Some(e) = self.entry_mut(slot) else {
            return false;
        };
        if !matches!((e.placement.item_asset_ref,source.spot.source_id),("sharedassets1.assets:17510","sharedassets1.assets:16744")|(super::flashlight_power::pro::ITEM,"sharedassets1.assets:16721")) || e.power.is_some() {
            return false;
        }
        e.power = Some(PowerState::new(source));
        true
    }
    pub fn selected_power(&self) -> Option<(u8, PowerState)> {
        Some((self.selected, self.entry(self.selected)?.power?))
    }
    pub fn activate_selected(&mut self, profile: &PowerProfile) -> Option<FlashlightEvent> {
        self.entry_mut(self.selected)?
            .power
            .as_mut()?
            .activate(profile)
    }
    pub fn update_all_power(&mut self, dt: f32, normal: &PowerProfile, pro: Option<&PowerProfile>) -> Option<FlashlightEvent> {
        let mut last = None;
        let mut helmet_exhausted = false;
        for e in self
            .normal
            .iter_mut()
            .chain(std::iter::once(&mut self.utility))
            .flatten()
        {
            let profile=if e.placement.item_asset_ref==super::flashlight_power::pro::ITEM {pro} else {Some(normal)};
            if let Some(event) = e.power.as_mut().zip(profile).and_then(|(p,profile)|p.update(dt,profile)) {
                if e.using_player_helmet && event == FlashlightEvent::BatteryExhausted {
                    helmet_exhausted = true;
                }
                last = Some(event);
            }
        }
        if helmet_exhausted {
            self.helmet_enabled = false;
        }
        last
    }
    pub fn utility_item(&self) -> Option<&'static str> {
        self.utility.as_ref().map(|e| e.placement.item_asset_ref)
    }
    pub fn count(&self) -> usize {
        self.normal.iter().filter(|s| s.is_some()).count() + usize::from(self.utility.is_some())
    }
    pub fn selected(&self) -> Option<u8> {
        (self.count() > 0 || self.two_hand.is_some()).then_some(self.selected)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn item() -> FlashlightPlacement {
        FlashlightPlacement {
            instance_id:1,inside_factory:false,
            item_asset_ref: "sharedassets1.assets:17510",
            prefab_ref: "sharedassets1.assets:6302",
            slot_transform_id: "level4:1738",
            world_position: [0.; 3],
            world_rotation_xyzw: [0., 0., 0., 1.],
            collider_source_id: "sharedassets1.assets:15815",
            collider_center: [0.; 3],
            collider_axis_sizes: [1.; 3],
        }
    }
    #[test]
    fn direct_selection_cannot_reassign_utility_or_bypass_two_handed_carry() {
        let mut inv = HeldFlashlights::default();
        assert_eq!(inv.select_normal(3), None);
        let rules = ItemRules { scrap: false, two_handed: false, disallow_utility: false };
        assert!(inv.accept_local(item(), UTILITY_SLOT, rules));
        for bad in [4, UTILITY_SLOT, u8::MAX] {
            assert_eq!(inv.select_normal(bad), None);
        }
        assert_eq!(inv.selected(), Some(UTILITY_SLOT));
        for slot in [3, 1, 2, 0] {
            assert_eq!(inv.select_normal(slot), Some(slot));
            assert_eq!(inv.select_normal(slot), None);
            assert_eq!(inv.selected(), Some(slot));
            assert_eq!(inv.slot_ids(), [None, None, None, None, Some(1)]);
            assert_eq!(inv.normal_charges(), [None; 4]);
        }
        assert_eq!(inv.reserve_two_hand(42, false), Some(0));
        assert_eq!(inv.select_normal(3), None);
        assert_eq!(inv.selected(), Some(0));
        assert_eq!(inv.slot_ids(), [Some(42), None, None, None, Some(1)]);
        assert_eq!(inv.normal_charges(), [None; 4]);
        assert!(inv.release_two_hand(42));
        assert_eq!(inv.select_normal(3), Some(3));
        assert_eq!(inv.utility(), UTILITY_SLOT);
    }
    #[test]
    fn carrying_two_instances_across_factory_preserves_slots_and_selection(){
        let mut inv=HeldFlashlights::default();
        let rules=ItemRules{scrap:false,two_handed:false,disallow_utility:false};
        let mut b=item();b.instance_id=2;
        assert!(inv.accept_local(item(),UTILITY_SLOT,rules));
        assert!(inv.accept_local(b,0,rules));
        let ids=inv.slot_ids();
        assert_eq!(ids,[Some(2),None,None,None,Some(1)]);
        assert_eq!(inv.factory_sides(),[Some(false),None,None,None,Some(false)]);
        for inside in [true,false]{
            inv.apply_factory_sides(&[Some(inside),None,None,None],Some(inside));
            assert_eq!(inv.slot_ids(),ids);
            assert_eq!(inv.factory_sides(),[Some(inside),None,None,None,Some(inside)]);
            assert_eq!(inv.selected_entry().unwrap().placement.instance_id,2);
        }
    }
    #[test]
    fn original_utility_then_four_normal_slots_never_grants_full_inventory() {
        let mut v = HeldFlashlights::default();
        let allowed = ItemRules {
            scrap: false,
            two_handed: false,
            disallow_utility: false,
        };
        assert_eq!(v.first_empty(allowed), Some(UTILITY_SLOT));
        assert_eq!(
            v.first_empty(ItemRules {
                two_handed: true,
                ..allowed
            }),
            Some(0)
        );
        assert_eq!(
            v.first_empty(ItemRules {
                disallow_utility: true,
                ..allowed
            }),
            Some(0)
        );
        assert_eq!(
            v.first_empty(ItemRules {
                scrap: true,
                ..allowed
            }),
            Some(0)
        );
        assert!(!v.accept_local(item(), 0, allowed));
        for n in [50, 0, 1, 2, 3] {
            assert_eq!(v.first_empty(allowed), Some(n));
            assert!(v.accept_local(item(), n, allowed));
            assert_eq!(v.selected(), Some(n));
        }
        assert_eq!(v.count(), 5);
        assert_eq!(v.first_empty(allowed), None);
    }
}
