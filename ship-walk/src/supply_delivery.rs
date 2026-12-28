//! Live original ItemShip: one physical/render cursor, source ray and placed visual prop instances.
use super::flashlight_inventory::{HeldFlashlights, ItemRules};
use super::flashlight_power::{EquippedFlashlight, FlashlightBeam, FlashlightEvent, PowerProfile};
use super::supply_live::{SupplyAnimation, SupplyPlayback, SupplySample};
use super::supply_shapes::{GeometrySample, SupplyMotion, SupplyRenderFrame};
use super::{check, source::json_file, Path, ShipCollision, Vec3, F};
use lre_original_mission_session::{MissionSession, SupplyPhase};
use lre_original_physics::supply::ItemShipBoxPose;

const SLOTS: [&str; 4] = ["level4:1738", "level4:1405", "level4:1500", "level4:2121"];
use super::flashlight_power::pro;
const F_ITEM: &str = "sharedassets1.assets:17510";
const F_PREFAB: &str = "sharedassets1.assets:6302";
#[derive(Clone, Debug)]
pub struct FlashlightPlacement {
    /// Local authority instance, independent from asset reference, inventory slot and source spawn transform.
    pub instance_id:u64,
    pub inside_factory:bool,
    pub item_asset_ref: &'static str,
    pub prefab_ref: &'static str,
    pub slot_transform_id: &'static str,
    pub world_position: [f64; 3],
    pub world_rotation_xyzw: [f64; 4],
    pub collider_source_id: &'static str,
    pub collider_center: [f64; 3],
    pub collider_axis_sizes: [f64; 3],
}
struct Loose {power:Option<super::flashlight_power::PowerState>,fall:Option<super::flashlight_drop::Fall>}
#[cfg(feature="live-return")]
pub(crate) struct CargoSupplyRestoreCheck{
    pub items:Vec<super::campaign_cargo::ShipItem>,
    pub next_instance:u64,
}
#[cfg(feature="live-return")]
pub(crate) struct CargoSupplyRestore{
    placements:Vec<FlashlightPlacement>,
    loose:std::collections::BTreeMap<u64,Loose>,
    next_instance:u64,
}
pub(crate) struct LiveSupply {
    pro:Option<(pro::ProDefinition,super::flashlight_drop::DropRules)>,
    /// Granted only after the actual renderer has acquired its Pro geometry, icon and both optics.
    pro_admitted:bool,
    next_instance:u64,
    loose:std::collections::BTreeMap<u64,Loose>,
    rules_drop:Option<super::flashlight_drop::DropRules>,
    playback: SupplyPlayback,
    // Use absolute simulation time so 180 fixed steps reach the landing
    // marker even when a source-time increment would accumulate f32 error.
    native_clip_elapsed: f64,
    motion: SupplyMotion,
    applied: Option<GeometrySample>,
    placements: Vec<FlashlightPlacement>,
    box_size: [f64; 3],
    box_offset: [f64; 3],
    inventory: HeldFlashlights,
    grab_rules: Option<ItemRules>,
    power_profile: Option<PowerProfile>,
    last_flashlight_event: Option<FlashlightEvent>,
    seconds_since_item_command: f32,
}
impl LiveSupply {
    pub fn load(dir: &Path) -> F<Self> {
        let file = dir.join("flashlight-delivery-fixture/manifest.json");
        check(
            std::fs::metadata(&file)?.len() < 250_000,
            "oversized Flashlight source file",
        )?;
        let source = json_file(&file)?;
        let b = &source["colliders"][0];
        check(
            source["schema"] == 1
                && source["source_prefab_id"] == F_PREFAB
                && source["source_item_id"] == F_ITEM
                && source["item_fields"]["itemId"] == 6
                && source["original_layer"] == 6
                && source["original_tag"] == "PhysicsProp"
                && source["flashlight_behavior"]["fields"]["grabbable"] == 1
                && source["instances"].as_array().is_some_and(|x| x.len() == 2)
                && b["source_id"] == "sharedassets1.assets:15815"
                && b["transform_id"] == "sharedassets1.assets:11416"
                && b["object_id"] == F_PREFAB
                && b["type"] == "BoxCollider"
                && b["original_fields"]["m_IsTrigger"] == false
                && b["original_fields"]["m_Enabled"] == true
                && source["source_spawn_parent"]["transform_id"] == "level3:2596",
            "source Flashlight mesh/collider/prefab binding mismatch",
        )?;
        let vec = |name: &str| -> F<[f64; 3]> {
            let mut xyz = [0.; 3];
            for (p, a) in xyz.iter_mut().zip(["x", "y", "z"]) {
                *p = b[name][a]
                    .as_f64()
                    .filter(|x| x.is_finite() && x.abs() < 100.)
                    .ok_or("bad source Flashlight box")?;
            }
            Ok(xyz)
        };
        let box_size = vec("scaled_axis_sizes_m")?;
        check(
            box_size.iter().all(|n| *n > 0.),
            "zero original prop bounds",
        )?;
        // A separate typed source extraction provides the late Item fields. Older local
        // asset sets can still place paid meshes but cannot grant unverified grabs.
        let bindings = dir.join("original-flashlight-pickup-fields.json");
        let grab_rules = if bindings.is_file() {
            check(
                std::fs::metadata(&bindings)?.len() <= 32_768,
                "oversized Flashlight pickup field source",
            )?;
            let j = json_file(&bindings)?;
            check(
                j["schema"] == 1
                    && j["source_item_id"] == F_ITEM
                    && j["source_prefab_id"] == F_PREFAB,
                "original Flashlight pickup asset identity mismatch",
            )?;
            let g = json_file(&dir.join("original-gameplay-serialized.json"))?;
            let item = g["classes"]["Item"]
                .as_array()
                .and_then(|a| a.iter().find(|r| r["id"] == F_ITEM))
                .ok_or("missing source Flashlight catalogue row")?;
            check(
                item["fields"]["spawnPrefab"]["ref"] == F_PREFAB
                    && item["fields"]["itemId"] == 6
                    && item["fields"]["isScrap"] == 0
                    && item["fields"]["twoHanded"] == 0
                    && item["fields"]["weight"] == 1.0,
                "original Flashlight catalogue and prop eligibility disagree",
            )?;
            let fields = &j["typed_item_fields"];
            check(
                fields["twoHanded"] == 0
                    && fields["weight"] == 1.0
                    && fields["canBeGrabbedBeforeGameStart"] == 0
                    && fields["grabAnimationTime"] == 0.0,
                "source Flashlight differs from supported local grab",
            )?;
            let disallow_utility = match fields["disallowUtilitySlot"].as_u64() {
                Some(0) => false,
                Some(1) => true,
                _ => return Err("missing original utility-slot restriction".into()),
            };
            Some(ItemRules {
                scrap: false,
                two_handed: false,
                disallow_utility,
            })
        } else {
            None
        };
        let pro=match (pro::ProDefinition::load(dir)?,super::flashlight_drop::DropRules::load(dir)?){(Some(p),Some(r))=>Some((p,r.for_pro(&json_file(&dir.join("pro-flashlight-fixture/manifest.json"))?["item_fields"])?)),_=>None};
        Ok(Self {
            pro,pro_admitted:false,next_instance:1,loose:Default::default(),rules_drop:super::flashlight_drop::DropRules::load(dir)?,
            inventory: HeldFlashlights::default(),
            grab_rules,
            power_profile: PowerProfile::load(dir, &source)?,
            last_flashlight_event: None,
            seconds_since_item_command: 0.,
            playback: SupplyPlayback::load(dir)?,
            native_clip_elapsed: 0.,
            motion: SupplyMotion::load(dir)?,
            applied: None,
            placements: Vec::new(),
            box_size,
            box_offset: vec("scaled_center_at_spawn_origin_m")?,
        })
    }
    fn apply(&mut self, world: &mut ShipCollision, next: SupplySample) -> F<()> {
        let frame = self.motion.sample(next.clip.source_ref, next.seconds)?;
        let inputs = frame
            .boxes
            .iter()
            .map(|b| ItemShipBoxPose {
                collider_id: b.collider_id,
                transform_id: b.transform_id,
                unity_world: b.unity_world,
                active: b.active,
            })
            .collect::<Vec<_>>();
        world.apply_item_ship_world_poses(&inputs)?;
        self.playback.commit_render_collision_sample(next)?;
        self.applied = Some(frame);
        Ok(())
    }
    #[cfg(feature="live-return")]
    pub(crate) fn enter_next_sortie(&mut self,playback:SupplyPlayback,bounds:[[f32;3];2]){
        // Held inventory, battery and monotonic instance counter survive. Loose
        // lunar items do not reappear on another moon; preserve actual onboard cargo.
        self.placements.retain(|p| !p.inside_factory && (0..3).all(|i| {
            let x=p.world_position[i];x>=f64::from(bounds[0][i]) && x<=f64::from(bounds[1][i])
        }));
        self.loose.retain(|id,_|self.placements.iter().any(|p|p.instance_id==*id));
        self.playback=playback;self.applied=None;self.last_flashlight_event=None;
        self.native_clip_elapsed = 0.;
    }

    pub fn prepare(&mut self, world: &mut ShipCollision) -> F<()> {
        self.apply(world, self.playback.committed())
    }
    fn change(&mut self, world: &mut ShipCollision, next: SupplyAnimation) -> F<()> {
        let frame = self.playback.begin(next)?;
        self.native_clip_elapsed = 0.;
        self.apply(world, frame)
    }
    pub fn after_round_tick(
        &mut self,
        session: &mut MissionSession,
        dt: f32,
        launch: bool,
        leave: bool,
        world: &mut ShipCollision,
    ) -> F<()> {
        let native = session.fast_delivery();
        let current = self.playback.committed().clip.source_ref;
        // The previous flight may still own the physical ship after its leave
        // notice. The new paid payload stays in ClipLanding until it is clear.
        let waiting_for_idle = native && current == "sharedassets4.assets:153";
        if (launch && !waiting_for_idle)
            || (native && current == "sharedassets4.assets:151"
                && session.supply_phase() == SupplyPhase::ClipLanding)
        {
            self.change(world, SupplyAnimation::Landing)?;
            if !native {
                return Ok(());
            }
            // The first landed tick also advances the new flight.
        }
        if leave {
            return self.change(world, SupplyAnimation::Leaving);
        }
        if self.playback.committed().clip.source_ref == "sharedassets4.assets:151" {
            return Ok(());
        }
        if native {
            check(dt.is_finite() && (0.0..=0.25).contains(&dt), "invalid native ItemShip delta")?;
            let elapsed = self.native_clip_elapsed + f64::from(dt);
            if let Some(target) = self.playback.native_target_seconds(elapsed) {
                // A long frame can cover more than the safe 250 ms source
                // interval. Commit every intermediate collision sample in order.
                while self.playback.committed().seconds < target {
                    let step = (target - self.playback.committed().seconds).min(0.25);
                    let sample = self.playback.sample(step)?;
                    self.commit_motion(session, world, sample)?;
                }
                self.native_clip_elapsed = elapsed;
                return Ok(());
            }
        }
        let next = self.playback.sample(dt)?;
        if next.seconds == self.playback.committed().seconds {
            if next.clip.source_ref == "sharedassets4.assets:153" {
                self.change(world, SupplyAnimation::IdleGone)?;
            }
            return Ok(());
        }
        self.commit_motion(session, world, next)
    }

    fn commit_motion(
        &mut self, session: &mut MissionSession, world: &mut ShipCollision, next: SupplySample,
    ) -> F<()> {
        // Physical geometry succeeds before the authored landed event can make the order openable.
        self.apply(world, next)?;
        if next.crosses_landed_event {
            check(
                session.local_dropship_clip_time(next.clip.source_ref, next.seconds)?,
                "same-frame physical ItemShipLand sample did not deliver original event",
            )?;
        }
        Ok(())
    }
    pub(crate) fn supports_delivery(&self,p:&lre_original_mission_session::CollectionIntent)->bool {
        SLOTS.get(p.spawn_slot as usize)==Some(&p.spawn_transform_ref.as_str()) && self.grab_rules.is_some() && self.power_profile.is_some() && self.rules_drop.is_some() && ((p.item_asset_ref==F_ITEM && p.prefab_ref==F_PREFAB && p.metadata_item_id==6) || (self.pro_admitted && self.pro.is_some() && p.item_asset_ref==pro::ITEM && p.prefab_ref==pro::PREFAB && p.metadata_item_id==1))
    }
    pub fn can_open_flashlight_order(&self, session: &MissionSession) -> bool {
        self.can_open(session)
            && session.preview_supply_items().is_ok_and(|previews| {
                !previews.is_empty()
                    && previews.iter().all(|p| self.supports_delivery(p))
            })
    }
    pub fn can_open(&self, session: &MissionSession) -> bool {
        session.supply_phase() == SupplyPhase::WaitingCollection
            && !session.crew_departure_pending()
            && self.applied.as_ref().is_some_and(|f| {
                f.boxes
                    .iter()
                    .any(|b| b.collider_id == "level4:4612" && b.active)
            })
    }
    /// Called only after the actual player ray picks the bound nearby InteractTrigger.
    pub fn open_after_ray(
        &mut self,
        session: &mut MissionSession,
        world: &mut ShipCollision,
    ) -> F<usize> {
        check(
            self.can_open(session),
            "original ItemShip still has no accessible paid order",
        )?;
        let previews = session.preview_supply_items()?;
        check(!previews.is_empty() && previews.iter().all(|p| self.supports_delivery(p)),
            "Source prefab or runtime presentation unavailable; paid order unchanged")?;
        let frame = self
            .applied
            .as_ref()
            .ok_or("ItemShip has no accepted physical frame")?;
        let end_id=self.next_instance.checked_add(previews.len() as u64).ok_or("instance counter exhausted")?;
        let spawn = previews
            .iter().enumerate()
            .map(|(seq,p)| {
                let index = p.spawn_slot as usize;
                let position = frame.slots[index];
                if p.item_asset_ref==pro::ITEM {return self.pro.as_ref().unwrap().0.spawn(self.next_instance+seq as u64,SLOTS[index],position)}
                FlashlightPlacement {
                    instance_id:self.next_instance+seq as u64,inside_factory:false,
                    item_asset_ref: F_ITEM,
                    prefab_ref: F_PREFAB,
                    slot_transform_id: SLOTS[index],
                    world_position: position,
                    world_rotation_xyzw: [0., 0., 0., 1.],
                    collider_source_id: "sharedassets1.assets:15815",
                    collider_center: std::array::from_fn(|i| position[i] + self.box_offset[i]),
                    collider_axis_sizes: self.box_size,
                }
            })
            .collect::<Vec<_>>();
        // The spawn reads the slot position of the physically applied *landing* frame.
        // DoorsOpen animation starts after the source spawn action and can move the pod afterward.
        let result = session.open_supply()?;
        check(
            result == previews,
            "supply order changed during local synchronous open",
        )?;
        self.next_instance=end_id;
        self.placements.extend(spawn);
        self.change(world, SupplyAnimation::Opening)?;
        Ok(result.len())
    }
    pub fn frame(&self) -> Option<&SupplyRenderFrame> {
        self.applied.as_ref().map(|s| &s.render)
    }
    pub(crate) fn set_pro_presentation(&mut self,ready:bool){self.pro_admitted=ready&&self.pro.is_some()}
    fn profile_for(&self,item:&str)->Option<PowerProfile>{match item {F_ITEM=>self.power_profile,pro::ITEM=>Some(self.pro.as_ref()?.0.power),_=>None}}
    pub(crate) fn pro_slots(&self)->u8{[0,1,2,3,50].iter().enumerate().fold(0,|mask,(i,&slot)|mask|(u8::from(self.inventory.entry(slot).is_some_and(|e|e.placement.item_asset_ref==pro::ITEM))<<i))}
    pub(crate) fn pro_weight(&self)->f32{self.pro.as_ref().map_or(0.,|p|p.0.carry_extra * self.pro_slots().count_ones() as f32)}
    #[cfg(feature="live-return")]
    pub(crate) fn snapshot_ship_cargo(&self,frame:&super::campaign_cargo::ShipFrame)->F<CargoSupplyRestoreCheck>{
        use super::campaign_cargo::ShipItem;
        check(self.inventory.slot_ids().iter().all(Option::is_none),"Put carried items down inside the ship before saving cargo")?;
        let mut items=Vec::new();
        for p in &self.placements{
            if p.inside_factory||!frame.contains(p.world_position){continue}
            let profile=self.profile_for(p.item_asset_ref).ok_or("unsupported boarded item; no overwrite")?;
            let charge=match self.loose.get(&p.instance_id){
                Some(l)=>{check(l.fall.is_none(),"boarded item still falling; no overwrite")?;l.power.ok_or("boarded flashlight has no battery state")?.charge()},
                // An untouched delivered flashlight is initialized by this exact
                // source profile when first picked up in the ordinary runtime.
                None=>profile.initial_charge,
            };
            items.push(ShipItem{id:p.instance_id,source_item:p.item_asset_ref.into(),scrap_value:None,
                ship_position:frame.local(p.world_position),ship_rotation:p.world_rotation_xyzw,battery_charge:Some(charge)});
        }
        Ok(CargoSupplyRestoreCheck{items,next_instance:self.next_instance})
    }
    #[cfg(feature="live-return")]
    pub(crate) fn prepare_ship_restore(&self,frame:&super::campaign_cargo::ShipFrame,cargo:&super::campaign_cargo::ShipCargo)->F<CargoSupplyRestore>{
        check(self.placements.is_empty()&&self.loose.is_empty()&&self.inventory.slot_ids().iter().all(Option::is_none),"cannot restore items over live inventory")?;
        let mut placements=Vec::new();let mut loose=std::collections::BTreeMap::new();
        for item in &cargo.items{
            if item.source_item=="sharedassets1.assets:17515"{continue}
            let pos=frame.world(item.ship_position)?;
            let (mut p,offset)=match item.source_item.as_str(){
                F_ITEM=>(FlashlightPlacement{instance_id:item.id,inside_factory:false,item_asset_ref:F_ITEM,prefab_ref:F_PREFAB,
                    slot_transform_id:"level3:2596",world_position:pos,world_rotation_xyzw:item.ship_rotation,
                    collider_source_id:"sharedassets1.assets:15815",collider_center:pos,collider_axis_sizes:self.box_size},self.box_offset),
                pro::ITEM=>{
                    let def=&self.pro.as_ref().filter(|_|self.pro_admitted).ok_or("saved Pro flashlight presentation unavailable")?.0;
                    (def.spawn(item.id,"level3:2596",pos),def.offset)
                }
                _=>return Err("unsupported saved ship item".into())
            };
            let profile=self.profile_for(p.item_asset_ref).ok_or("missing saved flashlight battery profile")?;
            let power=super::flashlight_power::PowerState::from_saved(&profile,item.battery_charge.ok_or("missing saved battery")?)?;
            let q=item.ship_rotation.map(|v|v as f32);let off=super::flashlight_drop::rotate(q,offset.map(|v|v as f32));
            p.world_rotation_xyzw=item.ship_rotation;p.collider_center=std::array::from_fn(|i|pos[i]+off[i] as f64);
            check(loose.insert(item.id,Loose{power:Some(power),fall:None}).is_none(),"duplicate saved flashlight ID")?;
            placements.push(p);
        }
        Ok(CargoSupplyRestore{placements,loose,next_instance:cargo.next_instance})
    }
    #[cfg(feature="live-return")]
    pub(crate) fn apply_ship_restore(&mut self,restore:CargoSupplyRestore){
        self.placements=restore.placements;self.loose=restore.loose;self.next_instance=restore.next_instance;
    }
    pub fn placements(&self) -> &[FlashlightPlacement] {
        &self.placements
    }
    pub(crate) fn preview_synced_prop_id(&self)->F<u64>{
        self.next_instance.checked_add(1).ok_or("instance counter exhausted")?;
        Ok(self.next_instance)
    }
    pub(crate) fn allocate_synced_prop(&mut self)->F<u64>{let id=self.next_instance;self.next_instance=id.checked_add(1).ok_or("instance counter exhausted")?;Ok(id)}
    pub(crate) fn can_reserve_two_hand(&self)->bool{self.inventory.first_empty(ItemRules{scrap:true,two_handed:true,disallow_utility:false}).is_some()}
    pub(crate) fn held_items_mut(&mut self)->&mut HeldFlashlights{&mut self.inventory}
    pub fn slot_ids(&self)->[Option<u64>;5]{self.inventory.slot_ids()}
    pub(crate) fn slot_item_sources(&self)->[Option<&'static str>;5]{
        [0,1,2,3,50].map(|slot|self.inventory.entry(slot).map(|e|e.placement.item_asset_ref))
    }
    pub fn held(&self) -> usize {
        self.inventory.count()
    }
    pub fn utility_item(&self) -> Option<&'static str> {
        self.inventory.utility_item()
    }
    pub fn selected_slot(&self) -> Option<u8> {
        self.inventory.selected()
    }
    pub fn available_slot(&self) -> Option<u8> {
        self.inventory.first_empty(self.grab_rules?)
    }
    /// The caller has just validated a visible original layer-6 prop ray and layer-30 linecast.
    /// This is a local accepted grab for an unshared playtest, not a Unity/netcode exchange.
    pub fn grab_after_rays(&mut self, index: usize) -> F<Option<u8>> {
        let Some(rules) = self.grab_rules else {
            return Ok(None);
        };
        let Some(slot) = self.inventory.first_empty(rules) else {
            return Ok(None);
        };
        let Some(item) = self.placements.get(index) else {
            return Ok(None);
        };
        check(
            matches!((item.item_asset_ref,item.prefab_ref,item.collider_source_id),(F_ITEM,F_PREFAB,"sharedassets1.assets:15815")|(pro::ITEM,pro::PREFAB,pro::COLLIDER)),
            "non-Flashlight instance cannot enter native pickup",
        )?;
        let instance=item.instance_id;let power=self.profile_for(item.item_asset_ref);
        if self.inventory.accept_local(item.clone(), slot, rules) {
            if let Some(saved)=self.loose.remove(&instance).and_then(|s|s.power){
                check(self.inventory.restore_power(slot,saved),"duplicate re-grabbed power state")?;
            } else if let Some(power) = &power {
                check(
                    self.inventory.attach_power(power, slot),
                    "source Flashlight power was already bound to this instance",
                )?;
            }
            self.seconds_since_item_command = 0.;
            self.placements.remove(index);
            Ok(Some(slot))
        } else {
            Ok(None)
        }
    }
    pub fn active_beam(&self) -> Option<FlashlightBeam> {
        if let Some((slot, state)) = self.inventory.selected_power() {
            if state.on() {
                let profile=self.profile_for(self.inventory.entry(slot)?.placement.item_asset_ref)?;
                return Some(FlashlightBeam {
                    spot: profile.spot,
                    glow: profile.glow,
                    charge: state.charge(),
                    slot,
                    uses_helmet_light: false,
                    has_glow: true,
                });
            }
        }
        let (slot, state) = self.inventory.helmet_power()?;let profile=self.profile_for(self.inventory.entry(slot)?.placement.item_asset_ref)?;
        Some(FlashlightBeam {
            spot: profile.helmet,
            glow: profile.glow,
            charge: state.charge(),
            slot,
            uses_helmet_light: true,
            has_glow: false,
        })
    }
    pub fn loose_beam(&self,inside:bool)->Option<(FlashlightBeam,[f32;3],[f32;4])>{
        let mut available=self.placements.iter().filter(|x|x.inside_factory==inside).filter_map(|x|Some((x,self.loose.get(&x.instance_id)?.power?))).filter(|(_,power)|power.on());
        let(x,state)=available.next()?;let p=self.profile_for(x.item_asset_ref)?; // Renderer currently supports one source optical projector for this local client.
        Some((FlashlightBeam{spot:p.spot,glow:p.glow,charge:state.charge(),slot:0,uses_helmet_light:false,has_glow:true},x.world_position.map(|n|n as f32),x.world_rotation_xyzw.map(|n|n as f32)))
    }
    fn switch_slot(&mut self, select: impl FnOnce(&mut HeldFlashlights) -> Option<u8>) -> Option<u8> {
        if self.seconds_since_item_command < 0.3
            || self.inventory.count() == 0
            || self.inventory.two_hand_id().is_some()
            || self.power_profile.is_none()
        {
            return None;
        }
        let changed = select(&mut self.inventory)?;
        self.seconds_since_item_command = 0.;
        Some(changed)
    }
    pub fn switch_utility(&mut self) -> Option<u8> {
        self.switch_slot(|inventory| Some(inventory.utility()))
    }
    pub fn scroll_item(&mut self, forward: bool) -> Option<u8> {
        self.switch_slot(|inventory| Some(inventory.scroll(forward)))
    }
    pub fn select_inventory_slot(&mut self, slot: u8) -> Option<u8> {
        self.switch_slot(|inventory| inventory.select_normal(slot))
    }
    pub fn inventory_charges(&self) -> [Option<f32>; 4] {
        self.inventory.normal_charges()
    }
    pub fn equipped(&self) -> Option<EquippedFlashlight> {
        let (slot, state) = self.inventory.selected_power()?;
        let place=&self.inventory.entry(slot)?.placement;
        Some(EquippedFlashlight {
            slot,
            prefab_ref: place.prefab_ref,
            local_item_holder: "level3:2945",
            bulb_renderer: if place.prefab_ref==pro::PREFAB{pro::RENDERER}else{"sharedassets1.assets:13926"},
            bulb_material_slot: 1,
            bulb_material_ref: if state.on() {
                "sharedassets1.assets:125"
            } else {
                "sharedassets1.assets:92"
            },
        })
    }
    pub fn selected_charge(&self) -> Option<f32> {
        self.inventory.selected_power().map(|(_, b)| b.charge())
    }
    pub fn flashlight_event(&mut self) -> Option<FlashlightEvent> {
        self.last_flashlight_event.take()
    }
    pub fn activate_flashlight(&mut self) -> bool {
        let Some(profile) = self.inventory.selected_entry().and_then(|e|self.profile_for(e.placement.item_asset_ref)) else {
            return false;
        };
        if self.seconds_since_item_command < 0.075 || self.inventory.selected_power().is_none() {
            return false;
        }
        // ActivateItem_performed resets the player command delay even if RequireCooldown rejected.
        self.seconds_since_item_command = 0.;
        let result = self.inventory.activate_selected(&profile);
        if let Some(event) = result {
            self.last_flashlight_event = Some(event);
        }
        result.is_some()
    }
    pub fn selected_instance(&self)->Option<u64>{Some(self.inventory.selected_entry()?.placement.instance_id)}
    pub fn drop_offset(&self)->Option<f32>{self.drop_rules().map(|r|r.offset)}
    fn drop_rules(&self)->Option<&super::flashlight_drop::DropRules>{if self.inventory.selected_entry()?.placement.item_asset_ref==pro::ITEM{Some(&self.pro.as_ref()?.1)}else{self.rules_drop.as_ref()}}
    pub fn drop_at_floor(&mut self,held_pos:[f32;3],held_rot:[f32;4],target:[f32;3],yaw_deg:f32,inside:bool)->Option<u64>{
        if self.seconds_since_item_command<0.2{return None}
        let instance=self.selected_instance()?; if self.loose.contains_key(&instance){return None}
        let fall=super::flashlight_drop::Fall::new(self.drop_rules()?,held_pos,held_rot,target,yaw_deg)?;
        let mut entry=self.inventory.remove_selected(instance)?;entry.placement.inside_factory=inside;
        entry.placement.world_position=held_pos.map(f64::from);entry.placement.world_rotation_xyzw=held_rot.map(f64::from);
        let offset=if entry.placement.item_asset_ref==pro::ITEM{self.pro.as_ref()?.0.offset}else{self.box_offset};let off=super::flashlight_drop::rotate(held_rot,offset.map(|v|v as f32));
        entry.placement.collider_center=std::array::from_fn(|i|f64::from(held_pos[i]+off[i]));
        self.placements.push(entry.placement);self.loose.insert(instance,Loose{power:entry.power,fall:Some(fall)});
        self.seconds_since_item_command=0.;Some(instance)
    }
    pub fn update_flashlight(&mut self, dt: f32) {
        if let Some(r)=&self.rules_drop{
            for p in &mut self.placements{let Some(loose)=self.loose.get_mut(&p.instance_id)else{continue};
                let (r,offset,profile)=if p.item_asset_ref==pro::ITEM{let Some((def,r))=self.pro.as_ref()else{continue};(r,def.offset,Some(&def.power))}else{(r,self.box_offset,self.power_profile.as_ref())};
                if let(Some(state),Some(profile))=(&mut loose.power,profile){if let Some(e)=state.update(dt,profile){self.last_flashlight_event=Some(e)}}
                if let Some(f)=&mut loose.fall{let(pos,q,end)=f.step(dt,r);
                    p.world_position=pos.map(f64::from);p.world_rotation_xyzw=q.map(f64::from);
                    let off=super::flashlight_drop::rotate(q,offset.map(|v|v as f32));
                    p.collider_center=std::array::from_fn(|i|f64::from(pos[i]+off[i])); if end{loose.fall=None;}
                }
            }
        }
        self.seconds_since_item_command = (self.seconds_since_item_command + dt).min(1.0);
        if let Some(profile) = self.power_profile {
            if let Some(event) = self.inventory.update_all_power(dt, &profile,self.pro.as_ref().map(|p|&p.0.power)) {
                self.last_flashlight_event = Some(event);
            }
        }
    }
    pub fn flashlight_hit(&self,inside_factory:bool,origin:Vec3,dir:Vec3,range:f32,blocker:Option<f32>)->Option<usize>{self.flashlight_hit_distance(inside_factory,origin,dir,range,blocker).map(|(i,_)|i)}
    pub(crate) fn flashlight_hit_distance(
        &self,inside_factory:bool,
        origin: Vec3,
        dir: Vec3,
        range: f32,
        blocker: Option<f32>,
    ) -> Option<(usize,f32)> {
        let d = super::unit(dir).ok()?;
        self.placements
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                if f.inside_factory!=inside_factory {return None}
                let q=f.world_rotation_xyzw.map(|x|x as f32);let inv=[-q[0],-q[1],-q[2],q[3]];
                let local=super::flashlight_drop::rotate(inv,std::array::from_fn(|a|origin[a]-f.collider_center[a] as f32));
                let dir=super::flashlight_drop::rotate(inv,d);
                let mut start = 0.0f64;
                let mut end = f64::from(range.min(blocker.unwrap_or(range)));
                let inside = (0..3).all(|a| {
                    f64::from(local[a]).abs()
                        <= f.collider_axis_sizes[a] * 0.5
                });
                if inside {
                    return None;
                }
                for a in 0..3 {
                    let x = f64::from(local[a]);
                    let r = f.collider_axis_sizes[a] * 0.5;
                    let v = f64::from(dir[a]);
                    if v.abs() < 1e-10 {
                        if x.abs() > r {
                            return None;
                        }
                    } else {
                        let p = (-r - x) / v;
                        let q = (r - x) / v;
                        start = start.max(p.min(q));
                        end = end.min(p.max(q));
                        if end < start {
                            return None;
                        }
                    }
                }
                Some((i, start))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i,d)| (i,d as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CollisionFilter, TriggerPolicy, DT};
    use lre_original_mission_session::{assets::Sources, replay::author_landing};
    #[test]
    fn native_fast_delivery_arrives_in_three_seconds_and_opens_in_half_a_second() -> F<()> {
        for (dt, flight_ticks, door_ticks) in [(DT, 180, 30), (0.25, 12, 2)] {
            verify_native_timing(dt, flight_ticks, door_ticks)?;
        }
        Ok(())
    }
    fn verify_native_timing(dt:f32,flight_ticks:usize,door_ticks:usize)->F<LiveSupply>{verify_native_order(dt,flight_ticks,door_ticks,false)}
    fn verify_native_order(dt: f32, flight_ticks: usize, door_ticks: usize,pro_order:bool) -> F<LiveSupply> {
        let order=if pro_order{"buy pro flashlight 2"}else{"buy flashlight 2"};
        verify_native_payload(dt,flight_ticks,door_ticks,&[order,"confirm"],if pro_order{4}else{30},pro_order)
    }
    fn verify_native_payload(dt:f32,flight_ticks:usize,door_ticks:usize,orders:&[&str],credits:i32,pro_order:bool)->F<LiveSupply>{
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let dir=root.join("assets");
        let refs=Sources::load(&dir,1)?;
        let mut session=MissionSession::new_native(refs.clone());
        let mut supply=LiveSupply::load(&dir)?;
        if pro_order {
            let mut denied=MissionSession::new_native(refs.clone());
            denied.submit_terminal_checked("buy pro flashlight 2",|p|supply.supports_delivery(p))?;
            assert!(denied.submit_terminal_checked("confirm",|p|supply.supports_delivery(p)).is_err());
            assert_eq!(denied.credits(),60);
            supply.set_pro_presentation(true);
        }
        for cmd in orders.iter().copied().chain(["route experimentation","confirm"]) {
            session.submit_terminal_checked(cmd,|p|supply.supports_delivery(p))?;
        }
        author_landing(refs,&mut session)?;
        let mut world=ShipCollision::load_experimentation(dir.join("experimentation-world-fixture/collision-manifest.json"))?;
        supply.prepare(&mut world)?;
        for _ in 0..120 {
            let f=session.advance_frame(DT)?;
            assert!(f.supply.launch.is_none());
            supply.after_round_tick(&mut session,DT,false,false,&mut world)?;
        }
        assert!(!supply.can_open(&session));
        session.local_crew_touchdown()?;
        for tick in 1..=flight_ticks {
            let f=session.advance_frame(dt)?;
            assert_eq!(f.supply.launch.is_some(), tick == 1);
            supply.after_round_tick(&mut session,dt,f.supply.launch.is_some(),f.supply.leave_notice,&mut world)?;
            assert_eq!(supply.can_open_flashlight_order(&session), tick == flight_ticks);
            assert!(supply.placements().is_empty());
        }
        let phase=supply.frame().unwrap();
        assert_eq!(phase.clip_source_id,"sharedassets4.assets:152");
        assert!((phase.seconds - 6.266667).abs() < 0.00001);
        assert_eq!(session.credits(),credits);
        // Exercise the post-ray callback here. The following test separately
        // validates how the actual standing player targets that trigger.
        assert_eq!(supply.open_after_ray(&mut session, &mut world)?, 2);
        assert!(supply.open_after_ray(&mut session, &mut world).is_err());
        let ids: Vec<_> = supply.placements().iter().map(|p| p.instance_id).collect();
        assert_ne!(ids[0], ids[1]);
        for tick in 1..=door_ticks {
            let f = session.advance_frame(dt)?;
            assert!(f.supply.launch.is_none() && !f.supply.leave_notice);
            supply.after_round_tick(&mut session, dt, false, false, &mut world)?;
            let pose = supply.frame().unwrap();
            assert_eq!(pose.clip_source_id, "sharedassets4.assets:154");
            assert_eq!(pose.seconds >= 1. / 3., tick == door_ticks);
            assert!(!supply.can_open(&session));
        }
        assert_eq!(supply.placements().iter().map(|p| p.instance_id).collect::<Vec<_>>(), ids);
        assert_eq!(session.collected().len(), 2);
        assert_eq!(session.credits(), credits);
        println!("native physical landing and door clips: {flight_ticks} + {door_ticks} ticks at {dt}s");
        Ok(supply)
    }
    #[test]
    fn delivered_mixed_items_keep_per_slot_identity_and_per_item_optics()->F<()>{
        for orders in [["buy flashlight 1","confirm","buy pro flashlight 1","confirm"],["buy pro flashlight 1","confirm","buy flashlight 1","confirm"]]{
            let mut s=verify_native_payload(0.25,12,2,&orders,17,true)?;
            let primary=s.placements()[0].item_asset_ref;let secondary=s.placements()[1].item_asset_ref;
            let ids=[s.placements()[0].instance_id,s.placements()[1].instance_id];
            assert_ne!(primary,secondary);
            assert_eq!(s.grab_after_rays(0)?,Some(50));assert_eq!(s.slot_item_sources(),[None,None,None,None,Some(primary)]);
            assert_eq!(s.grab_after_rays(0)?,Some(0));assert_eq!(s.slot_item_sources(),[Some(secondary),None,None,None,Some(primary)]);
            assert_eq!(s.slot_ids(),[Some(ids[1]),None,None,None,Some(ids[0])]);
            for (slot,item) in [(0,secondary),(50,primary)]{
                s.update_flashlight(0.31);
                if slot==50{assert_eq!(s.switch_utility(),Some(50))}
                let is_pro=item==pro::ITEM;
                assert_eq!(s.equipped().unwrap().prefab_ref,if is_pro{pro::PREFAB}else{F_PREFAB});
                s.update_flashlight(0.31);
                assert!(s.activate_flashlight());
                assert_eq!(s.active_beam().unwrap().spot.source_id,if is_pro{"sharedassets1.assets:16721"}else{"sharedassets1.assets:16744"});
                let profile=s.profile_for(item).unwrap();s.update_flashlight(profile.use_cooldown.max(0.25)+0.01);assert!(s.selected_charge().unwrap()<1.);
                assert!(s.activate_flashlight());
            }
            assert_eq!(s.slot_item_sources(),[Some(secondary),None,None,None,Some(primary)]);
        }
        Ok(())
    }
    #[test]
    fn pro_paid_drop_box_battery_and_item_identity()->F<()>{
        let mut s=verify_native_order(0.25,12,2,true)?;
        assert_eq!(s.placements().len(),2);
        let id=s.placements()[0].instance_id;
        for p in s.placements(){assert_eq!((p.item_asset_ref,p.prefab_ref,p.collider_source_id),(pro::ITEM,pro::PREFAB,pro::COLLIDER));}
        let center=s.placements()[0].collider_center.map(|q|q as f32);
        let origin=[center[0],center[1]+0.5,center[2]];
        let hit=s.flashlight_hit(false,origin,[0.,-1.,0.],1.,None).ok_or("Pro collider ray miss")?;
        assert_eq!(s.placements()[hit].instance_id,id);assert_eq!(s.flashlight_hit(false,origin,[0.,-1.,0.],1.,Some(0.001)),None);
        assert_eq!(s.grab_after_rays(hit)?,Some(50));assert_eq!(s.pro_slots(),16);
        assert!((s.pro_weight()-0.05).abs()<0.00001);
        s.update_flashlight(0.31);assert!(s.activate_flashlight());assert_eq!(s.active_beam().unwrap().spot.source_id,"sharedassets1.assets:16721");
        s.update_flashlight(0.25);let charge=s.selected_charge().unwrap();assert!((charge-(1.-0.25/300.)).abs()<0.00001);
        assert_eq!(s.equipped().unwrap().prefab_ref,pro::PREFAB);
        assert_eq!(s.drop_at_floor([0.,1.,0.],[0.,0.,0.,1.],[0.,0.12,0.],0.,false),Some(id));
        assert_eq!(s.pro_slots(),0);assert_eq!(s.pro_weight(),0.);
        for _ in 0..80{s.update_flashlight(DT);}
        let (loose,_,_)=s.loose_beam(false).ok_or("dropped Pro should remain lit")?;
        assert!(loose.charge<charge);assert_eq!(loose.spot.cookie_source_id,Some(pro::COOKIE));
        let p=s.placements().iter().find(|p|p.instance_id==id).unwrap();
        let c=p.collider_center.map(|q|q as f32);
        let hit=s.flashlight_hit(false,[c[0],c[1]+0.6,c[2]],[0.,-1.,0.],1.,None).ok_or("settled Pro collider missed")?;
        assert_eq!(s.grab_after_rays(hit)?,Some(50));assert_eq!(s.selected_instance(),Some(id));
        assert_eq!(s.selected_charge(),Some(loose.charge));s.update_flashlight(0.31);s.switch_utility().unwrap();
        assert_eq!(s.active_beam().unwrap().spot.source_id,"level3:4642");
        Ok(())
    }
    #[test]
    fn hotkeys_share_wheel_delay_and_report_only_actual_normal_slot_power() -> F<()> {
        let mut supply = verify_native_timing(0.25, 12, 2)?;
        assert_eq!(supply.grab_after_rays(0)?, Some(50));
        assert_eq!(supply.inventory_charges(), [None; 4]);
        assert_eq!(supply.grab_after_rays(0)?, Some(0));
        let ids = supply.slot_ids();
        assert_eq!(supply.inventory_charges(), [Some(1.), None, None, None]);
        assert_eq!(supply.select_inventory_slot(3), None);
        supply.update_flashlight(0.31);
        assert!(supply.activate_flashlight());
        supply.update_flashlight(0.29);
        assert_eq!(supply.select_inventory_slot(3), None);
        supply.update_flashlight(0.02);
        assert_eq!(supply.select_inventory_slot(50), None);
        assert_eq!(supply.select_inventory_slot(0), None);
        assert_eq!(supply.select_inventory_slot(3), Some(3));
        assert_eq!(supply.scroll_item(true), None);
        assert_eq!(supply.switch_utility(), None);
        assert!(supply.active_beam().unwrap().uses_helmet_light);
        let previous = supply.inventory_charges()[0].unwrap();
        assert!(previous > 0. && previous < 1.);
        supply.update_flashlight(0.31);
        assert!(supply.inventory_charges()[0].unwrap() < previous);
        assert_eq!(supply.select_inventory_slot(0), Some(0));
        assert!(!supply.active_beam().unwrap().uses_helmet_light);
        assert_eq!(supply.inventory_charges()[0], supply.selected_charge());
        assert_eq!(supply.slot_ids(), ids);
        Ok(())
    }
    #[test]
    fn original_flashlights_spawn_only_after_grounded_nearby_source_raycast() -> F<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let dir = root.join("assets");
        let refs = Sources::load(&dir, 1)?;
        let mut session = MissionSession::new(refs.clone());
        for cmd in [
            "buy flashlight 2",
            "confirm",
            "route experimentation",
            "confirm",
        ] {
            session.submit_terminal(cmd)?;
        }
        let _ = author_landing(refs.clone(), &mut session)?;
        let mut world = ShipCollision::load_experimentation(
            dir.join("experimentation-world-fixture/collision-manifest.json"),
        )?;
        let mut supply = LiveSupply::load(&dir)?;
        supply.prepare(&mut world)?;
        for _ in 0..10 {
            let frame = session.advance_frame(0.25)?;
            supply.after_round_tick(
                &mut session,
                0.25,
                frame.supply.launch.is_some(),
                frame.supply.leave_notice,
                &mut world,
            )?;
        }
        assert_eq!(
            supply.frame().unwrap().clip_source_id,
            "sharedassets4.assets:151"
        );
        assert!(!supply.can_open(&session));
        session.local_crew_touchdown()?;
        for _ in 0..80 {
            let frame = session.advance_frame(0.25)?;
            supply.after_round_tick(
                &mut session,
                0.25,
                frame.supply.launch.is_some(),
                frame.supply.leave_notice,
                &mut world,
            )?;
        }
        assert_eq!(
            supply.frame().unwrap().clip_source_id,
            "sharedassets4.assets:151"
        );
        let f = session.advance_frame(DT)?;
        assert!(f.supply.launch.is_some());
        supply.after_round_tick(&mut session, DT, true, false, &mut world)?;
        assert_eq!(
            supply.frame().unwrap().clip_source_id,
            "sharedassets4.assets:152"
        );
        assert_eq!(supply.frame().unwrap().seconds, 0.);
        for _ in 0..25 {
            let frame = session.advance_frame(0.25)?;
            supply.after_round_tick(
                &mut session,
                0.25,
                frame.supply.launch.is_some(),
                frame.supply.leave_notice,
                &mut world,
            )?;
        }
        assert_eq!(supply.frame().unwrap().seconds, 6.25);
        assert!(supply.placements().is_empty() && !supply.can_open(&session));
        let next = session.advance_frame(0.017)?;
        supply.after_round_tick(
            &mut session,
            0.017,
            next.supply.launch.is_some(),
            next.supply.leave_notice,
            &mut world,
        )?;
        assert!(supply.can_open(&session));
        assert_eq!(session.credits(), 30);
        let source_player = crate::source::Source::load(&root)?;
        let collision =
            world.filter_for_unity_layer(source_player.player.layer, TriggerPolicy::Exclude)?;
        let interaction = CollisionFilter {
            layer_mask: source_player.interact_mask,
            triggers: TriggerPolicy::Include,
            ..Default::default()
        };
        let trigger = world
            .world_bounds("level4:4612")
            .ok_or("animated pick box missing")?;
        let target: Vec3 = std::array::from_fn(|i| (trigger[0][i] + trigger[1][i]) * 0.5);
        // Probe real standing surfaces around the authenticated cargo pod; this is a geometry
        // acceptance, not proof of walking a player here from the crew ship.
        let mut hit_near = None;
        'probe: for q in -14..=14 {
            for p in -14..=14 {
                let [x, z] = [target[0] + p as f32 * 0.2, target[2] + q as f32 * 0.2];
                let Some(floor) = world.raycast([x, 12., z], [0., -1., 0.], 25., collision)? else {
                    continue;
                };
                if floor.world_normal[1]
                    < source_player.player.slope_limit_degrees.to_radians().cos()
                    || floor
                        .source
                        .ancestry
                        .iter()
                        .any(|a| a["id"] == "level4:1466")
                {
                    continue;
                }
                let y = floor.world_point[1] + 0.002;
                let origin = [x, y + source_player.eye[1], z];
                let centre = [x, y + source_player.player.dimensions.height * 0.5, z];
                if !world
                    .overlaps_capsule(centre, source_player.player.dimensions, collision)?
                    .is_empty()
                {
                    continue;
                }
                let Some(hit) = world.raycast(
                    origin,
                    crate::sub(target, origin),
                    source_player.grab_distance,
                    interaction,
                )?
                else {
                    continue;
                };
                if hit.source.collider_id == "level4:4612" {
                    hit_near = Some((origin, hit.distance_m, floor.source.collider_id.clone()));
                    break 'probe;
                }
            }
        }
        let (origin, ray_m, ground) = hit_near
            .ok_or("no three-metre unobstructed ray from an actually grounded source pose")?;
        let skip = [origin[0] + 10., origin[1], origin[2]];
        let no_hit = world.raycast(
            skip,
            crate::sub(target, skip),
            source_player.grab_distance,
            interaction,
        )?;
        assert!(!no_hit.is_some_and(|h| h.source.collider_id == "level4:4612"));
        assert_eq!(supply.open_after_ray(&mut session, &mut world)?, 2);
        assert_eq!(session.credits(), 30);
        let f = supply.placements();
        assert_eq!(
            [f[0].slot_transform_id, f[1].slot_transform_id],
            ["level4:1738", "level4:1405"]
        );
        assert!(f.iter().all(|p| p.prefab_ref == "sharedassets1.assets:6302"
            && p.collider_source_id == "sharedassets1.assets:15815"));
        assert!((f[0].world_position[1] - 0.628478728).abs() < 2e-6);
        assert!((f[1].world_position[0] - (-39.120400581)).abs() < 2e-6);
        println!(
            "Original :4612 ray {:.4} m from {:?} on {}; paid Flashlight spawn {:?} and {:?}",
            ray_m, origin, ground, f[0].world_position, f[1].world_position
        );
        assert_eq!(
            supply.frame().unwrap().clip_source_id,
            "sharedassets4.assets:154"
        );
        assert!(!supply.can_open(&session));
        assert!(supply.open_after_ray(&mut session, &mut world).is_err());
        assert_eq!(session.credits(), 30);
        for _ in 0..21 {
            let frame = session.advance_frame(DT)?;
            supply.after_round_tick(
                &mut session,
                DT,
                frame.supply.launch.is_some(),
                frame.supply.leave_notice,
                &mut world,
            )?;
        }
        let mut earned = None;
        'pick: for (idx, item) in supply.placements().iter().enumerate() {
            let c = item.collider_center.map(|x| x as f32);
            for z in -14..=14 {
                for x in -14..=14 {
                    let [x, z] = [c[0] + x as f32 * 0.2, c[2] + z as f32 * 0.2];
                    let Some(floor) = world.raycast([x, 12., z], [0., -1., 0.], 25., collision)?
                    else {
                        continue;
                    };
                    if floor.world_normal[1]
                        < source_player.player.slope_limit_degrees.to_radians().cos()
                        || floor
                            .source
                            .ancestry
                            .iter()
                            .any(|a| a["id"] == "level4:1466")
                    {
                        continue;
                    }
                    let y = floor.world_point[1] + 0.002;
                    let origin = [x, y + source_player.eye[1], z];
                    let center = [x, y + source_player.player.dimensions.height * 0.5, z];
                    if !world
                        .overlaps_capsule(center, source_player.player.dimensions, collision)?
                        .is_empty()
                    {
                        continue;
                    }
                    let d = crate::sub(c, origin);
                    let block = world
                        .raycast(origin, d, source_player.grab_distance, interaction)?
                        .map(|h| h.distance_m);
                    if supply.flashlight_hit(false,origin, d, source_player.grab_distance, block)
                        != Some(idx)
                    {
                        continue;
                    }
                    let line = crate::sub(
                        crate::add(item.world_position.map(|x| x as f32), [0., 0.16, 0.]),
                        origin,
                    );
                    let f = CollisionFilter {
                        layer_mask: 1 << 30,
                        triggers: TriggerPolicy::Exclude,
                        ..Default::default()
                    };
                    if world
                        .raycast(origin, line, crate::length(line), f)?
                        .is_some()
                    {
                        continue;
                    }
                    earned = Some((idx, origin, c, floor.source.collider_id.clone()));
                    break 'pick;
                }
            }
        }
        let (index, eye, target, floor) =
            earned.ok_or("no physical original Flashlight ray from a grounded capsule")?;
        println!("Source Flashlight actual collider ray index {index} from {eye:?} to {target:?} on {floor}");
        let expected = supply
            .available_slot()
            .ok_or("original local pickup field fixture missing")?;
        assert_eq!(expected, 50);
        assert_eq!(supply.grab_after_rays(index)?, Some(50));
        assert_eq!(supply.held(), 1);
        assert_eq!(supply.placements().len(), 1);
        assert_eq!(session.credits(), 30);
        let direction = crate::sub(target, eye);
        let obstacle = world
            .raycast(eye, direction, source_player.grab_distance, interaction)?
            .map(|h| h.distance_m);
        assert_eq!(
            supply.flashlight_hit(false,eye, direction, source_player.grab_distance, obstacle),
            None
        );
        assert_eq!(session.collected().len(), 2);
        println!("Actual paid mesh removed from world exactly once; source utility slot {expected}, remaining world 1, held 1, credits 30");
        assert_eq!(supply.selected_charge(), Some(1.));
        assert_eq!(
            supply.equipped().unwrap().bulb_material_ref,
            "sharedassets1.assets:92"
        );
        assert!(supply.active_beam().is_none());
        assert!(
            !supply.activate_flashlight(),
            "source player activation debounce skipped"
        );
        supply.update_flashlight(0.075);
        assert!(supply.activate_flashlight());
        assert_eq!(supply.flashlight_event(), Some(FlashlightEvent::Activated));
        assert_eq!(
            supply.equipped().unwrap().bulb_material_ref,
            "sharedassets1.assets:125"
        );
        let held = supply.active_beam().unwrap();
        assert_eq!(held.spot.source_id, "sharedassets1.assets:16744");
        assert!(held.has_glow && !held.uses_helmet_light);
        assert_eq!(held.spot.cookie_source_id, Some("sharedassets1.assets:665"));
        assert!(!supply.activate_flashlight());
        supply.update_flashlight(0.3);
        assert_eq!(supply.selected_charge(), Some(1. - 0.3 / 140.));
        assert_eq!(supply.switch_utility(), Some(0));
        assert!(supply.equipped().is_none());
        let helmet = supply.active_beam().unwrap();
        assert_eq!(helmet.spot.source_id, "level3:4651");
        assert!(helmet.uses_helmet_light && !helmet.has_glow);
        assert_eq!(helmet.charge, 1. - 0.3 / 140.);
        supply.update_flashlight(0.3);
        assert_eq!(supply.switch_utility(), Some(50));
        assert_eq!(
            supply.active_beam().unwrap().spot.source_id,
            "sharedassets1.assets:16744"
        );
        assert_eq!(
            supply.selected_charge(),
            Some((1. - 0.3 / 140.) - 0.3 / 140.)
        );
        supply.update_flashlight(0.075);
        assert!(supply.activate_flashlight());
        assert_eq!(
            supply.flashlight_event(),
            Some(FlashlightEvent::Deactivated)
        );
        assert!(supply.active_beam().is_none());
        Ok(())
    }
}
