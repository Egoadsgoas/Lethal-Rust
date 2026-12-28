//! Small, asset-bound bridge for the verified ship catwalk ladder.
//! The ladder library owns original timing, clamp, interpolation and obstructions.
use super::{add, check, length, mul, sub, CollisionFilter, Path, TriggerPolicy, Vec3, Walk, F};
use lre_original_ladder_port::{
    Catalogue, Frame, FrameEvent, Player, Press, PressKind, Probe, Rotation, Stage, Traversal,
};

pub(crate) struct LiveLadder {
    source: Traversal,
    // Preserve each object's original cooldown when changing the aimed ladder.
    others: Vec<Traversal>,
    player: Option<Player>,
    yaw_offset: f32,
    pitch: f32,
    latest: FrameEvent,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct LadderView {
    pub yaw: f32,
    pub pitch: f32,
}
impl LiveLadder {
    pub fn load(dir: &Path, walk: &Walk) -> F<Self> {
        let c = Catalogue::load(dir.join("original-experimentation-traversal.json"))?;
        let actor = walk.s.config["player"]
            .as_str()
            .ok_or("missing source player ladder setting")?;
        let source = Traversal::new(&c, "level3:6896", actor)?;
        let hit = walk
            .s
            .world
            .source("level3:4329")
            .ok_or("Original catwalk ladder collider missing")?
            .0;
        check(
            source.ladder.collider_id == hit.collider_id && hit.layer == 9 && !hit.fields.trigger,
            "original catwalk ladder source picker mismatch",
        )?;
        let mut others = Vec::new();
        for id in ["level4:4962","level4:4963","level4:4967","level4:4969"] {
            others.push(Traversal::new(&c,id,actor)?);
        }
        Ok(Self {
            source,
            others,
            player: None,
            yaw_offset: 0.,
            pitch: 0.,
            latest: FrameEvent::None,
        })
    }
    pub fn active(&self) -> bool {
        self.source.stage() != Stage::Idle
    }
    pub fn active_exterior_ladder(&self) -> bool { self.active() && self.source.ladder.source_id.starts_with("level4:") }
    pub fn stage(&self) -> Stage {
        self.source.stage()
    }
    pub fn latest(&self) -> FrameEvent {
        self.latest
    }
    pub fn schedule_idle(&mut self, dt: f32) -> F<()> {
        if !self.active() { self.source.tick_cooldown(dt)?; }
        for other in &mut self.others { other.tick_cooldown(dt)?; }
        Ok(())
    }
    pub fn can_tap(&self, walk: &Walk, look: Vec3) -> F<bool> {
        if walk.outdoor.is_none() || (!self.active() && !walk.grounded) {return Ok(false);}
        let Some(hit) = walk.interact_ray(look)? else {return Ok(false);};
        if hit.source.layer != 9 || hit.source.fields.trigger {return Ok(false);}
        let id = &hit.source.collider_id;
        if self.active() {return Ok(*id == self.source.ladder.collider_id);}
        let candidate = std::iter::once(&self.source).chain(self.others.iter()).find(|t|t.ladder.collider_id==*id);
        let Some(t)=candidate else{return Ok(false)};
        if t.cooldown()>=0.{ return Ok(false) }
        if t.ladder.source_id!="level3:6896"||walk.floor.as_deref()==Some("level3:4195"){return Ok(true)}
        // Stock external ship ladder can also be entered from the actual Experimentation ground/Gordion apron.
        // Restrict the added branch to grounded floor contact in the actual active scene,
        // the matching hover & original unblocked entry ray; never snap to a QA waypoint.
        let Some((out,_))=walk.outdoor.as_ref() else{return Ok(false)};
        if !matches!(out.source_scene.as_str(),"level4"|"level7") || walk.floor.as_deref().and_then(|id|out.source(id)).is_none(){return Ok(false)}
        let y=walk.origin()[1];let aim=lre_original_ladder_port::entry_target(t.ladder.horizontal.position,y,t.ladder.bottom.position[1],t.ladder.top.position[1]);
        Ok(!source_probe(walk,lre_original_ladder_port::entry_probe(walk.eye(),aim,y,t.ladder.top.position[1]))?)
    }
    pub fn tap(&mut self, walk: &mut Walk, look: Vec3, yaw: f32, pitch: f32) -> F<PressKind> {
        check(
            self.can_tap(walk, look)?,
            "actual catwalk ladder not reachable",
        )?;
        if !self.active() {
            let hit = walk.interact_ray(look)?.ok_or("lost original ladder ray")?;
            if self.source.ladder.collider_id != hit.source.collider_id {
                let i=self.others.iter().position(|t|t.ladder.collider_id==hit.source.collider_id)
                    .ok_or("unregistered original ladder")?;
                std::mem::swap(&mut self.source,&mut self.others[i]);
            }
        }
        let player_pos = walk.origin();
        let eye = walk.eye();
        let nearer_ship_volume = !walk
            .s
            .world
            .overlaps_capsule(
                walk.center,
                walk.dims(),
                CollisionFilter {
                    only_source: Some("level3:4211"),
                    triggers: TriggerPolicy::Only,
                    ..Default::default()
                },
            )?
            .is_empty();
        let id = self.source.ladder.collider_id.clone();
        let mut player = match self.player.take() {
            Some(p) => p,
            None => Player::from_pose(
                player_pos,
                Rotation([0., (yaw * 0.5).sin(), 0., (yaw * 0.5).cos()]),
            )?,
        };
        let request = Press {
            pointed_collider: Some(&id),
            performed: true,
            locally_authorized_player: true,
            seconds_since_item_slot_switch: 1.,
            in_hangar_room: nearer_ship_volume,
            camera_position: eye,
            player_root_y: player_pos[1],
            ..Default::default()
        };
        let mut test_error = None;
        let result = self.source.press(&mut player, request, |probe| {
            match source_probe(walk, probe) {
                Ok(yes) => yes,
                Err(e) => {
                    test_error = Some(e);
                    true
                }
            }
        })?;
        if let Some(e) = test_error {
            return Err(e);
        }
        if result.fall_gravity_reset {
            walk.old_fall = 0.;
        }
        if result.kind == PressKind::Started {
            self.yaw_offset = 0.;
            self.pitch = pitch.clamp(-25_f32.to_radians(), 60_f32.to_radians());
            self.latest = FrameEvent::None;
            self.player = Some(player);
            walk.force = [0.; 3];
        } else if self.active() {
            self.player = Some(player);
        }
        Ok(result.kind)
    }
    pub fn advance(
        &mut self,
        walk: &mut Walk,
        move_y: f32,
        look_delta: [f32; 2],
        dt: f32,
    ) -> F<LadderView> {
        for other in &mut self.others { other.tick_cooldown(dt)?; }
        let mut player = self
            .player
            .take()
            .ok_or("source ladder step without local player")?;
        let mut probe_error = None;
        let input = Frame {
            dt,
            move_y: move_y.clamp(-1., 1.),
            player_root_position: walk.origin(),
            camera_position: walk.eye(),
            ..Default::default()
        };
        let frame = self.source.frame(&mut player, input, |probe| {
            match source_probe(walk, probe) {
                Ok(yes) => yes,
                Err(e) => {
                    probe_error = Some(e);
                    true
                }
            }
        })?;
        if let Some(e) = probe_error {
            return Err(e);
        }
        self.latest = frame.event;
        check(
            frame.event != FrameEvent::ForceCancelRequired,
            "unsupported original external force on ladder",
        )?;
        let offset = [
            walk.s.player.center_local.x,
            walk.capsule_y,
            walk.s.player.center_local.z,
        ];
        let centre = add(player.body_position, offset);
        if player.controller_enabled {
            let ship_contacts = walk
                .s
                .world
                .overlaps_capsule(centre, walk.dims(), walk.collision)?;
            let clear_ship = ship_contacts.is_empty();
            let clear_moon = walk
                .outdoor
                .as_ref()
                .map(|(world, f)| world.overlaps_capsule(centre, walk.dims(), *f))
                .transpose()?
                .is_none_or(|x| x.is_empty());
            if !clear_ship || !clear_moon {
                let hits = walk.outdoor.as_ref().map(|(world,f)|world.overlaps_capsule(centre,walk.dims(),*f))
                    .transpose()?.unwrap_or_default().into_iter().map(|h|h.collider_id.clone()).collect::<Vec<_>>();
                // InteractTrigger.playerClimbLadder directly Lerps the body transform during this
                // short exit (no CharacterController.Move). Its *own* use shape may cross the body.
                // All world solids, the final pose, and ordinary movement remain strictly checked.
                // The authored top dismount also pulls the body across the *lip* of its landing.
                // Identify that support from the exact authored endpoint with a capsule cast, not a
                // hardcoded floor or a disabled collision mask. Only accept a reachable, clear final
                // pose with a walkable surface immediately below it; no walls or neighboring props.
                let mut landing_support = None;
                if matches!(self.source.stage(),Stage::Exiting(lre_original_ladder_port::Endpoint::Top)) {
                    if let Some((world,f)) = &walk.outdoor {
                        let top = add(self.source.ladder.top.position,offset);
                        if world.overlaps_capsule(top,walk.dims(),*f)?.is_empty()
                            && walk.s.world.overlaps_capsule(top,walk.dims(),walk.collision)?.is_empty() {
                            if let Some(h) = world.sweep_capsule(top,walk.dims(),[0.,-1.,0.],
                                    walk.s.player.step_offset,*f)? {
                                if !h.initial_penetration && h.collider_normal_world[1] >= walk.s.player.slope_limit_degrees.to_radians().cos() {
                                    landing_support = Some(h.source.collider_id.clone());
                                }
                            }
                        }
                    }
                }
                let current_ladder_exit_only = clear_ship && !hits.is_empty()
                    && matches!(self.source.stage(),Stage::Exiting(_))
                    && matches!(frame.event,FrameEvent::None)
                    && hits.iter().all(|id|id == &self.source.ladder.collider_id || Some(id) == landing_support.as_ref());
                // Ship ladders and the landing deck reside in the ship query world.
                // Resolve that support separately from the outdoor query. During
                // the authored top exit only, the capsule crosses the lip and
                // ladder itself. Never allow a third shape or a blocked endpoint.
                let ship_top = !clear_ship && clear_moon
                    && matches!(self.source.stage(), Stage::Exiting(lre_original_ladder_port::Endpoint::Top))
                    && matches!(frame.event, FrameEvent::None)
                    && walk.s.world.source(&self.source.ladder.collider_id).is_some();
                let mut ship_exit_only = false;
                if ship_top {
                    let top = add(self.source.ladder.top.position,offset);
                    let landing_clear = walk.outdoor.as_ref()
                        .map(|(world,f)|world.overlaps_capsule(top,walk.dims(),*f))
                        .transpose()?.is_none_or(|v|v.is_empty());
                    if landing_clear {
                        if let Some(deck) = ship_landing(walk,top)? {
                            ship_exit_only = ship_contacts.iter().all(|c|
                                c.collider_id == self.source.ladder.collider_id || c.collider_id == deck);
                        }
                    }
                }
                if !current_ladder_exit_only && !ship_exit_only {
                    return Err(format!("ladder {} {:?} near {:?} root {:?}, previous {:?}; ship clear={clear_ship}, moon overlaps={hits:?}",
                        self.source.ladder.source_id,frame.event,centre,player.body_position,walk.center).into());
                }
            }
        }
        let [x, y, z, w] = player.body_rotation.0;
        let forward = [
            2. * (x * z + y * w),
            2. * (y * z - x * w),
            1. - 2. * (x * x + y * y),
        ];
        let heading = forward[0].atan2(forward[2]);
        self.yaw_offset = (self.yaw_offset + look_delta[0].to_radians())
            .clamp(-60_f32.to_radians(), 60_f32.to_radians());
        self.pitch = (self.pitch + look_delta[1].to_radians())
            .clamp(-25_f32.to_radians(), 60_f32.to_radians());
        if let Some(blend) = frame.camera_parent_blend {
            self.yaw_offset *= 1. - blend;
            self.pitch *= 1. - blend;
        }
        let mut view = LadderView {
            yaw: heading + self.yaw_offset,
            pitch: self.pitch,
        };
        if frame.camera_neutral_requested {
            view = LadderView {
                yaw: heading,
                pitch: 0.,
            };
        }
        walk.meters += length(sub(centre, walk.center));
        walk.center = centre;
        walk.camera_horizontal = [heading.sin(), 0., heading.cos()];
        walk.last_step_rise = 0.;
        if self.active() {
            walk.force = [0.; 3];
            walk.grounded = false;
            walk.floor = None;
            self.player = Some(player);
        } else {
            walk.ground_check()?;
        }
        Ok(view)
    }
}
fn ship_landing(walk: &Walk, top: Vec3) -> F<Option<String>> {
    let world = &walk.s.world;
    if !world.overlaps_capsule(top,walk.dims(),walk.collision)?.is_empty() {
        return Ok(None);
    }
    // At most the distance from the controller origin to the capsule centre.
    let hit = world.sweep_capsule(top,walk.dims(),[0.,-1.,0.],walk.capsule_y,walk.collision)?;
    Ok(hit.filter(|h| !h.initial_penetration
        && h.collider_normal_world[1] >= walk.s.player.slope_limit_degrees.to_radians().cos())
        .map(|h| h.source.collider_id.clone()))
}
fn source_probe(walk: &Walk, p: Probe) -> F<bool> {
    let d = sub(p.to, p.from);
    let distance = length(d);
    if distance <= f32::EPSILON {
        return Ok(false);
    }
    let f = CollisionFilter {
        layer_mask: p.layer_mask,
        triggers: if p.ignore_triggers {
            TriggerPolicy::Exclude
        } else {
            TriggerPolicy::Include
        },
        ..Default::default()
    };
    if walk
        .s
        .world
        .raycast(p.from, mul(d, 1. / distance), distance, f)?
        .is_some()
    {
        return Ok(true);
    }
    Ok(walk
        .outdoor
        .as_ref()
        .map(|(world, _)| world.raycast(p.from, d, distance, f))
        .transpose()?
        .flatten()
        .is_some())
}

#[cfg(test)] mod paid_ledge_probe{
 use super::*;
 #[test]fn native_gordion_source_catwalk_lip_samples()->F<()>{
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
 let mut walk=Walk::new(std::sync::Arc::new(crate::Source::load(&root)?))?;
 let mut door=crate::door_live::LiveDoor::load(&root.join("assets"))?;
 let w=&mut std::sync::Arc::get_mut(&mut walk.s).unwrap().world;door.open_from_landing(w)?;for _ in 0..300{door.advance(1./60.,w)?;}
 let recorded=crate::source::json_file(&root.join("gordion-walk-qa/target/level7-reverse-boarding.json"))?;
 let off=[walk.s.player.center_local.x,walk.capsule_y,walk.s.player.center_local.z];let mut ids=std::collections::BTreeSet::new();
 let rows=recorded["ladder_samples"].as_array().ok_or("missing original source trace")?;
 let exec=|r:&serde_json::Value|->F<Vec3>{Ok(add(serde_json::from_value::<Vec3>(r.clone())?,off))};
 for (i,r) in rows.iter().enumerate().skip(31){let centre=exec(r)?;let h=walk.s.world.overlaps_capsule(centre,walk.dims(),walk.collision)?;
 for row in h{if ids.insert(row.collider_id.clone()){eprintln!("tick {} real overlap {} {:?} {:?}",i+1,row.collider_id,centre,walk.s.world.world_bounds(&row.collider_id));}}}
 let at=exec(rows.last().unwrap())?;let h=walk.s.world.sweep_capsule(at,walk.dims(),[0.,-1.,0.],1.50,walk.collision)?.ok_or("no source top catwalk below the actual dismount")?;
 eprintln!("at endpoint actual floor: {} down {} slope {}, ids {:?}",h.source.collider_id,h.distance_m,h.collider_normal_world[1],ids);
 assert!(!h.initial_penetration&&walk.s.world.overlaps_capsule(at,walk.dims(),walk.collision)?.is_empty());
 assert_eq!(ship_landing(&walk,at)?.as_deref(),Some("level3:4195"));
 assert!(ship_landing(&walk,exec(&rows[32])?)?.is_none());
 assert!(ship_landing(&walk,add(at,[0.,3.,0.]))?.is_none());
 assert_eq!(ids.into_iter().collect::<Vec<_>>(),["level3:4195","level3:4329"]);
 Ok(())
 }}
