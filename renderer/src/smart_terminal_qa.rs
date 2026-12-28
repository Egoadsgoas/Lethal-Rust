//! Opt-in smoke from the existing spawn walk. No economy writes or camera shortcuts.
use super::{
    smart_terminal::{Key, Layout, Tab},
    *,
};
impl App {
    // Passes use identical camera, frozen actor and UI content; only the world's physical panel is toggled.
    pub(super) fn check_monitor_pixels(&mut self)->R<()>{
        std::thread::sleep(std::time::Duration::from_millis(240));
        self.qa("terminal focus settled")?;
        self.gpu.as_mut().unwrap().qa_hide_terminal_surface=true;
        let hidden=self.qa("same camera, only terminal display suppressed");
        self.gpu.as_mut().unwrap().qa_hide_terminal_surface=false;
        hidden?;
        let off=self.gpu.as_ref().unwrap().readback_samples.clone();
        self.qa("terminal restored on authored surface")?;
        let g=self.gpu.as_ref().unwrap();let [cw,ch]=crate::client_graphics::TERMINAL_CANVAS_SIZE;
        if off.len()!=g.readback_samples.len() {return Err("terminal A/B dimensions differ".into())}
        // Count newly emitted green texels in the middle of the physical screen (not the desk/bezel/HUD).
        let pitch=g.config.width.div_ceil(2) as usize;let mut lit=0u32;let mut changed=0u32;
        for (i,(a,b)) in off.iter().zip(&g.readback_samples).enumerate(){
            if a==b{continue}
            let xy=(((i%pitch)*2)as f64,((i/pitch)*2)as f64);
            let Some((x,y))=g.terminal_texel(xy)else{continue};
            if x<(cw/20)as usize||x>(cw-cw/20)as usize||y<(ch/20)as usize||y>(ch-ch/20)as usize{continue}
            if a.iter().zip(b).any(|(s,t)|s.abs_diff(*t)>6){changed+=1}
            if b[1]>40 && b[1]>b[0].saturating_add(12) && b[1]>b[2].saturating_add(8) && b[1]>a[1].saturating_add(6){lit+=1}
        }
        if changed<64||lit<20{return Err(format!("physical screen pixels did not respond: {changed} changed, {lit} green"))}
        self.audit.push(json!({"state":"physical monitor differential proof","canvas":"level3:5527","viewport":"level3:6050","changed_inside":changed,"green_emitted_inside":lit,"no_fullscreen_overlay":true}));
        Ok(())
    }
    fn preview_pixel_qa(&mut self,expected:&str)->R<Value>{
        let cold_began=std::time::Instant::now();self.qa("source item inspection")?;let first_ms=cold_began.elapsed().as_secs_f64()*1000.;
        let prior=self.gpu.as_ref().unwrap().overlay.cpu_updates;let idle_began=std::time::Instant::now();for _ in 0..3{self.qa("stable item inspection")?;}let idle_ms=idle_began.elapsed().as_secs_f64()*1000./3.;
        let stable=self.gpu.as_ref().unwrap().overlay.cpu_updates-prior;if stable!=0{return Err(format!("unchanged terminal uploaded {stable} textures"))}
        let (id,triangles,texels)=self.gpu.as_ref().unwrap().overlay.catalogue.last.clone().ok_or("no genuine item preview")?;
        if id!=expected||triangles<10||texels<100{return Err(format!("invalid item preview {id} ({triangles}, {texels})"))}
        let before=self.gpu.as_ref().unwrap().readback_samples.clone();
        let g=self.gpu.as_mut().unwrap();g.overlay.catalogue.suppress_pixels=true;g.overlay.invalidate();
        let suppressed=self.qa("same terminal, hide item preview only");
        let g=self.gpu.as_mut().unwrap();g.overlay.catalogue.suppress_pixels=false;g.overlay.invalidate();suppressed?;
        let off=g.readback_samples.clone();
        self.qa("restore original selected model")?;
        let g=self.gpu.as_ref().unwrap();let [cw,ch]=crate::client_graphics::TERMINAL_CANVAS_SIZE;
        let l=Layout::new(cw as usize,ch as usize);let d=l.step;let top=l.body+3*d;let pay=l.input.saturating_sub(2*d);let bottom=top+(pay.saturating_sub(top+2*d))*68/100;
        let pitch=g.config.width.div_ceil(2) as usize;
        let mut diff=0;let mut restore=0;let mut exterior=0;
        for (i,(a,b)) in before.iter().zip(off.iter()).enumerate(){
            let c=g.readback_samples.get(i).ok_or("preview target dimensions")?;
            let xy=(((i%pitch)*2)as f64,((i/pitch)*2)as f64);
            let inside=g.terminal_texel(xy).is_some_and(|(x,y)|x>=l.split+d/2&&x<=l.end-d/2&&y>=top&&y<=bottom);
            if inside{if a.iter().zip(b).any(|(s,t)|s.abs_diff(*t)>6){diff+=1}if a.iter().zip(c).any(|(s,t)|s.abs_diff(*t)>6){restore+=1}}
            else if a.iter().zip(b).any(|(s,t)|s.abs_diff(*t)>6){exterior+=1}
        }
        if diff<35 || restore>diff/8+4{return Err(format!("item preview A/B/A failure: diff {diff}, restored mismatch {restore}"))}
        let proof=json!({"source_item":id,"original_triangles":triangles,"visible_thumbnail_texels":texels,"physical_card_samples_changed":diff,"restored_mismatches":restore,"other_frame_changes":exterior,"texture_pixels":[cw,ch],"initial_present_readback_ms":first_ms,"stable_present_readback_mean_ms":idle_ms,"unchanged_texture_uploads":stable,"scope":"3D preview only; not order support or carry behavior"});
        self.audit.push(proof.clone());Ok(proof)
    }
    fn desk_text_qa(&mut self, cmd: &str) -> R<()> {
        for ch in cmd.chars() {
            self.press(
                if ch == ' ' {
                    KeyCode::Space
                } else {
                    KeyCode::KeyQ
                },
                true,
                false,
                Some(&ch.to_string()),
            )?;
        }
        if self.input != cmd {
            return Err(format!("CLI truncated: {} vs {cmd}", self.input));
        }
        self.press(KeyCode::Enter, true, false, Some("\r"))
    }
    pub(super) fn smart_smoke(&mut self) -> R<()> {
        let tap = |a: &mut App, key| a.press(key, true, false, None);
        let page = |a: &App| a.desk.view(a.ship.as_ref().unwrap());
        let budget = |a: &App| {
            let s = a.ship.as_ref().unwrap();
            (s.credits(), s.ordered_count())
        };
        let capture = |a: &mut App, tag: &str| -> R<()> {
            if std::env::var("LRE_SMART_FRAME").as_deref() == Ok("1") {
                a.gpu.as_mut().unwrap().save_next_png = Some(
                    a.opt
                        .root
                        .join(format!("renderer/private-output/{tag}.png")),
                );
            }
            a.qa(tag)
        };
        if !self.desk.problem.is_empty() {
            return Err(self.desk.problem.clone());
        }
        // Finish the same short presentation transition as interactive play before sampling.
        let opening=self.ship.as_ref().unwrap().view();
        self.qa("terminal physical entry")?;
        std::thread::sleep(std::time::Duration::from_millis(240));
        self.qa("terminal focus settled")?;
        let g=self.gpu.as_ref().unwrap();let [cw,ch]=crate::client_graphics::TERMINAL_CANVAS_SIZE;
        let size=[g.config.width as f64,g.config.height as f64];
        let corner=|x:usize,y:usize|g.terminal_pixel((x,y)).ok_or_else(||"missing projected original canvas".to_string());
        let a=corner(0,0)?; let b=corner(cw as usize-1,0)?;let c=corner(0,ch as usize-1)?;let d=corner(cw as usize-1,ch as usize-1)?;
        let center_px=corner(cw as usize/2,ch as usize/2)?;
        let screen_fill=(((b.0-a.0)*(c.1-a.1)-(b.1-a.1)*(c.0-a.0)).abs()/(size[0]*size[1])).min(1.0);
        if !(0.04..0.92).contains(&screen_fill)||g.terminal_texel((0.,0.)).is_some(){return Err(format!("invalid physical terminal coverage {screen_fill}"))}
        let physical=json!({"real_canvas":"level3:5527","rect_transform":"level3:5917","authored_pixels":[cw,ch],"projected_corners":[a,b,c,d],"world_canvas_coverage":screen_fill,"center":center_px,"top_left_hud_rejects_click":true,"player_position_before":opening.eye});
        tap(self, KeyCode::Enter)?;
        tap(self, KeyCode::Enter)?;
        if !page(self).ready || page(self).tab != Tab::Moons {
            return Err(format!("first-use prompt not complete: {:?}", self.notice));
        }
        let host = std::env::var("LRE_TERMINAL_HOST").as_deref() == Ok("1");
        let fixture = host && std::env::var("LRE_TERMINAL_FIXTURE").as_deref() == Ok("1");
        let routes = page(self).rows.len();
        if routes != 13 + usize::from(fixture) {
            return Err(format!("routing registry {routes}"));
        }
        capture(self, "LR-Moons")?;
        tap(self, KeyCode::Tab)?;
        if page(self).tab != Tab::Store || page(self).rows.len() != 15 + 2 * usize::from(fixture) {
            return Err(format!("store size {}", page(self).rows.len()));
        }
        self.wheel(MouseScrollDelta::LineDelta(0., -1.));
        if page(self).rows[page(self).selected].key != Key::Item(1) {
            return Err("wheel selection".into());
        }
        let proof=self.preview_pixel_qa("sharedassets1.assets:17510")?;
        if self.opt.root.join("assets/pro-flashlight-fixture/manifest.json").is_file(){
            for _ in 0..3{tap(self,KeyCode::ArrowDown)?;}
            self.preview_pixel_qa("sharedassets1.assets:17517")?;
            for _ in 0..3{tap(self,KeyCode::ArrowUp)?;}
        }
        tap(self, KeyCode::ArrowRight)?;
        tap(self, KeyCode::Space)?;
        self.press(KeyCode::Space, true, true, Some(" "))?;
        if self.desk.cart.total() != 30 {
            return Err("space repeat toggled twice".into());
        }
        self.desk_text_qa("магазин")?;
        if page(self).tab != Tab::Store || self.desk.cart.total() != 30 {
            return Err("Russian CLI consumed cart".into());
        }
        tap(self, KeyCode::ArrowDown)?;
        tap(self, KeyCode::Space)?;
        let lines = self.desk.cart.marked.len();
        let draft = self.desk.cart.total();
        if lines != 2 {
            return Err("cart missing second line".into());
        }
        tap(self, KeyCode::Enter)?;
        if budget(self) != (60, 0) || self.desk.cart.total() != draft || self.notice.is_empty() {
            return Err("bad order not atomic".into());
        }
        let refusal = self.notice.clone();
        tap(self, KeyCode::Space)?;
        tap(self, KeyCode::ArrowUp)?;
        if host {
            self.desk_text_qa("bridge echo Привет")?;
            if !self
                .desk
                .reply
                .as_deref()
                .is_some_and(|x| x.contains("Привет"))
                || budget(self) != (60, 0)
            {
                return Err(format!(
                    "host command {:?} {}",
                    self.desk.reply, self.notice
                ));
            }
            if fixture {
                tap(self, KeyCode::F2)?;
                tap(self, KeyCode::Delete)?;
                for _ in 0..2 {
                    tap(self, KeyCode::ArrowUp)?
                }
                tap(self, KeyCode::Space)?;
                tap(self, KeyCode::ArrowUp)?;
                tap(self, KeyCode::ArrowRight)?;
                tap(self, KeyCode::Space)?;
                tap(self, KeyCode::Enter)?;
                if !self
                    .desk
                    .reply
                    .as_deref()
                    .is_some_and(|s| s.starts_with("PREVIEW ONLY") && s.contains("25"))
                    || budget(self) != (60, 0)
                {
                    return Err(format!("managed preview {:?}", self.desk.reply));
                }
                tap(self, KeyCode::F2)?;
                tap(self, KeyCode::Delete)?;
                tap(self, KeyCode::ArrowDown)?;
                tap(self, KeyCode::ArrowDown)?;
                tap(self, KeyCode::ArrowDown)?;
                tap(self, KeyCode::ArrowRight)?;
                tap(self, KeyCode::Space)?;
            }
        }
        self.desk_text_qa("buy flashlight 1")?;
        if !page(self).pending || self.desk.cart.total() != 30 || budget(self) != (60, 0) {
            return Err("CLI purchase prompt lost".into());
        }
        tap(self, KeyCode::F2)?;
        tap(self, KeyCode::Enter)?;
        if budget(self) != (60, 0) || self.desk.cart.total() != 30 {
            return Err("cart committed over prompt".into());
        }
        self.desk_text_qa("отмена")?;
        let g = self.gpu.as_ref().unwrap();
        let [cw,ch]=crate::client_graphics::TERMINAL_CANVAS_SIZE;
        let geom=Layout::new(cw as usize,ch as usize);
        let sample=(geom.x+(geom.end-geom.x)/4,geom.y+geom.step+3);
        self.cursor=g.terminal_pixel(sample).ok_or("terminal canvas is off-screen")?;
        if g.terminal_texel(self.cursor)!=Some(sample)||g.terminal_texel((-1000.,-1000.)).is_some(){return Err("terminal inverse projection hit test".into())}
        self.primary_click()?;
        if page(self).tab != Tab::Store || page(self).pending {
            return Err("click or deny".into());
        }
        capture(self, "LR-Terminal")?;
        tap(self, KeyCode::F7)?;
        capture(self, "LR-Store")?;
        tap(self, KeyCode::F7)?;
        tap(self, KeyCode::Enter)?;
        self.press(KeyCode::Enter, true, true, None)?;
        if budget(self) != (30, 2) || self.desk.cart.units() != 0 {
            return Err(format!("GUI checkout {:?} {}", budget(self), self.notice));
        }
        tap(self, KeyCode::F6)?;
        let records = page(self).rows.len();
        if records != 98 {
            return Err(format!("item records: {records}"));
        }
        self.qa("manifest")?;
        tap(self, KeyCode::F4)?;
        let files = page(self).rows.len();
        tap(self, KeyCode::F3)?;
        let codes = page(self).rows.len();
        if (files, codes) != (30, 24) {
            return Err("index records missing".into());
        }
        tap(self, KeyCode::F1)?;
        if page(self).rows.first().map(|r| &r.key) != Some(&Key::Moon(0)) {
            return Err("unexpected first route".into());
        }
        tap(self, KeyCode::Space)?;
        let last = self
            .ship
            .as_ref()
            .unwrap()
            .last_terminal_action()
            .cloned()
            .ok_or("route missing")?;
        if !self.notice.contains("Курс принят") && !self.notice.contains("Route accepted")
        {
            return Err(format!("GUI course failed: {}", self.notice));
        }
        self.qa("smart-route")?;
        tap(self, KeyCode::Escape)?;
        if self.ship.as_ref().unwrap().view().terminal_open {
            return Err("terminal not released".into());
        }
        self.qa("terminal exit restores actor view")?;
        let closing=self.ship.as_ref().unwrap().view();
        if self.gpu.as_ref().unwrap().terminal_pixel((0,0)).is_some()||opening.eye!=closing.eye||opening.look!=closing.look{return Err("terminal failed to return camera to unmodified actor".into())}
        let report = json!({"physical_monitor":physical,"preview":proof,"restored_player_camera":true,"passed":true,"same_process":std::process::id(),"route_event":last["event"],"host":host,"fixture":fixture,
    "cart_lines":lines,"draft_total":draft,"rolled_back":refusal,"credits":30,"queued":2,"double_submission":false,
    "routes":routes,"files":files,"codes":codes,"manifest":records,"input":"winit handler, swapchain, simulated edges"});
        fs::write(
            self.opt
                .root
                .join("renderer/private-output/smart-terminal.json"),
            serde_json::to_vec_pretty(&report).map_err(msg)?,
        )
        .map_err(msg)?;
        if self.opt.roundtrip_probe {
            self.smoke_mission_after_route()?
        }
        Ok(())
    }
}
