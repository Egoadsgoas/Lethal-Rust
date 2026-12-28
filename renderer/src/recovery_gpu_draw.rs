use super::*;
fn u_layout(binding: u32, st: g::ShaderStages) -> g::BindGroupLayoutEntry {
    g::BindGroupLayoutEntry {
        binding,
        visibility: st,
        ty: g::BindingType::Buffer {
            ty: g::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}
fn tex_layout(binding: u32) -> g::BindGroupLayoutEntry {
    g::BindGroupLayoutEntry {
        binding,
        visibility: g::ShaderStages::FRAGMENT,
        ty: g::BindingType::Texture {
            sample_type: g::TextureSampleType::Float { filterable: true },
            view_dimension: g::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
fn sampler_layout(binding: u32) -> g::BindGroupLayoutEntry {
    g::BindGroupLayoutEntry {
        binding,
        visibility: g::ShaderStages::FRAGMENT,
        ty: g::BindingType::Sampler(g::SamplerBindingType::Filtering),
        count: None,
    }
}
impl Gpu {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        window: Arc<Window>,
        root: &Path,
        use_ship_lights: bool,
        use_shadow: bool,
        use_visor: bool,
        use_hud: bool,
        pixel_preset: Option<usize>,
        use_torch: bool,
        use_sponge: bool,
        use_interior: bool,
        use_inventory: bool,
        use_crt: bool,
        use_intro: bool,
        use_sky_diagnostic: bool,
        use_source_camera_mask: bool,
    ) -> R<Self> {
        let sz = window.inner_size();
        let (w, h) = (sz.width.max(1), sz.height.max(1));
        let inst = g::Instance::new(&g::InstanceDescriptor {
            backends: g::Backends::VULKAN | g::Backends::DX12,
            ..Default::default()
        });
        let surface = inst.create_surface(window).map_err(err)?;
        let adapter = pollster::block_on(inst.request_adapter(&g::RequestAdapterOptions {
            power_preference: g::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .map_err(err)?;
        let ad = adapter.get_info();
        let info = format!("{} / {:?}", ad.name, ad.backend);
        let need = if use_sky_diagnostic || (use_sponge && adapter.features().contains(g::Features::TEXTURE_COMPRESSION_BC)) {
            g::Features::TEXTURE_COMPRESSION_BC
        } else {
            g::Features::empty()
        };
        let (d, q) = pollster::block_on(adapter.request_device(&g::DeviceDescriptor {
            label: Some("native ship viewer"),
            required_features: need,
            required_limits: g::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            memory_hints: g::MemoryHints::MemoryUsage,
            trace: g::Trace::Off,
        }))
        .map_err(err)?;
        let caps = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, w, h)
            .ok_or("no compatible presentation surface")?;
        config.format = *caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .ok_or("no sRGB window format")?;
        config.present_mode = g::PresentMode::Fifo;
        if caps.usages.contains(g::TextureUsages::COPY_SRC) {
            config.usage |= g::TextureUsages::COPY_SRC;
        }
        surface.configure(&d, &config);
        let fmt = config.format;
        let hdr_fmt = if use_sponge {
            g::TextureFormat::Rgba16Float
        } else {
            fmt
        };
        if (use_shadow || use_torch || use_visor || use_crt) && !use_ship_lights {
            return Err("original optical source needs ship light inputs".into());
        }
        let mut source = if use_ship_lights {
            include_str!("source_lights.wgsl").to_owned()
        } else {
            include_str!("shader.wgsl").to_owned()
        };
        if use_ship_lights {
            source.push_str(include_str!("roof_lights.wgsl"));
            let mut solar=include_str!("march_solar_branch.wgsl").to_owned();
            solar=solar.replace("march_torch_terrain",if use_torch{"ls.albedo*earned_torch(i.world,N)/3.14159265"}else{"vec3f(0.)"}).replace("march_torch_object",if use_torch{"earned_torch(i.world,n)"}else{"vec3f(0.)"});
            solar.push_str(" if p.mode.w==4. && rig.counts.y==1u {let diffuse_approx=.28+.72*abs(dot(n,normalize(vec3f(.35,.65,.67))));let beam=rock_flood_spec(i.world,n,terrain);return vec4f(terrain.albedo*diffuse_approx+beam+rock_torch,1.); }");
            solar=solar.replace("rock_torch",if use_torch{"terrain.albedo*earned_torch(i.world,n)/3.14159265"}else{"vec3f(0.)"});
            let key=" if rig.counts.y==1u {";
            source=source.replace(key,&format!("{solar} if rig.counts.y==1u || rig.counts.y==5u {{"));
        }
        if use_shadow {
            source=source.replace("fn source_visibility(idx:u32,pos:vec3<f32>,n:vec3<f32>,toward:vec3<f32>)->f32{return 1.;}",include_str!("spot_reader.wgsl"));
        }
        if use_torch {
            let hooked=source.replace("let c=rgb*l+original_emission(i.raw_uv);","let add=rgb*earned_torch(i.world,n)*(.32/3.14159265);let c=rgb*l+original_emission(i.raw_uv)+add/(vec3<f32>(1.)+add);").replace("var lux=vec3<f32>(0.);","var lux=earned_torch(i.world,n);");
            source = format!("{}\n{}", include_str!("torch.wgsl"), hooked);
        }
        if use_ship_lights {
            source=source.replace("let l=0.28+0.72*abs(dot(n,normalize(vec3<f32>(0.35,0.65,0.67))));","let base_light=0.28+0.72*abs(dot(n,normalize(vec3<f32>(0.35,0.65,0.67))));let l=vec3f(base_light)+select(ship_flood_lux(i.world,n)/3.14159265,vec3f(0.),p.mode.w==2.);");
        }
        if use_sponge {
            source = source
                .replace("let mapped=radiance/(1.+radiance);", "let mapped=radiance;")
                .replace("add/(vec3<f32>(1.)+add)", "add");
        }
        // Uniform branch is active exclusively for March's original TerrainLayers.
        source.push_str(include_str!("march_splat.wgsl"));
        source=source.replace("let t=textureSample(img,samp,i.uv);","let mgx=dpdx(i.raw_uv);let mgy=dpdy(i.raw_uv);var t=textureSample(img,samp,i.uv);var terrain:TerrainLit;if p.mode.w>2.5{terrain=march_terrain_lit(i.raw_uv,mgx,mgy);t=vec4f(terrain.albedo,1.);}else if p.mode.w>1.5{t=march_water(i.raw_uv);}else if p.mode.w>0.5{t=march_albedo(i.raw_uv,mgx,mgy);}");
        // The optional, native-lit rock has a constant original base, but independently
        // packed AG normal + mask. Recover cotangent frame from original UV0 derivatives.
        source=source.replace("var terrain:TerrainLit;if p.mode.w>2.5", "var terrain:TerrainLit;if p.mode.w>3.5{t=vec4f(1.);}else if p.mode.w>2.5");
        if use_ship_lights{
           source=source.replace("let n=normalize(i.normal+vec3<f32>(0.000001));","var n=normalize(i.normal+vec3<f32>(0.000001));");
           source=source.replace("var terrain:TerrainLit;if p.mode.w>3.5{t=vec4f(1.);}",include_str!("rock_surface_fragment.wgsl"));
        }
        let modl = d.create_shader_module(g::ShaderModuleDescriptor {
            label: Some("native world surface"),
            source: g::ShaderSource::Wgsl(source.into()),
        });
        let layout = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
            label: Some("world material inputs"),
            entries: &[
                u_layout(0, g::ShaderStages::VERTEX_FRAGMENT),
                tex_layout(1),
                sampler_layout(2),
                u_layout(3, g::ShaderStages::VERTEX),
            ],
        });
        let sampler = make_world_sampler(&d);
        let cam = buf(
            &d,
            "native player camera",
            g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
        );
        let exterior_cam = buf(
            &d,
            "native outdoor camera",
            g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
            bytemuck::cast_slice(&Mat4::IDENTITY.to_cols_array()),
        );
        let torch = use_torch
            .then(|| super::super::torch::Torch::load(root, &d, &q))
            .transpose()?;
        let mut source_rig = None;
        let mut rig_report = Value::Null;
        let mut exterior_light_bg = None;
        let mut exterior_light_buf=None;let mut exterior_flood_slots=None;
        let mut factory_light_bg = None;
        let mut rig_layout = None;
        if use_ship_lights {
            let (rig, report) = super::super::source_lights::load(root)?;
            let mut entries = vec![u_layout(0, g::ShaderStages::FRAGMENT)];
            if torch.is_some() {
                entries.extend([
                    u_layout(1, g::ShaderStages::FRAGMENT),
                    tex_layout(2),
                    sampler_layout(3),
                ]);
            }
            let l = d.create_bind_group_layout(&g::BindGroupLayoutDescriptor {
                label: Some("actual light data group"),
                entries: &entries,
            });
            let make = |u: &g::Buffer, label: &str| {
                let mut e = vec![g::BindGroupEntry {
                    binding: 0,
                    resource: u.as_entire_binding(),
                }];
                if let Some(t) = &torch {
                    e.extend([
                        g::BindGroupEntry {
                            binding: 1,
                            resource: t.constants.as_entire_binding(),
                        },
                        g::BindGroupEntry {
                            binding: 2,
                            resource: g::BindingResource::TextureView(&t.tex),
                        },
                        g::BindGroupEntry {
                            binding: 3,
                            resource: g::BindingResource::Sampler(&t.sampler),
                        },
                    ]);
                }
                d.create_bind_group(&g::BindGroupDescriptor {
                    label: Some(label),
                    layout: &l,
                    entries: &e,
                })
            };
            let b = buf(
                &d,
                "original ship punctual lights",
                g::BufferUsages::UNIFORM | g::BufferUsages::COPY_DST,
                bytemuck::bytes_of(&rig),
            );
            let bg = make(&b, "source ship rig");
            let mut neutral = rig;
            neutral.count = [0, 1, 0, 0];
            let ne = buf(
                &d,
                "local outdoor neutral approximation or source March solar rig",
                g::BufferUsages::UNIFORM|g::BufferUsages::COPY_DST,
                bytemuck::bytes_of(&neutral),
            );
            exterior_light_bg = Some(make(&ne, "outdoor and earned torch input"));exterior_light_buf=Some(ne);
            // No Factory room light data admitted yet; no external sky or ship lighting.
            neutral.count=[0,0,1,0];
            let unlit=buf(&d,"Factory source-powered start light",g::BufferUsages::UNIFORM|g::BufferUsages::COPY_DST,bytemuck::bytes_of(&neutral));
            let fac_bg=make(&unlit,"Factory source materials, verified light sample and carried torch");factory_light_bg=Some((unlit,fac_bg));
            let list=report["selected"].as_array().ok_or("original rig light list missing")?;
            let flood_slot=|id:&str|list.iter().position(|v|v.as_str()==Some(id)).ok_or("original active roof floodlight missing");
            exterior_flood_slots=Some([flood_slot("level3:4618")?,flood_slot("level3:4621")?]);
            source_rig = Some((b, bg, rig));
            rig_layout = Some(l);
            rig_report = report;
        }
        let shadow = use_shadow
            .then(|| super::super::spot_shadow::Shadow::load(root, &d, &layout, &rig_report))
            .transpose()?;
        let screen = pixel_preset
            .map(|p| super::super::player_screen::Screen::load(root, &d, fmt, p))
            .transpose()?;
        let sponge = if use_sponge {
            Some(super::super::sponge::Sponge::load(
                root,
                &d,
                fmt,
                screen.as_ref().ok_or("needs actual PlayerScreen")?.size,
            )?)
        } else {
            None
        };
        let visor = if use_visor {
            Some(super::super::visor_surface::Visor::load(
                root,
                &d,
                &q,
                hdr_fmt,
                &source_rig.as_ref().ok_or("visor needs source lit rig")?.0,
                use_sponge,
            )?)
        } else {
            None
        };
        let hud = use_hud
            .then(|| super::super::hud_gpu::Hud::load(root, &d, &q, fmt, use_inventory))
            .transpose()?;
        let intro = use_intro
            .then(|| super::super::moon_intro::Intro::load(root, &d, &q, fmt))
            .transpose()?;
        let sky = use_sky_diagnostic
            .then(|| super::super::source_sky::Sky::load(root, &d, &q, hdr_fmt))
            .transpose()?;
        let mut layouts = vec![&layout];
        if let Some(l) = &rig_layout {
            layouts.push(l);
        }
        if let Some(s) = &shadow {
            layouts.push(&s.reader_layout);
        }
        let pl = d.create_pipeline_layout(&g::PipelineLayoutDescriptor {
            label: Some("native world draw groups"),
            bind_group_layouts: &layouts,
            push_constant_ranges: &[],
        });
        let attrs = g::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2];
        let pipeline = |mode: u8| {
            let additive = mode != 0;
            let compare = if use_sponge {
                if additive {
                    g::CompareFunction::GreaterEqual
                } else {
                    g::CompareFunction::Greater
                }
            } else if additive {
                g::CompareFunction::LessEqual
            } else {
                g::CompareFunction::Less
            };
            let dst = if mode == 2 {
                g::BlendFactor::OneMinusSrcAlpha
            } else {
                g::BlendFactor::One
            };
            let color = g::BlendComponent {
                src_factor: g::BlendFactor::One,
                dst_factor: dst,
                operation: g::BlendOperation::Add,
            };
            let alpha = g::BlendComponent {
                src_factor: g::BlendFactor::One,
                dst_factor: g::BlendFactor::One,
                operation: g::BlendOperation::Add,
            };
            d.create_render_pipeline(&g::RenderPipelineDescriptor {
                label: Some("native draw pass"),
                layout: Some(&pl),
                vertex: g::VertexState {
                    module: &modl,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[g::VertexBufferLayout {
                        array_stride: std::mem::size_of::<obj::Vertex>() as u64,
                        step_mode: g::VertexStepMode::Vertex,
                        attributes: &attrs,
                    }],
                },
                fragment: Some(g::FragmentState {
                    module: &modl,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(g::ColorTargetState {
                        format: hdr_fmt,
                        write_mask: g::ColorWrites::ALL,
                        blend: additive.then_some(g::BlendState { color, alpha }),
                    })],
                }),
                primitive: g::PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(g::DepthStencilState {
                    format: g::TextureFormat::Depth32Float,
                    depth_write_enabled: !additive,
                    depth_compare: compare,
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let pipe = pipeline(0);
        let additive = pipeline(1);
        let premul = pipeline(2);
        let weather_fx=weather_fx::Fx::new(&d,&exterior_cam,hdr_fmt,use_sponge);
        let terminal_monitor=terminal_monitor::Monitor::new(root,&d,hdr_fmt,use_sponge)?;
        let overlay = super::super::client_ui::Overlay::new(&d, fmt, root)?;
        let z = zbuf(&d, w, h);
        let ship = World::load(
            root,
            if use_interior {
                SceneKey::FullShip
            } else {
                SceneKey::HangarShip
            },
            &d,
            &q,
            &layout,
            &sampler,
            &cam,
        )?;
        if let Some(sh) = &shadow {
            if ship.draw_owner.iter().any(|id| !sh.cast.contains_key(id)) {
                return Err("unresolved original shadow cast controls".into());
            }
        }
        let crt = if use_crt {
            Some(ship_crt::Crt::load(
                root,
                &ship,
                &d,
                &layout,
                &sampler,
                &cam,
                rig_layout
                    .as_ref()
                    .ok_or("source CRT needs luminance rig")?,
            )?)
        } else {
            None
        };
        let source_instance_count = ship.metrics["instances"].as_u64().unwrap() as usize;
        let total_triangles = ship.triangles;
        Ok(Self {
            weather_fx,terminal_monitor,terminal_clean:None,qa_hide_terminal_surface:false,
            menu_view_range: 0,
            last_camera_far: 0.,
            menu_ship_shadows: true,
            ship,
            exterior: None,
            factory_world: None,
            factory_active: false,
            factory_draws: 0,
            factory_light_bg,
            factory_start_lamp:None,
            factory_shadow:None,
            cargo: None,pro_cargo:None,
            apparatus: None,
            layout,
            sampler,
            cam,
            exterior_cam,
            crew_clip: None,
            pipe,
            additive,
            premul,
            d,
            q,
            config,
            surface,
            z,
            source_rig,
            exterior_light_bg,
            exterior_light_buf,exterior_flood_slots,exterior_last_flood:None,exterior_flood_binds:0,exterior_flood_eye:None,source_sun_clock_normalized:None,used_source_sun:false,
            rig_report,
            shadow,
            display_exterior: false,
            exterior_from_ship: Mat4::IDENTITY,
            exterior_draws: 0,
            exterior_uploads: 0,
            return_basis: None,
            absolute_return_up: [0., 1., 0.],
            return_frame_receipt: Value::Null,
            return_detach_receipt: Value::Null,
            door_uploads: 0,
            door_evidence: Value::Null,
            door_cursor: None,
            supply_phase: None,
            supply_copied: 0,
            cargo_draws: 0,
            hide_cargo: false,
            hide_hand: false,
            hide_item: false,
            stance_eye:None,
            hand_evidence: Value::Null,
            hand: None,
            remote_crew: None,
            diagnostic_arms: None,
            display_diagnostic_arms: false,
            visor,
            hud,
            torch,
            clean:None,
            screen,
            sponge,
            intro,
            sky,
            scaled_camera_ticks:0,
            enhanced_march:false,
            crt,
            mask_exterior: use_source_camera_mask,
            keep_chosen_exterior_layer_policy: use_source_camera_mask,
            source_camera_mask: None,
            masked_exterior_draws: 0,
            extraneous_unstock_draws: 0,
            overlay,
            info,
            frames: 0,
            last_draws: 0,
            readback_samples: vec![],
            readback_varying: None,
            readback_green: None,
            save_next_png: None,
            source_instance_count,
            total_triangles,
        })
    }
    pub fn menu_picture(&mut self, profile:&lre_original_menu::native::Profile)->R<()>{
        if self.screen.is_none() || self.sponge.is_none(){return Err("Menu picture settings require original screen and HDR pipeline".into());}
        self.enhanced_march=profile.march_pbr;
        self.menu_view_range=profile.view_range;
        if let Some(v)=&mut self.visor {v.set_opacity(profile.visor_opacity)?;}
        if self.menu_ship_shadows!=profile.ship_shadows {
            self.menu_ship_shadows=profile.ship_shadows;
            if let Some(sh)=&mut self.shadow {
                sh.enabled(&self.q, profile.ship_shadows);
                if profile.ship_shadows { sh.dirty=true; }
            }
        }
        let present=if profile.vsync {g::PresentMode::Fifo} else {g::PresentMode::AutoNoVsync};
        if self.config.present_mode!=present {
            self.config.present_mode=present;
            self.surface.configure(&self.d,&self.config);
        }
        if profile.clear {
            if let Some(c)=&mut self.clean {c.apply(&self.d, profile)}
            else {
                self.clean=Some(super::super::native_clear::Clean::new(&self.d,self.config.format,
                    [self.config.width,self.config.height],profile,self.sponge.as_ref().unwrap().stock_curve.clone()));
            }
        } else {self.clean=None;}
        self.screen.as_mut().unwrap().active=!profile.clear;
        Ok(())
    }
    pub fn menu_capture(&self)->Value{json!({"visor_opacity":self.visor.as_ref().map(|v|v.opacity()),"visor_draws":self.visor.as_ref().map_or(0,|v|v.draws),"world_view_range_m":self.menu_view_range,"last_camera_far_m":self.last_camera_far,"ship_shadow_passes":self.shadow.as_ref().map_or(0,|s|s.map_passes),"ship_shadow_present":self.shadow.is_some(),"ship_shadow_enabled":self.menu_ship_shadows && self.shadow.is_some(),"present_mode":format!("{:?}", self.config.present_mode),"surface":[self.config.width,self.config.height],"native":self.clean.as_ref().map(|a|a.report()),"source_target":self.screen.as_ref().filter(|s|s.active).map(|s|s.size),"source_point_presents":self.screen.as_ref().map_or(0,|s|s.passes),"sponge_steps":self.sponge.as_ref().map_or(0,|s|s.steps)})}
    pub fn resize(&mut self, w: u32, h: u32) {
        if w > 0 && h > 0 && (self.config.width != w || self.config.height != h) {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.d, &self.config);
            self.z = zbuf(&self.d, w, h);
            if let Some(c)=&mut self.clean{c.resize(&self.d,[w,h]);}
            if let Some(c)=&mut self.terminal_clean{c.resize(&self.d,[w,h]);}
            self.overlay.invalidate();
        }
    }
    pub fn draw(
        &mut self,
        eye: [f32; 3],
        look: [f32; 3],
        fov: f32,
        near: f32,
        far: f32,
        ui: &super::super::client_ui::Data,
        probe: bool,
    ) -> R<bool> {
        let (w, h) = (self.config.width, self.config.height);
        let (eye, look, up) = if self.factory_active { (eye,look,[0.,1.,0.]) } else { self.relative_return_camera(eye, look) };
        if let Some(t) = &mut self.torch {
            t.update(&self.q, eye, look)?
        }
        let mirror = Vec3::new(-1., 1., 1.);
        let e = Vec3::from_array(eye) * mirror;
        let t = Vec3::from_array(look) * mirror;
        self.bind_native_march_sun(self.exterior_from_ship.transform_point3(e))?;
        let panel = ui.terminal && ui.menu.is_none() && !self.factory_active;
        let hdr = self.sponge.is_some();
        let crisp=panel&&hdr&&(self.clean.is_none()||self.clean.as_ref().is_some_and(|c|c.size!=[w,h]));
        if crisp && self.terminal_clean.is_none(){
            let mut profile=lre_original_menu::native::Profile::initial([w,h]);
            if let Some(c)=&self.clean {c.copy_color_settings(&mut profile);}
            profile.scale=100;profile.clear=true;
            self.terminal_clean=Some(super::super::native_clear::Clean::new(&self.d,self.config.format,[w,h],&profile,self.sponge.as_ref().unwrap().stock_curve.clone()));
        }else if !crisp {self.terminal_clean=None;}
        // In the terminal, resolve the same depth-tested world at native resolution even when
        // the player prefers the retro low-resolution mode. Never change their saved profile.
        self.prepare_weather(e);
        let screen = self.screen.as_ref().filter(|s| s.active && !panel);
        let [rw, rh] = screen.map_or([w, h], |s| s.size);
        let far=lre_original_menu::native::world_camera_far(near, far, self.menu_view_range);
        self.last_camera_far=far;
        let (e,t,up)=self.terminal_monitor.focus(panel,e,t,Vec3::from_array(up)*mirror,fov,rw as f32/rh as f32);
        let (near, far) = if hdr { (far, near) } else { (near, far) };
        let vp = Mat4::perspective_rh(fov.to_radians(), rw as f32 / rh as f32, near, far)
            * Mat4::look_at_rh(e, t, up);
        let ext_vp = vp * self.exterior_from_ship.inverse();
        if !vp.is_finite() || !ext_vp.is_finite() {
            return Err("invalid original camera projection".into());
        }
        self.q
            .write_buffer(&self.cam, 0, bytemuck::cast_slice(&vp.to_cols_array()));
        if self.display_exterior {
            self.q.write_buffer(
                &self.exterior_cam,
                0,
                bytemuck::cast_slice(&ext_vp.to_cols_array()),
            );
        }
        let [uw,uh]=if panel {TERMINAL_CANVAS_SIZE}else{[w,h]};
        self.overlay.update(&self.d, &self.q, uw, uh, ui);
        if panel {self.terminal_monitor.prepare(&self.d,&self.cam,self.overlay.canvas_texture().ok_or("terminal canvas surface unavailable")?,vp,w,h);}
        let frame = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(g::SurfaceError::Timeout) => return Ok(false),
            Err(g::SurfaceError::Outdated | g::SurfaceError::Lost) => {
                self.surface.configure(&self.d, &self.config);
                return Ok(false);
            }
            Err(e) => return Err(format!("native surface {e}")),
        };
        let target = frame.texture.create_view(&Default::default());
        let world = screen.map_or(&target, |s| &s.color).clone();
        let z = if let Some(c) = self.terminal_clean.as_ref().or(self.clean.as_ref()) { c.z.clone() } else if let Some(f) = &self.sponge {
            f.z.clone()
        } else {
            screen.map_or(&self.z, |s| &s.z).clone()
        };
        let mut enc = self.d.create_command_encoder(&Default::default());
        if let Some(sh) = &mut self.shadow {
            if self.menu_ship_shadows && sh.dirty && !self.factory_active {
                let mut p = enc.begin_render_pass(&g::RenderPassDescriptor {
                    label: Some("exact source spot caster depth"),
                    depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                        view: &sh.depth,
                        depth_ops: Some(g::Operations {
                            load: g::LoadOp::Clear(1.),
                            store: g::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                p.set_pipeline(&sh.pipeline);
                p.set_vertex_buffer(0, self.ship.vb.slice(..));
                p.set_index_buffer(self.ship.ib.slice(..), g::IndexFormat::Uint32);
                p.set_bind_group(1, &sh.writer, &[]);
                sh.drawn = 0;
                for (i, ((r, _, b), &j)) in self
                    .ship
                    .draws
                    .iter()
                    .zip(&self.ship.groups_for)
                    .enumerate()
                {
                    let id = &self.ship.draw_owner[i];
                    if sh.cast.get(id) != Some(&true)
                        || sh.skip.as_ref() == Some(id)
                        || outside_frustum(sh.vp, *b)
                    {
                        continue;
                    }
                    p.set_bind_group(0, &self.ship.groups[j], &[]);
                    p.draw_indexed(r.clone(), 0, 0..1);
                    sh.drawn += 1;
                }
                sh.dirty = false;
                sh.map_passes += 1;
            }
        }
        if self.factory_active && self.factory_start_lamp.as_ref().is_some_and(|l|l.active) {
            if let (Some(sh),Some((w,packet)))=(&mut self.factory_shadow,&mut self.factory_world) {
                if sh.passes == 0 { sh.raster_static(&mut enc,w); packet["start_room_shadow"]=sh.receipt(); }
            }
        }
        let tile_mask= self.factory_world.as_ref().filter(|_|self.factory_active).and_then(|(w,_)|w.factory_cull.as_ref().map(|t|(t,t.visibility(vp))));
        self.exterior_draws = 0;
        self.factory_draws = 0;
        self.cargo_draws = 0;
        self.masked_exterior_draws = 0;
        self.extraneous_unstock_draws = 0;
        let mut total = 0;
        for stage in 0..if hdr { 2 } else { 1 } {
            if stage == 1 && self.clean.is_none() && self.terminal_clean.is_none() {
                self.sponge.as_mut().unwrap().process(&mut enc, &self.q);
            }
            let dst = if let Some(c)=self.terminal_clean.as_ref().or(self.clean.as_ref()) {c.color.clone()} else if let Some(sp) = &self.sponge {
                if stage == 0 {
                    sp.opaque.clone()
                } else {
                    sp.post.clone()
                }
            } else {
                world.clone()
            };
            let modes = if hdr {
                if stage == 0 { 0..1 } else { 1..3 }
            } else {
                0..3
            };
            let mut p = enc.begin_render_pass(&g::RenderPassDescriptor {
                label: Some("original source meshes"),
                color_attachments: &[Some(g::RenderPassColorAttachment {
                    view: &dst,
                    resolve_target: None,
                    depth_slice: None,
                    ops: g::Operations {
                        load: if stage == 0 {
                            g::LoadOp::Clear(g::Color::BLACK)
                        } else {
                            g::LoadOp::Load
                        },
                        store: g::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(g::RenderPassDepthStencilAttachment {
                    view: &z,
                    depth_ops: Some(g::Operations {
                        load: if stage == 0 {
                            g::LoadOp::Clear(if hdr { 0. } else { 1. })
                        } else {
                            g::LoadOp::Load
                        },
                        store: if self.visor.is_some() || hdr {
                            g::StoreOp::Store
                        } else {
                            g::StoreOp::Discard
                        },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            if stage == 0 && hdr && self.display_exterior && !self.factory_active {
                let active_sky=match self.exterior.as_mut() {
                    Some(world) if matches!(world.metrics["scene"].as_str(),Some("level9"|"level5"|"level12"|"level6"|"level15")) => world.march_sky.as_mut(),
                    Some(world) if world.metrics["scene"]=="level4" => self.sky.as_mut(),
                    _ => None,
                };
                if let Some(sky) = active_sky {
                    sky.observe_camera_seconds(self.scaled_camera_ticks as f64 / 60.0);
                    sky.draw(
                        &mut p,
                        &self.q,
                        ext_vp,
                        self.exterior_from_ship.transform_point3(e),
                    )?;
                }
            }
            for mode in modes.clone() {
                p.set_pipeline(match mode {
                    1 => &self.additive,
                    2 => &self.premul,
                    _ => &self.pipe,
                });
                let moon = self.exterior.as_ref().filter(|_| self.display_exterior && !self.factory_active);
                let cargo = self.cargo.iter().chain(self.pro_cargo.iter()).filter(|_| self.display_exterior && !self.hide_cargo);
                for (w, outside, slot, player_mesh) in
                    std::iter::once((&self.ship, false, None, false)).filter(|_| !self.factory_active)
                        .chain(self.factory_world.as_ref().filter(|_|self.factory_active).map(|(w,_)|(w,false,None,false)))
                        .chain(
                            self.diagnostic_arms
                                .as_ref()
                                .filter(|_| self.display_diagnostic_arms && !self.factory_active)
                                .map(|w| (w, false, None, false)),
                        )
                        .chain(
                            self.hand
                                .as_ref()
                                .filter(|a| a.visible && !self.hide_hand)
                                .map(|a| (&a.world, a.outside, None, true)),
                        )
                        .chain(
                            self.hand
                                .as_ref()
                                .filter(|a| a.held_visible && !self.hide_item)
                                .map(|a| (&a.item, a.outside, None, true)),
                        )
                        .chain(self.apparatus.iter().flat_map(|r|r.slots.iter()
                            .filter(|s|!s.local_held||!self.hide_item)
                            .map(|s|(&r.world,s.outside_ship,Some(s),s.local_held))))
                        .chain(moon.map(|a| (a, true, None, false)))
                        .chain(
                            cargo.into_iter().flat_map(|c| {
                                c.slots.iter().filter(|s|s.inside_factory==self.factory_active)
                                    .map(|s| (&c.world, !self.factory_active, Some(s), false))
                            }),
                        )
                {
                    p.set_vertex_buffer(0, slot.map_or(&w.vb, |s| &s.vb).slice(..));
                    p.set_index_buffer(w.ib.slice(..), g::IndexFormat::Uint32);
                    let is_factory = self.factory_active && self.factory_world.as_ref().is_some_and(|(x,_)|std::ptr::eq(w,x));
                    let light_bg = if self.factory_active { self.factory_light_bg.as_ref().map(|(_,b)|b) } else if outside {
                        self.exterior_light_bg.as_ref()
                    } else {
                        self.source_rig.as_ref().map(|a| &a.1)
                    };
                    if let Some(x) = light_bg {
                        p.set_bind_group(1, x, &[])
                    }
                    if let Some(x) = &self.shadow {
                        let binding=if self.factory_active {self.factory_shadow.as_ref().map(|s|&s.reader).unwrap_or(&x.reader)} else{&x.reader};
                        p.set_bind_group(2, binding, &[])
                    }
                    let raw_moon = moon.is_some_and(|x| std::ptr::eq(w, x));
                    let render_vp = if outside && !player_mesh { ext_vp } else { vp };
                    let mut prev = None;
                    for (i, ((r, blend, b), &j)) in w.draws.iter().zip(&w.groups_for).enumerate() {
                        if is_factory && tile_mask.as_ref().is_some_and(|(t,v)|!t.includes(v,i)) {continue;}
                        let bounds = slot.map_or(*b, |s| s.bounds);
                        if w.draw_hidden[i] || *blend != mode || outside_frustum(render_vp, bounds)
                        {
                            continue;
                        }
                        if raw_moon
                            && self
                                .source_camera_mask
                                .as_ref()
                                .is_some_and(|m| m.hidden[i])
                        {
                            if self.mask_exterior {
                                self.masked_exterior_draws += 1;
                                continue;
                            }
                            self.extraneous_unstock_draws += 1;
                        }
                        if let Some(c)=self.crt.as_ref().filter(|c|std::ptr::eq(w,&self.ship) && c.orbit.section==i && c.orbit.last.is_some()) {
                            p.set_bind_group(0,&c.orbit.binding,&[]); prev=None;
                        } else if let Some(c) = self.crt.as_ref().filter(|c| {
                            c.shown && c.captures > 0 && std::ptr::eq(w, &self.ship) && c.draw == i
                        }) {
                            p.set_bind_group(0, &c.play, &[]);
                            prev = None;
                        } else if prev != Some(j) {
                            p.set_bind_group(0, &w.groups[j], &[]);
                            prev = Some(j);
                        }
                        p.draw_indexed(r.clone(), 0, 0..1);
                        total += 1;
                        if is_factory { self.factory_draws += 1; }
                        if outside && !self.factory_active {
                            self.exterior_draws += 1;
                        }
                        if slot.is_some() {
                            self.cargo_draws += 1;
                        }
                    }
                }
                if mode==0 && !self.factory_active && !self.display_exterior {
                    if let Some(crew)=&mut self.remote_crew { total+=crew.draw(&mut p,&self.q,e); }
                }
            }
            if stage==if hdr{1}else{0}{total+=self.weather_fx.draw(&mut p);}
            if panel && stage==0 && !self.qa_hide_terminal_surface {self.terminal_monitor.draw(&mut p);total+=1;}
            drop(p);
            if let Some(vis) = &mut self.visor {
                vis.draw(
                    &dst,
                    &z,
                    &mut enc,
                    &self.q,
                    vp,
                    e,
                    usize::from(modes.start)..usize::from(modes.end),
                );
            }
        }
        if let Some(c)=self.terminal_clean.as_mut().or(self.clean.as_mut()) {c.finish(&self.q,&mut enc,&world);} else if let Some(s) = &self.sponge {
            s.finish(&mut enc, &world)
        }
        if let Some(s) = self.screen.as_mut().filter(|s| s.active && !panel) {
            s.present([w, h], &target, &mut enc, &self.q);
        }
        if let Some(s) = &mut self.hud {
            s.draw(&target, &mut enc, &self.q, [w, h], ui.terminal)?
        }
        if let Some(s) = &mut self.intro {
            s.draw(&target, &mut enc, &self.q, [w, h])?
        }
        if !panel {self.overlay.draw(&mut enc, &target);}
        let row = (w * 4).next_multiple_of(256);
        let rb = if probe && self.config.usage.contains(g::TextureUsages::COPY_SRC) {
            let b = self.d.create_buffer(&g::BufferDescriptor {
                label: Some("native hidden frame receipt"),
                size: u64::from(row) * u64::from(h),
                usage: g::BufferUsages::COPY_DST | g::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            enc.copy_texture_to_buffer(
                frame.texture.as_image_copy(),
                g::TexelCopyBufferInfo {
                    buffer: &b,
                    layout: g::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: None,
                    },
                },
                g::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
            Some(b)
        } else {
            None
        };
        self.q.submit(Some(enc.finish()));
        frame.present();
        self.frames += 1;
        self.last_draws = total;
        if let Some(b) = rb {
            let (tx, rx) = std::sync::mpsc::channel();
            b.slice(..).map_async(g::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            self.d.poll(g::PollType::Wait).map_err(err)?;
            rx.recv().map_err(err)?.map_err(err)?;
            let m = b.slice(..).get_mapped_range();
            let bgra = matches!(
                self.config.format,
                g::TextureFormat::Bgra8UnormSrgb | g::TextureFormat::Bgra8Unorm
            );
            let rgb = |p: &[u8]| {
                if bgra {
                    [p[2], p[1], p[0]]
                } else {
                    [p[0], p[1], p[2]]
                }
            };
            if let Some(path) = self.save_next_png.take() {
                let out = m
                    .chunks_exact(row as usize)
                    .flat_map(|r| r[..w as usize * 4].chunks_exact(4).flat_map(&rgb))
                    .collect::<Vec<_>>();
                let f = std::fs::File::create(path).map_err(err)?;
                let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
                e.set_color(png::ColorType::Rgb);
                e.set_depth(png::BitDepth::Eight);
                e.write_header()
                    .map_err(err)?
                    .write_image_data(&out)
                    .map_err(err)?;
            }
            self.readback_samples = m
                .chunks_exact(row as usize)
                .step_by(2)
                .flat_map(|r| r[..w as usize * 4].chunks_exact(4).step_by(2).map(&rgb))
                .collect();
            let variants = self
                .readback_samples
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>();
            self.readback_varying = Some(variants.len() as u32);
            self.readback_green = Some(
                self.readback_samples
                    .iter()
                    .filter(|x| {
                        x[1] > 100
                            && x[1] > x[0].saturating_add(35)
                            && x[1] > x[2].saturating_add(35)
                    })
                    .count(),
            );
        }
        Ok(true)
    }
}
