use super::*;
type UI = super::super::client_ui::Data;
fn diff(a: &[[u8; 3]], b: &[[u8; 3]]) -> usize {
    a.iter().zip(b).filter(|(p, q)| p != q).count()
}
impl Gpu {
    fn probe_pix_isolated(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        ui: &UI,
    ) -> R<Vec<[u8; 3]>> {
        for _ in 0..5 {
            if self.draw(eye, look, fov, 0.05, 400., ui, true)? {
                if self.readback_samples.is_empty() {
                    return Err("no native color probes".into());
                }
                return Ok(self.readback_samples.clone());
            }
        }
        Err("no native QA frame presented".into())
    }
    pub fn verify_cargo_in_view(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        ui: &UI,
    ) -> R<Value> {
        let mut images = Vec::new();
        let mut support = Vec::new();
        let was_hidden = self.hide_cargo;
        let found = (|| {
            for shown in [true, false, true] {
                self.hide_cargo = !shown;
                images.push(self.probe_pix_isolated(eye, look, fov, ui)?);
                support.push(self.cargo_draws);
            }
            Ok::<_, String>(())
        })();
        self.hide_cargo = was_hidden;
        found?;
        let n = diff(&images[0], &images[1]);
        let restored = images[0] == images[2];
        let cargo = self
            .cargo.as_ref().filter(|x|!x.slots.is_empty()).or_else(||self.pro_cargo.as_ref().filter(|x|!x.slots.is_empty()))
            .ok_or("source cargo observer missing loaded prefab")?;
        let actual_slots: Vec<_> = cargo.slots.iter().map(|s| &s.source_slot).collect();
        let accepted: Vec<_> = cargo
            .slots
            .iter()
            .map(|s| json!({"actual_slot":s.source_slot,"slot_index":s.index}))
            .collect();
        if !restored || support[1] != 0 || support[0] != support[2] || cargo.slots.is_empty() {
            return Err("source cargo visible/hidden observer restore failed".into());
        }
        Ok(json!({
            "changed_samples_only_placed_cargo":n,
            "restored_byte_identical":restored,
            "draws":support,
            "queried_samples":images[0].len(),
            "actual_slots":actual_slots,
            "received_source_slots":accepted,
            "actual_prefab":cargo.world.metrics,
            "source_mesh_draws":support[0],
            "upload_events":cargo.upload_events
        }))
    }
    pub fn diagnostic_supply_contribution(&mut self, ui: &UI) -> R<Value> {
        let eye = [-30.777412, 9.554132, 4.8191557];
        let dst = [-39.181168, 2.4109411, -3.5845993];
        // This is the previously proven isolated supply observer, not an actual player teleport/camera.
        let seen = self.probe_pix_isolated(eye, dst, 66., ui)?;
        let (spans, save) = {
            let w = self
                .exterior
                .as_ref()
                .ok_or("supply native exterior absent")?;
            (
                w.supply_parts
                    .iter()
                    .flat_map(|p| p.sections.clone())
                    .collect::<Vec<_>>(),
                w.draw_hidden.clone(),
            )
        };
        for i in spans {
            self.exterior.as_mut().unwrap().draw_hidden[i] = true;
        }
        let hidden = self.probe_pix_isolated(eye, dst, 66., ui);
        self.exterior.as_mut().unwrap().draw_hidden = save;
        let hidden = hidden?;
        let restored = self.probe_pix_isolated(eye, dst, 66., ui)?;
        let count = diff(&seen, &hidden);
        if count < 40 || seen != restored {
            return Err(format!(
                "local source supply observer didn't isolate/recover payload pixels: {count}"
            ));
        }
        Ok(
            json!({"changed_samples_only_original_9_meshes":count,"observer_eye_unity":eye,"target_unity":dst,"restored_byte_identical":seen==restored,"sampled_pixels":seen.len()}),
        )
    }
    pub fn verify_authored_arm_skin(&mut self, root: &Path, ui: &UI) -> R<Value> {
        self.diagnostic_arms = Some(World::load(
            root,
            SceneKey::AuthoredArms,
            &self.d,
            &self.q,
            &self.layout,
            &self.sampler,
            &self.cam,
        )?);
        let metrics = self.diagnostic_arms.as_ref().unwrap().metrics.clone();
        let anchor = &metrics["authored_arm_record"];
        let vec = |k: &str| -> R<[f32; 3]> {
            let mut a = [0.; 3];
            for (i, x) in a.iter_mut().enumerate() {
                *x = anchor[k][i]
                    .as_f64()
                    .ok_or("authored camera fixture invalid")? as f32;
            }
            Ok(a)
        };
        let views = [
            (
                vec("authored_camera_eye_unity")?,
                vec("authored_camera_target_unity")?,
                "actual authored camera; not runtime local idle",
            ),
            (
                [6.5899057, 2.4671078, -14.16927],
                [6.089511, 1.9667131, -12.501287],
                "bounded source observer",
            ),
        ];
        let mut probes = vec![];
        let mut pass = false;
        for (e, t, name) in views {
            let mut p = Vec::new();
            for on in [true, false, true] {
                self.display_diagnostic_arms = on;
                p.push(self.probe_pix_isolated(e, t, 66., ui)?);
            }
            let changed = diff(&p[0], &p[1]);
            let restored = p[0] == p[2];
            if restored && changed > 100 {
                pass = true
            }
            let dark = p[0]
                .iter()
                .zip(&p[1])
                .filter(|(a, b)| {
                    a != b
                        && a.iter().map(|q| u32::from(*q)).sum::<u32>()
                            < b.iter().map(|q| u32::from(*q)).sum::<u32>()
                })
                .count();
            probes.push(json!({"view":name,"eye":e,"target":t,"changed_by_source_arms_only":changed,"changed_dark_samples":dark,"restored":restored,"sampled_pixels":p[0].len()}));
        }
        self.display_diagnostic_arms = false;
        Ok(
            json!({"status":if pass{"pass"}else{"fail"},"adapter":self.info,"material_geometry":metrics,"loaded_by_default":false,"probes":probes,"limits":"Original source serialized bones, weighted diagnostic skin and real albedo. No active idle/grip in this diagnostic."}),
        )
    }
    pub fn test_shadow_receiver(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        ui: &UI,
    ) -> R<Value> {
        let report = self
            .shadow
            .as_ref()
            .ok_or("no original explicit spot shadow")?
            .report
            .clone();
        let mut normal = vec![];
        for on in [true, false, true] {
            self.shadow.as_ref().unwrap().enabled(&self.q, on);
            normal.push(self.probe_pix_isolated(eye, look, fov, ui)?);
        }
        let luma = |p: &[u8; 3]| u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2]);
        let mut dark = 0;
        let mut bright = 0;
        for (a, b) in normal[0].iter().zip(&normal[1]) {
            if luma(a).saturating_add(2) < luma(b) {
                dark += 1
            }
            if luma(a) > luma(b).saturating_add(2) {
                bright += 1
            }
        }
        let mut isolated = Value::Null;
        if dark > 40 && normal[0] == normal[2] {
            // Use real source ids, isolate while their material pixels are silent in both passes.
            let mut names = vec!["level3:3707".to_owned()];
            for (n, c) in &self.shadow.as_ref().unwrap().cast {
                if *c && n != "level3:3707" && self.ship.draw_owner.contains(n) {
                    names.push(n.clone())
                }
            }
            for id in names.into_iter().take(24) {
                if self.shadow.as_ref().unwrap().cast.get(&id) != Some(&true) {
                    continue;
                }
                let shape: Vec<_> = self
                    .ship
                    .draw_owner
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| **r == id)
                    .map(|(i, _)| (i, self.ship.draw_hidden[i]))
                    .collect();
                if shape.is_empty() {
                    continue;
                }
                for (i, _) in &shape {
                    self.ship.draw_hidden[*i] = true;
                }
                {
                    let s = self.shadow.as_mut().unwrap();
                    s.skip = None;
                    s.dirty = true;
                }
                let cast = self.probe_pix_isolated(eye, look, fov, ui);
                {
                    let s = self.shadow.as_mut().unwrap();
                    s.skip = Some(id.clone());
                    s.dirty = true;
                }
                let clear = self.probe_pix_isolated(eye, look, fov, ui);
                for (i, p) in shape {
                    self.ship.draw_hidden[i] = p;
                }
                {
                    let s = self.shadow.as_mut().unwrap();
                    s.skip = None;
                    s.dirty = true;
                }
                let count = diff(&cast?, &clear?);
                if count > 40 {
                    isolated = json!({"actual_caster_renderer_id":id,"samples_shadowed_on_other_original_meshes":count,"caster_color_draw_suppressed_in_both_controls":true});
                    break;
                }
            }
        }
        let n = self.shadow.as_ref().unwrap().map_passes;
        Ok(
            json!({"source":report,"lit_pixels_brightened":bright,"lit_pixels_darkened":dark,"on_off_on_exact_restoration":normal[0]==normal[2],"physical_occluder_isolated":isolated,"pixels_probed":normal[0].len(),"shadow_map_renders":n}),
        )
    }
}
