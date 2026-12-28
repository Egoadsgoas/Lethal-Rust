use super::*;
/// One bounded background load. All GPU resources use the same Device and Queue;
/// the new world is attached only after both collider and render inputs are ready.
pub(crate) struct ArrivalLoad {
    key: SceneKey,
    rx: std::sync::mpsc::Receiver<R<ArrivalReady>>,
    began: std::time::Instant,
    frames_at_start: u64,
}
struct ArrivalReady {
    world: World,
    mask: Option<super::super::exterior_camera_mask::SourceVisibility>,
    terrain: lre_original_physics::ShipCollision,
    crew_clip: Option<super::super::crew_curve::Clip>,
    physics_ms: f64,
    worker_ms: f64,
}
impl Gpu {
    pub(crate) fn begin_arrival(&self, root: &Path, key: SceneKey) -> R<ArrivalLoad> {
        if self.exterior.is_some() {
            return Err("another additive GPU scene still attached".into());
        }
        if !matches!(key,SceneKey::Experimentation|SceneKey::Gordion|SceneKey::March|SceneKey::Assurance|SceneKey::Offense|SceneKey::Vow|SceneKey::Adamance) {
            return Err("unsupported additive world".into());
        }
        let root=root.to_path_buf();
        let (d,q,layout,sampler,cam)=(self.d.clone(),self.q.clone(),self.layout.clone(),
            self.sampler.clone(),self.exterior_cam.clone());
        let needs_curve=self.crew_clip.is_none();
        let mask_enabled=self.keep_chosen_exterior_layer_policy;
        let (tx,rx)=std::sync::mpsc::sync_channel(1);
        let began=std::time::Instant::now();
        std::thread::Builder::new().name("lre-arrival".into()).spawn(move||{
            let start=std::time::Instant::now();
            let ready=(||->R<ArrivalReady>{
                let physics_at=std::time::Instant::now();
                let terrain=match key {
                    SceneKey::Experimentation=>lre_original_physics::ShipCollision::load_experimentation(
                        root.join("assets/experimentation-world-fixture/collision-manifest.json")),
                    SceneKey::Gordion=>lre_original_physics::ShipCollision::load_gordion(
                        root.join("assets/gordion-world-fixture/collision-manifest.json")),
                    SceneKey::Assurance=>lre_original_physics::ShipCollision::load_original_mesh_moon(root.join("assets/assurance-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Assurance),
                    SceneKey::Vow=>lre_original_physics::ShipCollision::load_original_mesh_moon(root.join("assets/vow-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Vow),
                    SceneKey::Adamance=>lre_original_physics::ShipCollision::load_original_mesh_moon(root.join("assets/adamance-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Adamance),
                    SceneKey::Offense=>lre_original_physics::ShipCollision::load_original_mesh_moon(root.join("assets/offense-world-fixture/collision-manifest.json"),lre_original_physics::OriginalMeshMoon::Offense),
                    SceneKey::March=>lre_original_physics::ShipCollision::load_march(
                        root.join("assets/march-world-fixture/collision-manifest.json")),
                    _=>return Err("unsupported physics source".into()),
                }.map_err(err)?;
                let physics_ms=physics_at.elapsed().as_secs_f64()*1000.;
                let world=World::load_arrival(&root,key,&d,&q,&layout,&sampler,&cam)?;
                let mask=if key==SceneKey::Experimentation && mask_enabled {
                    Some(super::super::exterior_camera_mask::SourceVisibility::load(&root,&world.draw_owner)?)
                } else {None};
                let crew_clip=if needs_curve{Some(super::super::crew_curve::Clip::load(&root)?)}else{None};
                Ok(ArrivalReady {world,mask,terrain,crew_clip,physics_ms,
                    worker_ms:start.elapsed().as_secs_f64()*1000.})
            })();
            let _=tx.send(ready);
        }).map_err(err)?;
        Ok(ArrivalLoad{key,rx,began,frames_at_start:self.frames})
    }
    pub(crate) fn poll_arrival(&mut self, ticket:&mut ArrivalLoad,key:SceneKey)
        ->R<Option<lre_original_physics::ShipCollision>> {
        if key!=ticket.key || self.exterior.is_some(){return Err("stale arrival result".into())}
        let ready=match ticket.rx.try_recv(){
            Ok(r)=>r?,
            Err(std::sync::mpsc::TryRecvError::Empty)=>return Ok(None),
            Err(std::sync::mpsc::TryRecvError::Disconnected)=>return Err("arrival worker stopped".into()),
        };
        if ready.world.metrics["scene"]!=key.scene() || ready.terrain.source_scene!=key.scene(){
            return Err("render/physics worker prepared a different scene".into())
        }
        let mut world=ready.world;
        world.metrics["arrival_worker"]=json!({"asynchronous":true,
            "worker_ms":ready.worker_ms,"physics_ms":ready.physics_ms,
            "wall_ms":ticket.began.elapsed().as_secs_f64()*1000.,
            "native_frames_while_pending":self.frames.saturating_sub(ticket.frames_at_start)});
        self.exterior=Some(world);
        self.source_camera_mask=ready.mask;
        if let Some(clip)=ready.crew_clip {self.crew_clip=Some(clip)}
        self.exterior_uploads+=1;
        self.return_basis=None;
        self.absolute_return_up=[0.,1.,0.];
        self.return_detach_receipt=Value::Null;
        Ok(Some(ready.terrain))
    }
}
impl Gpu {
    pub fn prepare_experimentation(&mut self, root: &Path) -> R<()> {
        if self.exterior.is_none() {
            let w = World::load(
                root,
                SceneKey::Experimentation,
                &self.d,
                &self.q,
                &self.layout,
                &self.sampler,
                &self.exterior_cam,
            )?;
            let mask = if self.keep_chosen_exterior_layer_policy {
                Some(super::super::exterior_camera_mask::SourceVisibility::load(
                    root,
                    &w.draw_owner,
                )?)
            } else {
                None
            };
            self.source_camera_mask = mask;
            self.exterior = Some(w);
            self.exterior_uploads += 1;
        }
        Ok(())
    }
    pub fn prepare_gordion(&mut self, root: &Path) -> R<()> {
        if let Some(w)=&self.exterior {
            return if w.metrics["scene"]=="level7" { Ok(()) } else { Err("another additive world is still attached".into()) };
        }
        let world=World::load(root,SceneKey::Gordion,&self.d,&self.q,&self.layout,&self.sampler,&self.exterior_cam)?;
        self.source_camera_mask=None; // Gordion source fixture contains only certified initially-visible nodes.
        self.exterior=Some(world);
        self.exterior_uploads+=1;
        Ok(())
    }
    pub fn prepare_mesh_or_march(&mut self,root:&Path,key:SceneKey)->R<()> {
        if !matches!(key,SceneKey::March|SceneKey::Assurance|SceneKey::Offense|SceneKey::Vow|SceneKey::Adamance){return Err("unrecognized outdoor moon".into())}
        if let Some(w)=&self.exterior {return if w.metrics["scene"]==key.scene(){Ok(())}else{Err("another additive world is still attached".into())}}
        self.exterior=Some(World::load(root,key,&self.d,&self.q,&self.layout,&self.sampler,&self.exterior_cam)?);
        self.source_camera_mask=None;
        self.exterior_uploads+=1;
        Ok(())
    }
    pub fn apply_door_frame(
        &mut self,
        frame: &lre_original_physics::door::DoorCollisionFrame,
    ) -> R<()> {
        if self.door_cursor.as_ref().is_some_and(|(id, t)| {
            id == &frame.source_clip && *t == frame.sampled_seconds.to_bits()
        }) {
            return Ok(());
        }
        if frame.poses.len() != 3
            || !frame
                .poses
                .iter()
                .any(|p| p.transform_id == "level3:2359" && p.collider_id == "level3:4219")
        {
            return Err("not an original three-shape door update".into());
        }
        let mut seen = vec![];
        let mirror = mirrored();
        for part in &mut self.ship.leaves {
            let p = frame
                .poses
                .iter()
                .find(|p| p.transform_id == part.transform && Some(p.collider_id) == part.collider)
                .ok_or("physical pose doesn't match visual leaf")?;
            let delta = mirror * from_rows(&p.unity_world) * mirror * part.base;
            let bounds = set_matrix(&mut part.work, &part.source, delta)?;
            self.q.write_buffer(
                &self.ship.vb,
                (part.start * std::mem::size_of::<obj::Vertex>()) as u64,
                bytemuck::cast_slice(&part.work),
            );
            for j in part.sections.clone() {
                self.ship.draws[j].2 = bounds;
            }
            seen.push(json!({"transform":part.transform,"collider":part.collider,"meshed_vertices":part.work.len(),"gpu_aabb_obj":[bounds[0].to_array(),bounds[1].to_array()],"unity_world_render_and_physics":p.unity_world,"collider_bounds":p.world_bounds,"copy_bytes":std::mem::size_of_val(part.work.as_slice())}));
        }
        self.door_cursor = Some((frame.source_clip.clone(), frame.sampled_seconds.to_bits()));
        self.door_uploads += 1;
        if let Some(sh) = &mut self.shadow {
            sh.dirty = true
        }
        self.door_evidence = json!({"source":frame.source_clip,"clip":frame.clip_name,"seconds":frame.sampled_seconds,"leaves":seen,"physics_only_cube":"level3:4219","pose_updates":self.door_uploads});
        Ok(())
    }
    pub fn apply_supply_parts<'a>(
        &mut self,
        parts: impl Iterator<Item = (&'a str, &'a str, &'a [[f64; 4]; 4], bool)>,
    ) -> R<(usize, usize)> {
        let w = self
            .exterior
            .as_mut()
            .ok_or("supply geometry requested before level4 load")?;
        let mut seen = 0u32;
        let mut visible = 0;
        let mut copied = 0;
        let mirror = mirrored();
        for (r, t, m, on) in parts {
            let (i, part) = w
                .supply_parts
                .iter_mut()
                .enumerate()
                .find(|(_, p)| p.renderer == r && p.transform == t)
                .ok_or("no original GPU binding for this supply sample")?;
            if seen & (1 << i) != 0 {
                return Err("duplicate renderer in one source sample".into());
            }
            seen |= 1 << i;
            for j in part.sections.clone() {
                w.draw_hidden[j] = !on
            }
            if !on {
                continue;
            }
            visible += 1;
            if part.last.as_ref() == Some(m) {
                continue;
            }
            let bounds = set_matrix(
                &mut part.work,
                &part.source,
                mirror * from_rows(m) * mirror * part.base,
            )?;
            let attrib = std::mem::size_of::<obj::Vertex>();
            self.q.write_buffer(
                &w.vb,
                (part.start * attrib) as u64,
                bytemuck::cast_slice(&part.work),
            );
            copied += std::mem::size_of_val(part.work.as_slice());
            for j in part.sections.clone() {
                w.draws[j].2 = bounds;
            }
            part.last = Some(*m);
        }
        if seen != ((1 << w.supply_parts.len()) - 1) {
            return Err("partial source dropship renderer/dynamic matrix sample".into());
        }
        Ok((visible, copied))
    }
    pub fn actual_held_pose(&self)->Option<([f32;3],[f32;4])>{self.hand.as_ref()?.holder_pose}
    pub fn sync_cargo(
        &mut self,
        root: &Path,
        entries: &[lre_original_ship_walk::FlashlightPlacement],
    ) -> R<()> {
        if !entries.is_empty() && self.exterior.is_none() {
            return Err("can't install source cargo before physical level4 scene".into());
        }
        for pro in [false,true] {
        let (kind,prefab,item,collider)=if pro {(SceneKey::ProFlashlight,"sharedassets1.assets:4221","sharedassets1.assets:17517","sharedassets1.assets:15484")}else{(SceneKey::Flashlight,"sharedassets1.assets:6302","sharedassets1.assets:17510","sharedassets1.assets:15815")};
        let cargo=if pro{&mut self.pro_cargo}else{&mut self.cargo};
        if !entries.iter().any(|e|e.prefab_ref==prefab) {if let Some(c)=cargo{c.slots.clear()}continue}
        if cargo.is_none() {
            let world = World::load(
                root,
                kind,
                &self.d,
                &self.q,
                &self.layout,
                &self.sampler,
                &self.exterior_cam,
            )?;
            *cargo = Some(CargoRig {
                world,
                slots: vec![],
                upload_events: 0,
            });
        }
        let rig = cargo.as_mut().unwrap();
        rig.slots
            .retain(|p| entries.iter().any(|e| e.instance_id == p.instance_id));
        let src = rig
            .world
            .prefab_source
            .as_ref()
            .ok_or("missing source flashlight root vertices")?;
        for (i, p) in entries.iter().enumerate().filter(|(_,p)|p.prefab_ref==prefab) {
            if p.item_asset_ref != item
                || p.collider_source_id != collider
                || !p.world_rotation_xyzw.iter().all(|n|n.is_finite())
                || (p.world_rotation_xyzw.iter().map(|n|n*n).sum::<f64>()-1.).abs()>0.002
                || p.world_position.iter().any(|f| !f.is_finite())
            {
                return Err("unqualified original cargo placement".into());
            }
            let pos = Vec3::from_array(p.world_position.map(|x| x as f32)) * Vec3::new(-1., 1., 1.);
            if rig
                .slots
                .iter()
                .any(|s| s.instance_id == p.instance_id && s.pos == pos && s.rot==p.world_rotation_xyzw && s.inside_factory==p.inside_factory)
            {
                continue;
            }
            let mut dst = src.clone();
            let world=mirrored()*Mat4::from_rotation_translation(Quat::from_array(p.world_rotation_xyzw.map(|n|n as f32)),
                Vec3::from_array(p.world_position.map(|n|n as f32)))*mirrored();
            let bounds=set_matrix(&mut dst, src, world)?;
            if let Some(s)=rig.slots.iter_mut().find(|s|s.instance_id==p.instance_id){
                self.q.write_buffer(&s.vb,0,bytemuck::cast_slice(&dst));
                s.pos=pos;s.rot=p.world_rotation_xyzw;s.bounds=bounds;s.inside_factory=p.inside_factory;continue;
            }
            let vb = buf(
                &self.d,
                "source earned flashlight instance position",
                g::BufferUsages::VERTEX|g::BufferUsages::COPY_DST,
                bytemuck::cast_slice(&dst),
            );
            rig.upload_events += 1;
            rig.slots.push(Slot {
                instance_id:p.instance_id,rot:p.world_rotation_xyzw,bounds,inside_factory:p.inside_factory,local_held:false,outside_ship:!p.inside_factory,
                index: i as u8,
                source_slot: p.slot_transform_id.into(),
                pos,
                vb,
            });
        }
        }
        if entries.iter().any(|p|!matches!(p.prefab_ref,"sharedassets1.assets:6302"|"sharedassets1.assets:4221")){return Err("unbound flashlight prefab".into())}
        Ok(())
    }
    pub(crate) fn pro_presentation_ready(&self)->bool{self.hand.as_ref().is_some_and(|h|h.other_item.is_some()) && self.torch.as_ref().is_some_and(|t|t.has_pro()) && self.hud.as_ref().is_some_and(|h|h.has_pro())}
    pub fn load_earned_hands(&mut self, root: &Path) -> R<()> {
        if self.hand.is_some() {
            return Ok(());
        }
        let world = World::load(
            root,
            SceneKey::AuthoredArms,
            &self.d,
            &self.q,
            &self.layout,
            &self.sampler,
            &self.cam,
        )?;
        let item = World::load(
            root,
            SceneKey::Flashlight,
            &self.d,
            &self.q,
            &self.layout,
            &self.sampler,
            &self.cam,
        )?;
        let other_item=if root.join(SceneKey::ProFlashlight.path()).is_file(){Some(World::load(root,SceneKey::ProFlashlight,&self.d,&self.q,&self.layout,&self.sampler,&self.cam)?)}else{None};
        self.hand = Some(HandRig {
            other_item,is_pro:false,
            driver: super::super::posed_arms::Driver::load(root)?,
            stream: super::super::posed_arms::RigStream::load(root)?,
            world,
            item,
            visible: false,
            held_visible: false,
            holder_pose:None,
            outside: false,
            trace: vec![],
        });
        Ok(())
    }
    pub fn sync_held_lens(
        &mut self,
        equipped: Option<lre_original_ship_walk::EquippedFlashlight>,
    ) -> R<()> {
        if let Some(h) = &mut self.hand {
            let pro=equipped.is_some_and(|e|e.prefab_ref=="sharedassets1.assets:4221");
            if pro!=h.is_pro {std::mem::swap(&mut h.item,h.other_item.as_mut().ok_or("missing source Pro hand world")?);h.is_pro=pro;}
            let lit = match equipped {
                None => false,
                Some(e)
                    if e.bulb_renderer == (if pro{"sharedassets1.assets:13971"}else{"sharedassets1.assets:13926"})
                        && e.bulb_material_slot == 1 =>
                {
                    match e.bulb_material_ref {
                        "sharedassets1.assets:92" => false,
                        "sharedassets1.assets:125" => true,
                        _ => return Err("unexpected source held bulb material".into()),
                    }
                }
                Some(_) => return Err("unqualified held GPU material path".into()),
            };
            h.item
                .bulb
                .as_mut()
                .ok_or("missing private held lens material uniform")?
                .set(lit, &self.q);
        }
        Ok(())
    }
    pub fn animate_earned_hands(
        &mut self,
        s: &lre_original_ship_walk::LiveShip,
        media: &mut crate::client_media::Bus,
    ) -> R<()> {
        self.stance_eye=None;
        let Some(h) = &mut self.hand else {
            media.hands(&[], false);
            return Ok(());
        };
        let v = s.view();
        let equipped = s.equipped_flashlight();
        let holds = equipped.as_ref().is_some_and(|e| {
            matches!(e.prefab_ref,"sharedassets1.assets:6302"|"sharedassets1.assets:4221") && e.local_item_holder == "level3:2945"
        });
        let lever_active=s.lever_animation_active();
        let frames = h.driver.advance_interaction(holds, 1. / 60., s.gait_writes(), s.jump_in_progress(),s.source_ladder_stage(),lever_active)?;
        h.outside = s.landed_scene() && !s.is_inside_factory() &&
            (s.active_exterior_ladder() || !s.ship_presence_flags().0);
        // The player rig belongs to the player, not to the equipped item. Empty hands
        // use the stock base layer; the authored pose decides whether a glove enters view.
        h.visible = !v.terminal_open;
        h.stream.special = s.ladder_active() || lever_active;
        // The source catalogue rejects ladders with hidePlayerItem=true: keep the actual
        // equipped object attached to its skinned holder. Never manufacture an item.
        h.held_visible = holds && h.visible;
        let (moving, sprinting, _, _) = s.gait_observation();
        media.locomotion(s, &frames, moving, sprinting);
        media.hands(&frames, h.held_visible);
        if !h.visible {
            if let Some(t) = &mut self.torch {
                t.hand = None;
            }
            return Ok(());
        }
        let p = s
            .return_boarded_landed_body_pose()
            .unwrap_or_else(|| s.player_body_pose());
        let (e, l) = self
            .return_basis
            .as_ref()
            .map_or((v.eye, v.look), |a| a.eye_target_in_ship(v.eye, v.look));
        let eye = Vec3::from_array(e);
        let dir = (Vec3::from_array(l) - eye).normalize();
        let pose = h
            .stream
            .sample(Vec3::from_array(p.0), p.1, eye, dir, 1. / 60., &frames)?;
        self.stance_eye=pose.authored_stance_eye;
        let upper = frames
            .iter()
            .find(|l| l.source_layer_name == "HoldingItemsRightHand")
            .ok_or("no source upper rig")?;
        fn ids(p: &lre_original_player_animator::playback::Pose, out: &mut Vec<String>) {
            use lre_original_player_animator::playback::Pose;
            match p {
                Pose::State(s) => out.extend(s.clips.iter().map(|c| c.source_id.clone())),
                Pose::Fade { from, to, .. } => {
                    ids(from, out);
                    out.extend(to.clips.iter().map(|c| c.source_id.clone()));
                }
            }
        }
        let mut used = vec![];
        ids(&upper.pose, &mut used);
        let base = frames.iter().find(|l| l.source_layer_name == "Base Layer").ok_or("no original base layer")?;
        let mut base_ids = vec![];
        ids(&base.pose, &mut base_ids);
        for x in &used {
            if !h.trace.contains(x) {
                h.trace.push(x.clone());
            }
        }
        self.q
            .write_buffer(&h.world.vb, 0, bytemuck::cast_slice(&pose.vertices));
        h.world.draws[0].2 = pose.bounds;
        h.holder_pose=(h.held_visible||s.apparatus_held()).then_some((pose.holder_pos.to_array(),pose.holder_rot.to_array()));
        if h.held_visible {
        let transform = mirrored()
            * Mat4::from_rotation_translation(pose.holder_rot, pose.holder_pos)
            * mirrored();
        let source = h
            .item
            .prefab_source
            .as_ref()
            .ok_or("missing original hand item vertices")?;
        let mut vertices = source.clone();
        let bb = set_matrix(&mut vertices, source, transform)?;
        self.q
            .write_buffer(&h.item.vb, 0, bytemuck::cast_slice(&vertices));
        for r in &mut h.item.draws {
            r.2 = bb;
        }
        if let Some(t) = &mut self.torch {
            t.hand = Some((pose.holder_pos, pose.holder_rot));
        }
        } else if let Some(t) = &mut self.torch {
            t.hand = None;
        }
        let base_paths = match &base.pose {
            lre_original_player_animator::playback::Pose::State(x) => &x.full_path,
            lre_original_player_animator::playback::Pose::Fade{to,..} => &to.full_path,
        };
        let special=frames.iter().find(|f| f.source_layer_name=="SpecialAnimations").ok_or("missing source special layer")?;
        let (special_state, special_clips)=match &special.pose {
            lre_original_player_animator::playback::Pose::State(x)=>(&x.full_path,&x.clips),
            lre_original_player_animator::playback::Pose::Fade{to,..}=>(&to.full_path,&to.clips),
        };
        self.hand_evidence = json!({"source_special_state":special_state,
            "source_special_weight":special.weight,"source_special_clip":special_clips.first().map(|x| &x.source_id),
            "source_special_seconds":special_clips.first().map(|x| x.time_seconds),
            "active_base_state":base_paths,"base_clips":base_ids,"held_mesh_visible":h.held_visible,"rig_submitted":h.visible,"moving":moving,"sprinting":sprinting,"actual_actor":"level3:6903","camera":"level3:3645","skinned_mesh":"sharedassets3.assets:965","weighted_vertices":pose.vertices.len(),"skin_bones":29,"actual_holder":"level3:2945","item":if h.held_visible {Some(if h.is_pro{"sharedassets1.assets:4221"}else{"sharedassets1.assets:6302"})} else {None},"source_weighted_chain_ik":["level3:7611","level3:7780"],"actual_clips_seen":h.trace,"active_upper":used,"upper_weight":upper.weight,"eye_unity":eye.to_array(),"look_dir_unity":dir.to_array(),"arm_bounds_obj":[pose.bounds[0].to_array(),pose.bounds[1].to_array()],"holder_unity":pose.holder_pos.to_array(),"rotation_unity":pose.holder_rot.to_array()});
        if lever_active && std::env::var_os("LRE_QA_LEVER_TRACE").is_some(){
            // Diagnostic only, on the actual accepted path after native skin upload.
            eprintln!("LRE_LEVER_POSE {}",json!({"clip":self.hand_evidence["source_special_clip"],
                "state":special_state,"seconds":self.hand_evidence["source_special_seconds"],
                "weight":special.weight,"rig_submitted":h.visible,"skin_bones":pose.skin_joints.len(),
                "skin_joints":pose.skin_joints.iter().map(|j|j.to_array()).collect::<Vec<_>>() }));
        }
        if std::env::var_os("LRE_QA_ITEM_ANIM").is_some(){
            use lre_original_player_animator::playback::{Pose,Playing};
            fn push(v:&mut Vec<Value>,s:&Playing,a:f32){for c in &s.clips{let w=c.tree_weight*a;if w>1e-6{v.push(json!({"clip":c.source_id,"state":s.full_path,"weight":w,"seconds":c.time_seconds}));}}}
            fn list(v:&mut Vec<Value>,p:&Pose,w:f32){match p{Pose::State(s)=>push(v,s,w),Pose::Fade{from,to,progress,..}=>{list(v,from,w*(1.-progress));push(v,to,w*progress);}}}
            let mut positive=vec![];list(&mut positive,&upper.pose,upper.weight);self.hand_evidence["weighted_upper"]=json!(positive);
        }
        Ok(())
    }
    pub fn bind_crew_motion(&mut self, root: &Path) -> R<()> {
        if self.crew_clip.is_none() {
            self.crew_clip = Some(super::super::crew_curve::Clip::load(root)?);
        }
        Ok(())
    }
    pub fn set_crew_landing_frame(&mut self, t: f64) -> R<[f32; 3]> {
        if self.exterior.is_none() || !t.is_finite() {
            return Err("no prepared exterior/invalid crew motion time".into());
        }
        let c = self.crew_clip.as_ref().ok_or("crew motion not bound")?;
        self.display_exterior = true;
        self.exterior_from_ship = c.delta_obj(t);
        Ok(c.pose(t).transform_point3(Vec3::ZERO).to_array())
    }
    pub fn activate_landed_experimentation(&mut self) -> R<()> {
        if self.exterior.is_none() {
            return Err("exterior not prepared".into());
        }
        self.display_exterior = true;
        self.exterior_from_ship = Mat4::IDENTITY;
        Ok(())
    }
    pub fn relative_return_camera(
        &self,
        eye: [f32; 3],
        look: [f32; 3],
    ) -> ([f32; 3], [f32; 3], [f32; 3]) {
        self.return_basis
            .as_ref()
            .map_or((eye, look, [0., 1., 0.]), |b| {
                let (e, l) = b.eye_target_in_ship(eye, look);
                let u = b
                    .canonical_world_from_ship
                    .inverse()
                    .transform_vector3(Vec3::from_array(self.absolute_return_up).as_dvec3())
                    .as_vec3()
                    .normalize()
                    .to_array();
                (e, l, u)
            })
    }
    pub fn carry_source_return(
        &mut self,
        frame: &lre_original_physics::departure::DepartureHullFrame,
        door: &lre_original_physics::door::DoorCollisionFrame,
        up: [f32; 3],
    ) -> R<()> {
        if !matches!(
            frame.clip_source_id.as_str(),
            "sharedassets3.assets:1298" | "sharedassets3.assets:1297"
        ) || !frame.time_s.is_finite()
        {
            return Err("unexpected original return frame".into());
        }
        let a = super::super::departure_view::DepartureView::from_source(
            &frame.hull_world_unity,
            &frame.landed_hull_world_unity,
        )?;
        let mut relative = door.clone();
        let mut exact_doors = Vec::new();
        for p in &mut relative.poses {
            let o = frame
                .collider(p.collider_id)
                .ok_or("absolute animated physical return shape missing")?;
            if o.source_transform != p.transform_id {
                return Err("source return shape references wrong hatch".into());
            }
            if o.effective_active() && o.native_bounds.is_none() {
                return Err("active native hatch bounds missing".into());
            }
            p.unity_world = a.relative_source_pose(&o.unity_world)?;
            if let Some(b) = o.native_bounds {
                p.world_bounds = b;
            }
            exact_doors.push(json!({"source":p.collider_id,"actual_absolute":o.unity_world,"native_world_bounds":o.native_bounds,"draw_pose_in_landed_space":p.unity_world}));
        }
        self.apply_door_frame(&relative)?;
        self.exterior_from_ship = a.renderer_world_from_ship;
        self.return_basis = Some(a);
        self.absolute_return_up = up;
        self.return_frame_receipt = json!({"clip":frame.clip_source_id,"t":frame.time_s,"hull_world_unity":frame.hull_world_unity,"exact_shared_door_receipt":exact_doors,"source_door_clip":door.source_clip,"absolute_player_camera_up":up,"owned_same_sample_colliders":frame.colliders.len()});
        Ok(())
    }
    pub fn clear_stable_return_basis(&mut self) {
        if self.return_basis.is_some() && !self.return_detach_receipt.is_null() {
            self.return_basis=None;self.exterior_from_ship=Mat4::IDENTITY;
            self.absolute_return_up=[0.,1.,0.];self.return_detach_receipt=Value::Null;
            self.return_frame_receipt=Value::Null;
        }
    }

    pub fn detach_source_return(
        &mut self,
        req: &lre_original_ship_walk::ReturnSceneDetach,
    ) -> R<()> {
        if !matches!((req.destination.serialized_scene.as_str(),req.destination.unity_project_path.as_str()),
            ("level4","Assets/Scenes/Level1Experimentation.unity")|("level7","Assets/Scenes/CompanyBuilding.unity")|("level9","Assets/Scenes/Level4March.unity")|("level5","Assets/Scenes/Level2Assurance.unity")|("level12","Assets/Scenes/Level7Offense.unity")|("level6","Assets/Scenes/Level3Vow.unity")|("level15","Assets/Scenes/Level10Adamance.unity"))
            || self
                .exterior
                .as_ref()
                .is_none_or(|x| x.metrics["scene"] != req.destination.serialized_scene)
            || !self.display_exterior
            || self.return_basis.is_none()
            || !self.return_detach_receipt.is_null()
        {
            return Err("return request does not match the live additive GPU scene".into());
        }
        let prior = self.scene_metrics();
        self.d.poll(g::PollType::Wait).map_err(err)?;
        let hull = self.exterior_from_ship;
        self.unload_experimentation();
        self.exterior_from_ship = hull;
        if self.exterior.is_some()
            || self.cargo.is_some() || self.pro_cargo.is_some()
            || self.display_exterior
            || self.exterior_draws != 0
            || self.supply_phase.is_some()
        {
            return Err("original additive GPU scene or cargo did not detach".into());
        }
        self.return_detach_receipt = json!({"nonce":req.nonce,"original_scene_index":req.original_additive_scene_index,"level":req.destination.serialized_scene,"unity_project_path":req.destination.unity_project_path,"before":prior,"after":self.scene_metrics(),"native_queue_drained_before_drop":true,"cargo_world_retained":false});
        Ok(())
    }
    pub fn unload_experimentation(&mut self) {
        self.display_exterior = false;
        self.exterior.take();
        self.cargo.take();self.pro_cargo.take();
        self.cargo_draws = 0;
        self.supply_phase = None;
        self.exterior_from_ship = Mat4::IDENTITY;
        self.exterior_draws = 0;
        self.source_camera_mask.take();
        self.masked_exterior_draws = 0;
        self.extraneous_unstock_draws = 0;
    }
    pub fn scene_metrics(&self) -> Value {
        json!({"ship":self.ship.metrics,"exterior_floodlights":json!({"sources":["level3:4618","level3:4621"],"binds":self.exterior_flood_binds,"active":self.exterior_last_flood.is_some(),"scope":"direct cone attenuation only; no outdoor caster atlas for roof spots"}),"march_pbr_setting":self.enhanced_march,"march_directional":self.exterior.as_ref().and_then(|w|w.source_sun.as_ref()).and_then(|c|c.last_gpu_sample.as_ref().map(|s|c.report(s))),"march_sky":self.exterior.as_ref().and_then(|w|w.march_sky.as_ref()).map(|s|s.report()),"moon":self.exterior.as_ref().map(|m|&m.metrics),"exterior_visible":self.display_exterior,"exterior_gpu_loads":self.exterior_uploads,"gpu_device_creations":1,"original_camera_mask_enabled":self.mask_exterior,"camera_mask_proof":self.source_camera_mask.as_ref().map(|m|&m.report),"masked_last_frame":self.masked_exterior_draws,"unstock_exterior_draws":self.extraneous_unstock_draws})
    }
    pub fn qa_source_light_switch(&self, active: bool) -> R<()> {
        let (b, _, r) = self.source_rig.as_ref().ok_or("source rig missing")?;
        self.q.write_buffer(
            b,
            0,
            bytemuck::bytes_of(&(if active { r.count[0] } else { 0u32 })),
        );
        Ok(())
    }
    pub fn source_clip_at(&mut self, time: f64) -> R<Vec<String>> {
        let (b, _, initial) = self
            .source_rig
            .as_ref()
            .ok_or("clip applied no source rig")?;
        let mut r = *initial;
        let tracks = self.rig_report["switch_clip"]["tracks"]
            .as_array()
            .ok_or("no actual source light clip tracks")?;
        let mut changed = vec![];
        for t in tracks {
            let ix = t["index"].as_u64().ok_or("missing source slot")? as usize;
            if ix >= r.count[0] as usize {
                return Err("bad source light slot".into());
            }
            let p = t["keys"]
                .as_array()
                .ok_or("no source key list")?
                .iter()
                .rev()
                .find(|k| k["time_s"].as_f64().unwrap() <= time);
            if p.is_some_and(|k| k["enabled"] == false) {
                r.data[ix].rgb_cd[3] = 0.;
                changed.push(
                    t["target"]
                        .as_str()
                        .ok_or("missing original light target")?
                        .into(),
                );
            }
        }
        self.q.write_buffer(b, 0, bytemuck::bytes_of(&r));
        Ok(changed)
    }
    pub fn tick_crt(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        near: f32,
        far: f32,
        terminal: bool,
        orbit: bool,
    ) -> R<()> {
        let Some(c) = &mut self.crt else {
            return Ok(());
        };
        let flip = Vec3::new(-1., 1., 1.);
        let e = Vec3::from_array(eye) * flip;
        let t = Vec3::from_array(look) * flip;
        let size = self
            .screen
            .as_ref()
            .filter(|s| s.active)
            .map_or([self.config.width, self.config.height], |s| s.size);
        let vp = Mat4::perspective_rh(fov.to_radians(), size[0] as f32 / size[1] as f32, near, far)
            * Mat4::look_at_rh(e, t, Vec3::Y);
        let visible = self
            .ship
            .draw_owner
            .iter()
            .enumerate()
            .any(|(i, id)| id == "level3:3832" && !outside_frustum(vp, self.ship.draws[i].2));
        if c.due(1. / 60., orbit, visible, terminal) {
            c.capture(
                &self.ship,
                &self.d,
                &self.q,
                &self.source_rig.as_ref().ok_or("missing true lighting")?.1,
                self.remote_crew.as_ref(),
            )?;
        }
        Ok(())
    }
    pub fn set_orbital_page(&mut self, show:bool, dest:Option<(&str,&str)>)->R<()>{
        if let Some(c)=self.crt.as_mut(){c.orbit.update(&self.q,show,dest)?;} Ok(())
    }
    pub fn orbital_receipt(&self)->Value{self.crt.as_ref().map(|c|c.orbit.receipt()).unwrap_or(Value::Null)}
    pub fn orbital_aim(&self)->Option<[f32;3]>{self.crt.as_ref().map(|c|{let a=self.ship.draws[c.orbit.section].2;((a[0]+a[1])*0.5*Vec3::new(-1.,1.,1.)).to_array()})}
    pub fn crt_aim(&self) -> Option<[f32; 3]> {
        self.crt.as_ref().map(|c| {
            let a = self.ship.draws[c.draw].2;
            ((a[0] + a[1]) * 0.5 * Vec3::new(-1., 1., 1.)).to_array()
        })
    }
}
