//! Experimental native mirror of the opt-in loopback crew input protocol.
use super::*;
use lre_original_replication::{
    crew_client::{CrewClient, Desk as NetDesk, Link, Submit, Update},
    crew_motion::CrewInput,
    lobby::Hello,
};
use std::net::SocketAddr;
pub(super) struct Crew {
    client: CrewClient,
    view: Option<Update>,
    pub accepted: u64,
    pub compared: u64,
    request: Option<NetDesk>,
    outstanding: bool,
    receipt_count:u64,
    pub(super) message:String,
}
impl Crew {
    pub fn start(endpoint: SocketAddr, seed: i32) -> R<Self> {
        Ok(Self {
            client: CrewClient::start(endpoint, Hello::stock(seed))?,
            view: None,
            accepted: 0,
            compared: 0, request:None, outstanding:false, receipt_count:0, message:String::new(),
        })
    }
    /// Apply only confirmed steps; the normal renderer/physics still own the local ship.
    pub fn receive(&mut self, ship: &mut LiveShip) -> R<bool> {
        let Some(mut u) = self.client.update() else {
            return Ok(false);
        };
        if let Link::Closed(why) = &u.link {
            self.view = Some(u.clone());
            return Err(format!("Local ship connection closed: {why}"));
        }
        let mut advanced = false;
        if let Some(a) = u.applied.take() {
            let cmd = a.input;
            if cmd.jump {
                ship.press_jump();
            }
            for i in 0..cmd.ticks {
                let turn = if i == 0 { 0.01 } else { 0. };
                ship.tick_with_sprint(
                    Input {
                        forward: cmd.forward as f32 * 0.01,
                        right: cmd.right as f32 * 0.01,
                        yaw_delta_deg: cmd.yaw_cdeg as f32 * turn,
                        pitch_delta_deg: cmd.pitch_cdeg as f32 * turn,
                    },
                    cmd.sprint,
                )
                .map_err(msg)?;
            }
            let (root, yaw) = ship.player_body_pose();
            let local = root.map(|v| (v * 1000.).round() as i32);
            let v = ship.view();
            let pitch =
                ((v.look[1] - v.eye[1]).clamp(-1., 1.).asin().to_degrees() * 100.).round() as i16;
            self.accepted = self
                .accepted
                .checked_add(u64::from(cmd.ticks))
                .ok_or("local crew tick exhausted")?;
            if local != a.pose.root_mm
                || (yaw.to_degrees() * 100.).round() as i16 != a.pose.yaw_cdeg
                || pitch != a.pose.pitch_cdeg
                || ship.on_ground() != a.pose.grounded
                || ship.jump_in_progress() != a.pose.jumping
                || self.accepted != a.pose.tick
            {
                return Err(format!(
                    "Local crew physics diverged: tick {} root {:?}, host {:?}",
                    self.accepted, local, a.pose
                ));
            }
            self.compared += 1;
            advanced = true;
        }
        if let Some(record)=u.receipt.take(){
            self.outstanding=false;
            self.receipt_count+=1;
            match (record.request,record.code.as_str()) {
                (NetDesk::Open,"opened")=>{
                    if !ship.interact().map_err(msg)?{return Err("host accepted a terminal outside local reach".into())}
                    self.message="CREW STORE  /  type store, buy <item> [count], confirm.\nOrders reserve group credits; delivery is not active in crew mode.".into();
                }
                (NetDesk::Close,"closed")=>{ship.close_terminal();self.message.clear();}
                (NetDesk::Quote{..},"quoted")=>self.message=format!("Quoted: ${}. Type confirm to order.",record.cost.unwrap_or_default()),
                (NetDesk::Confirm,"items_queued")=>self.message="Order confirmed on host. Group credits and queue updated.".into(),
                _=>self.message=format!("Host: {}",record.code),
            }
        }
        self.view = Some(u);
        Ok(advanced)
    }
    pub fn submit(&mut self, inp: Input, sprint: bool, jump: bool) -> R<bool> {
        if let Some(d)=self.request {
            match self.client.try_desk(d){
                Submit::Started=>{self.request=None;self.outstanding=true;}
                Submit::Busy|Submit::NotReady=>{}
                _=>return Err("crew terminal connection unavailable".into()),
            }
            return Ok(false);
        }
        if self.outstanding || self.holding_panel(){return Ok(false);}
        if !inp.yaw_delta_deg.is_finite() || !inp.pitch_delta_deg.is_finite() {
            return Err("Nonfinite local crew look input".into());
        }
        let cmd = CrewInput {
            forward: (inp.forward * 100.).round() as i8,
            right: (inp.right * 100.).round() as i8,
            ticks: 1,
            yaw_cdeg: (inp.yaw_delta_deg * 100.).round().clamp(-18000., 18000.) as i16,
            pitch_cdeg: (inp.pitch_delta_deg * 100.).round().clamp(-9000., 9000.) as i16,
            sprint,
            jump,
        };
        match self.client.try_submit(cmd) {
            Submit::Started => Ok(true),
            Submit::Busy | Submit::NotReady => Ok(false),
            _ => Err("Local ship input unavailable".into()),
        }
    }
    fn holding_panel(&self)->bool{self.remote_snapshot().is_some_and(|(s,id)|s.terminal_holder==Some(id))}
    pub(super) fn post(&mut self,req:NetDesk){
        if self.request.is_none()&&!self.outstanding{self.request=Some(req);}
    }
    pub(super) fn credits(&self)->Option<i32>{Some(self.remote_snapshot()?.0.credits)}
    pub(super) fn open(&mut self){self.post(NetDesk::Open);}
    pub(super) fn page(&self,mut page:smart_terminal::Page)->smart_terminal::Page{
        page.tab=smart_terminal::Tab::Console; page.focus=true; page.ready=false;
        page.queued=self.remote_snapshot().map_or(0,|(s,_)|s.queued_slots.len());
        page.reply=Some(std::sync::Arc::from(self.message.as_str()));page
    }
    pub(super) fn desk_key(&mut self,s:&LiveShip,line:&mut String,k:KeyCode,repeat:bool,typing:Option<&str>){
        match k {
            KeyCode::Escape if !repeat=>self.post(NetDesk::Close),
            KeyCode::Backspace=>{line.pop();}
            KeyCode::Enter|KeyCode::NumpadEnter if !repeat=>{
                if self.outstanding||self.request.is_some(){return;}
                let raw=std::mem::take(line);
                let mut words=raw.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>();
                if words.is_empty(){return}
                let cmd=words.remove(0);
                if matches!(cmd.as_str(),"confirm"|"подтвердить")&&words.is_empty(){self.post(NetDesk::Confirm);return;}
                let stock=s.smart_items();
                if matches!(cmd.as_str(),"store"|"магазин"){
                    self.message=stock.iter().filter(|x|x.price>=0).map(|x|format!("{}  ${}",x.name,x.price)).collect::<Vec<_>>().join("\n");return;
                }
                if !matches!(cmd.as_str(),"buy"|"купить"){self.message="store | buy <name> [1..12] | confirm | Esc".into();return}
                let n=words.last().and_then(|v|v.parse::<u8>().ok()).map(|n|{words.pop();n}).unwrap_or(1);
                let name=words.join(" ");
                if let Some(x)=stock.iter().find(|x|x.name.eq_ignore_ascii_case(&name)){
                    self.post(NetDesk::Quote{slot:x.id,count:n});
                }else{self.message="Unknown stock name. Type store for item names.".into();}
            }
            KeyCode::Space=>{if line.len()<120{line.push(' ');}}
            _=>{for c in typing.unwrap_or("").chars().filter(|c|!c.is_control()){if line.len()+c.len_utf8()<=120{line.push(c)}}}
        }
    }
    pub fn remote_snapshot(&self)->Option<(&lre_original_replication::lobby::Snapshot,u64)>{let v=self.view.as_ref()?; Some((v.snapshot.as_deref()?,v.peer?))}
    pub fn notice(&self) -> String {
        let Some(v) = self.view.as_ref() else {
            return "LOCAL CREW / connecting".into();
        };
        let Some((s, id)) = v.snapshot.as_ref().zip(v.peer) else {
            return "LOCAL CREW / connecting".into();
        };
        let remote = s.crew.iter().filter(|entry| *entry.0 != id).count();
        format!(
            "CREW {}  |  ${}  |  {} ordered  |  {} remote",
            s.members.len(), s.credits, s.queued_slots.len(), remote
        )
    }
    pub fn evidence(&self) -> Value {
        let u = self.view.as_ref();
        json!({"accepted_ticks":self.accepted,"compared":self.compared,"peer":u.and_then(|v|v.peer),
            "terminal_receipts":self.receipt_count,"terminal_message":self.message,"snapshot":u.and_then(|v|v.snapshot.as_deref()),"notice":self.notice()})
    }
}

impl App {
    /// Freeze one received peer pose. A/B/A changes only the remote draw switch, never
    /// scene time, lights, HUD, actor placement, player eye or network state. QA points
    /// the real camera at the peer; no unoccluded overlay or stand-in geometry.
    fn crew_body_ab(&mut self) -> R<Value> {
        let cref = self.crew.as_ref().ok_or("crew absent")?;
        let (snapshot, local) = cref.remote_snapshot().ok_or("missing replicated snapshot")?;
        let (id, pose) = snapshot.crew.iter().find(|(id,_)| **id!=local && snapshot.members.contains(*id))
            .ok_or("no committed remote player")?;
        let (id,pose) = (*id,*pose);
        self.gpu.as_mut().unwrap().sync_remote_crew(Some((snapshot,local)))?;
        let view=self.ship.as_ref().unwrap().view();
        let eye=view.eye;
        let root=pose.root_mm.map(|v| v as f32 / 1000.);
        let look=[root[0],root[1]+1.25,root[2]];
        let ui=self.ui();
        let g=self.gpu.as_mut().unwrap();
        let mut phases=Vec::new();
        let mut samples=Vec::new();
        let capture = if std::env::var("LRE_QA_CREW_FRAME").as_deref()==Ok("1"){
            let dir=self.opt.root.join("target").join(format!("qa-native-crew-{}",std::process::id()));
            fs::create_dir_all(&dir).map_err(msg)?;Some(dir.join("remote-player.png"))
        } else {None};
        for (index,hidden) in [false,true,false].into_iter().enumerate() {
            if index==2 {g.save_next_png=capture.clone();}
            g.hide_remote_crew_for_qa(hidden);
            let mut available=false;
            for _ in 0..5 {
                if g.draw(eye,look,view.fov,self.near,self.far,&ui,true)? {available=true;break}
            }
            if !available{return Err("no native crew A/B/A presentation".into())}
            samples.push(g.readback_samples.clone());
            phases.push(g.remote_crew_report());
        }
        if samples[0].is_empty() || samples[0].len()!=samples[1].len() ||
            samples[0]!=samples[2] {return Err("same-snapshot crew A/B/A was not stable".into())}
        let diff=samples[0].iter().zip(&samples[1]).filter(|(a,b)|a!=b).count();
        let draws=|i:usize|phases[i]["draws"].as_u64().unwrap_or(0);
        if draws(0)!=1 || draws(1)!=0 || draws(2)!=1 || diff<32 ||
            phases[0]["actor_ids"]!=json!([id]) || phases[0]["local_peer"]!=json!(local) {
            return Err(format!("no visible remote-only body: changed={diff}, GPU={}",phases[0]))
        }
        Ok(json!({"local_peer":local,"remote_peer":id,"replicated_tick":pose.tick,"root_unity":root,
            "eye_from_native_player":eye,"qa_look_at_peer":look,"human_input":false,"sample_count":samples[0].len(),
            "changed_samples":diff,"exact_restore":true,"draw_sequence":[draws(0),draws(1),draws(2)],"body":phases[0]}))
    }
    fn crew_order_test(&mut self,deadline:Instant)->R<Value>{
        let r:Value=serde_json::from_slice(&fs::read(self.opt.root.join("ship-walk/private-output/walk-report.json")).map_err(msg)?).map_err(msg)?;
        let pt=&r["frames"].as_array().and_then(|a|a.last()).ok_or("missing source terminal aim")?["look"];
        let aim:[f32;3]=serde_json::from_value(pt.clone()).map_err(msg)?;
        let pump=|a:&mut Self|->R<()>{if Instant::now()>deadline{return Err(format!("crew order timeout, input={:?}, panel={}, ray={}, net={}",a.input,a.ship.as_ref().unwrap().view().terminal_open,a.ship.as_ref().unwrap().view().can_use_terminal,a.crew.as_ref().unwrap().evidence()))}a.step()?;std::thread::sleep(Duration::from_millis(6));Ok(())};
        let before=self.crew.as_ref().unwrap().evidence();
        let initial=self.crew.as_ref().unwrap().accepted;
        self.press(KeyCode::KeyW,true,false,None)?;
        while !self.ship.as_ref().unwrap().view().can_use_terminal {
            if self.crew.as_ref().unwrap().accepted>initial+260{return Err("native pilot could not reach terminal".into())}
            self.qa_aim(aim);pump(self)?;
        }
        self.press(KeyCode::KeyW,false,false,None)?;
        // A ray in the last presented pose may no longer be valid after an already
        // submitted movement/look tick. Stop, let those acknowledged inputs settle,
        // then aim once per acknowledged impulse as a stationary operator would.
        self.motion=[0.;2];
        for _ in 0..4 {
            let at=self.crew.as_ref().unwrap().accepted;
            while self.crew.as_ref().unwrap().accepted<at+4 {pump(self)?;}
            self.qa_aim(aim);
            let at=self.crew.as_ref().unwrap().accepted;
            while self.crew.as_ref().unwrap().accepted<at+3 {pump(self)?;}
        }
        if !self.ship.as_ref().unwrap().view().can_use_terminal{return Err(format!("no settled panel ray, net={}",self.crew.as_ref().unwrap().evidence()));}
        let open_seq=self.crew.as_ref().unwrap().receipt_count;
        self.press(KeyCode::KeyE,true,false,None)?;
        self.press(KeyCode::KeyE,false,false,None)?;
        while !self.ship.as_ref().unwrap().view().terminal_open {
            pump(self)?;
            if self.crew.as_ref().unwrap().receipt_count>open_seq && !self.ship.as_ref().unwrap().view().terminal_open {
                return Err(format!("host refused settled panel interaction: {}",self.crew.as_ref().unwrap().evidence()));
            }
        }
        self.qa("host-accepted-physical-crew-terminal")?;
        let keyline=|a:&mut Self,line:&str|->R<()>{
            a.press(KeyCode::KeyB,true,false,Some(line))?;
            a.press(KeyCode::KeyB,false,false,None)?;
            a.press(KeyCode::Enter,true,false,None)?;
            a.press(KeyCode::Enter,false,false,None)?;
            Ok(())
        };
        let count=self.crew.as_ref().unwrap().receipt_count;
        keyline(self,"buy flashlight 2")?;
        while self.crew.as_ref().unwrap().receipt_count==count{pump(self)?;}
        let quote=self.crew.as_ref().unwrap().evidence();
        if !quote["terminal_message"].as_str().is_some_and(|s|s.contains("$30")){return Err(format!("invalid stock quote {quote}"))}
        keyline(self,"confirm")?;
        while self.crew.as_ref().unwrap().receipt_count==count+1{pump(self)?;}
        let paid=self.crew.as_ref().unwrap().evidence();
        let data=self.ui();
        if data.credits!=30 || data.desk.as_ref().map(|p|p.queued)!=Some(2) ||
            paid["snapshot"]["queued_slots"].as_array().is_none_or(|a|a.len()!=2){
            return Err(format!("incorrect native team balance or order queue {paid}"));
        }
        self.qa("host-confirmed-team-order")?;
        self.press(KeyCode::Escape,true,false,None)?;self.press(KeyCode::Escape,false,false,None)?;
        while self.ship.as_ref().unwrap().view().terminal_open {pump(self)?;}
        let tick=self.crew.as_ref().unwrap().accepted;
        while self.crew.as_ref().unwrap().accepted<tick+5 {pump(self)?;}
        Ok(json!({"before":before,"quoted":quote,"committed":paid,"native_credits":data.credits,"native_queue":2,"lease_released":true,"movement_resumed":true}))
    }
    /// Hidden native window, production input handlers and normal swapchain, but no OS key injection.
    pub(super) fn crew_smoke(&mut self) -> R<()> {
        let deadline = Instant::now() + Duration::from_secs(35);
        let pump = |app: &mut Self| -> R<()> {
            if Instant::now() > deadline {
                return Err("native crew timeout".into());
            }
            app.step()?;
            std::thread::sleep(Duration::from_millis(5));
            Ok(())
        };
        let ticks = |app: &Self| app.crew.as_ref().unwrap().accepted;
        let evidence = |app: &Self| app.crew.as_ref().unwrap().evidence();
        let remote_tick = |v: &Value| {
            v["snapshot"]["crew"]
                .as_object()
                .and_then(|c| {
                    c.iter()
                        .filter(|(p, _)| p.parse::<u64>().ok() != v["peer"].as_u64())
                        .filter_map(|(_, r)| r["tick"].as_u64())
                        .max()
                })
                .unwrap_or(0)
        };
        loop {
            pump(self)?;
            if ticks(self) >= 6 && remote_tick(&evidence(self)) > 0 {
                break;
            }
        }
        self.qa("network-initial")?;
        let start = evidence(self);
        let a = self.ship.as_ref().unwrap().player_body_pose().0;
        let visible_body=if self.opt.crew_body_probe {Some(self.crew_body_ab()?)}else{None};
        let cctv_proof=if self.opt.crew_body_probe && self.opt.use_crt{Some(self.gpu.as_mut().unwrap().qa_crew_cctv()?)}else{None};
        let walk_end = ticks(self) + 24;
        self.press(KeyCode::KeyW, true, false, None)?;
        while ticks(self) < walk_end {
            pump(self)?;
        }
        self.press(KeyCode::KeyW, false, false, None)?;
        self.qa("network-walk")?;
        let walk = evidence(self);
        let b = self.ship.as_ref().unwrap().player_body_pose().0;
        if (Vec3::from_array(a) - Vec3::from_array(b)).length() < 0.05 {
            return Err("W did not move confirmed avatar".into());
        }
        let mut air = None;
        let jump_end = ticks(self) + 45;
        self.press(KeyCode::Space, true, false, None)?;
        self.press(KeyCode::Space, false, false, None)?;
        while ticks(self) < jump_end {
            pump(self)?;
            if air.is_none() && !self.ship.as_ref().unwrap().on_ground() {
                air = Some(evidence(self));
                self.qa("network-air")?;
            }
        }
        let air = air.ok_or("real Space input never left floor")?;
        let end = evidence(self);
        if !self.ship.as_ref().unwrap().on_ground() {
            return Err("jump did not settle".into());
        }
        if remote_tick(&end) <= remote_tick(&start) {
            return Err("no newly received remote pose during native play".into());
        }
        self.qa("network-land")?;
        let net_order=if std::env::var("LRE_QA_CREW_ORDER").as_deref()==Ok("1"){Some(self.crew_order_test(Instant::now()+Duration::from_secs(30))?)}else{None};
        let report = json!({"shared_terminal_order":net_order,"status":"pass","window_visible":false,"native_swapchain":true,"ordinary_input_handlers":["W","Space"],"os_human_input":false,
            "graphics_evidence":self.audit,"initial":start,"walk":walk,"air":air,"land":end,
            "local_ship_motion_matches_host":true,"remote_pose_ingested":true,"remote_body_rendered":visible_body.is_some(),"remote_body_aba":visible_body,"native_cctv_aba":cctv_proof,"shared_world":false,"steam":false});
        let dir = self
            .opt
            .root
            .join("target")
            .join(format!("qa-native-crew-{}", std::process::id()));
        fs::create_dir_all(&dir).map_err(msg)?;
        let file = dir.join("native-crew.json");
        fs::write(&file, serde_json::to_vec_pretty(&report).map_err(msg)?).map_err(msg)?;
        println!("NATIVE_CREW {}", report);
        Ok(())
    }
}
