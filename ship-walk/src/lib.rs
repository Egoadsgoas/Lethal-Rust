pub use live::{Input, LiveShip, SourceDaylightClock, View};
pub use lre_original_integration::SmartRow;
pub use lre_original_ladder_port::Stage as LadderStage;
use lre_original_movement::{assets::PlayerTuning, smooth_sprint_factor, WalkFrame};
use lre_original_physics::{
    CollisionFilter, PlayerCapsuleSpec, ShipCollision, TriggerPolicy, Vec3,
};
use serde_json::{json, Value};
use std::{path::Path, sync::Arc};
mod door_live;
pub mod prepared_input;
mod jeb_rig;
mod jeb_ctrl;
mod company_live;
#[cfg(feature="live-return")]mod campaign_cargo;
mod company_transfer;
pub use company_live::CompanyDeskFrame;
mod local_health;
pub mod weather_live;
mod apparatus_live;
mod native_scrap_stock;
pub use apparatus_live::{ApparatusPose,ApparatusPresentation,ApparatusScrapInventory,APPARATUS_MANIFEST};
mod flashlight_inventory;
mod flashlight_drop;
mod flashlight_power;
pub use flashlight_power::{EquippedFlashlight, FlashlightBeam, FlashlightEvent, FlashlightLight};
mod ladder_live;
mod lever_pose;
mod live;
mod factory_floor;
#[cfg(feature="factory-postgen")] pub use factory_floor::postgen_requested as factory_postgen_requested;
mod factory_lamp_live;
pub use factory_floor::{FloorIdentity,PreparedFactoryFloor};
#[cfg(feature = "live-return")]
mod return_live;
#[cfg(feature = "live-return")]
pub use return_live::ReturnSceneDetach;
mod mission_live;
mod source;
mod supply_delivery;
mod supply_live;
mod supply_shapes;
use source::Source;
pub use supply_delivery::FlashlightPlacement;
pub use supply_shapes::{SupplyRenderFrame, SupplyRenderPose};
type F<T> = Result<T, Box<dyn std::error::Error>>;
const DT: f32 = 1. / 60.;
const GAP: f32 = 0.002; // conservative numerical separation, NOT Unity skin
const UP: Vec3 = [0., 1., 0.];
const DOWN: Vec3 = [0., -1., 0.];
fn add(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn hadamard(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] * b[i])
}
fn mul(a: Vec3, k: f32) -> Vec3 {
    a.map(|x| x * k)
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(a: Vec3) -> f32 {
    dot(a, a).sqrt()
}
fn unit(a: Vec3) -> F<Vec3> {
    let l = length(a);
    check(l.is_finite() && l > 1e-6, "invalid zero vector")?;
    Ok(mul(a, 1. / l))
}
fn check(c: bool, d: &str) -> F<()> {
    if c {
        Ok(())
    } else {
        Err(d.into())
    }
}
fn xy(x: Vec3) -> F<Vec3> {
    unit([x[0], 0., x[2]])
}
fn rotate_local(yaw: Vec3, v: Vec3) -> Vec3 {
    add(
        add(mul(cross(UP, yaw), v[0]), mul(UP, v[1])),
        mul(yaw, v[2]),
    )
}

struct Contact { id:String,distance_m:f32,collider_normal_world:Vec3,initial_penetration:bool }
struct Walk {
    local_hp:Option<local_health::LocalHealth>,
    carried_extra:f32,
    s: Arc<Source>,
    collision: CollisionFilter<'static>,
    outdoor: Option<(ShipCollision, CollisionFilter<'static>)>,
    indoor: Option<Arc<lre_original_dungeon::placement::FactoryEcs>>,
    center: Vec3,
    force: Vec3,
    slope: f32,
    camera_horizontal: Vec3,
    floor_normal: Vec3,
    floor: Option<String>,
    wall: Option<String>,
    wall_normal: Option<Vec3>,
    touched: Vec<String>,
    old_fall: f32,
    // Source Jump_performed / playerJump coroutine, advanced only by fixed gameplay ticks.
    jump: lre_original_movement::JumpState,
    jump_frame: Option<u16>,
    jump_ascending: bool,
    grounded: bool,
    meters: f32,
    ground_frames: u32,
    sprint_multiplier: f32,
    capsule_y:f32,capsule_height:f32,crouch_meter:f32,stance_used:bool,stance_camera:Option<Vec3>,pending_stance_writes:Vec<lre_original_player_animator::Write<'static>>,
    gait: lre_original_player_animator::State,
    gait_writes: Vec<lre_original_player_animator::Write<'static>>,
    accepted_horizontal: f32,
    use_source_step: bool,
    last_step_rise: f32,
}
impl Walk {
    fn new(s: Arc<Source>) -> F<Self> {
        let collision = s
            .world
            .filter_for_unity_layer(s.player.layer, TriggerPolicy::Exclude)?;
        let mut w = Self {
            local_hp:None,carried_extra:0.,
            s: Arc::clone(&s),
            collision,
            outdoor: None,indoor:None,
            center: add(
                s.start,
                [
                    s.player.center_local.x,
                    s.player.center_local.y,
                    s.player.center_local.z,
                ],
            ),
            force: [0.; 3],
            slope: 0.,
            camera_horizontal: xy(s.heading)?,
            floor_normal: UP,
            floor: None,
            wall: None,
            wall_normal: None,
            touched: Vec::new(),
            old_fall: 0.,
            jump: lre_original_movement::JumpState { jumping: false, slide_seconds: 0., meter: 1. },
            jump_frame: None,
            jump_ascending: false,
            grounded: false,
            meters: 0.,
            ground_frames: 0,
            sprint_multiplier: 1.,
            capsule_y:s.player.center_local.y,capsule_height:s.player.dimensions.height,crouch_meter:0.,stance_used:false,stance_camera:None,pending_stance_writes:vec![],
            gait: Default::default(), gait_writes: vec![], accepted_horizontal: 0.,
            use_source_step: false,
            last_step_rise: 0.,
        };
        check(
            s.world
                .overlaps_capsule(w.center, s.player.dimensions, collision)?
                .is_empty(),
            "source spawn overlaps a solid",
        )?;
        // Authentic transform is not snapped; below supplies the initial ground observation only.
        w.ground_check()?;
        Ok(w)
    }
    fn attach_outdoor(&mut self, world: ShipCollision) -> F<()> {
        check(self.outdoor.is_none(), "outdoor level already attached")?;
        let filter = world.filter_for_unity_layer(self.s.player.layer, TriggerPolicy::Exclude)?;
        let overlaps = world.overlaps_capsule(self.center, self.dims(), filter)?;
        check(
            overlaps.is_empty(),
            "real level4 colliders overlap retained crew capsule at touchdown",
        )?;
        self.outdoor = Some((world, filter));
        self.ground_check()?;
        Ok(())
    }
    fn sweep(&self, dir: Vec3, d: f32) -> F<Option<Contact>> {
        self.sweep_at(self.center, dir, d)
    }
    fn sweep_at(
        &self,
        center: Vec3,
        dir: Vec3,
        d: f32,
    ) -> F<Option<Contact>> {
        if let Some(factory)=&self.indoor {
            if d<1.0e-5 {return Ok(None)}
            let c=self.dims();
            return Ok(factory.cast_player_capsule(center,dir,d,c.radius,c.height,u32::MAX)?.map(|h|
                Contact{id:format!("factory:{}:{}",h.owner_slot,h.original_collider),distance_m:h.distance_m,
                    collider_normal_world:h.collider_normal_world,initial_penetration:h.initial_intersection}));
        }
        let inside =
            self.s
                .world
                .sweep_capsule(center, self.dims(), dir, d, self.collision)?;
        let outside = if let Some((world, f)) = &self.outdoor {
            world.sweep_capsule(center, self.dims(), dir, d, *f)?
        } else {
            None
        };
        let outside_nearer = inside.as_ref().map_or(true, |x| {
            outside.as_ref().is_some_and(|y| {
                (y.initial_penetration && !x.initial_penetration) || y.distance_m < x.distance_m
            })
        });
        Ok((if outside_nearer { outside } else { inside }).map(|h|Contact{id:h.source.collider_id.clone(),
            distance_m:h.distance_m,collider_normal_world:h.collider_normal_world,initial_penetration:h.initial_penetration}))
    }
    // A shape cast against a triangle seam can return a contact slightly *after* the first
    // true overlap. Validate its proposed endpoint against the authoritative overlap query.
    // Never ignore the hit, lower the capsule radius, or accept an embedded starting pose.
    // During normal ship/outdoor walking both static worlds may support or
    // block the full capsule. A shape cast alone can miss triangle seams.
    fn outdoor_clear(&self, center: Vec3) -> F<bool> {
        if let Some(factory)=&self.indoor {let c=self.dims();return Ok(factory.overlaps_player_capsule(center,c.radius,c.height,u32::MAX)?.is_empty())}
        if !self.s.world.overlaps_capsule(center,self.dims(),self.collision)?.is_empty(){return Ok(false)}
        let Some((world,filter))=&self.outdoor else{return Ok(true)};
        Ok(world.overlaps_capsule(center,self.dims(),*filter)?.is_empty())
    }
    fn outdoor_clipped_endpoint(&self, start:Vec3, end:Vec3) -> F<Vec3> {
        if self.outdoor_clear(end)? {return Ok(end)}
        check(self.outdoor_clear(start)?, "movement began inside exterior geometry")?;
        let delta=sub(end,start);
        let distance=length(delta);
        if distance<=GAP{return Ok(start)}
        let(mut clear,mut overlap)=(0.0_f32,1.0_f32);
        for _ in 0..16{
            let mid=(clear+overlap)*0.5;
            if self.outdoor_clear(add(start,mul(delta,mid)))?{clear=mid}else{overlap=mid}
        }
        // Keep the ordinary movement separation, but confirm the backed-off point too:
        // an overlapping endpoint at a floor seam need not be monotonic along the ray.
        let backed=add(start,mul(delta,(clear-GAP/distance).max(0.)));
        Ok(if self.outdoor_clear(backed)?{backed}else{start})
    }
    /// The swept volume of an upright capsule moved straight up is exactly one taller
    /// capsule of the same radius. This tests the complete segment, including any ceiling
    /// or side wall on the *same* mesh as the support; no source collider is filtered out.
    fn clear_vertical_step_envelope(&self,rise:f32)->F<bool>{
        if !rise.is_finite() || rise<=0. {return Ok(false)}
        let mid=add(self.center,mul(UP,0.5*rise));
        let mut volume=self.dims();volume.height+=rise;
        if let Some(factory)=&self.indoor {return Ok(factory.overlaps_player_capsule(mid,volume.radius,volume.height,u32::MAX)?.is_empty())}
        let Some((world,filter))=&self.outdoor else{return Ok(false)};
        Ok(world.overlaps_capsule(mid,volume,*filter)?.is_empty()
            && self.s.world.overlaps_capsule(mid,volume,self.collision)?.is_empty())
    }
    // Analog of the source CharacterController's configured stepOffset, not a PhysX parity claim.
    // The full-size capsule must clear an up / forward / down path, accept a walkable surface,
    // and finish no farther horizontally than this frame's velocity would already take it.
    fn try_source_step(&mut self, dir: Vec3, travel: f32) -> F<bool> {
        if !self.use_source_step || !self.grounded || travel < self.s.player.min_move_distance {
            return Ok(false);
        }
        let max_rise = self.s.player.step_offset;
        let allowed_rise = match self.sweep(UP, max_rise)? {
            Some(h) if h.initial_penetration => return Ok(false),
            Some(h) if h.distance_m==0. && self.floor.as_deref()==Some(h.id.as_str())
                && h.collider_normal_world[1]>=self.s.player.slope_limit_degrees.to_radians().cos()
                && self.clear_vertical_step_envelope(max_rise)? => max_rise,
            Some(h) => (h.distance_m - GAP).max(0.),
            None => max_rise,
        };
        if allowed_rise <= GAP * 2. {
            return Ok(false);
        }
        let clearance = add(self.center, mul(UP, allowed_rise));
        if self.sweep_at(clearance, dir, travel)?.is_some() {
            return Ok(false);
        }
        let above = add(clearance, mul(dir, travel));
        let Some(floor) = self.sweep_at(above, DOWN, allowed_rise + GAP * 2.)? else {
            return Ok(false);
        };
        let walkable = self.s.player.slope_limit_degrees.to_radians().cos();
        if floor.initial_penetration || floor.collider_normal_world[1] < walkable {
            return Ok(false);
        }
        // Up, forward and down segments must *end* clear as well as passing their sweeps.
        if !self.outdoor_clear(clearance)? || !self.outdoor_clear(above)? {return Ok(false)}
        let landed = self.outdoor_clipped_endpoint(above,add(above, mul(DOWN, (floor.distance_m-GAP).max(0.))))?;
        let rise = landed[1] - self.center[1];
        if !(GAP * 0.1..=max_rise).contains(&rise) {
            return Ok(false);
        }
        self.center = landed;
        self.last_step_rise = rise;
        Ok(true)
    }
    // A full-size capsule grazing a triangle seam or elongated affine hull
    // can start within the original skin. Only a bounded outward correction
    // along the verified surface, never the requested movement direction.
    // The entire correction envelope must remain clear of OTHER solids,
    // the final shape must clear ALL solids, and the reverse cast must
    // re-identify the same surface at a positive, small separation.
    fn release_exterior_graze(&mut self, contact:&Contact) -> F<bool> {
        if self.indoor.is_some() || !contact.initial_penetration { return Ok(false); }
        let n=unit(contact.collider_normal_world)?;
        let shape=self.dims();
        use lre_original_physics::Representation;
        let own=self.s.world.source(&contact.id);
        let ship_support=matches!(own,Some((_,Representation::StaticTrimesh))) &&
            n[1]>=self.s.player.slope_limit_degrees.to_radians().cos();
        let outdoor_support=self.outdoor.as_ref().is_some_and(|(w,_)|
            matches!(w.source(&contact.id),Some((_,Representation::AffineBoxHull))) || (matches!(w.source(&contact.id),Some((_,Representation::Cuboid))) && n[1]>=self.s.player.slope_limit_degrees.to_radians().cos()));
        if !ship_support && !outdoor_support {return Ok(false)}
        let only_contact=|w:&ShipCollision, f:CollisionFilter<'_>, at:Vec3,
            volume:lre_original_physics::Capsule| -> F<bool>{
            Ok(w.overlaps_capsule(at,volume,f)?.iter().all(|h|h.collider_id==contact.id))
        };
        let clear_peers=|at:Vec3,volume:lre_original_physics::Capsule| -> F<bool>{
            Ok(only_contact(&self.s.world,self.collision,at,volume)? &&
                self.outdoor.as_ref().map(|(w,f)|only_contact(w,*f,at,volume)).transpose()?.unwrap_or(true))
        };
        if !clear_peers(self.center,shape)? {return Ok(false)}
        for offset in [GAP,GAP*2.,GAP*4.,GAP*8.,GAP*16.] {
            if offset>self.s.player.skin_width {break}
            let target=add(self.center,mul(n,offset));
            let mid=add(self.center,mul(n,offset*0.5));
            let envelope=lre_original_physics::Capsule{radius:shape.radius+offset*0.5,height:shape.height+offset};
            if !clear_peers(mid,envelope)? || !self.outdoor_clear(target)? {continue}
            let (world,filter)=if ship_support{(&self.s.world,self.collision)}
                else {let (w,f)=self.outdoor.as_ref().unwrap();(w,*f)};
            let only=CollisionFilter{only_source:Some(&contact.id),..filter};
            let reverse=world.sweep_capsule(target,shape,mul(n,-1.),offset*2.,only)?;
            if !reverse.is_some_and(|h|!h.initial_penetration && h.distance_m>0.
                && h.distance_m<=offset*2. && dot(h.collider_normal_world,n)>0.97) {continue}
            self.center=target;
            return Ok(true)
        }
        Ok(false)
    }
    fn hit(&mut self, delta: Vec3, horizontal: bool) -> F<Option<(String, Vec3)>> {
        let d = length(delta);
        if d < self.s.player.min_move_distance {
            return Ok(None);
        }
        let dir = unit(delta)?;
        let mut h=self.sweep(dir,d)?;
        if let Some(c)=h.as_ref() {
            if c.initial_penetration && self.release_exterior_graze(c)? {
                h=self.sweep(dir,d)?;
            }
        }
        if let Some(h) = h {
            let id = h.id;
            let n = unit(h.collider_normal_world)?;
            if h.initial_penetration {
                return Err(
                    format!("capsule overlap while moving at {:?}: {}", self.center, id).into(),
                );
            }
            let take = (h.distance_m - GAP).max(0.);
            if horizontal && self.try_source_step(dir, d)? {
                return Ok(None);
            }
            self.center=self.outdoor_clipped_endpoint(self.center,add(self.center,mul(dir,take)))?;
            if horizontal && self.indoor.is_some() && self.grounded && take<d {
                // On an interior stair/rail seam the first contact is often oblique.
                // Keep the remaining tangent motion. A steep face can slide sideways only;
                // neither it nor its supporting mesh is ever excluded from the second cast.
                let cap_normal=if n[1] >= self.s.player.slope_limit_degrees.to_radians().cos(){n}
                    else {let q=[n[0],0.,n[2]];if length(q)>0.01{unit(q)?}else{n}};
                let rest=mul(dir,d-take);let tangent=sub(rest,mul(cap_normal,dot(rest,cap_normal).min(0.)));
                let reach=length(tangent);
                if reach>self.s.player.min_move_distance && reach<=d+0.0001 && dot(rest,cap_normal)< -0.00001 {
                    let v=mul(tangent,1./reach);let accepted=match self.sweep_at(self.center,v,reach)?{
                        None=>reach, Some(next) if !next.initial_penetration=>(next.distance_m-GAP).clamp(0.,reach),
                        _=>0.,
                    };
                    if accepted>self.s.player.min_move_distance{
                        self.center=self.outdoor_clipped_endpoint(self.center,add(self.center,mul(v,accepted)))?;
                    }
                }
            }
            if horizontal {
                self.wall = Some(id.clone());
                self.wall_normal = Some(n);
                if !self.touched.contains(&id) {
                    self.touched.push(id.clone());
                }
                // Explicitly conservative bounded sweep (first blocker stops this frame), not PhysX step/slide.
            }
            Ok(Some((id, n)))
        } else {
            let end=add(self.center,delta);
            // A sweep miss is insufficient at a mesh seam; if eligible, use the checked
            // stepOffset path. Otherwise stop on the free side of this actual geometry.
            if !self.outdoor_clear(end)? {
                if horizontal && self.try_source_step(dir,d)? {return Ok(None)}
                self.center=self.outdoor_clipped_endpoint(self.center,end)?;
            }else{self.center=end}
            Ok(None)
        }
    }
    fn ground_check(&mut self) -> F<()> {
        let h = self.sweep(DOWN, GAP * 4.)?;
        let (floor, normal) = h
            .map(|x| (Some(x.id), x.collider_normal_world))
            .unwrap_or((None, UP));
        self.floor = floor;
        self.floor_normal = normal;
        self.grounded = self.floor.is_some()
            && self.floor_normal[1] >= self.s.player.slope_limit_degrees.to_radians().cos();
        Ok(())
    }
    fn begin_source_jump(&mut self) -> bool {
        if self.jump_frame.is_some() || self.gait.crouching { return false; }
        if !self.jump.perform(lre_original_movement::JumpGate {
            owns_player: true, player_controlled: true, on_ground: self.grounded,
            exhausted: self.jump.meter <= 0., ..Default::default()
        }) { return false; }
        self.jump_frame = Some(0);
        true
    }
    fn tick(&mut self, input: Vec3) -> F<()> {
        self.stance_dimensions()?;
        if self.indoor.is_none() {
            if let Some(contact)=self.sweep(DOWN,GAP*4.)?{
                if contact.initial_penetration && self.release_exterior_graze(&contact)?{self.ground_check()?;}
            }
        }
        let airborne_before=!self.grounded;
        self.last_step_rise = 0.;
        let from = self.center;
        let move_speed = self.s.settings.movement_speed;
        let gain = if self.grounded {
            10.0 / (self.s.settings.carry_weight+self.carried_extra).clamp(1.,10.)
        } else {
            1.33
        };
        let f = WalkFrame {
            dt: DT,
            movement_speed: move_speed,
            carry_weight: (self.s.settings.carry_weight+self.carried_extra).clamp(1.,10.),
            sinking: 0.,
            crouching: self.gait.crouching,
            critically_injured: self.local_hp.as_ref().is_some_and(|v|v.state.critically_injured),
            limp_multiplier: 1.,
            hindered_previous: 0,
            hindered_multiplier: 1.,
            drunkness: 0.,
            drunkness_curve_sample: 0.,
            poison: 0.,
            crouch_meter: self.crouch_meter,
            floor_normal: self.floor_normal,
            walk_force: self.force,
            slope_modifier: self.slope,
            slope_modifier_speed: self.s.settings.slope_modifier_speed,
            slope_intensity: self.s.settings.slope_intensity,
        }
        .calculate();
        self.slope = f.slope_modifier;
        let change = sub(input, self.force);
        let d = length(change);
        if d > gain * DT {
            self.force = add(self.force, mul(change, gain * DT / d));
        } else {
            self.force = input;
        }
        self.sprint_multiplier = smooth_sprint_factor(self.sprint_multiplier, self.gait.sprinting, DT);
        let velocity = mul(self.force, f.speed * self.sprint_multiplier);
        self.hit(mul(velocity, DT), true)?;
        let frame = self.jump_frame;
        if frame == Some(15) { self.jump.jumping = false; }
        let v = if frame == Some(9) {
            let mut velocity = lre_original_movement::VerticalVelocity {
                capped: self.old_fall, uncapped: self.old_fall
            };
            velocity.apply_jump_impulse(self.s.settings.jump_force);
            self.jump_ascending = true;
            velocity.capped
        } else if self.grounded {
            -7.0 - (12.0 * self.slope).clamp(0., 100.)
        } else if self.old_fall == 0. {
            -7.
        } else {
            (self.old_fall - 38. * DT).max(-150.)
        };
        self.old_fall = v;
        let vertical_hit = self.hit([0., v * DT, 0.], false)?;
        if vertical_hit.is_some() && self.jump_ascending && v > 0. {
            // A real head contact consumes the upward velocity; never tunnel through a ceiling.
            self.old_fall = 0.;
            self.jump_ascending = false;
        }
        self.ground_check()?;
        if let Some(frame) = frame {
            if self.grounded && frame >= 15 {
                self.jump_frame = None;
                self.jump_ascending = false;
            } else {
                self.jump_frame = Some(frame.saturating_add(1));
            }
        }
        if self.gait.sprinting || self.jump.meter < 1. {
            let mut state = lre_original_movement::SprintState {
                meter: self.jump.meter, exhausted: self.jump.meter <= 0.
            };
            state.late_update(lre_original_movement::SprintFrame {
                dt: DT, sprint_time: self.s.settings.sprint_time, carry_weight: (self.s.settings.carry_weight+self.carried_extra).clamp(1.,10.),
                sprinting: self.gait.sprinting, walking: self.gait.walking, movement_hindered: 0,
                drunkness: 0., drunkness_curve_sample: 0.
            });
            self.jump.meter = state.meter;
        }
        if airborne_before && self.grounded && v < 0. {
            if let (Some(h),Some(floor))=(self.local_hp.as_mut(),self.floor.as_deref()) {
                let before=h.hits;
                if h.impact(v,floor,self.jump.meter,false)? {
                    self.gait.walking=false; self.gait.sprinting=false; self.force=[0.;3];
                    self.old_fall=0.;self.jump.jumping=false;self.jump_frame=None;self.jump_ascending=false;
                    h.state.confirm_death();
                }
                if h.hits!=before {self.jump.meter=h.state.sprint_meter;}
            }
        }
        if self.grounded {
            self.ground_frames += 1;
        }
        self.accepted_horizontal = (self.center[0] - from[0]).hypot(self.center[2] - from[2]);
        self.meters += length(sub(self.center, from));
        if let Some(factory)=&self.indoor {
            let c=self.dims();
            let penetrations=factory.overlaps_player_capsule(self.center,c.radius,c.height,u32::MAX)?;
            if !penetrations.is_empty(){return Err(format!("native Factory capsule penetrated {:?}",penetrations).into())}
            return Ok(());
        }
        let solid =
            self.s
                .world
                .overlaps_capsule(self.center, self.dims(), self.collision)?;
        if !solid.is_empty() {
            return Err(format!(
                "headless controller crossed {} at {:?}",
                solid[0].collider_id, self.center
            )
            .into());
        }
        if let Some((world, f)) = &self.outdoor {
            let solids = world.overlaps_capsule(self.center, self.dims(), *f)?;
            if let Some(c) = solids.first() {
                return Err(format!(
                    "landed capsule crossed original terrain collider {}",
                    c.collider_id
                )
                .into());
            }
        }
        Ok(())
    }
    /// Only the source EntranceRuntime accepted Travel callback supplies a target.
    fn apply_door_endpoint(&mut self,root:Vec3,inside:Option<Arc<lre_original_dungeon::placement::FactoryEcs>>)->F<()>{
        let p=&self.s.player;
        let center=add(root,[p.center_local.x,self.capsule_y,p.center_local.z]);
        let c=self.dims();
        if let Some(world)=inside.as_ref(){
            check(world.overlaps_player_capsule(center,c.radius,c.height,u32::MAX)?.is_empty(),"verified entrance targets overlapping Factory capsule")?;
        }else{
            let (moon,filter)=self.outdoor.as_ref().ok_or("no moon for outward endpoint")?;
            check(moon.overlaps_capsule(center,c,*filter)?.is_empty() &&
                self.s.world.overlaps_capsule(center,c,self.collision)?.is_empty(),"blocked native outdoor endpoint")?;
        }
        self.indoor=inside;self.center=center;self.force=[0.;3];self.old_fall=0.;
        self.jump_frame=None;self.jump.jumping=false;self.jump_ascending=false;
        self.grounded=false;self.floor=None;self.wall=None;self.wall_normal=None;self.ground_check()?;
        Ok(())
    }
    fn origin(&self) -> Vec3 {
        sub(
            self.center,
            [
                self.s.player.center_local.x,
                self.capsule_y,
                self.s.player.center_local.z,
            ],
        )
    }
    fn eye(&self) -> Vec3 {
        add(
            self.origin(),
            rotate_local(self.camera_horizontal,self.stance_camera.unwrap_or(self.s.eye)),
        )
    }
    fn aim(&mut self, target: Vec3) -> F<()> {
        self.camera_horizontal = xy(sub(target, self.origin()))?;
        Ok(())
    }
    /// Original drop and item ray masks ignore triggers. Resolve nearest real hit, independent of player support mask.
    fn drop_ray(&self,origin:Vec3,direction:Vec3,distance:f32,mask:u32)->F<Option<(Vec3,f32,String)>> {
        if let Some(factory)=self.indoor.as_ref(){
            return Ok(factory.raycast_with_triggers(origin,direction,distance,mask,None,false)?.map(|h|(h.point,h.distance_m,h.original_collider)))
        }
        let filter=CollisionFilter{layer_mask:mask,triggers:TriggerPolicy::Exclude,..Default::default()};
        let a=self.s.world.raycast(origin,direction,distance,filter)?;
        let b=if let Some((world,_))=&self.outdoor{world.raycast(origin,direction,distance,filter)?}else{None};
        let hit=if b.as_ref().is_some_and(|x|a.as_ref().is_none_or(|y|x.distance_m<y.distance_m)){b}else{a};
        Ok(hit.map(|h|(add(origin,mul(direction,h.distance_m)),h.distance_m,h.source.collider_id.clone())))
    }
    fn line_blocked(&self, origin: Vec3, to: Vec3, layer_mask: u32) -> F<bool> {
        let d = sub(to, origin);
        let distance = length(d);
        if let Some(factory)=self.indoor.as_ref() {
            if distance<=f32::EPSILON{return Ok(false)}
            return Ok(factory.raycast_with_triggers(origin,d,distance,layer_mask,None,false)?.is_some())
        }
        if distance <= f32::EPSILON {
            return Ok(false);
        }
        let f = CollisionFilter {
            layer_mask,
            triggers: TriggerPolicy::Exclude,
            ..Default::default()
        };
        if self.s.world.raycast(origin, d, distance, f)?.is_some() {
            return Ok(true);
        }
        Ok(self
            .outdoor
            .as_ref()
            .map(|(world, _)| world.raycast(origin, d, distance, f))
            .transpose()?
            .flatten()
            .is_some())
    }
    fn interact_ray(&self, target: Vec3) -> F<Option<lre_original_physics::PointHit<'_>>> {
        let origin = self.eye();
        let delta = sub(target, origin);
        let filter = CollisionFilter {
            layer_mask: self.s.interact_mask,
            triggers: TriggerPolicy::Include,
            ..Default::default()
        };
        let inside = self
            .s
            .world
            .raycast(origin, delta, self.s.grab_distance, filter)?;
        let outside = if let Some((world, _)) = &self.outdoor {
            world.raycast(origin, delta, self.s.grab_distance, filter)?
        } else {
            None
        };
        if outside
            .as_ref()
            .is_some_and(|o| inside.as_ref().is_none_or(|i| o.distance_m < i.distance_m))
        {
            Ok(outside)
        } else {
            Ok(inside)
        }
    }
    fn pick_terminal(&self, target: Vec3) -> F<Option<Value>> {
        let origin = self.eye();
        let d = sub(target, origin);
        let filter = CollisionFilter {
            layer_mask: self.s.interact_mask,
            triggers: TriggerPolicy::Include,
            ..Default::default()
        };
        let hit = self
            .s
            .world
            .raycast(origin, d, self.s.grab_distance, filter)?;
        Ok(hit.filter(|h|h.source.game_object_id==self.s.terminal_object).map(|h| json!({"id":h.source.collider_id,"object":h.source.game_object_id,"distance":h.distance_m,"position":h.world_point,"mask":filter.layer_mask})))
    }
    fn sample(&self, n: usize, look: Vec3, input: Vec3) -> F<Value> {
        let sensor = CollisionFilter {
            triggers: TriggerPolicy::Only,
            ..Default::default()
        };
        let triggers = self
            .s
            .world
            .overlaps_capsule(self.center, self.dims(), sensor)?
            .into_iter()
            .map(|h| h.collider_id.clone())
            .collect::<Vec<_>>();
        Ok(
            json!({"frame":n,"seconds":n as f32*DT,"center":self.center,"origin":self.origin(),"eye":self.eye(),"look":look,
 "worldInput":input,"walkForce":self.force,"ground":self.floor,"lastHorizontalBlocker":self.wall,"lastHorizontalBlockerNormal":self.wall_normal,"triggers":triggers}),
        )
    }
}
pub fn run(root: &Path) -> F<Value> {
    let s = Arc::new(Source::load(root)?);
    let hit_source = s
        .world
        .source(&s.keyboard)
        .ok_or("original keyboard not in physics scene")?
        .0;
    let target = hit_source
        .box_center()
        .ok_or("original keyboard missing center")?;
    let mut walk = Walk::new(Arc::clone(&s))?;
    let mut frames = vec![walk.sample(
        0,
        add(
            walk.eye(),
            rotate_local(walk.camera_horizontal, s.camera_forward),
        ),
        [0.; 3],
    )?];
    // Neutral floor settlement, then walk toward the actual interaction collider, never assigning the target pose.
    for i in 1..=12 {
        walk.tick([0.; 3])?;
        frames.push(walk.sample(
            i,
            add(
                walk.eye(),
                rotate_local(walk.camera_horizontal, s.camera_forward),
            ),
            [0.; 3],
        )?);
    }
    check(
        walk.floor.as_deref() == Some("level3:4197"),
        "first source floor was not the original ShipInside",
    )?;
    let no_spawn_pick = walk.pick_terminal(target)?.is_none();
    check(no_spawn_pick, "terminal unexpectedly reachable at spawn")?;
    let mut pick = None;
    let mut first = 0;
    for i in 13..240 {
        walk.aim(target)?;
        let planar = xy(sub(target, walk.origin()))?;
        walk.tick(planar)?;
        frames.push(walk.sample(i, target, planar)?);
        let h = walk.pick_terminal(target)?;
        if h.is_some() && walk.meters >= 1.9 {
            first = i;
            pick = h;
            break;
        }
    }
    let hit = pick.ok_or_else(|| {
        format!(
            "source terminal not reached: center {:?} blockers {:?}",
            walk.center, walk.touched
        )
    })?;
    check(walk.grounded, "terminal pose is not grounded")?;
    let mut wall = Walk::new(Arc::clone(&s))?;
    for _ in 0..45 {
        wall.tick([0., 0., -1.])?;
    }
    let wall_id = wall.wall.clone().ok_or("no horizontal wall blockage")?;
    let wall_n = wall.wall_normal.ok_or("no horizontal blocker normal")?;
    check(
        dot([0., 0., -1.], wall_n) < -0.15 && wall_n[1].abs() < 0.8,
        "the blocker was not wall-like",
    )?;
    let mut door = Walk::new(Arc::clone(&s))?;
    let mut ever_sensor = false;
    // Door frame and door are distinguished: physical capsule may first hit the frame.
    let sensor = CollisionFilter {
        only_source: Some("level3:4335"),
        triggers: TriggerPolicy::Only,
        ..Default::default()
    };
    for _ in 0..140 {
        // Move toward center of the original closed-door sensor strip, then keep heading outward.
        let waypoint = [door.center[0] - 2., door.center[1], -14.];
        let d = xy(sub(waypoint, door.center))?;
        door.tick(d)?;
        ever_sensor |= !s
            .world
            .overlaps_capsule(door.center, s.player.dimensions, sensor)?
            .is_empty();
    }
    let door_block = door.wall.clone().ok_or("no blocker toward hangar exit")?;
    let door_ray = s
        .world
        .raycast([1., 2.1, -14.], [-1., 0., 0.], 8., door.collision)?
        .ok_or("closed-door ray unexpectedly clear")?;
    check(
        door_ray.source.collider_id == "level3:4238",
        "ray did not hit the actual closed hangar door",
    )?;
    check(
        ever_sensor,
        "original closed-door trigger was never overlapped",
    )?;
    check(
        !s.world
            .source("level3:4230")
            .ok_or("open-door source missing")?
            .0
            .is_active(),
        "source open-door trigger unexpectedly enabled",
    )?;
    let game = lre_original_integration::Game::load(
        &root.join("assets/original-gameplay-serialized.json"),
    )?;
    check(
        game.source_ids()["terminal"] == s.terminal_id,
        "picked scene terminal is not the bound game graph",
    )?;
    let mut session = game.session(0);
    let original_transactions = [
        session.dispatch("buy flashlight 2")?,
        session.dispatch("confirm")?,
    ];
    check(
        session.snapshot()["credits"] == 30,
        "headless reached terminal checkout mismatch",
    )?;
    Ok(
        json!({"schema":1,"player_controller":s.config["player"],"character_controller":s.config["capsule"],"camera_component":s.config["camera"],
 "space":"canonical Unity coordinates; no mirror in this report",
 "limits":"Static offline, silent. Original serialized source path and movement arithmetic. Conservative Rapier sweeps are not PhysX CharacterController parity. No step climbing, wall-slide, jump, animation, interaction UI, client RPC, or playable release.",
 "sources":s.config,"frames":frames,"summary":{"terminalPickFrame":first,"terminalPick":hit,"initialOutOfRange":no_spawn_pick,"meters":walk.meters,"floor":walk.floor,"groundedFrames":walk.ground_frames,
 "isolatedWall":{"blocker":wall_id,"normal":wall_n,"sample":wall.sample(45,add(wall.eye(),[0.,0.,-1.]),[0.,0.,-1.])?},
 "closedHangar":{"capsuleBlocker":door_block,"capsuleBlockerNormal":door.wall_normal,"actualDoorRay":door_ray.source.collider_id,"distance":door_ray.distance_m,"closedTriggerDidNotBlock":ever_sensor,"inactiveOpenedTrigger":"level3:4230"},
 "terminalCheckout":original_transactions}}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captured_4466_approach_walks_without_passing_through_original_ground() -> F<()> {
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut w=Walk::new(Arc::new(Source::load(&root)?))?;
        let world=ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?;
        w.attach_outdoor(world)?; w.use_source_step=true;
        let p=[-80.07375,7.306124,-41.358696];
        w.center=p;
        w.ground_check()?;
        let contact=w.sweep(DOWN,0.12)?.ok_or("lost ordinary support")?;
        assert_eq!(contact.id,"level4:4466");assert!(contact.initial_penetration);
        let n=unit(contact.collider_normal_world)?;
        // Idle, forward, reverse. At no point remove or intersect the original solid.
        w.tick([0.;3])?;
        assert!(w.outdoor_clear(w.center)? && length(sub(w.center,p))<w.s.player.skin_width);
        // A live authored horizontal tanker is just beyond this exact user pose.
        // Driving +Z must hit its endcap at ~0.73 m (not pass through it).
        for _ in 0..180 {
            w.tick([0.,0.,1.])?;
            assert!(w.outdoor_clear(w.center)? && (w.center[1]-p[1]).abs()<0.3);
        }
        let stopped=w.center;
        assert!((0.55..0.90).contains(&(stopped[2]-p[2])),"unexpected stop: {stopped:?}");
        let next=w.sweep([0.,0.,1.],0.1)?.ok_or("missed original tanker")?;
        assert_eq!(next.id,"level4:4872");
        assert!(!next.initial_penetration);
        for _ in 0..90 {
            w.tick([0.,0.,-1.])?;
            assert!(w.outdoor_clear(w.center)? && (w.center[1]-p[1]).abs()<0.3);
        }
        assert!(stopped[2]-w.center[2]>3.0,"cannot walk away: {:?}",w.center);
        for _ in 0..150 {w.tick([0.,0.,1.])?;assert!(w.outdoor_clear(w.center)?);}
        assert!((w.center[2]-stopped[2]).abs()<0.06,"inconsistent stop: {:?}",w.center);
        // Unrecoverable deep penetration is *not* passed through.
        w.center=sub(p,mul(n,0.55)); let deep=w.center;
        assert!(!w.outdoor_clear(deep)?);
        assert!(!w.release_exterior_graze(&contact)?);
        assert_eq!(w.center,deep);
        Ok(())
    }
    #[test]
    fn captured_4197_contact_after_actual_lever_release() -> F<()> {
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut w=Walk::new(Arc::new(Source::load(&root)?))?;
        let p=[6.423394,1.4900373,-14.563448];w.center=p;w.use_source_step=true;
        let hit=|c:&Walk|c.s.world.overlaps_capsule(c.center,c.dims(),c.collision)
            .map(|v|v.iter().map(|h|h.collider_id.clone()).collect::<Vec<_>>());
        eprintln!("captured 4197 overlaps {:?}",hit(&w)?);
        for d in [UP,DOWN,[1.,0.,0.],[-1.,0.,0.],[0.,0.,1.],[0.,0.,-1.]]{
            let q=w.sweep(d,0.12)?;
            eprintln!("4197 dir {d:?}: {:?}",q.map(|h|(h.id,h.distance_m,h.initial_penetration,h.collider_normal_world)));
        }
        w.ground_check()?;
        for _ in 0..30 {w.tick([-1.,0.,0.])?;assert!(hit(&w)?.is_empty());}
        assert!(w.center[0]<p[0]-0.3);
        Ok(())
    }
    #[test]
fn walk_continues_from_recorded_grazing_ship_floor_contact() -> F<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let s = Arc::new(Source::load(&path)?);
        let mut w = Walk::new(s)?;
        w.use_source_step = true;
        w.center = [3.2424963, 1.4902247, -14.640892];
        let start = w.center;
        w.ground_check()?;
        w.tick([0.; 3])?;
        assert!(w.grounded && w.floor.as_deref() == Some("level3:4197"));
        for _ in 0..15 {
            w.tick([-1., 0., 0.])?;
        }
        assert!(w.center[0] < start[0] - 0.1);
        assert!(w.grounded);
        Ok(())
    }

    #[test]
    fn exterior_floor_seam_rejects_embedded_end_without_moving_through_floor() -> F<()> {
        let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut w=Walk::new(Arc::new(Source::load(&path)?))?;
        let embedded=[-68.75581,-0.81699216,-35.5084];
        let accepted=[-68.7487793,-0.81513071,-35.4788208];
        w.center=accepted;
        let world=ShipCollision::load_experimentation(path.join("assets/experimentation-world-fixture/collision-manifest.json"))?;
        w.attach_outdoor(world)?;
        assert!(w.outdoor_clear(accepted)?);
        assert!(!w.outdoor_clear(embedded)?);
        let end=w.outdoor_clipped_endpoint(accepted,embedded)?;
        assert!(w.outdoor_clear(end)?);
        assert!(end!=embedded && length(sub(end,accepted))<=length(sub(embedded,accepted)));
        assert!(w.outdoor_clipped_endpoint(embedded,embedded).is_err());
        Ok(())
    }
    #[test]
    fn separating_support_at_zero_upward_toi_does_not_lock_ordinary_step() -> F<()> {
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut w=Walk::new(Arc::new(Source::load(&root)?))?;
        let p=[-72.19207,-0.8186986,-41.55842];w.center=p;w.use_source_step=true;
        let world=ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?;
        w.attach_outdoor(world)?;
        let raw=w.sweep(UP,w.s.player.step_offset)?.ok_or("captured zero-TOI support is missing")?;
        assert_eq!(raw.id,"level4:4325");assert_eq!(raw.distance_m,0.);
        assert!(w.grounded&&!raw.initial_penetration&&raw.collider_normal_world[1]>0.99);
        assert!(w.clear_vertical_step_envelope(w.s.player.step_offset)?);
        let dir=unit([-0.015541254,0.,-0.99987924])?;
        assert!(w.try_source_step(dir,0.0766773)?);
        assert!(w.outdoor_clear(w.center)?&&w.center[2]<p[2]-0.07);
        // The very same test must reject a genuinely embedded start rather than ignoring the ground.
        w.center=[-68.75581,-0.81699216,-35.5084];
        assert!(!w.clear_vertical_step_envelope(w.s.player.step_offset)?);
        Ok(())
    }
    #[test]
    fn captured_experimentation_4637_contact_does_not_abort_input() -> F<()> {
        let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut w=Walk::new(Arc::new(Source::load(&root)?))?;
        let p=[-77.72665,7.7536817,-43.438217];
        let world=ShipCollision::load_experimentation(root.join("assets/experimentation-world-fixture/collision-manifest.json"))?;
        w.attach_outdoor(world)?; w.use_source_step=true;
        w.center=p;
        assert!(!w.outdoor_clear(p)?, "captured pose must actually graze the restored bridge hull");
        let raw=w.sweep(DOWN,0.12)?.ok_or("missing captured bridge contact")?;
        assert_eq!(raw.id,"level4:4637");assert!(raw.initial_penetration);
        let n=unit(raw.collider_normal_world)?;
        w.ground_check()?;
        for _ in 0..60 {w.tick([0.,0.,1.])?;assert!(w.outdoor_clear(w.center)?);}
        assert!(w.center[2]>p[2]+1., "controller stayed stuck: {:?}",w.center);
        assert!((w.center[1]-p[1]).abs()<0.25, "controller left the bridge: {:?}",w.center);
        eprintln!("4637: 60 ticks, from {:?} to {:?}, support {:?}",p,w.center,w.floor);
        for sign in [-1.,1.,-1.] {
            let start=w.center;
            for _ in 0..300 {w.tick([0.,0.,sign])?;assert!(w.outdoor_clear(w.center)?);}
            assert!((w.center[2]-start[2])*sign>8., "stuck or crossed bridge: {:?}",w.center);
            assert!((w.center[1]-p[1]).abs()<0.25);
        }
        w.center=sub(p,mul(n,0.65));
        assert!(!w.outdoor_clear(w.center)?);
        let blocked=w.center;
        assert!(!w.release_exterior_graze(&raw)?);
        assert_eq!(w.center,blocked);
        Ok(())
    }
    #[test]
    fn mission_step_does_not_pass_real_source_wall() -> F<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let s = Arc::new(Source::load(&path)?);
        let mut w = Walk::new(s)?;
        w.use_source_step = true;
        for _ in 0..60 {
            w.tick([0., 0., -1.])?;
        }
        let stopped = w.center;
        let wall = w.wall.clone().ok_or("source wall was not reached")?;
        assert_eq!(wall, "level3:4197");
        // Continued input must never advance through the blocker.
        for _ in 0..30 {
            w.tick([0., 0., -1.])?;
            assert_eq!(w.last_step_rise, 0.);
        }
        assert!(length(sub(w.center, stopped)) < 0.003);
        println!("source wall {wall} retained capsule at {:?}", w.center);
        Ok(())
    }
    #[test]
    fn stable_original_walk() -> F<()> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let report = run(&path)?;
        assert_eq!(report["camera_component"], "level3:3645");
        assert_eq!(report["character_controller"], "level3:4687");
        assert_eq!(report["sources"]["spawn"], "level3:2489");
        assert_eq!(report["summary"]["terminalPick"]["object"], "level3:287");
        assert_eq!(
            report["summary"]["closedHangar"]["actualDoorRay"],
            "level3:4238"
        );
        assert!(report["summary"]["meters"].as_f64().unwrap() > 2.);
        let frames = report["frames"].as_array().unwrap();
        let at = |v: &Value| {
            v["center"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_f64().unwrap() as f32)
                .collect::<Vec<_>>()
        };
        for p in frames.windows(2) {
            let a = at(&p[0]);
            let b = at(&p[1]);
            assert!(length([a[0] - b[0], a[1] - b[1], a[2] - b[2]]) < 0.15);
        }
        assert_eq!(report, run(&path)?);
        Ok(())
    }
}

#[cfg(test)] mod factory_walk_qa;


mod factory_walk_steering;

#[cfg(test)] mod factory_return_walk_qa;
