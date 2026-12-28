//! Isolated reconstruction of the renderer's read-side A/B probes.
//! No historical pixel counts are used as measurements or to populate pass receipts.
use super::super::client_ui::Data;
use super::*;

#[derive(Clone, Copy)]
struct ProbePose {
    eye: [f32; 3],
    look: [f32; 3],
    fov: f32,
    near: f32,
    far: f32,
}
impl ProbePose {
    fn original(eye: [f32; 3], look: [f32; 3], fov: f32) -> Self {
        // Serialized source player camera :3645, also used by client_window default.
        Self {
            eye,
            look,
            fov,
            near: 0.05,
            far: 400.,
        }
    }
}

type Pixels = Vec<[u8; 3]>;
fn different(a: &Pixels, b: &Pixels) -> usize {
    a.iter().zip(b).filter(|(p, q)| p != q).count()
}
fn result(yes: bool) -> &'static str {
    if yes { "pass" } else { "fail" }
}

impl Gpu {
    fn qa_effect_pixels(&mut self, p: ProbePose, ui: &Data) -> R<Pixels> {
        if !self.config.usage.contains(g::TextureUsages::COPY_SRC) {
            return Err("diagnostic requires actual readable swapchain, not stale samples".into());
        }
        let expected = (self.config.width.div_ceil(2) as usize)
            .checked_mul(self.config.height.div_ceil(2) as usize)
            .ok_or("swapchain sample count overflow")?;
        if expected == 0 {
            return Err("empty swapchain probe".into());
        }
        let staged = self.save_next_png.take();
        let pixels = (|| {
            for _ in 0..6 {
                if self.draw(p.eye, p.look, p.fov, p.near, p.far, ui, true)? {
                    if self.readback_samples.len() != expected {
                        return Err("actual swapchain readback count differs from surface".into());
                    }
                    return Ok(self.readback_samples.clone());
                }
            }
            Err("surface did not present a readable diagnostic frame".into())
        })();
        // These probes do not write images or consume a queued user screenshot.
        self.save_next_png = staged;
        pixels
    }

    pub fn verify_source_visor(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        ui: &Data,
    ) -> R<Value> {
        let v = self.visor.as_ref().ok_or("no original visor")?;
        let original = (v.visible, v.mask);
        let pose = ProbePose::original(eye, look, fov);
        let report = (|| {
            let frame = |this: &mut Self, visible, mask| -> R<(Pixels, usize)> {
                let v = this.visor.as_mut().unwrap();
                (v.visible, v.mask) = (visible, mask);
                let px = this.qa_effect_pixels(pose, ui)?;
                Ok((px, this.visor.as_ref().unwrap().draws))
            };
            let (off, off_draws) = frame(self, false, 0)?;
            let (opaque, opaque_draws) = frame(self, true, 1)?;
            let (glass, glass_draws) = frame(self, true, 3)?;
            let (full, full_draws) = frame(self, true, 7)?;
            let (off2, _) = frame(self, false, 0)?;
            let (full2, _) = frame(self, true, 7)?;
            let changed = different(&off, &opaque);
            let cleaner = different(&opaque, &glass);
            let crack = different(&glass, &full);
            let darkened = off
                .iter()
                .zip(&opaque)
                .filter(|(a, b)| {
                    let lum = |p: &&[u8; 3]| {
                        54 * u32::from(p[0]) + 183 * u32::from(p[1]) + 19 * u32::from(p[2])
                    };
                    lum(b) < lum(a)
                })
                .count();
            let w = self.config.width.div_ceil(2) as usize;
            let h = self.config.height.div_ceil(2) as usize;
            let mut center = [0usize; 2];
            let mut outer = [0usize; 2];
            for (i, (a, b)) in off.iter().zip(&opaque).enumerate() {
                let (x, y) = (i % w, i / w);
                let eq = usize::from(a != b);
                if 8 * x > 3 * w && 8 * x < 5 * w && 8 * y > 3 * h && 8 * y < 5 * h {
                    center[0] += eq;
                    center[1] += 1;
                }
                if 8 * x < w || 8 * x >= 7 * w || 8 * y < h || 8 * y >= 7 * h {
                    outer[0] += eq;
                    outer[1] += 1;
                }
            }
            let restored = off == off2 && full == full2;
            let good = off_draws == 0
                && opaque_draws > 0
                && glass_draws > opaque_draws
                && full_draws > glass_draws
                && changed > 0
                && cleaner > 0
                && crack > 0
                && darkened > 0
                && center[1] > 0
                && center[0] == 0
                && outer[0] > 0
                && restored;
            let v = self.visor.as_ref().unwrap();
            Ok(json!({
                "status":result(good), "resolution":[self.config.width,self.config.height],
                "adapter":self.info,"native_hidden":off_draws == 0,"original_pose_ticks":v.ticks,
                "authentic_opaque_changed":changed,"opaque_darkened":darkened,"cleaner_and_condensation_delta":cleaner,
                "separate_source_crack_delta":crack,"center_quarter_changed_total":center,
                "outer_eighth_changed_total":outer,"sampled_pixels":off.len(),"return_exact":restored,
                "visible_draws":full_draws,"source":v.report,
                "limits":"Same-pose measured native visor path (opaque/clean glass/crack) on this reconstruction, not comparison against original Unity HDRP."
            }))
        })();
        let v = self.visor.as_mut().unwrap();
        (v.visible, v.mask) = original;
        report
    }

    pub fn verify_source_hud(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        ui: &Data,
    ) -> R<Value> {
        let preset = self.hud.as_ref().ok_or("no original HUD sprite pass")?.mask;
        let pose = ProbePose::original(eye, look, fov);
        let report = (|| {
            let frame = |this: &mut Self, mask| -> R<Pixels> {
                this.hud.as_mut().unwrap().mask = mask;
                this.qa_effect_pixels(pose, ui)
            };
            let off = frame(self, 0)?;
            let silhouette = different(&off, &frame(self, 1)?);
            let sprint = different(&off, &frame(self, 2)?);
            let four = different(&off, &frame(self, 4)?);
            let battery = different(&off, &frame(self, 8)?);
            let on = frame(self, preset)?;
            let off2 = frame(self, 0)?;
            let restored = off == off2 && on == frame(self, preset)?;
            let h = self.hud.as_ref().unwrap();
            let combined = different(&off, &on);
            let no_battery = !h.slot50 && h.charge.is_none() && battery == 0;
            let ok =
                restored && no_battery && silhouette > 0 && sprint > 0 && four > 0 && combined > 0;
            Ok(json!({
                "status":result(ok),"resolution":[self.config.width,self.config.height],"samples":off.len(),
                "silhouette_changed":silhouette,"sprint_changed":sprint,"four_slots_changed":four,
                "battery_only_changed":battery,"composite_changed":combined,"exact_restore":restored,
                "no_default_battery":no_battery,"source":h.report(),
                "limits":"Native source HUD contribution at authored empty-inventory start; no outside data or Unity frame comparison."
            }))
        })();
        self.hud.as_mut().unwrap().mask = preset;
        report
    }

    pub fn verify_player_screen(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        ui: &Data,
    ) -> R<Value> {
        if self.sponge.is_some() {
            return Err(
                "PlayerScreen swapchain-size control cannot bypass its dependent HDR Sponge target"
                    .into(),
            );
        }
        let preset = self
            .screen
            .as_ref()
            .ok_or("no original PlayerScreen pipeline")?
            .active;
        let pose = ProbePose::original(eye, look, fov);
        let report = (|| {
            self.screen.as_mut().unwrap().active = false;
            let off = self.qa_effect_pixels(pose, ui)?;
            self.screen.as_mut().unwrap().active = true;
            let on = self.qa_effect_pixels(pose, ui)?;
            self.screen.as_mut().unwrap().active = false;
            let off2 = self.qa_effect_pixels(pose, ui)?;
            self.screen.as_mut().unwrap().active = true;
            let restored = off == off2 && on == self.qa_effect_pixels(pose, ui)?;
            let changed = different(&off, &on);
            let crisp = self.hud.as_ref().is_some_and(|h| h.draws != 0);
            let source = self.screen.as_ref().unwrap().report();
            Ok(json!({
                "status":result(restored && changed > 0 && crisp),
                "resolution":[self.config.width,self.config.height],"samples":off.len(),
                "changed_pixel_samples_vs_full":changed,"crisp_ui_enabled":crisp,
                "exact_restore":restored,"source":source
            }))
        })();
        self.screen.as_mut().unwrap().active = preset;
        report
    }

    pub fn verify_sponge(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        ui: &Data,
    ) -> R<Value> {
        let start = self.sponge.as_ref().ok_or("no original ReadColor pass")?;
        let preset = start.enabled;
        let begin_steps = start.steps;
        let pose = ProbePose::original(eye, look, fov);
        let report = (|| {
            self.sponge.as_mut().unwrap().enabled = false;
            let before = self.qa_effect_pixels(pose, ui)?;
            self.sponge.as_mut().unwrap().enabled = true;
            let during = self.qa_effect_pixels(pose, ui)?;
            self.sponge.as_mut().unwrap().enabled = false;
            let after = self.qa_effect_pixels(pose, ui)?;
            let restored = before == after;
            let changed = different(&before, &during);
            let s = self.sponge.as_ref().unwrap();
            Ok(json!({
                "status":result(restored && changed > 0 && s.steps-begin_steps == 3),
                "input":"actual ship scene and player camera, not synthetic surface",
                "resolution":[self.config.width,self.config.height],"samples":before.len(),
                "changed_only_when_ReadColor_on":changed,"restored":restored,"reverse_depth_clear":0,
                "overlay_after_processing":true,"source":s.report()
            }))
        })();
        self.sponge.as_mut().unwrap().enabled = preset;
        report
    }

    pub fn verify_intro(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        near: f32,
        far: f32,
        ui: &Data,
    ) -> R<Value> {
        let preset = self
            .intro
            .as_ref()
            .ok_or("no original intro display")?
            .diagnostic_show;
        let pose = ProbePose {
            eye,
            look,
            fov,
            near,
            far,
        };
        let report = (|| {
            self.intro.as_mut().unwrap().diagnostic_show = false;
            let no = self.qa_effect_pixels(pose, ui)?;
            self.intro.as_mut().unwrap().diagnostic_show = true;
            let shown = self.qa_effect_pixels(pose, ui)?;
            self.intro.as_mut().unwrap().diagnostic_show = false;
            let off2 = self.qa_effect_pixels(pose, ui)?;
            let restored = no == off2;
            let changed = different(&no, &shown);
            let i = self.intro.as_ref().unwrap();
            Ok(json!({
                "status":result(restored && (i.active == (changed > 0))),
                "different_display_samples":changed,"restored":restored,
                "res":[self.config.width,self.config.height],"source":i.report()
            }))
        })();
        self.intro.as_mut().unwrap().diagnostic_show = preset;
        report
    }

    pub fn verify_source_sky(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        near: f32,
        far: f32,
        ui: &Data,
    ) -> R<Value> {
        if !self.display_exterior || self.exterior.is_none() {
            return Err("original sky proof requires active landed exterior".into());
        }
        let old = self.sky.as_ref().ok_or("no original source sky")?;
        let preset = (old.active, old.source_clock_s);
        let report = (|| {
            let pose = ProbePose {
                eye,
                look,
                fov,
                near,
                far,
            };
            let mut history = Vec::with_capacity(5);
            let mut draws = Vec::with_capacity(5);
            for (active, clock) in [
                (false, preset.1),
                (true, preset.1),
                (true, preset.1 + 15.),
                (false, preset.1),
                (true, preset.1),
            ] {
                let sky = self.sky.as_mut().unwrap();
                (sky.active, sky.source_clock_s) = (active, clock);
                history.push(self.qa_effect_pixels(pose, ui)?);
                draws.push(self.exterior_draws);
            }
            let change = different(&history[0], &history[1]);
            let wind = different(&history[1], &history[2]);
            let geometry_unchanged = history[0].len() - change;
            let control = history[0] == history[3];
            let restore = history[1] == history[4];
            let unchanged_draws = draws[0] > 0 && draws.iter().all(|n| *n == draws[0]);
            let ok = control
                && restore
                && change > 0
                && wind > 0
                && geometry_unchanged > 0
                && unchanged_draws;
            Ok(json!({
                "status":result(ok),"gpu":self.info,"res":[self.config.width,self.config.height],
                "eye_unity":eye,"look_target_unity":look,"control_restores":control,"sky_restores":restore,
                "sky_vs_control":change,"wind_time_change_same_pose":wind,"world_draws":draws,
                "unchanged_samples_with_actual_geometry":geometry_unchanged,
                "controlled_source_clock_offset_s":15.,
                "source":self.sky.as_ref().unwrap().report()
            }))
        })();
        let sky = self.sky.as_mut().unwrap();
        (sky.active, sky.source_clock_s) = preset;
        report
    }

    pub fn verify_exterior_camera_mask(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        near: f32,
        far: f32,
        ui: &Data,
    ) -> R<Value> {
        if !self.display_exterior || self.exterior.is_none() {
            return Err("source camera mask proof requires the genuine outside route".into());
        }
        let source = self
            .source_camera_mask
            .as_ref()
            .ok_or("no source layer mask proof")?
            .report
            .clone();
        let pose = ProbePose {
            eye,
            look,
            fov,
            near,
            far,
        };
        let was = self.mask_exterior;
        // The published diagnostic compared the same native sky at t=0 in each arm.
        // Never compare two color distributions from different backgrounds.
        let (old_sky_active, old_sky_clock, sky_draw_base) = {
            let s = self
                .sky
                .as_mut()
                .ok_or("source mask A/B requires the original HDR sky")?;
            let old = (s.active, s.source_clock_s, s.presentation_draws);
            s.active = true;
            s.source_clock_s = 0.0;
            old
        };
        let report = (|| {
            let mut hist = Vec::with_capacity(4);
            let mut ctrl = Vec::with_capacity(4);
            for mask in [false, true, false, true] {
                self.mask_exterior = mask;
                hist.push(self.qa_effect_pixels(pose, ui)?);
                ctrl.push((
                    self.exterior_draws,
                    self.extraneous_unstock_draws,
                    self.masked_exterior_draws,
                ));
            }
            let restore = hist[0] == hist[2]
                && hist[1] == hist[3]
                && ctrl[0] == ctrl[2]
                && ctrl[1] == ctrl[3];
            let change = different(&hist[0], &hist[1]);
            let magenta = |f: &Pixels| {
                f.iter()
                    .filter(|p| {
                        let [r, g, b] = **p;
                        i16::from(r) > i16::from(g) + 12
                            && i16::from(b) > i16::from(g) + 12
                            && i16::from(b) >= i16::from(r) - 12
                    })
                    .count()
            };
            let before = magenta(&hist[0]);
            let after = magenta(&hist[1]);
            let sky_ok = self.sky.as_ref().is_some_and(|s| {
                s.active
                    && s.source_clock_s.to_bits() == 0.0f32.to_bits()
                    && s.presentation_draws == sky_draw_base + 4
            });
            let (a, b) = (ctrl[0], ctrl[1]);
            let filtered = a.1 > 0 && a.2 == 0 && b.1 == 0 && b.2 == a.1 && b.0 + a.1 == a.0;
            let source_cardinality = source["excluded_in_source_layer_culling"] == 208
                && source["excluded_after_original_Start"] == 2
                && source["remaining_game_camera_renderers"] == 390
                && source["level4_colliders_still_in_source_fixture"] == 541;
            let control_rows: Vec<_> = ctrl.into_iter().enumerate().map(|(i,(all,outside,rejected))| json!({
                "mask": i%2==1,"rejected_unstock_layers":rejected,"submitted_unstock_layers":outside,"total_exterior_draws":all
            })).collect();
            Ok(json!({
                "status":result(filtered && restore && sky_ok && source_cardinality && change > 0 && before > after),
                "controls":control_rows,"exact_restore_and_repeat":restore,"native_hdr_sky_unchanged":sky_ok,
                "actual_eye_unity":eye,"actual_target_unity":look,"gpu":self.info,"source":source,
                "changed_same_camera_samples":change,"readback_samples":hist[0].len(),
                "baseline_vs_camera_filtered_magenta_samples":[before,after],
                "caution":"One controlled renderer delta vs its prior bug, not an original Unity same-state frame, and no global HDRP material/fog parity claim."
            }))
        })();
        self.mask_exterior = was;
        if let Some(s) = &mut self.sky {
            s.active = old_sky_active;
            s.source_clock_s = old_sky_clock;
        }
        report
    }

    fn qa_crt_capture(&mut self) -> R<()> {
        self.crt
            .as_mut()
            .ok_or("missing original internal CRT")?
            .capture(
                &self.ship,
                &self.d,
                &self.q,
                &self
                    .source_rig
                    .as_ref()
                    .ok_or("CRT proof needs actual original lights")?
                    .1,
                self.remote_crew.as_ref(),
            )
    }

    pub fn verify_crt(&mut self, eye: [f32; 3], look: [f32; 3], fov: f32, ui: &Data) -> R<Value> {
        let base = self.crt.as_ref().ok_or("no linked original monitor")?;
        let shown = base.shown;
        let pose = ProbePose::original(eye, look, fov);
        // Complete the original live orbit eligibility sequence; do not make a capture receipt from synthetic texels.
        while self.crt.as_ref().unwrap().eligible < 45 {
            let eligible = self.crt.as_ref().unwrap().eligible;
            self.tick_crt(eye, look, fov, pose.near, pose.far, false, true)?;
            if self.crt.as_ref().unwrap().eligible == eligible {
                return Err("CRT scope not eligible from the source camera position".into());
            }
        }
        let c = self.crt.as_ref().unwrap();
        let (eligible, captures, ticks, native_sections) =
            (c.eligible, c.captures, c.ticks.clone(), c.last_draws);
        let target = c.pixels(&self.d, &self.q)?;
        let unique = target
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2]])
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let report = (|| {
            self.crt.as_mut().unwrap().shown = false;
            let no = self.qa_effect_pixels(pose, ui)?;
            self.crt.as_mut().unwrap().shown = true;
            let yes = self.qa_effect_pixels(pose, ui)?;
            self.crt.as_mut().unwrap().shown = false;
            let last = self.qa_effect_pixels(pose, ui)?;
            let changed = different(&no, &yes);
            let mut source_light = Vec::with_capacity(2);
            let mut deltas = [0usize; 2];
            let mut changed_switches = [0usize; 2];
            for (i, t) in [0., 0.034].into_iter().enumerate() {
                let switched = self.source_clip_at(t)?;
                self.qa_crt_capture()?;
                let sampled = self.crt.as_ref().unwrap().pixels(&self.d, &self.q)?;
                if sampled.len() != target.len() {
                    return Err("CRT source dimensions changed in light control".into());
                }
                deltas[i] = sampled
                    .chunks_exact(4)
                    .zip(target.chunks_exact(4))
                    .filter(|(a, b)| a != b)
                    .count();
                changed_switches[i] = switched.len();
                source_light.push(
                    json!({"time":t,"source_clip":self.rig_report["switch_clip"]["id"],
                    "switched_off":switched,"different_crt_texels":deltas[i]}),
                );
            }
            let restored = no == last && deltas[1] == 0;
            let cadence =
                ticks.windows(2).all(|p| p[1] - p[0] == 9) && eligible == 45 && captures >= 5;
            let ok = cadence
                && restored
                && native_sections > 0
                && unique > 1
                && changed > 0
                && deltas[0] > 0
                && changed_switches[0] == 6
                && changed_switches[1] == 0;
            Ok(json!({
                "status":result(ok),"gpu":self.info,"w":self.config.width,"h":self.config.height,
                "capture_eligible_ticks":ticks,"ticks_eligible":eligible,"captures":captures,
                "opaque_source_sections_drawn":native_sections,"true_target_unique_rgb":unique,
                "exact_restore":restored,"panel_changed_samples":changed,"source_light_clip_probe":source_light
            }))
        })();
        self.crt.as_mut().unwrap().shown = shown;
        // Restore the original light uniform even on a failed check; cadence reports exclude direct diagnostic captures.
        if let Some((buf, _, rig)) = self.source_rig.as_ref() {
            self.q.write_buffer(buf, 0, bytemuck::bytes_of(rig));
        }
        report
    }
}
