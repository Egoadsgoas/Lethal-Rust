use super::*;
use lre_original_menu::native::{Action, Page, Profile};
impl App {
    fn verify_campaign_menu(&mut self,el:&ActiveEventLoop)->R<()>{
        if !self.opt.mission||!self.opt.use_return{return Err("campaign probe needs --mission and --source-return".into());}
        let expect=std::env::var("LRE_QA_CAMPAIGN_SELECTION").map_err(msg)?;
        let cargo_mode=expect=="cargo";let resume=expect=="continue"||cargo_mode;if !resume && expect!="new"{return Err("select explicit campaign QA mode".into());}
        let file_path=self.opt.root.join("native-campaign-slots/lre-progress-v1-orbit-campaign-1.json");
        let before=if file_path.exists(){Some(fs::read(&file_path).map_err(msg)?)}else{None};
        if before.is_some()!=resume{return Err("candidate QA slot mismatch".into());}
        let choose=|a:&mut Self,id:Action|->R<()>{
            let bounds=a.front.as_ref().unwrap().view.rows.iter().find(|r|r.id==id).ok_or("missing actual selectable campaign row")?.r;
            let surface=a.win.as_ref().unwrap().inner_size();
            a.cursor=((bounds[0]+bounds[2]) as f64*surface.width as f64/20000.,(bounds[1]+bounds[3]) as f64*surface.height as f64/20000.);
            a.menu_click(el,1)
        };
        choose(self,Action::Play)?;
        if self.front.as_ref().unwrap().view.page!=Page::Campaign || !self.menu_open{return Err("Play failed to show native slots".into());}
        self.qa("campaign-slot-select")?;
        choose(self,Action::CampaignChoice{slot:1,resume})?;
        if self.menu_open || !self.front.as_ref().unwrap().view.in_game{return Err("selection never entered the ship".into());}
        let s=self.ship.as_ref().unwrap();let state=s.mission_state().ok_or("no mission restored")?;
        let cargo_world=if cargo_mode {
            let slot:Value=serde_json::from_slice(before.as_deref().ok_or("missing saved cargo probe input")?).map_err(msg)?;
            let keys=&slot["keys"];
            if state["credits"]!=keys["GroupCredits"]||state["quotaFulfilled"]!=keys["QuotaFulfilled"]||state["profitQuota"]!=keys["ProfitQuota"]||
               state["destination"]["level_asset_ref"]!=slot["route_asset"]||state["crewLanded"]!=false{return Err("ordinary cargo orbit restore accounts mismatch".into())}
            Some(self.verify_campaign_world_items(&slot)?)
        }else{None};
        if resume && !cargo_mode {
            if state["credits"]!=102 || state["quotaFulfilled"]!=42 || state["profitQuota"]!=130 || state["daysRemaining"]!=2 ||
                state["destination"]["level_asset_ref"]!="sharedassets3.assets:34522" || state["crewLanded"]!=false {
                return Err(format!("paid campaign restore mismatch: {state}"));
            }
        }else if !resume && (state["credits"]!=60 || state["quotaFulfilled"]!=0 || state["profitQuota"]!=130 ||
            state["crewLanded"]!=false || state["daysRemaining"]!=3) {
            return Err(format!("new campaign mismatch: {state}"));
        }
        let after=if file_path.exists(){Some(fs::read(&file_path).map_err(msg)?)}else{None};
        if before!=after{return Err("slot changed merely by entering the ship".into());}
        self.qa("campaign-selected-native-ship")?;
        let report=json!({"status":"pass","selection":expect,"actual_native_menu_clicks":["Play","Campaign 1"],"file_unchanged":true,"mission":state,"cargo_world":cargo_world,"graphics":self.audit,"audio_device":self.media.report()["device"]});
        fs::write(self.opt.root.join("renderer/private-output/campaign-menu-qa.json"),serde_json::to_vec_pretty(&report).map_err(msg)?).map_err(msg)?;
        Ok(())
    }
    pub(crate) fn menu_smoke(&mut self, el: &ActiveEventLoop) -> R<()> {
        if self.campaign_qa(){return self.verify_campaign_menu(el);}
        let path = self.settings_path();
        if path.exists() {
            return Err("Expected new private menu QA slot".into());
        }
        let frame = |a: &mut App| -> R<Vec<[u8; 3]>> {
            for _ in 0..10 {
                if a.render(true)? {
                    return Ok(a.gpu.as_ref().unwrap().readback_samples.clone());
                }
            }
            Err("Missing native frame".into())
        };
        if std::env::var("LRE_QA_MENU_FRAME").as_deref() == Ok("1") {
            self.gpu.as_mut().unwrap().save_next_png = Some(
                self.opt
                    .root
                    .join("renderer/private-output/Lethal-Rust-source-menu.png"),
            );
        }
        let home = frame(self)?;
        let qa_music=std::env::var_os("LRE_QA_MENU_AUDIO").is_some();
        if qa_music{
            self.media.qa_menu_audio_frames(1008)?;
            let proof=self.media.report()["main_menu_music"].clone();
            if proof["starts"]!=1 || proof["loop_wraps"].as_u64().unwrap_or(0)<1 || proof["nonzero_samples"].as_u64().unwrap_or(0)==0 || proof["clipped_samples"]!=0{
                return Err(format!("no verified source menu audio loop: {proof}"))
            }
        }
        let w = self.win.as_ref().unwrap().inner_size();
        let b = self.front.as_ref().unwrap().view.rows[1].r;
        self.cursor = (
            (b[0] + b[2]) as f64 / 20000. * w.width as f64,
            (b[1] + b[3]) as f64 / 20000. * w.height as f64,
        );
        self.menu_click(el, 1)?;
        if self.front.as_ref().unwrap().view.page != Page::Settings {
            return Err("Original source Settings button not reachable".into());
        }
        let settings = frame(self)?;
        if qa_music{self.media.qa_menu_audio_frames(8)?;}
        let menu_delta = home.iter().zip(&settings).filter(|(a, b)| a != b).count();
        if menu_delta < 100 {
            return Err("Settings screen did not change framebuffer".into());
        }
        let before = self.gpu.as_ref().unwrap().menu_capture();
        let choose = |a: &mut App, el: &ActiveEventLoop, id: Action, k: KeyCode| -> R<()> {
            use Action::*;
            let click = |a: &mut App, el: &ActiveEventLoop, id: Action, k: KeyCode| -> R<()> {
                let m = a.front.as_ref().ok_or("missing native menu")?;
                let r = m
                    .view
                    .rows
                    .iter()
                    .find(|r| r.id == id)
                    .ok_or("missing mouse row")?
                    .r;
                let sz = a.win.as_ref().unwrap().inner_size();
                let t = match id {
                    Volume | Mouse | Fov | Size | Preset | Fps | Exposure | Contrast | Gamma
                    | Scale | ViewRange => {
                        if k == KeyCode::ArrowLeft {
                            0.06
                        } else {
                            0.94
                        }
                    }
                    _ => 0.5,
                };
                let x = r[0] as f64 + (r[2] - r[0]) as f64 * t;
                a.cursor = (
                    x as f64 * sz.width as f64 / 10000.,
                    (r[1] + r[3]) as f64 * sz.height as f64 / 20000.,
                );
                a.menu_click(el, 1)?;
                a.front.as_mut().unwrap().end_drag();
                Ok(())
            };
            let tab = match id {
                Volume => Some(AudioTab),
                Mouse | Invert => Some(ControlsTab),
                Size | AA | Mode | Fov | Window => Some(GraphicsTab),
                _ => None,
            };
            if let Some(t) = tab {
                if !a
                    .front
                    .as_ref()
                    .unwrap()
                    .view
                    .rows
                    .iter()
                    .any(|r| r.id == id)
                {
                    click(a, el, t, KeyCode::Enter)?;
                }
            }
            click(a, el, id, k)
        };
        let pause_settings = |a: &mut App, el: &ActiveEventLoop| -> R<()> {
            a.menu_key(el, KeyCode::Escape)?;
            choose(a, el, Action::Settings, KeyCode::Enter)
        };
        let back_play = |a: &mut App, el: &ActiveEventLoop| -> R<()> {
            choose(a, el, Action::Back, KeyCode::Enter)?;
            choose(a, el, Action::Play, KeyCode::Enter)?;
            if a.menu_open || !a.locked {
                return Err("Mouse Play did not enter same world".into());
            }
            Ok(())
        };
        // Actual settings click/drag/apply, persistence and native swapchain proof.
        if std::env::var("LRE_QA_VISOR_SETTINGS").as_deref()==Ok("1") {
            let opacity_slider = |a: &mut App, el: &ActiveEventLoop, percent:u8| -> R<()> {
                let row=a.front.as_ref().ok_or("missing native menu")?.view.rows.iter()
                    .find(|r|r.id==Action::VisorOpacity).ok_or("missing visor Settings row")?.r;
                let size=a.win.as_ref().unwrap().inner_size();
                let t=0.145+0.70*f64::from(percent)/100.;
                let x=f64::from(row[0])+f64::from(row[2]-row[0])*t;
                a.cursor=(x*size.width as f64/10000.,f64::from(row[1]+row[3])*size.height as f64/20000.);
                a.menu_click(el,1)?;
                a.front.as_mut().unwrap().end_drag();
                if a.front.as_ref().unwrap().draft.visor_opacity!=percent {
                    return Err("visor slider did not accept the requested physical pointer position".into());
                }
                Ok(())
            };
            back_play(self,el)?;
            self.step()?;
            let original=frame(self)?;
            let original_hud=self.gpu.as_ref().unwrap().hud.as_ref().ok_or("missing HUD")?.draws;
            let mut frames=Vec::new();let mut receipts=Vec::new();let mut hidden_equal=false;
            for percent in [0u8,25,50,75,100] {
                pause_settings(self,el)?;
                opacity_slider(self,el,percent)?;
                // Optional, deliberate local screenshot from the actual settings and game window.
                if percent==50 && std::env::var("LRE_QA_VISOR_FRAME").as_deref()==Ok("1"){
                    let f=self.opt.root.join("renderer/private-output/Visor-Settings-50.png");
                    if f.exists(){return Err("existing screenshot".into())}
                    self.gpu.as_mut().unwrap().save_next_png=Some(f);
                    let _=frame(self)?;
                }
                choose(self,el,Action::Apply,KeyCode::Enter)?;
                back_play(self,el)?;
                if percent==50 && std::env::var("LRE_QA_VISOR_FRAME").as_deref()==Ok("1"){
                    let f=self.opt.root.join("renderer/private-output/Visor-Game-50.png");
                    if f.exists(){return Err("existing screenshot".into())}
                    self.gpu.as_mut().unwrap().save_next_png=Some(f);
                }
                let px=frame(self)?;
                let g=self.gpu.as_ref().unwrap();
                let draws=g.visor.as_ref().ok_or("missing source visor")?.draws;
                let hud_draws=g.hud.as_ref().ok_or("missing HUD")?.draws;
                let stored=Profile::load(&path,Profile::initial([960,540]))?;
                if stored.visor_opacity!=percent || g.visor.as_ref().unwrap().opacity()!=percent || hud_draws!=original_hud {
                    return Err("visor opacity persistence or independent HUD state mismatch".into());
                }
                receipts.push(json!({"opacity":percent,"native_draws":draws,"hud_draws":hud_draws,"saved":stored.visor_opacity}));
                if percent==0 {
                    self.gpu.as_mut().unwrap().visor.as_mut().unwrap().visible=false;
                    hidden_equal=px==frame(self)?;
                    self.gpu.as_mut().unwrap().visor.as_mut().unwrap().visible=true;
                    if draws!=0{return Err("hidden visor submitted geometry".into())}
                }
                frames.push(px);
            }
            let off=&frames[0];
            let delta=|v:&Vec<[u8;3]>|->u64{off.iter().zip(v).map(|(a,b)|a.iter().zip(b).map(|(u,w)|u64::from(u.abs_diff(*w))).sum::<u64>()).sum()};
            let changed:Vec<_>=frames.iter().map(|f|off.iter().zip(f).filter(|(a,b)|a!=b).count()).collect();
            let magnitude:Vec<_>=frames.iter().map(delta).collect();
            let restored=original==frames[4];
            let pass=hidden_equal && restored && original_hud>0 && magnitude.windows(2).all(|w|w[1]>w[0])
                && changed[1]>0 && changed[4]>0;
            let receipt=json!({"status":if pass{"pass"}else{"fail"},"stages":receipts,"native_readback_samples":off.len(),
                "delta_samples":changed,"absolute_channel_delta":magnitude,"zero_matches_original_hidden":hidden_equal,
                "hundred_matches_initial_exact":restored,"independent_hud":original_hud>0,"private_profile_only":true,
                "audio_device":self.media.report()["device"],"scope":"Actual menu pointer slider, Apply and persisted profile read; same-pose native client readback, not HDRP parity."});
            fs::write(self.opt.root.join("renderer/private-output/native-visor-settings-qa.json"),serde_json::to_vec_pretty(&receipt).map_err(msg)?).map_err(msg)?;
            if !pass{return Err(format!("visor Settings readback failure: {receipt}"))}
            return Ok(());
        }

        // Standalone release-client witness. Private QA slot only; no frame/file from a user profile.
        if std::env::var("LRE_QA_WORLD_SETTINGS").as_deref()==Ok("1") {
            let observed=|a:&mut App|->R<Vec<Vec<[u8;3]>>>{
                let ui=a.ui();let mut frames=Vec::new();let g=a.gpu.as_mut().unwrap();
                for (p,t) in [([5.5,2.1,-13.95],[0.2,0.9,-14.5]),([-2.8,2.3,-13.25],[3.3,1.05,-15.1]),([2.9,1.5,-12.5],[1.,0.38,-15.6])] {
                    let mut presented=false;
                    for _ in 0..6 {if g.draw(p,t,67.,0.05,400.,&ui,true)?{presented=true;break;}}
                    if !presented || g.readback_samples.is_empty() {return Err("missing presented world settings witness".into())}
                    frames.push(g.readback_samples.clone());
                }
                Ok(frames)
            };
            back_play(self,el)?;
            let on=observed(self)?;
            let initial=self.gpu.as_ref().unwrap().menu_capture();
            pause_settings(self,el)?;choose(self,el,Action::ShipShadows,KeyCode::Enter)?;
            choose(self,el,Action::Apply,KeyCode::Enter)?;back_play(self,el)?;
            let off=observed(self)?; let disabled=self.gpu.as_ref().unwrap().menu_capture();
            let stored_disabled=Profile::load(&path,Profile::initial([320,240]))?;
            pause_settings(self,el)?;choose(self,el,Action::ShipShadows,KeyCode::Enter)?;
            choose(self,el,Action::Apply,KeyCode::Enter)?;back_play(self,el)?;
            let again=observed(self)?;let restored=self.gpu.as_ref().unwrap().menu_capture();
            pause_settings(self,el)?;choose(self,el,Action::ViewRange,KeyCode::ArrowRight)?;
            choose(self,el,Action::Apply,KeyCode::Enter)?;back_play(self,el)?;
            let _=observed(self)?;let limited=self.gpu.as_ref().unwrap().menu_capture();
            let saved=Profile::load(&path,Profile::initial([320,240]))?;
            let delta:Vec<_>=on.iter().zip(&off).map(|(a,b)|a.iter().zip(b).filter(|(v,w)|v!=w).count()).collect();
            let match_restore=on==again;
            let pass=match_restore && delta.iter().any(|&n|n>40) && !stored_disabled.ship_shadows
                && initial["ship_shadow_enabled"]==true && disabled["ship_shadow_enabled"]==false
                && initial["ship_shadow_passes"]==disabled["ship_shadow_passes"]
                && restored["ship_shadow_enabled"]==true
                && restored["ship_shadow_passes"].as_u64()>disabled["ship_shadow_passes"].as_u64()
                && initial["last_camera_far_m"].as_f64()==Some(400.) && limited["last_camera_far_m"].as_f64()==Some(80.)
                && saved.view_range==80 && saved.ship_shadows;
            let receipt=json!({"passed":pass,"renderer":self.gpu.as_ref().unwrap().info,"initial":initial,
                "disabled":disabled,"restored":restored,"range80":limited,"per_pose_changed_samples":delta,
                "on_off_on_exact_restore":match_restore,"test_slot_only":true,"audio_device":self.media.report()["device"]});
            println!("WORLD_SETTINGS_RECEIPT={receipt}");
            return if pass{Ok(())}else{Err("world settings framebuffer/restore/persistence mismatch".into())}
        }
        // Exercise timeout and keyboard cancellation before writing any new profile.
        choose(self, el, Action::Size, KeyCode::ArrowRight)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        let _ = frame(self)?;
        if path.exists() || self.front.as_ref().unwrap().view.confirm_seconds.is_none() {
            return Err("Display change persisted before acceptance".into());
        }
        self.tick_preview(Instant::now() + Duration::from_secs(16))?;
        if path.exists()
            || self.gpu.as_ref().unwrap().menu_capture()["surface"] != before["surface"]
        {
            return Err("Timeout failed to restore original window".into());
        }
        choose(self, el, Action::Size, KeyCode::ArrowRight)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        self.menu_key(el, KeyCode::Escape)?;
        if path.exists()
            || self.gpu.as_ref().unwrap().menu_capture()["surface"] != before["surface"]
        {
            return Err("Escape failed to restore original window".into());
        }
        choose(self, el, Action::Size, KeyCode::ArrowRight)?;
        choose(self, el, Action::Fov, KeyCode::ArrowRight)?;
        choose(self, el, Action::Volume, KeyCode::ArrowLeft)?;
        choose(self, el, Action::Mouse, KeyCode::ArrowRight)?;
        choose(self, el, Action::Invert, KeyCode::Enter)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        choose(self, el, Action::Keep, KeyCode::Enter)?;
        let saved = Profile::load(&path, Profile::initial([322, 241]))?;
        if saved != self.front.as_ref().unwrap().profile
            || saved.fov_offset != 5
            || saved.volume != 95
            || self.media.master_gain != 0.95
            || saved.look(20., 40.)[1] <= 0.
        {
            return Err("Applied controls/persisted settings do not match".into());
        }
        back_play(self, el)?;
        // Capture the actual Settings page through the same escaped-world mouse navigation, at native selected 1280x720.
        pause_settings(self, el)?;
        if std::env::var("LRE_QA_SETTINGS_FRAME").as_deref() == Ok("1") {
            self.gpu.as_mut().unwrap().save_next_png = Some(
                self.opt
                    .root
                    .join("renderer/private-output/Lethal-Rust-settings-20261228.png"),
            );
        }
        let settings_native_1280 = frame(self)?;
        choose(self, el, Action::Bindings, KeyCode::Enter)?;
        if std::env::var("LRE_QA_SETTINGS_FRAME").as_deref() == Ok("1") {
            self.gpu.as_mut().unwrap().save_next_png = Some(
                self.opt
                    .root
                    .join("renderer/private-output/Lethal-Rust-controls-20261228.png"),
            );
        }
        let key_page = frame(self)?;
        if key_page == settings_native_1280 {
            return Err("Bindings page unchanged".into());
        }
        choose(self, el, Action::Bind(0), KeyCode::Enter)?;
        self.menu_key(el, KeyCode::KeyJ)?;
        choose(self, el, Action::DoneKeys, KeyCode::Enter)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        back_play(self, el)?;
        self.press(KeyCode::KeyJ, true, false, Some("j"))?;
        if self.input_key(KeyCode::KeyJ,true)!=Some(KeyCode::KeyJ)
            || self.input_key(KeyCode::KeyW,true)!=Some(KeyCode::KeyW) {
            return Err("Terminal shortcut intercepted by gameplay bindings".into());
        }
        if !self.keys.contains(&KeyCode::KeyW)
            || self.gameplay_key(KeyCode::KeyW).is_some()
            || Profile::load(&path, Profile::initial([320, 240]))?.keys[0]
                != physical_index(KeyCode::KeyJ).unwrap()
        {
            return Err("Rebound forward key did not reach game or disk".into());
        }
        self.press(KeyCode::KeyJ, false, false, None)?;
        if !self.keys.is_empty() {
            return Err("Stuck key after rebinding".into());
        }
        pause_settings(self, el)?;
        choose(self, el, Action::Bindings, KeyCode::Enter)?;
        choose(self, el, Action::ResetKeys, KeyCode::Enter)?;
        self.menu_key(el, KeyCode::Escape)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        if self.gameplay_key(KeyCode::KeyW) != Some(KeyCode::KeyW)
            || Profile::load(&path, Profile::initial([320, 240]))? != saved
        {
            return Err("Reset did not restore persisted controls".into());
        }
        let mut tab_delta = vec![];
        for tab in [Action::AudioTab, Action::ControlsTab] {
            choose(self, el, tab, KeyCode::Enter)?;
            let f = frame(self)?;
            let d = f
                .iter()
                .zip(&settings_native_1280)
                .filter(|(a, b)| a != b)
                .count();
            if d < 500 {
                return Err("Settings tabs do not draw distinct controls".into());
            }
            tab_delta.push(d);
        }
        choose(self, el, Action::GraphicsTab, KeyCode::Enter)?;
        for _ in 0..2 {
            choose(self, el, Action::Size, KeyCode::ArrowRight)?;
        }
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        choose(self, el, Action::Keep, KeyCode::Enter)?;
        let _ = frame(self)?;
        let large = self.gpu.as_ref().unwrap().menu_capture()["surface"].clone();
        if large != json!([1920, 1080]) {
            return Err(format!("Settings 1080p surface mismatch: {large}"));
        }
        for _ in 0..2 {
            choose(self, el, Action::Size, KeyCode::ArrowLeft)?;
        }
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        choose(self, el, Action::Keep, KeyCode::Enter)?;
        back_play(self, el)?;
        let aa = frame(self)?;
        let new = self.gpu.as_ref().unwrap().menu_capture();
        if new["native"]["actual_hdr_size"] != json!(saved.window)
            || new["surface"] != json!(saved.window)
            || new["source_target"] != Value::Null
            || new["source_point_presents"] != before["source_point_presents"]
            || new["sponge_steps"] != before["sponge_steps"]
        {
            return Err(format!(
                "Clear was not rendered at the selected resolution: {new}"
            ));
        }
        pause_settings(self, el)?;
        choose(self, el, Action::AA, KeyCode::ArrowRight)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        back_play(self, el)?;
        let noaa = frame(self)?;
        {
            let g = self.gpu.as_mut().unwrap();
            g.clean
                .as_mut()
                .unwrap()
                .qa_stock_reference(&g.d, Some(&g.sponge.as_ref().unwrap().resolve));
        }
        let stock_tone = frame(self)?;
        let tone_delta = stock_tone.iter().zip(&noaa).filter(|(a, b)| a != b).count();
        if tone_delta != 0 {
            return Err(format!(
                "Original vs native tone mismatches at same real full-res HDR input: {tone_delta}"
            ));
        }
        {
            let g = self.gpu.as_mut().unwrap();
            g.clean.as_mut().unwrap().qa_stock_reference(&g.d, None);
        }
        let aa_delta = aa.iter().zip(&noaa).filter(|(a, b)| a != b).count();
        if aa_delta < 5 {
            return Err("Native edge filter did not affect real image".into());
        }
        pause_settings(self, el)?;
        choose(self, el, Action::AA, KeyCode::ArrowRight)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        back_play(self, el)?;
        let aa_again = frame(self)?;
        let repeat_delta = aa.iter().zip(&aa_again).filter(|(a, b)| a != b).count();
        if repeat_delta != 0 {
            return Err(format!(
                "Unstable same-AA baseline: {repeat_delta} versus {aa_delta}"
            ));
        }
        // In the same window change the world target; keep the menu, HUD and swapchain native.
        let mut samples = Vec::new();
        for (action, expected) in [
            (Action::Preset, [640, 360]),
            (Action::Preset, [768, 432]),
            (Action::Preset, [960, 540]),
            (Action::Preset, [1088, 612]),
            (Action::Preset, [1280, 720]),
            (Action::Preset, [1920, 1080]),
            (Action::Preset, [860, 520]),
            (Action::Preset, [1600, 900]),
            (Action::Scale, [1536, 864]),
            (Action::Gamma, [1536, 864]),
            (Action::Contrast, [1536, 864]),
            (Action::Exposure, [1536, 864]),
        ] {
            pause_settings(self, el)?;
            if action == Action::Scale {
                let m = self.front.as_mut().unwrap();
                m.view.focus = m.view.rows.iter().position(|r| r.id == action).unwrap();
                self.menu_key(el, KeyCode::ArrowLeft)?;
            } else {
                choose(self, el, action, KeyCode::ArrowRight)?;
            }
            if samples.is_empty() {
                choose(self, el, Action::Vsync, KeyCode::Enter)?;
                choose(self, el, Action::Fps, KeyCode::Enter)?;
            }
            choose(self, el, Action::Apply, KeyCode::Enter)?;
            back_play(self, el)?;
            let pixels = frame(self)?;
            let capture = self.gpu.as_ref().unwrap().menu_capture();
            let current = Profile::load(&path, Profile::initial([320, 240]))?;
            let size = if expected == [860, 520] {
                &capture["source_target"]
            } else {
                &capture["native"]["actual_hdr_size"]
            };
            if capture["surface"] != json!([1280, 720])
                || *size != json!(expected)
                || capture["present_mode"] != "AutoNoVsync"
                || current.fps_limit != 75
                || current.vsync
                || current != self.front.as_ref().unwrap().profile
            {
                return Err(format!("Unexpected preview after {action:?}: {capture}"));
            }
            samples.push((format!("{action:?}/{}", current.preset), capture, pixels));
        }
        let mut previous = &aa_again;
        let mut measures = vec![];
        for (setting, capture, pixels) in &samples {
            let changed = previous.iter().zip(pixels).filter(|(a, b)| a != b).count();
            if changed < 5 {
                return Err(format!("No image change from {setting}"));
            }
            measures.push(json!({"control":setting,"changed_samples":changed,"capture":capture}));
            previous = pixels;
        }
        pause_settings(self, el)?;
        // Custom -> potato -> very low -> low -> balanced -> high restores neutral 100%.
        for _ in 0..5 {
            choose(self, el, Action::Preset, KeyCode::ArrowRight)?;
        }
        choose(self, el, Action::Vsync, KeyCode::Enter)?;
        {
            let m = self.front.as_mut().unwrap();
            m.view.focus = m
                .view
                .rows
                .iter()
                .position(|r| r.id == Action::Fps)
                .unwrap();
        }
        self.menu_key(el, KeyCode::ArrowLeft)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        back_play(self, el)?;
        if frame(self)? != aa_again {
            return Err("Preset round-trip changed native pixels".into());
        }
        pause_settings(self, el)?;
        choose(self, el, Action::Mode, KeyCode::ArrowLeft)?;
        choose(self, el, Action::Apply, KeyCode::Enter)?;
        back_play(self, el)?;
        let _ = frame(self)?;
        let stock = self.gpu.as_ref().unwrap().menu_capture();
        if stock["source_target"] != json!([860, 520])
            || stock["sponge_steps"].as_u64().unwrap_or(0) == 0
            || stock["source_point_presents"].as_u64().unwrap_or(0) == 0
        {
            return Err(format!("Original style did not restore {stock}"));
        }
        let r = json!({"passed":true,"hidden":true,"preview_timeout_and_escape":true,"graphics_steps":measures,"neutral_restore_equal":true,"menu_home_settings_different_pixels_sampled":menu_delta,"settings_surfaces":[before["surface"].clone(),new["surface"].clone(),large],"three_section_focus_draw_differences":tab_delta,"source_settings_panel":"level2:215","play_enters_world":true,"main_settings_changed_before_play":true,"clicked_through_apply_back_play":true,"esc_pause_settings_in_game":true,"source_home_button":"level2:1693","before":before,"resized":new,"clear_aa_on_off_different_pixels_sampled":aa_delta,"clear_aa_aba_repeat_delta":repeat_delta,"same_full_res_hdr_stock_vs_clear_tone_delta":tone_delta,"original":stock,"native_saved_fields":saved,"audio_device":self.media.report()["device"],"scope":"Native menu/change size, graphics, post, FOV/controls look math, master gain and round-trip of private settings; hidden test does not change user's desktop fullscreen, system volume or user settings."});
        let mut r = r;
        r["key_capture_persist_press_release_reset"] = json!(true);
        fs::write(
            self.opt
                .root
                .join("renderer/private-output/native-main-menu-qa.json"),
            serde_json::to_vec_pretty(&r).map_err(msg)?,
        )
        .map_err(msg)?;
        if qa_music{
            let a=self.media.report();let m=&a["main_menu_music"];
            if m["starts"]!=1 || m["stops"]!=1 || m["active"]!=false || m["playing"]!=false || a["device"]!=false{
                return Err(format!("main menu did not stop on Play or restarted in pause: {m}"))
            }
            fs::write(self.opt.root.join("renderer/private-output/native-menu-music.json"),
                serde_json::to_vec_pretty(&json!({"status":"pass","audio_device":false,"actual_main_menu_and_settings":true,
                "main_to_play_stop":true,"in_game_pause_no_restart":true,"menu_music":m})).map_err(msg)?).map_err(msg)?;
        }
        if std::env::var("LRE_QA_CHAIN_AFTER_MENU").as_deref() == Ok("1") {
            if !self.opt.mission || !(self.opt.roundtrip_probe || self.opt.ground_probe) {
                return Err("menu->mission QA requires real mission route flag".into());
            }
            // Resume the same ECS/world, through actual Escape and mouse Settings actions. Undo control
            // changes from menu QA while leaving Clear native 1280x720; do not reset player.
            pause_settings(self, el)?;
            choose(self, el, Action::Mode, KeyCode::ArrowRight)?;
            choose(self, el, Action::Fov, KeyCode::ArrowLeft)?;
            choose(self, el, Action::Mouse, KeyCode::ArrowLeft)?;
            choose(self, el, Action::Invert, KeyCode::Enter)?;
            choose(self, el, Action::Apply, KeyCode::Enter)?;
            back_play(self, el)?;
            let _ = frame(self)?;
            let c = self.gpu.as_ref().unwrap().menu_capture();
            if c["native"]["actual_hdr_size"] != json!([1280, 720])
                || c["surface"] != json!([1280, 720])
                || !c["source_target"].is_null()
                || self.menu_open
                || !self.locked
            {
                return Err("failed to resume at actual native resolution".into());
            }
            let start = self.gpu.as_ref().unwrap().frames;
            self.smoke()?;
            let g = self.gpu.as_ref().unwrap();
            let end = g.frames;
            if end <= start {
                return Err("no additional presented mission frames".into());
            }
            fs::write(self.opt.root.join("renderer/private-output/menu-into-mission.json"),serde_json::to_vec_pretty(&json!({"passed":true,"process":std::process::id(),"same_ecs_and_window":true,"surface":c["surface"],"source_target":c["source_target"],"frames_before":start,"frames_after":end,"delivery_probe":self.opt.roundtrip_probe,"ground_probe":self.opt.ground_probe,"audio_device":self.media.report()["device"]})).map_err(msg)?).map_err(msg)?;
        }
        Ok(())
    }
}
