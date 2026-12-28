//! Hidden native HUD QA: the actual gameplay input handler and physical ticks drive the
//! meter. Draw the existing sprint image alone, without other HUD elements, at each
//! state. No synthetic meter override, and no writes to gameplay state from HUD code.
use super::*;
impl App {
    fn probe_live_stamina(&mut self, tag: &str) -> R<Value> {
        let player = self.ship.as_ref().ok_or("missing player")?;
        let state = player.gait_observation();
        let snapshot=self.native_mod_snapshot.as_ref().ok_or("no accepted native observation")?;
        use lre_original_mod_bridge::live_snapshot::{ENGINE_API,PlayerState};
        let mut observed=PlayerState::default();
        let status=unsafe {(ENGINE_API.read_player)((snapshot as *const PlayerState).cast(),0,&mut observed,std::mem::size_of::<PlayerState>() as u32)};
        if status!=0 || observed!=*snapshot || state.3.to_bits()!=observed.stamina.to_bits()
            || player.player_body_pose().0!=observed.position || player.player_carry_weight()!=observed.carry_weight {
            return Err("native mod observation diverged from actual player".into());
        }
        let previous = self.gpu.as_ref().and_then(|g| g.hud.as_ref()).ok_or("missing HUD")?.mask;
        let mut samples = Vec::new();
        let result = (|| -> R<Value> {
            for mask in [2, 0, 2] {
                self.gpu.as_mut().unwrap().hud.as_mut().unwrap().mask = mask;
                self.qa("same-camera native sprint HUD isolation")?;
                samples.push(self.gpu.as_ref().unwrap().readback_samples.clone());
            }
            if samples[0] != samples[2] || samples[0].is_empty() {
                return Err(format!("HUD probe did not restore same physical camera {tag}"));
            }
            let pixels = samples[0].iter().zip(&samples[1])
                .filter(|(x,y)| x != y).count();
            let h = self.gpu.as_ref().unwrap().hud.as_ref().unwrap().report();
            let bound = h["actual_stamina"].as_f64().ok_or("missing HUD state")? as f32;
            if state.3.to_bits() != bound.to_bits() {
                return Err("HUD meter differs from current physical player".into());
            }
            Ok(json!({"stage":tag,"sprinting":state.1,"stamina":state.3,
                "readonly_native_mod_abi":ENGINE_API.abi,"abi_available":observed.available,"abi_tick":observed.tick,"abi_position":observed.position,"abi_stamina":observed.stamina,"abi_weight":observed.carry_weight,"hud":h,"sprint_only_changed_samples":pixels,"exact_same_pose_restore":true,
                "native_readback_samples":samples[0].len()}))
        })();
        self.gpu.as_mut().unwrap().hud.as_mut().unwrap().mask = previous;
        result
    }
    pub(super) fn smoke_native_stamina_hud(&mut self) -> R<()> {
        self.lock(true);
        let route:Value=serde_json::from_slice(&fs::read(self.opt.root.join("ship-walk/private-output/walk-report.json")).map_err(msg)?).map_err(msg)?;
        let p=&route["frames"].as_array().and_then(|v|v.last()).ok_or("no aisle")?["look"];
        let eye=self.ship.as_ref().unwrap().view().eye;
        self.qa_aim([p[0].as_f64().ok_or("look x")? as f32,eye[1],p[2].as_f64().ok_or("look z")? as f32]);
        self.step()?;
        let mut stages=vec![self.probe_live_stamina("full")?];
        self.press(KeyCode::KeyW,true,false,None)?;
        self.press(KeyCode::ShiftLeft,true,false,None)?;
        let mut moved=0usize;
        for tick in 1..=180 {
            self.step()?;
            let s=self.ship.as_ref().unwrap().gait_observation();
            if s.0 {moved+=1;}
            if tick>=45 && s.3<=0.68 {
                break;
            }
        }
        stages.push(self.probe_live_stamina("after actual Shift+W")?);
        self.press(KeyCode::KeyW,false,false,None)?;
        self.press(KeyCode::ShiftLeft,false,false,None)?;
        let low=self.ship.as_ref().unwrap().gait_observation().3;
        for _ in 0..=1200 {
            self.step()?;
            if self.ship.as_ref().unwrap().gait_observation().3 >= (low+0.12).min(1.) {break;}
        }
        stages.push(self.probe_live_stamina("actual idle recovery")?);
        for _ in 0..=1200{
            self.step()?;
            if self.ship.as_ref().unwrap().gait_observation().3 >= 1. {break;}
        }
        stages.push(self.probe_live_stamina("restored")?);
        // Present the real, complete HUD again after each isolation control.
        self.qa("ordinary HUD restored after stamina probe")?;
        let st=|i:usize|stages[i]["stamina"].as_f64().unwrap_or(-1.);
        let pixels=|i:usize|stages[i]["sprint_only_changed_samples"].as_u64().unwrap_or(0);
        let passed = moved>0 && st(0)>0.999 && st(1)<st(0)-0.10
            && st(2)>st(1)+0.05 && st(3)>0.999
            && pixels(1)>0 && pixels(0)>pixels(1) && pixels(2)>pixels(1)
            && pixels(3)>pixels(1);
        let report=json!({"status":if passed{"pass"}else{"fail"},"movement_ticks":moved,
            "stages":stages,"no_synthetic_meter_override":true,
            "ordinary_hud_restored":true,"health_authority":"not wired in LiveShip; no invented numeric HP",
            "scope":"Native present/readback of the existing sprint sprite, controlled using ordinary W/Shift input and real idle movement ticks. Sample counts are composited sprite footprint, not full-resolution pixel measurements."});
        fs::write(self.opt.root.join("renderer/private-output/native-hud-stamina-qa.json"),serde_json::to_vec_pretty(&report).map_err(msg)?).map_err(msg)?;
        if !passed{return Err(format!("actual stamina HUD failed: {report}"))}
        Ok(())
    }
}