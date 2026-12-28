//! Observe committed actions and animation clocks. Playback cannot mutate mission state.
use super::{
    media_device::{Block, Device},
    user_media::{self, Bank},
};
use lre_original_audio::{
    event_stream::{Event, Receiver, Sender},
    mixer::QueueResult,
};
use lre_original_player_animator::{
    markers::Timeline,
    playback::{LayerSample, Pose},
};
use lre_original_ship_walk::{FlashlightEvent, LiveShip};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[path="menu_music.rs"] mod menu_music;
use std::time::{Duration,Instant};
type Point = [f32; 3];
fn translation(m: &[[f64; 4]; 4]) -> Point {
    std::array::from_fn(|i| m[i][3] as f32)
}
fn supply_position(s: &LiveShip) -> Option<Point> {
    let f=s.supply_render_frame()?;
    f.render_parts.iter().any(|p|p.visible).then_some(f.audio_source_world)
}

pub struct Bus {
    pub master_gain:f32,
    menu_music:Option<menu_music::MenuTrack>,
    menu_audio_next:Option<Instant>,
    trace: bool,
    loaded: bool,
    error: Option<String>,
    device: Option<Device>,
    bank: Option<Bank>,
    contact: Option<super::user_media::contact::Contact>,
    contact_state: Option<u32>,
    source_terminal: Option<super::terminal_source_media::TerminalMedia>,
    timeline: Timeline,
    sender: Sender,
    receiver: Receiver,
    tick: u64,
    eye: Point,
    right: Point,
    landed: bool,
    climbing: bool,
    lever: bool,
    orbit: bool,
    delivery: bool,
    hand_state: BTreeMap<u64, u32>,
    clocks: BTreeSet<String>,
    records: Vec<Event>,
    counts: BTreeMap<String, u64>,
    queued: u64,
    dropped: u64,
    unmapped: u64,
    spatial: u64,
    nonzero: u64,
    frames: u64,
    clipped: u64,
    peak: f32,
    device_drops: u64,
}
impl Bus {
    pub fn load(root: &Path, trace: bool) -> Self {
        let session = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |t| (t.as_nanos() as u64).max(1));
        let mut bus = Self {
            master_gain:1.,
            menu_music:None, menu_audio_next:None,
            trace,
            loaded: false,
            error: None,
            device: None,
            bank: None,
            contact: None,
            contact_state: None,
            source_terminal: None,
            timeline: Timeline::default(),
            sender: Sender::new(session, 1).expect("nonzero local IDs"),
            receiver: Receiver::new(session).expect("nonzero session"),
            tick: 0,
            eye: [0.; 3],
            right: [1., 0., 0.],
            landed: false,
            climbing: false,
            lever: false,
            orbit: false,
            delivery: false,
            clocks: BTreeSet::new(),
            hand_state: BTreeMap::new(),
            records: Vec::new(),
            counts: BTreeMap::new(),
            queued: 0,
            dropped: 0,
            unmapped: 0,
            spatial: 0,
            nonzero: 0,
            frames: 0,
            clipped: 0,
            peak: 0.,
            device_drops: 0,
        };
        match user_media::load(root, trace) {
            Ok(Some(pack)) => {
                bus.loaded = true;
                if pack.enable_device || trace {
                    match menu_music::MenuTrack::load(root,pack.source_master){
                        Ok(track)=>bus.menu_music=track,
                        Err(e)=>bus.warn(format!("licensed user menu music unavailable: {e}")),
                    }
                }
                bus.contact = pack.contact;
                bus.timeline = pack.timeline;
                bus.bank = pack.bank;
                if bus.bank.is_some() {
                    match super::terminal_source_media::TerminalMedia::load(root) {
                        Ok(terminal) => bus.source_terminal = terminal,
                        Err(e) => bus.warn(format!("terminal cues: {e}")),
                    }
                }
                if pack.enable_device && !trace && (bus.menu_music.is_some() || bus.bank.is_some()) {
                    match Device::open() {
                        Ok(device) => bus.device = Some(device),
                        Err(e) => bus.warn(e),
                    }
                }
            }
            Ok(None) => (),
            Err(e) => bus.warn(e),
        }
        bus
    }
    fn warn(&mut self, e: String) {
        if self.error.is_none() {
            eprintln!("user-media: {e}");
            self.error = Some(e);
        }
    }
    pub fn set_intro_announcer(&mut self,enabled:bool){if let (Some(a),Some(b))=(self.contact.as_mut().and_then(|c|c.arrival.as_mut()),self.bank.as_mut()){a.set_enabled(b,enabled)}}
    pub fn intro_is_playing(&self)->bool{self.contact.as_ref().and_then(|c|c.arrival.as_ref()).zip(self.bank.as_ref()).is_some_and(|(a,b)|a.playing(b))}
    pub fn cut_intro(&mut self,s:&LiveShip)->Result<bool,String>{let has_cut=self.contact.as_ref().is_some_and(|c|c.ladder.is_some());if let (Some(a),Some(b))=(self.contact.as_mut().and_then(|c|c.arrival.as_mut()),self.bank.as_mut()){a.cut(b,self.eye,self.right,s,has_cut)}else{Ok(false)}}
    pub fn set_main_menu(&mut self,open:bool){
        if let Some(t)=&mut self.menu_music{
            if open{if !t.active(){t.enter();self.menu_audio_next=Some(Instant::now());}}
            else if t.active(){
                t.exit();
                self.menu_audio_next=None;
                if let Some(d)=&self.device{d.discard_queued();}
            }
        }
    }
    fn one_menu_block(&mut self)->Result<bool,String>{
        let Some(t)=self.menu_music.as_mut()else{return Ok(false)};
        let Some(b)=t.frame(self.master_gain.clamp(0.,1.),self.trace)?else{return Ok(false)};
        if let Some(device)=&self.device{if !device.send(b){self.device_drops+=1;}}
        Ok(true)
    }
    /// Wake the event loop at audio cadence without re-rendering the static menu.
    /// Only this dedicated menu clock advances; no gameplay event or physics tick.
    pub fn menu_audio_wake(&mut self,now:Instant)->Option<Instant>{
        let Some(mut when)=self.menu_audio_next else{return None};
        if self.device.is_none()&&!self.trace{return None}
        let block=Duration::from_secs_f64(1./60.);
        for _ in 0..4{
            if now<when{break}
            match self.one_menu_block(){
                Ok(true)=>when+=block,
                Ok(false)=>{self.menu_audio_next=None;return None;},
                Err(e)=>{self.warn(e);self.set_main_menu(false);return None;}
            }
        }
        if when<=now{when=now+block}
        self.menu_audio_next=Some(when);
        Some(when)
    }
    /// Hidden tests only; exercise real local PCM without passing samples to a device.
    pub fn qa_menu_audio_frames(&mut self,n:usize)->Result<(),String>{
        if !self.trace||self.device.is_some(){return Err("menu audio QA requires muted hidden mode".into())}
        if self.menu_music.is_none(){return Err("exact local menu audio not found".into())}
        for _ in 0..n{if !self.one_menu_block()?{return Err("source main menu audio not active".into())}}
        Ok(())
    }
    pub fn warning(&self) -> Option<&str> {
        self.error.as_deref()
    }
    fn active(&self) -> bool {
        self.loaded || self.trace
    }
    pub fn terminal_presented(&mut self, ship: &LiveShip) {
        let Some((generation, node)) = ship.media_terminal_node() else {
            return;
        };
        let Some(terminal) = &mut self.source_terminal else {
            return;
        };
        match terminal.present_local(generation, node) {
            Ok(Some(cue)) => self.cue(cue),
            Ok(None) => (),
            Err(e) => self.warn(e),
        }
    }
    pub fn cue(&mut self, name: &str) {
        self.emit(name, None)
    }
    fn emit(&mut self, name: &str, pos: Option<Point>) {self.emit_native(name,pos,None)}
    fn emit_native(&mut self, name: &str, pos: Option<Point>, lamp:Option<&str>) {
        if !self.active() {
            return;
        }
        let result = self
            .sender
            .emit(self.tick, name, pos)
            .and_then(|event| self.receive_native(event,lamp));
        if let Err(e) = result {
            self.warn(e)
        }
    }
    // Local and future remote events share one replay gate. A network host must still
    // validate ownership and translate timestamps before submitting remote events.
    #[cfg(test)]
    fn receive(&mut self, event: Event) -> Result<(), String> {self.receive_native(event,None)}
    fn receive_native(&mut self, event: Event, lamp:Option<&str>) -> Result<(), String> {
        if !self.receiver.accept(&event)? {
            return Ok(());
        }
        let mut queue = match &mut self.bank {
            Some(bank) => bank.play(&event.name, event.position, self.eye, self.right)?,
            None => None,
        };
        if queue.is_none() {
            if let (Some(id),Some(fx),Some(bank))=(lamp,self.contact.as_mut().and_then(|c|c.extra.as_mut()),self.bank.as_mut()) {
                queue=fx.lamp(bank,id,&event.name,self.tick,self.trace)?;
            }
        }
        match queue {
            Some(QueueResult::Queued { .. }) => {
                self.queued += 1;
                self.spatial += u64::from(event.position.is_some());
            }
            Some(QueueResult::DroppedCapacity) => self.dropped += 1,
            None => self.unmapped += 1,
        }
        if self.trace {
            *self.counts.entry(event.name.clone()).or_default() += 1;
            if self.records.len() < 4096 {
                self.records.push(event)
            }
        }
        Ok(())
    }
    fn observe(&mut self, stream: u64, clip: &str, seconds: f64, position: Option<Point>) {
        if self.trace && !self.clocks.contains(clip) {
            self.clocks.insert(clip.to_owned());
        }
        match self.timeline.advance(stream, clip, seconds) {
            Ok(events) => {
                for event in events {
                    self.emit(&event, position)
                }
            }
            Err(e) => self.warn(e),
        }
    }
    pub fn flashlight(&mut self, s: &mut LiveShip) {
        if !self.active() {
            return;
        }
        if let Some(action) = s.take_flashlight_event() {
            let equipped=s.equipped_flashlight();
            self.emit_native(match action {
                FlashlightEvent::Activated => "flashlight.on",
                FlashlightEvent::Deactivated => "flashlight.off",
                FlashlightEvent::BatteryExhausted => "flashlight.empty",
            },None,equipped.as_ref().map(|e|e.prefab_ref))
        }
    }
    pub fn supply_opened(&mut self, s: &LiveShip) {
        self.emit("delivery.open", supply_position(s))
    }
    pub fn listener(&mut self, s: &LiveShip) {
        if !self.active() {
            return;
        }
        let v = s.view();
        self.eye = v.eye;
        let x = v.look[0] - v.eye[0];
        let z = v.look[2] - v.eye[2];
        if x.hypot(z) > 1e-6 {
            self.right = [z, 0., -x]
        }
    }
    /// Observe the dominant contributing motion per visible layer. Do not double
    /// trigger the frozen or fading-out recipe during interrupted transitions.
    pub fn hands(&mut self, layers: &[LayerSample], visible: bool) {
        if !self.active() {
            return;
        }
        // Some rigs omit masked layers from the frame, or disappear entirely.
        // On re-entry these clocks must not inherit observations from the old rig.
        self.hand_state.retain(|stream, _| {
            let present = visible
                && layers
                    .iter()
                    .any(|l| *stream == 100 + l.source_layer as u64);
            if !present {
                self.timeline.stop(*stream);
            }
            present
        });
        if !visible {
            return;
        }
        for layer in layers {
            let stream = 100 + layer.source_layer as u64;
            let mut weight = layer.weight;
            let mut pose = &layer.pose;
            let state = loop {
                match pose {
                    Pose::State(s) => break s,
                    Pose::Fade {
                        from,
                        to,
                        progress,
                        source_frozen,
                    } => {
                        if *source_frozen || *progress >= 0.5 {
                            weight *= progress;
                            break to;
                        }
                        weight *= 1. - progress;
                        pose = from;
                    }
                }
            };
            let best = state
                .clips
                .iter()
                .filter(|c| visible && weight * c.tree_weight > 0.)
                .max_by(|a, b| a.tree_weight.total_cmp(&b.tree_weight));
            if let Some(clip) = best {
                if self
                    .hand_state
                    .insert(stream, state.full_path_hash)
                    .is_some_and(|id| id != state.full_path_hash)
                {
                    self.timeline.stop(stream);
                }
                if let Some(duration) = clip.loop_duration_s {
                    if self.trace && !self.clocks.contains(&clip.source_id) {
                        self.clocks.insert(clip.source_id.to_owned());
                    }
                    match self.timeline.advance_looping(
                        stream,
                        &clip.source_id,
                        state.normalized_time * duration,
                        duration,
                    ) {
                        Ok(events) => {
                            for event in events {
                                self.emit(&event, None);
                            }
                        }
                        Err(e) => self.warn(e),
                    }
                } else {
                    self.observe(stream, &clip.source_id, f64::from(clip.time_seconds), None);
                }
            } else {
                self.hand_state.remove(&stream);
                self.timeline.stop(stream);
            }
        }
    }
    /// Local locomotion follows the accepted actor and base controller, never the visibility of the arms.
    pub fn locomotion(&mut self, s: &LiveShip, layers: &[LayerSample], accepted_moving: bool, sprinting: bool) {
        if let (Some(c),Some(b))=(self.contact.as_mut(),self.bank.as_mut()){match c.ladder(b,layers,s,self.trace){Ok((q,d))=>{self.queued+=q;self.dropped+=d},Err(e)=>self.warn(e)}}
        const STREAM: u64 = 901;
        if self.contact.is_none() { return }
        let Some(layer) = layers.iter().find(|l| l.source_layer == 0 && l.weight > 0.) else {
            self.timeline.stop(STREAM); self.contact_state = None; return
        };
        let mut p = &layer.pose;
        let state = loop { match p { Pose::State(s) => break s, Pose::Fade{from,to,progress,source_frozen} => {
            if *source_frozen || *progress >= 0.5 { break to } p=from;
        }}};
        let Some(clip) = state.clips.iter().filter(|c|c.tree_weight>0.).max_by(|a,b|a.tree_weight.total_cmp(&b.tree_weight)) else {
            self.timeline.stop(STREAM); self.contact_state=None; return
        };
        if self.contact_state.replace(state.full_path_hash) != Some(state.full_path_hash) { self.timeline.stop(STREAM); }
        let result=match clip.loop_duration_s {
            Some(d)=>self.timeline.advance_looping(STREAM,&clip.source_id,state.normalized_time*d,d),
            None=>self.timeline.advance(STREAM,&clip.source_id,f64::from(clip.time_seconds))
        };
        match result {
            Err(e)=>self.warn(e),
            Ok(markers)=>for marker in markers {
                if marker!="src.anim.PlayFootstepLocal" || !accepted_moving || !s.on_ground() || s.ladder_active() || s.view().terminal_open {continue}
                let (Some(contact),Some(bank))=(self.contact.as_mut(), self.bank.as_mut()) else {return};
                let r=contact.marker(bank,s.current_floor_source(),s.player_body_pose().0,sprinting,&clip.source_id);
                match r { Ok(Some(QueueResult::Queued{..}))=>{self.queued+=1;},Ok(Some(QueueResult::DroppedCapacity))=>self.dropped+=1,
                    Ok(None)=>self.unmapped+=1,Err(e)=>self.warn(e) }
            }
        }
    }
    /// Called only at a known fresh standard slot (or with actual verified stats for a future resume).
    pub fn observe_session_audio(&mut self, stats:Option<(i32,bool)>){
        if let Some(a)=self.contact.as_mut().and_then(|c|c.arrival.as_mut()){a.session_loaded(stats,self.tick);}
    }
    pub fn tick(&mut self, s: &mut LiveShip, quick_open:bool) {
        if !self.active() {
            return;
        }
        if let (Some(c),Some(b))=(&mut self.contact,&mut self.bank){
            match c.air(b,s.on_ground(),s.jump_in_progress(),s.current_floor_source(),s.contact_vertical_speed(),self.tick,self.trace){
                Ok((queued,dropped))=>{self.queued+=queued;self.dropped+=dropped},Err(e)=>self.warn(e)
            }
        }
        if let (Some(a),Some(b))=(self.contact.as_mut().and_then(|c|c.bell.as_mut()),self.bank.as_mut()){
            if let Err(e)=a.update(b,s.company_desk_frame(),self.eye,self.right,self.tick,self.trace){self.warn(e)}
        }
        if let (Some(a),Some(b))=(self.contact.as_mut().and_then(|c|c.arrival.as_mut()),self.bank.as_mut()){
            if let Err(e)=a.update(b,s,self.tick,quick_open,self.eye,self.right,self.trace){self.warn(e)}
        }
        if let (Some(a),Some(b))=(self.contact.as_mut().and_then(|c|c.crew.as_mut()),self.bank.as_mut()) {
            if let Err(e)=a.update(b,s,self.tick,self.eye,self.right,self.trace){self.warn(e)}
        }
        self.flashlight(s);
        let lever = s.lever_animation_active();
        if lever && !self.lever {
            self.cue("lever.start")
        }
        self.lever = lever;
        let climbing = s.ladder_active();
        if climbing != self.climbing {
            self.cue(if climbing {
                "ladder.start"
            } else {
                "ladder.end"
            });
        }
        self.climbing = climbing;
        let landed = s.landed_scene();
        if landed && !self.landed {
            self.cue("ship.landed")
        }
        self.landed = landed;
        if let Some(t) = s
            .crew_landing_clip_time()
            .filter(|_| s.return_phase().is_none())
        {
            self.observe(1, "ship.landing", f64::from(t), None)
        } else {
            self.timeline.stop(1)
        }
        if let Some(f) = s.return_hull_frame() {
            self.observe(
                2,
                &f.clip_source_id,
                f.time_s,
                Some(translation(&f.hull_world_unity)),
            );
        } else {
            self.timeline.stop(2)
        }
        if let Some(f) = s.door_collision_frame() {
            let p = f.poses.first().map(|p| translation(&p.unity_world));
            self.observe(3, &f.source_clip, f.sampled_seconds, p)
        } else {
            self.timeline.stop(3)
        }
        if let (Some(a),Some(b))=(self.contact.as_mut().and_then(|c|c.supply.as_mut()),self.bank.as_mut()) {
            let f=s.supply_render_frame().filter(|_|s.stable_orbit_checkpoint().is_none());
            match a.step(b,f,self.eye,self.right,self.tick,self.trace){Ok((q,d))=>{self.queued+=q;self.spatial+=q;self.dropped+=d},Err(e)=>self.warn(e)}
        }
        if let Some(f) = s.supply_render_frame() {
            let p = supply_position(s);
            if !self.delivery && p.is_some() {
                self.emit("delivery.visible", p)
            }
            self.delivery = p.is_some();
            self.observe(4, f.clip_source_id, f64::from(f.seconds), p)
        } else {
            self.delivery = false;
            self.timeline.stop(4)
        }
        if !self.orbit && s.return_phase().is_some() && s.stable_orbit_checkpoint().is_some() {
            self.orbit = true;
            self.cue("orbit.ready")
        }
        if let Some(bank) = &mut self.bank {
            let mut block: Block = [0.; 1600];
            match bank.mixer.render_f32(&mut block) {
                Ok(stats) => {
                    if self.master_gain!=1.{for v in &mut block{*v*=self.master_gain;}}
                    self.frames += stats.frames as u64;
                    self.clipped += stats.clipped_samples as u64;
                    if self.trace {
                        if let Some(a)=self.contact.as_mut().and_then(|c|c.supply.as_mut()){a.samples(std::array::from_fn(|i|stats.traced_nonzero[i]));}
                        if let Some(a)=self.contact.as_mut().and_then(|c|c.crew.as_mut()){a.samples(stats.traced_nonzero);}
                        if let Some(a)=self.contact.as_mut().and_then(|c|c.arrival.as_mut()){a.samples(stats.traced_arrivals);}
                    if let Some(l)=self.contact.as_mut().and_then(|c|c.ladder.as_mut()){l.samples(stats.traced_ladder);}
                        if let Some(a)=self.contact.as_mut().and_then(|c|c.bell.as_mut()){a.samples(stats.traced_company_desk);}
                        // Nonzero counts for jumps/lamp now come from each mixed source, never ambient.
                        for sample in &block {
                            self.peak = self.peak.max(sample.abs());
                            self.nonzero += u64::from(*sample != 0.);
                        }
                        if let Some(fx)=self.contact.as_mut().and_then(|c|c.extra.as_mut()){fx.samples(stats.traced_nonzero);}
                    }
                    if let Some(device) = &self.device {
                        if !device.send(block) {
                            self.device_drops += 1
                        }
                    }
                }
                Err(e) => self.warn(e),
            }
        }
        self.tick += 1;
    }
    pub fn report(&self) -> Value {
        json!({"loaded":self.loaded,"device":self.device.is_some(),"error":self.error,
            "main_menu_music":self.menu_music.as_ref().map(|x|x.report()),
            "footsteps":self.contact.as_ref().map(|x|x.report()),"ticks":self.tick,"frames":self.frames,"nonzero_samples":self.nonzero,
            "peak":self.peak,"clipped":self.clipped,"clips":self.bank.as_ref().map_or(0,|b|b.clips.len()),
            "queued":self.queued,"spatial":self.spatial,"unmapped":self.unmapped,"dropped":self.dropped,
            "device_drops":self.device_drops,"counts":self.counts,"clocks":self.clocks,"events":self.records})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lre_original_player_animator::{
        markers::Marker,
        playback::{ClipSample, Playing},
    };
    fn empty_bus() -> Bus {
        let missing = std::env::temp_dir().join(format!(
            "LRE-absent-{pid}-{time}",
            pid = std::process::id(),
            time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(!missing.exists());
        Bus::load(&missing, true)
    }
    fn layer(hash: u32, t: f64) -> LayerSample {
        LayerSample {
            source_layer: 0,
            source_layer_name: "test".into(),
            weight: 1.,
            transition_full_path_hash: None,
            pose: Pose::State(Playing {
                full_path_hash: hash,
                full_path: "test".into(),
                normalized_time: t,
                clips: vec![ClipSample {
                    source_id: "loop".into(),
                    time_seconds: t.rem_euclid(1.) as f32,
                    loop_duration_s: Some(1.),
                    tree_weight: 1.,
                }],
            }),
        }
    }
    #[test]
    fn native_hand_cursors_survive_loops_but_not_disappeared_rigs() {
        let mut bus = empty_bus();
        bus.timeline = Timeline::new(BTreeMap::from([(
            "loop".into(),
            vec![
                Marker {
                    seconds: 0.1,
                    event: "a".into(),
                },
                Marker {
                    seconds: 0.9,
                    event: "b".into(),
                },
            ],
        )]))
        .unwrap();
        for t in [0.2, 0.2, 2.2, 2.2] {
            bus.hands(&[layer(7, t)], true);
        }
        assert_eq!(bus.counts["a"], 3);
        assert_eq!(bus.counts["b"], 2);
        bus.hands(&[], true);
        bus.hands(&[layer(7, 3.2)], true);
        assert_eq!(bus.counts["a"], 4);
        assert_eq!(bus.counts["b"], 2);
        bus.hands(&[layer(8, 3.2)], true);
        assert_eq!(bus.counts["a"], 5);
        bus.hands(&[layer(8, 7.2)], false);
        bus.hands(&[layer(8, 7.2)], true);
        assert_eq!(bus.counts["a"], 6);
        assert_eq!(bus.counts["b"], 2);
        assert!(bus.warning().is_none());
    }
    #[test]
    fn event_replay_reaches_client_only_once_without_a_profile_or_output_device() {
        let mut bus = empty_bus();
        let event = bus.sender.emit(0, "terminal.open", None).unwrap();
        bus.receive(event.clone()).unwrap();
        bus.receive(event).unwrap();
        let r = bus.report();
        assert_eq!(r["counts"]["terminal.open"], 1);
        assert_eq!(r["unmapped"], 1);
        assert_eq!(r["device"], false);
        assert_eq!(r["loaded"], false);
        assert!(bus.warning().is_none());
    }
}
